//! Progress that follows from what a team has finished. The tasks are those of a later module, which only counts them.

use super::{Said, TASKS, standing, write};
use crate::{element, job, refuse};
use mbase::{Error, Res};
use mkernel::*;

/// How many tasks of all modules are done, and how many there are. Runs without the rights of the user: whoever works on
/// a task need not see the project, and the other way round.
pub(crate) fn counted(tx: &mut Tx, element: i64) -> Res<(i64, i64)> {
    tx.sudo(|tx| {
        let (mut done, mut all) = (0i64, 0i64);
        for tally in tx.registry().tallies(element::MODEL).to_vec() {
            done = done.saturating_add(tx.int(element::MODEL, element, &tally.done)?);
            all = all.saturating_add(tx.int(element::MODEL, element, &tally.all)?);
        }
        Ok((done, all))
    })
}

/// Writes a reading for those whose tasks say something else than their last one, in the name of whoever finished
/// something. A finished project keeps what it has, so that nobody is held up in a task by it.
pub(crate) fn follow(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    tx.sudo(|tx| {
        for id in ids {
            if tx.text(element::MODEL, *id, "way")? != TASKS
                || !tx.flag(element::MODEL, *id, "is_leaf")?
                || tx.text(element::MODEL, *id, "job_id.state")? != job::OPEN
                || counted(tx, *id)?.1 == 0
            {
                continue;
            }
            let percent = write::share(tx, *id, &Said::Tasks)?;
            if standing(tx, *id, None)?.percent != percent {
                let today = tx.today();
                super::write(tx, *id, today, &Said::Tasks, "")?;
            }
        }
        Ok(())
    })
}

/// After the way was chosen.
pub(super) fn chosen(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    check_way(tx, ids)?;
    follow(tx, ids)
}

/// Without a module that counts, nothing would ever come. Not a constraint: such a module may go later.
pub(super) fn check_way(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    if !tx.registry().tallies(element::MODEL).is_empty() {
        return Ok(());
    }
    for id in ids {
        if tx.text(element::MODEL, *id, "way")? == TASKS {
            return Err(refuse(
                "팀의 일을 세는 모듈이 없습니다. 관리자에게 관리 창구의 '모듈'에서 '프로젝트와 작업'을 넣어 달라고 하거나, 다른 방법을 고르십시오.",
            ));
        }
    }
    Ok(())
}

/// The readings that were left out while the project was finished.
pub(crate) fn catch_up(tx: &mut Tx, job: i64) -> Res<()> {
    let own = tx.sudo(|tx| tx.links(job::MODEL, job, "element_ids"))?;
    follow(tx, &own)
}

pub(super) fn nothing() -> Error {
    refuse("이 작업에 이어진 팀의 일이 없습니다. 팀의 작업을 이으면 끝난 만큼 저절로 적힙니다.")
}
