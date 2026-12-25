//! Actions, and modules that react to each other.

use crate::shop::{Shop, builder, line, open, refused};
use mbase::{Error, Res};
use mkernel::*;

#[test]
fn an_action_is_offered_and_runs_under_the_same_conditions() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    let boss = Ctx::user(shop.user("boss", &["shop.manager"]).unwrap());
    let names = |tx: &mut Tx| -> Res<Vec<String>> {
        Ok(tx
            .actions("shop.order", id)?
            .iter()
            .map(|it| it.name.clone())
            .collect())
    };
    let run = |name: &'static str| {
        move |tx: &mut Tx| tx.run_action("shop.order", name, &[id], &vals! { "note" => "끝" })
    };
    assert_eq!(shop.db.run(&clerk, names).unwrap(), ["confirm"]);
    assert!(refused(shop.db.run(&boss, run("finish"))).contains("지금 상태에서"));
    assert_eq!(shop.db.run(&clerk, run("confirm")).unwrap(), Outcome::Done);
    assert!(refused(shop.db.run(&clerk, run("confirm"))).starts_with("invalid:"));
    assert!(shop.db.run(&clerk, names).unwrap().is_empty());
    assert!(refused(shop.db.run(&clerk, run("finish"))).starts_with("access:"));
    assert_eq!(shop.db.run(&boss, names).unwrap(), ["finish"]);
    assert_eq!(
        shop.db.run(&boss, run("finish")).unwrap(),
        Outcome::Notice("끝났습니다.".to_string())
    );
    let guest = Ctx::user(shop.user("guest", &["base.user"]).unwrap());
    assert!(refused(shop.db.run(&guest, run("confirm"))).starts_with("access:"));
    assert!(refused(shop.run(run("explode"))).starts_with("bug:"));
}

#[test]
fn an_action_is_usable_with_its_groups_and_the_right_to_the_model() {
    let mut shop = Shop::new().unwrap();
    let mut usable = |groups: &[&str], action: &str| {
        let login = format!("{} {action}", groups.join("+"));
        let user = Ctx::user(shop.user(&login, groups).unwrap());
        shop.db
            .run(&user, |tx: &mut Tx| tx.may_use("shop.order", action))
    };
    // There is no order yet, so none is offered it.
    assert!(usable(&["shop.clerk"], "confirm").unwrap());
    assert!(!usable(&["shop.clerk"], "finish").unwrap());
    assert!(usable(&["shop.manager"], "finish").unwrap());
    assert!(!usable(&["base.user"], "confirm").unwrap());
    assert!(refused(usable(&["shop.clerk"], "explode")).starts_with("bug:"));
}

fn open_delivery(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text("shop.order", *id, "state")? == "open" {
            tx.create("way.delivery", vals! { "order_id" => *id })?;
        }
    }
    Ok(())
}

fn welcome(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let text = format!("{}건", ids.len());
    tx.write("shop.order", ids, vals! { "note" => text })
}

fn needs_address(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.count("way.delivery", field("order_id").eq(*id))? > 0 {
            return Err(Error::Invalid("이미 보냈습니다.".to_string()));
        }
        if tx.text("shop.order", *id, "partner_email")?.is_empty() {
            return Err(Error::Invalid("이메일이 없습니다.".to_string()));
        }
    }
    Ok(())
}

fn count_deliveries(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let sent = tx.links("shop.order", *id, "delivery_ids")?.len();
        tx.assign("shop.order", *id, "sent", sent > 0)?;
    }
    Ok(())
}

/// A module that the shop knows nothing about.
fn with_deliveries() -> Res<Builder> {
    let mut b = builder()?;
    b.model("way.delivery", "배송")
        .field(
            "order_id",
            many2one("주문", "shop.order")
                .required()
                .on_delete_cascade(),
        )
        .field("order_total", related("주문 금액", "order_id.total"))
        .done()?;
    b.extend("shop.order")
        .field("delivery_ids", one2many("배송", "way.delivery", "order_id"))
        .field(
            "sent",
            boolean("보냄")
                .compute(count_deliveries, &["delivery_ids"])
                .stored(),
        )
        .on_change(&["state"], open_delivery)
        .on_create(welcome)
        .before("confirm", needs_address)
        .done()?;
    Ok(b)
}

#[test]
fn a_later_module_reacts_to_an_earlier_one() {
    let mut shop = open(with_deliveries().unwrap()).unwrap();
    let (kim, lee, tea) = (shop.kim, shop.lee, shop.tea);
    let id = shop.order(&[(tea, 3)]).unwrap();
    // A clerk has no right to deliveries. The hook is the module's own work, not theirs.
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    let confirm = |tx: &mut Tx| tx.run_action("shop.order", "confirm", &[id], &vals! {});
    shop.db.run(&clerk, confirm).unwrap();
    shop.run(|tx| {
        assert_eq!(tx.text("shop.order", id, "note")?, "1건");
        assert!(tx.flag("shop.order", id, "sent")?);
        let delivery = tx.links("shop.order", id, "delivery_ids")?;
        assert_eq!(
            tx.dec("way.delivery", delivery[0], "order_total")?,
            crate::shop::dec(4500)
        );
        Ok(())
    })
    .unwrap();
    let other = shop
        .run(|tx| tx.create("shop.order", crate::shop::order(lee, &[(tea, 1)])))
        .unwrap();
    let stopped = shop.run(|tx| tx.run_action("shop.order", "confirm", &[other], &vals! {}));
    assert_eq!(refused(stopped), "invalid: 이메일이 없습니다.");
    // Hooks run once for all records of a write, when it is complete.
    shop.run(|tx| {
        let rows = vec![
            crate::shop::order(kim, &[(tea, 1)]),
            crate::shop::order(kim, &[(tea, 1)]),
        ];
        let ids = tx.create_many("shop.order", rows)?;
        assert_eq!(tx.text("shop.order", ids[1], "note")?, "2건");
        tx.write("shop.order", &ids, vals! { "state" => "open" })?;
        assert_eq!(tx.count("way.delivery", field("order_id").is_in(ids))?, 2);
        Ok(())
    })
    .unwrap();
    shop.db.audit().unwrap();
}

fn restless(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let note = tx.text("shop.order", *id, "note")?;
        tx.set("shop.order", *id, "note", format!("{note}."))?;
    }
    Ok(())
}

#[test]
fn hooks_that_never_end_are_stopped() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .on_change(&["note"], restless)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let before = shop.dump().unwrap();
    assert!(refused(shop.run(|tx| tx.set("shop.order", id, "note", "a"))).starts_with("bug:"));
    assert_eq!(shop.dump().unwrap(), before);
}

fn add_gift(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let cup = tx
        .find("shop.product", field("name").eq("찻잔"))?
        .unwrap_or(0);
    for id in ids {
        if tx.flag("shop.order", *id, "is_big")? {
            tx.write(
                "shop.order",
                &[*id],
                vals! { "line_ids" => vec![line(cup, 1)] },
            )?;
        }
    }
    Ok(())
}

#[test]
fn a_hook_can_wait_for_a_computed_value() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .on_change(&["is_big"], add_gift)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    // Only the commit computes `is_big`, and what the hook does then is computed and checked as well.
    shop.run(|tx| {
        let line = tx.links("shop.order", id, "line_ids")?[0];
        tx.set("shop.line", line, "quantity", 100)
    })
    .unwrap();
    assert_eq!(
        shop.run(|tx| tx.dec("shop.order", id, "total")).unwrap(),
        crate::shop::dec(162_000)
    );
    shop.db.audit().unwrap();
}

fn total_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    tx.write("shop.order", ids, vals! { "note" => "합계가 바뀜" })
}

#[test]
fn a_change_hook_is_not_for_new_records() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .on_change(&["total"], total_changed)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    assert_eq!(
        shop.run(|tx| tx.text("shop.order", id, "note")).unwrap(),
        ""
    );
    shop.run(|tx| {
        tx.write(
            "shop.order",
            &[id],
            vals! { "line_ids" => vec![line(tea, 1)] },
        )
    })
    .unwrap();
    assert_eq!(
        shop.run(|tx| tx.text("shop.order", id, "note")).unwrap(),
        "합계가 바뀜"
    );
}

fn bill(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        tx.create("shop.tag", vals! { "name" => format!("청구 {id}") })?;
    }
    Ok(Outcome::Done)
}

#[test]
fn an_action_gets_each_record_once() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .action(Action::new("bill", "청구", bill))
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| tx.run_action("shop.order", "bill", &[id, id], &vals! {}))
        .unwrap();
    assert_eq!(shop.run(|tx| tx.count("shop.tag", Domain::All)).unwrap(), 1);
}

fn ping(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text("shop.tag", *id, "name")?;
        tx.set("shop.tag", *id, "name", format!("{name}!"))?;
    }
    Ok(())
}

#[test]
fn a_hook_that_wakes_itself_ends() {
    let mut b = builder().unwrap();
    b.extend("shop.tag")
        .on_change(&["name"], ping)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let id = shop
        .run(|tx| tx.create("shop.tag", vals! { "name" => "a" }))
        .unwrap();
    let before = shop.dump().unwrap();
    let text = refused(shop.run(|tx| tx.set("shop.tag", id, "name", "b")));
    assert!(text.starts_with("bug:"));
    assert_eq!(shop.dump().unwrap(), before);
}

fn send(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    note(tx, ids, &format!("행동 {}", args.text("way")))?;
    // Another action has its own arguments, and those of this one are back when it is done.
    if !args.has("inner") {
        let inner = vals! { "way" => "안", "inner" => true };
        tx.run_action("shop.order", "send", ids, &inner)?;
        let refused = tx.attempt(|tx| {
            let args = vals! { "way" => "틀림" };
            tx.run_action("shop.order", "finish", ids, &args)
        });
        assert!(refused.is_err());
        // The hooks of an attempt run at its end, in the middle of the action.
        tx.attempt(|tx| tx.write("shop.order", ids, vals! { "state" => "open" }))?;
    }
    Ok(Outcome::Done)
}

fn note(tx: &mut Tx, ids: &[i64], text: &str) -> Res<()> {
    for id in ids {
        let note = tx.text("shop.order", *id, "note")?;
        tx.set("shop.order", *id, "note", format!("{note}{text}, "))?;
    }
    Ok(())
}

/// Also runs without any action, so it must not rely on one.
fn on_state(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    assert!(tx.args().is_empty());
    note(tx, ids, "상태")
}

fn before_send(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let args = tx.args();
    note(tx, ids, &format!("앞 {}", args.text("way")))
}

fn after_send(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let args = tx.args();
    note(tx, ids, &format!("뒤 {}", args.text("way")))
}

#[test]
fn what_runs_around_an_action_sees_its_arguments() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .action(Action::new("send", "보내기", send))
        .before("send", before_send)
        .after("send", after_send)
        .on_change(&["state"], on_state)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| {
        assert!(tx.args().is_empty());
        let args = vals! { "way" => "밖" };
        tx.run_action("shop.order", "send", &[id], &args)?;
        assert!(tx.args().is_empty());
        let note = tx.text("shop.order", id, "note")?;
        assert_eq!(note, "앞 밖, 행동 밖, 앞 안, 행동 안, 뒤 안, 상태, 뒤 밖, ");
        Ok(())
    })
    .unwrap();
}

/// Two people have the same record open, and the right to change it ends with the state that the first of them gives it.
#[test]
fn who_comes_second_is_told_of_the_state_and_not_of_rights() -> Res<()> {
    let mut b = builder()?;
    b.group("way.user", "창고", &["base.user"]);
    b.model("way.box", "상자")
        .field("name", text("이름"))
        .field("is_sent", boolean("보냄"))
        .action(
            Action::new("send", "보내기", |tx, ids, _| {
                tx.write("way.box", ids, vals! { "is_sent" => true })?;
                Ok(Outcome::Done)
            })
            .visible_when(field("is_sent").eq(false))
            .sudo(),
        )
        .permit("base.user", "r", field("name").ne("비밀"))
        .permit("way.user", "u", field("is_sent").eq(false))
        .done()?;
    let mut shop = open(b)?;
    let (id, secret) = shop.run(|tx| {
        let id = tx.create("way.box", vals! { "name" => "상자 1" })?;
        let vals = vals! { "name" => "비밀", "is_sent" => true };
        Ok((id, tx.create("way.box", vals)?))
    })?;
    let guest = Ctx::user(shop.user("guest", &["base.user"])?);
    let user = Ctx::user(shop.user("way", &["way.user"])?);
    let send = |id: i64| move |tx: &mut Tx| tx.run_action("way.box", "send", &[id], &vals! {});
    assert!(refused(shop.db.run(&guest, send(id))).starts_with("access:"));
    shop.db.run(&user, send(id))?;
    assert_eq!(
        refused(shop.db.run(&user, send(id))),
        "invalid: '상자 1'은(는) 지금 상태에서 '보내기'을(를) 할 수 없습니다."
    );
    // The title of what he may not see stays hidden.
    let hidden = refused(shop.db.run(&user, send(secret)));
    assert!(
        hidden.starts_with("access:") && !hidden.contains("비밀"),
        "{hidden}"
    );
    Ok(())
}
