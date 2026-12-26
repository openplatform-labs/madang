//! The office and the administration: two logins, and in each only its own part of the rights. The administrator of the
//! demo has every role, so whatever is refused here is refused because of the channel.

use crate::firm::{ENTRY, ORDER};
use app_base::demo;
use mbase::{Dec, Error, Json, Res};
use mkernel::*;
use mprogram::standard;
use mui::testing::{Browser, open};
use mui::{App, declare};

const RUN: &str = "hr.sync.run";

struct House {
    office: App,
    admin: App,
    boss: i64,
}

fn house() -> Res<House> {
    let office = open(standard::MODULES)?;
    office.run(&Ctx::system(), standard::load_demo)?;
    let boss = office.run(&Ctx::system(), |tx| demo::user(tx, "admin"))?;
    Ok(House {
        admin: office.admin(),
        office,
        boss,
    })
}

fn is_refused<T: std::fmt::Debug>(result: Res<T>) {
    assert!(matches!(result, Err(Error::Access(_))), "{result:?}");
}

type Work = fn(&mut Tx) -> Res<()>;

fn person(tx: &mut Tx) -> Res<i64> {
    tx.sudo(|tx| demo::user(tx, "sales"))
}

fn waiting(tx: &mut Tx) -> Res<i64> {
    let found = tx.sudo(|tx| tx.find(RUN, field("state").eq("waiting")))?;
    found.ok_or_else(|| Error::Bug("the demo has no run that waits".to_string()))
}

const ADMINISTRATION: &[(&str, Work)] = &[
    ("raise somebody", |tx| {
        let (user, group) = (person(tx)?, tx.xid("group/base.system")?);
        tx.set("res.users", user, "group_ids", vec![Cmd::Link(group)])
    }),
    ("a password", |tx| {
        let (user, vals) = (person(tx)?, vals! { "password" => "a finished hash" });
        tx.run_action("res.users", "reset_password", &[user], &vals)
            .map(|_| ())
    }),
    ("the rules", |tx| {
        tx.search("ir.access", Domain::All).map(|_| ())
    }),
    ("the numbers", |tx| {
        tx.search("ir.sequence", Domain::All).map(|_| ())
    }),
    ("a company", |tx| {
        tx.create("res.company", vals! { "name" => "새 회사" })
            .map(|_| ())
    }),
    ("the directories", |tx| {
        tx.search("hr.directory", Domain::All).map(|_| ())
    }),
    ("approve", |tx| {
        let run = waiting(tx)?;
        tx.run_action(RUN, "approve", &[run], &vals! {}).map(|_| ())
    }),
    ("archive somebody", |tx| {
        let user = person(tx)?;
        tx.set("res.users", user, "active", false)
    }),
];

const OFFICE: &[(&str, Work)] = &[
    ("orders", |tx| tx.search(ORDER, Domain::All).map(|_| ())),
    ("entries", |tx| tx.search(ENTRY, Domain::All).map(|_| ())),
    ("costs", |tx| {
        let id = tx.find("product.product", Domain::All)?;
        tx.get("product.product", id.unwrap_or(0), "cost")
            .map(|_| ())
    }),
    ("the number of an employee", |tx| {
        let id = tx.find("hr.employee", Domain::All)?;
        tx.get("hr.employee", id.unwrap_or(0), "code").map(|_| ())
    }),
    ("a new partner", |tx| {
        tx.create("res.partner", vals! { "name" => "새 거래처" })
            .map(|_| ())
    }),
    ("a partner that is no company of ours", |tx| {
        let id = tx.sudo(|tx| demo::partner(tx, "DC01"))?;
        tx.set("res.partner", id, "phone", "02-0000-0001")
    }),
    ("a new employee", |tx| {
        tx.create("hr.employee", vals! { "name" => "새 사원" })
            .map(|_| ())
    }),
];

#[test]
fn each_channel_does_its_own_work_and_not_that_of_the_other() -> Res<()> {
    let house = house()?;
    let (office, admin) = (Ctx::user(house.boss), Ctx::admin(house.boss));
    for (works, own, other) in [(ADMINISTRATION, &admin, &office), (OFFICE, &office, &admin)] {
        for (name, work) in works {
            println!("{name}");
            is_refused(house.office.run(other, work));
        }
        // After all refusals, since these change something.
        for (name, work) in works {
            let done = house.office.run(own, work);
            assert!(done.is_ok(), "{name}: {done:?}");
        }
    }
    Ok(())
}

/// The administration has shown the button. Pressed again with the session of the office it does nothing.
#[test]
fn a_message_of_the_administration_is_worth_nothing_in_the_office() -> Res<()> {
    let house = house()?;
    let run = house.office.run(&Ctx::system(), waiting)?;
    let mut inside = Browser::of(&house.admin, house.boss)?;
    let place = format!("form/{RUN}/{run}");
    inside.visit(&place)?;
    let button = inside.component("main", "run_approve").unwrap();
    let event = button.path("/action/event").unwrap().clone();
    let message = Json::obj(vec![("action", event)]);
    let state = || {
        house
            .office
            .run(&Ctx::system(), |tx| tx.text(RUN, run, "state"))
    };
    let mut outside = Browser::of(&house.office, house.boss)?;
    outside.visit(&place)?;
    assert!(outside.component("main", "run_approve").is_none());
    outside.post_as("forged", vec![message.clone()])?;
    assert_eq!(state()?, "waiting");
    // The message itself was right.
    inside.post_as("own", vec![message])?;
    assert_ne!(state()?, "waiting");
    Ok(())
}

/// Every list and form that only one channel declares. The boss has all rights at both, but here the screen is missing.
#[test]
fn the_screens_of_one_channel_are_not_there_in_the_other() -> Res<()> {
    let house = house()?;
    let (_, screens) = declare(standard::MODULES)?;
    let keys = |views: &mui::Views| -> Vec<String> {
        let lists = views.lists.iter().map(|list| format!("list/{}", list.key));
        let reports = views.reports.iter().map(|it| format!("report/{}", it.key));
        let forms = views.forms.keys().map(|model| format!("form/{model}/1"));
        lists.chain(reports).chain(forms).collect()
    };
    let (office, admin) = (keys(&screens.office), keys(&screens.admin));
    for (app, own, others) in [
        (&house.office, &office, &admin),
        (&house.admin, &admin, &office),
    ] {
        let mut browser = Browser::of(app, house.boss)?;
        for place in others.iter().filter(|place| !own.contains(place)) {
            browser.visit(place)?;
            let title = browser.component("main", "header").unwrap();
            assert_eq!(title.str("title")?, "찾을 수 없습니다", "{place}");
        }
    }
    // What both have, on purpose. Anything else here has been left behind.
    let mut both: Vec<&str> = admin
        .iter()
        .filter(|it| office.contains(it))
        .map(|it| it.as_str())
        .collect();
    both.sort();
    assert_eq!(
        both,
        ["form/hr.employee/1", "form/res.users/1", "list/hr.employee"]
    );
    Ok(())
}

/// Documents name companies, currencies and people. In the office none of them leads to the administration.
#[test]
fn the_office_shows_a_colleague_but_not_what_the_colleague_may_do() -> Res<()> {
    let house = house()?;
    let user = house
        .office
        .run(&Ctx::system(), |tx| demo::user(tx, "sales"))?;
    let mut browser = Browser::of(&house.office, house.boss)?;
    browser.visit(&format!("form/res.users/{user}"))?;
    for gone in [
        "group_ids",
        "company_ids",
        "login",
        "edit",
        "run_reset_password",
        "run_change_password",
    ] {
        assert!(browser.component("main", gone).is_none(), "{gone}");
    }
    assert!(browser.component("main", "email").is_some());
    let mut inside = Browser::of(&house.admin, house.boss)?;
    inside.visit(&format!("form/res.users/{user}"))?;
    assert!(inside.component("main", "group_ids").is_some());
    Ok(())
}

#[test]
fn an_address_of_the_administration_shows_nothing_in_the_office() -> Res<()> {
    let house = house()?;
    let mut inside = Browser::of(&house.admin, house.boss)?;
    let mut outside = Browser::of(&house.office, house.boss)?;
    for list in [
        "ir.access",
        "res.groups",
        "res.company",
        "hr.directory",
        RUN,
    ] {
        let place = format!("list/{list}");
        inside.visit(&place)?;
        assert!(inside.component("main", "table").is_some(), "{list}");
        outside.visit(&place)?;
        assert!(outside.component("main", "table").is_none(), "{list}");
    }
    for list in ["sale.order", "sale.quote", "account.payment"] {
        let place = format!("list/{list}");
        outside.visit(&place)?;
        assert!(outside.component("main", "table").is_some(), "{list}");
        inside.visit(&place)?;
        assert!(inside.component("main", "table").is_none(), "{list}");
    }
    Ok(())
}

/// They are business, so whoever keeps the books notes them and not the administrator.
#[test]
fn an_accountant_notes_the_rates() -> Res<()> {
    let house = house()?;
    let rate = |tx: &mut Tx| {
        let dollar = tx.sudo(|tx| tx.find("res.currency", field("name").eq("USD")))?;
        let day = tx.today().add_days(1)?;
        let vals =
            vals! { "currency_id" => dollar, "date" => day, "value" => Dec::from_int(1300)? };
        tx.create("res.currency.rate", vals).map(|_| ())
    };
    let user = |login: &str| {
        house
            .office
            .run(&Ctx::system(), |tx| demo::user(tx, login))
            .map(Ctx::user)
    };
    is_refused(house.office.run(&user("sales")?, rate));
    house.office.run(&user("account")?, rate)
}
