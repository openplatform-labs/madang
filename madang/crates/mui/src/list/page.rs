//! The screen of a list: its frame, and the data in it. The data also goes to a list that is there already, so the
//! search field keeps what is being typed.

use crate::a2ui::{
    ActionButton, At, Board, Calendar, Chart, Column, Crumb, DataTable, Facet, FilterBar, Gantt,
    Icon, Id, Mode, PageHeader, SelectOption, SurfaceId, TableRow, Ui, Variant, Wire,
};
use crate::ask::Ask;
use crate::extras;
use crate::list::chosen::{Chosen, groupings, modes, offers};
use crate::list::period::way_label;
use crate::list::{board, calendar, chart, days, facets, gantt, paging, table};
use crate::place::{ListPlace, ListQuery, Place};
use crate::reply::{Page, Reply};
use crate::screen::may_visit;
use crate::spot::spot;
use crate::views::ListView;
use crate::{act, button, paths};
use mbase::{Json, Res};
use mkernel::{Access, Tx};

/// The search field has no room for the names of more fields.
const SEARCH_WORDS: usize = 3;

/// The line under the title.
fn note_at() -> At<String> {
    At::new("/note")
}

fn empty_at() -> At<String> {
    At::new("/empty")
}

/// Values with their places in the data model of `main`.
#[derive(Debug, Default)]
struct Data(Vec<(At<Json>, Json)>);

impl Data {
    fn put<T: Wire>(&mut self, at: &At<T>, value: &T) {
        self.0.push((At::new(at.path()), value.json()));
    }

    fn clear<T>(&mut self, at: &At<T>) {
        self.0.push((At::new(at.path()), Json::Null));
    }
}

/// Builds the screen.
pub fn show(ask: &Ask, tx: &mut Tx, reply: &mut Reply, mut list: Chosen<'_>) -> Res<()> {
    let data = data(ask, tx, &mut list)?;
    let mut ui = Ui::new();
    for (at, value) in data.0 {
        if !value.is_null() {
            ui.put(at, value);
        }
    }
    let here = with_state(&list);
    let header = header(ask, tx, &mut ui, &list, &here)?;
    let filter = filter(tx, &mut ui, &list, &here)?;
    let content = match list.mode() {
        Mode::Table => table_of(ask, tx, &mut ui, &list, &here)?,
        Mode::Board => board_of(ask, tx, &mut ui, &list, &here)?,
        Mode::Chart => chart_of(tx, &mut ui, &list, &here)?,
        Mode::Gantt => gantt_of(ask, tx, &mut ui, &list, &here)?,
        Mode::Calendar => calendar_of(ask, tx, &mut ui, &list, &here)?,
    };
    reply.page(Page {
        place: list.place(),
        title: list.view.title.clone(),
        active: list.view.key.clone(),
        surface: ui.surface(SurfaceId::Main, Column::new(vec![header, filter, content])),
    });
    Ok(())
}

/// Changes what the screen shows.
pub fn update(ask: &Ask, tx: &mut Tx, reply: &mut Reply, mut list: Chosen<'_>) -> Res<()> {
    for (at, value) in data(ask, tx, &mut list)?.0 {
        reply.set(&at, &value);
    }
    reply.set_shell(&paths::location(), &list.place().location());
    Ok(())
}

/// What an event says about the list. The rest of the choices comes with it from the data model.
fn with_state(list: &Chosen) -> Place {
    Place::List(ListPlace {
        key: list.view.key.clone(),
        query: ListQuery {
            mode: list.query.mode,
            kept: list.query.kept.clone(),
            ..ListQuery::default()
        },
    })
}

/// Everything that depends on the records. The offset may turn out smaller than asked for.
fn data(ask: &Ask, tx: &mut Tx, list: &mut Chosen) -> Res<Data> {
    let (view, matches) = (list.view, &list.matches);
    let mut data = Data::default();
    let mut notes: Vec<String> = Vec::new();
    notes.extend(list.kept.as_ref().map(|kept| kept.title.clone()));
    match list.mode() {
        Mode::Table => {
            // Right after the count, the totals don't have to look for the matches again.
            let total = if list.query.group.is_empty() {
                let page = paging::page(tx, view, &list.query, matches)?;
                data.put(&paths::totals(), &table::totals(tx, view, matches)?);
                let rows = table::rows(ask, tx, view, &page.ids)?;
                data.clear(&paths::groups());
                data.put(&paths::rows(), &rows);
                list.query.offset = page.offset;
                page.total
            } else {
                let groups = table::groups(ask, tx, view, &list.query, matches)?;
                if groups.is_cut {
                    let shown = groups.groups.len();
                    notes.push(format!("묶음이 많아 처음 {shown}개만 보입니다."));
                }
                data.put(&paths::groups(), &groups.groups);
                data.put::<Vec<TableRow>>(&paths::rows(), &Vec::new());
                data.put(&paths::totals(), &table::totals(tx, view, matches)?);
                list.query.offset = 0;
                groups.total
            };
            data.put(&paths::total_count(), &total);
        }
        Mode::Board => {
            if let Some(board) = &view.board {
                let shown = board::shown(ask, tx, list, board)?;
                notes.extend(shown.note);
                data.put(&paths::board(), &shown.columns);
            }
        }
        Mode::Chart => {
            if let Some(chart) = &view.chart {
                let shown = chart::shown(tx, view, chart, matches)?;
                notes.extend(shown.note);
                data.put(&paths::chart(), &shown.data);
            }
        }
        Mode::Gantt => {
            if let Some(gantt) = &view.gantt {
                let shown = gantt::shown(ask, tx, view, gantt, matches)?;
                notes.extend(shown.note);
                data.put(&paths::gantt(), &shown.data);
            }
        }
        Mode::Calendar => {
            if let Some(calendar) = &view.calendar {
                let shown = calendar::shown(ask, tx, view, calendar, matches)?;
                notes.extend(shown.note);
                data.put(&paths::calendar(), &shown.data);
            }
        }
    }
    data.put(&note_at(), &notes.join(" · "));
    data.put(&empty_at(), &empty_text(tx, list)?);
    data.put(&paths::list_offset(), &list.query.offset);
    data.put(&paths::list_open(), &list.query.open);
    data.put(&paths::list_selection(), &Vec::new());
    Ok(data)
}

/// A list that is empty without any condition says so, although some conditions may be on from the start.
fn empty_text(tx: &mut Tx, list: &Chosen) -> Res<String> {
    if list.is_narrowed() {
        let every = facets::trusted(tx, list.view, &[])?;
        if tx.find(&list.view.model, every)?.is_some() {
            return Ok("조건에 맞는 것이 없습니다. 조건을 바꾸거나 지워 보십시오.".to_string());
        }
    }
    Ok(list.view.empty.clone())
}

fn header(ask: &Ask, tx: &mut Tx, ui: &mut Ui, list: &Chosen, here: &Place) -> Res<Id> {
    let view = list.view;
    let mut header = PageHeader::new(view.title.as_str()).note(note_at());
    if let Some(kept) = &list.kept {
        let back = back(ask, tx, view, &kept.from)?;
        header = header.crumbs(ui.put(At::new("/crumbs"), vec![back]));
    }
    if let Some(label) = &view.new_button
        && ask
            .views
            .form(&view.model)
            .is_ok_and(|form| form.can_create)
        && tx.may(&view.model, Access::Create)?
    {
        let new = ActionButton::new(label.as_str(), act::new(here))
            .icon(Icon::Plus)
            .variant(Variant::Primary);
        header = header.primary(ui.add("new", new));
    }
    Ok(ui.add("header", header))
}

/// The way back to where the condition came from, such as the report whose figure this is. The whole list if that is
/// nowhere to go.
fn back(ask: &Ask, tx: &mut Tx, view: &ListView, from: &Place) -> Res<Crumb> {
    let label = match from {
        _ if !may_visit(ask, tx, from)? => None,
        Place::Report(place) => Some(ask.views.report(&place.key)?.title.clone()),
        Place::Form(place) => match place.id {
            Some(id) => Some(tx.label(&place.model, id)?),
            None => None,
        },
        Place::List(place) => Some(ask.views.list(&place.key)?.title.clone()),
        Place::Home => None,
    };
    Ok(match label {
        Some(label) => Crumb {
            label,
            location: from.location(),
        },
        None => Crumb {
            label: view.title.clone(),
            location: Place::list(&view.key).location(),
        },
    })
}

fn filter(tx: &mut Tx, ui: &mut Ui, list: &Chosen, here: &Place) -> Res<Id> {
    let (view, query) = (list.view, &list.query);
    let words = ui.put(paths::list_words(), query.words.clone());
    let mut bar = FilterBar::new(words, act::query(here))
        .facets(ui.put(paths::facets(), shown_facets(tx, view)?))
        .selected(ui.put(paths::list_facets(), list.facets.clone()))
        .offset(paths::list_offset())
        .views(modes(tx, view)?)
        .view(list.mode())
        .on_view(act::view(here));
    let places = searched(tx, view)?;
    if !places.is_empty() {
        bar = bar.placeholder(places.as_str());
    }
    let mut options = Vec::new();
    match list.mode() {
        Mode::Table => options = grouping_options(tx, view)?,
        // The board of the list is there without any.
        Mode::Board => {
            for extra in extras::choices(tx, &view.model)? {
                options.push(SelectOption {
                    value: extras::key(&extra),
                    label: extra.name,
                    tone: None,
                });
            }
        }
        _ => {}
    }
    if !options.is_empty() {
        bar = bar
            .group_options(ui.put(At::new("/groupings"), options))
            .group_by(paths::list_group());
    }
    ui.put(paths::list_group(), query.group.clone());
    ui.put(paths::list_sort(), query.sort.clone());
    Ok(ui.add("filter", bar))
}

fn shown_facets(tx: &mut Tx, view: &ListView) -> Res<Vec<Facet>> {
    let mut shown = Vec::new();
    for choice in facets::choices(tx, view)? {
        if choice.is_open() || offers(tx, view, &choice.id)? {
            shown.push(Facet {
                id: choice.id,
                label: choice.label,
                group: choice.group,
                count: None,
            });
        }
    }
    Ok(shown)
}

/// Where the words are looked for: `번호, 고객`, by the names of the columns if they are there. The name of a customer is
/// just the customer. Empty if the user sees none of it.
fn searched(tx: &mut Tx, view: &ListView) -> Res<String> {
    let mut labels: Vec<&str> = Vec::new();
    for path in tx.registry().model(&view.model)?.search_by() {
        if tx.may_see(&view.model, path)? {
            let first = path.split('.').next().unwrap_or(path);
            let field = spot(tx.registry(), &view.model, first)?.field;
            let column = view.columns.iter().find(|column| column.path == *path);
            let label = match column {
                Some(column) if !column.label.is_empty() => &column.label,
                _ => &field.label,
            };
            if !labels.contains(&label.as_str()) {
                labels.push(label);
            }
        }
    }
    if !tx.extras(&view.model)?.is_empty() {
        labels.push(extras::SECTION);
    }
    let more = if labels.len() > SEARCH_WORDS {
        " 등"
    } else {
        ""
    };
    labels.truncate(SEARCH_WORDS);
    Ok(format!("{}{more}", labels.join(", ")))
}

fn grouping_options(tx: &mut Tx, view: &ListView) -> Res<Vec<SelectOption>> {
    let mut options = Vec::new();
    for text in groupings(tx, view)? {
        let label = match extras::grouped(tx, &view.model, &text)? {
            Some(extra) => extra.name,
            None => way_label(tx.registry(), &view.model, &text)?,
        };
        options.push(SelectOption {
            value: text,
            label,
            tone: None,
        });
    }
    Ok(options)
}

fn table_of(ask: &Ask, tx: &mut Tx, ui: &mut Ui, list: &Chosen, here: &Place) -> Res<Id> {
    let view = list.view;
    let mut bulk = Vec::new();
    let model = tx.registry().model(&view.model)?;
    for name in &view.bulk {
        if let Some(action) = model.action(name)
            && tx.may_use(&view.model, name)?
        {
            let button = button::action(ask.views, &view.model, action, act::run_rows(here, name));
            bulk.push(ui.add(name, button));
        }
    }
    let mut table = DataTable::new(table::columns(ask.views, tx, view)?)
        .rows(paths::rows())
        .groups(paths::groups())
        .open_groups(paths::list_open())
        .totals(paths::totals())
        .sort(paths::list_sort())
        .offset(paths::list_offset())
        .limit(view.page_size)
        .total(paths::total_count())
        .empty_text(empty_at())
        .on_query(act::query(here));
    if !bulk.is_empty() {
        table = table
            .selectable(true)
            .selection(paths::list_selection())
            .bulk_actions(bulk);
    }
    if opens(ask, view) {
        table = table.on_open(act::row(here));
    }
    Ok(ui.add("table", table))
}

fn board_of(ask: &Ask, tx: &mut Tx, ui: &mut Ui, list: &Chosen, here: &Place) -> Res<Id> {
    let view = list.view;
    let mut board = Board::new(paths::board());
    if let Some(declared) = &view.board
        && board::can_move(tx, view, declared)?
    {
        board = board.can_move(true).on_move(act::card(here));
    }
    if ask.views.form(&view.model).is_ok() {
        board = board.on_open(act::row(here));
    }
    Ok(ui.add("board", board))
}

fn gantt_of(ask: &Ask, tx: &mut Tx, ui: &mut Ui, list: &Chosen, here: &Place) -> Res<Id> {
    let view = list.view;
    let mut gantt = Gantt::new(paths::gantt()).empty_text(empty_at());
    if let Some(declared) = &view.gantt {
        gantt = gantt.aside(declared.sets_aside);
    }
    if days::can_move(tx, view, Mode::Gantt)? {
        gantt = gantt.can_move(true).on_move(act::days(here));
    }
    if opens(ask, view) {
        gantt = gantt.on_open(act::row(here));
    }
    Ok(ui.add("gantt", gantt))
}

fn calendar_of(ask: &Ask, tx: &mut Tx, ui: &mut Ui, list: &Chosen, here: &Place) -> Res<Id> {
    let view = list.view;
    let mut calendar = Calendar::new(paths::calendar()).empty_text(empty_at());
    if days::can_move(tx, view, Mode::Calendar)? {
        calendar = calendar.can_move(true).on_move(act::days(here));
    }
    if opens(ask, view) {
        calendar = calendar.on_open(act::row(here));
    }
    Ok(ui.add("calendar", calendar))
}

/// Whether something opens for a row.
fn opens(ask: &Ask, view: &ListView) -> bool {
    ask.views.form(&view.model).is_ok() || !view.opens.is_empty()
}

fn chart_of(tx: &mut Tx, ui: &mut Ui, list: &Chosen, here: &Place) -> Res<Id> {
    let Some(declared) = &list.view.chart else {
        return Ok(ui.add("chart", Column::new(Vec::new())));
    };
    let title = chart::title(tx, list.view, declared)?;
    let chart = Chart::new(declared.kind, title.as_str(), paths::chart())
        .stacked(declared.is_stacked)
        .empty_text(empty_at())
        .on_select(act::pick(here));
    Ok(ui.add("chart", chart))
}
