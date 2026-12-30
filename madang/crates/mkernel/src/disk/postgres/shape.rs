//! The tables: one for each model, with a column for each stored field, and what Madang notes about them.

use super::values::{Sort, number, odd};
use crate::disk::schema::{Schema, StoredModel};
use crate::store::Store;
use mbase::{Error, Res};
use mpg::Client;

/// PostgreSQL cuts longer names off.
const LONGEST: usize = 63;

/// `step` lets a transaction pass only if this program still owns the records and has seen the last change to them.
const META: &str = "
create schema madang;
create schema madang_meta;
create table madang_meta.state (one boolean primary key default true check (one), commits bigint not null,
  owner bigint not null, format int not null);
create table madang_meta.models (place int primary key, name text not null unique, next_id bigint not null);
create table madang_meta.fields (model int, place int, name text not null, stored text not null,
  primary key (model, place));
create function madang_meta.step(mine bigint, before bigint, after bigint) returns void language plpgsql as $$
begin
  update madang_meta.state set commits = after where owner = mine and commits = before;
  if not found then
    raise exception 'another program has written here' using errcode = 'MD001';
  end if;
end $$;
insert into madang_meta.state (commits, owner, format) values (0, 0, 1)";
pub(super) const FORMAT: i64 = 1;

/// A name between quotes.
fn quoted(name: &str) -> Res<String> {
    if name.len() > LONGEST {
        return Err(Error::Invalid(format!(
            "{name}: 이름이 PostgreSQL에 쓰기에 너무 깁니다."
        )));
    }
    Ok(format!("\"{}\"", name.replace('"', "\"\"")))
}

pub(super) fn table(model: &StoredModel) -> Res<String> {
    Ok(format!("madang.{}", quoted(&model.name)?))
}

pub(super) fn columns(model: &StoredModel) -> Res<Vec<(String, Sort)>> {
    let mut columns = Vec::new();
    for (name, stored) in &model.fields {
        columns.push((quoted(name)?, Sort::of(stored)?));
    }
    Ok(columns)
}

pub(super) fn names(columns: &[(String, Sort)]) -> String {
    let names: Vec<&str> = columns.iter().map(|(name, _)| name.as_str()).collect();
    names.join(", ")
}

pub(super) fn cell(row: &[Option<String>], place: usize) -> Res<&str> {
    let cell = row.get(place).and_then(|cell| cell.as_ref());
    cell.map(|text| text.as_str()).ok_or_else(odd)
}

/// Makes the schemas in a database that has none.
pub(super) fn begin(client: &mut Client) -> Res<()> {
    let known = client.simple("select to_regclass('madang_meta.state') is not null")?;
    if cell(known.first().ok_or_else(odd)?, 0)? != "t" {
        client.simple(META)?;
    }
    Ok(())
}

/// The models as the tables have them, and the next id of each.
pub(super) fn read(client: &mut Client) -> Res<(Schema, Vec<i64>)> {
    let mut schema = Schema::default();
    let mut next_ids = Vec::new();
    for row in client.simple("select name, next_id from madang_meta.models order by place")? {
        schema.models.push(StoredModel {
            name: cell(&row, 0)?.to_string(),
            fields: Vec::new(),
        });
        next_ids.push(number(cell(&row, 1)?)?);
    }
    let sql = "select model, name, stored from madang_meta.fields order by model, place";
    for row in client.simple(sql)? {
        let place = usize::try_from(number(cell(&row, 0)?)?).map_err(|_| odd())?;
        let model = schema.models.get_mut(place).ok_or_else(odd)?;
        let field = (cell(&row, 1)?.to_string(), cell(&row, 2)?.to_string());
        model.fields.push(field);
    }
    Ok((schema, next_ids))
}

/// Brings the tables from the models of the last program to those of this one. `Raw::into_store` has made sure that
/// nothing with a value goes, and that no field has changed what it keeps.
pub(super) fn change(client: &mut Client, old: &Schema, new: &Schema, store: &Store) -> Res<()> {
    for model in &old.models {
        if !new.models.iter().any(|it| it.name == model.name) {
            client.simple(&format!("drop table {}", table(model)?))?;
        }
    }
    for model in &new.models {
        let name = table(model)?;
        let columns = columns(model)?;
        let Some(before) = old.models.iter().find(|it| it.name == model.name) else {
            let columns = columns.iter();
            let shape: Vec<String> = columns
                .map(|(name, sort)| format!("{name} {}", sort.column()))
                .collect();
            let shape = shape.join(", ");
            client.simple(&format!("create table {name} ({shape}, primary key (id))"))?;
            continue;
        };
        let mut changes = Vec::new();
        for (field, _) in &before.fields {
            if !model.fields.iter().any(|(name, _)| name == field) {
                changes.push(format!("drop column {}", quoted(field)?));
            }
        }
        for ((field, _), (column, sort)) in model.fields.iter().zip(&columns) {
            if !before.fields.iter().any(|(name, _)| name == field) {
                let (kind, empty) = (sort.column(), sort.empty());
                changes.push(format!("add column {column} {kind} default {empty}"));
            }
        }
        if !changes.is_empty() {
            client.simple(&format!("alter table {name} {}", changes.join(", ")))?;
        }
    }
    note(client, new, store)
}

fn note(client: &mut Client, schema: &Schema, store: &Store) -> Res<()> {
    client.simple("delete from madang_meta.models; delete from madang_meta.fields")?;
    for (place, (model, table)) in schema.models.iter().zip(&store.tables).enumerate() {
        let place = Some(place.to_string());
        let values = [
            place.clone(),
            Some(model.name.clone()),
            Some(table.next_id.to_string()),
        ];
        client.once(
            "insert into madang_meta.models values ($1::int, $2, $3::bigint)",
            &values,
        )?;
        for (slot, (name, stored)) in model.fields.iter().enumerate() {
            let slot = Some(slot.to_string());
            let values = [
                place.clone(),
                slot,
                Some(name.clone()),
                Some(stored.clone()),
            ];
            client.once(
                "insert into madang_meta.fields values ($1::int, $2::int, $3, $4)",
                &values,
            )?;
        }
    }
    client.end()?;
    Ok(())
}
