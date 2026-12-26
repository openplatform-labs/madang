//! What must not happen by itself, since it looks like a mistake in the directory or in what reads it.

use super::{AccountStep, Office, Received, Step, Stop};
use std::collections::BTreeSet;

pub(super) fn stops(office: &Office, received: &Received, steps: &[Step]) -> Vec<Stop> {
    let mut stops = Vec::new();
    let mut never = |reason: String| {
        stops.push(Stop {
            reason,
            may_approve: false,
        })
    };
    if received.people.is_empty() {
        never("사람이 한 명도 오지 않았습니다.".to_string());
    }
    let members = received.groups.get(&office.account_group);
    if members.is_none_or(BTreeSet::is_empty) {
        never("계정 그룹이 비었거나 오지 않았습니다.".to_string());
    }
    for right in &office.rights {
        if !received.groups.contains_key(&right.key) {
            never(format!(
                "대응표의 AD 그룹 '{}'이(가) 오지 않았습니다. AD에서 지웠으면 대응표에서도 지우십시오.",
                right.name
            ));
        }
    }
    if !keeps_admin(office, steps) {
        never("사용 중인 시스템 관리자가 한 명도 남지 않습니다.".to_string());
    }
    let mut ask = |reason: String| {
        stops.push(Stop {
            reason,
            may_approve: true,
        })
    };
    if office.is_first {
        ask("첫 동기화는 사람이 확인합니다.".to_string());
    }
    let losing = steps.iter().filter(|step| step.loses()).count();
    let limit = limit(office);
    if losing > limit {
        ask(format!(
            "퇴사하거나 계정이나 권한을 잃는 사람이 {losing}명입니다. 저절로 하는 것은 {limit}명까지입니다."
        ));
    }
    stops
}

/// The larger one of a number and a part of all who work here.
fn limit(office: &Office) -> usize {
    let known = office.known.values();
    let working = known.filter(|known| {
        let employee = office.employees.get(&known.employee);
        employee.is_some_and(|employee| employee.works)
    });
    let part = working.count().saturating_mul(office.percent) / 100;
    part.max(office.least)
}

fn keeps_admin(office: &Office, steps: &[Step]) -> bool {
    let changed = |id: i64, wanted: fn(&AccountStep) -> bool| {
        let mut steps = steps.iter();
        steps.any(|step| step.account == Some(id) && wanted(&step.access))
    };
    office.accounts.iter().any(|(id, account)| {
        account.is_admin
            && if account.is_active {
                !changed(*id, |access| matches!(access, AccountStep::Close { .. }))
            } else {
                changed(*id, |access| *access == AccountStep::Open)
            }
    })
}
