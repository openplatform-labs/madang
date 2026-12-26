//! What somebody who left still stands for, on the home screen. Each figure goes away once it is done.

use crate::{HR, PEOPLE, department, employee};
use mbase::Res;
use mkernel::*;
use mui::{Screens, Stat, StatValue, Tone};

pub(crate) fn screens(s: &mut Screens) {
    s.stat(
        Stat::computed("hr.lost_boss", "상사가 퇴사한 사원", lost_boss)
            .stage(PEOPLE)
            .groups(&[HR]),
    );
    s.stat(
        Stat::computed("hr.lost_head", "부서장이 퇴사한 부서", lost_head)
            .stage(PEOPLE)
            .groups(&[HR]),
    );
}

fn lost_boss(tx: &mut Tx) -> Res<Option<StatValue>> {
    let count = tx.count(employee::MODEL, employee::lost_boss())?;
    let note = "새 상사를 정하십시오.";
    Ok(some(count, "명", note, "list/hr.employee?facets=lost_boss"))
}

fn lost_head(tx: &mut Tx) -> Res<Option<StatValue>> {
    let count = tx.count(department::MODEL, department::lost_head())?;
    let note = "새 부서장을 정하십시오.";
    Ok(some(
        count,
        "곳",
        note,
        "list/hr.department?facets=lost_head",
    ))
}

pub(crate) fn some(count: usize, unit: &str, note: &str, location: &str) -> Option<StatValue> {
    (count > 0).then(|| StatValue {
        text: format!("{count}{unit}"),
        note: note.to_string(),
        tone: Tone::Warn,
        location: location.to_string(),
        ..StatValue::default()
    })
}
