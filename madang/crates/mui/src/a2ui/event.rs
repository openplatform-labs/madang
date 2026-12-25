use super::value::{At, Wire};
use super::word::ActionName;
use mbase::Json;

/// What a component sends when it is used. `crate::act` builds those that the server understands.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    name: ActionName,
    context: Vec<(String, Json)>,
}

impl Event {
    pub fn new(name: ActionName) -> Event {
        Event {
            name,
            context: Vec::new(),
        }
    }

    pub fn with<T: Wire>(mut self, key: &str, value: &T) -> Event {
        self.context.push((key.to_string(), value.json()));
        self
    }

    /// Sends what is at that place in the data model at the time of the press.
    pub fn reading<T>(self, key: &str, at: &At<T>) -> Event {
        self.with(key, at)
    }
}

impl Wire for Event {
    fn json(&self) -> Json {
        let mut event = vec![("name", self.name.json())];
        if !self.context.is_empty() {
            event.push(("context", Json::Obj(self.context.clone())));
        }
        Json::obj(vec![("event", Json::obj(event))])
    }
}
