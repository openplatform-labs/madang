//! The machine stops in the middle of the work. What was answered with success is still there afterwards. The step that
//! got no answer is there as a whole or not at all.

use crate::books;
use crate::firm::Firm;
use crate::hands::Hands;
use crate::seasons::turn;
use mbase::{Error, Res};
use mkernel::*;
use std::path::PathBuf;

/// A new folder for the files of this test.
fn folder(name: &str) -> Res<PathBuf> {
    let path = std::env::temp_dir().join(format!("madang-{name}-{}", std::process::id()));
    if path.exists() {
        std::fs::remove_dir_all(&path)?;
    }
    std::fs::create_dir_all(&path)?;
    Ok(path)
}

fn dump(firm: &mut Firm) -> Res<String> {
    firm.look(|tx| tx.dump())
}

/// Works for a while, stops at the given change to a file, and starts again.
fn stop_and_go(seed: u64, stops: usize) -> Res<()> {
    let place = folder(&format!("restart-{seed}"))?;
    let mut firm = Firm::open_in(&place, None)?;
    let mut hands = firm.look(|tx| Hands::new(tx, seed, false))?;
    let mut whole = 0usize;
    for stop in 0..stops {
        for _ in 0..12 {
            let (login, name, run) = turn(&mut hands);
            match firm.work(login, |tx| run(&mut hands, tx)) {
                Ok(_) | Err(Error::Invalid(_)) => {}
                Err(error) => return Err(Error::Bug(format!("{login}: {name}: {error:?}"))),
            }
        }
        if stop % 4 == 3 {
            firm.db.checkpoint()?;
        }
        let changes = u64::try_from(hands.chance.below(6)).unwrap_or(0);
        firm.db.simulate(Fault::From(changes));
        let mut last = dump(&mut firm)?;
        let mut is_open = false;
        for _ in 0..8 {
            let (login, _, run) = turn(&mut hands);
            match firm.work(login, |tx| run(&mut hands, tx)) {
                Ok(_) => last = dump(&mut firm)?,
                Err(Error::Invalid(_)) => {}
                Err(_) => {
                    is_open = true;
                    break;
                }
            }
        }
        let now = firm.now();
        drop(firm);
        firm = Firm::open_in(&place, Some(now))?;
        let after = dump(&mut firm)?;
        if is_open && after != last {
            whole = whole.saturating_add(1);
        } else {
            assert!(after == last, "seed {seed}, stop {stop}: something is lost");
        }
        firm.look(|tx| books::hold(tx, false))?;
        firm.db.audit()?;
    }
    assert!(
        whole > 0,
        "no step was cut off between its last byte and the answer"
    );
    drop(firm);
    std::fs::remove_dir_all(&place)?;
    Ok(())
}

#[test]
fn a_machine_that_stops_again_and_again() -> Res<()> {
    stop_and_go(31, 12)
}

#[test]
fn another_machine_that_stops_again_and_again() -> Res<()> {
    stop_and_go(32, 12)
}
