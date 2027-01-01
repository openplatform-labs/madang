//! What a press in the browser means, both ways: the functions here build the event of a component, and `Act::read`
//! understands what comes back. An event carries where it happened (`here`) and ids, never a condition or a value to
//! write; those of a form are in its data model.

use crate::a2ui::{ActionName, Event, Mode};
use crate::paths;
use crate::place::{ListQuery, Place, read_pairs, record_id};
use mbase::{Date, Error, Json, Res};
use mkernel::{Close, Decide, Settle};

#[derive(Debug, Clone, PartialEq)]
pub struct Act {
    /// The screen on which it happened. For a list, with what the user has chosen there by now.
    pub here: Place,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// The app has started, or somebody has logged in.
    Start,
    Go(Place),
    /// An address that leads nowhere.
    Lost,
    /// The choices of a list or the answers of a report have changed; `here` has the new ones.
    Query,
    /// A part of a chart was pressed.
    Pick {
        category: String,
        series: String,
    },
    View(Mode),
    /// One of `ReportView::shortcuts` was pressed: some answers of a report, as in its address.
    Answer(Vec<(String, String)>),
    /// A row or a card was opened.
    Row {
        /// The id of a record, or the number of the row in a report.
        id: String,
        /// The column that was pressed. Empty if the row was opened with a key.
        cell: String,
    },
    Edit,
    New,
    Save,
    Discard,
    Change(Change),
    Run(Run),
    Move(Move),
    MoveDays(MoveDays),
    Submit {
        /// The number of the open dialog, see `Desk::dialog`.
        dialog: String,
        action: String,
    },
    CloseDialog,
    /// A note for the history of the record.
    Post(String),
    /// Whether a letter that may have gone is to go again. The id is that of the entry.
    /// About an answer that may not be from whom it says.
    Decide {
        entry: String,
        how: Decide,
    },
    Settle {
        entry: String,
        how: Settle,
    },
    NewTodo,
    CloseTodo {
        id: i64,
        how: Close,
    },
    /// One of the line of what belongs to the record, by its name.
    Related(String),
    /// Begins or ends to follow the document.
    Follow(bool),
    SeeNews(i64),
    /// Asks for a draft about the document, in these words.
    AskDraft(String),
    DropDraft(i64),
    Login(Login),
    Logout,
}

impl What {
    /// Whether it may change something, so doing it twice would be wrong.
    pub fn writes(&self) -> bool {
        matches!(
            self,
            What::Save
                | What::Run(_)
                | What::Move(_)
                | What::MoveDays(_)
                | What::Submit { .. }
                | What::Post(_)
                | What::Settle { .. }
                | What::Decide { .. }
                | What::CloseTodo { .. }
                | What::Follow(_)
                | What::SeeNews(_)
                | What::AskDraft(_)
                | What::DropDraft(_)
        )
    }
}

/// Without `Debug`, so the password doesn't get into a log.
#[derive(Clone, PartialEq)]
pub struct Login {
    pub login: String,
    pub password: String,
    /// The session ended while a screen was open. The screen stays, and only the dialog goes away.
    pub is_again: bool,
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Login({})", self.login)
    }
}

/// An input of a form was finished. For a table of lines, `field` is its x2many.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Change {
    pub field: String,
    pub row: String,
    pub cell: String,
    /// `set`, `add`, `remove` or `move`. Empty for a field of the record itself.
    pub op: String,
}

/// The button of an action.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub on: Target,
    pub action: String,
    /// The state that was pressed on a `StageTrack`, or `YES`.
    pub value: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// The record of the form that `here` names.
    Record,
    /// The selected rows of the list that `here` names.
    Rows(Vec<i64>),
    /// A line of a queue on the home screen.
    Queue { queue: String, id: i64 },
}

/// A card was moved to another column of a board.
#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    pub card: i64,
    pub from: String,
    pub to: String,
    /// The card above it, or `None` at the top.
    pub after: Option<i64>,
    /// The user has said yes to the question of the action.
    pub is_confirmed: bool,
}

/// A record was moved in time, on a schedule or a calendar. Nobody but `days` decides which fields these are.
#[derive(Debug, Clone, PartialEq)]
pub struct MoveDays {
    pub id: i64,
    pub from: Days,
    pub to: Days,
}

/// The first and the last day. A calendar has only the last one.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Days {
    pub start: Option<Date>,
    pub end: Option<Date>,
}

fn event(name: ActionName, here: &Place) -> Event {
    let event = Event::new(name).with("here", here);
    match here {
        Place::List(_) => event.reading("list", &paths::list_state()),
        Place::Report(_) => event.reading("answers", &paths::answers()),
        Place::Home | Place::Form(_) => event,
    }
}

pub fn go(place: &Place) -> Event {
    Event::new(ActionName::NavOpen).with("location", place)
}

/// For `FilterBar`, `DataTable`, the inputs of a report and its `PeriodBar`, which adds the answers.
pub fn query(here: &Place) -> Event {
    event(ActionName::ListQuery, here)
}

/// For `Chart`, which adds the category and the series.
pub fn pick(here: &Place) -> Event {
    event(ActionName::ListQuery, here).with("pick", &true)
}

pub fn view(here: &Place) -> Event {
    event(ActionName::ListView, here)
}

/// For `DataTable` and `Board`, which add the id, and the table the column.
pub fn row(here: &Place) -> Event {
    event(ActionName::ListOpen, here)
}

pub fn edit(here: &Place) -> Event {
    event(ActionName::FormEdit, here)
}

/// From a list or a form: a new record of the same model.
pub fn new(here: &Place) -> Event {
    event(ActionName::FormNew, here)
}

pub fn save(here: &Place) -> Event {
    event(ActionName::FormSave, here)
}

pub fn discard(here: &Place) -> Event {
    event(ActionName::FormDiscard, here)
}

/// For a field of the record.
pub fn change(here: &Place, field: &str) -> Event {
    event(ActionName::FormChange, here).with("field", &field.to_string())
}

/// For `LineItems`, which adds the row, the cell and the kind of change. The x2many is `lines`, since the component uses
/// `field` for the cell.
pub fn change_lines(here: &Place, field: &str) -> Event {
    event(ActionName::FormChange, here).with("lines", &field.to_string())
}

/// For `RelatedLine`, which adds the id.
pub fn related(here: &Place) -> Event {
    event(ActionName::RelatedOpen, here)
}

/// For a button on a form, and for `StageTrack`, which adds the value.
pub fn run(here: &Place, action: &str) -> Event {
    event(ActionName::RecordAction, here).with("action", &action.to_string())
}

/// For a button below the selected rows of a list. The same as `run`: the rows come with the state of the list.
pub fn run_rows(here: &Place, action: &str) -> Event {
    run(here, action)
}

/// For `WorkQueue`, which adds the id and the action.
pub fn run_queue(queue: &str) -> Event {
    event(ActionName::RecordAction, &Place::Home).with("queue", &queue.to_string())
}

/// The value that comes with a "yes" to the question of an action.
pub const YES: &str = "yes";

/// Runs the action of a queue on this record after the question was answered.
pub fn answer_queue(queue: &str, id: i64, action: &str) -> Event {
    run_queue(queue)
        .with("id", &id.to_string())
        .with("action", &action.to_string())
        .with("value", &YES.to_string())
}

/// For `Board`, which adds the card and the columns.
pub fn card(here: &Place) -> Event {
    event(ActionName::BoardMove, here)
}

/// For `Gantt` and `Calendar`, which add the record and its days before and after.
pub fn days(here: &Place) -> Event {
    event(ActionName::DaysMove, here)
}

/// Moves the card after the question of its action was answered. The dialog has no data of the list, so `here` has to be
/// complete.
pub fn answer_card(here: &Place, moved: &Move) -> Event {
    let after = moved.after.map(|id| id.to_string()).unwrap_or_default();
    Event::new(ActionName::BoardMove)
        .with("here", here)
        .with("id", &moved.card.to_string())
        .with("from", &moved.from)
        .with("to", &moved.to)
        .with("after", &after)
        .with("value", &YES.to_string())
}

/// `dialog` is the number that `Desk::open_dialog` gave.
pub fn submit(here: &Place, dialog: &str, action: &str) -> Event {
    event(ActionName::DialogSubmit, here)
        .with("dialog", &dialog.to_string())
        .with("action", &action.to_string())
}

pub fn close_dialog() -> Event {
    Event::new(ActionName::DialogClose)
}

/// For the command line, which adds the id: the address to go to.
pub fn command() -> Event {
    Event::new(ActionName::CommandRun)
}

/// For `Timeline`, which adds the text.
pub fn post(here: &Place) -> Event {
    event(ActionName::LogPost, here)
}

/// Opens the questions for something to do about the document.
pub fn new_todo(here: &Place) -> Event {
    event(ActionName::TodoNew, here)
}

pub const DONE: &str = "done";
const DROPPED: &str = "dropped";

/// For `Todos` and `WorkQueue`, which add the id and `action`: `done` or `dropped`.
pub fn close_todo(here: &Place) -> Event {
    event(ActionName::TodoClose, here)
}

/// For `Followers`, which adds `on`.
pub fn follow(here: &Place) -> Event {
    event(ActionName::FollowSet, here)
}

pub const SEEN: &str = "seen";

/// For the `WorkQueue` of the news, which adds the id.
pub fn see_news() -> Event {
    event(ActionName::NewsSeen, &Place::Home)
}

/// For `Drafts`, which adds the text.
pub fn ask_draft(here: &Place) -> Event {
    event(ActionName::DraftAsk, here)
}

/// For `Drafts`, which adds the id.
pub fn drop_draft(here: &Place) -> Event {
    event(ActionName::DraftDrop, here)
}

/// For `Timeline`, which adds the id of the entry and `how`: `sent` or `again`.
pub fn settle(here: &Place) -> Event {
    event(ActionName::MessageSettle, here)
}

/// For `LoginCard`, which adds the login and the password.
pub fn login() -> Event {
    Event::new(ActionName::AuthLogin)
}

/// The same in a dialog above a screen that stays.
pub fn login_again() -> Event {
    login().with("again", &true)
}

pub fn logout() -> Event {
    Event::new(ActionName::AuthLogout)
}

impl Act {
    pub fn start() -> Act {
        Act {
            here: Place::Home,
            what: What::Start,
        }
    }

    /// `context` is what the event carried, with the keys that the component has added.
    pub fn read(name: &str, context: &Json) -> Res<Act> {
        let name = ActionName::parse(name)
            .ok_or_else(|| Error::Invalid("알 수 없는 행동입니다.".to_string()))?;
        let here = match context.get("here") {
            Some(_) => located(context)?,
            None => Place::Home,
        };
        let what = match name {
            ActionName::NavOpen => go_to(context.str("location")?),
            ActionName::CommandRun => go_to(context.str("id")?),
            ActionName::ListQuery if context.get("pick").is_some() => What::Pick {
                category: text(context, "category"),
                series: text(context, "series"),
            },
            ActionName::ListQuery if context.get("set").is_some() => {
                What::Answer(read_pairs(context.str("set")?)?)
            }
            ActionName::ListQuery => What::Query,
            ActionName::ListView => {
                let mode = Mode::parse(context.str("view")?);
                What::View(mode.ok_or_else(malformed)?)
            }
            ActionName::ListOpen => What::Row {
                id: text(context, "id"),
                cell: text(context, "field"),
            },
            ActionName::FormEdit => What::Edit,
            ActionName::FormNew => What::New,
            ActionName::FormSave => What::Save,
            ActionName::FormDiscard => What::Discard,
            ActionName::FormChange => What::Change(change_of(context)),
            ActionName::RecordAction => What::Run(run_of(&here, context)?),
            ActionName::BoardMove => What::Move(Move {
                card: record_id(context.str("id")?)?,
                from: text(context, "from"),
                to: text(context, "to"),
                after: match context.str("after")? {
                    "" => None,
                    id => Some(record_id(id)?),
                },
                is_confirmed: text(context, "value") == YES,
            }),
            ActionName::DaysMove => What::MoveDays(MoveDays {
                id: record_id(context.str("id")?)?,
                from: Days {
                    start: day(context, "fromStart")?,
                    end: day(context, "fromEnd")?,
                },
                to: Days {
                    start: day(context, "start")?,
                    end: day(context, "end")?,
                },
            }),
            ActionName::DialogSubmit => What::Submit {
                dialog: text(context, "dialog"),
                action: text(context, "action"),
            },
            ActionName::DialogClose => What::CloseDialog,
            ActionName::LogPost => What::Post(text(context, "text")),
            ActionName::MessageSettle => decision(context)?,
            ActionName::TodoNew => What::NewTodo,
            ActionName::TodoClose => What::CloseTodo {
                id: record_id(context.str("id")?)?,
                how: match context.str("action")? {
                    DONE => Close::Done,
                    DROPPED => Close::Dropped,
                    _ => return Err(malformed()),
                },
            },
            ActionName::RelatedOpen => What::Related(text(context, "id")),
            ActionName::FollowSet => What::Follow(
                context
                    .get("on")
                    .and_then(Json::as_bool)
                    .ok_or_else(malformed)?,
            ),
            ActionName::NewsSeen => What::SeeNews(record_id(context.str("id")?)?),
            ActionName::DraftAsk => What::AskDraft(text(context, "text")),
            ActionName::DraftDrop => What::DropDraft(record_id(context.str("id")?)?),
            ActionName::AuthLogin => What::Login(Login {
                login: text(context, "login"),
                password: text(context, "password"),
                is_again: context.get("again").is_some(),
            }),
            ActionName::AuthLogout => What::Logout,
        };
        Ok(Act { here, what })
    }
}

fn go_to(location: &str) -> What {
    match Place::parse(location) {
        Ok(place) => What::Go(place),
        Err(_) => What::Lost,
    }
}

/// `here`, with the choices that the user has made on the screen since it was built.
fn located(context: &Json) -> Res<Place> {
    let mut here = Place::parse(context.str("here")?)?;
    if let Place::List(list) = &mut here
        && let Some(state) = context.get("list")
    {
        list.query = ListQuery {
            words: text(state, "words"),
            facets: Some(texts(state, "facets")),
            group: text(state, "group"),
            sort: text(state, "sort"),
            offset: usize::try_from(state.int("offset").unwrap_or(0)).unwrap_or(0),
            open: texts(state, "open"),
            mode: list.query.mode,
            kept: std::mem::take(&mut list.query.kept),
        };
    }
    if let Place::Report(report) = &mut here
        && let Some(answers) = context.get("answers").and_then(|it| it.as_obj())
    {
        report.params = answers
            .iter()
            .map(|(name, value)| (name.clone(), plain(value)))
            .collect();
    }
    Ok(here)
}

fn change_of(context: &Json) -> Change {
    let lines = text(context, "lines");
    if lines.is_empty() {
        return Change {
            field: text(context, "field"),
            ..Change::default()
        };
    }
    Change {
        field: lines,
        row: text(context, "row"),
        cell: text(context, "field"),
        op: text(context, "op"),
    }
}

fn run_of(here: &Place, context: &Json) -> Res<Run> {
    let queue = text(context, "queue");
    let on = if !queue.is_empty() {
        Target::Queue {
            queue,
            id: record_id(context.str("id")?)?,
        }
    } else if matches!(here, Place::List(_)) {
        let state = context.get("list").ok_or_else(malformed)?;
        let rows: Res<Vec<i64>> = texts(state, "selection")
            .iter()
            .map(|id| record_id(id))
            .collect();
        Target::Rows(rows?)
    } else {
        Target::Record
    };
    Ok(Run {
        on,
        action: text(context, "action"),
        value: text(context, "value"),
    })
}

/// An answer as it stands in the address of a report.
fn plain(value: &Json) -> String {
    match value {
        Json::Str(text) => text.clone(),
        Json::Bool(true) => "true".to_string(),
        Json::Obj(_) => text(value, "id"),
        Json::Arr(items) => {
            let ids: Vec<String> = items.iter().map(|item| text(item, "id")).collect();
            ids.join(",")
        }
        _ => String::new(),
    }
}

fn text(from: &Json, key: &str) -> String {
    let found = from.get(key).and_then(|value| value.as_str());
    found.unwrap_or("").to_string()
}

/// `None` if it is empty, which means that there is no day.
fn day(from: &Json, key: &str) -> Res<Option<Date>> {
    match text(from, key).as_str() {
        "" => Ok(None),
        day => Date::parse(day).map(Some).map_err(|_| malformed()),
    }
}

fn texts(from: &Json, key: &str) -> Vec<String> {
    let found = from.get(key).and_then(|value| value.as_arr());
    found
        .unwrap_or(&[])
        .iter()
        .filter_map(|value| value.as_str().map(|text| text.to_string()))
        .collect()
}

fn malformed() -> Error {
    Error::Invalid("요청의 모양이 맞지 않습니다.".to_string())
}

/// What is said about a letter or an answer in the history.
fn decision(context: &Json) -> Res<What> {
    let entry = text(context, "id");
    Ok(match context.str("how")? {
        "sent" => What::Settle {
            entry,
            how: Settle::Sent,
        },
        "again" => What::Settle {
            entry,
            how: Settle::Again,
        },
        "keep" => What::Decide {
            entry,
            how: Decide::Keep,
        },
        "drop" => What::Decide {
            entry,
            how: Decide::Drop,
        },
        _ => return Err(Error::Invalid("모르는 결정입니다.".to_string())),
    })
}
