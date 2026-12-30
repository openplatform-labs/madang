//! The tables: one for each model, with a column for each stored field, and what Madang notes about them.

use super::hold::{Bar, Which};
use super::values::{Sort, number, odd};
use crate::disk::schema::{Schema, StoredModel};
use mbase::{Error, Res};
use mpg::Client;

/// PostgreSQL cuts longer names off.
const LONGEST: usize = 63;

/// `step` lets a transaction pass only if this program still owns the records and has seen the last change to them.
const META: &str = "
create schema madang;
create schema madang_meta;
create schema if not exists madang_read;
create table madang_meta.state (one boolean primary key default true check (one), commits bigint not null,
  owner bigint not null, format int not null, id text not null);
create table madang_meta.models (place int primary key, name text not null unique, next_id bigint not null);
create table madang_meta.views (name text primary key, sql text not null);
create table madang_meta.fields (model int, place int, name text not null, stored text not null,
  primary key (model, place));
create function madang_meta.step(mine bigint, before bigint, after bigint) returns void language plpgsql as $$
begin
  update madang_meta.state set commits = after where owner = mine and commits = before;
  if not found then
    raise exception 'another program has written here' using errcode = 'MD001';
  end if;
end $$;
insert into madang_meta.state (commits, owner, format, id) values (0, 0, 1, '')";
pub(super) const FORMAT: i64 = 1;

/// A name between quotes.
pub(super) fn quoted(name: &str) -> Res<String> {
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

/// Makes sure that this is the right database. One that has nothing of Madang yet gets the schemas, if it may be new.
pub(super) fn begin(client: &mut Client, which: &Which) -> Result<(), Bar> {
    let known = client.simple("select to_regclass('madang_meta.state') is not null")?;
    if cell(known.first().ok_or_else(odd)?, 0)? != "t" {
        if let Which::Known(_) = which {
            return Err(Bar::Closed(Error::Storage(
                "이 PostgreSQL 데이터베이스에 마당의 자료가 없습니다. --database의 이름과 포트를 확인하십시오."
                    .to_string(),
            )));
        }
        client.simple(META)?;
        if let Which::New(id) = which {
            client.once("update madang_meta.state set id = $1", &[Some(id.clone())])?;
            client.end()?;
        }
        return Ok(());
    }
    let found = client.simple("select id from madang_meta.state")?;
    let found = cell(found.first().ok_or_else(odd)?, 0)?;
    match which {
        Which::New(id) | Which::Known(id) if id != found => Err(Bar::Closed(Error::Storage(
            "이 PostgreSQL 데이터베이스에는 다른 자료 폴더의 자료가 있습니다. 함께 쓰던 폴더를 --data로 적거나, 새로 \
             시작하는 것이면 빈 데이터베이스를 쓰십시오."
                .to_string(),
        ))),
        _ => Ok(()),
    }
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

/// Brings the tables from some models to others. Whoever calls this has made sure that no value is lost that is still
/// needed.
pub(super) fn change(client: &mut Client, old: &Schema, new: &Schema, next_ids: &[i64]) -> Res<()> {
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
        for field in &before.fields {
            if !model.fields.contains(field) {
                let (field, _) = field;
                changes.push(format!("drop column {}", quoted(field)?));
            }
        }
        for (field, (column, sort)) in model.fields.iter().zip(&columns) {
            if !before.fields.contains(field) {
                let (kind, empty) = (sort.column(), sort.empty());
                changes.push(format!("add column {column} {kind} default {empty}"));
            }
        }
        if !changes.is_empty() {
            client.simple(&format!("alter table {name} {}", changes.join(", ")))?;
        }
    }
    note(client, new, next_ids)
}

fn note(client: &mut Client, schema: &Schema, next_ids: &[i64]) -> Res<()> {
    client.simple("delete from madang_meta.models; delete from madang_meta.fields")?;
    for (place, (model, next_id)) in schema.models.iter().zip(next_ids).enumerate() {
        let place = Some(place.to_string());
        let values = [
            place.clone(),
            Some(model.name.clone()),
            Some(next_id.to_string()),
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
