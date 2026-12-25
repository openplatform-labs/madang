//! From an inquiry to a chance.

use crate::hands::{OUT, answer, cells, record, run, say, submit, text};
use crate::setup::Office;
use app_crm::lead::MODEL;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::Browser;

fn inquiry(office: &Office, vals: Vals) -> Res<i64> {
    office.system(|tx| {
        let vals = vals
            .clone()
            .set("name", "상자 문의")
            .set("user_id", office.ann);
        tx.create(MODEL, vals)
    })
}

fn open_dialog<'a>(office: &'a Office, id: i64) -> Res<Browser<'a>> {
    let mut browser = office.browser(office.ann)?;
    browser.visit(&format!("form/crm.lead/{id}?from=crm.inquiry"))?;
    assert_eq!(text(&browser, "main", "/kind"), "문의");
    run(&mut browser, "convert")?;
    Ok(browser)
}

#[test]
fn a_new_company_comes_with_its_contact() -> Res<()> {
    let office = Office::new()?;
    let id = inquiry(
        &office,
        vals! {
            "company_name" => "모의상사",
            "contact_name" => "차모의",
            "email" => "cha@mosang.example",
            "phone" => "02-0000-0001",
        },
    )?;
    let mut browser = office.browser(office.ann)?;
    browser.visit("list/crm.inquiry")?;
    assert_eq!(cells(&browser, "name"), ["상자 문의"]);
    browser.visit("list/crm.lead?view=table")?;
    assert_eq!(cells(&browser, "name"), Vec::<String>::new());

    let mut browser = open_dialog(&office, id)?;
    assert_eq!(
        text(&browser, "dialog", "/answers/company_name"),
        "모의상사"
    );
    submit(&mut browser, "convert")?;
    assert_eq!(text(&browser, "main", "/kind"), "기회");
    assert!(browser.notice().contains("모의상사, 차모의"));
    browser.save(OUT, "convert_new")?;
    browser.visit("list/crm.lead?view=table")?;
    assert_eq!(cells(&browser, "name"), ["상자 문의"]);
    office.as_user(office.ann, |tx| {
        let person = tx.link(MODEL, id, "partner_id")?.unwrap();
        let company = tx.link(MODEL, id, "commercial_id")?.unwrap();
        assert_eq!(tx.text("res.partner", person, "type")?, "contact");
        assert_eq!(tx.text("res.partner", company, "name")?, "모의상사");
        assert_eq!(
            tx.text("res.partner", company, "email")?,
            "cha@mosang.example"
        );
        assert_eq!(
            tx.link("res.partner", company, "user_id")?,
            Some(office.ann)
        );
        assert_eq!(tx.text(MODEL, id, "contact_name")?, "차모의");
        assert_eq!(tx.text(MODEL, id, "phone")?, "02-0000-0001");
        Ok(())
    })
}

#[test]
fn a_person_alone_becomes_a_partner_too() -> Res<()> {
    let office = Office::new()?;
    let id = inquiry(&office, vals! { "contact_name" => "임모의" })?;
    let mut browser = open_dialog(&office, id)?;
    submit(&mut browser, "convert")?;
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.text(MODEL, id, "partner_id.type")?, "person");
        assert_eq!(tx.text(MODEL, id, "partner_id.name")?, "임모의");
        Ok(())
    })
}

#[test]
fn a_partner_that_is_known_is_proposed() -> Res<()> {
    let office = Office::new()?;
    let known = office.system(|tx| {
        let vals = vals! { "name" => "아는 회사", "email" => "hi@known.example", "phone" => "02-0000-0009" };
        tx.create("res.partner", vals)
    })?;
    let id = inquiry(
        &office,
        vals! { "contact_name" => "아무개", "email" => "hi@known.example" },
    )?;
    let mut browser = open_dialog(&office, id)?;
    assert_eq!(
        text(&browser, "dialog", "/answers/partner/id"),
        known.to_string()
    );
    submit(&mut browser, "convert")?;
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.link(MODEL, id, "partner_id")?, Some(known));
        // What the partner has counts, and what it lacks stays as the person said it.
        assert_eq!(tx.text(MODEL, id, "phone")?, "02-0000-0009");
        assert_eq!(tx.text(MODEL, id, "contact_name")?, "아무개");
        assert_eq!(tx.count("res.partner", field("name").eq("아무개"))?, 0);
        Ok(())
    })
}

#[test]
fn somebody_without_a_name_can_not_become_a_partner() -> Res<()> {
    let office = Office::new()?;
    let id = inquiry(&office, vals! { "phone" => "010-0000-0003" })?;
    let mut browser = open_dialog(&office, id)?;
    submit(&mut browser, "convert")?;
    assert!(text(&browser, "dialog", "/errors/company_name").contains("회사 이름"));
    say(&mut browser, "company_name", "  ");
    submit(&mut browser, "convert")?;
    assert!(browser.has("dialog"));
    say(&mut browser, "company_name", "새 회사");
    submit(&mut browser, "convert")?;
    assert!(!browser.has("dialog"));
    Ok(())
}

/// An address for deliveries is nobody to sell to, whatever the browser sends.
#[test]
fn only_people_and_companies_can_be_chosen() -> Res<()> {
    let office = Office::new()?;
    let id = inquiry(&office, vals! {})?;
    let place = office.system(|tx| {
        let top = crate::setup::partner(tx, "아는 회사")?;
        let vals = vals! { "name" => "창고", "type" => "delivery", "parent_id" => top };
        tx.create("res.partner", vals)
    })?;
    let mut browser = open_dialog(&office, id)?;
    answer(&mut browser, "partner", record(place));
    submit(&mut browser, "convert")?;
    assert_eq!(
        text(&browser, "dialog", "/errors/partner"),
        "고를 수 없는 항목입니다."
    );
    answer(&mut browser, "partner", Json::Null);
    Ok(())
}

/// What a chance says about whom to call is about the partner that it is with now.
#[test]
fn the_phone_of_another_partner_goes_with_it() -> Res<()> {
    let office = Office::new()?;
    let (with, other, without) = office.system(|tx| {
        let made = |tx: &mut Tx, name: &str, phone: &str| {
            let vals = vals! { "name" => name, "type" => "company", "phone" => phone };
            tx.create("res.partner", vals)
        };
        Ok((
            made(tx, "가", "02-0000-0001")?,
            made(tx, "나", "02-0000-0002")?,
            made(tx, "다", "")?,
        ))
    })?;
    let id = inquiry(&office, vals! { "phone" => "010-0000-0003" })?;
    let none = Value::Null;
    // Typed by somebody, so it stays until a partner has one of its own.
    let steps = [
        (Value::Ref(without), "010-0000-0003", "다"),
        (Value::Ref(with), "02-0000-0001", "가"),
        (Value::Ref(other), "02-0000-0002", "나"),
        (Value::Ref(without), "", "다"),
        (Value::Ref(with), "02-0000-0001", "가"),
        (none, "", ""),
    ];
    let mut edits = Vals::new();
    for (partner, phone, company) in steps {
        let want = ["phone", "company_name"];
        // First on a new form, which also has to lead to the same when it is saved.
        let draft = office.system(|tx| {
            let change = vals! { "partner_id" => partner.clone() };
            tx.draft(MODEL, None, edits.clone(), change, &want)
        })?;
        edits = draft.edits;
        // Nobody has typed anything there.
        let shown = match phone {
            "" | "010-0000-0003" => Value::Null,
            phone => Value::from(phone),
        };
        assert_eq!(draft.values["phone"], shown, "{company}");
        office.system(|tx| {
            tx.set(MODEL, id, "partner_id", partner.clone())?;
            assert_eq!(tx.text(MODEL, id, "phone")?, phone, "{company}");
            assert_eq!(tx.text(MODEL, id, "company_name")?, company);
            Ok(())
        })?;
    }
    Ok(())
}

/// Whoever tries one partner after the other on a form saves what it shows in the end.
#[test]
fn the_form_saves_the_phone_that_it_shows() -> Res<()> {
    let office = Office::new()?;
    let id = inquiry(
        &office,
        vals! { "phone" => "010-0000-0003", "contact_name" => "아무개" },
    )?;
    let (with, without) = office.system(|tx| {
        let vals = vals! { "name" => "가", "type" => "company", "phone" => "02-0000-0001" };
        let with = tx.create("res.partner", vals)?;
        let vals = vals! { "name" => "나", "type" => "company" };
        Ok((with, tx.create("res.partner", vals)?))
    })?;
    let mut browser = office.browser(office.ann)?;
    browser.visit(&format!("form/crm.lead/{id}"))?;
    browser.press("main", "edit", "action", &[])?;
    for partner in [without, with, without] {
        browser.put("main", "/draft/partner_id", record(partner));
        browser.press("main", "partner_id", "onChange", &[])?;
    }
    let shown = text(&browser, "main", "/draft/phone");
    assert_eq!(shown, "");
    assert_eq!(text(&browser, "main", "/draft/contact_name"), "아무개");
    browser.press("main", "save", "action", &[])?;
    office.system(|tx| {
        assert_eq!(tx.text(MODEL, id, "phone")?, shown);
        assert_eq!(tx.text(MODEL, id, "contact_name")?, "아무개");
        Ok(())
    })
}
