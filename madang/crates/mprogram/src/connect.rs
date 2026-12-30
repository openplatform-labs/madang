//! What connectors call at a port of their own: they bring what came from outside, and carry away what is to go there. Each
//! comes with the token of one connection and works with the rights of its account. `docs/CONNECTIONS.md` says what each path
//! does. Nothing of a message is ever written to the log.

use mbase::platform::log;
use mbase::{Error, Json, Res, Zone};
use mhttp::{Method, Request, Response};
use mkernel::{Ctx, End, Parcel, Received, claimed_connection};
use mui::App;

const WRONG: &str = "토큰이 맞지 않습니다.";
/// How many messages a connector gets at once. Each may have 64 KiB.
const MOST: usize = 10;

pub fn answer(app: &App, request: &Request) -> Response {
    let path = request.path.as_str();
    let is_known =
        path == "/api/out/take" || path == "/api/out/done" || path.starts_with("/api/in/");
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
        "/api/out/take" => take(app, connection, &ctx),
        "/api/out/done" => done(app, connection, &ctx, &body),
        _ => {
            let task = path.strip_prefix("/api/in/").unwrap_or_default();
            bring(app, connection, &ctx, task, &body)
        }
    });
    match result {
        Ok(Ok(answer)) => Response::json(200, answer.to_string()),
        Ok(Err(text)) => refuse(409, text),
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

/// Or why it doesn't fit what is here.
type Answer = Res<Result<Json, &'static str>>;

fn bring(app: &App, connection: i64, ctx: &Ctx, task: &str, body: &Json) -> Answer {
    let key = body.str("key").map_err(|_| unreadable("key"))?;
    let parts = body.get("parts").unwrap_or(&Json::Null);
    Ok(
        match app.run(ctx, |tx| tx.receive(connection, task, key, parts))? {
            Received::Done { model, id } => Ok(Json::obj(vec![
                ("model", Json::from(model.as_str())),
                ("id", Json::from(id)),
            ])),
            Received::Different => Err("같은 키로 다른 내용이 이미 왔습니다."),
        },
    )
}

fn take(app: &App, connection: i64, ctx: &Ctx) -> Answer {
    let parcels = app.run(ctx, |tx| tx.take_messages(connection, MOST))?;
    let mut messages = Vec::new();
    for parcel in &parcels {
        messages.push(told(parcel)?);
    }
    Ok(Ok(Json::obj(vec![("messages", Json::Arr(messages))])))
}

fn told(parcel: &Parcel) -> Res<Json> {
    let until = format!("{}Z", parcel.until.iso_in(Zone::from_minutes(0)?));
    Ok(Json::obj(vec![
        ("no", Json::from(parcel.no)),
        ("mark", Json::from(parcel.mark.as_str())),
        ("attempt", Json::from(parcel.attempt)),
        ("model", Json::from(parcel.model.as_str())),
        ("id", Json::from(parcel.id)),
        ("to", Json::from(parcel.letter.other.as_str())),
        ("subject", Json::from(parcel.letter.subject.as_str())),
        ("body", Json::from(parcel.letter.body.as_str())),
        ("until", Json::from(until.as_str())),
    ]))
}

fn done(app: &App, connection: i64, ctx: &Ctx, body: &Json) -> Answer {
    let whole = |name: &str| body.int(name).map_err(|_| unreadable(name));
    let word = |name: &str| body.str(name).map_err(|_| unreadable(name));
    let end = match word("end")? {
        "sent" => End::Sent,
        "failed" => End::Failed,
        "unsure" => End::Unsure,
        _ => return Err(unreadable("end")),
    };
    let which = (whole("no")?, word("mark")?, whole("attempt")?);
    let reason = match body.get("reason") {
        None => "",
        Some(_) => word("reason")?,
    };
    let is_noted = app.run(ctx, |tx| tx.end_parcel(connection, which, end, reason))?;
    Ok(if is_noted {
        Ok(Json::obj(vec![("no", Json::from(which.0))]))
    } else {
        Err("이 연결이 맡은 메시지가 아니거나 이미 끝났습니다.")
    })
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
