//! Reads all tables.

use super::shape::{self, columns, table};
use super::values::{Sort, odd, value_of};
use crate::crew::share_out;
use crate::disk::raw::{Raw, RawTable};
use crate::disk::schema::StoredModel;
use crate::store::Row;
use crate::value::Value;
use mbase::Res;
use mpg::{Client, Reply};
use std::sync::Arc;

/// So many bytes are read by one thread at a time.
const PIECE: usize = 1024 * 1024;
const JOBS: usize = 16;

type Job = (Arc<Vec<Sort>>, Vec<u8>);

pub(super) fn all(client: &mut Client, commits: i64) -> Res<Raw> {
    let (schema, next_ids) = shape::read(client)?;
    let mut tables = Vec::new();
    for (model, next_id) in schema.models.iter().zip(next_ids) {
        let mut table = RawTable {
            next_id,
            ..RawTable::default()
        };
        load(client, model, &mut table)?;
        tables.push(table);
    }
    Ok(Raw {
        schema,
        tables,
        commits,
    })
}

fn load(client: &mut Client, model: &StoredModel, to: &mut RawTable) -> Res<()> {
    let columns = columns(model)?;
    let chosen = columns.iter().map(|(name, sort)| match sort {
        Sort::Date => format!("{name} - date '1970-01-01'"),
        Sort::DateTime => format!("extract(epoch from {name})::bigint"),
        _ => name.clone(),
    });
    let chosen: Vec<String> = chosen.collect();
    let sql = format!(
        "copy (select {} from {}) to stdout",
        chosen.join(", "),
        table(model)?
    );
    let sorts: Arc<Vec<Sort>> = Arc::new(columns.iter().map(|(_, sort)| *sort).collect());
    let mut jobs: Vec<Job> = Vec::new();
    let mut lines = Vec::new();
    let mut result = Ok(());
    client.copy_out(&sql, |line| -> Reply<()> {
        lines.extend_from_slice(line);
        if lines.len() >= PIECE {
            jobs.push((Arc::clone(&sorts), std::mem::take(&mut lines)));
        }
        if jobs.len() >= JOBS {
            let jobs = std::mem::take(&mut jobs);
            if result.is_ok() {
                result = take_in(jobs, to);
            }
        }
        Ok(())
    })?;
    result?;
    jobs.push((sorts, lines));
    take_in(jobs, to)
}

fn take_in(jobs: Vec<Job>, to: &mut RawTable) -> Res<()> {
    let size = jobs.iter().map(|(_, lines)| lines.len()).sum();
    for rows in share_out(jobs, size, read_lines)? {
        for (id, row) in rows? {
            to.rows.insert(id, row)?;
        }
    }
    Ok(())
}

fn read_lines((sorts, lines): Job) -> Res<Vec<(i64, Row)>> {
    let mut rows = Vec::new();
    let text = std::str::from_utf8(&lines).map_err(|_| odd())?;
    let mut values = Vec::new();
    for line in text.split_terminator('\n') {
        values.clear();
        let mut cells = line.split('\t');
        for sort in sorts.iter() {
            values.push(value_of(*sort, cells.next().ok_or_else(odd)?)?);
        }
        let Some(Value::Int(id)) = values.first() else {
            return Err(odd());
        };
        if cells.next().is_some() {
            return Err(odd());
        }
        rows.push((*id, Row::new(&values)?));
    }
    Ok(rows)
}
