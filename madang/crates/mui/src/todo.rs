//! What people have to do about documents. Every document of the daily work has it beside it, whatever module it comes
//! from, and "오늘" has what is one's own.

use crate::a2ui::{
    At, BadgeValue, Id, TodoEntry, Todos, Tone, Ui, WorkAction, WorkItem, WorkQueue,
};
use crate::ask::Ask;
use crate::desk::OpenDialog;
use crate::format::due;
use crate::place::{FormPlace, Place};
use crate::reply::Reply;
use crate::screen::{may_visit, must_see};
use crate::views::{DialogView, Param, Screens};
use crate::{act, dialog, paths, shell};
use mbase::{Error, Res, Zone};
use mkernel::{
    Action, Activity, Builder, Close, Domain, Outcome, Task, Tx, Vals, Value, field, vals,
};

/// Of the dialog, which is about somebody of these. Whoever works here may read them, but nobody the activities themselves:
/// `Tx::add_activity` asks for the rights to the document.
const PEOPLE: &str = "res.users";
const DIALOG: &str = "mail.activity.new";
const GIVE: &str = "give_todo";
/// Those that are over. Older ones stay in the database.
const MAX_OVER: usize = 5;
/// On "오늘". Once some are done, others follow.
const MAX_OWN: usize = 20;
/// Of the queue on "오늘".
const OWN: &str = "own_todos";

pub fn register(b: &mut Builder) -> Res<()> {
    // Never a button on a person.
    let give = Action::new(GIVE, "할 일 맡기기", give)
        .read_only()
        .visible_when(Domain::Nothing);
    b.extend(PEOPLE).action(give).done()
}

/// For the daily work only. The administration has no "오늘".
pub fn screens(s: &mut Screens) {
    // Neither the program's own account nor those of connections, whose names begin so. `Tx::add_activity` refuses them.
    let people = field("login").starts_with("__").negate();
    s.dialog(
        DialogView::new(DIALOG, "할 일 맡기기", PEOPLE)
            .param(
                Param::text("what", "할 일")
                    .required()
                    .placeholder("예: 납기 다시 묻기"),
            )
            .param(
                Param::record("user", "맡을 사람", PEOPLE)
                    .required()
                    .limit_to(people)
                    .default_with(myself)
                    .help("이 문서를 볼 수 있는 사람에게만 맡길 수 있습니다."),
            )
            .param(Param::date("due", "기한").required())
            .run(GIVE, "맡기기"),
    );
}

fn myself(tx: &mut Tx) -> Res<mkernel::Input> {
    Ok(Value::Ref(tx.uid()).into())
}

/// The arguments beside the answers are those that `open` has kept on the server.
fn give(tx: &mut Tx, _: &[i64], args: &Vals) -> Res<Outcome> {
    let user = args.link("user")?;
    let task = Task {
        user,
        what: args.text("what"),
        due: args.date("due")?,
    };
    tx.add_activity(&args.text("model"), args.int("record")?, &task)?;
    let name = tx.label(PEOPLE, user)?;
    Ok(Outcome::Notice(format!("'{name}'에게 맡겼습니다.")))
}

/// Whether this is the daily work. The administration has none of it.
pub fn is_office(ask: &Ask) -> bool {
    ask.views.dialogs.contains_key(DIALOG)
}

/// Whether the forms of this model have it.
pub fn is_offered(ask: &Ask, model: &str) -> bool {
    is_office(ask) && !model.starts_with("ir.")
}

fn place() -> At<Vec<TodoEntry>> {
    At::new("/todos")
}

/// The part of a document.
pub fn beside(ask: &Ask, tx: &mut Tx, ui: &mut Ui, place: &FormPlace, id: i64) -> Res<Option<Id>> {
    if !is_offered(ask, &place.model) {
        return Ok(None);
    }
    let here = Place::Form(place.clone());
    let entries = entries(tx, &place.model, id)?;
    let entries = ui.put(self::place(), entries);
    let part = Todos::new(entries)
        .on_new(act::new_todo(&here))
        .on_close(act::close_todo(&here));
    Ok(Some(ui.add("todos", part)))
}

fn entries(tx: &mut Tx, model: &str, id: i64) -> Res<Vec<TodoEntry>> {
    let (today, zone) = (tx.today(), tx.zone());
    let found = tx.activities(model, id, MAX_OVER)?;
    Ok(found
        .into_iter()
        .map(|it| TodoEntry {
            id: it.id.to_string(),
            over: over(&it, zone),
            due: match (&it.closed, it.due) {
                (None, Some(day)) => Some(due(day, today)),
                _ => None,
            },
            may_finish: it.may_finish,
            may_drop: it.may_drop,
            who: people(&it),
            text: it.what,
        })
        .collect())
}

fn people(it: &Activity) -> String {
    if it.user == it.author {
        return it.user.clone();
    }
    format!("{} · 맡긴 사람 {}", it.user, it.author)
}

/// What came of it, or nothing while it is open.
fn over(it: &Activity, zone: Zone) -> String {
    let Some(closed) = &it.closed else {
        return String::new();
    };
    let at = closed.at.map(|at| at.korean_in(zone)).unwrap_or_default();
    let how = match closed.how {
        Close::Done => "끝냄",
        Close::Dropped => "그만둠",
    };
    format!("{at} {} {how}", closed.user)
}

/// Asks what, who and until when.
pub fn open(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace) -> Res<()> {
    let id = match place.id {
        Some(id) if is_offered(ask, &place.model) => id,
        _ => {
            return Err(Error::Invalid(
                "저장한 문서에서만 할 일을 맡길 수 있습니다.".to_string(),
            ));
        }
    };
    must_see(tx, &place.model, id)?;
    let open = OpenDialog {
        name: DIALOG.to_string(),
        model: PEOPLE.to_string(),
        ids: Vec::new(),
        args: vals! { "model" => place.model.as_str(), "record" => id },
        rows: Vec::new(),
        below: Place::Form(place.clone()),
    };
    dialog::open(ask, tx, reply, open)
}

/// From a document or from "오늘". It doesn't touch what somebody is typing on the document.
pub fn close(ask: &Ask, tx: &mut Tx, reply: &mut Reply, id: i64, how: Close) -> Res<()> {
    tx.close_activity(id, how)?;
    reply.notice(
        Tone::Good,
        match how {
            Close::Done => "할 일을 끝냈습니다.",
            Close::Dropped => "할 일을 그만두었습니다.",
        },
    );
    match &ask.here {
        Place::Form(place) => {
            if let Some(id) = place.id {
                let entries = entries(tx, &place.model, id)?;
                reply.set(&self::place(), &entries);
            }
            Ok(())
        }
        _ => shell::home::show(ask, tx, reply),
    }
}

/// The user's own on "오늘". Nothing if there is none.
pub fn own(ask: &Ask, tx: &mut Tx, ui: &mut Ui) -> Res<Option<Id>> {
    if !is_office(ask) {
        return Ok(None);
    }
    let found = tx.own_activities()?;
    if found.is_empty() {
        return Ok(None);
    }
    let count = ui.put(paths::queue(OWN, "count"), found.len());
    let mut items = Vec::new();
    for it in found.into_iter().take(MAX_OWN) {
        items.push(item(ask, tx, it)?);
    }
    let items = ui.put(paths::queue(OWN, "items"), items);
    let part = WorkQueue::new("맡은 할 일", count, items).on_action(act::close_todo(&Place::Home));
    Ok(Some(ui.add("queue", part)))
}

fn item(ask: &Ask, tx: &mut Tx, it: Activity) -> Res<WorkItem> {
    let form = Place::form(&it.model, Some(it.record));
    let location = if may_visit(ask, tx, &form)? {
        form.location()
    } else {
        String::new()
    };
    let label = &tx.registry().model(&it.model)?.label;
    let mut sub = vec![format!("{label} {}", tx.label(&it.model, it.record)?)];
    if it.user != it.author {
        sub.push(format!("맡긴 사람 {}", it.author));
    }
    let due: Option<BadgeValue> = it.due.map(|day| due(day, tx.today()));
    Ok(WorkItem {
        id: it.id.to_string(),
        title: it.what,
        location,
        sub: sub.join(" · "),
        amount: String::new(),
        due,
        action: Some(WorkAction {
            id: act::DONE.to_string(),
            label: "끝냄".to_string(),
        }),
    })
}
