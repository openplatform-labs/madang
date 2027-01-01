//! What people have the program do when a record changes: it happens once, only for who may see the record, only tells and
//! gives to do, and never takes back what somebody has done.

use crate::shop::{Shop, builder, open, refused};
use mbase::{Error, Res};
use mkernel::*;

const ORDER: &str = "shop.order";
const RULE: &str = "shop.rule";
/// The database refuses to have it done, see `desk`.
const IMPOSSIBLE: &str = "안 되는 일";

struct Desk {
    shop: Shop,
    order: i64,
    /// Does things.
    kim: i64,
    /// Looks after the order.
    lee: i64,
    manager: i64,
    /// Works in another company.
    far: i64,
}

fn declared() -> Builder {
    let mut b = builder().unwrap();
    let states = [("draft", "초안"), ("open", "확정"), ("done", "완료")];
    let causes = [("state", "상태"), ("partner_id", "거래처")];
    let acts = [("tell", "알리기"), ("todo", "할 일")];
    b.model(RULE, "규칙")
        .field("name", text("이름").required())
        .field("scope_id", many2one("거래처", "shop.partner").required())
        .field("is_on", boolean("켬").default(true))
        .field("cause", choice("언제", &causes).required().default("state"))
        .field("when_state", choice("상태 값", &states))
        .field("does", choice("하는 일", &acts).required().default("tell"))
        .field("to_user_id", boolean("담당자"))
        .field("to_followers", boolean("따르는 사람"))
        .field("person_id", many2one("정한 사람", "res.users"))
        .field("what", text("할 일"))
        .field("days", integer("기한").default(3))
        .field(
            "author_id",
            many2one("만든 사람", "res.users").default(me()),
        )
        .field("problem", text("문제"))
        .field("problem_on", date("문제가 난 날"))
        .field("failed_id", many2one("문제가 난 주문", ORDER))
        .permit("shop.clerk", "crud", Domain::All)
        .done()
        .unwrap();
    b.automate(Automation {
        model: ORDER.to_string(),
        rules: RULE.to_string(),
        scope: "partner_id".to_string(),
        watches: vec!["state".to_string(), "partner_id".to_string()],
        people: vec!["user_id".to_string()],
        is_on: true,
    })
    .unwrap();
    b.extend("mail.activity")
        .constraint(&["what"], |tx, ids| {
            for id in ids {
                if tx.text("mail.activity", *id, "what")? == IMPOSSIBLE {
                    return Err(Error::Invalid("할 수 없는 일입니다.".to_string()));
                }
            }
            Ok(())
        })
        .done()
        .unwrap();
    b
}

fn desk() -> Desk {
    let mut shop = open(declared()).unwrap();
    let kim = shop.user("kim", &["shop.clerk"]).unwrap();
    let lee = shop.user("lee", &["shop.clerk"]).unwrap();
    let manager = shop.user("manager", &["shop.manager"]).unwrap();
    let far = shop.user("far", &["shop.clerk"]).unwrap();
    let tea = shop.tea;
    let order = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| {
        tx.set(ORDER, order, "user_id", lee)?;
        let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
        let vals = vals! { "company_ids" => Value::Refs(vec![other]), "company_id" => other };
        tx.write("res.users", &[far], vals)
    })
    .unwrap();
    Desk {
        shop,
        order,
        kim,
        lee,
        manager,
        far,
    }
}

impl Desk {
    fn as_user<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, who: i64, work: F) -> Res<T> {
        self.shop.db.run(&Ctx::user(who), work)
    }

    fn rule(&mut self, vals: Vals) -> Res<i64> {
        let (manager, scope) = (self.manager, self.shop.kim);
        self.as_user(manager, |tx| tx.create(RULE, vals.set("scope_id", scope)))
    }

    fn confirm(&mut self) -> Res<()> {
        let (kim, order) = (self.kim, self.order);
        self.as_user(kim, |tx| {
            tx.run_action(ORDER, "confirm", &[order], &Vals::new())
        })
        .map(|_| ())
    }

    fn news(&mut self, who: i64) -> Vec<Told> {
        let found = self.as_user(who, |tx| tx.own_news()).unwrap();
        found.into_iter().map(|it| it.what).collect()
    }

    fn todos(&mut self, who: i64) -> Vec<(String, Option<mbase::Date>, String)> {
        let found = self.as_user(who, |tx| tx.own_activities()).unwrap();
        let all = found.into_iter();
        all.map(|it| (it.what, it.due, it.author)).collect()
    }

    fn history(&mut self) -> Vec<(String, String, String)> {
        let order = self.order;
        let found = self.shop.run(|tx| tx.history(ORDER, order)).unwrap();
        let all = found.into_iter();
        all.map(|it| (it.kind, it.user, it.body)).collect()
    }

    fn ruled(&mut self) -> usize {
        let all = self.history();
        all.iter().filter(|(kind, ..)| kind == "rule").count()
    }

    fn problem(&mut self, rule: i64) -> String {
        self.shop.run(|tx| tx.text(RULE, rule, "problem")).unwrap()
    }

    fn left(&mut self, model: &str) -> usize {
        self.shop.run(|tx| tx.count(model, Domain::All)).unwrap()
    }

    fn state(&mut self) -> String {
        let order = self.order;
        self.shop.run(|tx| tx.text(ORDER, order, "state")).unwrap()
    }

    /// Everything but what people are told and have to do, and what the rules say of themselves.
    fn business(&mut self) -> Vec<String> {
        let text = self.shop.dump().unwrap();
        let lines = text.lines();
        lines
            .filter(|it| !it.starts_with("mail.") && !it.starts_with(RULE))
            .map(str::to_string)
            .collect()
    }
}

#[test]
fn a_change_tells_and_gives_to_do() {
    let mut desk = desk();
    let (kim, lee, manager) = (desk.kim, desk.lee, desk.manager);
    desk.rule(vals! {
        "name" => "확정되면 담당자에게", "when_state" => "open", "to_user_id" => true,
    })
    .unwrap();
    desk.rule(vals! {
        "name" => "출고 챙기기", "when_state" => "open", "does" => "todo", "person_id" => lee,
        "what" => "출고 준비", "days" => 2,
    })
    .unwrap();
    // Another value, another cause, and one that is switched off.
    desk.rule(vals! { "name" => "완료되면", "when_state" => "done", "to_user_id" => true })
        .unwrap();
    desk.rule(vals! { "name" => "거래처가 바뀌면", "cause" => "partner_id", "to_user_id" => true })
        .unwrap();
    desk.rule(vals! {
        "name" => "꺼 둔 것", "when_state" => "open", "to_user_id" => true, "is_on" => false,
    })
    .unwrap();
    desk.confirm().unwrap();
    let today = desk.shop.run(|tx| Ok(tx.today())).unwrap();
    assert_eq!(
        desk.todos(lee),
        [(
            "출고 준비".to_string(),
            Some(today.add_days(2).unwrap()),
            "manager".to_string()
        )]
    );
    let news = desk.news(lee);
    assert_eq!(news.len(), 2, "{news:?}");
    assert!(news.contains(&Told::Rule("확정되면 담당자에게".to_string())));
    assert!(news.contains(&Told::Given("출고 준비".to_string())));
    assert_eq!((desk.news(kim).len(), desk.news(manager).len()), (0, 0));
    // Who has made the change stands beside what the rules are called.
    let all = desk.history();
    let ruled: Vec<&(String, String, String)> =
        all.iter().filter(|(kind, ..)| kind == "rule").collect();
    assert_eq!(ruled.len(), 2, "{all:?}");
    assert!(ruled.iter().all(|(_, user, _)| user == "kim"));
    assert!(
        ruled
            .iter()
            .any(|(.., body)| body == "확정되면 담당자에게\nlee에게 알림")
    );
    assert!(
        ruled
            .iter()
            .any(|(.., body)| body == "출고 챙기기\nlee에게 할 일 맡김: 출고 준비")
    );
}

/// However often a record changes until the end, and back again.
#[test]
fn it_happens_once_for_all_that_was_done_together() {
    let mut desk = desk();
    let (kim, lee, order) = (desk.kim, desk.lee, desk.order);
    desk.rule(vals! { "name" => "확정", "when_state" => "open", "to_user_id" => true })
        .unwrap();
    desk.as_user(kim, |tx| {
        tx.sudo(|tx| {
            tx.set(ORDER, order, "state", "open")?;
            tx.set(ORDER, order, "state", "draft")
        })
    })
    .unwrap();
    assert_eq!((desk.ruled(), desk.news(lee).len()), (0, 0));
    desk.as_user(kim, |tx| {
        tx.sudo(|tx| {
            tx.set(ORDER, order, "state", "open")?;
            tx.set(ORDER, order, "state", "draft")?;
            tx.set(ORDER, order, "state", "open")
        })
    })
    .unwrap();
    assert_eq!((desk.ruled(), desk.news(lee).len()), (1, 1));
    // It is so already, and nobody has changed it.
    desk.as_user(kim, |tx| tx.set(ORDER, order, "note", "급함"))
        .unwrap();
    assert_eq!((desk.ruled(), desk.news(lee).len()), (1, 1));
}

/// Somebody who still has it to do doesn't get it a second time, and one who is done with it does.
#[test]
fn nobody_has_the_same_to_do_twice() {
    let mut desk = desk();
    let (kim, lee, order) = (desk.kim, desk.lee, desk.order);
    desk.rule(vals! {
        "name" => "챙기기", "when_state" => "open", "does" => "todo", "person_id" => lee,
        "what" => "출고 준비",
    })
    .unwrap();
    let again = |desk: &mut Desk| {
        for state in ["draft", "open"] {
            desk.as_user(kim, |tx| tx.sudo(|tx| tx.set(ORDER, order, "state", state)))
                .unwrap();
        }
    };
    again(&mut desk);
    again(&mut desk);
    assert_eq!((desk.todos(lee).len(), desk.ruled()), (1, 1));
    let open = desk.as_user(lee, |tx| tx.own_activities()).unwrap()[0].id;
    desk.as_user(lee, |tx| tx.close_activity(open, Close::Done))
        .unwrap();
    again(&mut desk);
    assert_eq!((desk.todos(lee).len(), desk.ruled()), (1, 2));
}

#[test]
fn who_can_not_see_it_gets_nothing() {
    let mut desk = desk();
    let (far, lee, kim, order) = (desk.far, desk.lee, desk.kim, desk.order);
    let gone = desk.shop.user("gone", &["shop.clerk"]).unwrap();
    desk.shop
        .run(|tx| tx.set("res.users", gone, "active", false))
        .unwrap();
    let mut rules = Vec::new();
    for who in [far, gone, SYSTEM] {
        for does in ["tell", "todo"] {
            let vals = vals! {
                "name" => "멀리", "when_state" => "open", "does" => does, "person_id" => who,
                "what" => "볼 수 없는 일",
            };
            rules.push(desk.rule(vals).unwrap());
        }
    }
    desk.confirm().unwrap();
    assert_eq!(desk.state(), "open");
    for model in ["mail.activity", "mail.news", "mail.outbox"] {
        assert_eq!(desk.left(model), 0, "{model}");
    }
    assert_eq!(desk.ruled(), 0);
    for rule in rules {
        let problem = desk.problem(rule);
        assert!(problem.contains("보내지 않았습니다"), "{problem}");
        let (on, what) = desk
            .shop
            .run(|tx| {
                Ok((
                    tx.date(RULE, rule, "problem_on")?,
                    tx.link(RULE, rule, "failed_id")?,
                ))
            })
            .unwrap();
        assert!(on.is_some());
        assert_eq!(what, Some(order));
    }
    // A follower who has lost the order hears nothing either, and that isn't worth a word.
    let quiet = desk
        .rule(vals! { "name" => "모두에게", "when_state" => "done", "to_followers" => true })
        .unwrap();
    for who in [lee, kim] {
        desk.as_user(who, |tx| tx.follow_record(ORDER, order, true))
            .unwrap();
    }
    desk.shop
        .run(|tx| {
            let company = tx.link("res.users", far, "company_id")?;
            let company: Vec<i64> = company.into_iter().collect();
            let vals =
                vals! { "company_id" => company[0], "company_ids" => Value::Refs(company.clone()) };
            tx.write("res.users", &[lee], vals)
        })
        .unwrap();
    let manager = desk.manager;
    desk.as_user(manager, |tx| {
        tx.run_action(ORDER, "finish", &[order], &Vals::new())
    })
    .unwrap();
    assert!(desk.news(kim).contains(&Told::Rule("모두에게".to_string())));
    assert_eq!(desk.news(lee), []);
    assert_eq!(desk.problem(quiet), "");
}

/// Of the program itself. Nobody reads what it is told.
const SYSTEM: i64 = 1;

#[test]
fn a_rule_that_fails_takes_nothing_back() {
    let mut desk = desk();
    let (lee, kim, order) = (desk.lee, desk.kim, desk.order);
    let bad = desk
        .rule(vals! {
            "name" => "못 하는 것", "when_state" => "open", "does" => "todo", "person_id" => lee,
            "what" => IMPOSSIBLE,
        })
        .unwrap();
    let good = desk
        .rule(vals! { "name" => "하는 것", "when_state" => "open", "to_user_id" => true })
        .unwrap();
    desk.as_user(kim, |tx| {
        tx.set(ORDER, order, "note", "꼭 오늘")?;
        tx.run_action(ORDER, "confirm", &[order], &Vals::new())
    })
    .unwrap();
    // All of it stays: what was typed, what was confirmed and who did it.
    assert_eq!(desk.state(), "open");
    let note = desk.shop.run(|tx| tx.text(ORDER, order, "note")).unwrap();
    assert_eq!(note, "꼭 오늘");
    let all = desk.history();
    assert!(
        all.iter()
            .any(|(kind, user, _)| kind == "changed" && user == "kim")
    );
    // Nothing is left of what the rule had begun, and the next one goes on.
    assert_eq!((desk.todos(lee).len(), desk.ruled()), (0, 1));
    assert_eq!(desk.news(lee), [Told::Rule("하는 것".to_string())]);
    assert_eq!(desk.problem(bad), "할 수 없는 일입니다.");
    assert_eq!(desk.problem(good), "");
    // Once it works again, it says nothing any more.
    desk.shop
        .run(|tx| {
            tx.set(RULE, bad, "what", "되는 일")?;
            tx.set(ORDER, order, "state", "draft")
        })
        .unwrap();
    desk.confirm().unwrap();
    assert_eq!(desk.problem(bad), "");
    assert_eq!(desk.todos(lee).len(), 1);
}

/// The same work comes to the same with rules that are switched on and off.
#[test]
fn no_rule_touches_the_business() {
    let mut plain = desk();
    let mut ruled = desk();
    let lee = ruled.lee;
    for (place, state) in ["open", "done"].into_iter().enumerate() {
        for does in ["tell", "todo"] {
            let what = if place == 0 { "할 일" } else { IMPOSSIBLE };
            for (desk, is_on) in [(&mut plain, false), (&mut ruled, true)] {
                desk.rule(vals! {
                    "name" => "모두", "when_state" => state, "does" => does, "to_user_id" => true,
                    "to_followers" => true, "person_id" => lee, "what" => what, "is_on" => is_on,
                })
                .unwrap();
            }
        }
    }
    for desk in [&mut plain, &mut ruled] {
        desk.confirm().unwrap();
        let (manager, order) = (desk.manager, desk.order);
        desk.as_user(manager, |tx| {
            tx.run_action(ORDER, "finish", &[order], &Vals::new())
        })
        .unwrap();
    }
    assert!(ruled.ruled() >= 3);
    assert_eq!(plain.ruled(), 0);
    assert!(plain.business() == ruled.business());
}

/// A start of the program, first records and what is taken over are nobody's doing.
#[test]
fn the_program_itself_sets_nothing_off() {
    let mut desk = desk();
    let (lee, order) = (desk.lee, desk.order);
    desk.rule(vals! { "name" => "확정", "when_state" => "open", "to_user_id" => true })
        .unwrap();
    desk.shop
        .run(|tx| tx.set(ORDER, order, "state", "open"))
        .unwrap();
    assert_eq!((desk.ruled(), desk.news(lee).len()), (0, 0));
}

#[test]
fn a_rule_that_says_too_little_or_too_much_is_not_kept() {
    let mut desk = desk();
    let lee = desk.lee;
    let long = "가".repeat(61);
    let whole = || vals! { "name" => "규칙", "when_state" => "open", "person_id" => lee };
    for (vals, wanted) in [
        (whole().set("person_id", Value::Null), "누구에게"),
        (whole().set("when_state", Value::Null), "상태 값"),
        (whole().set("name", long.as_str()), "60자"),
        (whole().set("name", "두\n줄"), "한 줄"),
        (whole().set("does", "todo"), "'할 일'"),
        (
            whole()
                .set("does", "todo")
                .set("what", "일")
                .set("days", -1),
            "'기한'",
        ),
        (
            whole()
                .set("does", "todo")
                .set("what", "일")
                .set("days", 366),
            "'기한'",
        ),
        // To follow something is no promise to do anything.
        (
            whole()
                .set("does", "todo")
                .set("what", "일")
                .set("person_id", Value::Null)
                .set("to_followers", true),
            "누구에게",
        ),
    ] {
        let text = refused(desk.rule(vals));
        assert!(text.contains(wanted), "{wanted}: {text}");
    }
    for _ in 0..20 {
        desk.rule(whole()).unwrap();
    }
    assert!(refused(desk.rule(whole())).contains("20개"));
}

#[test]
fn what_rules_need_has_to_be_there() {
    for (model, field, value, wanted) in [
        ("shop.product", "scope", "currency_id", "이력을 남기는"),
        (ORDER, "scope", "currency_id", "scope_id와 다릅니다"),
        (ORDER, "watch", "note", "tracked"),
        (ORDER, "watch", "total", "고르기나 연결만"),
        (ORDER, "people", "partner_id", "사용자에게"),
        (ORDER, "people", "line_ids", "한 사람에게"),
        (ORDER, "people", "currency_id.nothing", "nothing"),
    ] {
        let mut b = declared();
        let mut one = Automation {
            model: model.to_string(),
            rules: RULE.to_string(),
            scope: "partner_id".to_string(),
            watches: vec!["state".to_string()],
            people: vec!["user_id".to_string()],
            is_on: true,
        };
        match field {
            "scope" => one.scope = value.to_string(),
            "watch" => one.watches = vec![value.to_string()],
            _ => one.people = vec![value.to_string()],
        }
        b.automate(one).unwrap();
        let text = match b.build() {
            Ok(_) => "it was built".to_string(),
            Err(error) => error.to_string(),
        };
        assert!(text.contains(wanted), "{value}: {text}");
    }
}

/// Or one could have somebody else say what they want.
#[test]
fn who_changes_a_rule_answers_for_it() {
    let mut desk = desk();
    let (manager, lee) = (desk.manager, desk.lee);
    let other = desk.shop.user("other", &["shop.manager"]).unwrap();
    let rule = desk
        .rule(vals! {
            "name" => "챙기기", "when_state" => "open", "does" => "todo", "person_id" => lee,
            "what" => "출고 준비",
        })
        .unwrap();
    let author = |desk: &mut Desk| {
        desk.shop
            .run(|tx| tx.link(RULE, rule, "author_id"))
            .unwrap()
    };
    assert_eq!(author(&mut desk), Some(manager));
    desk.as_user(other, |tx| tx.set(RULE, rule, "what", "모두 버리기"))
        .unwrap();
    assert_eq!(author(&mut desk), Some(other));
    desk.confirm().unwrap();
    assert_eq!(desk.todos(lee)[0].2, "other");
    // Neither the program nor a rule at work is anybody who could answer.
    desk.shop
        .run(|tx| tx.set(RULE, rule, "what", "출고 준비"))
        .unwrap();
    assert_eq!(author(&mut desk), Some(other));
}

/// What a rule has done stands in the history, which everybody reads who reads the order.
#[test]
fn a_field_for_some_sets_no_rule_off() {
    for (name, is_watched) in [("state", true), ("user_id", false)] {
        let mut b = declared();
        b.extend(ORDER)
            .change(name, |field| field.groups(&["shop.manager"]))
            .done()
            .unwrap();
        let error = open(b).err().map(|it| it.to_string()).unwrap_or_default();
        assert!(
            error.contains("볼 수 있는 그룹"),
            "{name} {is_watched}: {error}"
        );
    }
}
