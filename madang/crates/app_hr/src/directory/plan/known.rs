//! Somebody who is linked to an employee already.

use super::{
    Employee, GONE, Index, Known, Office, Person, Received, Step, TEXTS, access, change, company_of,
};

pub(super) fn step(
    office: &Office,
    received: &Received,
    index: &Index,
    key: &str,
    known: &Known,
) -> Option<Step> {
    let employee = office.employees.get(&known.employee)?;
    let mut step = Step {
        key: key.to_string(),
        name: text(employee, "name"),
        company: employee.company,
        employee: Some(known.employee),
        account: employee.account.filter(|id| !office.reserved.contains(id)),
        login: received
            .people
            .get(key)
            .map(|person| person.login.clone())
            .unwrap_or_default(),
        ..Step::default()
    };
    match received.people.get(key) {
        Some(person) if person.is_active => {
            if known.missed != 0 {
                step.missed = Some(0);
            }
            stay(office, received, index, &mut step, employee, person);
        }
        None if employee.works && known.missed.saturating_add(1) < GONE => {
            step.missed = Some(known.missed.saturating_add(1));
            step.seal = known.seal.clone();
        }
        _ => leave(office, &mut step, employee),
    }
    Some(step)
}

fn text(employee: &Employee, name: &str) -> String {
    employee.texts.get(name).cloned().unwrap_or_default()
}

fn leave(office: &Office, step: &mut Step, employee: &Employee) {
    if employee.works && employee.is_early {
        step.hold(
            "'입사일'이 아직 오지 않아 퇴사로 바꾸지 못했습니다. 인사 담당자가 고쳐야 합니다."
                .to_string(),
        );
        step.seal.insert("state".to_string(), "working".to_string());
    } else {
        if employee.works {
            step.works = Some(false);
            step.words.push("퇴사".to_string());
        }
        // Nothing else comes from the directory any more, so who looks after the people may correct it.
        step.seal.insert("state".to_string(), "left".to_string());
    }
    if employee.account.is_some() && step.account.is_none() {
        step.hold("비상용 관리자 계정과 이어진 사원이라 그 계정은 막지 않았습니다.".to_string());
    }
    access::end(office, step, employee, true);
}

fn stay(
    office: &Office,
    received: &Received,
    index: &Index,
    step: &mut Step,
    employee: &Employee,
    person: &Person,
) {
    step.seal.insert("state".to_string(), "working".to_string());
    if !employee.works {
        step.works = Some(true);
        step.words.push("다시 재직".to_string());
    }
    match company_of(office, person) {
        None => {
            let name = person.company.clone().unwrap_or_default();
            step.hold(format!("회사 '{name}'이(가) 마당에 없습니다."));
        }
        // One for whom the directory names no company may have been moved here by hand.
        Some(company)
            if company != employee.company
                && person
                    .company
                    .as_deref()
                    .is_some_and(|name| !name.is_empty()) =>
        {
            step.hold(
                "AD의 회사가 마당과 다릅니다. 권한도 함께 옮겨야 하므로 사원과 사용자 화면에서 직접 바꾸십시오."
                    .to_string(),
            );
        }
        Some(_) => {}
    }
    texts(index, step, employee, person);
    department(office, step, employee, person);
    access::settle(office, received, index, step, person);
}

fn texts(index: &Index, step: &mut Step, employee: &Employee, person: &Person) {
    for (name, label) in TEXTS {
        let Some(value) = person.texts.get(name) else {
            continue;
        };
        if name == "name" && value.is_empty() {
            continue;
        }
        // Whoever has the number already keeps it, whoever else comes with it.
        if name == "code" && !value.is_empty() && *value != text(employee, name) {
            let company = employee.company;
            let owner = index.employee_of.get(&(company, value.clone())).copied();
            let is_taken = owner.is_some() && owner != step.employee;
            if is_taken || index.is_shared_code(company, value) {
                step.hold(format!("사번 '{value}'이(가) 다른 사원과 겹칩니다."));
                continue;
            }
        }
        step.text(name, label, &text(employee, name), value);
    }
}

/// A department in use, one to be made, or a reason. Gives the name to write down, if there is one.
pub(super) fn place(
    office: &Office,
    step: &mut Step,
    company: i64,
    person: &Person,
) -> Option<String> {
    let name = person.department.clone()?;
    if office.departments.get(&(company, name.clone())) == Some(&false) {
        step.hold(format!(
            "부서 '{name}'은(는) 보관한 부서입니다. 되살리면 다음 동기화가 넣습니다."
        ));
        return None;
    }
    step.seal.insert("department".to_string(), name.clone());
    Some(name)
}

fn department(office: &Office, step: &mut Step, employee: &Employee, person: &Person) {
    let wanted = match place(office, step, employee.company, person) {
        Some(name) => name,
        // Nobody can come back into a department that is no more.
        None if !employee.works && !employee.is_department_used => String::new(),
        None => return,
    };
    if wanted != employee.department {
        let words = change("부서", &employee.department, &wanted);
        step.words.push(words);
        step.department = Some(wanted);
    }
}
