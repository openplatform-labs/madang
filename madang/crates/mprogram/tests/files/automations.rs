//! A module that comes as a file and lets its people write rules for its documents.

use crate::common::{faults, load};
use mbase::{Json, Res};
use mkernel::*;
use mpackage::compare::compare;
use mpackage::declare::{self, Base};
use mpackage::store::{Asks, permissions};
use mprogram::standard;
use mui::testing::{Browser, open_with, user};
use mui::{App, Channels};

const CHORES: &str = r#"module chores "잔일"
  maker sample
  version 1.0.0
  language 1
  platform 1
  summary "잔일을 나눕니다."
  needs app_base
  reads res.users: name

group chores.user "잔일" includes base.user

model chores.room "방"
  field name text "이름" required
  field owner_id link res.users "주인" required default me on_delete refuse
  field shut yesno "닫힘"
  field rule_ids lines chores.rule.scope_id "규칙"
  allow chores.user read where shut == no or owner_id == me
  allow chores.user create, write where owner_id == me

model chores.chore "잔일"
  field name text "이름" required
  field room_id link chores.room "방" required on_delete refuse
  field user_id link res.users "맡은 사람" tracked on_delete refuse
  field until date "언제까지" tracked
  field state choice "상태" tracked default "open"
    open "남음"
    done "끝남"
  allow chores.user read with room_id
  allow chores.user create, write where room_id.owner_id == me or user_id == me

model chores.rule "규칙"
  allow chores.user read with scope_id
  allow chores.user create, write, delete where scope_id.owner_id == me

automates chores.chore by chores.rule in room_id
  watch state, user_id
  people user_id, room_id.owner_id

menu crm chores "잔일"

list chores.rule "규칙" in chores
  columns name, scope_id, cause, when_state, does, problem
  new "새 규칙"

form chores.chore
  section main "잔일": name, room_id, user_id, state

about
  {"version":"1.0","createSurface":{"surfaceId":"about","catalogId":"urn:madang:catalog:1","components":[
    {"id":"root","component":"Column","children":["intro"]},
    {"id":"intro","component":"Text","text":"잔일을 나눕니다."}
  ]}}
"#;
const ROOM: &str = "chores.room";
const CHORE: &str = "chores.chore";
const RULE: &str = "chores.rule";

/// The module with something more.
fn with(more: &str) -> String {
    CHORES.replace("\nabout\n", &format!("\n{more}\nabout\n"))
}

struct Home {
    app: App,
    kim: i64,
    lee: i64,
    room: i64,
    chore: i64,
}

fn home(registry: Registry, views: Channels) -> Home {
    let app = open_with(registry, views, None).unwrap();
    let kim = user(&app, "kim", &["chores.user"]).unwrap();
    let lee = user(&app, "lee", &["chores.user"]).unwrap();
    let (room, chore) = app
        .run(&Ctx::user(kim), |tx| {
            let room = tx.create(ROOM, vals! { "name" => "부엌" })?;
            let chore = tx.create(CHORE, vals! { "name" => "설거지", "room_id" => room })?;
            Ok((room, chore))
        })
        .unwrap();
    Home {
        app,
        kim,
        lee,
        room,
        chore,
    }
}

impl Home {
    fn rule(&self, vals: Vals) -> Res<i64> {
        let room = self.room;
        self.app.run(&Ctx::user(self.kim), |tx| {
            tx.create(RULE, vals.set("scope_id", room))
        })
    }

    fn set(&self, who: i64, field: &str, value: Value) -> Res<()> {
        self.app.run(&Ctx::user(who), |tx| {
            tx.set(CHORE, self.chore, field, value)
        })
    }

    fn todos(&self, who: i64) -> Vec<String> {
        let found = self.app.run(&Ctx::user(who), |tx| tx.own_activities());
        found.unwrap().into_iter().map(|it| it.what).collect()
    }

    fn ruled(&self) -> Vec<String> {
        let read = |tx: &mut Tx| tx.history(CHORE, self.chore);
        let all = self.app.run(&Ctx::system(), read).unwrap().into_iter();
        all.filter(|it| it.kind == "rule")
            .map(|it| it.body)
            .collect()
    }

    fn text(&self, model: &str, id: i64, name: &str) -> String {
        self.app
            .run(&Ctx::system(), |tx| tx.text(model, id, name))
            .unwrap()
    }
}

#[test]
fn people_write_rules_on_the_screen() {
    let (registry, views) = load(&[CHORES]).unwrap();
    let home = home(registry, views);
    let mut page = Browser::of(&home.app, home.kim).unwrap();
    page.visit(&format!("form/{RULE}/new")).unwrap();
    let shown = |page: &Browser<'_>, name: &str| {
        let wanted = format!("/draft/{name}");
        let mut all = page.components("main").iter();
        all.any(|it| {
            it.path("/value/@path")
                .and_then(Json::as_str)
                .is_some_and(|path| path == wanted)
        })
    };
    // Only what this rule can use is asked for.
    assert!(shown(&page, "when_state") && shown(&page, "to_followers"));
    assert!(!shown(&page, "what") && !shown(&page, "days"));
    let pick = |id: i64, label: &str| {
        Json::obj(vec![
            ("id", Json::from(id.to_string().as_str())),
            ("label", Json::from(label)),
        ])
    };
    for (name, value) in [
        ("name", Json::from("끝나면 주인에게")),
        ("scope_id", pick(home.room, "부엌")),
        ("when_state", Json::from("done")),
        ("to_room_id_owner_id", Json::Bool(true)),
    ] {
        page.put("main", &format!("/draft/{name}"), value);
    }
    page.press("main", "save", "action", &[]).unwrap();
    assert_eq!(
        page.notice(),
        "저장했습니다.",
        "{}",
        page.data("main", "/errors")
    );
    home.set(home.kim, "user_id", home.lee.into()).unwrap();
    home.set(home.lee, "state", "done".into()).unwrap();
    assert_eq!(home.ruled(), ["끝나면 주인에게\nkim에게 알림"]);
    page.visit("home").unwrap();
    let all = format!("{:?}", page.data("main", ""));
    assert!(all.contains("자동화 '끝나면 주인에게'"), "{all}");
    page.visit(&format!("form/{CHORE}/{}", home.chore)).unwrap();
    let all = format!("{:?}", page.data("main", "/log"));
    assert!(
        all.contains("자동화 '끝나면 주인에게': kim에게 알림") && all.contains("lee"),
        "{all}"
    );
}

/// The module tries its best to have one rule lead to the next: when a rule has failed, a script of its own changes what
/// the other rule waits for, and back again. None of it happens.
#[test]
fn rules_that_would_call_each_other_run_once() {
    let circle = with(
        r#"react on chores.rule when problem
  if this.failed_id != empty
    if this.failed_id.state == "done"
      set this.failed_id.state = "open"
    else
      set this.failed_id.state = "done"
"#,
    );
    let (registry, views) = load(&[&circle]).unwrap();
    let home = home(registry, views);
    home.app
        .run(&Ctx::user(home.kim), |tx| {
            tx.set(ROOM, home.room, "shut", true)
        })
        .unwrap();
    // Lee can't see the chore in the shut room, so both of them fail.
    let mut rules = Vec::new();
    for state in ["done", "open"] {
        let vals = vals! {
            "name" => state, "when_state" => state, "does" => "todo", "what" => state,
            "person_id" => home.lee, "to_room_id_owner_id" => true,
        };
        rules.push(home.rule(vals).unwrap());
    }
    home.set(home.kim, "state", "done".into()).unwrap();
    assert_eq!(home.text(CHORE, home.chore, "state"), "done");
    assert_eq!(home.todos(home.kim), ["done"]);
    assert_eq!(home.todos(home.lee), Vec::<String>::new());
    assert_eq!(home.ruled().len(), 1);
    assert!(
        home.text(RULE, rules[0], "problem")
            .contains("보내지 않았습니다")
    );
    assert_eq!(home.text(RULE, rules[1], "problem"), "");
    // The script works as long as it isn't a rule that it follows.
    home.app
        .run(&Ctx::system(), |tx| {
            tx.set(RULE, rules[0], "problem", "사람이 적음")
        })
        .unwrap();
    assert_eq!(home.text(CHORE, home.chore, "state"), "open");
}

/// Whom it goes to is decided by what they may see after the change.
#[test]
fn a_new_person_gets_it_and_the_rule_widens_nothing() {
    let (registry, views) = load(&[CHORES]).unwrap();
    let home = home(registry, views);
    home.rule(vals! {
        "name" => "맡기면", "cause" => "user_id", "does" => "todo", "what" => "살펴보기",
        "to_user_id" => true,
    })
    .unwrap();
    home.set(home.kim, "user_id", home.lee.into()).unwrap();
    assert_eq!(home.todos(home.lee), ["살펴보기"]);
    home.app
        .run(&Ctx::user(home.kim), |tx| {
            tx.set(ROOM, home.room, "shut", true)
        })
        .unwrap();
    home.set(home.kim, "user_id", Value::Null).unwrap();
    home.set(home.kim, "user_id", home.lee.into()).unwrap();
    assert_eq!(home.ruled().len(), 1);
    let seen = home.app.run(&Ctx::user(home.lee), |tx| {
        tx.search(CHORE, Domain::All).map(|all| all.len())
    });
    assert_eq!(seen.unwrap(), 0);
    // Who doesn't own the room writes no rules for it, and doesn't even read them.
    let other = home.app.run(&Ctx::user(home.lee), |tx| {
        tx.create(
            RULE,
            vals! { "name" => "몰래", "scope_id" => home.room, "when_state" => "done", "to_user_id" => true },
        )
    });
    assert!(other.is_err());
    let read = home
        .app
        .run(&Ctx::user(home.lee), |tx| tx.search(RULE, Domain::All));
    assert_eq!(read.unwrap(), Vec::<i64>::new());
}

/// The rules stay, and do nothing.
#[test]
fn a_module_that_rests_runs_no_rules() {
    let names = standard::names_of(standard::MODULES).unwrap();
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let mut packages = declare::read_all(&[CHORES.to_string()]).unwrap();
    packages[0].is_off = true;
    let (registry, views) = declare::declare(&base, &packages).unwrap();
    let app = open_with(registry, views, None).unwrap();
    let kim = user(&app, "kim", &["chores.user"]).unwrap();
    let (chore, rule) = app
        .run(&Ctx::system(), |tx| {
            let room = tx.create(ROOM, vals! { "name" => "부엌", "owner_id" => kim })?;
            let chore = tx.create(CHORE, vals! { "name" => "설거지", "room_id" => room })?;
            let rule = vals! {
                "name" => "끝나면", "scope_id" => room, "when_state" => "done",
                "to_room_id_owner_id" => true, "does" => "todo", "what" => "보기",
            };
            Ok((chore, tx.create(RULE, rule)?))
        })
        .unwrap();
    let left = app
        .run(&Ctx::user(kim), |tx| {
            tx.sudo(|tx| tx.set(CHORE, chore, "state", "done"))?;
            tx.own_activities()
        })
        .unwrap();
    assert!(left.is_empty());
    let kept = app.run(&Ctx::system(), |tx| tx.exists(RULE, rule)).unwrap();
    assert!(kept);
}

#[test]
fn what_rules_can_not_watch_does_not_start() {
    assert_eq!(faults(&[CHORES]), "");
    for (old, new, wanted) in [
        ("  watch state, user_id\n", "", "watch"),
        ("  people user_id, room_id.owner_id\n", "", "people"),
        ("watch state, user_id", "watch state, state", "두 번"),
        ("  people user_id", "  watch user_id", "두 번"),
        ("  people user_id", "  folks user_id", "folks"),
        ("watch state, user_id", "watch state, name", "tracked"),
        ("watch state, user_id", "watch until", "choice나 link만"),
        (
            "\"맡은 사람\" tracked",
            "\"맡은 사람\" tracked only_for chores.user",
            "only_for",
        ),
        (
            "\"주인\" required",
            "\"주인\" only_for chores.user required",
            "only_for",
        ),
        ("watch state, user_id", "watch nothing", "nothing"),
        (
            "people user_id, room_id.owner_id",
            "people room_id",
            "사용자로",
        ),
        (
            "people user_id, room_id.owner_id",
            "people room_id.name",
            "사용자로",
        ),
        ("in room_id\n", "in name\n", "link가 아닙니다"),
        (
            "automates chores.chore by",
            "automates res.partner by",
            "이 모듈의 모델",
        ),
        ("by chores.rule in", "by chores.chore in", "따로 선언"),
        ("by chores.rule in", "by chores.other in", "따로 선언"),
        (
            "model chores.rule \"규칙\"\n",
            "model chores.rule \"규칙\"\n  field problem text \"문제\"\n",
            "자동화가 만드는 필드",
        ),
    ] {
        assert_eq!(CHORES.matches(old).count(), 1, "{old}");
        let all = faults(&[&CHORES.replace(old, new)]);
        assert!(!all.is_empty() && all.contains(wanted), "{new}: {all}");
    }
    let form = with("form chores.rule\n  section main \"규칙\": name\n");
    assert!(faults(&[&form]).contains("마당이 만듭니다"));
    let twice =
        with("automates chores.chore by chores.room in room_id\n  watch state\n  people user_id\n");
    assert!(faults(&[&twice]).contains("두 번"));
}

#[test]
fn an_administrator_sees_it_as_a_permission() {
    let read = |text: &str| declare::read_all(&[text.to_string()]).unwrap().remove(0);
    let wanted = "바뀌면 사람이 정한 대로 알리거나 할 일을 맡김: chores.chore";
    let told = permissions(&read(CHORES)).join("\n");
    assert!(told.contains(wanted), "{told}");
    assert_eq!(
        Asks::of(&read(CHORES)).automates,
        ["chores.chore: chores.rule"]
    );
    let start = CHORES.find("automates ").unwrap();
    let end = CHORES.find("menu crm").unwrap();
    let quiet = CHORES
        .replace(CHORES.get(start..end).unwrap(), "")
        .replace("  field rule_ids lines chores.rule.scope_id \"규칙\"\n", "")
        .replace(
            "model chores.rule \"규칙\"\n",
            "model chores.rule \"규칙\"\n  field scope_id link chores.room \"방\"\n",
        );
    let found = compare((&read(&quiet), &quiet), (&read(CHORES), CHORES));
    let gains: Vec<&str> = found.gains.iter().map(|gain| gain.text.as_str()).collect();
    assert!(gains.join("\n").contains(wanted), "{gains:?}");
    let other = CHORES.replace("watch state, user_id", "watch state");
    let found = compare((&read(CHORES), CHORES), (&read(&other), &other));
    let rules = found.rules.join("\n");
    assert!(rules.contains("바뀜: 자동화 chores.chore"), "{rules}");
}

/// What is given to do comes from the author of the rule, so nobody makes one in the name of somebody else.
#[test]
fn a_rule_is_by_who_has_made_it() {
    let (registry, views) = load(&[CHORES]).unwrap();
    let home = home(registry, views);
    let rule = home
        .rule(vals! { "name" => "알림", "when_state" => "done", "to_room_id_owner_id" => true })
        .unwrap();
    let by = |rule: i64| {
        home.app
            .run(&Ctx::system(), |tx| tx.link(RULE, rule, "author_id"))
            .unwrap()
    };
    assert_eq!(by(rule), Some(home.kim));
    // Of somebody who was in charge before, and in trouble.
    home.app
        .run(&Ctx::system(), |tx| {
            let chore = home.chore;
            let vals = vals! { "author_id" => home.lee, "problem" => "문제", "failed_id" => chore };
            tx.write(RULE, &[rule], vals)
        })
        .unwrap();
    // No form takes it from a person, not even from one who sends it by hand.
    let mut page = Browser::of(&home.app, home.kim).unwrap();
    page.visit(&format!("form/{RULE}/{rule}")).unwrap();
    page.press("main", "edit", "action", &[]).unwrap();
    page.put("main", "/draft/author_id", Json::from(home.kim));
    page.press("main", "save", "action", &[]).unwrap();
    let told = format!("{:?}", page.data("main", "/notice"));
    assert!(
        told.contains("고칠 수 없는 항목입니다: author_id"),
        "{told}"
    );
    assert_eq!(by(rule), Some(home.lee));
    assert_eq!(home.text(RULE, rule, "problem"), "문제");
    let copy = home
        .app
        .run(&Ctx::user(home.kim), |tx| tx.copy(RULE, rule, vals! {}))
        .unwrap();
    assert_eq!(by(copy), Some(home.kim));
    assert_eq!(home.text(RULE, copy, "problem"), "");
}
