//! Questions before an action.

use crate::deal::{MODULE, Office};
use crate::hands::Hands;
use mbase::{Dec, Error, Json, Res};
use mkernel::*;
use mui::place::Place;
use mui::testing::Browser;
use mui::{AskedRow, Button, DialogView, Module, Param, Screens};

fn waiting(office: &Office) -> Res<Browser<'_>> {
    office.meanwhile(|tx| tx.set("deal.order", office.order, "state", "open"))?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    browser.press_button("run_finish")?;
    Ok(browser)
}

fn dialog(browser: &Browser, path: &str) -> String {
    browser
        .data("dialog", path)
        .as_str()
        .unwrap_or("")
        .to_string()
}

#[test]
fn the_answers_go_to_the_action() -> Res<()> {
    let office = Office::new()?;
    let mut browser = waiting(&office)?;
    assert!(browser.has("dialog"));
    browser.put("dialog", "/answers/boxes", Json::from("1,200"));
    browser.put("dialog", "/answers/word", Json::from("잘 가십시오"));
    browser.press("dialog", "run_finish", "action", &[])?;
    assert!(!browser.has("dialog"));
    assert_eq!(browser.text("/badge/text"), "완료");
    let log = browser.data("main", "/log").to_string();
    assert!(log.contains("상자 1200개"), "{log}");
    assert_eq!(
        office.value(office.order, "note")?,
        Value::from("잘 가십시오")
    );
    browser.save(env!("CARGO_TARGET_TMPDIR"), "form_dialog")
}

/// Its own action takes the new answer and leaves the rest to the first one.
fn finish_sealed(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    tx.write("deal.order", ids, vals! { "seal" => args.text("seal") })?;
    tx.run_action("deal.order", "finish", ids, args)
}

const SEALS: Module = Module {
    models: |b: &mut Builder| {
        b.extend("deal.order")
            .field("seal", text("봉인 번호"))
            .action(Action::new("finish_sealed", "완료", finish_sealed))
            .done()
    },
    screens: |s: &mut Screens| {
        s.change_dialog("deal.finish", |dialog| {
            dialog
                .param(Param::text("seal", "봉인 번호").required())
                .run("finish_sealed", "완료")
        });
        s.change_form("deal.order", |form| form.hide("finish_sealed"));
    },
    admin: mui::no_screens,
};

#[test]
fn a_later_module_asks_for_more() -> Res<()> {
    let office = Office::with(&[MODULE, SEALS])?;
    let mut browser = waiting(&office)?;
    browser.put("dialog", "/answers/boxes", Json::from("1"));
    browser.press("dialog", "run_finish_sealed", "action", &[])?;
    assert_eq!(
        dialog(&browser, "/errors/seal"),
        "'봉인 번호'을(를) 입력하십시오."
    );
    browser.put("dialog", "/answers/seal", Json::from("A-7"));
    browser.press("dialog", "run_finish_sealed", "action", &[])?;
    assert_eq!(browser.text("/badge/text"), "완료");
    assert_eq!(office.value(office.order, "seal")?, Value::from("A-7"));
    assert!(browser.component("main", "run_finish_sealed").is_none());
    Ok(())
}

const RUSH: Module = Module {
    models: |b: &mut Builder| {
        b.extend("deal.order")
            .field("courier", text("택배사"))
            .before("finish", keep_courier)
            .done()
    },
    screens: |s: &mut Screens| {
        s.change_dialog("deal.finish", |dialog| {
            let is_rush = || field("is_rush").eq(true);
            dialog
                .title_when(is_rush(), "급한 주문을 마칩니다")
                .param(Param::text("courier", "택배사").required().when(is_rush()))
                .note_for_many("모두 같은 상자에 담습니다.")
        });
    },
    admin: mui::no_screens,
};

fn keep_courier(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let courier = tx.args().value("courier");
    tx.write("deal.order", ids, vals! { "courier" => courier })
}

#[test]
fn it_asks_what_the_record_is_about() -> Res<()> {
    let office = Office::with(&[MODULE, RUSH])?;
    let title = |browser: &Browser| {
        let root = browser.component("dialog", "root");
        root.map(|it| it.to_string()).unwrap_or_default()
    };
    let mut browser = waiting(&office)?;
    assert!(title(&browser).contains("주문을 마칩니다"));
    assert!(!title(&browser).contains("급한"));
    assert!(!title(&browser).contains("같은 상자"));
    assert!(browser.component("dialog", "courier").is_none());
    // An answer to what it didn't ask isn't taken.
    browser.put("dialog", "/answers/courier", Json::from("빠른배송"));
    browser.put("dialog", "/answers/boxes", Json::from("1"));
    browser.press("dialog", "run_finish", "action", &[])?;
    assert_eq!(browser.text("/badge/text"), "완료");
    assert_eq!(office.value(office.order, "courier")?, Value::Null);

    let office = Office::with(&[MODULE, RUSH])?;
    office.meanwhile(|tx| {
        let vals = vals! { "is_rush" => true, "reason" => "행사", "state" => "open" };
        tx.write("deal.order", &[office.order], vals)
    })?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    browser.press_button("run_finish")?;
    assert!(title(&browser).contains("급한 주문을 마칩니다"));
    assert!(browser.component("dialog", "courier").is_some());
    browser.put("dialog", "/answers/boxes", Json::from("1"));
    browser.press("dialog", "run_finish", "action", &[])?;
    assert_eq!(
        dialog(&browser, "/errors/courier"),
        "'택배사'을(를) 입력하십시오."
    );
    browser.put("dialog", "/answers/courier", Json::from("빠른배송"));
    browser.press("dialog", "run_finish", "action", &[])?;
    assert_eq!(
        office.value(office.order, "courier")?,
        Value::from("빠른배송")
    );
    Ok(())
}

/// The courier is asked for while the order goes by post.
const WAYS: Module = Module {
    models: |b: &mut Builder| {
        b.extend("deal.order")
            .field("courier", text("택배사"))
            .before("finish", keep_courier)
            .done()
    },
    screens: |s: &mut Screens| {
        s.change_dialog("deal.finish", |dialog| {
            let ways = [("truck", "화물"), ("post", "택배")];
            dialog
                .param(Param::choice("way", "운송", &ways).required())
                .param(
                    Param::text("courier", "택배사")
                        .required()
                        .only_for("way", "post"),
                )
        });
    },
    admin: mui::no_screens,
};

#[test]
fn a_question_that_depends_on_a_choice_waits_for_it() -> Res<()> {
    let office = Office::with(&[MODULE, WAYS])?;
    let mut browser = waiting(&office)?;
    let frame = browser.component("dialog", "courier_frame").unwrap();
    assert_eq!(frame.get("shownFor"), Some(&Json::from("post")));
    browser.put("dialog", "/answers/boxes", Json::from("1"));
    browser.put("dialog", "/answers/way", Json::from("post"));
    browser.press("dialog", "run_finish", "action", &[])?;
    assert_eq!(
        dialog(&browser, "/errors/courier"),
        "'택배사'을(를) 입력하십시오."
    );
    // Its answer is out of sight now, so it is neither missing nor taken.
    browser.put("dialog", "/answers/courier", Json::from("빠른배송"));
    browser.put("dialog", "/answers/way", Json::from("truck"));
    browser.press("dialog", "run_finish", "action", &[])?;
    assert_eq!(browser.text("/badge/text"), "완료");
    assert_eq!(office.value(office.order, "courier")?, Value::Null);
    Ok(())
}

/// Nothing but a hook: the button and the action stay those of the first module.
fn keep_weight(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let weight = tx.args().value("weight");
    tx.write("deal.order", ids, vals! { "weight" => weight })
}

const WEIGHTS: Module = Module {
    models: |b: &mut Builder| {
        b.extend("deal.order")
            .field("weight", integer("무게"))
            .before("finish", keep_weight)
            .done()
    },
    screens: |s: &mut Screens| {
        s.change_dialog("deal.finish", |dialog| {
            dialog.param(Param::number("weight", "무게", 0))
        });
    },
    admin: mui::no_screens,
};

#[test]
fn a_hook_of_a_later_module_sees_the_answers() -> Res<()> {
    let office = Office::with(&[MODULE, WEIGHTS])?;
    let mut browser = waiting(&office)?;
    browser.put("dialog", "/answers/boxes", Json::from("1"));
    browser.put("dialog", "/answers/weight", Json::from("1,300"));
    browser.press("dialog", "run_finish", "action", &[])?;
    assert_eq!(browser.text("/badge/text"), "완료");
    assert_eq!(office.value(office.order, "weight")?, Value::from(1300));
    Ok(())
}

#[test]
fn wrong_answers_keep_it_open() -> Res<()> {
    let office = Office::new()?;
    let mut browser = waiting(&office)?;
    browser.press("dialog", "run_finish", "action", &[])?;
    assert_eq!(
        dialog(&browser, "/errors/boxes"),
        "'상자'을(를) 입력하십시오."
    );
    browser.put("dialog", "/answers/word", Json::from("남길 말"));
    browser.put("dialog", "/answers/boxes", Json::from("많이"));
    browser.press("dialog", "run_finish", "action", &[])?;
    assert_eq!(
        dialog(&browser, "/errors/boxes"),
        "숫자로 입력하십시오. 예: 1,000"
    );
    assert_eq!(dialog(&browser, "/answers/word"), "남길 말");
    // The action itself refuses this one.
    browser.put("dialog", "/answers/boxes", Json::from("-1"));
    browser.press("dialog", "run_finish", "action", &[])?;
    assert_eq!(
        dialog(&browser, "/notice"),
        "상자는 0보다 작을 수 없습니다."
    );
    assert_eq!(dialog(&browser, "/errors/boxes"), "");
    assert_eq!(office.value(office.order, "state")?, Value::from("open"));
    browser.put("dialog", "/answers/boxes", Json::from("0"));
    browser.press("dialog", "run_finish", "action", &[])?;
    assert_eq!(office.value(office.order, "state")?, Value::from("done"));
    browser.save(env!("CARGO_TARGET_TMPDIR"), "form_dialog_errors")
}

/// Refuses with an error of the kind that the word asks for.
fn refuse(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let text = match args.text("word").as_str() {
        "이름" => "'남길 말'은 이미 쓴 말입니다.",
        "둘" => "'상자'와 '남길 말'이 맞지 않습니다.",
        "없음" => "'봉투'가 없습니다.",
        "같음" => "'수량'은 1부터입니다.",
        "표" => "'무게'가 너무 큽니다.",
        "빈 줄" => {
            let line = vals! { "order_id" => ids.first().copied(), "price" => 1 };
            tx.create("deal.line", line)?;
            return Ok(Outcome::Done);
        }
        _ => return Ok(Outcome::Done),
    };
    Err(Error::Invalid(text.to_string()))
}

const PICKY: Module = Module {
    models: |b: &mut Builder| {
        b.extend("deal.order")
            .action(Action::new("refuse", "거절", refuse))
            .done()
    },
    screens: |s: &mut Screens| {
        let columns = vec![
            Param::text("item", "품목"),
            Param::number("mass", "무게", 0),
        ];
        s.dialog(
            DialogView::new("deal.refuse", "거절합니다", "deal.order")
                .param(Param::number("boxes", "상자", 0))
                .param(Param::text("word", "남길 말"))
                .param(Param::text("name", "내용"))
                .param(Param::number("one", "수량", 0))
                .param(Param::number("other", "수량", 0))
                .param(Param::table("rows", "줄", columns))
                .run("refuse", "거절"),
        );
        s.button("deal.order", "refuse", Button::new().asks("deal.refuse"));
    },
    admin: mui::no_screens,
};

#[test]
fn an_error_that_names_an_answer_marks_it() -> Res<()> {
    let office = Office::with(&[MODULE, PICKY])?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    browser.press_button("run_refuse")?;
    let mut refused = |word: &str| -> Res<(String, String)> {
        browser.put("dialog", "/answers/word", Json::from(word));
        browser.press("dialog", "run_refuse", "action", &[])?;
        let errors = browser.data("dialog", "/errors").to_string();
        Ok((errors, dialog(&browser, "/notice")))
    };
    let marked = "표시한 곳을 고쳐 주십시오.".to_string();
    let first = "{\"word\":\"'남길 말'은 이미 쓴 말입니다.\"}".to_string();
    assert_eq!(refused("이름")?, (first, marked.clone()));
    // The error of the action before goes away, and the one that is named first counts.
    let both = "{\"boxes\":\"'상자'와 '남길 말'이 맞지 않습니다.\"}".to_string();
    assert_eq!(refused("둘")?, (both, marked.clone()));
    let table = "{\"rows\":\"'무게'가 너무 큽니다.\"}".to_string();
    assert_eq!(refused("표")?, (table, marked.clone()));
    // What the kernel misses is marked where it is empty.
    let (errors, notice) = refused("빈 줄")?;
    assert_eq!(errors, "{\"name\":\"'내용'을(를) 입력하십시오.\"}");
    assert_eq!(notice, marked);
    // A name that is nowhere, or in two places, marks nothing.
    let nowhere = ("{}".to_string(), "'봉투'가 없습니다.".to_string());
    assert_eq!(refused("없음")?, nowhere);
    let twice = ("{}".to_string(), "'수량'은 1부터입니다.".to_string());
    assert_eq!(refused("같음")?, twice);
    Ok(())
}

/// "취소" beside an action such as "주문 취소" doesn't say which of the two cancels what.
#[test]
fn the_way_back_has_one_name() -> Res<()> {
    let office = Office::new()?;
    let browser = waiting(&office)?;
    let back = browser.component("dialog", "cancel").unwrap();
    assert_eq!(back.str("label")?, "돌아가기");
    Ok(())
}

#[test]
fn a_dialog_runs_once() -> Res<()> {
    let office = Office::new()?;
    let mut browser = waiting(&office)?;
    browser.put("dialog", "/answers/boxes", Json::from("1"));
    let button = browser.component("dialog", "run_finish").unwrap();
    let context = button.path("/action/event/context").unwrap().clone();
    browser.press("dialog", "run_finish", "action", &[])?;
    // The first dialog is over, also for somebody who has it in another tab.
    office.meanwhile(|tx| tx.set("deal.order", office.order, "state", "open"))?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    browser.press_button("run_finish")?;
    browser.act("dialog.submit", context)?;
    assert_eq!(
        dialog(&browser, "/notice"),
        "대화상자가 오래되었습니다. 닫고 다시 여십시오."
    );
    assert_eq!(office.value(office.order, "state")?, Value::from("open"));
    Ok(())
}

#[test]
fn an_action_that_is_no_longer_possible() -> Res<()> {
    let office = Office::new()?;
    let mut browser = waiting(&office)?;
    office.meanwhile(|tx| tx.set("deal.order", office.order, "state", "cancel"))?;
    browser.put("dialog", "/answers/boxes", Json::from("1"));
    browser.press("dialog", "run_finish", "action", &[])?;
    assert!(
        dialog(&browser, "/notice").contains("할 수 없습니다"),
        "{}",
        dialog(&browser, "/notice")
    );
    assert_eq!(dialog(&browser, "/answers/boxes"), "1");
    office.meanwhile(|tx| {
        tx.delete("deal.order", &[office.order]).or_else(|_| {
            tx.set("deal.order", office.order, "state", "draft")?;
            tx.delete("deal.order", &[office.order])
        })
    })?;
    browser.press("dialog", "run_finish", "action", &[])?;
    assert!(browser.has("dialog"));
    assert!(!dialog(&browser, "/notice").is_empty());
    Ok(())
}

#[test]
fn a_form_is_saved_before_the_dialog_opens() -> Res<()> {
    let office = Office::new()?;
    office.meanwhile(|tx| tx.set("deal.order", office.order, "state", "open"))?;
    let mut browser = office.editing()?;
    browser.write("title", "고친 제목")?;
    browser.press_button("run_finish")?;
    assert!(browser.has("dialog"));
    // Closing the dialog leaves the saved record.
    assert_eq!(
        office.value(office.order, "title")?,
        Value::from("고친 제목")
    );
    browser.press("dialog", "cancel", "action", &[])?;
    assert!(!browser.has("dialog"));
    assert!(browser.component("main", "edit").is_some());
    assert_eq!(office.value(office.order, "state")?, Value::from("open"));
    Ok(())
}

#[test]
fn only_its_own_buttons_run() -> Res<()> {
    let office = Office::new()?;
    let mut browser = waiting(&office)?;
    let button = browser.component("dialog", "run_finish").unwrap();
    let number = button.path("/action/event/context/dialog").unwrap().clone();
    let submit = |dialog: Json, action: &str| {
        Json::obj(vec![
            ("here", Json::from("form/deal.order/1")),
            ("dialog", dialog),
            ("action", Json::from(action)),
        ])
    };
    browser.act("dialog.submit", submit(number, "cancel"))?;
    browser.act("dialog.submit", submit(Json::from("999"), "finish"))?;
    assert_eq!(office.value(office.order, "state")?, Value::from("open"));
    Ok(())
}

/// Corrects the quantities of the lines of an order. The rows say which ones.
fn recount(tx: &mut Tx, _: &[i64], args: &Vals) -> Res<Outcome> {
    for row in args.rows("rows") {
        let line = row.int("id")?;
        tx.set("deal.line", line, "qty", row.dec("qty")?)?;
    }
    Ok(Outcome::Done)
}

fn lines_of(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let mut rows = Vec::new();
    for id in ids {
        for line in tx.links("deal.order", *id, "line_ids")? {
            let name = tx.text("deal.line", line, "name")?;
            let qty = tx.dec("deal.line", line, "qty")?;
            rows.push(Cmd::Create(
                vals! { "id" => line, "name" => name, "qty" => qty },
            ));
        }
    }
    Ok(vals! { "rows" => rows })
}

const COUNTING: Module = Module {
    models: |b: &mut Builder| {
        b.extend("deal.order")
            .action(Action::new("recount", "수량 고치기", recount))
            .done()
    },
    screens: |s: &mut Screens| {
        let columns = vec![Param::text("name", "품목"), Param::number("qty", "수량", 0)];
        s.dialog(
            DialogView::new("deal.recount", "수량 고치기", "deal.order")
                .param(Param::table("rows", "품목", columns))
                .prefill(lines_of)
                .run("recount", "고치기"),
        );
        s.button("deal.order", "recount", Button::new().asks("deal.recount"));
    },
    admin: mui::no_screens,
};

#[test]
fn the_rows_of_a_dialog_are_those_that_it_was_opened_with() -> Res<()> {
    let office = Office::with(&[MODULE, COUNTING])?;
    let foreign = office.meanwhile(|tx| {
        let line = vals! { "name" => "남의 것", "price" => 1 };
        let order = vals! { "partner_id" => office.park, "line_ids" => vec![Cmd::Create(line)] };
        let order = tx.create("deal.order", order)?;
        Ok(tx.links("deal.order", order, "line_ids")?[0])
    })?;
    let quantity = |line: i64| office.meanwhile(|tx| tx.dec("deal.line", line, "qty"));
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    browser.press_button("run_recount")?;
    let rows = browser
        .data("dialog", "/answers/rows")
        .as_arr()
        .unwrap()
        .to_vec();
    let mine = office.meanwhile(|tx| tx.links("deal.order", office.order, "line_ids"))?[0];
    // The name only tells which row it is; the cursor starts at what is asked.
    let table = browser.component("dialog", "rows").unwrap();
    let columns = table.get("columns").and_then(Json::as_arr).unwrap();
    let locked = |column: &Json| column.get("readonly").and_then(Json::as_bool);
    assert_eq!(locked(&columns[0]), Some(true));
    assert_ne!(locked(&columns[1]), Some(true));

    let mut stolen = rows.clone();
    stolen[0] = Json::parse(&rows[0].to_string().replacen(
        &format!("\"{mine}\""),
        &format!("\"{foreign}\""),
        1,
    ))?;
    let mut twice = rows.clone();
    twice.push(rows[0].clone());
    for wrong in [stolen, twice, rows[..1].to_vec()] {
        browser.put("dialog", "/answers/rows", Json::Arr(wrong));
        browser.press("dialog", "run_recount", "action", &[])?;
        assert!(browser.has("dialog"));
        assert_eq!(
            dialog(&browser, "/notice"),
            "대화상자가 오래되었습니다. 닫고 다시 여십시오."
        );
    }
    assert_eq!(quantity(foreign)?, Dec::from(1));

    browser.put("dialog", "/answers/rows", Json::Arr(rows));
    browser.put("dialog", "/answers/rows/0/cells/qty", Json::from("7"));
    browser.press("dialog", "run_recount", "action", &[])?;
    assert!(!browser.has("dialog"));
    assert_eq!(quantity(mine)?, Dec::from(7));
    Ok(())
}

/// One row for each half of a line, as if it lay in two places. What belongs to nobody can't be split.
fn halves(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let mut rows = Vec::new();
    for id in ids {
        for line in tx.links("deal.order", *id, "line_ids")? {
            let name = tx.text("deal.line", line, "name")?;
            for (place, half) in [("창고", 2), ("매장", 1)] {
                let cells = vals! { "name" => name.as_str(), "place" => place, "qty" => half };
                let row = AskedRow::new(line, cells).codes(&["880001".to_string(), String::new()]);
                rows.push(match place {
                    "창고" => row.single().cmd(),
                    _ => row.locks(&["place"]).whole().cmd(),
                });
            }
        }
    }
    Ok(vals! { "rows" => rows })
}

/// Writes what it was told into the note of the order.
fn note_down(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let mut told = Vec::new();
    for row in args.rows("rows") {
        let is_first =
            args.rows("rows").first().map(|first| first.int("id")) == Some(row.int("id"));
        let line = if is_first { "first" } else { "other" };
        told.push(format!("{line} {} {}", row.text("place"), row.dec("qty")?));
    }
    tx.write("deal.order", ids, vals! { "note" => told.join(", ") })?;
    Ok(Outcome::Done)
}

const HALVING: Module = Module {
    models: |b: &mut Builder| {
        b.extend("deal.order")
            .action(Action::new("halve", "나누어 적기", note_down))
            .done()
    },
    screens: |s: &mut Screens| {
        let columns = vec![
            Param::text("name", "품목"),
            Param::text("place", "곳")
                .placeholder("예: 창고")
                .help("물건이 있는 곳입니다."),
            Param::number("there", "있는 수량", 0).readonly(),
            Param::text("secret", "사유").when(field("state").eq("done")),
            Param::number("qty", "수량", 0),
        ];
        s.dialog(
            DialogView::new("deal.halve", "나누어 적기", "deal.order")
                .param(Param::table("rows", "품목", columns).splits())
                .prefill(halves)
                .run("halve", "적기"),
        );
        s.button("deal.order", "halve", Button::new().asks("deal.halve"));
    },
    admin: mui::no_screens,
};

#[test]
fn a_row_can_be_split_but_not_one_that_is_whole() -> Res<()> {
    let office = Office::with(&[MODULE, HALVING])?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    browser.press_button("run_halve")?;
    let table = browser.component("dialog", "rows").unwrap();
    assert_eq!(table.get("canSplit").and_then(Json::as_bool), Some(true));
    let columns = table.get("columns").and_then(Json::as_arr).unwrap();
    let fields: Vec<&str> = columns.iter().map(|it| it.str("field").unwrap()).collect();
    assert_eq!(fields, ["name", "place", "there", "qty"], "not the reason");
    assert_eq!(columns[1].str("placeholder")?, "예: 창고");
    assert_eq!(columns[1].str("help")?, "물건이 있는 곳입니다.");
    assert_eq!(
        columns[2].get("readonly").and_then(Json::as_bool),
        Some(true)
    );

    let rows = browser.data("dialog", "/answers/rows");
    let rows = rows.as_arr().unwrap().to_vec();
    let line = rows[0].str("id")?.to_string();
    assert_eq!(
        rows[1].str("id")?,
        format!("{line}+1"),
        "one line, two rows"
    );
    let marks = |row: &Json| {
        let is = |name: &str| row.get(name).and_then(Json::as_bool) == Some(true);
        let list = |name: &str| row.get(name).map(|it| it.to_string()).unwrap_or_default();
        (is("single"), is("fixed"), list("readonly"), list("codes"))
    };
    let codes = "[\"880001\"]".to_string();
    assert_eq!(marks(&rows[0]), (true, false, String::new(), codes.clone()));
    assert_eq!(
        marks(&rows[1]),
        (false, true, "[\"place\"]".to_string(), codes)
    );

    let split = |of: &str| {
        let row =
            format!(r#"{{"id":"new_1","of":"{of}","cells":{{"name":"","place":"차","qty":"5"}}}}"#);
        Json::parse(&row)
    };
    let with = |new: Json| {
        let mut rows = rows.clone();
        rows.insert(1, new);
        Json::Arr(rows)
    };
    let whole = format!("{line}+1");
    for wrong in [
        with(split(&whole)?),
        with(split("99999")?),
        with(split("")?),
    ] {
        browser.put("dialog", "/answers/rows", wrong);
        browser.press("dialog", "run_halve", "action", &[])?;
        assert!(browser.has("dialog"));
        assert!(dialog(&browser, "/notice").contains("오래되었습니다"));
    }
    browser.put("dialog", "/answers/rows", with(split(&line)?));
    browser.press("dialog", "run_halve", "action", &[])?;
    assert!(!browser.has("dialog"));
    let note = office.value(office.order, "note")?;
    let Value::Text(note) = note else {
        panic!("{note:?}");
    };
    assert!(
        note.starts_with("first 창고 2, first 차 5, first 매장 1, other"),
        "{note}"
    );
    Ok(())
}
