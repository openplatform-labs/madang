//! From a folder to a bundle. Nothing here knows the data folder.

use crate::bundle::{self, MAX_FILE_BYTES, Piece};
use crate::declare::{self, Base};
use crate::fault::{Fault, Faults, lines};
use crate::read::{self, Package};
use crate::store::{permissions, replace};
use mbase::crypto::{sha256, to_hex};
use mbase::{Error, Res};
use std::fs;
use std::path::Path;

/// How deep the files lie that a bundle can hold. What is deeper is told by its folder.
const DEPTH: usize = 2;

pub struct Packed {
    pub sha256: String,
    pub size: usize,
    pub permissions: Vec<String>,
    /// The paths in the bundle, in the order in which they are read.
    pub files: Vec<String>,
    /// What lies in the folder and isn't in the bundle.
    pub left: Vec<String>,
}

/// Writes the module in `folder` to the file `to`, if a program with it and `others`, which it needs, could start.
pub fn pack(base: &Base<'_>, folder: &Path, others: &[String], to: &Path) -> Res<Packed> {
    let name = to.file_name().and_then(|name| name.to_str());
    let ending = format!(".{}", bundle::ENDING);
    let Some(name) = name.filter(|name| name.ends_with(&ending)) else {
        return Err(bad(&format!(
            "{}: 묶음의 이름은 {ending}으로 끝나야 합니다.",
            to.display()
        )));
    };
    let head = text_of(folder, bundle::HEAD)?;
    let (mut package, mut faults) = (Package::default(), Faults::default());
    read::parts(&head, &mut package, &mut faults);
    refuse(&faults.list)?;
    let mut pieces = vec![Piece {
        path: bundle::HEAD.to_string(),
        text: head,
    }];
    let files = package.head.files;
    for path in files.iter().skip(1) {
        pieces.push(Piece {
            path: path.clone(),
            text: text_of(folder, path)?,
        });
    }
    let text = bundle::write(pieces).map_err(|text| bad(&text))?;
    let mut faults = Faults::default();
    let package = read::read(&text, &mut faults);
    refuse(&faults.list)?;
    let mut texts = vec![text.clone()];
    for other in others {
        let text = fs::read_to_string(other).map_err(|error| bad(&format!("{other}: {error}")))?;
        texts.push(text);
    }
    if let Err(faults) = declare::load(base, &texts) {
        refuse(&faults)?;
    }
    let mut left = Vec::new();
    rest(folder, "", DEPTH, &mut left)?;
    left.retain(|path| !files.contains(path));
    left.sort();
    let parent = to.parent().filter(|it| !it.as_os_str().is_empty());
    replace(parent.unwrap_or(Path::new(".")), name, &text)?;
    Ok(Packed {
        sha256: to_hex(&sha256(text.as_bytes())),
        size: text.len(),
        permissions: permissions(&package),
        files,
        left,
    })
}

/// `path` is one that `bundle::is_path` allows. A link could lead to anything that the user can read.
fn text_of(folder: &Path, path: &str) -> Res<String> {
    let mut at = folder.to_path_buf();
    for step in path.split('/') {
        at = at.as_path().join(step);
        let about = fs::symlink_metadata(at.as_path())
            .map_err(|error| bad(&format!("{path}: 읽을 수 없습니다. {error}")))?;
        if about.file_type().is_symlink() {
            return Err(bad(&format!("{path}: 링크는 묶지 않습니다.")));
        }
    }
    let about = fs::metadata(at.as_path())?;
    if !about.is_file() || usize::try_from(about.len()).map_or(true, |size| size > MAX_FILE_BYTES) {
        return Err(bad(&format!("{path}: 128 KiB까지의 파일이어야 합니다.")));
    }
    String::from_utf8(fs::read(at.as_path())?)
        .map_err(|_| bad(&format!("{path}: UTF-8로 적은 글이 아닙니다.")))
}

fn rest(folder: &Path, above: &str, depth: usize, found: &mut Vec<String>) -> Res<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        // Such as those of Git.
        if name.starts_with('.') {
            continue;
        }
        let path = format!("{above}{name}");
        if !entry.file_type()?.is_dir() {
            found.push(path);
        } else if let Some(depth) = depth.checked_sub(1) {
            rest(entry.path().as_path(), &format!("{path}/"), depth, found)?;
        } else {
            found.push(format!("{path}/"));
        }
    }
    Ok(())
}

fn refuse(faults: &[Fault]) -> Res<()> {
    if faults.is_empty() {
        return Ok(());
    }
    Err(bad(&format!(
        "모듈에 문제가 있어 묶음을 만들지 않았습니다.\n{}",
        lines(faults)
    )))
}

fn bad(text: &str) -> Error {
    Error::Invalid(text.to_string())
}
