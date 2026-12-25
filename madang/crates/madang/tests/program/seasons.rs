//! Long random seasons of the whole company, in which everybody does what belongs to the work of the group. After every
//! step the books, the stock and the documents have to agree, and whatever is refused has to be refused with words for
//! the user.

use crate::firm::Firm;
use crate::hands::{Hands, Work};
use crate::{books, buying, counting, selling, storing};
use mbase::{Error, Res};
use std::collections::BTreeMap;

type Desk = (&'static [&'static str], &'static [(&'static str, Work)]);

/// Who does it, and how often it is their turn.
const DESKS: &[Desk] = &[
    (&["sales", "sales2", "manager"], selling::WORK),
    (&["stock", "stock", "director"], storing::WORK),
    (&["purchase", "purchase", "director"], buying::WORK),
    (&["account"], counting::WORK),
    (&["account"], counting::WORK),
];

/// How often each step was done and refused.
type Told = BTreeMap<&'static str, [usize; 2]>;

/// Whose turn it is, and what to do.
pub fn turn(hands: &mut Hands) -> (&'static str, &'static str, Work) {
    let desk = if hands.chance.once_in(25) {
        Some((&["admin"][..], counting::SETTINGS))
    } else {
        hands.chance.pick(DESKS)
    };
    let (logins, work) = desk.unwrap_or_default();
    let login = hands.chance.pick(logins).unwrap_or("admin");
    let (name, run) = hands
        .chance
        .pick(work)
        .unwrap_or(("nothing", |_, _| Ok(false)));
    (login, name, run)
}

fn season(seed: u64, steps: usize, is_rough: bool) -> Res<Told> {
    let mut firm = Firm::open()?;
    let mut hands = firm.look(|tx| Hands::new(tx, seed, is_rough))?;
    let mut told = Told::new();
    let mut last = Vec::new();
    for number in 0..steps {
        if hands.chance.once_in(20) {
            let days = i64::try_from(hands.chance.below(6)).unwrap_or(0);
            firm.pass_days(days)?;
            if days > 0 {
                firm.look(|tx| {
                    let today = tx.today();
                    counting::note_rate(&mut hands, tx, today)
                })?;
            }
        }
        let (login, name, run) = turn(&mut hands);
        let done = firm.work(login, |tx| run(&mut hands, tx));
        let words = match &done {
            Ok(true) => String::new(),
            Ok(false) => continue,
            Err(Error::Invalid(text)) => text.clone(),
            Err(error) => {
                let place = format!("seed {seed}, step {number}, {login}: {name}");
                return Err(Error::Bug(format!("{place}: {error:?} after {last:?}")));
            }
        };
        let [done, refused] = told.entry(name).or_default();
        let count = if words.is_empty() { done } else { refused };
        *count = count.saturating_add(1);
        last.push(format!("{number} {name} {words}"));
        let old = last.len().saturating_sub(6);
        last.drain(..old);
        if words.contains("현재 상태") {
            return Err(Error::Bug(format!("seed {seed}, {name}: {words}")));
        }
        let views = &firm.views;
        let is_audit = number % 20 == 19;
        let day = hands.chance.below(45);
        let checked = firm.db.run(&mkernel::Ctx::system(), |tx| {
            books::hold(tx, is_rough)?;
            if is_audit {
                let back = i32::try_from(day).unwrap_or(0).saturating_neg();
                let on = tx.today().add_days(back)?;
                books::reports_agree(tx, views, on)?;
                let today = tx.today();
                books::reports_agree(tx, views, today)?;
            }
            Ok(())
        });
        let audited = if is_audit && checked.is_ok() && !is_rough {
            firm.db.audit()
        } else {
            checked
        };
        if let Err(error) = audited {
            let place = format!("seed {seed}, step {number}, {login}: {name}");
            return Err(Error::Bug(format!("{place}: {error:?} after {last:?}")));
        }
    }
    Ok(told)
}

/// `SEASON=7 STEPS=900` in the environment plays others, and longer ones.
fn play(own: u64, is_rough: bool) -> Res<()> {
    let told = |name: &str| std::env::var(name).ok()?.parse::<u64>().ok();
    let seed = told("SEASON")
        .unwrap_or(0)
        .saturating_mul(10)
        .saturating_add(own);
    let steps = told("STEPS").and_then(|steps| usize::try_from(steps).ok());
    let counts = season(seed, steps.unwrap_or(250), is_rough)?;
    println!("{counts:?}");
    let done = counts.values().filter(|counts| counts[0] > 0).count();
    if done < 35 {
        return Err(Error::Bug(format!(
            "only {done} kinds of steps worked: {counts:?}"
        )));
    }
    Ok(())
}

#[test]
fn a_first_season() -> Res<()> {
    play(1, false)
}

#[test]
fn a_second_season() -> Res<()> {
    play(2, false)
}

#[test]
fn a_season_with_changed_invoices_and_rates() -> Res<()> {
    play(3, true)
}

#[test]
fn another_season_with_changed_invoices_and_rates() -> Res<()> {
    play(4, true)
}
