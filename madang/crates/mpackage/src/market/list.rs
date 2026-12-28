//! `store.json`: what a store has, in enough detail to show it without a single one of its files.

use super::{is_repository, is_step};
use crate::read::{LANGUAGE, PLATFORM, Package, numbers};
use crate::store::Asks;
use mbase::crypto::{sha256, to_hex};
use mbase::{Error, Json, Res};

pub const MAX_BYTES: usize = 512 * 1024;
const FORMAT: i64 = 1;
const MAX_WORDS: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub struct List {
    /// The short name of the store.
    pub store: String,
    pub title: String,
    /// Grows with every change, so that nobody can pass off an old list as the newest.
    pub revision: i64,
    /// One for each version of each module, in the order of `Entry::place`.
    pub modules: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub maker: String,
    pub name: String,
    pub version: String,
    pub title: String,
    pub summary: String,
    pub language: i64,
    pub platform: i64,
    /// As `app_stock`, or `maker/name 1.2` with the lowest version of a file.
    pub needs: Vec<String>,
    pub asks: Asks,
    pub file: Spot,
    pub size: i64,
    pub sha256: String,
    /// Why nobody should install it any more. Empty for all others.
    pub withdrawn: String,
}

/// Where the file is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spot {
    /// Another repository and the commit in it. The keeper of the store doesn't command it, so only a commit will do.
    pub other: Option<(String, String)>,
    pub path: String,
}

impl Entry {
    /// What the list has to say about this file.
    pub fn of(package: &Package, text: &str, file: Spot) -> Entry {
        let head = &package.head;
        let needs = head.needs.iter().map(|(name, lowest)| {
            let needed = format!("{name} {lowest}");
            needed.trim_end().to_string()
        });
        Entry {
            maker: head.maker.clone(),
            name: head.name.clone(),
            version: head.version.clone(),
            title: head.label.clone(),
            summary: head.summary.clone(),
            language: LANGUAGE.parse().unwrap_or_default(),
            platform: PLATFORM.parse().unwrap_or_default(),
            needs: needs.collect(),
            asks: Asks::of(package),
            file,
            size: i64::try_from(text.len()).unwrap_or(i64::MAX),
            sha256: to_hex(&sha256(text.as_bytes())),
            withdrawn: String::new(),
        }
    }

    /// Whether the list tells the truth about a file, which is what `found` comes from.
    pub fn agrees(&self, found: &Entry) -> bool {
        let mut found = found.clone();
        found.file = self.file.clone();
        found.withdrawn = self.withdrawn.clone();
        *self == found
    }

    /// `maker/name`
    pub fn full_name(&self) -> String {
        format!("{}/{}", self.maker, self.name)
    }

    pub fn place(&self) -> (String, Vec<u32>) {
        (self.full_name(), numbers(&self.version))
    }

    /// Whether this program can read it at all.
    pub fn is_known(&self) -> bool {
        self.language.to_string() == LANGUAGE && self.platform.to_string() == PLATFORM
    }

    fn json(&self) -> Json {
        let texts = |list: &[String]| -> Json {
            Json::Arr(list.iter().map(|it| Json::from(it.as_str())).collect())
        };
        let mut asks = Vec::new();
        for (key, list) in self.asks.parts() {
            if !list.is_empty() {
                asks.push((key, texts(list)));
            }
        }
        let mut file = Vec::new();
        if let Some((repository, commit)) = &self.file.other {
            file.push(("repo", Json::from(repository.as_str())));
            file.push(("commit", Json::from(commit.as_str())));
        }
        file.push(("path", Json::from(self.file.path.as_str())));
        Json::obj(vec![
            ("maker", Json::from(self.maker.as_str())),
            ("name", Json::from(self.name.as_str())),
            ("version", Json::from(self.version.as_str())),
            ("title", Json::from(self.title.as_str())),
            ("summary", Json::from(self.summary.as_str())),
            ("language", Json::from(self.language)),
            ("platform", Json::from(self.platform)),
            ("needs", texts(&self.needs)),
            ("asks", Json::obj(asks)),
            ("file", Json::obj(file)),
            ("size", Json::from(self.size)),
            ("sha256", Json::from(self.sha256.as_str())),
            ("withdrawn", Json::from(self.withdrawn.as_str())),
        ])
    }

    fn read(json: &Json) -> Res<Entry> {
        const KEYS: [&str; 13] = [
            "maker",
            "name",
            "version",
            "title",
            "summary",
            "language",
            "platform",
            "needs",
            "asks",
            "file",
            "size",
            "sha256",
            "withdrawn",
        ];
        only(json, &KEYS)?;
        let mut asks = Asks::default();
        let given = field(json, "asks")?;
        let mut known = Vec::new();
        for (key, place) in asks.places() {
            known.push(key);
            if let Some(list) = given.get(key) {
                *place = texts(list)?;
            }
        }
        only(given, &known)?;
        Ok(Entry {
            maker: word(json, "maker")?,
            name: word(json, "name")?,
            version: version(json.str("version")?)?,
            title: words(json, "title")?,
            summary: words(json, "summary")?,
            language: json.int("language")?,
            platform: json.int("platform")?,
            needs: texts(field(json, "needs")?)?,
            asks,
            file: Spot::read(field(json, "file")?)?,
            size: json.int("size")?,
            sha256: hex(json.str("sha256")?, 64)?,
            withdrawn: words(json, "withdrawn")?,
        })
    }
}

impl Spot {
    pub fn own(path: &str) -> Spot {
        Spot {
            other: None,
            path: path.to_string(),
        }
    }

    /// A file in another repository.
    pub fn other(repository: &str, commit: &str, path: &str) -> Res<Spot> {
        if !is_repository(repository) {
            return Err(bad(&format!("{repository}: 소유자/저장소가 아닙니다.")));
        }
        let commit = hex(commit, 40)?;
        Ok(Spot {
            other: Some((repository.to_string(), commit)),
            path: way(path)?,
        })
    }

    fn read(json: &Json) -> Res<Spot> {
        only(json, &["repo", "commit", "path"])?;
        let path = json.str("path")?;
        if json.get("repo").is_none() && json.get("commit").is_none() {
            return Ok(Spot::own(&way(path)?));
        }
        Spot::other(json.str("repo")?, json.str("commit")?, path)
    }
}

impl List {
    /// Refuses whatever it doesn't know: it may be what a newer program must heed.
    pub fn read(text: &str) -> Res<List> {
        if text.len() > MAX_BYTES {
            return Err(bad("스토어의 목록이 너무 큽니다(최대 512 KiB)."));
        }
        let json = Json::parse(text).map_err(|_| bad("스토어의 목록이 JSON이 아닙니다."))?;
        if json.get("format").and_then(|it| it.as_int()) != Some(FORMAT) {
            return Err(bad(
                "이 마당이 모르는 형식의 목록입니다. 마당을 업데이트해야 할 수 있습니다.",
            ));
        }
        only(&json, &["format", "store", "title", "revision", "modules"])?;
        let mut list = List {
            store: word(&json, "store")?,
            title: words(&json, "title")?,
            revision: json.int("revision")?,
            modules: Vec::new(),
        };
        for (place, one) in json.arr("modules")?.iter().enumerate() {
            let entry = Entry::read(one).map_err(|error| {
                let number = place.saturating_add(1);
                bad(&format!("{number}번째 모듈: {}", error.user_message()))
            })?;
            list.modules.push(entry);
        }
        list.sort()?;
        Ok(list)
    }

    /// Puts the modules in their order, and refuses two that couldn't be told apart.
    pub fn sort(&mut self) -> Res<()> {
        self.modules.sort_by_key(|entry| entry.place());
        let mut before: Option<&Entry> = None;
        for entry in &self.modules {
            if before.is_some_and(|it| it.place() == entry.place()) {
                return Err(bad(&format!(
                    "{} {}이(가) 목록에 둘입니다.",
                    entry.full_name(),
                    entry.version
                )));
            }
            let mut others = self.modules.iter();
            if others.any(|it| it.name == entry.name && it.maker != entry.maker) {
                return Err(bad(&format!(
                    "{}: 같은 이름의 모듈을 두 제작자가 냈습니다.",
                    entry.name
                )));
            }
            before = Some(entry);
        }
        Ok(())
    }

    pub fn find(&self, full_name: &str, version: &str) -> Option<&Entry> {
        let mut modules = self.modules.iter();
        modules.find(|it| it.full_name() == full_name && it.version == version)
    }

    /// Refuses a list that takes back what `before` has said. Whoever has let a store in has let in that list.
    pub fn must_follow(&self, before: &List) -> Res<()> {
        if self.store != before.store {
            return Err(bad(&format!(
                "스토어의 이름이 {}에서 {}(으)로 바뀌었습니다.",
                before.store, self.store
            )));
        }
        if self.revision < before.revision {
            return Err(bad(&format!(
                "전에 읽은 목록(개정 {})보다 옛것(개정 {})입니다. 몇 분 뒤에 다시 읽으십시오.",
                before.revision, self.revision
            )));
        }
        for old in &before.modules {
            let name = format!("{} {}", old.full_name(), old.version);
            match self.find(&old.full_name(), &old.version) {
                None => return Err(bad(&format!("{name}이(가) 목록에서 없어졌습니다."))),
                Some(new) if new.sha256 != old.sha256 => {
                    return Err(bad(&format!("{name}의 파일이 바뀌었습니다.")));
                }
                _ => {}
            }
        }
        if self.revision == before.revision && self != before {
            return Err(bad("개정 번호는 그대로인데 목록이 바뀌었습니다."));
        }
        Ok(())
    }

    /// The same for the same list, on every machine.
    pub fn text(&self) -> String {
        let modules = self.modules.iter().map(|entry| entry.json()).collect();
        let json = Json::obj(vec![
            ("format", Json::from(FORMAT)),
            ("store", Json::from(self.store.as_str())),
            ("title", Json::from(self.title.as_str())),
            ("revision", Json::from(self.revision)),
            ("modules", Json::Arr(modules)),
        ]);
        let mut text = String::new();
        spread(&json, 0, &mut text);
        text.push('\n');
        text
    }
}

/// One field on a line, so that a change can be read where two versions of the list are compared.
fn spread(json: &Json, depth: usize, text: &mut String) {
    let inner = "  ".repeat(depth.saturating_add(1));
    let outer = "  ".repeat(depth);
    let mut mark = "";
    match json {
        Json::Obj(fields) if !fields.is_empty() => {
            text.push('{');
            for (key, value) in fields {
                text.push_str(&format!("{mark}\n{inner}{}: ", Json::from(key.as_str())));
                spread(value, depth.saturating_add(1), text);
                mark = ",";
            }
            text.push_str(&format!("\n{outer}}}"));
        }
        Json::Arr(items) if items.iter().any(|it| it.as_obj().is_some()) => {
            text.push('[');
            for item in items {
                text.push_str(&format!("{mark}\n{inner}"));
                spread(item, depth.saturating_add(1), text);
                mark = ",";
            }
            text.push_str(&format!("\n{outer}]"));
        }
        _ => text.push_str(&json.to_string()),
    }
}

pub fn version(text: &str) -> Res<String> {
    let parts = numbers(text);
    let plain: Vec<String> = parts.iter().map(|it| it.to_string()).collect();
    if parts.len() != 3 || plain.join(".") != text {
        return Err(bad(&format!("{text}: 1.0.0처럼 적은 버전이 아닙니다.")));
    }
    Ok(text.to_string())
}

pub fn is_word(text: &str) -> bool {
    let fits = |it: char| it.is_ascii_lowercase() || it.is_ascii_digit() || it == '_';
    let first = text.chars().next();
    first.is_some_and(|it| it.is_ascii_lowercase()) && text.len() <= 64 && text.chars().all(fits)
}

fn word(json: &Json, key: &str) -> Res<String> {
    let text = json.str(key)?;
    if !is_word(text) {
        return Err(bad(&format!(
            "{key}: 영문 소문자, 숫자, _로 된 이름이 아닙니다."
        )));
    }
    Ok(text.to_string())
}

fn words(json: &Json, key: &str) -> Res<String> {
    plain(json.str(key)?).map_err(|_| bad(&format!("{key}: 한 줄로 된 500자까지의 글이 아닙니다.")))
}

pub fn plain(text: &str) -> Res<String> {
    if text.chars().count() > MAX_WORDS || text.chars().any(|it| it.is_control()) {
        return Err(bad("한 줄로 된 500자까지의 글이 아닙니다."));
    }
    Ok(text.to_string())
}

fn texts(json: &Json) -> Res<Vec<String>> {
    let list = json.as_arr().ok_or_else(|| bad("글의 목록이 아닙니다."))?;
    let mut found = Vec::new();
    for one in list {
        let text = one.as_str().ok_or_else(|| bad("글의 목록이 아닙니다."))?;
        if text.len() > 4096 || text.chars().any(|it| it.is_control()) {
            return Err(bad("목록에 쓸 수 없는 글이 있습니다."));
        }
        found.push(text.to_string());
    }
    Ok(found)
}

fn hex(text: &str, length: usize) -> Res<String> {
    let fits = |it: char| it.is_ascii_digit() || ('a'..='f').contains(&it);
    if text.len() != length || !text.chars().all(fits) {
        return Err(bad(&format!("{text}: 16진수 {length}자가 아닙니다.")));
    }
    Ok(text.to_string())
}

fn way(path: &str) -> Res<String> {
    let is_file = path.ends_with(".mod") || path.ends_with(".madang");
    if !is_file || path.len() > 300 || !path.split('/').all(is_step) {
        return Err(bad(&format!("{path}: 모듈 파일의 경로가 아닙니다.")));
    }
    Ok(path.to_string())
}

fn field<'j>(json: &'j Json, key: &str) -> Res<&'j Json> {
    json.get(key)
        .ok_or_else(|| bad(&format!("{key}이(가) 없습니다.")))
}

fn only(json: &Json, known: &[&str]) -> Res<()> {
    let fields = json
        .as_obj()
        .ok_or_else(|| bad("목록의 모양이 다릅니다."))?;
    match fields
        .iter()
        .find(|(key, _)| !known.contains(&key.as_str()))
    {
        Some((key, _)) => Err(bad(&format!("{key}: 모르는 항목입니다."))),
        None => Ok(()),
    }
}

fn bad(text: &str) -> Error {
    Error::Invalid(text.to_string())
}
