//! Looks at everything that somebody can ask the program for: every address, picker and command that the declarations of
//! the screens allow, also those that no screen of theirs offers.

use mbase::{Error, Json, Res};
use mkernel::*;
use mprogram::standard;
use mui::testing::Browser;
use mui::{Param, ParamKind, Views, declare};

/// What was asked for, and all that came back.
pub type Seen = Vec<(String, String)>;

/// So many of the latest records of a model are opened, and as many of the first.
const FORMS: i64 = 12;

pub struct Crawler<'a> {
    browser: Browser<'a>,
    seen: Seen,
    /// What somebody would look for who has heard of the secret.
    words: Vec<String>,
    /// So many of what an input suggests are tried.
    offers: i64,
}

/// The screens of both channels as if they were one: at either of them somebody may ask for those of the other.
fn declared() -> Res<(Registry, Views)> {
    let (registry, channels) = declare(standard::MODULES)?;
    let (mut all, admin) = (channels.office, channels.admin);
    for list in admin.lists {
        if all.list(&list.key).is_err() {
            all.lists.push(list);
        }
    }
    for (model, form) in admin.forms {
        all.forms.entry(model).or_insert(form);
    }
    for (name, dialog) in admin.dialogs {
        all.dialogs.entry(name).or_insert(dialog);
    }
    all.reports.extend(admin.reports);
    all.queues.extend(admin.queues);
    Ok((registry, all))
}

impl<'a> Crawler<'a> {
    pub fn new(browser: Browser<'a>, words: &[&str]) -> Crawler<'a> {
        Crawler {
            browser,
            seen: Seen::new(),
            words: words.iter().map(|word| word.to_string()).collect(),
            offers: 0,
        }
    }

    pub fn finish(self) -> Seen {
        self.seen
    }

    fn visit(&mut self, location: String) -> Res<()> {
        let told = self.browser.visit(&location)?;
        self.note(location, told)
    }

    fn note(&mut self, what: String, told: Vec<Json>) -> Res<()> {
        let told: Vec<String> = told.iter().map(|json| json.to_string()).collect();
        let mut told = told.join("\n");
        if told.contains("내부 오류") {
            return Err(Error::Bug(format!("{what} is told of a bug")));
        }
        // Every form that is being filled in has a random name, and a seal over it.
        let form = self.browser.data("main", "/form");
        if let (Ok(state), Ok(seal)) = (form.str("state"), form.str("seal")) {
            told = told.replace(seal, "-");
            if let Ok(name) = Json::parse(state)?.str("name") {
                told = told.replace(name, "-");
            }
        }
        self.seen.push((what, told));
        Ok(())
    }

    fn ask(&mut self, function: &str, source: &str, query: &str) -> Res<()> {
        let args = Json::obj(vec![
            ("source", Json::from(source)),
            ("row", Json::from("")),
            ("query", Json::from(query)),
            ("limit", Json::from(50i64)),
        ]);
        let hits = self.browser.call(function, args);
        self.seen
            .push((format!("{function} {source} {query}"), format!("{hits:?}")));
        Ok(())
    }

    /// Nothing here changes anything.
    pub fn look(&mut self, last: &dyn Fn(&str) -> Res<i64>) -> Res<()> {
        self.visit("home".to_string())?;
        self.lists()?;
        self.reports()?;
        self.forms(last)?;
        self.pickers()
    }

    fn lists(&mut self) -> Res<()> {
        let (registry, views) = declared()?;
        for list in &views.lists {
            let base = format!("list/{}?facets=", list.key);
            self.visit(format!("list/{}", list.key))?;
            for mode in list.modes() {
                self.visit(format!("{base}&view={}", mode.as_str()))?;
            }
            for facet in &list.facets {
                self.visit(format!("{base}{}&view=table", facet.id))?;
            }
            for group in &list.group_by {
                self.visit(format!("{base}&view=table&group={group}"))?;
                self.visit(format!("{base}&view=chart&group={group}"))?;
            }
            for word in self.words.clone() {
                self.visit(format!("{base}&view=table&q={word}"))?;
            }
            // Also by what is no column of the list: the order alone would tell which is more.
            for field in registry.fields(&list.model)? {
                self.visit(format!("{base}&view=table&sort={}.desc", field.name))?;
            }
        }
        Ok(())
    }

    fn reports(&mut self) -> Res<()> {
        let (_, views) = declared()?;
        for report in &views.reports {
            self.visit(format!("report/{}", report.key))?;
            for param in &report.params {
                let answers: Vec<String> = match &param.kind {
                    ParamKind::Choice(options) => {
                        options.iter().map(|(key, _)| key.clone()).collect()
                    }
                    ParamKind::Check => vec!["true".to_string(), "false".to_string()],
                    ParamKind::Record { .. } => (1..12i64).map(|id| id.to_string()).collect(),
                    ParamKind::Text => self.words.clone(),
                    _ => Vec::new(),
                };
                for answer in answers {
                    self.visit(format!("report/{}?{}={answer}", report.key, param.name))?;
                }
            }
        }
        Ok(())
    }

    fn forms(&mut self, last: &dyn Fn(&str) -> Res<i64>) -> Res<()> {
        let (registry, _) = declared()?;
        for model in registry.models() {
            let last = last(&model.name)?;
            for id in 1..=last {
                if id <= FORMS || id > last.saturating_sub(FORMS) {
                    self.visit(format!("form/{}/{id}", model.name))?;
                }
            }
        }
        Ok(())
    }

    fn pickers(&mut self) -> Res<()> {
        let (registry, views) = declared()?;
        let mut sources = Vec::new();
        for model in registry.models() {
            for field in registry.fields(&model.name)? {
                match &field.kind {
                    Kind::One { .. } | Kind::Links { .. } => {
                        sources.push(format!("{}/{}", model.name, field.name));
                    }
                    Kind::Many { to, .. } if views.forms.contains_key(&model.name) => {
                        for column in registry.fields(to)? {
                            if matches!(column.kind, Kind::One { .. } | Kind::Links { .. }) {
                                let line = format!("{}/{}", field.name, column.name);
                                sources.push(format!("{}/{line}", model.name));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for (name, dialog) in &views.dialogs {
            params(&format!("dialog:{name}"), &dialog.params, &mut sources);
        }
        for report in &views.reports {
            params(
                &format!("report:{}", report.key),
                &report.params,
                &mut sources,
            );
        }
        let mut words = self.words.clone();
        words.push(String::new());
        for word in words {
            for source in &sources {
                self.ask("recordSearch", source, &word)?;
            }
            self.ask("commandSearch", "", &word)?;
        }
        for word in ["송장", "S26", "PO26", "S2", "BK", "수금", "미수금", "주문"] {
            self.ask("commandSearch", "", word)?;
        }
        Ok(())
    }

    /// Presses every button on the latest records of every model, whether it is shown or not. This changes things.
    pub fn press(&mut self, last: &dyn Fn(&str) -> Res<i64>) -> Res<()> {
        let (registry, views) = declared()?;
        for model in registry.models() {
            let last = last(&model.name)?;
            let ids = last.saturating_sub(5).max(1)..=last;
            for action in &model.actions {
                for id in ids.clone() {
                    let place = format!("form/{}/{id}", model.name);
                    self.act("record.action", &place, &action.name, id)?;
                }
            }
            for action in ["@copy", "@archive", "@delete"] {
                let place = format!("form/{}/{last}", model.name);
                self.act("record.action", &place, action, last)?;
            }
            for list in views.lists.iter().filter(|list| list.model == model.name) {
                let place = format!("list/{}", list.key);
                for action in &model.actions {
                    self.act("record.action", &place, &action.name, last)?;
                }
            }
        }
        for queue in &views.queues {
            let list = views.list(&queue.list)?;
            let last = last(&list.model)?;
            for action in &queue.actions {
                for id in last.saturating_sub(5).max(1)..=last {
                    let context = Json::obj(vec![
                        ("here", Json::from("home")),
                        ("action", Json::from(action.as_str())),
                        ("queue", Json::from(queue.id.as_str())),
                        ("id", Json::from(id.to_string())),
                        ("value", Json::from("yes")),
                    ]);
                    let told = self.browser.act("record.action", context)?;
                    self.note(format!("queue {} {action} {id}", queue.id), told)?;
                }
            }
        }
        Ok(())
    }

    /// Fills in every form, a new one and those of so many of the latest records, with so much of what the inputs offer.
    /// What the program computes and warns of on the way comes back with every change.
    pub fn write(&mut self, last: &dyn Fn(&str) -> Res<i64>, latest: i64, offers: i64) -> Res<()> {
        self.offers = offers;
        let (_, views) = declared()?;
        for model in views.forms.keys() {
            let last = last(model)?;
            let mut places = vec![format!("form/{model}/new")];
            for id in last.saturating_sub(latest).max(0)..last {
                places.push(format!("form/{model}/{}", id.saturating_add(1)));
            }
            for place in places {
                self.visit(place.clone())?;
                self.event("form.edit", &place, &[])?;
                let draft = self.browser.data("main", "/draft");
                for (name, value) in draft.as_obj().unwrap_or(&[]) {
                    self.fill(model, &place, name, value)?;
                }
                self.event("form.save", &place, &[])?;
                self.event("form.discard", &place, &[])?;
            }
        }
        Ok(())
    }

    fn fill(&mut self, model: &str, place: &str, name: &str, value: &Json) -> Res<()> {
        let path = format!("/draft/{name}");
        let offered = self.offered(&format!("{model}/{name}"));
        let is_list = value.as_arr().is_some();
        let has_lines = self
            .browser
            .component("main", name)
            .is_some_and(|it| it.get("newLine").is_some());
        let mut tries: Vec<Json> = Vec::new();
        if has_lines {
            return self.add_lines(model, place, name);
        } else if !offered.is_empty() {
            let one = |hit: Json| if is_list { Json::Arr(vec![hit]) } else { hit };
            tries.extend(offered.into_iter().map(one));
            let nothing = if is_list {
                Json::Arr(Vec::new())
            } else {
                Json::Null
            };
            let again = tries.first().cloned();
            tries.push(nothing);
            tries.extend(again);
        } else if let Some(is_set) = value.as_bool() {
            tries.push(Json::from(!is_set));
        } else if value.as_str().is_some() {
            tries.push(Json::from("7654321"));
        }
        for tried in tries {
            self.browser.put("main", &path, tried);
            self.event("form.change", place, &[("field", name)])?;
        }
        Ok(())
    }

    /// A line for the first record that each of its cells can lead to.
    fn add_lines(&mut self, model: &str, place: &str, table: &str) -> Res<()> {
        let path = format!("/draft/{table}");
        let blank = self.browser.component("main", table);
        let blank = blank.and_then(|it| it.get("newLine")).cloned();
        let blank = blank.unwrap_or(Json::Null);
        for (cell, _) in blank.as_obj().unwrap_or(&[]) {
            let offered = self.offered(&format!("{model}/{table}/{cell}"));
            if let Some(hit) = offered.into_iter().next() {
                let rows = self.browser.data("main", &path);
                let mut rows = rows.as_arr().unwrap_or(&[]).to_vec();
                let id = format!("new_{}", rows.len());
                let cells = blank.as_obj().unwrap_or(&[]).iter();
                let cells = cells.map(|(name, value)| {
                    let own = if name == cell { &hit } else { value };
                    (name.clone(), own.clone())
                });
                rows.push(Json::obj(vec![
                    ("id", Json::from(id.as_str())),
                    ("kind", Json::from("item")),
                    ("cells", Json::Obj(cells.collect())),
                ]));
                self.browser.put("main", &path, Json::Arr(rows));
                let row = [("lines", table), ("row", id.as_str())];
                self.event(
                    "form.change",
                    place,
                    &[row[0], row[1], ("field", ""), ("op", "add")],
                )?;
                self.event(
                    "form.change",
                    place,
                    &[row[0], row[1], ("field", cell), ("op", "set")],
                )?;
            }
        }
        Ok(())
    }

    /// The first records that an input suggests.
    fn offered(&mut self, source: &str) -> Vec<Json> {
        let args = Json::obj(vec![
            ("source", Json::from(source)),
            ("row", Json::from("")),
            ("query", Json::from("")),
            ("limit", Json::from(self.offers)),
        ]);
        let hits = self.browser.call("recordSearch", args);
        hits.ok()
            .and_then(|hits| hits.as_arr().map(|hits| hits.to_vec()))
            .unwrap_or_default()
    }

    fn event(&mut self, name: &str, here: &str, more: &[(&str, &str)]) -> Res<()> {
        let mut context = vec![("here", Json::from(here))];
        context.extend(more.iter().map(|(name, value)| (*name, Json::from(*value))));
        let told = self.browser.act(name, Json::obj(context))?;
        let place = self.seen.len();
        self.note(format!("{place}: {name} {here} {more:?}"), told)
    }

    fn act(&mut self, name: &str, here: &str, action: &str, id: i64) -> Res<()> {
        let selection = Json::Arr(vec![Json::from(id.to_string())]);
        let context = Json::obj(vec![
            ("here", Json::from(here)),
            ("action", Json::from(action)),
            ("value", Json::from("yes")),
            ("list", Json::obj(vec![("selection", selection)])),
        ]);
        let told = self.browser.act(name, context)?;
        self.note(format!("{here} {action} {id}"), told)
    }
}

fn params(place: &str, params: &[Param], sources: &mut Vec<String>) {
    for param in params {
        match &param.kind {
            ParamKind::Record { .. } | ParamKind::Records { .. } => {
                sources.push(format!("{place}/{}", param.name));
            }
            ParamKind::Table(columns) => {
                self::params(&format!("{place}/{}", param.name), columns, sources);
            }
            _ => {}
        }
    }
}
