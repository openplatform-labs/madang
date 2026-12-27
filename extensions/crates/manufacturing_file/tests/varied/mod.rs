//! A thousand requests that fail, no two of them the same: broken files, values that don't belong there, and messages
//! that no screen would send. After each one the data is as it was.

use super::*;
use mbase::Json;
use std::collections::BTreeSet;
use std::io::{self, Write};

const FILES: usize = 400;
const VALUES: usize = 300;
const MESSAGES: usize = 300;

/// The same numbers on every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let high = usize::try_from(self.0.checked_shr(33).unwrap_or(0)).unwrap_or(0);
        high.checked_rem(below.max(1)).unwrap_or(0)
    }
}

fn number(no: usize) -> i64 {
    i64::try_from(no).unwrap_or(i64::MAX)
}

fn is_piece(letter: char) -> bool {
    !letter.is_alphanumeric() && letter != '_'
}

/// The file of the module with one or two changes that somebody could make by mistake, and some that nobody would.
fn broken(dice: &mut Dice) -> String {
    let mut lines: Vec<String> = PACKAGE.lines().map(|line| line.to_string()).collect();
    let at = dice.roll(lines.len());
    let other = dice.roll(lines.len());
    let line = lines.get(at).cloned().unwrap_or_default();
    let letters: Vec<char> = line.chars().collect();
    let place = dice.roll(letters.len());
    let times = dice.roll(3_000).saturating_add(100);
    let new = match dice.roll(10) {
        0 => {
            lines.truncate(at);
            letters.iter().take(place).collect()
        }
        1 => String::new(),
        2 => format!("{line}\n{line}"),
        3 => format!("{}{}", " ".repeat(dice.roll(9)), line.trim_start()),
        4 => {
            let odd = ['(', ')', '"', '.', ',', '\t', '\u{0}', '가', '9', '-'];
            let odd = odd.get(dice.roll(odd.len())).copied().unwrap_or('(');
            let mut letters = letters.clone();
            if let Some(letter) = letters.get_mut(place) {
                *letter = odd;
            }
            letters.into_iter().collect()
        }
        5 => lines.get(other).cloned().unwrap_or_default(),
        6 => format!("{line} {}1{}", "(".repeat(times), ")".repeat(times)),
        7 => format!("{line} {}1", "1 + ".repeat(times)),
        8 => {
            let words: Vec<&str> = line.split(is_piece).filter(|it| !it.is_empty()).collect();
            let word = words.get(dice.roll(words.len())).copied().unwrap_or("this");
            line.replacen(word, &format!("{word}_{}", dice.roll(1_000)), 1)
        }
        _ => format!("{line}{}", "가".repeat(times)),
    };
    if let Some(line) = lines.get_mut(at) {
        *line = new;
    } else {
        lines.push(new);
    }
    lines.join("\n")
}

/// What still loads has to work or to refuse, and leaves the books right.
fn tried(app: App) -> Res<bool> {
    // A change can leave out what the first records need, such as a group.
    let Ok(f) = setup(app, &[(12, 1250)], 6) else {
        return Ok(false);
    };
    let before = dump(&f.app)?;
    let is_done = review(&f).and_then(|args| finish(&f, &args)).is_ok();
    if !is_done {
        assert_eq!(dump(&f.app)?, before);
    }
    f.app.run(&Ctx::system(), check::invariants)?;
    Ok(is_done)
}

#[test]
fn four_hundred_broken_files_are_refused_with_messages() -> Res<()> {
    let names = standard::names_of(standard::MODULES)?;
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let mut dice = Dice(20_261_227);
    let (mut seen, mut refused, mut taken) = (BTreeSet::new(), 0usize, 0usize);
    let (mut worked, mut tries) = (0usize, 0usize);
    while refused < FILES {
        let text = broken(&mut dice);
        if text.trim() == PACKAGE.trim() || !seen.insert(to_hex(&sha256(text.as_bytes()))) {
            continue;
        }
        match declare::load(&base, std::slice::from_ref(&text)) {
            Err(faults) => {
                assert!(!faults.is_empty());
                refused = refused.saturating_add(1);
            }
            Ok((registry, channels)) => {
                taken = taken.saturating_add(1);
                // Each one takes a while to open.
                if taken.checked_rem(4) == Some(0) {
                    tries = tries.saturating_add(1);
                    // It may also say no at the start, when a first record lacks something.
                    let Ok(app) = open_with(registry, channels, None) else {
                        continue;
                    };
                    if tried(app)? {
                        worked = worked.saturating_add(1);
                    }
                }
            }
        }
    }
    writeln!(
        io::stderr(),
        "잘못된 파일 {refused}개 거절. 읽힌 변형 {taken}개 가운데 {tries}개를 열어 {worked}개가 완료됨"
    )?;
    assert!(worked > 0);
    Ok(())
}

/// The value itself, and who writes it where.
struct Wrong {
    who: i64,
    model: &'static str,
    id: i64,
    values: Vals,
}

fn wrong_values(f: &Fixture, raw_line: i64, no: usize) -> Wrong {
    let far = number(no).saturating_add(7_000_000);
    let below = number(no).saturating_neg();
    let day = format!("20{:02}-01-15", no.checked_rem(80).unwrap_or(0));
    let day = mbase::Date::parse(&day).map_or(Value::Null, Value::Date);
    let work = |who: i64, values: Vals| Wrong {
        who,
        model: WORK,
        id: f.work,
        values,
    };
    let bom = |who: i64, values: Vals| Wrong {
        who,
        model: BOM,
        id: f.bom,
        values,
    };
    match no.checked_rem(10).unwrap_or(0) {
        0 => bom(f.manager, vals! { "product_qty" => below }),
        1 => Wrong {
            who: f.manager,
            model: MATERIAL,
            id: raw_line,
            values: vals! { "quantity" => below },
        },
        2 => bom(f.clerk, vals! { "product_qty" => far }),
        3 => work(
            f.buyer,
            vals! { "name" => format!("남의 지시 {no}").as_str() },
        ),
        4 => work(
            f.clerk,
            vals! { "done_date" => day, "name" => format!("날짜 {no}").as_str() },
        ),
        5 => work(f.clerk, vals! { "bom_id" => far }),
        6 => work(f.manager, vals! { "warehouse_id" => far }),
        7 => bom(f.manager, vals! { "clearing_account_id" => far }),
        8 => work(
            f.clerk,
            vals! { "state" => "done", "name" => format!("완료 {no}").as_str() },
        ),
        _ => work(f.clerk, vals! { "state" => format!("상태 {no}").as_str() }),
    }
}

#[test]
fn three_hundred_wrong_values_change_nothing() -> Res<()> {
    let f = fixture()?;
    let raw_line = f.app.run(&Ctx::system(), |tx| {
        one(&tx.links(BOM, f.bom, "material_ids")?)
    })?;
    let seen = review(&f)?;
    let before = dump(&f.app)?;
    for no in 0..VALUES {
        let result = if no.checked_rem(3) == Some(0) {
            // More than there is, so the goods that went out first have to come back.
            let used = number(no).saturating_add(13);
            f.app.run(&Ctx::system(), |tx| {
                tx.write(MATERIAL, &[raw_line], vals! { "quantity" => used })?;
                let args = match tx.run_action(WORK, REVIEW, &[f.work], &Vals::new())? {
                    Outcome::Dialog { args, .. } => args,
                    _ => return Ok(()),
                };
                tx.run_action(WORK, FINISH, &[f.work], &args).map(|_| ())
            })
        } else if no.checked_rem(3) == Some(1) {
            let wrong = wrong_values(&f, raw_line, no);
            f.app.run(&Ctx::user(wrong.who), |tx| {
                // As a form does it. `write` is for code, which may fill fields that are read-only.
                let seen = tx.int(wrong.model, wrong.id, "write_seq")?;
                tx.save(wrong.model, Some(wrong.id), seen, wrong.values)
                    .map(|_| ())
            })
        } else {
            // What was looked at, but with one number changed on the way.
            let mut args = seen.clone();
            let mut rows: Vec<Vals> = args.rows("review_kept").into_iter().cloned().collect();
            let place = no.checked_rem(rows.len().max(1)).unwrap_or(0);
            if let Some(row) = rows.get_mut(place) {
                row.put(
                    &format!("{}.0", no.checked_rem(5).unwrap_or(0)),
                    number(no).saturating_add(10_000_000),
                );
            }
            let rows: Vec<Cmd> = rows.into_iter().map(Cmd::Create).collect();
            args.put("review_kept", rows);
            finish(&f, &args).map(|_| ())
        };
        // For its own reason, and not because the test got something else wrong.
        match result {
            Err(Error::Bug(text) | Error::Conflict(text)) => panic!("{no}: {text}"),
            Err(_) => {}
            Ok(()) => panic!("{no}: it was let in"),
        }
        assert_eq!(dump(&f.app)?, before, "{no}");
    }
    run(&f)
}

fn odd(no: usize) -> Json {
    match no {
        0 => Json::Null,
        1 => Json::from(""),
        2 => Json::from("없는 것"),
        3 => Json::from("-1"),
        4 => Json::from(i64::MAX),
        5 => Json::from("9".repeat(5_000).as_str()),
        6 => Json::Arr(vec![Json::from("1"), Json::Null]),
        7 => Json::obj(vec![("dialog", Json::from("1"))]),
        8 => Json::from(true),
        _ => Json::from("../../form/res.users/1"),
    }
}

/// Messages that no screen sends, while a real dialog is open.
#[test]
fn three_hundred_made_up_messages_do_nothing() -> Res<()> {
    let f = fixture()?;
    let mut worker = Browser::of(&f.app, f.clerk)?;
    worker.visit(&format!("form/{WORK}/{}", f.work))?;
    worker.press("main", "run_finish", "action", &[])?;
    let event = worker
        .component("dialog", "run_finish_confirm")
        .and_then(|it| it.path("/action/event/context/dialog"))
        .cloned();
    let real = need(event, "대화상자의 번호")?;
    let mut stranger = Browser::of(&f.app, f.buyer)?;
    let names = [
        "dialog.submit",
        "form.save",
        "form.edit",
        "form.change",
        "list.open",
    ];
    // The first form makes the key for all forms.
    let edited = Browser::of(&f.app, f.clerk)?.act(
        "form.edit",
        Json::obj(vec![(
            "here",
            Json::from(format!("form/{WORK}/{}", f.work).as_str()),
        )]),
    );
    edited?;
    let before = dump(&f.app)?;
    let mut seen = BTreeSet::new();
    let mut no = 0usize;
    while seen.len() < MESSAGES {
        let part = |by: usize| no.checked_div(by).unwrap_or(0).checked_rem(10).unwrap_or(0);
        let (dialog, action) = (part(1), part(10));
        let name = names
            .get(no.checked_div(100).unwrap_or(0).checked_rem(5).unwrap_or(0))
            .copied()
            .unwrap_or("dialog.submit");
        no = no.saturating_add(1);
        // Somebody else sends the number of the real dialog, and its owner sends another action with it.
        let (is_real, is_own) = (dialog < 2, dialog != 0);
        let context = Json::obj(vec![
            (
                "here",
                Json::from(format!("form/{WORK}/{}", f.work).as_str()),
            ),
            ("dialog", if is_real { real.clone() } else { odd(dialog) }),
            (
                "action",
                if is_real && !is_own {
                    Json::from(FINISH)
                } else {
                    odd(action)
                },
            ),
            ("id", odd(action)),
        ]);
        if !seen.insert(format!("{name} {is_own} {context}")) {
            continue;
        }
        let sender = if is_own { &mut worker } else { &mut stranger };
        // A refusal is an answer too. What counts is what stays.
        let _ = sender.act(name, context);
        assert_eq!(dump(&f.app)?, before, "{name} {dialog} {action}");
    }
    // Everybody can go on working.
    let mut worker = Browser::of(&f.app, f.clerk)?;
    worker.visit(&format!("form/{WORK}/{}", f.work))?;
    worker.press("main", "run_finish", "action", &[])?;
    worker.press("dialog", "run_finish_confirm", "action", &[])?;
    f.app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.text(WORK, f.work, "state")?, "done");
        check::invariants(tx)
    })
}

/// Everything that the worker gets to see from the list to the finished order, with its numbers.
fn seen_by_worker(price: i64) -> Res<String> {
    let f = setup(open_file(&[])?, &[(12, price)], 6)?;
    let mut worker = Browser::of(&f.app, f.clerk)?;
    let mut seen = worker.visit(&format!("list/{WORK}"))?;
    seen.extend(worker.visit(&format!("form/{WORK}/{}", f.work))?);
    seen.extend(worker.press("main", "run_finish", "action", &[])?);
    seen.extend(worker.press("dialog", "run_finish_confirm", "action", &[])?);
    seen.extend(worker.visit(&format!("form/{WORK}/{}", f.work))?);
    let transfers = f
        .app
        .run(&Ctx::system(), |tx| tx.links(WORK, f.work, "transfer_ids"))?;
    assert_eq!(transfers.len(), 2);
    for id in transfers {
        seen.extend(worker.visit(&format!("form/{}/{id}", transfer::MODEL))?);
    }
    for product in [f.raw, f.product] {
        seen.extend(worker.visit(&format!("form/{PRODUCT}/{product}"))?);
    }
    Ok(Json::Arr(seen).to_string())
}

#[test]
fn a_worker_sees_the_same_whatever_the_material_has_cost() -> Res<()> {
    // Dialogs and forms have numbers of their own, so the two may differ in nothing but those.
    let (cheap, dear) = (seen_by_worker(1_250)?, seen_by_worker(98_765)?);
    let plain = |text: &str| text.replace(',', "");
    for amount in ["98765", "592590", "197530", "1185180"] {
        assert!(!plain(&dear).contains(amount), "{amount}");
    }
    assert_eq!(cheap.len(), dear.len());
    let differing = cheap.chars().zip(dear.chars()).filter(|(a, b)| a != b);
    assert_eq!(differing.count(), 0);
    Ok(())
}
