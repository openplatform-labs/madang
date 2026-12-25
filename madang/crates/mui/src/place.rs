//! The address of a screen. The browser shows it after `#/` and sends it back to come here again, so everything in it
//! is untrusted.

mod escape;

use crate::a2ui::{Mode, Wire};
use escape::{escape, unescape};
use mbase::{Error, Json, Res};

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Place {
    /// "오늘".
    #[default]
    Home,
    List(ListPlace),
    Form(FormPlace),
    Report(ReportPlace),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ListPlace {
    pub key: String,
    pub query: ListQuery,
}

/// What a user has chosen on a list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ListQuery {
    pub words: String,
    /// `None` until the user has chosen something, so the list uses its own `selected`.
    pub facets: Option<Vec<String>>,
    /// One of `ListView::group_by`, or empty.
    pub group: String,
    /// `date desc`, or empty for the order of the list.
    pub sort: String,
    pub offset: usize,
    /// `None` for the way in which the list opens.
    pub mode: Option<Mode>,
    /// The number of a condition that the server keeps for `Outcome::OpenList` (`Desk::condition`).
    pub kept: String,
    /// The keys of the groups that are open. They aren't in the address.
    pub open: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormPlace {
    pub model: String,
    /// `None` for a new record.
    pub id: Option<i64>,
    /// The list that it was opened from. It decides the crumb and the defaults of a new record. Empty if unknown.
    pub list: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReportPlace {
    pub key: String,
    /// The answers as text, by the name of the param: `2026-12-24`, an option, an id, several ids with commas.
    pub params: Vec<(String, String)>,
}

impl Place {
    pub fn list(key: &str) -> Place {
        Place::List(ListPlace {
            key: key.to_string(),
            query: ListQuery::default(),
        })
    }

    pub fn list_with(key: &str, facets: &[String]) -> Place {
        Place::List(ListPlace {
            key: key.to_string(),
            query: ListQuery {
                facets: Some(facets.to_vec()),
                ..ListQuery::default()
            },
        })
    }

    pub fn form(model: &str, id: Option<i64>) -> Place {
        Place::Form(FormPlace {
            model: model.to_string(),
            id,
            list: String::new(),
        })
    }

    pub fn report(key: &str) -> Place {
        Place::Report(ReportPlace {
            key: key.to_string(),
            params: Vec::new(),
        })
    }

    pub fn location(&self) -> String {
        match self {
            Place::Home => "home".to_string(),
            Place::List(list) => with_query(format!("list/{}", escape(&list.key)), list.pairs()),
            Place::Form(form) => {
                let id = form.id.map_or("new".to_string(), |id| id.to_string());
                let mut pairs = Vec::new();
                add(&mut pairs, "from", &form.list);
                with_query(format!("form/{}/{id}", escape(&form.model)), pairs)
            }
            Place::Report(report) => {
                let path = format!("report/{}", escape(&report.key));
                with_query(path, report.params.clone())
            }
        }
    }

    /// Whether the screen exists and the user may see it shows later.
    pub fn parse(location: &str) -> Res<Place> {
        let (path, query) = location.split_once('?').unwrap_or((location, ""));
        let mut steps = Vec::new();
        for step in path.split('/') {
            steps.push(unescape(step).ok_or_else(unknown)?);
        }
        let pairs = read_pairs(query)?;
        let steps: Vec<&str> = steps.iter().map(|step| step.as_str()).collect();
        match steps.as_slice() {
            [""] | ["home"] => Ok(Place::Home),
            ["list", key] => Ok(Place::List(ListPlace {
                key: key.to_string(),
                query: ListQuery::read(&pairs)?,
            })),
            ["form", model, id] => Ok(Place::Form(FormPlace {
                model: model.to_string(),
                id: match *id {
                    "new" => None,
                    id => Some(record_id(id)?),
                },
                list: value(&pairs, "from"),
            })),
            ["report", key] => Ok(Place::Report(ReportPlace {
                key: key.to_string(),
                params: pairs,
            })),
            _ => Err(unknown()),
        }
    }
}

impl Wire for Place {
    fn json(&self) -> Json {
        Json::from(self.location())
    }
}

impl ListPlace {
    fn pairs(&self) -> Vec<(String, String)> {
        let query = &self.query;
        let mut pairs = Vec::new();
        add(&mut pairs, "q", &query.words);
        if let Some(facets) = &query.facets {
            pairs.push(("facets".to_string(), facets.join(",")));
        }
        add(&mut pairs, "group", &query.group);
        add(&mut pairs, "sort", &query.sort.replace(' ', "."));
        if query.offset > 0 {
            add(&mut pairs, "offset", &query.offset.to_string());
        }
        if let Some(mode) = query.mode {
            add(&mut pairs, "view", mode.as_str());
        }
        add(&mut pairs, "kept", &query.kept);
        pairs
    }
}

impl ListQuery {
    fn read(pairs: &[(String, String)]) -> Res<ListQuery> {
        let chosen = pairs.iter().find(|(name, _)| name == "facets");
        let sort = value(pairs, "sort");
        let offset = value(pairs, "offset");
        let mode = value(pairs, "view");
        Ok(ListQuery {
            words: value(pairs, "q"),
            facets: chosen.map(|(_, ids)| split_ids(ids)),
            group: value(pairs, "group"),
            sort: match sort.rsplit_once('.') {
                Some((path, way @ ("asc" | "desc"))) => format!("{path} {way}"),
                _ => sort,
            },
            offset: if offset.is_empty() {
                0
            } else {
                offset.parse().map_err(|_| unknown())?
            },
            mode: if mode.is_empty() {
                None
            } else {
                Some(Mode::parse(&mode).ok_or_else(unknown)?)
            },
            kept: value(pairs, "kept"),
            open: Vec::new(),
        })
    }
}

impl ReportPlace {
    pub fn param(&self, name: &str) -> &str {
        let found = self.params.iter().find(|(known, _)| known == name);
        found.map_or("", |(_, value)| value.as_str())
    }

    /// Puts these answers in the place of older ones.
    pub fn put(&mut self, answers: &[(String, String)]) {
        self.params
            .retain(|(known, _)| !answers.iter().any(|(name, _)| name == known));
        self.params.extend(answers.iter().cloned());
    }
}

/// The id of a record as the browser writes it.
pub fn record_id(text: &str) -> Res<i64> {
    match text.parse::<i64>() {
        Ok(id) if id > 0 => Ok(id),
        _ => Err(unknown()),
    }
}

fn split_ids(text: &str) -> Vec<String> {
    text.split(',')
        .filter(|id| !id.is_empty())
        .map(|id| id.to_string())
        .collect()
}

fn add(pairs: &mut Vec<(String, String)>, name: &str, value: &str) {
    if !value.is_empty() {
        pairs.push((name.to_string(), value.to_string()));
    }
}

fn value(pairs: &[(String, String)], name: &str) -> String {
    let found = pairs.iter().find(|(known, _)| known == name);
    found.map(|(_, value)| value.clone()).unwrap_or_default()
}

/// The part of an address behind the `?`.
pub fn write_pairs(pairs: &[(String, String)]) -> String {
    let parts: Vec<String> = pairs
        .iter()
        .map(|(name, value)| format!("{}={}", escape(name), escape(value)))
        .collect();
    parts.join("&")
}

pub fn read_pairs(query: &str) -> Res<Vec<(String, String)>> {
    let mut pairs = Vec::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').ok_or_else(unknown)?;
        let name = unescape(name).ok_or_else(unknown)?;
        pairs.push((name, unescape(value).ok_or_else(unknown)?));
    }
    Ok(pairs)
}

fn with_query(path: String, pairs: Vec<(String, String)>) -> String {
    if pairs.is_empty() {
        return path;
    }
    format!("{path}?{}", write_pairs(&pairs))
}

fn unknown() -> Error {
    Error::NotFound("찾는 화면이 없습니다.".to_string())
}
