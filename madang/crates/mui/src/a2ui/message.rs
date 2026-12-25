use super::ui::Surface;
use super::value::{At, Wire};
use super::word::SurfaceId;
use mbase::Json;

pub const CATALOG: &str = "urn:madang:catalog:1";

/// One A2UI message to the browser.
#[derive(Debug, Clone, PartialEq)]
pub struct Message(Json);

impl Message {
    fn new(kind: &str, body: Vec<(&str, Json)>) -> Message {
        Message(Json::obj(vec![
            ("version", Json::from("1.0")),
            (kind, Json::obj(body)),
        ]))
    }

    /// The browser refuses a surface that is there already, so delete it first.
    pub fn create(surface: Surface) -> Message {
        let mut body = vec![
            ("surfaceId", surface.id.json()),
            ("catalogId", Json::from(CATALOG)),
            ("components", Json::Arr(surface.components)),
            ("dataModel", surface.data),
        ];
        if surface.sends_data {
            body.push(("sendDataModel", Json::Bool(true)));
        }
        Message::new("createSurface", body)
    }

    /// Deleting a surface that isn't there does nothing.
    pub fn delete(surface: SurfaceId) -> Message {
        Message::new("deleteSurface", vec![("surfaceId", surface.json())])
    }

    /// Exchanges components by their ids, and leaves the data and what somebody is typing alone. One of another type may
    /// take the place of an old one.
    pub fn update(surface: SurfaceId, components: Vec<Json>) -> Message {
        let body = vec![
            ("surfaceId", surface.json()),
            ("components", Json::Arr(components)),
        ];
        Message::new("updateComponents", body)
    }

    pub fn set<T: Wire>(surface: SurfaceId, at: &At<T>, value: &T) -> Message {
        Message::put(surface, at.path(), value.json())
    }

    pub fn clear<T>(surface: SurfaceId, at: &At<T>) -> Message {
        Message::put(surface, at.path(), Json::Null)
    }

    fn put(surface: SurfaceId, path: &str, value: Json) -> Message {
        Message::new(
            "updateDataModel",
            vec![
                ("surfaceId", surface.json()),
                ("path", Json::from(path)),
                ("value", value),
            ],
        )
    }

    /// The answer to a function that the browser has called.
    pub fn answer<T: Wire>(call: &str, value: &T) -> Message {
        Message::new(
            "agentFunctionResponse",
            vec![
                ("functionCallId", Json::from(call)),
                ("value", value.json()),
            ],
        )
    }

    pub fn refuse(call: &str, code: &str, text: &str) -> Message {
        let error = Json::obj(vec![
            ("code", Json::from(code)),
            ("message", Json::from(text)),
        ]);
        Message::new(
            "agentFunctionResponse",
            vec![("functionCallId", Json::from(call)), ("error", error)],
        )
    }
}

impl Wire for Message {
    fn json(&self) -> Json {
        self.0.clone()
    }
}
