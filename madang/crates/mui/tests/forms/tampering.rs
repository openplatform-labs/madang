//! A client that sends what no form of ours would send. Nothing of it may get into the database.

use crate::deal::Office;
use crate::hands::{Hands, record};
use mbase::{Json, Res};
use mkernel::{Domain, Value, vals};
use mui::testing::Browser;

fn line(id: &str, cells: Vec<(&str, Json)>) -> Json {
    Json::obj(vec![
        ("id", Json::from(id)),
        ("kind", Json::from("item")),
        ("cells", Json::obj(cells)),
    ])
}

/// Everything that the module has in the database.
fn everything(office: &Office) -> Res<Vec<String>> {
    let all = office.meanwhile(|tx| tx.dump())?;
    let ours = all.lines().filter(|line| line.starts_with("deal."));
    Ok(ours.map(|line| line.to_string()).collect())
}

#[test]
fn fields_that_are_not_on_the_form_are_refused() -> Res<()> {
    let office = Office::new()?;
    let before = everything(&office)?;
    for (field, value) in [
        // Not on the form, not for this user, only to read, and not there at all.
        ("active", Json::Bool(false)),
        ("secret", Json::from("x")),
        ("name", Json::from("X1")),
        ("total", Json::from("1")),
        ("state", Json::from("done")),
        ("write_seq", Json::from("0")),
        ("delivery_ids", Json::Arr(Vec::new())),
        ("partner_id.name", Json::from("x")),
        ("nothing", Json::Null),
    ] {
        let mut browser = office.editing()?;
        browser.put("main", &format!("/draft/{field}"), value.clone());
        browser.put("main", "/draft/title", Json::from("mit"));
        browser.press_button("save")?;
        if value.is_null() {
            continue;
        }
        assert_eq!(
            browser.text("/notice"),
            format!("이 화면에서 고칠 수 없는 항목입니다: {field}")
        );
        assert_eq!(everything(&office)?, before, "{field}");
        office.meanwhile(|_| Ok(()))?;
    }
    Ok(())
}

#[test]
fn hidden_and_locked_inputs_are_put_back() -> Res<()> {
    let office = Office::new()?;
    office.meanwhile(|tx| tx.set("deal.order", office.order, "state", "open"))?;
    let before = everything(&office)?;
    let mut browser = office.editing()?;
    // `reason` is hidden, `terms` is read-only in this state.
    browser.put("main", "/draft/reason", Json::from("x"));
    browser.put("main", "/draft/terms", Json::from("공짜"));
    browser.put("main", "/draft/title", Json::from("새 제목"));
    browser.press_button("save")?;
    assert_eq!(
        browser.text("/notice"),
        "고칠 수 없는 항목이라 되돌렸습니다: 거래 조건, 급한 이유"
    );
    assert_eq!(
        (browser.draft("terms"), browser.draft("reason")),
        ("현금".into(), String::new())
    );
    assert_eq!(browser.draft("title"), "새 제목");
    assert_eq!(everything(&office)?, before);
    browser.press_button("save")?;
    assert_eq!(office.value(office.order, "terms")?, Value::from("현금"));
    assert_eq!(office.value(office.order, "title")?, Value::from("새 제목"));
    Ok(())
}

#[test]
fn lines_of_others_and_foreign_cells_are_refused() -> Res<()> {
    let office = Office::new()?;
    let foreign = office.meanwhile(|tx| {
        let order = vals! { "partner_id" => office.park, "title" => "남의 주문" };
        let order = tx.create("deal.order", order)?;
        tx.create(
            "deal.line",
            vals! { "order_id" => order, "name" => "남의 품목" },
        )
    })?;
    let before = everything(&office)?;
    let id = foreign.to_string();
    let twice = || line("new_a", vec![("name", Json::from("x"))]);
    let long = format!("new_{}", "a".repeat(100));
    for rows in [
        vec![line(&id, vec![("name", Json::from("내 것"))])],
        vec![line("-1", vec![("name", Json::from("x"))])],
        vec![line("x", vec![("name", Json::from("x"))])],
        vec![line(&long, vec![("name", Json::from("x"))])],
        vec![twice(), twice()],
        vec![line("new_a", vec![("cost", Json::from("1"))])],
        vec![line("new_a", vec![("order_id", record(1, ""))])],
        vec![line("new_a", vec![("sequence", Json::from("5"))])],
        vec![Json::from("new_a")],
        vec![line("1", vec![("id", Json::from("7"))])],
    ] {
        let mut browser = office.editing()?;
        let old = browser.data("main", "/draft/line_ids");
        let mut all = old.as_arr().unwrap().to_vec();
        if rows[0].str("id") == Ok("1") {
            all.remove(0);
        }
        all.extend(rows.clone());
        browser.put("main", "/draft/line_ids", Json::Arr(all));
        browser.press_button("save")?;
        assert!(!browser.text("/notice").is_empty(), "{rows:?}");
        assert_eq!(everything(&office)?, before, "{rows:?}");
    }
    // Cells that are only to read are put back.
    let mut browser = office.editing()?;
    browser.write_cell(0, "amount", "1")?;
    assert_eq!(browser.cell(0, "amount"), "1000");
    assert_eq!(
        browser.text("/notice"),
        "고칠 수 없는 항목이라 되돌렸습니다: 금액"
    );
    assert_eq!(everything(&office)?, before);
    Ok(())
}

#[test]
fn records_that_cannot_be_chosen_are_refused() -> Res<()> {
    let office = Office::new()?;
    let hidden = office.meanwhile(|tx| {
        let hidden = vals! { "name" => "숨은 거래처", "is_secret" => true };
        tx.create("deal.partner", hidden)
    })?;
    let mut browser = office.editing()?;
    // The same words for one that is hidden and one that isn't there.
    for id in [hidden, 999] {
        browser.fill("partner_id", record(id, "?"))?;
        assert_eq!(browser.error("partner_id"), "고를 수 없는 항목입니다.");
        assert!(!browser.data("main", "").to_string().contains("숨은"));
    }
    browser.fill("partner_id", Json::from("1"))?;
    assert_eq!(browser.error("partner_id"), "입력을 읽을 수 없습니다.");
    browser.fill("partner_id", record(office.park, ""))?;
    assert_eq!(browser.error("partner_id"), "");
    Ok(())
}

#[test]
fn the_state_of_a_form_is_sealed() -> Res<()> {
    let office = Office::new()?;
    let before = everything(&office)?;
    let words = "입력한 내용을 읽을 수 없습니다";
    for (path, value) in [
        ("/form/state", Json::from("{}")),
        ("/form/seal", Json::from("00")),
        ("/form", Json::Null),
        ("/draft", Json::Null),
        ("/draft", Json::from("x")),
    ] {
        let mut browser = office.editing()?;
        browser.put("main", path, value);
        browser.press_button("save")?;
        assert!(!browser.text("/notice").is_empty(), "{path}");
        assert_eq!(everything(&office)?, before);
    }
    // One changed letter is enough.
    let mut browser = office.editing()?;
    let state = browser
        .text("/form/state")
        .replace("\"seen\":", "\"seen\":1");
    browser.put("main", "/form/state", Json::from(state));
    browser.press_button("save")?;
    assert!(!browser.text("/notice").is_empty(), "{words}");

    // The form of another user or of another record doesn't fit either.
    let boss = Browser::of(&office.app, office.boss)?;
    drop(boss);
    let clerk = office.editing()?;
    let mut boss = Browser::of(&office.app, office.boss)?;
    boss.visit("form/deal.order/1")?;
    boss.press_button("edit")?;
    boss.put("main", "/form", clerk.data("main", "/form"));
    boss.press_button("save")?;
    assert!(!boss.text("/notice").is_empty());
    let mut browser = office.editing()?;
    let context = Json::obj(vec![("here", Json::from("form/deal.partner/1"))]);
    browser.act("form.save", context)?;
    assert_eq!(everything(&office)?, before);
    Ok(())
}

#[test]
fn nobody_edits_what_the_rights_forbid() -> Res<()> {
    let office = Office::new()?;
    let before = everything(&office)?;
    let clerk = office.editing()?;
    let mut guest = Browser::of(&office.app, office.guest)?;
    guest.visit("form/deal.order/1")?;
    for (name, here) in [
        ("form.edit", "form/deal.order/1"),
        ("form.new", "form/deal.order/1"),
        ("form.save", "form/deal.order/1"),
        ("form.save", "form/deal.order/new"),
        ("form.change", "form/deal.order/1"),
        ("form.edit", "form/deal.partner/1"),
        ("form.edit", "form/res.users/1"),
        ("form.edit", "form/deal.order/999"),
    ] {
        guest.act(name, Json::obj(vec![("here", Json::from(here))]))?;
        assert!(
            !guest.notice().is_empty() || !guest.text("/notice").is_empty(),
            "{name} {here}"
        );
        assert_eq!(everything(&office)?, before, "{name} {here}");
    }
    assert!(clerk.has("main"));
    let count = office.meanwhile(|tx| tx.count("deal.order", Domain::All))?;
    assert_eq!(count, 1);
    Ok(())
}
