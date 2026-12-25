use crate::a2ui::assign;
use crate::app::App;
use crate::place::Place;
use mbase::{Error, Json, Res};
use mhttp::{Method, Request};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
struct Shown {
    components: Vec<Json>,
    data: Json,
    sends_data: bool,
}

/// Keeps the surfaces of one user as a browser does, and refuses what a browser would refuse. It draws nothing, and it
/// doesn't check the messages against the catalog: `tests/validate.mjs` does that with `Browser::session`.
pub struct Browser<'a> {
    app: &'a App,
    cookie: String,
    surfaces: BTreeMap<String, Shown>,
    responses: Vec<String>,
    requests: usize,
    /// The status of the last response.
    pub status: u16,
}

impl<'a> Browser<'a> {
    /// Opens the application without a login.
    pub fn new(app: &'a App) -> Browser<'a> {
        Browser {
            app,
            cookie: String::new(),
            surfaces: BTreeMap::new(),
            responses: Vec::new(),
            requests: 0,
            status: 0,
        }
    }

    /// Opens the application as this user, without a password.
    pub fn of(app: &'a App, user: i64) -> Res<Browser<'a>> {
        let mut browser = Browser::new(app);
        browser.cookie = app.open_session(user)?;
        browser.start()?;
        Ok(browser)
    }

    pub fn start(&mut self) -> Res<Vec<Json>> {
        self.post(Vec::new())
    }

    pub fn go(&mut self, place: &Place) -> Res<Vec<Json>> {
        self.visit(&place.location())
    }

    /// Goes to an address, as the host does for a link.
    pub fn visit(&mut self, location: &str) -> Res<Vec<Json>> {
        let context = Json::obj(vec![("location", Json::from(location))]);
        self.act("nav.open", context)
    }

    /// Uses a component: sends its event `on` (`action`, `onOpen`, `onChange` ..) with what is bound in its context, and
    /// with the keys that the component adds itself.
    pub fn press(
        &mut self,
        surface: &str,
        component: &str,
        on: &str,
        adds: &[(&str, &str)],
    ) -> Res<Vec<Json>> {
        let found = self
            .component(surface, component)
            .and_then(|it| it.path(&format!("/{on}/event")))
            .cloned();
        let event = found.ok_or_else(|| {
            Error::Bug(format!(
                "{surface}에 {on}이(가) 있는 {component}이(가) 없습니다."
            ))
        })?;
        let mut context = Vec::new();
        if let Some(fields) = event.get("context").and_then(|it| it.as_obj()) {
            for (name, value) in fields {
                context.push((name.clone(), self.resolve(surface, value)));
            }
        }
        for (name, value) in adds {
            context.push((name.to_string(), Json::from(*value)));
        }
        let name = event.str("name")?.to_string();
        self.act(&name, Json::Obj(context))
    }

    /// Sends an event with any context, also one that no component would send.
    pub fn act(&mut self, name: &str, context: Json) -> Res<Vec<Json>> {
        let action = Json::obj(vec![
            ("name", Json::from(name)),
            ("surfaceId", Json::from("main")),
            ("sourceComponentId", Json::from("root")),
            ("timestamp", Json::from("2026-12-24T00:00:00Z")),
            ("context", context),
        ]);
        self.post(vec![Json::obj(vec![
            ("version", Json::from("1.0")),
            ("action", action),
        ])])
    }

    /// Asks `commandSearch` or `recordSearch` and gives the hits.
    pub fn call(&mut self, function: &str, args: Json) -> Res<Json> {
        let call = Json::obj(vec![("@call", Json::from(function)), ("args", args)]);
        let call = Json::obj(vec![
            ("surfaceId", Json::from("main")),
            ("functionCallId", Json::from("call")),
            ("callFunction", call),
        ]);
        let messages = self.post(vec![Json::obj(vec![
            ("version", Json::from("1.0")),
            ("callAgentFunction", call),
        ])])?;
        let answer = messages
            .iter()
            .find_map(|message| message.get("agentFunctionResponse"))
            .ok_or_else(|| Error::Bug("답이 없습니다.".to_string()))?;
        if let Some(error) = answer.path("/error/message").and_then(|it| it.as_str()) {
            return Err(Error::Invalid(error.to_string()));
        }
        Ok(answer.get("value").cloned().unwrap_or(Json::Null))
    }

    /// Types something into the data model, as a bound input does.
    pub fn put(&mut self, surface: &str, path: &str, value: Json) {
        if let Some(shown) = self.surfaces.get_mut(surface) {
            assign(&mut shown.data, path, value);
        }
    }

    /// What is in the data model. `Null` if there is nothing.
    pub fn data(&self, surface: &str, path: &str) -> Json {
        let shown = self.surfaces.get(surface);
        let found = shown.and_then(|shown| shown.data.path(path));
        found.cloned().unwrap_or(Json::Null)
    }

    pub fn has(&self, surface: &str) -> bool {
        self.surfaces.contains_key(surface)
    }

    pub fn component(&self, surface: &str, id: &str) -> Option<&Json> {
        let shown = self.surfaces.get(surface)?;
        let is_it = |component: &&Json| component.str("id").is_ok_and(|known| known == id);
        shown.components.iter().find(is_it)
    }

    /// All components of a surface, for a test that tries whatever is there.
    pub fn components(&self, surface: &str) -> &[Json] {
        match self.surfaces.get(surface) {
            Some(shown) => &shown.components,
            None => &[],
        }
    }

    /// The short message of the shell.
    pub fn notice(&self) -> String {
        let text = self.data("shell", "/notice/text");
        text.as_str().unwrap_or("").to_string()
    }

    /// The address that the browser shows.
    pub fn location(&self) -> String {
        let text = self.data("shell", "/location");
        text.as_str().unwrap_or("").to_string()
    }

    /// All responses so far, one on each line, as `web/tools/check-messages.mjs` reads them.
    pub fn session(&self) -> String {
        self.responses.join("\n")
    }

    /// Writes `session` to `<folder>/a2ui/<name>.jsonl`, where `tests/validate.mjs` finds it. The folder is
    /// `env!("CARGO_TARGET_TMPDIR")`.
    pub fn save(&self, folder: &str, name: &str) -> Res<()> {
        let folder = Path::new(folder).join("a2ui");
        fs::create_dir_all(folder.as_path())?;
        let file = folder.as_path().join(format!("{name}.jsonl"));
        fs::write(file.as_path(), self.session())?;
        Ok(())
    }

    /// Forgets the cookie, as if the session had ended.
    pub fn lose_session(&mut self) {
        self.cookie.clear();
    }

    /// Sends a request with this number. The same number again is what the host does if an answer got lost.
    pub fn post_as(&mut self, rid: &str, messages: Vec<Json>) -> Res<Vec<Json>> {
        let surfaces: Vec<(String, Json)> = self
            .surfaces
            .iter()
            .filter(|(_, shown)| shown.sends_data)
            .map(|(id, shown)| (id.clone(), shown.data.clone()))
            .collect();
        let mut metadata = vec![("rid", Json::from(rid))];
        if !surfaces.is_empty() {
            let model = Json::obj(vec![
                ("version", Json::from("1.0")),
                ("surfaces", Json::Obj(surfaces)),
            ]);
            metadata.push(("a2uiRendererDataModel", model));
        }
        let body = Json::obj(vec![
            ("messages", Json::Arr(messages)),
            ("metadata", Json::obj(metadata)),
        ]);
        let mut request = Request::new(Method::Post, "/a2ui", &body.to_string());
        if !self.cookie.is_empty() {
            request.headers.add("Cookie", &self.cookie);
        }
        let response = self.app.respond(&request);
        self.status = response.status();
        if let Some(cookie) = response.header_value("Set-Cookie") {
            self.cookie = cookie.split(';').next().unwrap_or("").to_string();
        }
        let text = String::from_utf8_lossy(response.body()).into_owned();
        let answer = Json::parse(&text)?;
        let messages = match answer.get("messages") {
            Some(messages) => messages.as_arr().unwrap_or(&[]).to_vec(),
            None => Vec::new(),
        };
        if !messages.is_empty() {
            self.responses.push(text);
        }
        for message in &messages {
            self.apply(message)?;
        }
        Ok(messages)
    }

    fn post(&mut self, messages: Vec<Json>) -> Res<Vec<Json>> {
        self.requests = self.requests.saturating_add(1);
        let rid = format!("r{}", self.requests);
        self.post_as(&rid, messages)
    }

    fn resolve(&self, surface: &str, value: &Json) -> Json {
        match value.get("@path").and_then(|path| path.as_str()) {
            Some(path) => self.data(surface, path),
            None => value.clone(),
        }
    }

    fn apply(&mut self, message: &Json) -> Res<()> {
        if let Some(body) = message.get("createSurface") {
            let id = body.str("surfaceId")?;
            if self.surfaces.contains_key(id) {
                return Err(Error::Bug(format!("{id}이(가) 이미 있습니다.")));
            }
            let shown = Shown {
                components: body.arr("components")?.to_vec(),
                data: body.get("dataModel").cloned().unwrap_or(Json::Null),
                sends_data: body.bool("sendDataModel").unwrap_or(false),
            };
            self.surfaces.insert(id.to_string(), shown);
        } else if let Some(body) = message.get("deleteSurface") {
            self.surfaces.remove(body.str("surfaceId")?);
        } else if let Some(body) = message.get("updateDataModel") {
            let id = body.str("surfaceId")?;
            let shown = self
                .surfaces
                .get_mut(id)
                .ok_or_else(|| Error::Bug(format!("{id}이(가) 없는데 값을 바꿉니다.")))?;
            let value = body.get("value").cloned().unwrap_or(Json::Null);
            assign(&mut shown.data, body.str("path")?, value);
        } else if let Some(body) = message.get("updateComponents") {
            let id = body.str("surfaceId")?;
            let shown = self
                .surfaces
                .get_mut(id)
                .ok_or_else(|| Error::Bug(format!("{id}이(가) 없는데 구성을 바꿉니다.")))?;
            for component in body.arr("components")? {
                let id = component.str("id")?;
                shown.components.retain(|old| old.str("id") != Ok(id));
                shown.components.push(component.clone());
            }
        }
        Ok(())
    }
}
