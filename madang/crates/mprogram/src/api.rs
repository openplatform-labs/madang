//! What other programs call at the port of the administration. So far that is the one that reads a directory such as AD
//! (`connectors/ldap`). A token opens it, and a session doesn't: a page can't call it with the rights of who looks at it.
//! `docs/ADMIN.md` says what each path does.

use app_hr::directory::{self, End, Kind};
use mbase::platform::log;
use mbase::{Error, Json, Res};
use mhttp::{Request, Response};
use mkernel::{Ctx, Tx};
use mui::App;

const WRONG: &str = "토큰이 맞지 않습니다.";
/// The same for one that never was, one that is over, and one of another directory.
const NO_RUN: &str = "받고 있는 동기화가 아닙니다. 처음부터 다시 보내십시오.";

/// `path` is what follows `/api`.
pub fn answer(app: &App, path: &str, request: &Request) -> Response {
    let work = match path {
        "/directory/begin" => begin,
        "/directory/people" => people,
        "/directory/groups" => groups,
        "/directory/finish" => finish,
        _ => return Response::text(404, "찾는 주소가 없습니다.\n"),
    };
    // A program without the employees has nothing to synchronize.
    let has_directories = |tx: &mut Tx| Ok(tx.registry().has_model(directory::MODEL));
    match app.run(&Ctx::system(), has_directories) {
        Ok(true) => {}
        Ok(false) => return Response::text(404, "찾는 주소가 없습니다.\n"),
        Err(error) => return failed(&error),
    }
    let directory = match enter(app, request) {
        Ok(Some(directory)) => directory,
        Ok(None) => {
            return refuse(401, WRONG).header("WWW-Authenticate", "Bearer");
        }
        Err(Error::Invalid(text)) => return refuse(429, &text),
        Err(error) => return failed(&error),
    };
    let result = request.json().and_then(|body| work(app, directory, &body));
    match result {
        Ok(Some(answer)) => Response::json(200, answer.to_string()),
        Ok(None) => refuse(409, NO_RUN),
        Err(Error::Invalid(text)) => refuse(422, &text),
        Err(error) => failed(&error),
    }
}

/// The directory whose token came with the request. A wrong one costs time, like a wrong password.
fn enter(app: &App, request: &Request) -> Res<Option<i64>> {
    let token = request.header("authorization").and_then(bearer);
    let Some(token) = token else {
        return Ok(None);
    };
    let claimed = directory::claimed(token);
    // No login has a space in front.
    let account = format!(" directory {}", claimed.unwrap_or(0));
    app.guard().attempt(&account, request.peer)?;
    let Some(directory) = claimed else {
        return Ok(None);
    };
    if !app.run(&Ctx::system(), |tx| directory::opens(tx, directory, token))? {
        return Ok(None);
    }
    app.guard().succeeded(&account, request.peer);
    Ok(Some(directory))
}

fn bearer(value: &str) -> Option<&str> {
    let (kind, token) = value.split_once(' ')?;
    kind.eq_ignore_ascii_case("bearer").then_some(token.trim())
}

/// Nothing if there is no such run that this directory may send.
type Answer = Res<Option<Json>>;

/// Gives the number of the run, and the groups to read.
fn begin(app: &App, directory: i64, _: &Json) -> Answer {
    app.run(&Ctx::system(), |tx| {
        let run = directory::begin(tx, directory)?;
        let groups = directory::groups(tx, directory)?;
        let groups = groups.into_iter().map(Json::Str).collect();
        Ok(Some(Json::obj(vec![
            ("run", Json::from(run)),
            ("groups", Json::Arr(groups)),
        ])))
    })
}

fn people(app: &App, directory: i64, body: &Json) -> Answer {
    take(app, directory, body, Kind::People)
}

fn groups(app: &App, directory: i64, body: &Json) -> Answer {
    take(app, directory, body, Kind::Groups)
}

fn take(app: &App, directory: i64, body: &Json, kind: Kind) -> Answer {
    let (run, part) = (whole(body, "run")?, whole(body, "part")?);
    let rows = body.get("rows").unwrap_or(&Json::Null);
    app.run(&Ctx::system(), |tx| {
        if !directory::sends(tx, directory, run)? {
            return Ok(None);
        }
        directory::take(tx, run, kind, part, rows)?;
        Ok(Some(Json::obj(vec![("part", Json::from(part))])))
    })
}

/// `people` and `groups` are how many were sent. With `dry_run` nothing is changed, and the plan comes back.
fn finish(app: &App, directory: i64, body: &Json) -> Answer {
    let run = whole(body, "run")?;
    let (people, groups) = (count(body, "people")?, count(body, "groups")?);
    let is_dry = match body.get("dry_run") {
        None => false,
        Some(Json::Bool(is_dry)) => *is_dry,
        // Whoever only wants to look must not change anything by a slip.
        Some(_) => return Err(unreadable("dry_run")),
    };
    app.run(&Ctx::system(), |tx| {
        if !directory::sends(tx, directory, run)? {
            return Ok(None);
        }
        if is_dry {
            let lines = directory::preview(tx, run, people, groups)?;
            let lines = lines.into_iter().map(Json::Str).collect();
            return Ok(Some(Json::obj(vec![("plan", Json::Arr(lines))])));
        }
        let (end, reason) = match directory::finish(tx, run, people, groups)? {
            End::Broken(reason) => ("broken", reason),
            End::Same => ("same", String::new()),
            End::Applied => ("applied", String::new()),
            End::Waiting => ("waiting", String::new()),
        };
        Ok(Some(Json::obj(vec![
            ("end", Json::from(end)),
            ("reason", Json::from(reason.as_str())),
        ])))
    })
}

fn whole(body: &Json, name: &str) -> Res<i64> {
    body.int(name).map_err(|_| unreadable(name))
}

fn count(body: &Json, name: &str) -> Res<usize> {
    usize::try_from(whole(body, name)?).map_err(|_| unreadable(name))
}

fn unreadable(name: &str) -> Error {
    Error::Invalid(format!("요청의 '{name}'을(를) 읽을 수 없습니다."))
}

fn refuse(status: u16, text: &str) -> Response {
    let body = Json::obj(vec![("error", Json::from(text))]);
    Response::json(status, body.to_string())
}

fn failed(error: &Error) -> Response {
    log("error", &format!("api: {error}"));
    refuse(500, "처리하지 못했습니다. 마당의 기록을 보십시오.")
}
