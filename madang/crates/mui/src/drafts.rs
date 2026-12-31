//! What a machine has written about a document because the user asked for it. It stands beside the document as a text to
//! read. Nobody else sees it, and nothing happens with it unless the user does it by hand.

use crate::a2ui::{At, BadgeValue, DraftEntry, Drafts, Id, Tone, Ui};
use crate::ask::Ask;
use crate::place::{FormPlace, Place};
use crate::reply::Reply;
use crate::screen::must_see;
use crate::{act, todo, typed};
use mbase::{Error, Res, text};
use mkernel::{DraftState, Tx};

fn place() -> At<Vec<DraftEntry>> {
    At::new("/drafts")
}

/// The part of a document. Nothing if the user can't ask for one here and has none.
pub fn beside(ask: &Ask, tx: &mut Tx, ui: &mut Ui, place: &FormPlace, id: i64) -> Res<Option<Id>> {
    if !todo::is_offered(ask, &place.model) {
        return Ok(None);
    }
    let goods = tx.draft_goods(&place.model, id)?;
    let entries = entries(tx, &place.model, id)?;
    if goods.is_none() && entries.is_empty() {
        return Ok(None);
    }
    let here = Place::Form(place.clone());
    let entries = ui.put(self::place(), entries);
    let mut part = Drafts::new(entries).on_drop(act::drop_draft(&here));
    if let Some(goods) = goods {
        part = part
            .goes(goods.join(", ").as_str())
            .on_ask(act::ask_draft(&here));
    }
    Ok(Some(ui.add("drafts", part)))
}

fn entries(tx: &mut Tx, model: &str, id: i64) -> Res<Vec<DraftEntry>> {
    let zone = tx.zone();
    let found = tx.drafts(model, id)?;
    Ok(found
        .into_iter()
        .map(|it| DraftEntry {
            id: it.id.to_string(),
            at: it.at.map(|at| at.korean_in(zone)).unwrap_or_default(),
            ask: it.ask,
            text: it.text,
            basis: it.basis,
            // Why the last try has failed is of no interest while there is another.
            reason: match it.state {
                DraftState::Failed => it.reason,
                _ => String::new(),
            },
            state: match it.state {
                DraftState::Waiting => Some(state("기다리는 중", Tone::Info)),
                DraftState::Failed => Some(state("못 씀", Tone::Bad)),
                DraftState::Done => None,
            },
        })
        .collect())
}

fn state(text: &str, tone: Tone) -> BadgeValue {
    BadgeValue {
        text: text.to_string(),
        tone,
    }
}

/// It doesn't touch what somebody is typing on the document.
pub fn ask(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace, words: &str) -> Res<()> {
    let id = saved(ask, tx, place)?;
    tx.ask_draft(&place.model, id, &typed::lines(text::trim(words))?)?;
    renew(tx, reply, place, id)
}

pub fn drop(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace, draft: i64) -> Res<()> {
    let id = saved(ask, tx, place)?;
    tx.drop_draft(&place.model, id, draft)?;
    renew(tx, reply, place, id)
}

fn saved(ask: &Ask, tx: &mut Tx, place: &FormPlace) -> Res<i64> {
    match place.id {
        Some(id) if todo::is_offered(ask, &place.model) => {
            must_see(tx, &place.model, id)?;
            Ok(id)
        }
        _ => Err(Error::Invalid(
            "저장한 문서에서만 초안을 부탁할 수 있습니다.".to_string(),
        )),
    }
}

fn renew(tx: &mut Tx, reply: &mut Reply, place: &FormPlace, id: i64) -> Res<()> {
    let entries = entries(tx, &place.model, id)?;
    reply.set(&self::place(), &entries);
    Ok(())
}
