//! What has to come in together with a module.

use super::list::{Entry, List};
use crate::read::reaches;
use mbase::{Error, Res};

pub const MOST: usize = 16;
/// How often the choice may be thought over. Each time something else has been asked for.
const ROUNDS: usize = 64;

/// A module that is a file and is there already, in use or not.
#[derive(Debug, Clone, PartialEq)]
pub struct There {
    pub full_name: String,
    /// Two modules with one name can't be there, whoever has made them.
    pub name: String,
    pub version: String,
    pub sha256: String,
    pub is_off: bool,
}

/// Why this program couldn't have it, whatever else is there. `own` are the modules of the program itself.
pub fn unfit(entry: &Entry, own: &[&str]) -> Option<String> {
    if !entry.withdrawn.is_empty() {
        return Some(format!("거둬들인 버전입니다. {}", entry.withdrawn));
    }
    if !entry.is_known() {
        return Some("이 마당보다 새것에서 도는 모듈입니다.".to_string());
    }
    for need in &entry.needs {
        if !need.contains('/') && !own.contains(&need.as_str()) {
            return Some(format!("{need}: 이 마당에 없는 모듈이 필요합니다."));
        }
    }
    None
}

/// `wanted` and what it needs that isn't there yet. A module that is there stays as it is: another version of it has to be
/// tried with its data first, and that is not done in passing.
pub fn choose<'l>(
    list: &'l List,
    wanted: &'l Entry,
    there: &[There],
    own: &[&str],
) -> Res<Vec<&'l Entry>> {
    if let Some(why) = unfit(wanted, own) {
        return Err(bad(&why));
    }
    let mut chosen: Vec<&Entry> = vec![wanted];
    for _ in 0..ROUNDS {
        let mut asked: Vec<(String, String, String)> = Vec::new();
        for entry in &chosen {
            for need in entry.needs.iter().filter(|it| it.contains('/')) {
                let (name, lowest) = need
                    .split_once(' ')
                    .ok_or_else(|| bad(&format!("{need}: 필요한 버전이 없습니다.")))?;
                let by = format!("{} {}", entry.title, entry.version);
                asked.push((name.to_string(), lowest.to_string(), by));
            }
        }
        let mut next: Vec<&Entry> = vec![wanted];
        for (name, lowest, by) in &asked {
            if next.iter().any(|it| it.full_name() == *name) && *name != wanted.full_name() {
                continue;
            }
            if is_there(list, there, name, lowest, by)? {
                continue;
            }
            let fits = |entry: &&Entry| {
                let mut all = asked.iter().filter(|(asked, _, _)| asked == name);
                entry.full_name() == *name
                    && unfit(entry, own).is_none()
                    && all.all(|(_, lowest, _)| reaches(&entry.version, lowest))
            };
            if *name == wanted.full_name() {
                return Err(bad("서로를 필요로 하는 모듈입니다."));
            }
            // They stand in the order of their versions.
            let Some(best) = list.modules.iter().rev().find(fits) else {
                return Err(bad(&format!(
                    "{by}에 필요한 {name} {lowest}이(가) 이 스토어에 없습니다."
                )));
            };
            next.push(best);
        }
        if next.len() > MOST {
            return Err(bad(&format!("한 번에 {MOST}개까지만 넣을 수 있습니다.")));
        }
        let is_same = next.len() == chosen.len()
            && next
                .iter()
                .zip(&chosen)
                .all(|(new, old)| new.place() == old.place());
        if is_same {
            return Ok(chosen);
        }
        chosen = next;
    }
    Err(bad("함께 맞는 버전을 찾지 못했습니다."))
}

fn is_there(list: &List, there: &[There], name: &str, lowest: &str, by: &str) -> Res<bool> {
    let short = name.rsplit('/').next().unwrap_or(name);
    let Some(known) = there.iter().find(|it| it.name == short) else {
        return Ok(false);
    };
    if known.full_name != name {
        return Err(bad(&format!(
            "{by}에 {name}이(가) 필요하지만, 이름이 같은 다른 모듈 {}이(가) 있습니다.",
            known.full_name
        )));
    }
    if !reaches(&known.version, lowest) {
        return Err(bad(&format!(
            "{by}에 {name} {lowest}이(가) 필요하지만 {}을(를) 쓰는 중입니다. 그것을 먼저 새 버전으로 바꾸십시오.",
            known.version
        )));
    }
    let mut same = list.modules.iter();
    if !same.any(|it| it.full_name() == name && it.sha256 == known.sha256) {
        return Err(bad(&format!(
            "쓰는 중인 {name} {}은(는) 이 스토어의 것과 다른 파일입니다.",
            known.version
        )));
    }
    if known.is_off {
        return Err(bad(&format!(
            "{by}에 필요한 {name}이(가) 중지되어 있습니다. 그것을 먼저 다시 켜십시오."
        )));
    }
    Ok(true)
}

fn bad(text: &str) -> Error {
    Error::Invalid(text.to_string())
}
