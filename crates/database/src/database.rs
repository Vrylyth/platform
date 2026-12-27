use std::fmt::Write;

use platform_config::Error;
use platform_security::DataKey;
use sea_orm::{
    ActiveModelBehavior, ActiveModelTrait, ConnectionTrait, DatabaseConnection,
    DatabaseTransaction, DbBackend, DbErr, DeleteMany, EntityTrait, IntoActiveModel, RuntimeErr,
    Select, SqlxPostgresConnector, Statement, TransactionTrait, TryInsertResult,
    prelude::Uuid,
    sqlx::postgres::{PgConnectOptions, PgPoolOptions},
};
use tracing::error;

use crate::{
    constants::{ACQUIRE_TIMEOUT, MAX_CONNECTIONS},
    signature::{sign_loaded, sign_new, verified},
};

type Model<A> = <<A as ActiveModelTrait>::Entity as EntityTrait>::Model;
type Column<A> = <<A as ActiveModelTrait>::Entity as EntityTrait>::Column;

#[derive(Clone)]
pub struct Database {
    connection: DatabaseConnection,
    pub key: DataKey,
}

pub struct Transaction {
    inner: DatabaseTransaction,
    pub key: DataKey,
}

pub async fn connect(options: PgConnectOptions) -> Result<DatabaseConnection, DbErr> {
    let pool = PgPoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect_with(options)
        .await
        .map_err(|error| DbErr::Conn(RuntimeErr::SqlxError(error.into())))?;
    Ok(SqlxPostgresConnector::from_sqlx_postgres_pool(pool))
}

impl Database {
    pub fn new(connection: DatabaseConnection, key: DataKey) -> Self {
        Self { connection, key }
    }

    pub async fn begin(&self) -> Result<Transaction, Error> {
        Ok(Transaction {
            inner: self.connection.begin().await.map_err(unavailable)?,
            key: self.key.clone(),
        })
    }

    pub async fn for_tenant(&self, tenant: Uuid) -> Result<Transaction, Error> {
        let transaction = self.begin().await?;
        transaction.enter_tenant(tenant).await?;
        Ok(transaction)
    }

    pub async fn for_index(&self, setting: &str, index: &[u8]) -> Result<Transaction, Error> {
        let transaction = self.begin().await?;
        let hex = index.iter().fold(String::new(), |mut hex, byte| {
            let _infallible = write!(hex, "{byte:02x}");
            hex
        });
        transaction.set(setting, &hex).await?;
        Ok(transaction)
    }
}

impl Transaction {
    pub async fn enter_tenant(&self, tenant: Uuid) -> Result<(), Error> {
        self.set("app.tenant_id", &tenant.to_string()).await
    }

    async fn set(&self, name: &str, value: &str) -> Result<(), Error> {
        self.inner
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "SELECT set_config($1, $2, true)",
                [name.into(), value.into()],
            ))
            .await
            .map_err(unavailable)?;
        Ok(())
    }

    pub async fn one<E: EntityTrait>(&self, select: Select<E>) -> Result<Option<E::Model>, Error> {
        select
            .one(&self.inner)
            .await
            .map_err(unavailable)?
            .map(|model| verified(&self.key, model))
            .transpose()
    }

    pub async fn all<E: EntityTrait>(&self, select: Select<E>) -> Result<Vec<E::Model>, Error> {
        select
            .all(&self.inner)
            .await
            .map_err(unavailable)?
            .into_iter()
            .map(|model| verified(&self.key, model))
            .collect()
    }

    pub async fn insert<A>(&self, mut model: A) -> Result<Model<A>, Error>
    where
        A: ActiveModelTrait,
        Model<A>: IntoActiveModel<A>,
    {
        sign_new(&self.key, &mut model)?;
        let inserted = A::Entity::insert(model)
            .exec_with_returning(&self.inner)
            .await
            .map_err(unavailable)?;
        verified(&self.key, inserted)
    }

    pub async fn insert_unless_taken<A>(
        &self,
        mut model: A,
        unique: Column<A>,
    ) -> Result<Option<Model<A>>, Error>
    where
        A: ActiveModelTrait,
        Model<A>: IntoActiveModel<A>,
    {
        sign_new(&self.key, &mut model)?;
        let inserted = A::Entity::insert(model)
            .on_conflict_do_nothing_on([unique])
            .exec_with_returning(&self.inner)
            .await;
        match inserted {
            Ok(TryInsertResult::Inserted(model)) => verified(&self.key, model).map(Some),
            Ok(TryInsertResult::Empty | TryInsertResult::Conflicted)
            | Err(DbErr::RecordNotFound(_)) => Ok(None),
            Err(error) => Err(unavailable(error)),
        }
    }

    pub async fn update<A>(&self, mut model: A) -> Result<Model<A>, Error>
    where
        A: ActiveModelTrait + ActiveModelBehavior + Send,
        Model<A>: IntoActiveModel<A>,
    {
        sign_loaded(&self.key, &mut model)?;
        let updated = model.update(&self.inner).await.map_err(unavailable)?;
        verified(&self.key, updated)
    }

    pub async fn delete<E: EntityTrait>(&self, delete: DeleteMany<E>) -> Result<(), Error> {
        delete.exec(&self.inner).await.map_err(unavailable)?;
        Ok(())
    }

    pub async fn commit(self) -> Result<(), Error> {
        self.inner.commit().await.map_err(unavailable)
    }
}

pub fn unseal(key: &DataKey, column: &str, id: Uuid, sealed: &[u8]) -> Result<String, Error> {
    key.unseal_text(column, id, sealed).map_err(|_| {
        error!(column, %id, "a sealed value cannot be opened");
        Error::Upstream
    })
}

#[allow(clippy::needless_pass_by_value)]
fn unavailable(error: DbErr) -> Error {
    Error::unavailable("PostgreSQL", &error)
}
