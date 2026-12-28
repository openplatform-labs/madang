//! Makes the list of a store from its files, so that nobody writes it by hand. Nothing here goes to another machine.

use super::choose::choose;
use super::list::{Entry, List, Spot, plain, version};
use super::{FILES, LIST};
use crate::bundle;
use crate::declare::{self, Base};
use crate::fault::{Faults, lines};
use crate::read::read;
use crate::store::replace;
use mbase::{Error, Res};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wish {
    pub folder: String,
    /// The short name and the title. A new list needs both.
    pub name: Option<String>,
    pub title: Option<String>,
    /// Files of other repositories, and where a copy of each is on this machine.
    pub from: Vec<(Spot, String)>,
    /// `maker/name`, the version and the reason.
    pub withdraw: Vec<(String, String, String)>,
    /// Only says whether the list is what this would make.
    pub only_looks: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub revision: i64,
    pub is_changed: bool,
    /// All that the list has, with a word where something is new.
    pub lines: Vec<String>,
}

struct Seen {
    entry: Entry,
    text: String,
}

/// Leaves the list as it is if anything is wrong.
pub fn make(base: &Base<'_>, wish: &Wish) -> Res<Made> {
    let folder = Path::new(&wish.folder);
    let before = text_of(folder.join(LIST).as_path(), super::list::MAX_BYTES)?;
    let old = match &before {
        Some(text) => Some(List::read(text)?),
        None if wish.only_looks => return Err(bad(&format!("{LIST}이 없습니다."))),
        None => None,
    };
    let mut list = begin(old.as_ref(), wish)?;
    let seen = files(folder, wish)?;
    let mut wrong = Vec::new();
    let mut new = Vec::new();
    for one in &seen {
        let name = format!("{} {}", one.entry.full_name(), one.entry.version);
        let mut modules = list.modules.iter_mut();
        let known = modules.find(|it| it.place() == one.entry.place());
        match known {
            Some(known) if known.sha256 != one.entry.sha256 => wrong.push(format!(
                "{name}: 이미 낸 버전의 파일이 바뀌었습니다. 고친 것은 새 버전으로 내십시오."
            )),
            Some(known) if known.file != one.entry.file => {
                wrong.push(format!("{name}: 이미 낸 파일의 자리가 바뀌었습니다."));
            }
            Some(known) => {
                let withdrawn = known.withdrawn.clone();
                *known = one.entry.clone();
                known.withdrawn = withdrawn;
            }
            None => {
                new.push(one.entry.place());
                list.modules.push(one.entry.clone());
            }
        }
    }
    let mut unseen = Vec::new();
    for entry in &list.modules {
        if seen.iter().any(|it| it.entry.place() == entry.place()) {
            continue;
        }
        let name = format!("{} {}", entry.full_name(), entry.version);
        if entry.file.other.is_some() {
            unseen.push(name);
        } else {
            wrong.push(format!(
                "{name}: {}이(가) 없습니다. 낸 파일은 지우지 말고 --withdraw로 거둬들이십시오.",
                entry.file.path
            ));
        }
    }
    let mut withdrawn = Vec::new();
    for (name, version, why) in &wish.withdraw {
        let mut modules = list.modules.iter_mut();
        match modules.find(|it| it.full_name() == *name && it.version == *version) {
            Some(entry) => {
                entry.withdrawn = why.clone();
                withdrawn.push(entry.place());
            }
            None => wrong.push(format!("{name} {version}: 목록에 없는 버전입니다.")),
        }
    }
    refuse(&wrong)?;
    list.sort()?;
    for entry in list.modules.iter().filter(|it| it.withdrawn.is_empty()) {
        if let Err(error) = try_out(base, &list, entry, &seen) {
            wrong.push(format!(
                "{} {}: {}",
                entry.full_name(),
                entry.version,
                error.user_message()
            ));
        }
    }
    if wish.only_looks {
        for name in &unseen {
            wrong.push(format!(
                "{name}: 다른 저장소의 파일이라 보지 못했습니다. 받아서 --from으로 주십시오."
            ));
        }
    }
    refuse(&wrong)?;
    let is_changed = old.as_ref() != Some(&list);
    if is_changed && !wish.only_looks {
        list.revision = list
            .revision
            .checked_add(1)
            .ok_or_else(|| bad("개정 번호가 너무 큽니다."))?;
    }
    let text = list.text();
    // What the administrator's program would say to it.
    List::read(&text)?;
    let is_other = before.as_ref() != Some(&text);
    if wish.only_looks && is_other {
        return Err(bad(&format!(
            "{LIST}이 파일과 다릅니다. --make-store로 다시 만드십시오."
        )));
    }
    if is_other {
        replace(folder, LIST, &text)?;
    }
    let mut lines = Vec::new();
    for entry in &list.modules {
        let place = entry.place();
        let mark = if new.contains(&place) {
            " (새로 넣음)"
        } else if withdrawn.contains(&place) {
            " (거둬들임)"
        } else {
            ""
        };
        let (name, version) = (entry.full_name(), &entry.version);
        lines.push(format!("{name} {version} {}{mark}", entry.title));
    }
    Ok(Made {
        revision: list.revision,
        is_changed,
        lines,
    })
}

fn begin(old: Option<&List>, wish: &Wish) -> Res<List> {
    let title = wish.title.as_ref().map(|text| plain(text)).transpose()?;
    if let Some(old) = old {
        let mut list = old.clone();
        if wish.name.as_ref().is_some_and(|name| *name != old.store) {
            return Err(bad("스토어의 이름은 바꿀 수 없습니다. 제목만 바뀝니다."));
        }
        list.title = title.unwrap_or(list.title);
        return Ok(list);
    }
    match (&wish.name, title) {
        (Some(name), Some(title)) => Ok(List {
            store: name.clone(),
            title,
            revision: 0,
            modules: Vec::new(),
        }),
        _ => Err(bad(
            "새 스토어입니다. --store-name과 --store-title을 함께 적으십시오.",
        )),
    }
}

/// Whether a program with this module and what it needs could start. Files that nobody has at hand are left out only if they
/// aren't needed.
fn try_out(base: &Base<'_>, list: &List, entry: &Entry, seen: &[Seen]) -> Res<()> {
    let text = |entry: &Entry| {
        let mut all = seen.iter();
        let found = all.find(|it| it.entry.place() == entry.place());
        found.map(|it| it.text.clone())
    };
    // It has been tried when it came in.
    if text(entry).is_none() {
        return Ok(());
    }
    let mut texts = Vec::new();
    for one in choose(list, entry, &[], base.names)? {
        texts.push(text(one).ok_or_else(|| {
            bad(&format!(
                "기대는 {} {}의 파일을 --from으로 주십시오.",
                one.full_name(),
                one.version
            ))
        })?);
    }
    match declare::load(base, &texts) {
        Ok(_) => Ok(()),
        Err(faults) => Err(bad(&lines(&faults))),
    }
}

fn files(folder: &Path, wish: &Wish) -> Res<Vec<Seen>> {
    let mut found = Vec::new();
    let inside = folder.join(FILES);
    let entries = fs::read_dir(inside.as_path()).map_err(|error| {
        bad(&format!(
            "{}: 읽을 수 없습니다. {error}",
            inside.as_path().display()
        ))
    })?;
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            return Err(bad(&format!(
                "{FILES}: 읽을 수 없는 이름의 파일이 있습니다."
            )));
        };
        if !name.starts_with('.') {
            names.push(name);
        }
    }
    names.sort();
    for name in names {
        let path = format!("{FILES}/{name}");
        let one = look(
            inside.as_path().join(name.as_str()).as_path(),
            Spot::own(&path),
        )?;
        let entry = &one.entry;
        let ending = if bundle::is_bundle(&one.text) {
            bundle::ENDING
        } else {
            "mod"
        };
        let right = format!("{}-{}.{ending}", entry.name, entry.version);
        if name != right {
            return Err(bad(&format!("{path}: 파일의 이름은 {right}여야 합니다.")));
        }
        found.push(one);
    }
    for (spot, copy) in &wish.from {
        found.push(look(Path::new(copy), spot.clone())?);
    }
    Ok(found)
}

fn look(at: &Path, spot: Spot) -> Res<Seen> {
    let path = spot.path.clone();
    let text = text_of(at, bundle::MAX_BYTES)?.ok_or_else(|| bad(&format!("{path}: 없습니다.")))?;
    let mut faults = Faults::default();
    let package = read(&text, &mut faults);
    if !faults.list.is_empty() {
        return Err(bad(&format!("{path}\n{}", lines(&faults.list))));
    }
    version(&package.head.version)?;
    let entry = Entry::of(&package, &text, spot);
    Ok(Seen { entry, text })
}

/// Nothing if there is no such file.
fn text_of(at: &Path, most: usize) -> Res<Option<String>> {
    let about = match fs::symlink_metadata(at) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        about => about?,
    };
    let is_large = usize::try_from(about.len()).map_or(true, |size| size > most);
    if !about.is_file() || is_large {
        return Err(bad(&format!(
            "{}: {} KiB까지의 파일이어야 하고 링크는 읽지 않습니다.",
            at.display(),
            most / 1024
        )));
    }
    let text = String::from_utf8(fs::read(at)?);
    text.map(Some)
        .map_err(|_| bad(&format!("{}: UTF-8로 적은 글이 아닙니다.", at.display())))
}

fn refuse(wrong: &[String]) -> Res<()> {
    if wrong.is_empty() {
        return Ok(());
    }
    Err(bad(&format!(
        "목록을 그대로 두었습니다.\n{}",
        wrong.join("\n")
    )))
}

fn bad(text: &str) -> Error {
    Error::Invalid(text.to_string())
}
