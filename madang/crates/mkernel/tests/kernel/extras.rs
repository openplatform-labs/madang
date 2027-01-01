//! What companies add to their documents: each has its own, whoever reads the document reads it, and nothing of the
//! business hangs on it.

use crate::shop::{Shop, builder, open, refused};
use mbase::{Date, Dec, Res};
use mkernel::*;

const ORDER: &str = "shop.order";
const EXTRA: &str = "ir.extra";
const VALUE: &str = "ir.extra.value";

struct Desk {
    shop: Shop,
    order: i64,
    other_order: i64,
    other: i64,
    kim: i64,
    /// Works in the other company.
    far: i64,
    /// Has no right to orders.
    guest: i64,
    root: i64,
}

fn declared() -> Builder {
    let mut b = builder().unwrap();
    b.take_extras(ORDER, "company_id").unwrap();
    b
}

fn desk() -> Desk {
    let mut shop = open(declared()).unwrap();
    let kim = shop.user("kim", &["shop.manager"]).unwrap();
    let far = shop.user("far", &["shop.manager"]).unwrap();
    let guest = shop.user("guest", &["base.user"]).unwrap();
    let root = shop.user("root", &["base.system"]).unwrap();
    let tea = shop.tea;
    let order = shop.order(&[(tea, 1)]).unwrap();
    let other_order = shop.order(&[(tea, 2)]).unwrap();
    let other = shop
        .run(|tx| {
            let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
            let vals = vals! { "company_ids" => Value::Refs(vec![other]), "company_id" => other };
            tx.write("res.users", &[far], vals)?;
            tx.set(ORDER, other_order, "company_id", other)?;
            Ok(other)
        })
        .unwrap();
    Desk {
        shop,
        order,
        other_order,
        other,
        kim,
        far,
        guest,
        root,
    }
}

fn options(names: &[&str]) -> Vec<Cmd> {
    let all = names.iter();
    all.map(|name| Cmd::Create(vals! { "name" => *name }))
        .collect()
}

impl Desk {
    fn as_user<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, who: i64, work: F) -> Res<T> {
        let ctx = if who == self.root {
            Ctx::at(Channel::Admin, who)
        } else {
            Ctx::user(who)
        };
        self.shop.db.run(&ctx, work)
    }

    fn add(&mut self, name: &str, kind: &str) -> Res<i64> {
        let root = self.root;
        let mut vals = vals! { "name" => name, "model" => ORDER, "kind" => kind };
        if kind == "choice" {
            vals = vals.set("option_ids", options(&["입고", "출하"]));
        }
        self.as_user(root, |tx| tx.create(EXTRA, vals))
    }

    fn press(&mut self, extra: i64, action: &str, args: Vals) -> Res<Outcome> {
        let root = self.root;
        self.as_user(root, |tx| tx.run_action(EXTRA, action, &[extra], &args))
    }

    fn put(&mut self, who: i64, order: i64, extra: i64, value: Value) -> Res<()> {
        self.as_user(who, |tx| tx.set_extras(ORDER, order, vec![(extra, value)]))
    }

    fn names(&mut self, who: i64) -> Vec<String> {
        let found = self.as_user(who, |tx| tx.extras(ORDER)).unwrap();
        found.into_iter().map(|it| it.name).collect()
    }

    fn found(&mut self, who: i64, name: &str, test: ExtraTest) -> Vec<i64> {
        self.as_user(who, |tx| {
            let all = tx.extras(ORDER)?;
            let extra = all.iter().find(|it| it.name == name).unwrap().clone();
            let domain = tx.extra_domain(ORDER, &extra, test)?;
            tx.search(ORDER, domain)
        })
        .unwrap()
    }

    fn words(&mut self, who: i64, word: &str) -> Vec<i64> {
        self.as_user(who, |tx| {
            let all = tx.extras(ORDER)?;
            let domain = tx.extra_words(ORDER, &all, word)?;
            tx.search(ORDER, domain)
        })
        .unwrap()
    }

    fn left(&mut self, model: &str) -> usize {
        self.shop.run(|tx| tx.count(model, Domain::All)).unwrap()
    }

    /// Everything of the shop itself.
    fn business(&mut self) -> Vec<String> {
        let text = self.shop.dump().unwrap();
        text.lines()
            .filter(|it| it.starts_with("shop."))
            .map(str::to_string)
            .collect()
    }
}

fn dec(text: &str) -> Value {
    Value::Dec(Dec::parse(text).unwrap())
}

#[test]
fn four_kinds_are_kept_found_and_counted() {
    let mut desk = desk();
    let (kim, order) = (desk.kim, desk.order);
    let serial = desk.add("장비 번호", "text").unwrap();
    let weight = desk.add("무게", "number").unwrap();
    let due = desk.add("검사일", "date").unwrap();
    let check = desk.add("검사 구분", "choice").unwrap();
    assert_eq!(
        desk.names(kim),
        ["장비 번호", "무게", "검사일", "검사 구분"]
    );
    let all = desk
        .as_user(kim, |tx| tx.extras_of(ORDER, Some(order)))
        .unwrap();
    let option = all[3].options()[1].0;
    assert_eq!(all[3].options()[1].1, "출하");
    let day = Date::parse("2027-02-03").unwrap();
    for (extra, value) in [
        (serial, Value::from(" EQ-1001 ")),
        (weight, dec("12.5")),
        (due, Value::Date(day)),
        (check, Value::Ref(option)),
    ] {
        desk.put(kim, order, extra, value).unwrap();
    }
    let mut read = Vec::new();
    for extra in &all {
        let value = desk.as_user(kim, |tx| tx.extra_values(ORDER, extra, &[order]));
        read.extend(value.unwrap());
    }
    assert_eq!(
        read,
        [
            Value::from("EQ-1001"),
            dec("12.5"),
            Value::Date(day),
            Value::Ref(option)
        ]
    );
    for word in ["eq-1001", "12.5", "2027-02-03", "출하"] {
        assert_eq!(desk.words(kim, word), [order], "{word}");
    }
    assert_eq!(desk.words(kim, "입고"), Vec::<i64>::new());
    assert_eq!(desk.found(kim, "검사 구분", ExtraTest::Is(option)), [order]);
    assert_eq!(desk.found(kim, "무게", ExtraTest::Filled), [order]);
    assert_eq!(desk.found(kim, "무게", ExtraTest::Empty), Vec::<i64>::new());
    // Nothing is kept for what is empty.
    desk.put(kim, order, weight, Value::Null).unwrap();
    desk.put(kim, order, serial, Value::from("  ")).unwrap();
    assert_eq!(desk.left(VALUE), 2);
    assert_eq!(desk.found(kim, "무게", ExtraTest::Empty), [order]);
}

/// Names, options and values of one company: not in what is offered, found, said or refused to another.
#[test]
fn another_company_learns_nothing() {
    let mut desk = desk();
    let (kim, far, guest) = (desk.kim, desk.far, desk.guest);
    let (order, other_order, other, root) = (desk.order, desk.other_order, desk.other, desk.root);
    let serial = desk.add("비밀 번호", "text").unwrap();
    desk.put(kim, order, serial, "은밀한 값".into()).unwrap();
    assert_eq!(desk.names(far), Vec::<String>::new());
    assert_eq!(desk.names(guest), Vec::<String>::new());
    assert_eq!(desk.words(far, "은밀"), Vec::<i64>::new());
    let mut said = Vec::new();
    for (who, which) in [
        (far, other_order),
        (far, order),
        (kim, other_order),
        (guest, order),
    ] {
        let error = desk.put(who, which, serial, "몰래".into()).unwrap_err();
        said.push(error.user_message());
        let values = desk.as_user(who, |tx| {
            let extra = Extra {
                id: serial,
                name: String::new(),
                kind: ExtraKind::Text,
                in_list: false,
                company: 1,
            };
            tx.extra_values(ORDER, &extra, &[order])
        });
        if who != kim {
            said.push(values.unwrap_err().user_message());
        }
    }
    for who in [far, guest, kim] {
        for model in [EXTRA, VALUE, "ir.extra.option"] {
            let found = desk.as_user(who, |tx| tx.search(model, Domain::All));
            if let Err(error) = found {
                said.push(error.user_message());
            } else {
                assert!(found.unwrap().is_empty(), "{model}");
            }
        }
    }
    let said = said.join("\n");
    assert!(!said.contains("비밀") && !said.contains("은밀"), "{said}");
    // The other company may use the same name for something else.
    let same = desk
        .as_user(root, |tx| {
            tx.sudo(|tx| {
                tx.create(
                    EXTRA,
                    vals! { "name" => "비밀 번호", "model" => ORDER, "company_id" => other },
                )
            })
        })
        .unwrap();
    desk.put(far, other_order, same, "먼 값".into()).unwrap();
    assert_eq!(desk.words(far, "값"), [other_order]);
    assert_eq!(desk.words(kim, "값"), [order]);
    // The others are not among those that have nothing in it.
    assert_eq!(
        desk.found(kim, "비밀 번호", ExtraTest::Empty),
        Vec::<i64>::new()
    );
}

/// An order that somebody may only read stays as it is, and a change is seen by who has it open.
#[test]
fn it_is_a_change_of_the_document() {
    let mut desk = desk();
    let (kim, order, root) = (desk.kim, desk.order, desk.root);
    let serial = desk.add("장비 번호", "text").unwrap();
    let seen = desk
        .as_user(kim, |tx| tx.int(ORDER, order, "write_seq"))
        .unwrap();
    desk.put(kim, order, serial, "EQ-1".into()).unwrap();
    let now = desk
        .as_user(kim, |tx| tx.int(ORDER, order, "write_seq"))
        .unwrap();
    assert!(now > seen);
    // The same again changes nothing.
    desk.put(kim, order, serial, "EQ-1".into()).unwrap();
    let after = desk.as_user(kim, |tx| tx.int(ORDER, order, "write_seq"));
    assert_eq!(after.unwrap(), now);
    let history = desk.as_user(kim, |tx| tx.history(ORDER, order)).unwrap();
    let told: Vec<&LogEntry> = history.iter().filter(|it| it.kind == "extra").collect();
    assert_eq!(told.len(), 1);
    assert_eq!((told[0].user.as_str(), told[0].changes.len()), ("kim", 1));
    assert_eq!(told[0].changes[0].label, "장비 번호");
    let text = format!("{told:?}");
    assert!(!text.contains("EQ-1"), "{text}");
    // Under another name it is still the same, and nobody has to write it again.
    desk.as_user(root, |tx| tx.set(EXTRA, serial, "name", "설비 번호"))
        .unwrap();
    assert_eq!(desk.words(kim, "eq-1"), [order]);
    let history = desk.as_user(kim, |tx| tx.history(ORDER, order)).unwrap();
    assert!(format!("{history:?}").contains("설비 번호"));
}

#[test]
fn hidden_comes_back_and_erased_does_not() {
    let mut desk = desk();
    let (kim, order, root) = (desk.kim, desk.order, desk.root);
    let serial = desk.add("장비 번호", "text").unwrap();
    desk.put(kim, order, serial, "EQ-1".into()).unwrap();
    // Not before it is hidden, and not as a record either.
    assert!(desk.press(serial, "erase", Vals::new()).is_err());
    assert!(
        desk.as_user(root, |tx| tx.delete(EXTRA, &[serial]))
            .is_err()
    );
    desk.press(serial, "hide", Vals::new()).unwrap();
    assert_eq!(desk.names(kim), Vec::<String>::new());
    assert!(desk.put(kim, order, serial, "EQ-2".into()).is_err());
    desk.press(serial, "show", Vals::new()).unwrap();
    assert_eq!(desk.words(kim, "EQ-1"), [order]);
    desk.press(serial, "hide", Vals::new()).unwrap();
    // It says how many go, and holds to it.
    let asked = desk.press(serial, "erase", Vals::new()).unwrap();
    let Outcome::Dialog { args, .. } = asked else {
        panic!("{asked:?}");
    };
    assert_eq!(args.int("count").unwrap(), 1);
    assert!(desk.press(serial, "erase", vals! { "count" => 0 }).is_err());
    assert_eq!(desk.left(VALUE), 1);
    desk.press(serial, "erase", args).unwrap();
    assert_eq!((desk.left(VALUE), desk.left(EXTRA)), (0, 0));
    let dump = desk.shop.dump().unwrap();
    assert!(!dump.lines().any(|it| it.contains("EQ-1")), "{dump}");
    let history = desk.as_user(kim, |tx| tx.history(ORDER, order)).unwrap();
    let told = history.iter().filter(|it| it.kind == "extra");
    assert!(told.into_iter().all(|it| it.changes.is_empty()));
}

/// Not a figure of an order is another one, whatever is added, renamed, hidden and erased.
#[test]
fn no_figure_hangs_on_it() {
    let mut desk = desk();
    let root = desk.root;
    let before = desk.business();
    let cost = desk.add("예상 비용", "number").unwrap();
    desk.add("검사", "choice").unwrap();
    desk.as_user(root, |tx| tx.set(EXTRA, cost, "name", "추가 비용"))
        .unwrap();
    assert!(before == desk.business());
    desk.press(cost, "hide", Vals::new()).unwrap();
    desk.press(cost, "erase", vals! { "count" => 0 }).unwrap();
    assert!(before == desk.business());
}

#[test]
fn what_does_not_fit_is_refused() {
    let mut desk = desk();
    let (kim, order, root) = (desk.kim, desk.order, desk.root);
    let mut wrong = |name: &str, kind: &str, wanted: &str| {
        let text = refused(desk.add(name, kind));
        assert!(text.contains(wanted), "{name}: {text}");
    };
    // What the order has already, however it is written.
    wrong("메모", "text", "이미 있는");
    wrong(" 메모", "text", "한 줄");
    wrong("메 모", "text", "이미 있는");
    wrong(&"가".repeat(41), "text", "40자");
    let text = refused(desk.as_user(root, |tx| {
        tx.create(
            EXTRA,
            vals! { "name" => "빈 것", "model" => ORDER, "kind" => "choice" },
        )
    }));
    assert!(text.contains("선택지"), "{text}");
    let check = desk.add("검사", "choice").unwrap();
    assert!(refused(desk.add("검 사", "text")).contains("같은 이름"));
    let weight = desk.add("무게", "number").unwrap();
    let note = desk.add("장비", "text").unwrap();
    for (extra, value) in [
        (check, Value::Ref(9_999)),
        (check, "입고".into()),
        (weight, "많음".into()),
        (note, "가".repeat(1_001).as_str().into()),
        (note, "두\n줄".into()),
        (9_999, "없음".into()),
    ] {
        assert!(
            desk.put(kim, order, extra, value.clone()).is_err(),
            "{value:?}"
        );
    }
    assert_eq!(desk.left(VALUE), 0);
    // An option that is in use stays, and so does the kind.
    let option = desk
        .as_user(kim, |tx| Ok(tx.extras(ORDER)?[0].options()[0].0))
        .unwrap();
    desk.put(kim, order, check, Value::Ref(option)).unwrap();
    assert!(
        desk.as_user(root, |tx| tx.delete("ir.extra.option", &[option]))
            .is_err()
    );
    let text = refused(desk.as_user(root, |tx| tx.set(EXTRA, check, "kind", "text")));
    assert!(text.contains("바꿀 수 없습니다"), "{text}");
    // No more than twenty, with those that are hidden.
    desk.press(note, "hide", Vals::new()).unwrap();
    for no in 3..20 {
        desk.add(&format!("항목 {no}"), "text").unwrap();
    }
    assert!(refused(desk.add("하나 더", "text")).contains("20개"));
}

#[test]
fn it_goes_and_comes_with_the_document() {
    let mut desk = desk();
    let (kim, order, tea) = (desk.kim, desk.order, desk.shop.tea);
    let serial = desk.add("장비 번호", "text").unwrap();
    desk.put(kim, order, serial, "EQ-1".into()).unwrap();
    let copy = desk
        .as_user(kim, |tx| tx.copy(ORDER, order, Vals::new()))
        .unwrap();
    assert_eq!(desk.words(kim, "EQ-1").len(), 2);
    desk.as_user(kim, |tx| tx.delete(ORDER, &[copy])).unwrap();
    assert_eq!(desk.left(VALUE), 1);
    // A new document can have it at once.
    let made = desk
        .as_user(kim, |tx| {
            let lines = vec![Cmd::Create(vals! { "product_id" => tea })];
            let partner = tx.link(ORDER, order, "partner_id")?;
            let vals = vals! { "partner_id" => partner, "line_ids" => lines };
            let made = tx.create(ORDER, vals)?;
            tx.set_extras(ORDER, made, vec![(serial, "EQ-2".into())])?;
            Ok(made)
        })
        .unwrap();
    assert_eq!(desk.words(kim, "EQ-2"), [made]);
}

#[test]
fn only_a_model_with_a_company_takes_them() {
    let wrong = |model: &str, path: &str| {
        let mut b = builder().unwrap();
        b.take_extras(model, path).unwrap();
        open(b).err().map(|it| it.to_string()).unwrap_or_default()
    };
    for (model, path, wanted) in [
        ("shop.nothing", "company_id", "모델이 없습니다"),
        (ORDER, "partner_id", "한 회사"),
        (ORDER, "nothing", "nothing"),
        ("res.users", "company_id", "스스로 쓰는"),
    ] {
        let text = wrong(model, path);
        assert!(text.contains(wanted), "{model}: {text}");
    }
    let mut b = declared();
    b.take_extras(ORDER, "company_id").unwrap();
    assert!(open(b).err().unwrap().to_string().contains("두 번"));
    // A program where nothing takes any starts all the same.
    assert!(open(builder().unwrap()).is_ok());
}
