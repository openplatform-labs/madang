//! Reads the body of a request.

use crate::act::{Act, What};
use crate::source::Source;
use crate::typed;
use mbase::text::truncate;
use mbase::{Error, Json, Res};

#[derive(Debug, Clone, PartialEq)]
pub struct Incoming {
    /// The same number means the same request, sent again because the answer got lost.
    pub rid: String,
    pub parts: Vec<Part>,
    /// The data models of `main` and `dialog`, if those surfaces send them. `Null` otherwise.
    pub main: Json,
    pub dialog: Json,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Act(Box<Act>),
    Call(Call),
    /// The browser could not use a message of ours.
    Complaint(String),
}

/// A question that the browser asks while somebody types.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    /// Goes back with the answer.
    pub id: String,
    pub query: String,
    pub limit: usize,
    pub about: About,
}

#[derive(Debug, Clone, PartialEq)]
pub enum About {
    Commands,
    /// `row` is the line that is being edited, or empty.
    Records {
        source: Source,
        row: String,
    },
}

const MAX_PARTS: usize = 16;
const MAX_HITS: i64 = 50;
/// Enough to see what was wrong, and too little to fill the log.
const MAX_COMPLAINT: usize = 500;

impl Incoming {
    pub fn read(body: &Json) -> Res<Incoming> {
        let rid = body.path("/metadata/rid").and_then(|rid| rid.as_str());
        let rid = rid.ok_or_else(|| malformed("rid"))?;
        if rid.is_empty() || rid.len() > 64 {
            return Err(malformed("rid"));
        }
        let messages = body.arr("messages")?;
        if messages.len() > MAX_PARTS {
            return Err(malformed("messages"));
        }
        let mut parts = Vec::new();
        for message in messages {
            parts.push(read_part(message)?);
        }
        // There is one dialog, and the passwords in it are checked for that one only.
        if parts.iter().filter(|part| is_submit(part)).count() > 1 {
            return Err(malformed("dialog.submit"));
        }
        if parts.is_empty() {
            parts.push(Part::Act(Box::new(Act::start())));
        }
        let model = |surface: &str| {
            let path = format!("/metadata/a2uiRendererDataModel/surfaces/{surface}");
            body.path(&path).cloned().unwrap_or(Json::Null)
        };
        Ok(Incoming {
            rid: rid.to_string(),
            parts,
            main: model("main"),
            dialog: model("dialog"),
        })
    }
}

fn is_submit(part: &Part) -> bool {
    matches!(part, Part::Act(act) if matches!(act.what, What::Submit { .. }))
}

fn read_part(message: &Json) -> Res<Part> {
    if let Some(action) = message.get("action") {
        let none = Json::Obj(Vec::new());
        let context = action.get("context").unwrap_or(&none);
        return Ok(Part::Act(Box::new(Act::read(
            action.str("name")?,
            context,
        )?)));
    }
    if let Some(call) = message.get("callAgentFunction") {
        return Ok(Part::Call(read_call(call)?));
    }
    if let Some(error) = message.get("error") {
        let text = truncate(&error.to_string(), MAX_COMPLAINT);
        return Ok(Part::Complaint(text));
    }
    Err(malformed("message"))
}

fn read_call(call: &Json) -> Res<Call> {
    let function = call
        .get("callFunction")
        .ok_or_else(|| malformed("callFunction"))?;
    let none = Json::Obj(Vec::new());
    let args = function.get("args").unwrap_or(&none);
    let about = match function.str("@call")? {
        "commandSearch" => About::Commands,
        "recordSearch" => About::Records {
            source: Source::parse(args.str("source")?)?,
            row: args.str("row").unwrap_or("").to_string(),
        },
        _ => return Err(malformed("@call")),
    };
    Ok(Call {
        id: call.str("functionCallId")?.to_string(),
        query: typed::search(args.str("query")?),
        limit: usize::try_from(args.int("limit")?.clamp(1, MAX_HITS)).unwrap_or(1),
        about,
    })
}

fn malformed(what: &str) -> Error {
    Error::Invalid(format!("요청을 읽을 수 없습니다: {what}"))
}
