//! Somebody whom the directory names for the first time. Whoever looks like somebody that is here already waits for an
//! administrator: to link by itself would hand over the rights and the history of another person.

use super::{
    Act, Candidate, Index, Office, Person, Received, Step, TEXTS, access, company_of, known,
    wants_account,
};

pub(super) fn step(
    office: &Office,
    received: &Received,
    index: &Index,
    key: &str,
    person: &Person,
) -> Step {
    let given = person.texts.get("name").filter(|name| !name.is_empty());
    let name = given.unwrap_or(&person.login).clone();
    let mut step = Step {
        key: key.to_string(),
        name: name.clone(),
        login: person.login.clone(),
        ..Step::default()
    };
    let company = company_of(office, person);
    step.company = company.unwrap_or(office.company);
    if company.is_none() {
        let company = person.company.clone().unwrap_or_default();
        step.hold(format!("회사 '{company}'이(가) 마당에 없습니다."));
    }
    if name.is_empty() {
        step.hold("이름도 로그인도 없습니다.".to_string());
    }
    same_code(office, index, &mut step, person);
    same_login(office, received, index, &mut step, person);
    if !step.reasons.is_empty() {
        step.act = Act::Hold;
        return step;
    }
    step.words.push("새 사원".to_string());
    step.seal.insert("state".to_string(), "working".to_string());
    for (field, label) in TEXTS {
        if field == "name" {
            step.texts.insert(field.to_string(), name.clone());
            if given.is_some() {
                step.seal.insert(field.to_string(), name.clone());
            }
        } else if let Some(value) = person.texts.get(field) {
            step.text(field, label, "", value);
        }
    }
    let place = known::place(office, &mut step, company.unwrap_or_default(), person);
    if let Some(place) = place.filter(|place| !place.is_empty()) {
        step.words.push(format!("부서: {place}"));
        step.department = Some(place);
    }
    access::settle(office, received, index, &mut step, person);
    step
}

fn same_code(office: &Office, index: &Index, step: &mut Step, person: &Person) {
    let Some(code) = person.texts.get("code").filter(|code| !code.is_empty()) else {
        return;
    };
    if index.is_shared_code(step.company, code) {
        step.hold(format!("AD의 두 사람이 사번 '{code}'을 같이 씁니다."));
        return;
    }
    let id = index.employee_of.get(&(step.company, code.clone()));
    let Some((id, owner)) = id.and_then(|id| office.employees.get_key_value(id)) else {
        return;
    };
    let name = owner.texts.get("name").cloned().unwrap_or_default();
    if owner.key.is_some() && owner.works {
        step.hold(format!(
            "사번 '{code}'은(는) AD의 다른 사람과 이어진 {name} 님의 것입니다."
        ));
        return;
    }
    step.candidate.employee = Some(*id);
    step.candidate.account = owner.account;
    step.hold(if owner.works {
        format!("사번 '{code}'이(가) {name} 님과 같습니다. 같은 사람이면 이으십시오.")
    } else {
        format!("사번 '{code}'이(가) 퇴사한 {name} 님과 같습니다. 다시 입사한 사람이면 이으십시오.")
    });
}

/// Also of somebody who gets no account now, since it may well be the same person.
fn same_login(
    office: &Office,
    received: &Received,
    index: &Index,
    step: &mut Step,
    person: &Person,
) {
    let wants = wants_account(office, received, &step.key);
    let id = index.account_of.get(&person.login);
    let Some((id, account)) = id.and_then(|id| office.accounts.get_key_value(id)) else {
        if wants && let Some(trouble) = access::login_trouble(index, None, &person.login) {
            step.hold(trouble);
        }
        return;
    };
    let login = &person.login;
    let holders = index.holders.get(id).cloned().unwrap_or_default();
    let mut employees = holders.iter().filter_map(|id| office.employees.get(id));
    let is_linked = employees.any(|employee| employee.key.is_some());
    if office.reserved.contains(id) || is_linked {
        // The same person, found by the number, brings the account along.
        if wants && step.candidate.account != Some(*id) {
            step.hold(format!(
                "로그인 '{login}'은(는) 이을 수 없는 다른 계정이 쓰고 있습니다. 그 계정의 로그인을 바꾸면 다음 동기화가 넣습니다."
            ));
            step.candidate = Candidate::default();
        }
        return;
    }
    let employee = holders.iter().copied().find(|id| {
        let employee = office.employees.get(id);
        employee.is_some_and(|employee| employee.company == step.company)
    });
    let found = step.candidate.employee;
    if found.is_some() && step.candidate.account != Some(*id) {
        let has_other = step.candidate.account.is_some() || employee.is_some();
        if has_other {
            step.hold(format!(
                "로그인 '{login}'은(는) 또 다른 사람의 것입니다. 누구인지 먼저 바로잡으십시오."
            ));
            step.candidate = Candidate::default();
            return;
        }
    }
    step.candidate = Candidate {
        employee: found.or(employee),
        account: Some(*id),
    };
    let power = if account.is_admin {
        " 시스템 관리자의 계정이므로 꼭 확인하십시오."
    } else {
        ""
    };
    step.hold(if found.is_some() {
        format!("로그인도 '{login}' 계정과 같습니다.{power}")
    } else {
        format!("로그인이 '{login}' 계정과 같습니다. 같은 사람이면 이으십시오.{power}")
    });
}
