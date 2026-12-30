//! Views for whoever reads with SQL. What nobody is shown, such as the hash of a password, isn't in them, and
//! neither is what is said with people outside. Apart from that
//! they know nothing of the rights in Madang.

use super::shape::{cell, quoted, table};
use super::values::odd;
use crate::def::registry::{ModelNo, Registry};
use crate::disk::schema::Schema;
use mbase::Res;
use mpg::Client;

/// Brings the views in line with the models. One that stays the same is not touched, so what others have built on it can
/// stay too. `work` changes the tables in between, when no old view is in its way.
pub(super) fn around<F: FnOnce(&mut Client) -> Res<()>>(
    client: &mut Client,
    wanted: &[(String, String)],
    work: F,
) -> Res<()> {
    let known = client.simple("select name, sql from madang_meta.views")?;
    let mut kept = Vec::new();
    for row in &known {
        let (name, sql) = (cell(row, 0)?.to_string(), cell(row, 1)?.to_string());
        if wanted.contains(&(name.clone(), sql)) {
            kept.push(name);
            continue;
        }
        client.simple(&format!("drop view if exists {name}"))?;
        client.once(
            "delete from madang_meta.views where name = $1",
            &[Some(name)],
        )?;
        client.end()?;
    }
    work(client)?;
    for (name, sql) in wanted.iter().filter(|(name, _)| !kept.contains(name)) {
        client.simple(&format!("create view {name} as {sql}"))?;
        let values = [Some(name.clone()), Some(sql.clone())];
        client.once("insert into madang_meta.views values ($1, $2)", &values)?;
        client.end()?;
    }
    Ok(())
}

/// The name of each view and what it selects.
pub(super) fn of(reg: &Registry, schema: &Schema) -> Res<Vec<(String, String)>> {
    let mut views = Vec::new();
    for (number, model) in schema.models.iter().enumerate() {
        let def = reg.model_def(ModelNo(number))?;
        if def.closed {
            continue;
        }
        let mut columns = Vec::new();
        let slots = &def.slots;
        for (field, (name, _)) in slots.iter().zip(&model.fields) {
            let groups = &reg.def(*field)?.groups;
            if !groups.as_ref().is_some_and(|groups| groups.is_empty()) {
                columns.push(quoted(name)?);
            }
        }
        if columns.is_empty() {
            return Err(odd());
        }
        let sql = format!("select {} from {}", columns.join(", "), table(model)?);
        views.push((format!("madang_read.{}", quoted(&model.name)?), sql));
    }
    Ok(views)
}
