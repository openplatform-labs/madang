//! A person who sees only their own chances learns nothing about those of others, wherever they look.
//!
//! Each walk runs twice: for the one who must not see the secret, and for one who may, so that a walk that would miss a
//! leak is noticed.

use crate::hands::{OUT, answer, cells, columns, found, record, run, run_queue, submit, text};
use crate::setup::{Office, refusal};
use app_crm::lead::{self, MODEL};
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::Browser;

/// Stands in every text of the chances that Ann must not know of.
const SECRET: &str = "비밀";
const AMOUNT: i64 = 77_777_777;
const AMOUNTS: [&str; 2] = ["77,777,777", "77777777"];

struct Secrets {
    office: Office,
    /// The partner of both, with a chance of Ann and one of Ben.
    partner: i64,
    mine: i64,
    /// Those of Ben: open, won, lost, an inquiry.
    theirs: Vec<i64>,
}

fn secrets() -> Res<Secrets> {
    let office = Office::new()?;
    let (ann, ben) = (office.ann, office.ben);
    let reason = office.reason()?;
    let (partner, mine, theirs) = office.system(|tx| {
        let partner = crate::setup::partner(tx, "함께 아는 회사")?;
        let today = tx.today();
        let mine = tx.create(
            MODEL,
            vals! {
                "name" => "내 의자", "partner_id" => partner, "user_id" => ann,
                "expected_revenue" => 1000, "email" => "same@both.example",
            },
        )?;
        let tag = tx.create("crm.tag", vals! { "name" => "비밀 태그" })?;
        let secret = vals! {
            "name" => "비밀 거래", "partner_id" => partner, "user_id" => ben,
            "expected_revenue" => AMOUNT, "contact_name" => "비밀 담당", "phone" => "비밀 번호",
            "email" => "same@both.example", "note" => "비밀 메모", "next_action" => "비밀 전화",
            "next_date" => today.add_days(-1)?, "close_date" => today, "tag_ids" => vec![tag],
        };
        let mut theirs = Vec::new();
        for _ in 0..3 {
            theirs.push(tx.create(MODEL, secret.clone())?);
        }
        let inquiry = secret
            .set("partner_id", Value::Null)
            .set("company_name", "비밀 회사");
        theirs.push(tx.create(MODEL, inquiry)?);
        for id in &theirs {
            tx.post(MODEL, *id, "비밀 이야기")?;
        }
        if let [_, won, lost, _] = theirs.as_slice() {
            lead::win(tx, &[*won])?;
            lead::lose(tx, &[*lost], reason, "비밀 사정")?;
        }
        Ok((partner, mine, theirs))
    })?;
    Ok(Secrets {
        office,
        partner,
        mine,
        theirs,
    })
}

fn is_told(browser: &Browser) -> bool {
    let session = browser.session();
    session.contains(SECRET) || AMOUNTS.iter().any(|amount| session.contains(amount))
}

/// Ann must not have been told, and who sees all must have been.
fn compare(walk: fn(&mut Browser, &Secrets) -> Res<()>) -> Res<()> {
    let secrets = secrets()?;
    let mut knows = secrets.office.browser(secrets.office.all)?;
    walk(&mut knows, &secrets)?;
    assert!(is_told(&knows), "the walk does not come near the secret");
    let mut ann = secrets.office.browser(secrets.office.ann)?;
    walk(&mut ann, &secrets)?;
    assert!(!is_told(&ann), "{}", ann.session());
    Ok(())
}

#[test]
fn the_home_screen_and_the_rail() -> Res<()> {
    compare(|browser, _| browser.visit("home").map(|_| ()))?;
    let secrets = secrets()?;
    let ann = secrets.office.browser(secrets.office.ann)?;
    let boss = secrets.office.browser(secrets.office.all)?;
    let count = |browser: &Browser, queue: &str| {
        let count = browser.data("main", &format!("/queues/{queue}/count"));
        count.as_int()
    };
    assert_eq!(count(&ann, "crm.next"), Some(0));
    assert_eq!(count(&ann, "crm.stalled"), Some(0));
    assert_eq!(text(&ann, "main", "/stats/crm.expected/value"), "₩100");
    assert_ne!(text(&boss, "main", "/stats/crm.expected/value"), "₩100");
    let rail = ann.data("shell", "/rail/1").to_string();
    assert!(!rail.contains("count"), "{rail}");
    Ok(())
}

const LISTS: &[&str] = &[
    "list/crm.lead?facets=",
    "list/crm.lead?facets=state:won",
    "list/crm.lead?facets=state:lost",
    "list/crm.lead?facets=late",
    "list/crm.lead?facets=closing",
    "list/crm.lead?facets=&view=table",
    "list/crm.lead?facets=&view=chart",
    "list/crm.lead?facets=&group=user_id&view=table",
    "list/crm.lead?facets=&group=commercial_id&view=table",
    "list/crm.lead?facets=&group=column_id&view=table",
    "list/crm.step?facets=",
    "list/crm.step?facets=&group=user_id",
    "list/crm.inquiry?facets=",
];

#[test]
fn the_lists_the_boards_and_the_charts() -> Res<()> {
    let secrets = secrets()?;
    for list in LISTS {
        for (user, may) in [(secrets.office.all, true), (secrets.office.ann, false)] {
            let mut browser = secrets.office.browser(user)?;
            browser.visit(list)?;
            assert_eq!(is_told(&browser), may, "{list}");
        }
    }
    let mut ann = secrets.office.browser(secrets.office.ann)?;
    ann.visit("list/crm.lead?facets=")?;
    let totals: Vec<String> = (0..6)
        .map(|place| text(&ann, "main", &format!("/board/{place}/total")))
        .collect();
    assert_eq!(totals, ["₩1,000", "", "", "", "", ""]);
    let cards: usize = columns(&ann).iter().map(|(_, cards)| cards.len()).sum();
    assert_eq!(cards, 1);
    ann.visit("list/crm.lead?facets=&view=table")?;
    assert_eq!(ann.data("main", "/count").as_int(), Some(1));
    // Nor is there a group with the name of the other one.
    ann.visit("list/crm.lead?facets=&group=user_id&view=table")?;
    let groups = ann.data("main", "").to_string();
    assert!(
        groups.contains("ann") && !groups.contains("\"ben\""),
        "{groups}"
    );
    ann.save(OUT, "secrets_lists")
}

#[test]
fn words_that_only_the_secret_has_find_nothing() -> Res<()> {
    compare(|browser, _| {
        for words in ["거래", "O2612", "same@both", "함께"] {
            for list in ["crm.lead", "crm.inquiry"] {
                browser.visit(&format!("list/{list}?facets=&view=table&q={words}"))?;
                let args = vec![("query", Json::from(words)), ("limit", Json::from(20))];
                found(browser, "commandSearch", args)?;
            }
        }
        Ok(())
    })?;
    let secrets = secrets()?;
    let mut ann = secrets.office.browser(secrets.office.ann)?;
    let args = |words: &str| vec![("query", Json::from(words)), ("limit", Json::from(20))];
    let hits = found(&mut ann, "commandSearch", args("O2612"))?;
    assert_eq!(hits.len(), 1, "{hits:?}");
    Ok(())
}

#[test]
fn the_pickers_of_the_merge_dialog() -> Res<()> {
    compare(|browser, secrets| {
        browser.visit(&format!("form/crm.lead/{}", secrets.mine))?;
        run(browser, "merge")?;
        for param in ["stays", "others"] {
            let args = vec![
                ("source", Json::from(format!("dialog:crm.merge/{param}"))),
                ("row", Json::from("")),
                ("query", Json::from("")),
                ("limit", Json::from(20)),
            ];
            found(browser, "recordSearch", args)?;
        }
        Ok(())
    })?;
    // Not even that there is something which looks the same.
    let secrets = secrets()?;
    let mut ann = secrets.office.browser(secrets.office.ann)?;
    ann.visit(&format!("form/crm.lead/{}", secrets.mine))?;
    run(&mut ann, "merge")?;
    let proposed = ann.data("dialog", "/answers/others").to_string();
    assert_eq!(proposed, "[]");
    Ok(())
}

#[test]
fn the_form_of_the_partner() -> Res<()> {
    compare(|browser, secrets| {
        browser
            .visit(&format!("form/res.partner/{}", secrets.partner))
            .map(|_| ())
    })?;
    let secrets = secrets()?;
    let mut ann = secrets.office.browser(secrets.office.ann)?;
    ann.visit(&format!("form/res.partner/{}", secrets.partner))?;
    let screen = ann.data("main", "").to_string();
    assert!(screen.contains("내 의자"), "{screen}");
    // Not even an empty line for each that is hidden.
    let lines = ann.data("main", "/lines/lead_ids");
    assert_eq!(lines.as_arr().unwrap().len(), 1);
    let mut all = secrets.office.browser(secrets.office.all)?;
    all.visit(&format!("form/res.partner/{}", secrets.partner))?;
    let lines = all.data("main", "/lines/lead_ids");
    assert_eq!(lines.as_arr().unwrap().len(), 4);
    ann.save(OUT, "secrets_partner")?;
    // Who doesn't sell has no such list at all.
    let clerk = mui::testing::user(&secrets.office.app, "clerk", &[app_base::USER])?;
    let mut clerk = secrets.office.browser(clerk)?;
    clerk.visit(&format!("form/res.partner/{}", secrets.partner))?;
    assert!(!clerk.session().contains("의자"));
    assert!(!clerk.session().contains("기회"));
    Ok(())
}

#[test]
fn the_reports_and_the_lists_behind_them() -> Res<()> {
    compare(|browser, _| {
        for place in [
            "report/crm.forecast",
            "report/crm.forecast?by=user_id",
            "report/crm.results",
            "report/crm.results?by=commercial_id",
            "report/crm.reasons",
        ] {
            browser.visit(place)?;
            let row = text(browser, "main", "/rows/0/id");
            if !row.is_empty() {
                browser.press("main", "table", "onOpen", &[("id", row.as_str())])?;
            }
        }
        Ok(())
    })?;
    let secrets = secrets()?;
    let mut ann = secrets.office.browser(secrets.office.ann)?;
    for (report, rows) in [("crm.forecast", 1), ("crm.results", 0), ("crm.reasons", 0)] {
        ann.visit(&format!("report/{report}"))?;
        let shown = ann.data("main", "/rows");
        assert_eq!(shown.as_arr().unwrap_or(&[]).len(), rows, "{report}");
    }
    Ok(())
}

/// Addresses and buttons that no screen has offered.
#[test]
fn what_a_forged_request_gets_back() -> Res<()> {
    let secrets = secrets()?;
    let missing = |id: i64| -> Res<String> {
        let mut browser = secrets.office.browser(secrets.office.ann)?;
        browser.visit(&format!("form/crm.lead/{id}"))?;
        assert!(!is_told(&browser), "{}", browser.session());
        Ok(browser.data("main", "").to_string() + &browser.notice())
    };
    // The answer is the same as for a chance that has never been.
    let never = missing(424_242)?;
    let mut ann = secrets.office.browser(secrets.office.ann)?;
    for id in &secrets.theirs {
        assert_eq!(missing(*id)?, never);
        ann.visit("home")?;
        for action in ["finish_step", "plan_step"] {
            // The error, if the screen gives one, says nothing either.
            let _ = run_queue(&mut ann, "crm.next", *id, action);
        }
        ann.visit("list/crm.lead?facets=&view=table")?;
        for action in ["take", "assign", "merge", "lose"] {
            let _ = crate::hands::run_rows(&mut ann, action, &[*id]);
        }
        ann.visit("list/crm.lead?facets=")?;
        let (first, next) = (secrets.office.stage("접수")?, secrets.office.stage("상담")?);
        let _ = crate::hands::drop_card(&mut ann, *id, first, next);
    }
    assert!(!is_told(&ann), "{}", ann.session());
    secrets.office.system(|tx| {
        for id in &secrets.theirs {
            assert_eq!(tx.link(MODEL, *id, "user_id")?, Some(secrets.office.ben));
        }
        let open = tx.count(
            MODEL,
            field("state").eq("open").and(field("name").eq("비밀 거래")),
        )?;
        assert_eq!(open, 2);
        Ok(())
    })
}

#[test]
fn the_kernel_says_no_below_the_screens() -> Res<()> {
    let secrets = secrets()?;
    let ann = secrets.office.ann;
    for id in secrets.theirs.clone() {
        let read = secrets.office.as_user(ann, |tx| tx.text(MODEL, id, "name"));
        let error = format!("{:?}", read.unwrap_err());
        assert!(!error.contains(SECRET), "{error}");
        let write = |vals: Vals| {
            secrets
                .office
                .as_user(ann, |tx| tx.write(MODEL, &[id], vals.clone()))
        };
        assert!(write(vals! { "user_id" => ann }).is_err());
        assert!(write(vals! { "note" => "x" }).is_err());
        assert!(
            secrets
                .office
                .as_user(ann, |tx| tx.post(MODEL, id, "x"))
                .is_err()
        );
        assert!(
            secrets
                .office
                .as_user(ann, |tx| tx.history(MODEL, id))
                .is_err()
        );
        for action in ["take", "win", "finish_step", "merge", "convert", "assign"] {
            let forged = secrets.office.as_user(ann, |tx| {
                let args = vals! { "user" => ann, "stays" => id, "others" => vec![secrets.mine] };
                tx.run_action(MODEL, action, &[id], &args)
            });
            let error = format!("{:?}", forged.unwrap_err());
            assert!(!error.contains(SECRET), "{action}: {error}");
        }
    }
    secrets.office.as_user(ann, |tx| {
        assert_eq!(tx.search(MODEL, Domain::All)?, [secrets.mine]);
        // Asking whether a partner has a chance with a certain word doesn't help.
        let asked = field("lead_ids.name").contains(SECRET);
        assert!(tx.search("res.partner", asked)?.is_empty());
        // The notes and changes of a chance are as secret as the chance itself.
        let entries = field("model")
            .eq(MODEL)
            .and(field("res_id").is_in(secrets.theirs.clone()));
        let seen = tx.search("mail.log", entries).unwrap_or_default();
        assert_eq!(seen, Vec::<i64>::new());
        Ok(())
    })
}

/// A chance that was handed over is gone for the one who had it, with all that is in it.
#[test]
fn a_chance_that_was_handed_over() -> Res<()> {
    let secrets = secrets()?;
    let office = &secrets.office;
    let mut ann = office.browser(office.ann)?;
    ann.visit(&format!("form/crm.lead/{}", secrets.mine))?;
    run(&mut ann, "assign")?;
    answer(&mut ann, "user", record(office.ben));
    submit(&mut ann, "assign")?;
    assert_eq!(ann.notice(), "'내 의자' ben 님에게 넘겼습니다.");
    ann.visit("list/crm.lead?facets=&view=table")?;
    assert_eq!(cells(&ann, "name"), Vec::<String>::new());
    let mut ben = office.browser(office.ben)?;
    ben.visit("list/crm.lead?facets=mine&view=table")?;
    assert!(cells(&ben, "name").contains(&"내 의자".to_string()));
    Ok(())
}

/// Whoever keeps the partners is told that this one is needed, but not that it is for a chance.
#[test]
fn deleting_the_partner_of_a_hidden_chance() -> Res<()> {
    let secrets = secrets()?;
    let office = &secrets.office;
    office.as_user(office.boss, |tx| tx.delete(MODEL, &[secrets.mine]))?;
    let groups = [app_crm::OWN, app_base::PARTNER_MANAGER];
    let keeper = mui::testing::user(&office.app, "keeper", &groups)?;
    let refused = office.as_user(keeper, |tx| tx.delete("res.partner", &[secrets.partner]));
    let text = refusal(refused);
    assert_eq!(
        text,
        "'함께 아는 회사'을(를) 쓰는 문서가 있어 삭제할 수 없습니다. 대신 보관하십시오."
    );
    office.system(|tx| {
        assert!(tx.exists("res.partner", secrets.partner)?);
        for id in &secrets.theirs[..3] {
            assert_eq!(tx.link(MODEL, *id, "partner_id")?, Some(secrets.partner));
        }
        // Without chances it can go, and so can a company whose contact has none.
        tx.delete(MODEL, &secrets.theirs)?;
        tx.delete("res.partner", &[secrets.partner])
    })
}

/// A chance may be with a contact. The company above it takes the contact along when it goes.
#[test]
fn a_company_stays_for_the_chance_of_its_contact() -> Res<()> {
    let office = Office::new()?;
    let refused = office.system(|tx| {
        let company = crate::setup::partner(tx, "모의상사")?;
        let vals = vals! { "name" => "차모의", "type" => "contact", "parent_id" => company };
        let contact = tx.create("res.partner", vals)?;
        tx.create(MODEL, vals! { "name" => "의자", "partner_id" => contact })?;
        tx.attempt(|tx| tx.delete("res.partner", &[company]))
    });
    assert!(refusal(refused).contains("쓰는 문서가 있어"));
    Ok(())
}
