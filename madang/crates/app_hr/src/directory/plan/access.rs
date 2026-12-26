//! The account and the groups of somebody.

use super::{
    Account, AccountStep, Employee, Index, ON_ACCOUNT, Office, Person, Received, Step, change,
    wants_account,
};
use std::collections::BTreeSet;

/// Takes away what the directory has given, and closes the account unless the person works elsewhere with it.
pub(super) fn end(office: &Office, step: &mut Step, employee: &Employee, leaves: bool) {
    let Some(account) = account_of(office, step) else {
        return;
    };
    groups(office, step, account, &BTreeSet::new());
    let elsewhere = account
        .jobs
        .iter()
        .find(|(id, company)| Some(*id) != step.employee && account.companies.contains(company));
    match elsewhere {
        Some((_, next)) if leaves && *next != employee.company => {
            if account.companies.contains(&employee.company) {
                step.access = AccountStep::Narrow { next: *next };
                step.tell_account(format!("계정 '{}'에서 이 회사를 뺌", account.login));
            }
        }
        Some(_) => {}
        None if account.is_active => {
            step.access = AccountStep::Close { leaves };
            step.tell_account(format!("계정 '{}'을 막음", account.login));
        }
        None if leaves && account.has_password => {
            // Whoever comes back must not log in with the old one.
            step.access = AccountStep::Wipe;
            step.tell_account(format!("계정 '{}'의 비밀번호를 지움", account.login));
        }
        None => {}
    }
}

/// Of somebody who works here.
pub(super) fn settle(
    office: &Office,
    received: &Received,
    index: &Index,
    step: &mut Step,
    person: &Person,
) {
    let employee = step.employee.and_then(|id| office.employees.get(&id));
    if !wants_account(office, received, &step.key) {
        if let Some(employee) = employee {
            end(office, step, employee, false);
        }
        return;
    }
    if step.account.is_none() && employee.is_some_and(|employee| employee.account.is_some()) {
        // An account for emergencies is none of the directory's business.
        return;
    }
    let account = account_of(office, step);
    let trouble = match account {
        // Whoever has the login already keeps it, whoever else comes with it.
        Some(account) if account.login == person.login => None,
        _ => login_trouble(index, step.account, &person.login),
    };
    let Some(account) = account else {
        match trouble {
            Some(trouble) => step.hold(trouble),
            None => {
                step.access = AccountStep::Create;
                step.tell_account(format!("계정 '{}'을 만듦", person.login));
                let wanted = wanted(office, received, &step.key);
                groups(office, step, &Account::default(), &wanted);
            }
        }
        return;
    };
    if !account.is_active {
        if !account.is_closed_by_sync {
            // Somebody closed it by hand, and only a hand opens it.
            groups(office, step, account, &BTreeSet::new());
            return;
        }
        step.access = AccountStep::Open;
        step.tell_account(format!("계정 '{}'을 다시 엶", account.login));
    } else if step.works == Some(true) && !account.companies.contains(&step.company) {
        step.access = AccountStep::Widen;
        step.tell_account(format!("계정 '{}'에 이 회사를 다시 더함", account.login));
    }
    match trouble {
        Some(trouble) => step.hold(trouble),
        None if person.login != account.login => {
            let words = change("로그인", &account.login, &person.login);
            step.tell_account(words);
            let login = person.login.clone();
            step.account_texts.insert("login".to_string(), login);
        }
        None => {}
    }
    for name in ON_ACCOUNT {
        let value = person.texts.get(name);
        let value = value.filter(|value| name != "name" || !value.is_empty());
        if let Some(value) = value
            && account.texts.get(name) != Some(value)
        {
            step.account_texts.insert(name.to_string(), value.clone());
            if !step.texts.contains_key(name) {
                step.tell_account(format!("계정의 연락처를 사원과 맞춤: {value}"));
            }
        }
    }
    let wanted = wanted(office, received, &step.key);
    groups(office, step, account, &wanted);
}

fn account_of<'a>(office: &'a Office, step: &Step) -> Option<&'a Account> {
    step.account.and_then(|id| office.accounts.get(&id))
}

/// Why this account, or a new one, can't have the login.
pub(super) fn login_trouble(index: &Index, own: Option<i64>, login: &str) -> Option<String> {
    if login.is_empty() || login.contains(char::is_whitespace) {
        return Some(format!("로그인 '{login}'은(는) 쓸 수 없습니다."));
    }
    if index.is_shared_login(login) {
        return Some(format!("AD의 두 사람이 로그인 '{login}'을 같이 씁니다."));
    }
    let owner = index.account_of.get(login).copied();
    owner.filter(|owner| Some(*owner) != own).map(|_| {
        format!(
            "로그인 '{login}'은(는) 이미 다른 계정의 것입니다. 같은 사람이면 그 계정을 잇고, 아니면 그 계정의 로그인을 바꾸십시오."
        )
    })
}

fn wanted(office: &Office, received: &Received, key: &str) -> BTreeSet<i64> {
    let rights = office.rights.iter().filter(|right| {
        let members = received.groups.get(&right.key);
        members.is_some_and(|members| members.contains(key))
    });
    rights.map(|right| right.group).collect()
}

/// A group that somebody gave by hand stays by hand, also if the directory gives it as well.
fn groups(office: &Office, step: &mut Step, account: &Account, wanted: &BTreeSet<i64>) {
    step.give = wanted.difference(&account.groups).copied().collect();
    step.take = account.given.difference(wanted).copied().collect();
    let named = |ids: &BTreeSet<i64>| -> String {
        let mut names: Vec<String> = Vec::new();
        for id in ids {
            let right = office.rights.iter().find(|right| right.group == *id);
            names.push(match right {
                Some(right) => right.group_name.clone(),
                None => "대응표에서 뺀 그룹".to_string(),
            });
        }
        names.join(", ")
    };
    let (given, taken) = (named(&step.give), named(&step.take));
    if !given.is_empty() {
        step.tell_account(format!("권한을 줌: {given}"));
    }
    if !taken.is_empty() {
        step.tell_account(format!("권한을 거둠: {taken}"));
    }
}
