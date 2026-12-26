//! The decisions alone, on made up offices without a database.

use app_hr::directory::plan::*;
use std::collections::BTreeSet;

const COMPANY: i64 = 1;
const ROOT: i64 = 90;

fn texts(pairs: &[(&str, &str)]) -> Texts {
    let pairs = pairs.iter();
    pairs
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

/// Employees 1 to `count` with accounts 11.., linked as k1.., one administrator beside them, and the same in the directory.
fn world(count: i64) -> (Office, Received) {
    let mut office = Office {
        company: COMPANY,
        companies: [("우리".to_string(), COMPANY), ("남".to_string(), 2)].into(),
        account_group: "users".to_string(),
        least: 5,
        percent: 10,
        ..Office::default()
    };
    let mut received = Received::default();
    let mut users = BTreeSet::new();
    for (id, own) in (1..=count).zip(11..) {
        let (key, login) = (format!("k{id}"), format!("u{id}"));
        let texts = texts(&[("name", &format!("사원{id}")), ("code", &format!("C{id}"))]);
        let mut seal = texts.clone();
        seal.insert("state".to_string(), "working".to_string());
        let known = Known {
            employee: id,
            missed: 0,
            seal,
        };
        office.known.insert(key.clone(), known);
        let employee = Employee {
            texts: texts.clone(),
            company: COMPANY,
            is_department_used: true,
            works: true,
            account: Some(own),
            key: Some(key.clone()),
            ..Employee::default()
        };
        office.employees.insert(id, employee);
        let account = Account {
            login: login.clone(),
            texts: texts.clone(),
            is_active: true,
            companies: vec![COMPANY],
            jobs: vec![(id, COMPANY)],
            ..Account::default()
        };
        office.accounts.insert(own, account);
        let person = Person {
            login,
            is_active: true,
            texts,
            ..Person::default()
        };
        received.people.insert(key.clone(), person);
        users.insert(key);
    }
    let root = Account {
        login: "root".to_string(),
        is_active: true,
        is_admin: true,
        ..Account::default()
    };
    office.accounts.insert(ROOT, root);
    received.groups.insert("users".to_string(), users);
    (office, received)
}

fn person<'a>(received: &'a mut Received, key: &str) -> &'a mut Person {
    received.people.get_mut(key).unwrap()
}

fn only(plan: &Plan) -> &Step {
    assert_eq!(plan.steps.len(), 1, "{:#?}", plan.steps);
    &plan.steps[0]
}

fn reasons(plan: &Plan) -> Vec<&str> {
    plan.stops.iter().map(|stop| stop.reason.as_str()).collect()
}

#[test]
fn nothing_new_is_nothing_to_do() {
    let (office, received) = world(3);
    let plan = plan(&office, &received);
    assert!(plan.steps.is_empty() && plan.stops.is_empty(), "{plan:?}");
}

#[test]
fn only_what_differs_is_written_and_what_was_not_read_stays() {
    let (office, mut received) = world(3);
    let one = person(&mut received, "k1");
    one.texts.insert("title".to_string(), "과장".to_string());
    one.texts.remove("code");
    let plan = plan(&office, &received);
    let step = only(&plan);
    assert_eq!(step.act, Act::Change);
    assert_eq!(step.texts, texts(&[("title", "과장")]));
    // The number isn't the directory's any more, so it may be changed here.
    assert!(!step.seal.contains_key("code"));
    assert_eq!(step.words, ["직책: (비어 있음) → 과장"]);
}

#[test]
fn an_empty_value_empties_the_field_but_nobody_loses_the_name() {
    let (office, mut received) = world(1);
    let one = person(&mut received, "k1");
    one.texts = texts(&[("name", ""), ("code", "")]);
    assert_eq!(
        only(&plan(&office, &received)).texts,
        texts(&[("code", "")])
    );
}

#[test]
fn who_is_missing_once_stays_and_twice_leaves() {
    let (mut office, mut received) = world(3);
    received.people.remove("k1");
    let first = plan(&office, &received);
    let step = only(&first);
    assert_eq!((step.act, step.missed), (Act::Same, Some(1)));
    assert!(!step.has_effect() && !step.is_idle());
    office.known.get_mut("k1").unwrap().missed = 1;
    let second = plan(&office, &received);
    let step = only(&second);
    assert_eq!((step.act, step.works), (Act::Leave, Some(false)));
    assert_eq!(step.access, AccountStep::Close { leaves: true });
    // Seen again in between, the count starts anew.
    received
        .people
        .insert("k1".to_string(), world(1).1.people["k1"].clone());
    let again = plan(&office, &received);
    assert_eq!(only(&again).missed, Some(0));
}

#[test]
fn who_leaves_the_account_group_stays_an_employee() {
    let (office, mut received) = world(3);
    received.groups.get_mut("users").unwrap().remove("k2");
    let plan = plan(&office, &received);
    let step = only(&plan);
    assert_eq!((step.act, step.works), (Act::Change, None));
    assert_eq!(step.access, AccountStep::Close { leaves: false });
}

#[test]
fn a_first_day_to_come_keeps_the_job_but_not_the_account() {
    let (mut office, mut received) = world(3);
    office.employees.get_mut(&1).unwrap().is_early = true;
    person(&mut received, "k1").is_active = false;
    let plan = plan(&office, &received);
    let step = only(&plan);
    assert_eq!(step.works, None);
    assert_eq!(step.access, AccountStep::Close { leaves: true });
    assert!(step.reasons[0].contains("'입사일'"));
}

/// The account may have been closed long before the person leaves.
#[test]
fn whoever_leaves_loses_the_password_of_a_closed_account_too() {
    let (mut office, mut received) = world(3);
    let account = office.accounts.get_mut(&11).unwrap();
    account.is_active = false;
    account.has_password = true;
    person(&mut received, "k1").is_active = false;
    assert_eq!(only(&plan(&office, &received)).access, AccountStep::Wipe);
    // Once is enough.
    office.accounts.get_mut(&11).unwrap().has_password = false;
    assert_eq!(only(&plan(&office, &received)).access, AccountStep::Keep);
}

#[test]
fn a_hand_closes_and_only_a_hand_opens() {
    let (mut office, received) = world(3);
    let account = office.accounts.get_mut(&11).unwrap();
    account.is_active = false;
    assert!(plan(&office, &received).steps.is_empty());
    office.accounts.get_mut(&11).unwrap().is_closed_by_sync = true;
    assert_eq!(only(&plan(&office, &received)).access, AccountStep::Open);
}

#[test]
fn groups_given_by_hand_stay() {
    let (mut office, mut received) = world(3);
    for (key, group) in [("sales", 7), ("stock", 8)] {
        office.rights.push(Right {
            key: key.to_string(),
            name: key.to_string(),
            group,
            group_name: key.to_string(),
        });
        received.groups.insert(key.to_string(), BTreeSet::new());
    }
    let account = office.accounts.get_mut(&11).unwrap();
    account.groups = [7, 8, 9].into();
    account.given = [8].into();
    // 7 is there by hand, 8 came from the directory and is no longer given, 9 is none of its business.
    received
        .groups
        .get_mut("sales")
        .unwrap()
        .insert("k1".to_string());
    let first = plan(&office, &received);
    let step = only(&first);
    assert!(step.give.is_empty());
    assert_eq!(step.take, [8].into());
    // Taken away by hand, but the directory still says so.
    let account = office.accounts.get_mut(&11).unwrap();
    account.groups = [9].into();
    account.given = [7].into();
    let second = plan(&office, &received);
    assert_eq!(only(&second).give, [7].into());
}

#[test]
fn a_new_person_is_made_and_a_closed_one_is_not() {
    let (office, mut received) = world(3);
    let new = Person {
        login: "new".to_string(),
        is_active: true,
        texts: texts(&[("name", "새사람")]),
        department: Some("영업부".to_string()),
        boss: Some("k1".to_string()),
        ..Person::default()
    };
    let closed = Person {
        is_active: false,
        login: "old".to_string(),
        ..new.clone()
    };
    received.people.insert("n1".to_string(), new);
    received.people.insert("n2".to_string(), closed);
    received
        .groups
        .get_mut("users")
        .unwrap()
        .insert("n1".to_string());
    let plan = plan(&office, &received);
    let step = only(&plan);
    assert_eq!((step.act, step.access), (Act::New, AccountStep::Create));
    assert_eq!(step.department.as_deref(), Some("영업부"));
    assert_eq!(step.boss, Some(Boss::Employee(1)));
}

#[test]
fn whoever_looks_like_somebody_waits() {
    let (mut office, mut received) = world(3);
    let stranger = |login: &str, code: &str| Person {
        login: login.to_string(),
        is_active: true,
        texts: texts(&[("name", "누구"), ("code", code)]),
        ..Person::default()
    };
    let ask = |office: &Office, received: &Received, login: &str, code: &str| {
        let mut received = received.clone();
        received
            .people
            .insert("n".to_string(), stranger(login, code));
        received
            .groups
            .get_mut("users")
            .unwrap()
            .insert("n".to_string());
        let plan = plan(office, &received);
        let step = only(&plan).clone();
        assert_eq!(step.act, Act::Hold);
        assert!(!step.has_effect());
        step.candidate
    };
    // The login and the number of people who are linked and work here belong to them.
    assert_eq!(ask(&office, &received, "u1", ""), Candidate::default());
    assert_eq!(ask(&office, &received, "n", "C1"), Candidate::default());
    // So does the login of one who left, but the number tells that it is the same person.
    office.employees.get_mut(&1).unwrap().works = false;
    office.accounts.get_mut(&11).unwrap().is_active = false;
    office.known.remove("k1");
    received.people.remove("k1");
    assert_eq!(ask(&office, &received, "u1", ""), Candidate::default());
    let same = Candidate {
        employee: Some(1),
        account: Some(11),
    };
    assert_eq!(ask(&office, &received, "u1", "C1"), same);
    // Somebody made by hand, whom no directory knows.
    office.employees.get_mut(&1).unwrap().key = None;
    office.employees.get_mut(&1).unwrap().works = true;
    assert_eq!(ask(&office, &received, "u1", ""), same);
    // An account without an employee.
    let root = Candidate {
        employee: None,
        account: Some(ROOT),
    };
    assert_eq!(ask(&office, &received, "root", ""), root);
    office.reserved.insert(ROOT);
    assert_eq!(ask(&office, &received, "root", ""), Candidate::default());
    // The number is of one and the login of another.
    assert_eq!(ask(&office, &received, "u2", "C1"), Candidate::default());
}

#[test]
fn two_with_the_same_login_or_number_are_both_held() {
    let (office, mut received) = world(1);
    for key in ["n1", "n2"] {
        let person = Person {
            login: "twin".to_string(),
            is_active: true,
            texts: texts(&[("name", key), ("code", "T")]),
            ..Person::default()
        };
        received.people.insert(key.to_string(), person);
        received
            .groups
            .get_mut("users")
            .unwrap()
            .insert(key.to_string());
    }
    let plan = plan(&office, &received);
    assert_eq!((plan.count(Act::Hold), plan.held()), (2, 2));
    assert!(!plan.has_effect());
}

/// What is wrong with one value must not keep somebody's rights alive.
#[test]
fn trouble_with_a_value_holds_only_that_value() {
    let (mut office, mut received) = world(3);
    office.rights.push(Right {
        key: "sales".to_string(),
        group: 7,
        ..Right::default()
    });
    received.groups.insert("sales".to_string(), BTreeSet::new());
    let account = office.accounts.get_mut(&11).unwrap();
    account.groups = [7].into();
    account.given = [7].into();
    let one = person(&mut received, "k1");
    one.login = "u2".to_string();
    one.texts.insert("title".to_string(), "과장".to_string());
    one.company = Some("없는 회사".to_string());
    let plan = plan(&office, &received);
    let step = only(&plan);
    assert_eq!(step.act, Act::Change);
    assert_eq!(step.take, [7].into());
    assert_eq!(step.texts, texts(&[("title", "과장")]));
    assert!(step.account_texts.is_empty());
    assert_eq!(step.reasons.len(), 2, "{:?}", step.reasons);
}

#[test]
fn a_job_in_another_company_keeps_the_account() {
    let (mut office, mut received) = world(3);
    let account = office.accounts.get_mut(&11).unwrap();
    account.companies = vec![COMPANY, 2];
    account.jobs.push((99, 2));
    person(&mut received, "k1").is_active = false;
    let first = plan(&office, &received);
    assert_eq!(only(&first).access, AccountStep::Narrow { next: 2 });
    office.accounts.get_mut(&11).unwrap().companies = vec![2];
    office.employees.get_mut(&1).unwrap().works = false;
    person(&mut received, "k1").is_active = true;
    assert_eq!(only(&plan(&office, &received)).access, AccountStep::Widen);
}

#[test]
fn a_boss_who_left_or_is_unknown_changes_nothing() {
    let (mut office, mut received) = world(3);
    office.employees.get_mut(&1).unwrap().boss = Some(2);
    for boss in ["k1", "nobody"] {
        person(&mut received, "k1").boss = Some(boss.to_string());
        assert!(plan(&office, &received).steps.is_empty(), "{boss}");
    }
    person(&mut received, "k1").boss = Some(String::new());
    assert_eq!(only(&plan(&office, &received)).boss, Some(Boss::Nobody));
    person(&mut received, "k1").boss = Some("k3".to_string());
    person(&mut received, "k3").is_active = false;
    let plan = plan(&office, &received);
    assert!(plan.steps.iter().all(|step| step.boss.is_none()));
    // Two who lead each other are no trouble.
    person(&mut received, "k3").is_active = true;
    person(&mut received, "k3").boss = Some("k1".to_string());
    let both = app_hr::directory::plan::plan(&office, &received);
    assert_eq!(both.steps.len(), 2);
}

#[test]
fn what_looks_like_a_mistake_is_never_approved() {
    let (mut office, received) = world(3);
    let nobody = Received {
        groups: received.groups.clone(),
        ..Received::default()
    };
    let mut cases = vec![(nobody, "사람이 한 명도")];
    let mut empty = received.clone();
    empty.groups.insert("users".to_string(), BTreeSet::new());
    cases.push((empty, "계정 그룹이"));
    let mut gone = received.clone();
    gone.groups.clear();
    cases.push((gone, "계정 그룹이"));
    for (case, words) in cases {
        let plan = plan(&office, &case);
        assert!(!plan.may_approve(), "{words}");
        assert!(reasons(&plan)[0].starts_with(words), "{:?}", plan.stops);
    }
    office.rights.push(Right {
        key: "lost".to_string(),
        name: "Lost".to_string(),
        ..Right::default()
    });
    let lost = plan(&office, &received);
    assert!(!lost.may_approve() && reasons(&lost)[0].contains("'Lost'"));
}

#[test]
fn the_last_administrator_stays() {
    let (mut office, mut received) = world(3);
    office.accounts.get_mut(&ROOT).unwrap().is_active = false;
    office.accounts.get_mut(&11).unwrap().is_admin = true;
    person(&mut received, "k1").is_active = false;
    let first = plan(&office, &received);
    assert!(!first.may_approve());
    assert!(reasons(&first)[0].contains("시스템 관리자가 한 명도"));
    office.accounts.get_mut(&ROOT).unwrap().is_active = true;
    assert!(plan(&office, &received).stops.is_empty());
}

#[test]
fn many_who_lose_something_are_looked_at() {
    for (count, limit) in [(20, 5), (80, 8)] {
        let (office, mut received) = world(count);
        for id in 1..=limit {
            person(&mut received, &format!("k{id}")).is_active = false;
        }
        assert!(plan(&office, &received).stops.is_empty(), "{count}");
        let next = format!("k{}", limit + 1);
        received.groups.get_mut("users").unwrap().remove(&next);
        let plan = plan(&office, &received);
        assert_eq!(plan.stops.len(), 1, "{count}");
        assert!(plan.may_approve());
    }
}
