use super::{Tx, Work};
use mbase::{Error, Res};

/// A state that `Tx::rollback_to` goes back to.
#[derive(Debug, Clone)]
pub struct Savepoint {
    changes: usize,
    work: Work,
    failed: Option<Error>,
}

impl<'a> Tx<'a> {
    pub fn savepoint(&self) -> Savepoint {
        Savepoint {
            changes: self.undo.len(),
            work: self.work.clone(),
            failed: self.failed.clone(),
        }
    }

    /// Restores records, indexes and what was still to be computed or checked, exactly.
    pub fn rollback_to(&mut self, savepoint: Savepoint) -> Res<()> {
        while self.undo.len() > savepoint.changes {
            if let Some(change) = self.undo.pop() {
                self.store.undo(self.reg, change)?;
            }
        }
        self.work = savepoint.work;
        self.failed = savepoint.failed;
        self.forget();
        Ok(())
    }

    /// Runs `work` to the end, with its computations, hooks and checks. If anything fails, all of it is taken back and
    /// the transaction can go on. This is the only way to survive an error of a write.
    pub fn attempt<T, F: FnOnce(&mut Tx<'a>) -> Res<T>>(&mut self, work: F) -> Res<T> {
        let savepoint = self.savepoint();
        // What was open before may only be complete later, so it isn't checked here and its hooks wait.
        let checks = std::mem::take(&mut self.work.checks);
        let hooks = std::mem::take(&mut self.work.hooks);
        let floor = std::mem::replace(&mut self.floor, self.depth);
        let result = work(self).and_then(|value| {
            self.settle()?;
            Ok(value)
        });
        self.floor = floor;
        match result {
            Ok(value) => {
                for (check, ids) in checks {
                    self.work.checks.entry(check).or_default().extend(ids);
                }
                for (hook, ids) in hooks {
                    self.work.hooks.entry(hook).or_default().extend(ids);
                }
                Ok(value)
            }
            Err(error) => {
                self.rollback_to(savepoint)?;
                Err(error)
            }
        }
    }

    pub(crate) fn rollback(&mut self) -> Res<()> {
        while let Some(change) = self.undo.pop() {
            self.store.undo(self.reg, change)?;
        }
        Ok(())
    }
}
