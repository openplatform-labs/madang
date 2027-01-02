//! Answers that stay true for a while. Each belongs to one session, so nobody gets what another has asked.

use mbase::Json;
use mbase::platform::{lock, now_millis};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// Bytes of all answers and their questions. Beyond that whoever has been quiet longest loses theirs.
const MOST_BYTES: usize = 64 * 1024 * 1024;
/// A longer question is asked again each time. One about fifty goods has less than half of it.
const LONGEST: usize = 8 * 1024;
/// Answers of one session.
const MOST_EACH: usize = 200;
/// So long the goods may be shown when Madang doesn't answer.
const STALE_MS: i64 = 24 * 3600 * 1000;

#[derive(Clone)]
struct Kept {
    at: i64,
    body: String,
}

#[derive(Default)]
struct Session {
    used: i64,
    answers: BTreeMap<String, Kept>,
}

#[derive(Default)]
struct All {
    bytes: usize,
    sessions: BTreeMap<String, Session>,
}

#[derive(Default)]
pub struct Memory {
    all: Mutex<All>,
}

impl All {
    fn drop_session(&mut self, name: &str) {
        if let Some(session) = self.sessions.remove(name) {
            for (question, kept) in &session.answers {
                self.bytes = self.bytes.saturating_sub(size(question, &kept.body));
            }
        }
    }
}

fn size(question: &str, body: &str) -> usize {
    question.len().saturating_add(body.len())
}

fn oldest<'a, T: Iterator<Item = (&'a String, i64)>>(all: T) -> Option<String> {
    all.min_by_key(|(_, at)| *at).map(|(name, _)| name.clone())
}

impl Memory {
    /// What this session has heard to the same question within `age_ms`.
    pub fn find(&self, session: &str, question: &str, age_ms: i64) -> Option<String> {
        let mut all = lock(&self.all);
        let session = all.sessions.get_mut(session)?;
        let kept = session.answers.get(question)?;
        let now = now_millis();
        let body = (now.saturating_sub(kept.at) <= age_ms).then(|| kept.body.clone())?;
        session.used = now;
        Some(body)
    }

    pub fn old(&self, session: &str, question: &str) -> Option<String> {
        self.find(session, question, STALE_MS)
    }

    pub fn keep(&self, session: &str, question: &str, body: &str) {
        if question.len() > LONGEST {
            return;
        }
        let now = now_millis();
        let mut guard = lock(&self.all);
        let all = &mut *guard;
        let own = all.sessions.entry(session.to_string()).or_default();
        own.used = now;
        let kept = Kept {
            at: now,
            body: body.to_string(),
        };
        all.bytes = all.bytes.saturating_add(size(question, body));
        let old = own.answers.insert(question.to_string(), kept);
        let mut freed = old.as_ref().map_or(0, |it| size(question, &it.body));
        if old.is_none() && own.answers.len() > MOST_EACH {
            let oldest = oldest(own.answers.iter().map(|(name, it)| (name, it.at)));
            if let Some((name, it)) = oldest.and_then(|name| own.answers.remove_entry(&name)) {
                freed = size(&name, &it.body);
            }
        }
        all.bytes = all.bytes.saturating_sub(freed);
        while all.bytes > MOST_BYTES && all.sessions.len() > 1 {
            let quiet = oldest(all.sessions.iter().map(|(name, it)| (name, it.used)));
            let Some(quiet) = quiet else {
                break;
            };
            all.drop_session(&quiet);
        }
    }

    /// Every good that this session has seen and that has `text` in its name or code, for when nobody can look it up.
    pub fn seen(&self, session: &str, text: &str) -> Vec<Json> {
        let bodies: Vec<String> = {
            let all = lock(&self.all);
            let Some(session) = all.sessions.get(session) else {
                return Vec::new();
            };
            let goods = session.answers.iter();
            let goods = goods.filter(|(question, _)| question.starts_with("products "));
            goods.map(|(_, it)| it.body.clone()).collect()
        };
        let text = text.trim().to_lowercase();
        let mut found: BTreeMap<(String, String), Json> = BTreeMap::new();
        for body in bodies {
            let Ok(body) = Json::parse(&body) else {
                continue;
            };
            for row in body.arr("rows").unwrap_or_default() {
                let word = |name: &str| row.str(name).unwrap_or_default().to_string();
                let name = word("name");
                let fits = name.to_lowercase().contains(&text)
                    || word("code").to_lowercase().contains(&text);
                if fits {
                    found.insert((name, word("mark")), row.clone());
                }
            }
        }
        found.into_values().collect()
    }

    /// Bytes that are kept now.
    pub fn bytes(&self) -> usize {
        lock(&self.all).bytes
    }

    /// So that this is asked again.
    pub fn forget_one(&self, session: &str, question: &str) {
        let mut guard = lock(&self.all);
        let all = &mut *guard;
        let own = all.sessions.get_mut(session);
        if let Some(kept) = own.and_then(|own| own.answers.remove(question)) {
            all.bytes = all.bytes.saturating_sub(size(question, &kept.body));
        }
    }

    pub fn forget(&self, session: &str) {
        lock(&self.all).drop_session(session);
    }
}
