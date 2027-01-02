//! What connectors call at a port of their own: they bring what came from outside, and carry away what is to go there. Each
//! comes with the token of one connection and works with the rights of its account. `docs/CONNECTIONS.md` says what each path
//! does. Nothing of a message is ever written to the log.

use mbase::platform::log;
use mbase::{DateTime, Error, Json, Res, Zone};
use mhttp::{Method, Request, Response};
use mkernel::{
    Ctx, End, Order, Parcel, ParcelKind, Received, Record, Sent, Tx, Way, Written,
    claimed_connection,
};
use mui::App;
use mui::place::Place;

const WRONG: &str = "토큰이 맞지 않습니다.";
/// How many messages a connector gets at once. Each may have 64 KiB.
const MOST: usize = 10;
/// How many of its own list a stopped connector sends at once.
const MOST_COMPARED: usize = 1000;
/// A module answers what comes after it.
const ASK: &str = "/api/ask/";
const PATHS: [&str; 5] = [
    "/api/out/take",
    "/api/out/done",
    "/api/out/compare",
    "/api/draft/take",
    "/api/draft/done",
];

pub fn answer(app: &App, request: &Request) -> Response {
    let path = request.path.as_str();
    let is_known = PATHS.contains(&path) || path.starts_with("/api/in/") || path.starts_with(ASK);
    if request.method != Method::Post || !is_known {
        return Response::text(404, "찾는 주소가 없습니다.\n");
    }
    let (connection, ctx) = match enter(app, request) {
        Ok(Some(found)) => found,
        Ok(None) => return refuse(401, WRONG).header("WWW-Authenticate", "Bearer"),
        Err(Error::Invalid(text)) => return refuse(429, &text),
        Err(error) => return failed(&error),
    };
    let result = request.json().and_then(|body| match path {
        "/api/out/take" => take(app, connection, &ctx, &body),
        "/api/out/done" => done(app, connection, &ctx, &body),
        "/api/out/compare" => compare(app, connection, &ctx, &body),
        "/api/draft/take" => take_draft(app, connection, &ctx),
        "/api/draft/done" => end_draft(app, connection, &ctx, &body),
        _ if path.starts_with(ASK) => {
            let rest = path.strip_prefix(ASK).unwrap_or_default();
            let (name, what) = rest.split_once('/').unwrap_or((rest, ""));
            let told = app.run(&ctx, |tx| tx.serve(connection, name, what, &body))?;
            Ok(Ok(told))
        }
        _ => {
            let task = path.strip_prefix("/api/in/").unwrap_or_default();
            bring(app, connection, &ctx, task, &body)
        }
    });
    match result {
        Ok(Ok(answer)) => Response::json(200, answer.to_string()),
        Ok(Err(Unfit::Here(text))) => refuse(409, text),
        Ok(Err(Unfit::Stopped(why))) => Response::json(
            409,
            Json::obj(vec![
                ("error", Json::from(why.as_str())),
                ("stopped", Json::from(true)),
            ])
            .to_string(),
        ),
        Err(Error::Invalid(text)) => refuse(422, &text),
        Err(Error::Access(text)) => refuse(403, &text),
        Err(error) => failed(&error),
    }
}

/// The connection whose token came with the request. A wrong one costs time, and the right one never does: all callers come
/// from this computer, so one with an old token would lock out the others, and many calls at once would look like guessing.
/// Nobody guesses 32 random bytes.
fn enter(app: &App, request: &Request) -> Res<Option<(i64, Ctx)>> {
    let Some(token) = request.bearer() else {
        return Ok(None);
    };
    let claimed = claimed_connection(token);
    if let Some(connection) = claimed
        && let Some(ctx) = app.run(&Ctx::system(), |tx| tx.connected(connection, token))?
    {
        return Ok(Some((connection, ctx)));
    }
    // No login has a space in front.
    let account = format!(" connection {}", claimed.unwrap_or(0));
    app.guard().attempt(&account, request.peer)?;
    Ok(None)
}

/// Why something doesn't fit what is here.
enum Unfit {
    Here(&'static str),
    /// The connector can do nothing until an administrator has looked, except to compare.
    Stopped(String),
}

type Answer = Res<Result<Json, Unfit>>;

/// Does something for the connector if its record fits this ledger. Both are one transaction, so that no backup can come
/// between them, and whoever has stopped stays so.
fn come<T, F: FnOnce(&mut Tx) -> Res<T>>(
    app: &App,
    connection: i64,
    ctx: &Ctx,
    body: &Json,
    is_carrying: bool,
    work: F,
) -> Res<Result<T, Unfit>> {
    let record = record(body).ok_or_else(|| unreadable("last"))?;
    app.run(ctx, |tx| {
        Ok(match tx.check_record(connection, &record, is_carrying)? {
            Some(why) => Err(Unfit::Stopped(why)),
            None => Ok(work(tx)?),
        })
    })
}

/// `{"out": {"no", "mark", "attempt"}, "in": {"task", "key"}}`, each `null` as long as there was none. Both have to be
/// there: a connector that keeps no record would find out too late.
fn record(body: &Json) -> Option<Record> {
    let last = body.get("last")?;
    let (out, received) = (last.get("out")?, last.get("in")?);
    let out = if out.is_null() {
        None
    } else {
        Some(Sent {
            no: out.int("no").ok()?,
            mark: out.str("mark").ok()?.to_string(),
            attempt: out.int("attempt").ok()?,
        })
    };
    let received = if received.is_null() {
        None
    } else {
        let word = |name: &str| received.str(name).ok().map(|it| it.to_string());
        Some((word("task")?, word("key")?))
    };
    Some(Record { out, received })
}

fn bring(app: &App, connection: i64, ctx: &Ctx, task: &str, body: &Json) -> Answer {
    let key = body.str("key").map_err(|_| unreadable("key"))?;
    let parts = body.get("parts").unwrap_or(&Json::Null);
    let received = come(app, connection, ctx, body, false, |tx| {
        tx.receive(connection, task, key, parts)
    })?;
    Ok(received.and_then(|received| match received {
        Received::Done { model, id } => Ok(Json::obj(vec![
            ("model", Json::from(model.as_str())),
            ("id", Json::from(id)),
        ])),
        Received::Different => Err(Unfit::Here("같은 키로 다른 내용이 이미 왔습니다.")),
    }))
}

fn take(app: &App, connection: i64, ctx: &Ctx, body: &Json) -> Answer {
    let parcels = match come(app, connection, ctx, body, true, |tx| {
        tx.take_messages(connection, MOST)
    })? {
        Ok(parcels) => parcels,
        Err(unfit) => return Ok(Err(unfit)),
    };
    let mut messages = Vec::new();
    for parcel in &parcels {
        messages.push(told(parcel)?);
    }
    Ok(Ok(Json::obj(vec![("messages", Json::Arr(messages))])))
}

fn told(parcel: &Parcel) -> Res<Json> {
    let kind = match parcel.kind {
        ParcelKind::Letter => "letter",
        ParcelKind::Notice => "notice",
    };
    let location = Place::form(&parcel.model, Some(parcel.id)).location();
    Ok(Json::obj(vec![
        ("kind", Json::from(kind)),
        ("location", Json::from(location.as_str())),
        ("no", Json::from(parcel.no)),
        ("mark", Json::from(parcel.mark.as_str())),
        ("attempt", Json::from(parcel.attempt)),
        ("model", Json::from(parcel.model.as_str())),
        ("id", Json::from(parcel.id)),
        ("to", Json::from(parcel.letter.other.as_str())),
        ("subject", Json::from(parcel.letter.subject.as_str())),
        ("body", Json::from(parcel.letter.body.as_str())),
        ("reply", Json::from(parcel.reply.as_str())),
        ("until", moment(parcel.until)?),
    ]))
}

fn moment(at: DateTime) -> Res<Json> {
    let text = format!("{}Z", at.iso_in(Zone::from_minutes(0)?));
    Ok(Json::from(text.as_str()))
}

/// What a machine is asked to write, one at a time. A connection that may do this may do nothing else, so it needs no
/// record: whatever happens to an order, asking once more does no harm.
fn take_draft(app: &App, connection: i64, ctx: &Ctx) -> Answer {
    let order = app.run(ctx, |tx| tx.take_draft(connection))?;
    let order = match &order {
        Some(order) => ordered(order)?,
        None => Json::Null,
    };
    Ok(Ok(Json::obj(vec![("draft", order)])))
}

/// Without which document it is about: nobody has said that this may leave.
fn ordered(order: &Order) -> Res<Json> {
    let mut fields = Vec::new();
    for (label, text) in &order.goods.fields {
        fields.push(Json::obj(vec![
            ("label", Json::from(label.as_str())),
            ("text", Json::from(text.as_str())),
        ]));
    }
    let mut letters = Vec::new();
    for letter in &order.goods.letters {
        let way = match letter.way {
            Way::In => "in",
            Way::Out => "out",
        };
        letters.push(Json::obj(vec![
            ("way", Json::from(way)),
            ("at", letter.at.map_or(Ok(Json::Null), moment)?),
            ("subject", Json::from(letter.subject.as_str())),
            ("body", Json::from(letter.body.as_str())),
        ]));
    }
    Ok(Json::obj(vec![
        ("no", Json::from(order.no)),
        ("mark", Json::from(order.mark.as_str())),
        ("attempt", Json::from(order.attempt)),
        ("until", moment(order.until)?),
        ("ask", Json::from(order.ask.as_str())),
        ("fields", Json::Arr(fields)),
        ("letters", Json::Arr(letters)),
    ]))
}

fn end_draft(app: &App, connection: i64, ctx: &Ctx, body: &Json) -> Answer {
    let whole = |name: &str| body.int(name).map_err(|_| unreadable(name));
    let word = |name: &str| body.str(name).map_err(|_| unreadable(name));
    let written = match word("end")? {
        "done" => Written::Done(word("text")?.to_string()),
        "failed" => Written::Failed(word("reason")?.to_string(), is_final(body)?),
        _ => return Err(unreadable("end")),
    };
    let which = (whole("no")?, word("mark")?, whole("attempt")?);
    let is_noted = app.run(ctx, |tx| tx.end_draft(connection, which, &written))?;
    Ok(if is_noted {
        Ok(Json::obj(vec![("no", Json::from(which.0))]))
    } else {
        Err(Unfit::Here(
            "이 연결이 맡은 초안이 아니거나 이미 끝났습니다.",
        ))
    })
}

fn is_final(body: &Json) -> Res<bool> {
    match body.get("final") {
        None => Ok(false),
        Some(word) => word.as_bool().ok_or_else(|| unreadable("final")),
    }
}

fn done(app: &App, connection: i64, ctx: &Ctx, body: &Json) -> Answer {
    let whole = |name: &str| body.int(name).map_err(|_| unreadable(name));
    let word = |name: &str| body.str(name).map_err(|_| unreadable(name));
    let is_final = is_final(body)?;
    let end = match word("end")? {
        "sent" => End::Sent,
        "failed" if is_final => End::Hopeless,
        "failed" => End::Failed,
        "unsure" => End::Unsure,
        _ => return Err(unreadable("end")),
    };
    let which = (whole("no")?, word("mark")?, whole("attempt")?);
    let reason = match body.get("reason") {
        None => "",
        Some(_) => word("reason")?,
    };
    let is_noted = come(app, connection, ctx, body, true, |tx| {
        tx.end_parcel(connection, which, end, reason)
    })?;
    Ok(is_noted.and_then(|is_noted| {
        if is_noted {
            Ok(Json::obj(vec![("no", Json::from(which.0))]))
        } else {
            Err(Unfit::Here(
                "이 연결이 맡은 메시지가 아니거나 이미 끝났습니다.",
            ))
        }
    }))
}

/// What a stopped connector has sent, from its own list.
fn compare(app: &App, connection: i64, ctx: &Ctx, body: &Json) -> Answer {
    let list = body.arr("sent").map_err(|_| unreadable("sent"))?;
    if list.len() > MOST_COMPARED {
        return Err(Error::Invalid(format!(
            "한 번에 {MOST_COMPARED}개까지 견줍니다."
        )));
    }
    let mut sent = Vec::new();
    for one in list {
        let no = one.int("no").map_err(|_| unreadable("sent"))?;
        let mark = one.str("mark").map_err(|_| unreadable("sent"))?;
        sent.push((no, mark.to_string()));
    }
    let missing = app.run(ctx, |tx| tx.compare_sent(connection, &sent))?;
    let missing = i64::try_from(missing).unwrap_or(i64::MAX);
    Ok(Ok(Json::obj(vec![("missing", Json::from(missing))])))
}

fn unreadable(name: &str) -> Error {
    Error::Invalid(format!("요청의 '{name}'을(를) 읽을 수 없습니다."))
}

fn refuse(status: u16, text: &str) -> Response {
    let body = Json::obj(vec![("error", Json::from(text))]);
    Response::json(status, body.to_string())
}

/// The connector tries again after a while, whatever it was.
fn failed(error: &Error) -> Response {
    log("error", &format!("connect: {error}"));
    let status = if matches!(error, Error::Storage(_)) {
        503
    } else {
        500
    };
    refuse(status, "처리하지 못했습니다. 마당의 기록을 보십시오.")
}
