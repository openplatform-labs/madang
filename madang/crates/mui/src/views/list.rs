use super::inside::{Cursor, HasId, owned};
use crate::a2ui::{ChartKind, Mode, Tone};
use mbase::Res;
use mkernel::{Domain, Tx, Vals};

/// The button of a list that doesn't name its own. It doesn't say what it makes.
pub const NEW: &str = "새로 만들기";

/// A list of the records of one model. Every condition that a user can choose is a facet with an id; the browser never
/// sends a condition itself.
#[derive(Debug, Clone)]
pub struct ListView {
    /// `list/<key>` is its address. The model, unless `named` says otherwise.
    pub key: String,
    pub title: String,
    pub model: String,
    pub stage: String,
    pub groups: Vec<String>,
    /// What belongs to the list at all.
    pub only: Domain,
    pub columns: Vec<Column>,
    pub facets: Vec<Facet>,
    /// Paths that the list can be grouped by, with a period for dates: `date:month`.
    pub group_by: Vec<String>,
    /// As in `Query::order`. The model's own order if it is empty.
    pub sort: String,
    /// The facets that are on when the list opens from the rail.
    pub selected: Vec<String>,
    /// The facet whose count stands on the rail.
    pub todo: Option<String>,
    /// Rows in a tone, by the first condition that fits.
    pub marks: Vec<(Tone, Domain)>,
    /// Actions for the selected rows.
    pub bulk: Vec<String>,
    pub board: Option<BoardView>,
    pub chart: Option<ChartView>,
    pub gantt: Option<GanttView>,
    pub calendar: Option<CalendarView>,
    /// How the list opens. The table can always be chosen.
    pub mode: Mode,
    /// The label of the button for a new record. There is none if the user may not create one.
    pub new_button: Option<String>,
    /// Values of a record that is made from this list.
    pub defaults: Vals,
    /// What an empty list says.
    pub empty: String,
    pub page_size: usize,
    /// Whether the command line finds records of this list.
    pub is_searched: bool,
    /// The many2one whose record a row opens. The record of the row itself if it is empty.
    pub opens: String,
    pub(super) cursor: Cursor,
    pub(super) problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub path: String,
    /// The label of the field if it is empty.
    pub label: String,
    /// Shows the sum of all matches below the list, one for each currency.
    pub is_summed: bool,
    pub hides_narrow: bool,
    /// Shows a date as time left or overdue, for the records that fit. For the others it is just a date.
    pub due: Option<Domain>,
    /// Zero says nothing here, such as an amount still to be paid, and leaves the cell empty.
    pub hides_zero: bool,
    /// The column with the number that this is the unit of.
    pub unit_of: String,
}

/// A condition that a user can switch on. Facets of the same group are joined with "or", groups with "and".
#[derive(Debug, Clone)]
pub struct Facet {
    /// Lower case letters, digits, `_`, `:` and `.`; it stands in addresses.
    pub id: String,
    pub label: String,
    pub group: String,
    pub condition: Condition,
}

pub type ConditionFn = fn(&mut Tx) -> Res<Domain>;

#[derive(Debug, Clone)]
pub enum Condition {
    When(Domain),
    /// For a condition that depends on the day or the settings.
    Computed(ConditionFn),
    /// One facet for each option of a choice field: `state:draft`, `state:open`.
    Each(String),
}

/// Records as cards in the columns of a choice or many2one field.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardView {
    pub by: String,
    /// The label of the record if it is empty.
    pub title: String,
    pub second: String,
    pub amount: String,
    pub note: Vec<String>,
    pub badges: Vec<String>,
    /// An integer field that keeps the order of the cards.
    pub sequence: String,
    pub moves: Moves,
    /// Options that start folded.
    pub folded: Vec<String>,
    /// A boolean field of the record behind a many2one that says the same.
    pub fold_field: String,
}

/// What it means to move a card to another column.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Moves {
    #[default]
    Never,
    /// Writes the field.
    Write,
    /// Runs one action with the new value as `value`.
    Action(String),
    /// Runs the action of the column, as `(option, action)`. Other columns take no cards.
    Each(Vec<(String, String)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartView {
    pub kind: ChartKind,
    pub by: String,
    /// A second path. Each of its values becomes a series.
    pub series: Option<String>,
    /// The field that is added up. Without it, records are counted. Several currencies are never added up: each becomes
    /// a series of its own.
    pub sum: Option<String>,
    pub is_stacked: bool,
}

/// Records as bars between two dates, one on each line. With one of both days, the bar is that day.
#[derive(Debug, Clone, PartialEq)]
pub struct GanttView {
    /// Fields with the first and the last day. Both belong to the bar.
    pub start: String,
    pub end: String,
    /// The label of the record if it is empty.
    pub title: String,
    /// Lines with the same value stand together under it. They have to be sorted by it.
    pub group: String,
    /// As `ListView::sort`, and before it.
    pub sort: String,
    /// An integer that says how far a line is moved in, from 1.
    pub level: String,
    /// How much of it is done, from 0 to 100.
    pub percent: String,
    /// A boolean field: the bar covers those below it.
    pub sum: String,
    /// A boolean or a date that is there if somebody has chosen the day.
    pub fixed: String,
    /// Boolean fields whose labels stand beside the bar while they are true.
    pub badges: Vec<String>,
    /// What stands behind the bar, such as who does it.
    pub note: Vec<String>,
    /// A one2many and its many2one that names what has to be finished first.
    pub after: Option<(String, String)>,
    /// Gathers lines without a day beside the others. Where lines lie within each other they stay in their places.
    pub sets_aside: bool,
    /// Moving a bar writes the two fields, for those who may write them.
    pub can_move: bool,
}

/// Records on the days of a month. Those without a day are gathered beside it.
#[derive(Debug, Clone, PartialEq)]
pub struct CalendarView {
    /// A date field.
    pub on: String,
    /// The label of the record if it is empty.
    pub title: String,
    pub note: Vec<String>,
    pub badges: Vec<String>,
    /// Moving a record to another day writes the field, for those who may write it.
    pub can_move: bool,
}

impl CalendarView {
    pub fn on(field: &str) -> CalendarView {
        CalendarView {
            on: field.to_string(),
            title: String::new(),
            note: Vec::new(),
            badges: Vec::new(),
            can_move: false,
        }
    }

    pub fn title(mut self, path: &str) -> CalendarView {
        self.title = path.to_string();
        self
    }

    pub fn note(mut self, paths: &[&str]) -> CalendarView {
        self.note = owned(paths);
        self
    }

    pub fn badges(mut self, paths: &[&str]) -> CalendarView {
        self.badges = owned(paths);
        self
    }

    pub fn can_move(mut self) -> CalendarView {
        self.can_move = true;
        self
    }
}

impl GanttView {
    pub fn between(start: &str, end: &str) -> GanttView {
        GanttView {
            start: start.to_string(),
            end: end.to_string(),
            title: String::new(),
            group: String::new(),
            sort: String::new(),
            level: String::new(),
            percent: String::new(),
            sum: String::new(),
            fixed: String::new(),
            badges: Vec::new(),
            note: Vec::new(),
            after: None,
            sets_aside: false,
            can_move: false,
        }
    }

    pub fn title(mut self, path: &str) -> GanttView {
        self.title = path.to_string();
        self
    }

    pub fn group(mut self, path: &str) -> GanttView {
        self.group = path.to_string();
        self
    }

    pub fn sort(mut self, order: &str) -> GanttView {
        self.sort = order.to_string();
        self
    }

    pub fn note(mut self, paths: &[&str]) -> GanttView {
        self.note = owned(paths);
        self
    }

    pub fn sets_aside(mut self) -> GanttView {
        self.sets_aside = true;
        self
    }

    pub fn can_move(mut self) -> GanttView {
        self.can_move = true;
        self
    }

    pub fn level(mut self, field: &str) -> GanttView {
        self.level = field.to_string();
        self
    }

    pub fn percent(mut self, field: &str) -> GanttView {
        self.percent = field.to_string();
        self
    }

    pub fn sum(mut self, field: &str) -> GanttView {
        self.sum = field.to_string();
        self
    }

    pub fn fixed(mut self, field: &str) -> GanttView {
        self.fixed = field.to_string();
        self
    }

    pub fn badges(mut self, fields: &[&str]) -> GanttView {
        self.badges = owned(fields);
        self
    }

    pub fn after(mut self, links: &str, before: &str) -> GanttView {
        self.after = Some((links.to_string(), before.to_string()));
        self
    }
}

impl ListView {
    pub fn new(model: &str, title: &str) -> ListView {
        ListView {
            key: model.to_string(),
            title: title.to_string(),
            model: model.to_string(),
            stage: String::new(),
            groups: Vec::new(),
            only: Domain::All,
            columns: Vec::new(),
            facets: Vec::new(),
            group_by: Vec::new(),
            sort: String::new(),
            selected: Vec::new(),
            todo: None,
            marks: Vec::new(),
            bulk: Vec::new(),
            board: None,
            chart: None,
            gantt: None,
            calendar: None,
            mode: Mode::Table,
            new_button: Some(NEW.to_string()),
            defaults: Vals::new(),
            empty: "표시할 것이 없습니다.".to_string(),
            page_size: 40,
            is_searched: true,
            opens: String::new(),
            cursor: Cursor::default(),
            problems: Vec::new(),
        }
    }

    /// For the second list of a model, such as the quotations among the orders.
    pub fn named(mut self, key: &str) -> ListView {
        self.key = key.to_string();
        self
    }

    pub fn stage(mut self, stage: &str) -> ListView {
        self.stage = stage.to_string();
        self
    }

    /// Only these groups see the list. The rights to the model count in any case.
    pub fn groups(mut self, groups: &[&str]) -> ListView {
        self.groups = owned(groups);
        self
    }

    /// The condition may be on fields that the user can't see.
    pub fn only(mut self, condition: Domain) -> ListView {
        self.only = condition.trusted();
        self
    }

    /// The columns and facets that follow go behind this column or facet.
    pub fn after(mut self, name: &str) -> ListView {
        self.problems.extend(self.cursor.go(name));
        self
    }

    pub fn column(mut self, column: Column) -> ListView {
        self.cursor.insert(&mut self.columns, column);
        self
    }

    /// Columns with no options of their own.
    pub fn columns(mut self, paths: &[&str]) -> ListView {
        for path in paths {
            self = self.column(Column::new(path));
        }
        self
    }

    pub fn without_column(mut self, path: &str) -> ListView {
        self.columns.retain(|column| column.path != path);
        self
    }

    pub fn facet(mut self, facet: Facet) -> ListView {
        self.cursor.insert(&mut self.facets, facet);
        self
    }

    /// One facet for each option of a choice field, such as `state:draft`.
    pub fn facet_each(self, field: &str) -> ListView {
        self.facet(Facet {
            id: field.to_string(),
            label: String::new(),
            group: field.to_string(),
            condition: Condition::Each(field.to_string()),
        })
    }

    pub fn group_by(mut self, paths: &[&str]) -> ListView {
        self.group_by.extend(owned(paths));
        self
    }

    pub fn sort(mut self, order: &str) -> ListView {
        self.sort = order.to_string();
        self
    }

    pub fn selected(mut self, facets: &[&str]) -> ListView {
        self.selected = owned(facets);
        self
    }

    /// The facet with what waits. The rail counts it for those who can change these records or run a bulk action.
    pub fn todo(mut self, facet: &str) -> ListView {
        self.todo = Some(facet.to_string());
        self
    }

    pub fn mark(mut self, tone: Tone, condition: Domain) -> ListView {
        self.marks.push((tone, condition));
        self
    }

    pub fn bulk(mut self, action: &str) -> ListView {
        self.bulk.push(action.to_string());
        self
    }

    pub fn board(mut self, board: BoardView) -> ListView {
        self.board = Some(board);
        self
    }

    pub fn chart(mut self, chart: ChartView) -> ListView {
        self.chart = Some(chart);
        self
    }

    pub fn gantt(mut self, gantt: GanttView) -> ListView {
        self.gantt = Some(gantt);
        self
    }

    pub fn calendar(mut self, calendar: CalendarView) -> ListView {
        self.calendar = Some(calendar);
        self
    }

    pub fn opens_as(mut self, mode: Mode) -> ListView {
        self.mode = mode;
        self
    }

    pub fn new_button(mut self, label: &str) -> ListView {
        self.new_button = Some(label.to_string());
        self
    }

    pub fn no_new_button(mut self) -> ListView {
        self.new_button = None;
        self
    }

    pub fn defaults(mut self, values: Vals) -> ListView {
        self.defaults = values;
        self
    }

    pub fn empty(mut self, text: &str) -> ListView {
        self.empty = text.to_string();
        self
    }

    pub fn not_searched(mut self) -> ListView {
        self.is_searched = false;
        self
    }

    /// For rows that are a part of something, such as the lines of an entry: a row opens the record that this many2one
    /// names.
    pub fn opens(mut self, path: &str) -> ListView {
        self.opens = path.to_string();
        self
    }

    /// The ways to show the list, the table first.
    pub fn modes(&self) -> Vec<Mode> {
        let mut modes = vec![Mode::Table];
        if self.board.is_some() {
            modes.push(Mode::Board);
        }
        if self.chart.is_some() {
            modes.push(Mode::Chart);
        }
        if self.gantt.is_some() {
            modes.push(Mode::Gantt);
        }
        if self.calendar.is_some() {
            modes.push(Mode::Calendar);
        }
        modes
    }
}

impl Column {
    pub fn new(path: &str) -> Column {
        Column {
            path: path.to_string(),
            label: String::new(),
            is_summed: false,
            hides_narrow: false,
            due: None,
            hides_zero: false,
            unit_of: String::new(),
        }
    }

    /// On a telephone it stands behind the number in that column, and not at all without one.
    pub fn unit_of(mut self, number: &str) -> Column {
        self.unit_of = number.to_string();
        self
    }

    pub fn label(mut self, label: &str) -> Column {
        self.label = label.to_string();
        self
    }

    pub fn sum(mut self) -> Column {
        self.is_summed = true;
        self
    }

    pub fn hide_narrow(mut self) -> Column {
        self.hides_narrow = true;
        self
    }

    pub fn due(self) -> Column {
        self.due_while(Domain::All)
    }

    /// Like `due` as long as something has to be done. What is finished isn't overdue.
    pub fn due_while(mut self, condition: Domain) -> Column {
        self.due = Some(condition);
        self
    }

    pub fn hide_zero(mut self) -> Column {
        self.hides_zero = true;
        self
    }
}

impl HasId for Column {
    fn id(&self) -> &str {
        self.path.as_str()
    }
}

impl Facet {
    pub fn new(id: &str, label: &str, condition: Domain) -> Facet {
        Facet {
            id: id.to_string(),
            label: label.to_string(),
            group: id.to_string(),
            condition: Condition::When(condition),
        }
    }

    pub fn computed(id: &str, label: &str, condition: ConditionFn) -> Facet {
        Facet {
            condition: Condition::Computed(condition),
            ..Facet::new(id, label, Domain::All)
        }
    }

    pub fn group(mut self, group: &str) -> Facet {
        self.group = group.to_string();
        self
    }
}

impl HasId for Facet {
    fn id(&self) -> &str {
        self.id.as_str()
    }
}

impl BoardView {
    pub fn by(field: &str) -> BoardView {
        BoardView {
            by: field.to_string(),
            title: String::new(),
            second: String::new(),
            amount: String::new(),
            note: Vec::new(),
            badges: Vec::new(),
            sequence: String::new(),
            moves: Moves::Never,
            folded: Vec::new(),
            fold_field: String::new(),
        }
    }

    pub fn title(mut self, path: &str) -> BoardView {
        self.title = path.to_string();
        self
    }

    /// The second line.
    pub fn second(mut self, path: &str) -> BoardView {
        self.second = path.to_string();
        self
    }

    /// Also shows the total of each column, one for each currency.
    pub fn amount(mut self, path: &str) -> BoardView {
        self.amount = path.to_string();
        self
    }

    pub fn note(mut self, paths: &[&str]) -> BoardView {
        self.note = owned(paths);
        self
    }

    pub fn badges(mut self, paths: &[&str]) -> BoardView {
        self.badges = owned(paths);
        self
    }

    pub fn sequence(mut self, field: &str) -> BoardView {
        self.sequence = field.to_string();
        self
    }

    pub fn moves(mut self, moves: Moves) -> BoardView {
        self.moves = moves;
        self
    }

    pub fn folded(mut self, options: &[&str]) -> BoardView {
        self.folded = owned(options);
        self
    }

    pub fn fold_field(mut self, field: &str) -> BoardView {
        self.fold_field = field.to_string();
        self
    }
}

impl Moves {
    pub fn action(action: &str) -> Moves {
        Moves::Action(action.to_string())
    }

    /// The action that brings a card into each column, as `(option, action)`.
    pub fn each(actions: &[(&str, &str)]) -> Moves {
        let pairs = actions.iter();
        Moves::Each(
            pairs
                .map(|(option, action)| (option.to_string(), action.to_string()))
                .collect(),
        )
    }
}

impl ChartView {
    fn new(kind: ChartKind, by: &str) -> ChartView {
        ChartView {
            kind,
            by: by.to_string(),
            series: None,
            sum: None,
            is_stacked: false,
        }
    }

    pub fn bar(by: &str) -> ChartView {
        ChartView::new(ChartKind::Bar, by)
    }

    pub fn line(by: &str) -> ChartView {
        ChartView::new(ChartKind::Line, by)
    }

    pub fn donut(by: &str) -> ChartView {
        ChartView::new(ChartKind::Donut, by)
    }

    pub fn sum(mut self, field: &str) -> ChartView {
        self.sum = Some(field.to_string());
        self
    }

    pub fn series(mut self, path: &str) -> ChartView {
        self.series = Some(path.to_string());
        self
    }

    pub fn stacked(mut self) -> ChartView {
        self.is_stacked = true;
        self
    }
}
