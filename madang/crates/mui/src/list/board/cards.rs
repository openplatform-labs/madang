//! What stands on the cards of a board.

use super::rights;
use crate::a2ui::{BadgeValue, BoardCard, Cell, Tone};
use crate::ask::Ask;
use crate::list::cells::{Wanted, cells};
use crate::spot::spot;
use crate::views::{BoardView, ListView};
use mbase::{Error, Res};
use mkernel::Tx;

/// One for each record. Fields that the user may not see are left out.
pub fn cards(
    ask: &Ask,
    tx: &mut Tx,
    view: &ListView,
    board: &BoardView,
    ids: &[i64],
) -> Res<Vec<BoardCard>> {
    let title = std::slice::from_ref(&board.title);
    let second = std::slice::from_ref(&board.second);
    let amount = std::slice::from_ref(&board.amount);
    let mut titles = texts(ask, tx, view, title, ids)?.into_iter();
    let mut seconds = texts(ask, tx, view, second, ids)?.into_iter();
    let mut amounts = texts(ask, tx, view, amount, ids)?.into_iter();
    let mut notes = texts(ask, tx, view, &board.note, ids)?.into_iter();
    let mut badges = badges(ask, tx, view, &board.badges, ids)?.into_iter();
    let mut cards = Vec::new();
    for id in ids {
        let title = titles.next().unwrap_or_default();
        cards.push(BoardCard {
            id: id.to_string(),
            title: if title.is_empty() {
                name(tx, view, *id)?
            } else {
                title
            },
            sub: seconds.next().unwrap_or_default(),
            amount: amounts.next().unwrap_or_default(),
            note: notes.next().unwrap_or_default(),
            badges: badges.next().unwrap_or_default(),
            locked: !rights::may_leave(tx, view, board, *id)?,
        });
    }
    Ok(cards)
}

fn name(tx: &mut Tx, view: &ListView, id: i64) -> Res<String> {
    match tx.label(&view.model, id) {
        Ok(name) if !name.is_empty() => Ok(name),
        // The name is empty, or in a field that the user may not see.
        Ok(_) | Err(Error::Access(_)) => Ok(format!("#{id}")),
        Err(error) => Err(error),
    }
}

/// What is at the paths, side by side, for each record.
fn texts(
    ask: &Ask,
    tx: &mut Tx,
    view: &ListView,
    paths: &[String],
    ids: &[i64],
) -> Res<Vec<String>> {
    let wanted = visible(tx, view, paths)?;
    let rows = cells(ask.views, tx, &view.model, ids, &wanted)?;
    let mut texts = Vec::new();
    for row in rows {
        let mut parts: Vec<String> = row.into_iter().map(words).collect();
        parts.retain(|text| !text.is_empty());
        texts.push(parts.join(" · "));
    }
    Ok(texts)
}

/// A checked box becomes a badge with the name of its field, such as "급함".
fn badges(
    ask: &Ask,
    tx: &mut Tx,
    view: &ListView,
    paths: &[String],
    ids: &[i64],
) -> Res<Vec<Vec<BadgeValue>>> {
    let wanted = visible(tx, view, paths)?;
    let mut labels = Vec::new();
    for one in &wanted {
        labels.push(&spot(tx.registry(), &view.model, one.path)?.field.label);
    }
    let rows = cells(ask.views, tx, &view.model, ids, &wanted)?;
    let mut all = Vec::new();
    for row in rows {
        let mut badges = Vec::new();
        for (cell, label) in row.into_iter().zip(&labels) {
            let text = match cell {
                Cell::Badges(more) => {
                    badges.extend(more);
                    continue;
                }
                Cell::Check(true) => label.to_string(),
                Cell::Check(false) => String::new(),
                Cell::Text(text) => text,
            };
            if !text.is_empty() {
                badges.push(BadgeValue {
                    text,
                    tone: Tone::Neutral,
                });
            }
        }
        all.push(badges);
    }
    Ok(all)
}

/// A date that counts the days down in the table does so on the cards, too.
fn visible<'p>(tx: &mut Tx, view: &'p ListView, paths: &'p [String]) -> Res<Vec<Wanted<'p>>> {
    let mut wanted = Vec::new();
    for path in paths {
        if !path.is_empty() && tx.may_see(&view.model, path)? {
            let column = view.columns.iter().find(|column| column.path == *path);
            wanted.push(Wanted {
                due: column.and_then(|column| column.due.as_ref()),
                ..Wanted::plain(path)
            });
        }
    }
    Ok(wanted)
}

fn words(cell: Cell) -> String {
    match cell {
        Cell::Text(text) => text,
        Cell::Check(true) => "예".to_string(),
        Cell::Check(false) => String::new(),
        Cell::Badges(badges) => {
            let texts: Vec<String> = badges.into_iter().map(|badge| badge.text).collect();
            texts.join(", ")
        }
    }
}
