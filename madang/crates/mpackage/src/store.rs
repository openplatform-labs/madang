//! The files in the data folder, and which of them the administrator has allowed. Nothing here touches the ledger.

use crate::backup;
use crate::bundle;
use crate::declare::{self, Base};
use crate::fault::{Fault, Faults, lines, refuse};
use crate::read::{Head, KindDecl, MAX_BYTES, Package, RuleKind, read};
use mbase::crypto::{sha256, to_hex};
use mbase::{Error, Json, Res};
use mkernel::{Home, Registry};
use mui::Channels;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// The folder with the files, `NAME.mod` or `NAME.madang` each.
pub const FOLDER: &str = "modules";
/// What the administrator has allowed.
pub const APPROVALS: &str = "modules.approved";
/// After the dot of a module in a single file.
pub(crate) const SINGLE: &str = "mod";
const VERSION: i64 = 1;
/// Where a file comes from that somebody has put there by hand.
const BY_HAND: &str = "file";
pub const IN_USE: &str = "on";
pub const STOPPED: &str = "off";

pub struct Loaded {
    pub registry: Registry,
    pub channels: Channels,
    pub approvals: Approvals,
    /// All files, also those without permission.
    pub files: Vec<Seen>,
    /// For the log: how much it matters, and one line.
    pub news: Vec<(&'static str, String)>,
}

/// A file as this start has found it.
#[derive(Debug, Clone)]
pub struct Seen {
    pub name: String,
    pub text: String,
    pub sha256: String,
    /// `IN_USE`, `STOPPED`, or empty without permission.
    pub state: &'static str,
    /// Why it can't be read.
    pub faults: String,
}

#[derive(Debug, Clone, PartialEq)]
struct Approval {
    store: String,
    maker: String,
    name: String,
    version: String,
    sha256: String,
    permissions: Vec<String>,
    state: String,
}

/// What was allowed before this start, and what is allowed with it.
pub struct Approvals {
    before: Option<String>,
    now: Vec<Approval>,
    is_new: bool,
}

/// A file as it lies there.
struct Found {
    name: String,
    /// With its ending.
    file: String,
    sha256: String,
    text: String,
}

/// `wanted` are the names and sums that the administrator allows now. A file without permission is only reported. One
/// with permission that isn't as it was allowed ends the start: its rules may guard what is in the ledger.
pub fn load(base: &Base<'_>, folder: &Path, wanted: &[(String, String)]) -> Res<Loaded> {
    let before = text_of(folder.join(APPROVALS).as_path())?;
    let mut approvals = Approvals {
        now: match &before {
            Some(text) => parse(text)?,
            None => Vec::new(),
        },
        before,
        is_new: false,
    };
    let files = files(folder.join(FOLDER).as_path())?;
    for (name, _) in wanted {
        if !files.iter().any(|file| file.name == *name) {
            return Err(bad(&format!(
                "{FOLDER}/{name}.mod나 {FOLDER}/{name}.madang이 없습니다."
            )));
        }
    }
    let (mut packages, mut faults, mut news) = (Vec::new(), Vec::new(), Vec::new());
    let (mut seen, mut new) = (Vec::new(), Vec::new());
    for approval in &approvals.now {
        if !files.iter().any(|file| file.name == approval.name) {
            faults.push(whole(&approval.name, "허락한 모듈의 파일이 없습니다."));
        }
    }
    for file in &files {
        let mut own = Faults::default();
        let mut package = read(&file.text, &mut own);
        let right = file_name(&package.head.name, &file.text);
        // Without a name there is something worse to say already.
        if !package.head.name.is_empty() && right != file.file {
            own.add(1, &format!("파일의 이름은 {right}여야 합니다."));
        }
        // One that can't even be opened doesn't say who it is.
        for fault in own.list.iter_mut().filter(|it| it.module.is_empty()) {
            fault.module = file.name.clone();
        }
        let wish = wanted.iter().find(|(name, _)| *name == file.name);
        let known = approvals.now.iter().position(|it| it.name == file.name);
        if wish.is_none() && known.is_none() {
            tell(file, &package, &own.list, &mut news);
            seen.push(Seen {
                name: file.name.clone(),
                text: file.text.clone(),
                sha256: file.sha256.clone(),
                state: "",
                faults: lines(&own.list),
            });
            continue;
        }
        let sum = match (wish, known.and_then(|place| approvals.now.get(place))) {
            (Some((_, sum)), _) => sum,
            (None, Some(approval)) => &approval.sha256,
            (None, None) => continue,
        };
        if *sum != file.sha256 {
            let text = format!(
                "허락한 파일이 아닙니다. 지금 파일의 SHA-256은 {}입니다.",
                file.sha256
            );
            faults.push(whole(&file.name, &text));
            continue;
        }
        // A new permission for what is stopped doesn't start it.
        let state = match known.and_then(|place| approvals.now.get(place)) {
            Some(approval) if approval.state == STOPPED => STOPPED,
            _ => IN_USE,
        };
        package.is_off = state == STOPPED;
        package.sum = file.sha256.clone();
        let mut fresh = approval(&package, &file.sha256, state);
        // The file can't say where it came from.
        if let Some(before) = known.and_then(|place| approvals.now.get(place))
            && before.sha256 == file.sha256
        {
            fresh.store = before.store.clone();
        }
        if known.is_none() {
            new.push(file.name.clone());
        }
        if wish.is_some() {
            approvals.now.retain(|approval| approval.name != file.name);
            approvals.now.push(fresh);
            approvals.is_new = true;
        } else if !approvals.now.contains(&fresh) {
            faults.push(whole(
                &file.name,
                "허락한 것과 제작자, 버전, 권한이 다릅니다.",
            ));
        }
        let note = if package.is_off { " (stopped)" } else { "" };
        news.push(("info", format!("module {}{note}", title(&package.head))));
        seen.push(Seen {
            name: file.name.clone(),
            text: file.text.clone(),
            sha256: file.sha256.clone(),
            state,
            faults: String::new(),
        });
        faults.extend(own.list);
        packages.push(package);
    }
    for package in packages.iter().filter(|it| new.contains(&it.head.name)) {
        for other in packages.iter().filter(|it| it.is_off) {
            if package.needs(other) {
                faults.push(whole(&package.head.name, &rests(&other.head.name)));
            }
        }
    }
    check(faults)?;
    let (registry, channels) = declare_all(base, packages)?;
    Ok(Loaded {
        registry,
        channels,
        approvals,
        files: seen,
        news,
    })
}

/// Said of a module that builds on one that is stopped.
pub(crate) fn rests(name: &str) -> String {
    format!("이 모듈이 기대는 {name}이(가) 중지되어 있습니다. 그것을 먼저 켜십시오.")
}

fn approval(package: &Package, sha256: &str, state: &str) -> Approval {
    Approval {
        store: BY_HAND.to_string(),
        maker: package.head.maker.clone(),
        name: package.head.name.clone(),
        version: package.head.version.clone(),
        sha256: sha256.to_string(),
        permissions: permissions(package),
        state: state.to_string(),
    }
}

/// The program with these files, each with whether it is stopped. `mark` makes their sums others than those that the ledger
/// has noted, so that it looks at all records again.
pub(crate) fn declare_files(
    base: &Base<'_>,
    files: &[(String, bool)],
    mark: &str,
) -> Res<Registry> {
    let texts: Vec<String> = files.iter().map(|(text, _)| text.clone()).collect();
    let mut packages = declare::read_all(&texts).map_err(|faults| refuse(&faults))?;
    for (package, (text, is_off)) in packages.iter_mut().zip(files) {
        package.is_off = *is_off;
        package.sum = format!("{mark}{}", to_hex(&sha256(text.as_bytes())));
    }
    Ok(declare_all(base, packages)?.0)
}

fn declare_all(base: &Base<'_>, packages: Vec<Package>) -> Res<(Registry, Channels)> {
    let sorted = declare::sort(base, packages).map_err(|faults| refuse(&faults))?;
    declare::declare(base, &sorted).map_err(|faults| refuse(&faults))
}

fn check(faults: Vec<Fault>) -> Res<()> {
    if faults.is_empty() {
        return Ok(());
    }
    Err(refuse(&faults))
}

fn whole(module: &str, text: &str) -> Fault {
    Fault {
        module: module.to_string(),
        file: String::new(),
        rule: String::new(),
        line: 0,
        text: text.to_string(),
    }
}

fn title(head: &Head) -> String {
    format!("{}/{} {}", head.maker, head.name, head.version)
}

/// All that the administrator has to know to decide.
fn tell(file: &Found, package: &Package, faults: &[Fault], news: &mut Vec<(&'static str, String)>) {
    let mut say = |text: String| news.push(("warn", text));
    if !faults.is_empty() {
        say(format!(
            "{}: 읽을 수 없는 모듈이라 쓰지 않습니다.",
            file.file
        ));
        for fault in faults {
            say(format!("  {fault}"));
        }
        return;
    }
    say(format!(
        "{}: 허락하지 않은 모듈이라 쓰지 않습니다.",
        title(&package.head)
    ));
    say("  누가 만들었는지 마당이 확인하지 못했습니다. 허락하면 아래의 권한으로 자료를 읽고 바꿀 수 있습니다.".to_string());
    for permission in permissions(package) {
        say(format!("  권한: {permission}"));
    }
    say(format!(
        "  허락: --approve-module {}:{}",
        file.name, file.sha256
    ));
}

/// What the head of a module asks for, in the words of the head.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Asks {
    pub uses: Vec<String>,
    /// As `model: field, field`.
    pub reads: Vec<String>,
    pub extends: Vec<String>,
    pub seeds: Vec<String>,
    pub opens: Vec<String>,
    /// As `inquiry.mail: inquiry.request`.
    pub receives: Vec<String>,
    /// As `inquiry.request: partner_id`.
    pub sends: Vec<String>,
    /// As `inquiry.request: group, group`.
    pub talks: Vec<String>,
    /// As `job.element: project.task`.
    pub counts: Vec<String>,
    /// As `project.task: project.automation`.
    pub automates: Vec<String>,
    /// The documents to which companies may add something.
    pub extras: Vec<String>,
    /// As `group: group, group`. Whoever gets the first gets the rights of the others too.
    pub groups: Vec<String>,
}

impl Asks {
    pub fn of(package: &Package) -> Asks {
        let head = &package.head;
        let mut asks = Asks {
            uses: head.uses.clone(),
            extends: head.extends.clone(),
            seeds: head.seeds.clone(),
            opens: head.opens.clone(),
            ..Asks::default()
        };
        for rule in &package.rules {
            if let RuleKind::Receive(receive) = &rule.what {
                asks.receives
                    .push(format!("{}: {}", receive.name, rule.model));
            }
        }
        for send in &package.sends {
            asks.sends.push(format!("{}: {}", send.model, send.to));
        }
        for talk in &package.talks {
            asks.talks
                .push(format!("{}: {}", talk.model, talk.groups.join(", ")));
        }
        for (model, counted) in counted(package) {
            asks.counts.push(format!("{model}: {counted}"));
        }
        for decl in &package.automations {
            asks.automates
                .push(format!("{}: {}", decl.model, decl.rules));
        }
        asks.extras
            .extend(package.extras.iter().map(|it| it.model.clone()));
        for (model, fields) in &head.reads {
            asks.reads.push(format!("{model}: {}", fields.join(", ")));
        }
        for group in &package.groups {
            let is_own = |code: &&String| package.groups.iter().any(|own| own.code == **code);
            let others = group.includes.iter().filter(|code| !is_own(code));
            let others: Vec<&str> = others.map(|code| code.as_str()).collect();
            if !others.is_empty() {
                asks.groups
                    .push(format!("{}: {}", group.code, others.join(", ")));
            }
        }
        asks
    }

    /// With the names that they have in the list of a store.
    pub fn parts(&self) -> [(&'static str, &[String]); 12] {
        [
            ("uses", self.uses.as_slice()),
            ("reads", self.reads.as_slice()),
            ("extends", self.extends.as_slice()),
            ("seeds", self.seeds.as_slice()),
            ("opens", self.opens.as_slice()),
            ("receives", self.receives.as_slice()),
            ("sends", self.sends.as_slice()),
            ("talks", self.talks.as_slice()),
            ("counts", self.counts.as_slice()),
            ("automates", self.automates.as_slice()),
            ("extras", self.extras.as_slice()),
            ("groups", self.groups.as_slice()),
        ]
    }

    pub fn places(&mut self) -> [(&'static str, &mut Vec<String>); 12] {
        [
            ("uses", &mut self.uses),
            ("reads", &mut self.reads),
            ("extends", &mut self.extends),
            ("seeds", &mut self.seeds),
            ("opens", &mut self.opens),
            ("receives", &mut self.receives),
            ("sends", &mut self.sends),
            ("talks", &mut self.talks),
            ("counts", &mut self.counts),
            ("automates", &mut self.automates),
            ("extras", &mut self.extras),
            ("groups", &mut self.groups),
        ]
    }

    /// For the administrator.
    pub fn lines(&self) -> Vec<String> {
        let mut found = Vec::new();
        for name in &self.uses {
            let what = match name.as_str() {
                "stock.transfer" => "입출고를 만들고 완료함",
                "stock.cost" => "완료한 출고의 재고 금액을 읽음",
                _ => "마당의 업무를 부름",
            };
            found.push(format!("{what} ({name})"));
        }
        for line in &self.reads {
            let (model, fields) = line.split_once(": ").unwrap_or((line.as_str(), ""));
            found.push(format!("{model}을(를) 읽음: {fields}"));
        }
        for (what, models) in [
            ("필드, 규칙, 화면을 더함", &self.extends),
            ("처음 자료를 넣음", &self.seeds),
            ("이 모듈의 그룹에게 보임", &self.opens),
            ("회사마다 항목을 더할 수 있음", &self.extras),
        ] {
            if !models.is_empty() {
                found.push(format!("{what}: {}", models.join(", ")));
            }
        }
        for (what, lines, link) in [
            ("바깥에서 받아 문서를 만듦", &self.receives, " → "),
            ("바깥으로 보냄", &self.sends, ", 받는 사람 "),
            ("바깥과의 대화를 읽음", &self.talks, ", 그룹 "),
            ("진척에 넣을 것을 셈", &self.counts, " ← "),
            (
                "바뀌면 사람이 정한 대로 알리거나 할 일을 맡김",
                &self.automates,
                ", 정하는 곳 ",
            ),
        ] {
            for line in lines {
                found.push(format!("{what}: {}", line.replacen(": ", link, 1)));
            }
        }
        for line in &self.groups {
            let (group, others) = line.split_once(": ").unwrap_or((line.as_str(), ""));
            found.push(format!("{group} 그룹이 이 권한을 가짐: {others}"));
        }
        found
    }
}

/// For which documents of the program the module counts what, by the names of the models.
pub(crate) fn counted(package: &Package) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    for count in &package.counts {
        let mut models = package.models.iter().filter(|it| it.name == count.model);
        let owner = models.find_map(|it| {
            let mut fields = it.fields.iter();
            let field = fields.find(|field| field.name == count.lines)?;
            match &field.kind {
                KindDecl::Lines(owner, _) => Some(owner.as_str()),
                _ => None,
            }
        });
        found.extend(owner.map(|owner| (count.model.as_str(), owner)));
    }
    found
}

/// What the module asks for, in the words that the administrator sees.
pub fn permissions(package: &Package) -> Vec<String> {
    Asks::of(package).lines()
}

/// In the order of their names, so that the same files always give the same program.
fn files(folder: &Path) -> Res<Vec<Found>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(Error::from(error)),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Ok(file_name) = entry.file_name().into_string() else {
            continue;
        };
        let Some((name, ending)) = file_name.rsplit_once('.') else {
            continue;
        };
        let (most, size) = match ending {
            SINGLE => (MAX_BYTES, "256 KiB"),
            bundle::ENDING => (bundle::MAX_BYTES, "512 KiB"),
            _ => continue,
        };
        let about = entry.metadata()?;
        if !about.is_file() || usize::try_from(about.len()).map_or(true, |size| size > most) {
            return Err(bad(&format!(
                "{FOLDER}/{file_name}: {size}까지의 파일이어야 합니다."
            )));
        }
        let bytes = fs::read(entry.path())?;
        let sha256 = to_hex(&sha256(&bytes));
        let text = String::from_utf8(bytes).map_err(|_| {
            bad(&format!(
                "{FOLDER}/{file_name}: UTF-8로 적은 글이 아닙니다."
            ))
        })?;
        if found.iter().any(|other: &Found| other.name == name) {
            return Err(bad(&format!(
                "{FOLDER}: {name}.mod와 {name}.madang이 함께 있습니다. 쓰지 않을 것을 옮기십시오."
            )));
        }
        found.push(Found {
            name: name.to_string(),
            sha256,
            text,
            file: file_name.clone(),
        });
    }
    found.sort_by(|left: &Found, right: &Found| left.name.cmp(&right.name));
    Ok(found)
}

fn text_of(path: &Path) -> Res<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::from(error)),
    }
}

fn parse(text: &str) -> Res<Vec<Approval>> {
    let broken = |_: Error| {
        bad(&format!(
            "{APPROVALS}을 읽을 수 없습니다. 백업에서 되돌리십시오."
        ))
    };
    let json = Json::parse(text).map_err(broken)?;
    if json.int("version").map_err(broken)? != VERSION {
        return Err(bad(&format!("{APPROVALS}: 이 마당이 모르는 형식입니다.")));
    }
    let mut found = Vec::new();
    for one in json.arr("modules").map_err(broken)? {
        let text = |key: &str| one.str(key).map(|text| text.to_string()).map_err(broken);
        let mut permissions = Vec::new();
        for permission in one.arr("permissions").map_err(broken)? {
            permissions.extend(permission.as_str().map(|text| text.to_string()));
        }
        let approval = Approval {
            store: text("store")?,
            maker: text("maker")?,
            name: text("name")?,
            version: text("version")?,
            sha256: text("sha256")?,
            permissions,
            state: text("state")?,
        };
        if ![IN_USE, STOPPED].contains(&approval.state.as_str()) {
            return Err(bad(&format!(
                "{APPROVALS}: {}의 상태를 모릅니다.",
                approval.name
            )));
        }
        found.push(approval);
    }
    Ok(found)
}

/// What is to become of a file, by the name of its module.
#[derive(Debug, Clone)]
pub enum Change {
    /// Writes this text, with permission.
    Install {
        text: String,
        /// Empty if it didn't come from one.
        store: String,
    },
    /// The same for a module that is there. One that is stopped stays so.
    Update(String),
    Stop,
    Start,
    Remove,
}

/// The files as they were before a change.
#[derive(Debug)]
pub struct Undo {
    approvals: Option<String>,
    /// By the name with its ending.
    files: Vec<(String, Option<String>)>,
    /// The copy that the ledger goes back to, if it has changed too.
    ledger: Option<PathBuf>,
    failed: Option<String>,
}

/// Changes the files for the next start. The permission of a new file comes after it, and that of one that goes ends before
/// it: whenever the program is cut off, there is at most a file without permission. The program may be cut off after it and
/// do the same again.
pub fn change(folder: &Path, changes: &[(String, Change)]) -> Res<Undo> {
    let before = text_of(folder.join(APPROVALS).as_path())?;
    let mut undo = Undo {
        approvals: before.clone(),
        files: Vec::new(),
        ledger: None,
        failed: None,
    };
    for (name, _) in changes {
        for file in both(name) {
            let text = text_of(path_of(folder, &file).as_path())?;
            undo.files.push((file, text));
        }
    }
    let done = write(folder, changes, before);
    if done.is_err() {
        undo.restore_files(folder)?;
    }
    done.map(|()| undo)
}

fn write(folder: &Path, changes: &[(String, Change)], before: Option<String>) -> Res<()> {
    let mut now = match &before {
        Some(text) => parse(text)?,
        None => Vec::new(),
    };
    for (name, change) in changes {
        let known = now.iter_mut().find(|approval| approval.name == *name);
        match (change, known) {
            (Change::Install { text, .. } | Change::Update(text), known) => {
                let state = match known.map(|approval| approval.state.as_str()) {
                    Some(STOPPED) if matches!(change, Change::Update(_)) => STOPPED,
                    _ => IN_USE,
                };
                // Nobody has allowed another one yet. Two of them would end the next start.
                let file = file_name(name, text);
                for other in both(name).iter().filter(|other| **other != file) {
                    take_away(path_of(folder, other).as_path())?;
                }
                put(folder, &file, text)?;
                let mut own = Faults::default();
                let package = read(text, &mut own);
                check(own.list)?;
                let sum = to_hex(&sha256(text.as_bytes()));
                now.retain(|approval| approval.name != *name);
                let mut approval = approval(&package, &sum, state);
                if let Change::Install { store, .. } = change
                    && !store.is_empty()
                {
                    approval.store = store.clone();
                }
                now.push(approval);
            }
            (Change::Stop, Some(approval)) => approval.state = STOPPED.to_string(),
            (Change::Start, Some(approval)) => approval.state = IN_USE.to_string(),
            (Change::Stop | Change::Start, None) => {
                return Err(bad(&format!("{name}: 허락한 모듈이 아닙니다.")));
            }
            (Change::Remove, _) => now.retain(|approval| approval.name != *name),
        }
    }
    let approvals = Approvals {
        before,
        now,
        is_new: true,
    };
    approvals.save(folder)?;
    for (name, change) in changes {
        if matches!(change, Change::Remove) {
            for file in both(name) {
                take_away(path_of(folder, &file).as_path())?;
            }
        }
    }
    Ok(())
}

impl Undo {
    pub(crate) fn with_ledger(self, copy: PathBuf) -> Undo {
        Undo {
            ledger: Some(copy),
            ..self
        }
    }

    /// The files are as they were already, but not the ledger.
    pub(crate) fn of_ledger(copy: PathBuf, why: String) -> Undo {
        Undo {
            approvals: None,
            files: Vec::new(),
            ledger: Some(copy),
            failed: Some(why),
        }
    }

    /// Why there is no point in starting before this is restored.
    pub fn has_failed(&self) -> Option<String> {
        self.failed.clone()
    }

    /// Nobody may have the ledger open. It comes last: without their files, the modules in it couldn't start.
    pub fn restore(&self, home: &Home) -> Res<()> {
        let folder = home.folder();
        if self.failed.is_none() {
            self.restore_files(folder)?;
        }
        if let Some(copy) = &self.ledger {
            backup::put_back(home, copy.as_path())?;
        }
        backup::forget(folder)
    }

    fn restore_files(&self, folder: &Path) -> Res<()> {
        for (name, text) in &self.files {
            // Where nothing was changed yet, perhaps nothing can be.
            if let Some(text) = text
                && text_of(path_of(folder, name).as_path())?.as_ref() != Some(text)
            {
                put(folder, name, text)?;
            }
        }
        match &self.approvals {
            Some(text) => replace(folder, APPROVALS, text)?,
            None => take_away(folder.join(APPROVALS).as_path())?,
        }
        for (name, text) in &self.files {
            if text.is_none() {
                take_away(path_of(folder, name).as_path())?;
            }
        }
        Ok(())
    }
}

/// The first line of a file says what it is.
fn file_name(name: &str, text: &str) -> String {
    let ending = if bundle::is_bundle(text) {
        bundle::ENDING
    } else {
        SINGLE
    };
    format!("{name}.{ending}")
}

/// The names that the file of a module can have.
fn both(name: &str) -> [String; 2] {
    [SINGLE, bundle::ENDING].map(|ending| format!("{name}.{ending}"))
}

fn path_of(folder: &Path, file: &str) -> PathBuf {
    folder.join(FOLDER).as_path().join(file)
}

fn put(folder: &Path, file: &str, text: &str) -> Res<()> {
    let files = folder.join(FOLDER);
    fs::create_dir_all(files.as_path())?;
    File::open(folder)?.sync_all()?;
    replace(files.as_path(), file, text)
}

pub(crate) fn take_away(path: &Path) -> Res<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(Error::from(error)),
        _ => {}
    }
    match path.parent() {
        Some(folder) if folder.is_dir() => Ok(File::open(folder)?.sync_all()?),
        _ => Ok(()),
    }
}

impl Approvals {
    /// Before the ledger is opened: with data in it, but no permission, the next start would miss the module.
    pub fn save(&self, folder: &Path) -> Res<()> {
        if !self.is_new {
            return Ok(());
        }
        let mut modules = Vec::new();
        for approval in &self.now {
            let permissions = approval.permissions.iter();
            let permissions = permissions.map(|text| Json::from(text.as_str())).collect();
            modules.push(Json::obj(vec![
                ("store", Json::from(approval.store.as_str())),
                ("maker", Json::from(approval.maker.as_str())),
                ("name", Json::from(approval.name.as_str())),
                ("version", Json::from(approval.version.as_str())),
                ("sha256", Json::from(approval.sha256.as_str())),
                ("permissions", Json::Arr(permissions)),
                ("state", Json::from(approval.state.as_str())),
            ]));
        }
        let all = Json::obj(vec![
            ("version", Json::from(VERSION)),
            ("modules", Json::Arr(modules)),
        ]);
        replace(folder, APPROVALS, &all.to_string())
    }

    /// If the ledger can't be opened with them, it is as if nobody had allowed anything.
    pub fn put_back(&self, folder: &Path) -> Res<()> {
        match &self.before {
            _ if !self.is_new => Ok(()),
            Some(text) => replace(folder, APPROVALS, text),
            None => Ok(fs::remove_file(folder.join(APPROVALS))?),
        }
    }
}

/// There is always a whole file, the old one or the new one.
pub(crate) fn replace(folder: &Path, name: &str, text: &str) -> Res<()> {
    let new = folder.join(format!("{name}.new"));
    // From a start that was cut off, or a link that somebody has put there: what it leads to must stay as it is.
    match fs::remove_file(new.as_path()) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(Error::from(error)),
        _ => {}
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(new.as_path())?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    fs::rename(new.as_path(), folder.join(name))?;
    File::open(folder)?.sync_all()?;
    Ok(())
}

fn bad(text: &str) -> Error {
    Error::Invalid(text.to_string())
}
