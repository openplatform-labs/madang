//! What a synchronization would do. Nothing here knows the database: it compares what the directory sent with what the
//! office knows, so that every rule can be tested with a few lines of made up people.

mod access;
mod bosses;
mod known;
mod new;
mod safety;

use std::collections::{BTreeMap, BTreeSet};

/// The values of fields by name. One that isn't there was not read, and an empty one is empty in the directory too.
pub type Texts = BTreeMap<String, String>;

/// The plain fields of an employee that the directory may fill.
pub const TEXTS: [(&str, &str); 5] = [
    ("name", "이름"),
    ("code", "사번"),
    ("title", "직책"),
    ("email", "회사 이메일"),
    ("phone", "회사 전화"),
];

/// Those that the account has as well.
pub(super) const ON_ACCOUNT: [&str; 3] = ["name", "email", "phone"];

/// So many times in a row somebody has to be missing before they count as gone. Once may be a move to another unit.
const GONE: i64 = 2;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Received {
    /// By the id in the directory that never changes.
    pub people: BTreeMap<String, Person>,
    /// The members of each group, also through other groups.
    pub groups: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Person {
    pub login: String,
    pub is_active: bool,
    pub texts: Texts,
    pub department: Option<String>,
    pub company: Option<String>,
    /// The id of the boss in the directory.
    pub boss: Option<String>,
}

/// What the office knows before.
#[derive(Debug, Clone, Default)]
pub struct Office {
    pub is_first: bool,
    /// Of those for whom the directory names none.
    pub company: i64,
    pub companies: BTreeMap<String, i64>,
    /// Who is in this group of the directory gets an account.
    pub account_group: String,
    pub rights: Vec<Right>,
    pub least: usize,
    pub percent: usize,
    pub known: BTreeMap<String, Known>,
    pub employees: BTreeMap<i64, Employee>,
    pub accounts: BTreeMap<i64, Account>,
    /// Whether a department is in use, by company and name.
    pub departments: BTreeMap<(i64, String), bool>,
    /// Accounts that are for emergencies or for the program. They never belong to somebody in the directory.
    pub reserved: BTreeSet<i64>,
}

/// A group of the directory that gives a group here.
#[derive(Debug, Clone, Default)]
pub struct Right {
    pub key: String,
    pub name: String,
    pub group: i64,
    pub group_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct Known {
    pub employee: i64,
    pub missed: i64,
    pub seal: Texts,
}

#[derive(Debug, Clone, Default)]
pub struct Employee {
    pub texts: Texts,
    pub company: i64,
    pub department: String,
    pub is_department_used: bool,
    pub boss: Option<i64>,
    pub works: bool,
    /// The first day is still to come.
    pub is_early: bool,
    pub account: Option<i64>,
    /// The person in this or another directory.
    pub key: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Account {
    pub login: String,
    pub texts: Texts,
    pub is_active: bool,
    pub has_password: bool,
    pub is_admin: bool,
    /// Only what a synchronization has closed, a synchronization opens again.
    pub is_closed_by_sync: bool,
    pub companies: Vec<i64>,
    pub groups: BTreeSet<i64>,
    /// The groups that came from the directory. The others are none of its business.
    pub given: BTreeSet<i64>,
    /// Employee and company, of all who work here with this account.
    pub jobs: Vec<(i64, i64)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Act {
    #[default]
    Same,
    New,
    Change,
    Leave,
    Back,
    /// Nothing is done, since somebody has to decide.
    Hold,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AccountStep {
    #[default]
    Keep,
    Create,
    Open,
    /// The password goes too if the person leaves.
    Close {
        leaves: bool,
    },
    /// It was closed before the person left, and loses the password now.
    Wipe,
    /// It stays for a job in the company `next`, but loses the one that the person leaves.
    Narrow {
        next: i64,
    },
    /// It gets that company again.
    Widen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Boss {
    Nobody,
    Employee(i64),
    /// Somebody that this plan makes.
    New(String),
}

/// Whom a new person may be. An administrator has to say so.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidate {
    pub employee: Option<i64>,
    pub account: Option<i64>,
}

/// What happens to one person.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Step {
    pub key: String,
    pub name: String,
    /// As the directory has it.
    pub login: String,
    pub act: Act,
    pub company: i64,
    pub employee: Option<i64>,
    pub account: Option<i64>,
    pub texts: Texts,
    /// Empty to take the person out of any.
    pub department: Option<String>,
    pub boss: Option<Boss>,
    pub works: Option<bool>,
    pub missed: Option<i64>,
    pub access: AccountStep,
    /// The fields of the account to write, `login` among them.
    pub account_texts: Texts,
    pub give: BTreeSet<i64>,
    pub take: BTreeSet<i64>,
    /// The values that come from the directory from now on. Nobody may change them here.
    pub seal: Texts,
    pub is_sealed_anew: bool,
    /// For people, what changes.
    pub words: Vec<String>,
    /// Those of them about the account. Only they stand in its history, since not everybody who reads that may know the
    /// rest.
    pub account_words: Vec<String>,
    /// What could not be done, and why.
    pub reasons: Vec<String>,
    pub candidate: Candidate,
}

impl Step {
    pub fn has_effect(&self) -> bool {
        !self.texts.is_empty()
            || self.department.is_some()
            || self.boss.is_some()
            || self.works.is_some()
            || self.access != AccountStep::Keep
            || !self.account_texts.is_empty()
            || !self.give.is_empty()
            || !self.take.is_empty()
    }

    /// Whether anything at all is to be written, also what nobody needs to hear about.
    pub fn is_idle(&self) -> bool {
        !self.has_effect() && !self.is_sealed_anew && self.missed.is_none()
    }

    fn loses(&self) -> bool {
        self.works == Some(false)
            || matches!(
                self.access,
                AccountStep::Close { .. } | AccountStep::Narrow { .. }
            )
            || !self.take.is_empty()
    }

    fn tell_account(&mut self, words: String) {
        self.words.push(words.clone());
        self.account_words.push(words);
    }

    fn hold(&mut self, reason: String) {
        self.reasons.push(reason);
    }

    /// Notes a value of the directory, and that it is to be written if it is another one than now.
    fn text(&mut self, name: &str, label: &str, now: &str, value: &str) {
        self.seal.insert(name.to_string(), value.to_string());
        if now != value {
            self.texts.insert(name.to_string(), value.to_string());
            self.words.push(change(label, now, value));
        }
    }
}

/// Why a plan isn't carried out by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    pub reason: String,
    /// Whether an administrator may say that it is right all the same.
    pub may_approve: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    /// Of those only for whom there is something to do or to say.
    pub steps: Vec<Step>,
    pub stops: Vec<Stop>,
}

impl Plan {
    pub fn may_approve(&self) -> bool {
        self.stops.iter().all(|stop| stop.may_approve)
    }

    pub fn has_effect(&self) -> bool {
        self.steps.iter().any(Step::has_effect)
    }

    pub fn count(&self, act: Act) -> usize {
        self.steps.iter().filter(|step| step.act == act).count()
    }

    pub fn held(&self) -> usize {
        let steps = self.steps.iter();
        steps.filter(|step| !step.reasons.is_empty()).count()
    }
}

/// To find somebody without looking at all.
struct Index {
    /// How often the directory has a login, and an employee number in a company. Two with the same are both held.
    logins: BTreeMap<String, usize>,
    codes: BTreeMap<(i64, String), usize>,
    account_of: BTreeMap<String, i64>,
    /// By company and number.
    employee_of: BTreeMap<(i64, String), i64>,
    /// All who have an account, also in other companies.
    holders: BTreeMap<i64, Vec<i64>>,
}

pub fn plan(office: &Office, received: &Received) -> Plan {
    let index = index_of(office, received);
    let mut steps: BTreeMap<String, Step> = BTreeMap::new();
    for (key, known) in &office.known {
        if let Some(step) = known::step(office, received, &index, key, known) {
            steps.insert(key.clone(), step);
        }
    }
    for (key, person) in &received.people {
        if !office.known.contains_key(key) && person.is_active {
            steps.insert(
                key.clone(),
                new::step(office, received, &index, key, person),
            );
        }
    }
    bosses::find(office, received, &mut steps);
    let steps: Vec<Step> = steps
        .into_values()
        .map(|mut step| {
            finish(office, &mut step);
            step
        })
        .filter(|step| !step.is_idle() || !step.reasons.is_empty())
        .collect();
    let stops = safety::stops(office, received, &steps);
    Plan { steps, stops }
}

/// The act and the seal follow from all that was found.
fn finish(office: &Office, step: &mut Step) {
    if step.act == Act::Hold {
        return;
    }
    let known = office.known.get(&step.key);
    step.is_sealed_anew = known.is_none_or(|known| known.seal != step.seal);
    step.act = match step.works {
        _ if known.is_none() => Act::New,
        Some(true) => Act::Back,
        Some(false) => Act::Leave,
        None if step.has_effect() => Act::Change,
        None if !step.reasons.is_empty() => Act::Hold,
        None => Act::Same,
    };
}

fn index_of(office: &Office, received: &Received) -> Index {
    let mut index = Index {
        logins: BTreeMap::new(),
        codes: BTreeMap::new(),
        account_of: BTreeMap::new(),
        employee_of: BTreeMap::new(),
        holders: BTreeMap::new(),
    };
    for (id, account) in &office.accounts {
        index.account_of.insert(account.login.clone(), *id);
    }
    for (id, employee) in &office.employees {
        if let Some(code) = employee.texts.get("code").filter(|code| !code.is_empty()) {
            let place = (employee.company, code.clone());
            index.employee_of.insert(place, *id);
        }
        if let Some(account) = employee.account {
            index.holders.entry(account).or_default().push(*id);
        }
    }
    for (key, person) in &received.people {
        if !person.is_active {
            continue;
        }
        if wants_account(office, received, key) {
            add(&mut index.logins, person.login.clone());
        }
        let known = office.known.get(key);
        let employee = known.and_then(|known| office.employees.get(&known.employee));
        let company = match employee {
            Some(employee) => Some(employee.company),
            None => company_of(office, person),
        };
        let code = person.texts.get("code").filter(|code| !code.is_empty());
        if let (Some(company), Some(code)) = (company, code) {
            add(&mut index.codes, (company, code.clone()));
        }
    }
    index
}

fn add<K: Ord>(counts: &mut BTreeMap<K, usize>, key: K) {
    let count = counts.entry(key).or_insert(0);
    *count = count.saturating_add(1);
}

impl Index {
    fn is_shared_login(&self, login: &str) -> bool {
        self.logins.get(login).is_some_and(|count| *count > 1)
    }

    fn is_shared_code(&self, company: i64, code: &str) -> bool {
        let count = self.codes.get(&(company, code.to_string()));
        count.is_some_and(|count| *count > 1)
    }
}

fn wants_account(office: &Office, received: &Received, key: &str) -> bool {
    let members = received.groups.get(&office.account_group);
    members.is_some_and(|members| members.contains(key))
}

/// Nothing if the directory names a company that isn't here.
fn company_of(office: &Office, person: &Person) -> Option<i64> {
    match person.company.as_deref() {
        None | Some("") => Some(office.company),
        Some(name) => office.companies.get(name).copied(),
    }
}

fn change(label: &str, old: &str, new: &str) -> String {
    let shown = |text: &str| {
        if text.is_empty() {
            "(비어 있음)".to_string()
        } else {
            text.to_string()
        }
    };
    format!("{label}: {} → {}", shown(old), shown(new))
}
