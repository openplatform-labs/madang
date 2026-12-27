//! A module of several files as one: a text in which each file stands behind its name and its size.
//!
//! ```text
//! madang bundle 1
//! file module.mod 812
//! (812 bytes)
//! …
//! end
//! ```
//!
//! The same files always give the same bytes, and no other bytes are taken for them.

/// With the name of the module, the maker, and the permissions.
pub const HEAD: &str = "module.mod";
/// A2UI.
pub const ABOUT: &str = "about.a2ui";
/// After the dot of a bundle's own name.
pub const ENDING: &str = "madang";
pub const MAX_BYTES: usize = 512 * 1024;
pub const MAX_FILE_BYTES: usize = 128 * 1024;
const MAX_FILES: usize = 64;
const MAX_PATH_BYTES: usize = 100;
/// Two folders and the file.
const MAX_STEPS: usize = 3;
const MARK: &str = "madang bundle ";
const FIRST: &str = "madang bundle 1\n";
const LAST: &str = "end\n";

/// A file in a bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub path: String,
    pub text: String,
}

/// Says what is wrong, for people.
pub type Told<T> = Result<T, String>;

/// Whether a text wants to be a bundle. It says nothing about whether it is a good one.
pub fn is_bundle(text: &str) -> bool {
    text.starts_with(MARK)
}

/// Whether a file may be called so. Such a name never leads out of a folder.
pub fn is_path(path: &str) -> bool {
    let fits = |letter: char| {
        letter.is_ascii_lowercase() || letter.is_ascii_digit() || "_-.".contains(letter)
    };
    let is_step = |step: &str| !step.is_empty() && !step.starts_with('.') && step.chars().all(fits);
    path.len() <= MAX_PATH_BYTES
        && path.split('/').count() <= MAX_STEPS
        && path.split('/').all(is_step)
}

/// The order of `pieces` doesn't matter.
pub fn write(mut pieces: Vec<Piece>) -> Told<String> {
    pieces.sort_by(|left: &Piece, right: &Piece| {
        let place = |piece: &Piece| (piece.path != HEAD, piece.path.clone());
        place(left).cmp(&place(right))
    });
    if pieces.first().is_none_or(|piece| piece.path != HEAD) {
        return Err(format!("{HEAD}가 없습니다."));
    }
    if pieces.len() > MAX_FILES {
        return Err(format!("파일은 {MAX_FILES}개까지입니다."));
    }
    let mut text = FIRST.to_string();
    let mut before = "";
    for piece in &pieces {
        let path = piece.path.as_str();
        if !is_path(path) {
            return Err(format!(
                "{path}: 쓸 수 없는 경로입니다. 영문 소문자, 숫자, _, -, .만 쓰고 폴더는 두 겹까지입니다."
            ));
        }
        if path == before {
            return Err(format!("{path}: 두 번 들어 있습니다."));
        }
        if piece.text.len() > MAX_FILE_BYTES {
            return Err(format!("{path}: 파일이 너무 큽니다(최대 128 KiB)."));
        }
        let is_odd = |letter: char| letter.is_control() && letter != '\n' && letter != '\t';
        if piece.text.chars().any(is_odd) {
            return Err(format!(
                "{path}: 줄바꿈은 LF만 받고, 다른 제어 문자는 받지 않습니다."
            ));
        }
        text.push_str(&format!("file {path} {}\n", piece.text.len()));
        text.push_str(&piece.text);
        text.push('\n');
        before = path;
    }
    text.push_str(LAST);
    if text.len() > MAX_BYTES {
        return Err("묶음이 너무 큽니다(최대 512 KiB).".to_string());
    }
    Ok(text)
}

pub fn open(text: &str) -> Told<Vec<Piece>> {
    if text.len() > MAX_BYTES {
        return Err("묶음이 너무 큽니다(최대 512 KiB).".to_string());
    }
    let mut rest = text
        .strip_prefix(FIRST)
        .ok_or_else(|| "이 마당이 모르는 형식의 묶음입니다.".to_string())?;
    let mut pieces = Vec::new();
    while rest != LAST {
        let (piece, after) = next(rest).ok_or_else(|| {
            format!(
                "묶음이 깨졌습니다. {}번째 파일을 읽을 수 없습니다.",
                pieces.len().saturating_add(1)
            )
        })?;
        pieces.push(piece);
        rest = after;
    }
    // Whatever could be written in two ways, such as the order or a size of 007, is caught here.
    if write(pieces.clone())? != text {
        return Err(
            "묶음이 정한 모양과 다릅니다. madang --bundle-module로 만드십시오.".to_string(),
        );
    }
    Ok(pieces)
}

fn next(rest: &str) -> Option<(Piece, &str)> {
    let (line, after) = rest.split_once('\n')?;
    let (path, size) = line.strip_prefix("file ")?.rsplit_once(' ')?;
    let size: usize = size.parse().ok()?;
    let piece = Piece {
        path: path.to_string(),
        text: after.get(..size)?.to_string(),
    };
    Some((piece, after.get(size..)?.strip_prefix('\n')?))
}
