//! Who made the module, and what it needs.

use super::{GroupDecl, Head, Names, alone, unknown};
use crate::bundle;
use crate::fault::{Faults, Got, fault};
use crate::parse::Cursor;
use crate::text::Line;

/// What this program understands.
pub(crate) const LANGUAGE: &str = "1";
pub(crate) const PLATFORM: &str = "1";
/// The names of the modules of the program begin with these.
const TAKEN: [&str; 14] = [
    "res", "ir", "base", "hr", "crm", "stock", "account", "sale", "purchase", "product", "uom",
    "app", "mail", "seed",
];

pub(super) const NO_PARTS: &str = "part는 폴더로 만든 모듈의 module.mod에만 적습니다.";

pub fn read(line: &Line, faults: &mut Faults) -> Got<Head> {
    let mut at = Cursor::new(line);
    if !at.takes_word("module") {
        return at.bad("파일은 module로 시작해야 합니다.");
    }
    let mut head = Head {
        line: line.no,
        name: at.short_name()?,
        label: at.text()?,
        ..Head::default()
    };
    at.end()?;
    faults.module = head.name.clone();
    if TAKEN.contains(&head.name.as_str()) || head.name.starts_with("app_") {
        faults.add(
            line.no,
            "마당이 쓰는 이름이라 모듈의 이름으로 쓸 수 없습니다.",
        );
    }
    let (mut language, mut platform) = (String::new(), String::new());
    for below in &line.below {
        let read = one(below, &mut head, &mut language, &mut platform);
        faults.keep(read);
    }
    for (name, is_missing) in [
        ("maker", head.maker.is_empty()),
        ("version", head.version.is_empty()),
        ("summary", head.summary.is_empty()),
    ] {
        if is_missing {
            faults.add(line.no, &format!("머리에 {name}이(가) 없습니다."));
        }
    }
    if language != LANGUAGE || platform != PLATFORM {
        faults.add(
            line.no,
            "이 마당은 language 1, platform 1인 모듈만 쓸 수 있습니다.",
        );
    }
    Ok(head)
}

fn one(line: &Line, head: &mut Head, language: &mut String, platform: &mut String) -> Got<()> {
    let mut at = Cursor::new(line);
    let word = at.name()?;
    match word.as_str() {
        "maker" => head.maker = at.short_name()?,
        "version" => head.version = version(&mut at, 3)?,
        "language" => *language = at.number()?,
        "platform" => *platform = at.number()?,
        "part" => {
            let path = at.text().map_err(|_| fault(line.no, NO_PARTS))?;
            if !bundle::is_path(&path) || !path.ends_with(".mod") || path == bundle::HEAD {
                return Err(fault(
                    line.no,
                    &format!("{path}: 부분으로 쓸 수 없는 경로입니다."),
                ));
            }
            if head.files.contains(&path) {
                return Err(fault(line.no, &format!("{path}: 두 번 적었습니다.")));
            }
            head.files.push(path);
        }
        "summary" => head.summary = at.text()?,
        "needs" => loop {
            let mut name = at.short_name()?;
            let mut lowest = String::new();
            if at.takes("/") {
                name = format!("{name}/{}", at.short_name()?);
                lowest = version(&mut at, 2)?;
            }
            head.needs.push((name, lowest));
            if !at.takes(",") {
                break;
            }
        },
        "reads" => {
            let model = at.name()?;
            at.must(":")?;
            head.reads.entry(model).or_default().extend(at.names()?);
        }
        "extends" => head.extends.extend(at.names()?),
        "seeds" => head.seeds.extend(at.names()?),
        "opens" => head.opens.extend(at.names()?),
        "uses" => head.uses.extend(at.names()?),
        _ => return unknown(line, &word),
    }
    at.end()?;
    alone(line)
}

fn version(at: &mut Cursor<'_>, parts: usize) -> Got<String> {
    let line = at.line();
    let text = at.number()?;
    let fits = |part: &str| part.parse::<u32>().is_ok();
    if text.split('.').count() != parts || !text.split('.').all(fits) {
        return Err(fault(line, &format!("{text}: 버전이 아닙니다.")));
    }
    Ok(text)
}

pub(crate) fn numbers(version: &str) -> Vec<u32> {
    let parts = version.split('.');
    parts
        .map(|part: &str| part.parse::<u32>().unwrap_or(0))
        .collect()
}

pub fn is_newer(version: &str, other: &str) -> bool {
    numbers(version) > numbers(other)
}

/// Whether a version is at least another one, which may have fewer parts.
pub fn reaches(version: &str, lowest: &str) -> bool {
    // Another first number says that the new one doesn't do what the old one did.
    let (own, asked) = (numbers(version), numbers(lowest));
    own.first() == asked.first() && own >= asked
}

pub fn group(at: &mut Cursor<'_>, line: &Line, names: &mut Names) -> Got<GroupDecl> {
    let code = at.name()?;
    names.take(line.no, "group", &code)?;
    let label = at.text()?;
    let includes = if at.takes_word("includes") {
        at.names()?
    } else {
        Vec::new()
    };
    at.end()?;
    alone(line)?;
    Ok(GroupDecl {
        line: line.no,
        code,
        label,
        includes,
    })
}
