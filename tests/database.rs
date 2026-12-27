#![allow(clippy::unused_async_trait_impl)]

use platform_config::Error;
use platform_database::{Database, Transaction, connect};
use platform_security::DataKey;
use sea_orm::{
    ActiveValue::Set,
    ConnectionTrait, DatabaseConnection, EntityTrait, IntoActiveModel,
    prelude::Uuid,
    sqlx::postgres::{PgConnectOptions, PgSslMode},
};
use testcontainers::{
    ContainerAsync, GenericImage, ImageExt,
    core::{IntoContainerPort, WaitFor},
    runners::AsyncRunner,
};

mod note {
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "notes", model_attrs(derive(DeriveActiveModelBehavior)))]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub title: String,
        pub pages: i32,
        pub read_at: Option<DateTimeUtc>,
        pub datasignature: Vec<u8>,
    }
}

mod later_note {
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "notes", model_attrs(derive(DeriveActiveModelBehavior)))]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub author: Option<String>,
        pub title: String,
        pub pages: i32,
        pub read_at: Option<DateTimeUtc>,
        pub datasignature: Vec<u8>,
    }
}

mod unsigned_note {
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "notes", model_attrs(derive(DeriveActiveModelBehavior)))]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub title: String,
    }
}

const NOTES: &str = "CREATE TABLE notes (id uuid PRIMARY KEY, title text NOT NULL UNIQUE, \
    pages integer NOT NULL DEFAULT 1, read_at timestamptz, datasignature bytea NOT NULL)";
const ID: Uuid = Uuid::from_u128(1);

#[tokio::test]
async fn signs_rows_it_writes_and_accepts_them_back() {
    let store = Store::start().await;
    let transaction = store.database.begin().await.unwrap();

    let created = transaction.insert(note("first")).await.unwrap();
    let mut note = created.into_active_model();
    note.read_at = Set(Some("2026-12-26T10:00:00.123456789Z".parse().unwrap()));
    let updated = transaction.update(note).await.unwrap();

    assert_eq!(find(&transaction).await.unwrap(), Some(updated));
}

#[tokio::test]
async fn refuses_any_column_edited_outside_the_service() {
    let store = Store::start().await;
    let transaction = store.database.begin().await.unwrap();
    transaction.insert(note("first")).await.unwrap();
    transaction.commit().await.unwrap();

    for edit in ["title = 'other'", "pages = 2", "read_at = now()"] {
        store.run(&format!("UPDATE notes SET {edit}")).await;
        let transaction = store.database.begin().await.unwrap();
        assert!(matches!(find(&transaction).await, Err(Error::Upstream)));
        store
            .run("UPDATE notes SET title = 'first', pages = 1, read_at = NULL")
            .await;
        assert!(find(&transaction).await.unwrap().is_some(), "{edit}");
    }
}

#[tokio::test]
async fn keeps_old_rows_valid_when_a_nullable_column_is_added() {
    let store = Store::start().await;
    let transaction = store.database.begin().await.unwrap();
    transaction.insert(note("first")).await.unwrap();
    transaction.commit().await.unwrap();

    store.run("ALTER TABLE notes ADD COLUMN author text").await;

    let transaction = store.database.begin().await.unwrap();
    let found = transaction.one(later_note::Entity::find_by_id(ID)).await;
    assert_eq!(found.unwrap().unwrap().title, "first");
}

#[tokio::test]
async fn refuses_rows_it_cannot_sign_completely() {
    let store = Store::start().await;
    let transaction = store.database.begin().await.unwrap();
    let partly_loaded = transaction.update(note("first")).await;
    let without_signature = unsigned_note::ActiveModel {
        id: Set(ID),
        title: Set("first".into()),
    };

    assert!(matches!(partly_loaded, Err(Error::Upstream)));
    assert!(matches!(
        transaction.insert(without_signature).await,
        Err(Error::Upstream)
    ));
}

#[tokio::test]
async fn leaves_a_taken_value_alone() {
    let store = Store::start().await;
    let transaction = store.database.begin().await.unwrap();
    let title = note::Column::Title;

    let first = transaction.insert_unless_taken(note("first"), title).await;
    let mut other = note("first");
    other.id = Set(Uuid::from_u128(2));
    let second = transaction.insert_unless_taken(other, title).await;

    assert!(first.unwrap().is_some());
    assert!(second.unwrap().is_none());
}

fn note(title: &str) -> note::ActiveModel {
    note::ActiveModel {
        id: Set(ID),
        title: Set(title.to_owned()),
        pages: Set(1),
        ..Default::default()
    }
}

async fn find(transaction: &Transaction) -> Result<Option<note::Model>, Error> {
    transaction.one(note::Entity::find_by_id(ID)).await
}

struct Store {
    database: Database,
    admin: DatabaseConnection,
    _container: ContainerAsync<GenericImage>,
}

impl Store {
    async fn start() -> Self {
        let container = GenericImage::new("postgres", "17-alpine")
            .with_exposed_port(5432.tcp())
            .with_wait_for(WaitFor::message_on_stdout("init process complete"))
            .with_wait_for(WaitFor::message_on_stderr("listening on IPv4 address"))
            .with_env_var("POSTGRES_HOST_AUTH_METHOD", "trust")
            .start()
            .await
            .unwrap();
        let options = PgConnectOptions::new()
            .host("127.0.0.1")
            .port(container.get_host_port_ipv4(5432).await.unwrap())
            .username("postgres")
            .ssl_mode(PgSslMode::Disable);
        let admin = connect(options).await.unwrap();
        let store = Self {
            database: Database::new(admin.clone(), DataKey::new([3; 32])),
            admin,
            _container: container,
        };
        store.run(NOTES).await;
        store
    }

    async fn run(&self, sql: &str) {
        self.admin.execute_unprepared(sql).await.unwrap();
    }
}
