//! The top of a form: title, amount, state line, buttons and warnings.

use super::draft::is_locked;
use crate::a2ui::{
    ActionButton, At, BadgeValue, Crumb, Fact, Icon, Id, Notice, PageHeader, Stage, Tone, Ui,
    Variant,
};
use crate::ask::Ask;
use crate::place::{FormPlace, Place};
use crate::screen::may_visit;
use crate::spot::{Spot, options, spot, target};
use crate::views::{FormView, ListView, Track};
use crate::{act, button, format, list, paths};
use mbase::Res;
use mkernel::{Access, Action, Kind, Tx, Vals};

/// More states than this are no line of work.
const MAX_STAGES: usize = 30;

/// What every record can do. No action of a module has an `@`.
pub const COPY: &str = "@copy";
pub const DELETE: &str = "@delete";
pub const ARCHIVE: &str = "@archive";
pub const RESTORE: &str = "@restore";

/// The actions that the user can run now.
#[derive(Debug, Clone, Default)]
pub struct Buttons<'r> {
    /// The first of `FormView::next`.
    pub primary: Option<&'r Action>,
    /// The others of `FormView::next`, then the rest of the model.
    pub others: Vec<&'r Action>,
}

/// See `FormView::next`.
pub fn buttons<'r>(tx: &mut Tx<'r>, view: &FormView, id: i64) -> Res<Buttons<'r>> {
    let mut offered: Vec<&Action> = tx.actions(&view.model, id)?;
    offered.retain(|action| !is_of_track(view, action));
    for (name, when) in &view.hidden {
        if tx.sudo(|tx| tx.matches(&view.model, id, when))? {
            offered.retain(|action| action.name != *name);
        }
    }
    let mut found = Buttons::default();
    for next in &view.next {
        let Some(action) = offered.iter().find(|action| action.name == next.action) else {
            continue;
        };
        let is_next = tx.sudo(|tx| tx.matches(&view.model, id, &next.when))?;
        if is_next && found.primary.is_none() {
            found.primary = Some(action);
        } else {
            found.others.push(action);
        }
    }
    let is_new = |action: &&Action| !view.next.iter().any(|next| next.action == action.name);
    found.others.extend(offered.iter().copied().filter(is_new));
    Ok(found)
}

/// The state line runs this one, with the state that was pressed.
pub fn is_of_track(view: &FormView, action: &Action) -> bool {
    let track = view.track.as_ref();
    track.is_some_and(|track| track.action.as_ref() == Some(&action.name))
}

pub fn facts(ask: &Ask, tx: &mut Tx, view: &FormView, id: i64) -> Res<Vec<Fact>> {
    let mut facts = Vec::new();
    for path in &shown_facts(tx, view, id)? {
        let value = format::text(tx, &view.model, id, path)?;
        if value.is_empty() {
            continue;
        }
        facts.push(Fact {
            label: spot(tx.registry(), &view.model, path)?.field.label.clone(),
            value,
            location: link(ask, tx, &view.model, id, path)?,
        });
    }
    Ok(facts)
}

fn shown_facts(tx: &mut Tx, view: &FormView, id: i64) -> Res<Vec<String>> {
    let mut shown = Vec::new();
    for fact in &view.facts {
        if tx.sudo(|tx| tx.matches(&view.model, id, &fact.when))? {
            shown.push(fact.path.clone());
        }
    }
    Ok(shown)
}

/// The fields whose values stand in the header of a page to read.
pub fn told(tx: &mut Tx, view: &FormView, id: i64) -> Res<Vec<String>> {
    let track = view.track.as_ref().map(|track| track.field.clone());
    let amount = view.amount.as_ref().map(|(_, path)| path.clone());
    let mut told = vec![view.title.clone(), view.kind.clone()];
    told.extend(shown_facts(tx, view, id)?);
    told.extend(track.into_iter().chain(amount));
    let mut shown = Vec::new();
    for path in told {
        if !path.is_empty() && !format::text(tx, &view.model, id, &path)?.is_empty() {
            shown.push(path);
        }
    }
    Ok(shown)
}

/// The address of the record that a many2one leads to. Empty if there is none that the user could open.
pub fn link(ask: &Ask, tx: &mut Tx, model: &str, id: i64, path: &str) -> Res<String> {
    let at = spot(tx.registry(), model, path)?;
    if at.is_many || !matches!(at.field.kind, Kind::One { .. }) {
        return Ok(String::new());
    }
    let Some(found) = tx.sudo(|tx| tx.link(model, id, path))? else {
        return Ok(String::new());
    };
    location(ask, tx, target(at.field)?, found)
}

/// The address of a record that something names. Empty if its form is no place to go to.
pub fn location(ask: &Ask, tx: &mut Tx, model: &str, id: i64) -> Res<String> {
    let form = ask.views.forms.get(model);
    let place = Place::form(model, Some(id));
    let is_open = form.is_some_and(|view| view.has_links) && may_visit(ask, tx, &place)?;
    Ok(if is_open {
        place.location()
    } else {
        String::new()
    })
}

/// The place of the forms of a model, to which an id is added. Empty if they are no places to go to.
pub fn form_of(ask: &Ask, tx: &mut Tx, model: &str) -> Res<String> {
    let form = ask.views.forms.get(model);
    let is_open = form.is_some_and(|view| view.has_links) && tx.may(model, Access::Read)?;
    Ok(if is_open {
        format!("form/{model}")
    } else {
        String::new()
    })
}

/// The state line of a page to read. `None` where it would say nothing that the badge in the header doesn't: at the end
/// of the way, off it, and on a way of two states.
pub fn track_ahead(tx: &mut Tx, view: &FormView, id: i64) -> Res<Option<(Vec<Stage>, String)>> {
    let Some(line) = &view.track else {
        return Ok(None);
    };
    let (stages, current) = track(tx, view, line, id)?;
    let way: Vec<&Stage> = stages.iter().filter(|stage| !stage.off).collect();
    let is_ahead = way.len() > 2
        && way.iter().any(|stage| stage.value == current)
        && way.last().is_some_and(|stage| stage.value != current);
    Ok((line.action.is_some() || is_ahead).then_some((stages, current)))
}

/// The states in their order, and the current one.
fn track(tx: &mut Tx, view: &FormView, track: &Track, id: i64) -> Res<(Vec<Stage>, String)> {
    let at = spot(tx.registry(), &view.model, &track.field)?;
    if let Kind::One { .. } = at.field.kind {
        return stages(tx, view, track, at, id);
    }
    let current = tx.text(&view.model, id, &track.field)?;
    let stages = options(at.field)
        .iter()
        .filter(|(value, _)| *value == current || !track.skipped.contains(value))
        .map(|(value, label)| Stage {
            value: value.clone(),
            label: label.clone(),
            off: track.off.contains(value),
        })
        .collect();
    Ok((stages, current))
}

/// The records that the field may choose, such as the stages of a team.
fn stages(
    tx: &mut Tx,
    view: &FormView,
    track: &Track,
    at: Spot<'_>,
    id: i64,
) -> Res<(Vec<Stage>, String)> {
    let to = target(at.field)?;
    let current = tx.link(&view.model, id, &track.field)?;
    let mut form = Vals::new();
    for path in super::search::paths_of_this(at.field) {
        form.put(&path, tx.sudo(|tx| tx.get(&view.model, id, &path))?);
    }
    let mut found = if track.field.contains('.') || !tx.may(to, Access::Read)? {
        Vec::new()
    } else {
        tx.pick(&view.model, &track.field, &form, "", MAX_STAGES)?
    };
    if let Some(current) = current
        && !found.iter().any(|(id, _)| *id == current)
    {
        found.push((current, tx.link_label(&view.model, id, &track.field)?));
    }
    let stages = found
        .into_iter()
        .map(|(id, label)| Stage {
            value: id.to_string(),
            label,
            off: false,
        })
        .collect();
    let current = current.map(|id| id.to_string()).unwrap_or_default();
    Ok((stages, current))
}

/// The list that a form belongs to: the one it was opened from as long as the record is in it, or the first one of the
/// model that has it. A quotation from the list of quotations is among the orders once it is confirmed.
pub fn home_list<'v>(ask: &Ask<'v>, tx: &mut Tx, place: &FormPlace) -> Res<Option<&'v ListView>> {
    let from = ask.views.list(&place.list).ok();
    let others = ask.views.lists.iter();
    let others = others.filter(|view| view.model == place.model);
    let mut first = None;
    for view in from.into_iter().chain(others) {
        if !list::may_see(tx, view)? {
            continue;
        }
        if has(tx, view, place)? {
            return Ok(Some(view));
        }
        first = first.or(Some(view));
    }
    Ok(first)
}

fn has(tx: &mut Tx, view: &ListView, place: &FormPlace) -> Res<bool> {
    match place.id {
        Some(id) if view.model == place.model => {
            tx.sudo(|tx| tx.matches(&view.model, id, &view.only))
        }
        _ => Ok(true),
    }
}

/// The kind of document, such as "견적".
pub fn kind(tx: &mut Tx, view: &FormView, id: i64) -> Res<String> {
    let kind = if view.kind.is_empty() {
        String::new()
    } else {
        format::text(tx, &view.model, id, &view.kind)?
    };
    Ok(if kind.is_empty() {
        tx.registry().model(&view.model)?.label.clone()
    } else {
        kind
    })
}

pub fn title(tx: &mut Tx, view: &FormView, id: i64) -> Res<String> {
    let title = if view.title.is_empty() {
        String::new()
    } else {
        format::text(tx, &view.model, id, &view.title)?
    };
    if title.is_empty() {
        tx.label(&view.model, id)
    } else {
        Ok(title)
    }
}

/// The title next to the state: "가온상사 초안" is only "가온상사" there.
pub fn title_beside<'t>(title: &'t str, state: &str) -> &'t str {
    match title.strip_suffix(state) {
        Some(rest) if !state.is_empty() && !rest.trim().is_empty() => rest.trim(),
        _ => title,
    }
}

/// The header of a saved record.
pub fn of_record(
    ask: &Ask,
    tx: &mut Tx,
    ui: &mut Ui,
    view: &FormView,
    place: &FormPlace,
    id: i64,
    is_editing: bool,
) -> Res<Id> {
    let here = Place::Form(place.clone());
    let badge = match &view.track {
        Some(track) => state(ask, tx, view, track, id)?.unwrap_or_default(),
        None => BadgeValue::default(),
    };
    let title = title(tx, view, id)?;
    let title = title_beside(&title, &badge.text).to_string();
    let kind = kind(tx, view, id)?;
    let shown_kind = if title == kind { "" } else { kind.as_str() };
    let shown_kind = ui.put(At::new("/kind"), shown_kind.to_string());
    let title = if is_editing {
        format!("{title} 수정")
    } else {
        title
    };
    let mut header = PageHeader::new(ui.put(At::new("/title"), title)).kind(shown_kind);
    if let Some(crumbs) = crumbs(ask, tx, ui, place)? {
        header = header.crumbs(crumbs);
    }
    // "주문 S00013" is confirmed, or it would be "견적".
    if !badge.text.is_empty() && badge.text != kind {
        header = header.badge(ui.put(At::new("/badge"), badge));
    }
    if !is_editing {
        if let Some((label, path)) = &view.amount {
            let amount = format::text_unless_zero(tx, &view.model, id, path)?;
            if !amount.is_empty() {
                let amount = ui.put(At::new("/amount"), amount);
                header = header.amount(amount).amount_label(label.as_str());
            }
        }
        let facts = facts(ask, tx, view, id)?;
        header = header.facts(ui.put(At::new("/facts"), facts));
    }
    let mut buttons = buttons(tx, view, id)?;
    let mut actions = Vec::new();
    let can_edit =
        !is_editing && tx.may_record(&view.model, id, Access::Update)? && !is_locked(tx, view, id)?;
    // A record without states has no work ahead, so to edit is what most people came for.
    let mut edits_first = can_edit && buttons.primary.is_none() && view.track.is_none();
    if can_edit && tx.sudo(|tx| tx.matches(&view.model, id, &view.edit_first_when))? {
        edits_first = true;
        if let Some(later) = buttons.primary.take() {
            buttons.others.insert(0, later);
        }
    }
    if can_edit {
        let mut edit = ActionButton::new("수정", act::edit(&here)).icon(Icon::Edit);
        if edits_first {
            edit = edit.variant(Variant::Primary);
        }
        let edit = ui.add("edit", edit);
        if edits_first {
            header = header.primary(edit);
        } else {
            actions.push(edit);
        }
    }
    if let Some(action) = buttons.primary {
        let event = act::run(&here, &action.name);
        let mut look = button::of_record(ask.views, tx, &view.model, id, action, event)?;
        if !is_editing {
            look = look.variant(Variant::Primary);
        }
        let first = ui.add(&format!("run_{}", action.name), look);
        if is_editing {
            // "저장" is the one that stands out.
            actions.push(first);
        } else {
            header = header.primary(first);
        }
    }
    for action in buttons.others {
        let event = act::run(&here, &action.name);
        let look = button::of_record(ask.views, tx, &view.model, id, action, event)?;
        actions.push(ui.add(&format!("run_{}", action.name), look));
    }
    if !is_editing {
        actions.extend(record_buttons(tx, ui, view, &here, id)?);
    }
    Ok(ui.add("header", header.actions(actions)))
}

/// What the field of the state line says.
pub fn state(
    ask: &Ask,
    tx: &mut Tx,
    view: &FormView,
    track: &Track,
    id: i64,
) -> Res<Option<BadgeValue>> {
    let at = spot(tx.registry(), &view.model, &track.field)?;
    if matches!(at.field.kind, Kind::Choice(_)) {
        return format::badge(ask.views, tx, &view.model, id, &track.field);
    }
    let text = format::text(tx, &view.model, id, &track.field)?;
    if text.is_empty() {
        return Ok(None);
    }
    let tone = if is_finished(tx, view, id)? {
        Tone::Good
    } else {
        Tone::Neutral
    };
    Ok(Some(BadgeValue { text, tone }))
}

/// Records that somebody arranged, such as the stages of a sale, have no colours. But the end of the work looks the
/// same everywhere.
fn is_finished(tx: &mut Tx, view: &FormView, id: i64) -> Res<bool> {
    let mut own = view.steps.iter().filter(|step| step.path.is_empty());
    match own.next().and_then(|step| step.done_when.as_ref()) {
        Some(end) => tx.sudo(|tx| tx.matches(&view.model, id, end)),
        None => Ok(false),
    }
}

pub fn crumbs(
    ask: &Ask,
    tx: &mut Tx,
    ui: &mut Ui,
    place: &FormPlace,
) -> Res<Option<At<Vec<Crumb>>>> {
    let Some(list) = home_list(ask, tx, place)? else {
        return Ok(None);
    };
    let crumb = Crumb {
        label: list.title.clone(),
        location: Place::list(&list.key).location(),
    };
    Ok(Some(ui.put(At::new("/crumbs"), vec![crumb])))
}

/// Copy, archive and delete.
fn record_buttons(
    tx: &mut Tx,
    ui: &mut Ui,
    view: &FormView,
    here: &Place,
    id: i64,
) -> Res<Vec<Id>> {
    let mut found = Vec::new();
    for name in [COPY, ARCHIVE, RESTORE, DELETE] {
        if !may_run(tx, view, id, name)? {
            continue;
        }
        let event = act::run(here, name);
        let button = match name {
            COPY => ActionButton::new("복사", event).icon(Icon::Copy),
            ARCHIVE => ActionButton::new("보관", event)
                .icon(Icon::Archive)
                .confirm("보관할까요? 목록에는 더 나오지 않고, 언제든 되살릴 수 있습니다."),
            RESTORE => ActionButton::new("되살리기", event).icon(Icon::Undo),
            _ => ActionButton::new("삭제", event)
                .icon(Icon::Trash)
                .variant(Variant::Danger)
                .confirm("삭제할까요? 되돌릴 수 없습니다."),
        };
        found.push(ui.add(&name.replace('@', "run_"), button));
    }
    Ok(found)
}

/// Whether the user may do one of the things that every record can do.
pub fn may_run(tx: &mut Tx, view: &FormView, id: i64, name: &str) -> Res<bool> {
    let model = view.model.as_str();
    match name {
        // Not of a record that nobody could make, such as one that the program needs.
        COPY => Ok(view.can_copy
            && view.can_create
            && tx.registry().can_copy(model)?
            && tx.may_record(model, id, Access::Create)?),
        DELETE => Ok(view.can_delete && tx.may_record(model, id, Access::Delete)?),
        ARCHIVE | RESTORE => {
            let Ok(field) = tx.registry().field(model, "active") else {
                return Ok(false);
            };
            if field.kind != Kind::Bool || field.readonly || !tx.may_see(model, "active")? {
                return Ok(false);
            }
            let is_active = tx.flag(model, id, "active")?;
            Ok(is_active == (name == ARCHIVE)
                && tx.may_record(model, id, Access::Update)?
                && !is_locked(tx, view, id)?)
        }
        _ => Ok(false),
    }
}

/// The warnings of the view that hold now, each with the action that helps.
pub fn warnings(
    ask: &Ask,
    tx: &mut Tx,
    ui: &mut Ui,
    view: &FormView,
    place: &FormPlace,
    id: i64,
) -> Res<Vec<Id>> {
    let mut found = Vec::new();
    let offered = tx.actions(&view.model, id)?;
    for warning in &view.warnings {
        if !tx.sudo(|tx| tx.matches(&view.model, id, &warning.when))? {
            continue;
        }
        let mut notice = Notice::new(warning.text.as_str()).tone(warning.tone.as_str());
        let action = offered
            .iter()
            .find(|action| Some(&action.name) == warning.action.as_ref());
        if let Some(action) = action {
            let event = act::run(&Place::Form(place.clone()), &action.name);
            let look = button::of_record(ask.views, tx, &view.model, id, action, event)?;
            notice = notice.actions(vec![ui.add("help", look)]);
        }
        found.push(ui.add("warning", notice));
    }
    let model = tx.registry().model(&view.model)?;
    if model.has_field("active") && !tx.sudo(|tx| tx.flag(&view.model, id, "active"))? {
        let notice = Notice::new("보관되어 있어 목록에는 나오지 않습니다.");
        found.push(ui.add("archived", notice));
    }
    Ok(found)
}

/// A place for the messages of the server.
pub fn notice(ui: &mut Ui, text: &str) -> Id {
    let at = ui.put(paths::notice(), text.to_string());
    ui.add("notice", Notice::new(at).tone(Tone::Bad.as_str()))
}
