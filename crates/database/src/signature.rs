use platform_config::Error;
use platform_security::{DataKey, Row};
use sea_orm::{
    ActiveModelTrait, ActiveValue, EntityName, EntityTrait, IdenStatic, Iterable, ModelTrait,
    PrimaryKeyToColumn, Value,
};
use tracing::error;

use crate::constants::SIGNATURE;

type Column<A> = <<A as ActiveModelTrait>::Entity as EntityTrait>::Column;

pub fn sign_new<A: ActiveModelTrait>(key: &DataKey, model: &mut A) -> Result<(), Error> {
    sign(key, model, |_, value| Ok(value.into_value()))
}

pub fn sign_loaded<A: ActiveModelTrait>(key: &DataKey, model: &mut A) -> Result<(), Error> {
    sign(key, model, |column, value| {
        let value = value.into_value();
        if value.is_none() {
            return Err(unsignable::<A::Entity>(column.as_str(), "is not loaded"));
        }
        Ok(value)
    })
}

pub fn verified<M: ModelTrait>(key: &DataKey, model: M) -> Result<M, Error> {
    let column = signature_column::<M::Entity>()?;
    let row = row::<M::Entity>(|column| Ok(Some(model.get(column))))?;
    let Value::Bytes(Some(signature)) = model.get(column) else {
        return Err(unsignable::<M::Entity>(SIGNATURE, "is not bytes"));
    };
    if key.verify(&row, &signature).is_err() {
        let table = M::Entity::default().table_name();
        let id: Vec<_> = <M::Entity as EntityTrait>::PrimaryKey::iter()
            .map(|key| model.get(key.into_column()))
            .collect();
        error!(table, ?id, "a row does not match its signature");
        return Err(Error::Upstream);
    }
    Ok(model)
}

fn sign<A: ActiveModelTrait>(
    key: &DataKey,
    model: &mut A,
    read: impl Fn(Column<A>, ActiveValue<Value>) -> Result<Option<Value>, Error>,
) -> Result<(), Error> {
    let column = signature_column::<A::Entity>()?;
    let row = row::<A::Entity>(|column| read(column, model.get(column)))?;
    model.set(column, key.sign(&row).into());
    Ok(())
}

fn row<E: EntityTrait>(
    value: impl Fn(E::Column) -> Result<Option<Value>, Error>,
) -> Result<Row, Error> {
    let mut columns: Vec<_> = E::Column::iter()
        .filter(|column| column.as_str() != SIGNATURE)
        .collect();
    columns.sort_by_key(IdenStatic::as_str);
    let mut row = Row::new(E::default().table_name());
    for column in columns {
        let Some(value) = value(column)? else {
            continue;
        };
        let bytes = encode(value).map_err(|reason| unsignable::<E>(column.as_str(), reason))?;
        if let Some(bytes) = bytes {
            row = row.field(column.as_str()).field(bytes);
        }
    }
    Ok(row)
}

fn encode(value: Value) -> Result<Option<Vec<u8>>, &'static str> {
    let integer = |value: i64| value.to_be_bytes().to_vec();
    Ok(match value {
        Value::Bool(value) => value.map(|value| vec![u8::from(value)]),
        Value::SmallInt(value) => value.map(|value| integer(value.into())),
        Value::Int(value) => value.map(|value| integer(value.into())),
        Value::BigInt(value) => value.map(integer),
        Value::String(value) => value.map(String::into_bytes),
        Value::Bytes(value) => value,
        Value::Uuid(value) => value.map(|value| value.as_bytes().to_vec()),
        Value::ChronoDateTimeUtc(value) => value.map(|value| integer(value.timestamp_micros())),
        _ => return Err("has a type that cannot be signed"),
    })
}

fn signature_column<E: EntityTrait>() -> Result<E::Column, Error> {
    E::Column::iter()
        .find(|column| column.as_str() == SIGNATURE)
        .ok_or_else(|| unsignable::<E>(SIGNATURE, "is missing"))
}

fn unsignable<E: EntityTrait>(column: &str, reason: &str) -> Error {
    let table = E::default().table_name();
    error!(table, column, reason, "a row cannot be signed");
    Error::Upstream
}
