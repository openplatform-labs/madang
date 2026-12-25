//! One action for all selected rows of a list.

use crate::a2ui::Tone;
use crate::ask::Ask;
use crate::list::chosen::Chosen;
use crate::list::page;
use crate::reply::Reply;
use crate::screen;
use mbase::{Error, Res};
use mkernel::{Outcome, Query, Tx, Vals, field};
use std::collections::BTreeSet;

pub fn run(
    ask: &Ask,
    tx: &mut Tx,
    reply: &mut Reply,
    list: Chosen<'_>,
    action: &str,
    ids: &[i64],
) -> Res<()> {
    let view = list.view;
    let model = tx.registry().model(&view.model)?;
    let action = model
        .action(action)
        .filter(|action| view.bulk.contains(&action.name))
        .ok_or_else(|| Error::Invalid("이 목록에서는 할 수 없는 일입니다.".to_string()))?;
    let ids: Vec<i64> = ids
        .iter()
        .copied()
        .collect::<BTreeSet<i64>>()
        .into_iter()
        .collect();
    if ids.is_empty() {
        return Err(Error::Invalid("먼저 행을 고르십시오.".to_string()));
    }
    let these = view.only.clone().and(field("id").is_in(ids.as_slice()));
    let found = tx.page(&view.model, &Query::new(these).archived())?;
    if found.len() < ids.len() {
        // Gone, changed so that it left the list, or never there: the user picks again from what there is now.
        let text = "고른 것 가운데 목록에 더는 없는 것이 있습니다. 다시 고르십시오.";
        reply.notice(Tone::Bad, text);
        return page::update(ask, tx, reply, list);
    }
    let outcome = match ask.views.button(&view.model, &action.name).asks {
        Some(name) => {
            for id in &ids {
                let offered = tx.actions(&view.model, *id)?;
                if !offered.iter().any(|one| one.name == action.name) {
                    let title = tx.sudo(|tx| tx.label(&view.model, *id))?;
                    return Err(Error::Invalid(format!(
                        "'{title}'에는 지금 '{}'을(를) 할 수 없습니다.",
                        action.label
                    )));
                }
            }
            let args = Vals::new();
            Outcome::Dialog { name, args }
        }
        None => tx.run_action(&view.model, &action.name, &ids, &Vals::new())?,
    };
    if outcome == Outcome::Done {
        let done = format!("{}: {}건을 처리했습니다.", action.label, ids.len());
        reply.notice(Tone::Good, &done);
    }
    screen::after(ask, tx, reply, &view.model, &ids, outcome)
}
