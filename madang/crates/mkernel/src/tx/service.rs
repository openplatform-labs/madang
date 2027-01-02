//! The questions of a program outside that a module answers itself.

use super::Tx;
use mbase::{Error, Json, Res};

impl Tx<'_> {
    /// Asks what the module declares as `name`, for a connection that may.
    pub fn serve(&mut self, connection: i64, name: &str, what: &str, body: &Json) -> Res<Json> {
        let tasks = self.tasks_of(connection, "serve/")?;
        let service = self.reg.services.get(name);
        let Some(service) = service.filter(|_| tasks.iter().any(|task| task == name)) else {
            return Err(Error::Access(
                "이 연결에 허락하지 않은 일입니다.".to_string(),
            ));
        };
        self.note_seen(connection)?;
        let company = self.sudo(|tx| tx.link("ir.connection", connection, "company_id"))?;
        let company =
            company.ok_or_else(|| Error::Bug("a connection without a company".to_string()))?;
        let run = service.run;
        self.op(|tx| tx.sudo(|tx| run(tx, company, what, body)))
    }
}
