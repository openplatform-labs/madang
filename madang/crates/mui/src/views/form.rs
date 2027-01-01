use super::inside::{Cursor, HasId, owned};
use super::line::Lines;
use crate::a2ui::{InputKind, Tone, TotalKind};
use mkernel::Domain;

/// The screen of one record, to read and to edit. A model has one form.
///
/// Conditions here are about the record as it stands on the form, saved or not. They may test fields of the record and of
/// what its many2one fields point to, but not `any`, `none` or `allows`.
#[derive(Debug, Clone)]
pub struct FormView {
    pub model: String,
    /// The field that names the record. The title of the model if it is empty.
    pub title: String,
    /// The field that says what kind of document it is. The label of the model if it is empty.
    pub kind: String,
    pub track: Option<Track>,
    /// The label and the path of the amount in the header. Flow cards and queues show it too.
    pub amount: Option<(String, String)>,
    /// The date that flow cards show.
    pub date: String,
    pub facts: Vec<FactOf>,
    /// The actions in the order of the work. The first one that the user may run now is emphasised; the others stand
    /// beside it. Every further action of the model is behind "더 보기" unless it is hidden.
    pub next: Vec<NextAction>,
    /// Actions that this form doesn't show, always or while the condition holds. See `hide_when`.
    pub hidden: Vec<(String, Domain)>,
    pub warnings: Vec<FormWarning>,
    pub parts: Vec<Part>,
    pub steps: Vec<Step>,
    /// Shows the flow of the record behind the first of these paths that leads somewhere, instead of its own.
    pub flow_of: Vec<String>,
    /// The line below the head. See `Related`.
    pub related: Vec<Related>,
    /// While this holds, nothing can be edited.
    pub locked_when: Domain,
    /// While this holds, to edit comes before every action. See `edit_first_when`.
    pub edit_first_when: Domain,
    pub can_create: bool,
    pub can_copy: bool,
    pub can_delete: bool,
    /// Whether fields that name such a record lead here.
    pub has_links: bool,
    pub(super) cursor: Cursor,
    pub(super) problems: Vec<String>,
}

/// The states of a document as a line.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// A choice or many2one field.
    pub field: String,
    /// Options off the usual way, such as `cancel`. They show only while they are the current one.
    pub off: Vec<String>,
    /// See `FormView::may_skip`.
    pub skipped: Vec<String>,
    /// The action that a press on a state runs, with the state as `value`.
    pub action: Option<String>,
}

/// A field in the header.
#[derive(Debug, Clone, PartialEq)]
pub struct FactOf {
    pub path: String,
    pub when: Domain,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NextAction {
    pub action: String,
    /// Emphasised only while this holds. It says nothing about who may run the action.
    pub when: Domain,
}

/// A text on the page that somebody should act on.
#[derive(Debug, Clone, PartialEq)]
pub struct FormWarning {
    pub tone: Tone,
    pub text: String,
    pub when: Domain,
    /// The action that helps.
    pub action: Option<String>,
}

/// A part of the body, in the order in which they were added.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Section(Section),
    Lines(Lines),
    Totals(Totals),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub note: String,
    pub items: Vec<Item>,
    pub when: Domain,
    pub groups: Vec<String>,
    /// The section stays off the paper while one of these holds. They may use `any` and `none`.
    pub internal_when: Vec<Domain>,
    pub(super) cursor: Cursor,
    pub(super) problems: Vec<String>,
}

/// A field on a form. What the model says about it, such as `required`, counts in any case.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub path: String,
    /// The label of the field if it is empty.
    pub label: String,
    /// The way to edit it. It follows from the kind of the field if it is `None`.
    pub input: Option<InputKind>,
    pub is_wide: bool,
    pub placeholder: String,
    pub suffix: String,
    pub is_readonly: bool,
    /// Nobody edits it once the record is saved.
    pub is_once: bool,
    pub readonly_when: Domain,
    pub required_when: Domain,
    pub when: Domain,
    pub groups: Vec<String>,
    pub is_internal: bool,
    pub hides_zero: bool,
    /// See `Item::page`.
    pub is_page: bool,
}

/// The sums below the lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Totals {
    /// The name of this part.
    pub id: String,
    pub rows: Vec<TotalsRow>,
    pub when: Domain,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TotalsRow {
    pub label: String,
    pub path: String,
    pub kind: TotalKind,
    pub when: Domain,
}

/// Records of another kind that belong to this one: how many there are, and the way to their list. Who may not read them
/// doesn't see it, and nobody does while there are none.
#[derive(Debug, Clone, PartialEq)]
pub struct Related {
    pub id: String,
    pub label: String,
    pub model: String,
    /// The path in `model` that leads to this record. It may go through other records.
    pub path: String,
    pub when: Domain,
    /// The key of the list. The first one of the model if it is empty.
    pub list: String,
}

/// One step of the flow of documents, from the first contact to the money.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub id: String,
    pub label: String,
    /// The path to the documents of this step. Empty for the record itself.
    pub path: String,
    /// What it says while there is no document. Without it, the step shows only when it has one, for what most records
    /// never need, such as a return.
    pub hint: String,
    /// When a document of this step is finished. If this isn't given, the last state of its track that isn't off is the
    /// end.
    pub done_when: Option<Domain>,
}

impl FormView {
    pub fn new(model: &str) -> FormView {
        FormView {
            model: model.to_string(),
            title: String::new(),
            kind: String::new(),
            track: None,
            amount: None,
            date: String::new(),
            facts: Vec::new(),
            next: Vec::new(),
            hidden: Vec::new(),
            warnings: Vec::new(),
            parts: Vec::new(),
            steps: Vec::new(),
            related: Vec::new(),
            flow_of: Vec::new(),
            locked_when: Domain::Nothing,
            edit_first_when: Domain::Nothing,
            can_create: true,
            can_copy: true,
            can_delete: true,
            has_links: true,
            cursor: Cursor::default(),
            problems: Vec::new(),
        }
    }

    pub fn title(mut self, path: &str) -> FormView {
        self.title = path.to_string();
        self
    }

    pub fn kind(mut self, field: &str) -> FormView {
        self.kind = field.to_string();
        self
    }

    pub fn track(mut self, field: &str, off: &[&str]) -> FormView {
        self.track = Some(Track {
            field: field.to_string(),
            off: owned(off),
            skipped: Vec::new(),
            action: None,
        });
        self
    }

    /// Like `track`, and a press on a state runs this action with the state as `value`.
    pub fn track_with(mut self, field: &str, off: &[&str], action: &str) -> FormView {
        self.track = Some(Track {
            field: field.to_string(),
            off: owned(off),
            skipped: Vec::new(),
            action: Some(action.to_string()),
        });
        self
    }

    /// Options of the track that many records never see, such as waiting for an approval. They have their place on the
    /// way, and show only while they are the current one: a step that nobody took should not look like one taken.
    pub fn may_skip(mut self, states: &[&str]) -> FormView {
        match &mut self.track {
            Some(track) => track.skipped = owned(states),
            None => self
                .problems
                .push("may_skip은 track 뒤에 적습니다.".to_string()),
        }
        self
    }

    pub fn amount(mut self, label: &str, path: &str) -> FormView {
        self.amount = Some((label.to_string(), path.to_string()));
        self
    }

    pub fn date(mut self, path: &str) -> FormView {
        self.date = path.to_string();
        self
    }

    pub fn facts(mut self, paths: &[&str]) -> FormView {
        for path in paths {
            self = self.fact_when(path, Domain::All);
        }
        self
    }

    /// A fact that says something only while this holds, such as until when a quotation is valid.
    pub fn fact_when(mut self, path: &str, when: Domain) -> FormView {
        self.facts.push(FactOf {
            path: path.to_string(),
            when: when.trusted(),
        });
        self
    }

    /// An action on the way of the document. See `next`, the field.
    pub fn next(self, action: &str) -> FormView {
        self.next_when(action, Domain::All)
    }

    pub fn next_when(mut self, action: &str, when: Domain) -> FormView {
        let next = NextAction {
            action: action.to_string(),
            when,
        };
        self.cursor.insert(&mut self.next, next);
        self
    }

    /// Emphasises "수정" instead of the next action, for a document that still lacks what the action needs, such as an
    /// order without lines.
    pub fn edit_first_when(mut self, when: Domain) -> FormView {
        self.edit_first_when = when.trusted();
        self
    }

    pub fn hide(self, action: &str) -> FormView {
        self.hide_when(action, Domain::All)
    }

    /// Leaves out the button of an action that would be refused, such as a refund of a refund. The action itself still
    /// says why to everybody who runs it in another way. The condition may use `any` and `none`.
    pub fn hide_when(mut self, action: &str, when: Domain) -> FormView {
        self.hidden.push((action.to_string(), when));
        self
    }

    /// Only on a page to read, so the condition may use `any` and `none`.
    pub fn warning(mut self, tone: Tone, text: &str, when: Domain) -> FormView {
        self.warnings.push(FormWarning {
            tone,
            text: text.to_string(),
            when,
            action: None,
        });
        self
    }

    pub fn warning_with(mut self, tone: Tone, text: &str, when: Domain, action: &str) -> FormView {
        self.warnings.push(FormWarning {
            tone,
            text: text.to_string(),
            when,
            action: Some(action.to_string()),
        });
        self
    }

    /// The parts, steps and actions that follow go behind the one with this name: the id of a section or a step, the
    /// field of a table of lines, `totals`, or an action.
    pub fn after(mut self, name: &str) -> FormView {
        self.problems.extend(self.cursor.go(name));
        self
    }

    pub fn section(mut self, section: Section) -> FormView {
        self.cursor.insert(&mut self.parts, Part::Section(section));
        self
    }

    pub fn lines(mut self, lines: Lines) -> FormView {
        self.cursor.insert(&mut self.parts, Part::Lines(lines));
        self
    }

    pub fn totals(mut self, totals: Totals) -> FormView {
        self.cursor.insert(&mut self.parts, Part::Totals(totals));
        self
    }

    pub fn step(mut self, step: Step) -> FormView {
        self.cursor.insert(&mut self.steps, step);
        self
    }

    /// One more in the line below the head.
    pub fn related(mut self, related: Related) -> FormView {
        self.cursor.insert(&mut self.related, related);
        self
    }

    /// Shows the flow of the record behind this path, if there is one. An invoice shows the flow of its order.
    pub fn flow_of(mut self, path: &str) -> FormView {
        self.flow_of.push(path.to_string());
        self
    }

    pub fn locked_when(mut self, condition: Domain) -> FormView {
        self.locked_when = condition;
        self
    }

    pub fn no_create(mut self) -> FormView {
        self.can_create = false;
        self
    }

    pub fn no_copy(mut self) -> FormView {
        self.can_copy = false;
        self
    }

    pub fn no_delete(mut self) -> FormView {
        self.can_delete = false;
        self
    }

    /// For what is a word in other documents and no document itself, such as a unit or a currency.
    pub fn no_links(mut self) -> FormView {
        self.has_links = false;
        self
    }

    /// Changes a section of an earlier module.
    pub fn change_section<F: FnOnce(Section) -> Section>(self, id: &str, change: F) -> FormView {
        let id = id.to_string();
        self.change_part(&id, |part| match part {
            Part::Section(section) => Part::Section(change(section)),
            other => other,
        })
    }

    /// Changes the table of an x2many of an earlier module.
    pub fn change_lines<F: FnOnce(Lines) -> Lines>(self, field: &str, change: F) -> FormView {
        let field = field.to_string();
        self.change_part(&field, |part| match part {
            Part::Lines(lines) => Part::Lines(change(lines)),
            other => other,
        })
    }

    pub fn change_totals<F: FnOnce(Totals) -> Totals>(self, change: F) -> FormView {
        self.change_part("totals", |part| match part {
            Part::Totals(totals) => Part::Totals(change(totals)),
            other => other,
        })
    }

    fn change_part<F: FnOnce(Part) -> Part>(mut self, id: &str, change: F) -> FormView {
        match self.parts.iter().position(|part| part.id() == id) {
            Some(place) => {
                let part = self.parts.remove(place);
                self.parts.insert(place, change(part));
            }
            None => self.problems.push(format!("{id} 부분이 없습니다.")),
        }
        self
    }
}

impl HasId for NextAction {
    fn id(&self) -> &str {
        self.action.as_str()
    }
}

impl HasId for Part {
    fn id(&self) -> &str {
        match self {
            Part::Section(section) => section.id.as_str(),
            Part::Lines(lines) => lines.field.as_str(),
            Part::Totals(totals) => totals.id.as_str(),
        }
    }
}

impl HasId for Step {
    fn id(&self) -> &str {
        self.id.as_str()
    }
}

impl HasId for Related {
    fn id(&self) -> &str {
        self.id.as_str()
    }
}

impl HasId for Item {
    fn id(&self) -> &str {
        self.path.as_str()
    }
}

impl Section {
    pub fn new(id: &str, title: &str) -> Section {
        Section {
            id: id.to_string(),
            title: title.to_string(),
            note: String::new(),
            items: Vec::new(),
            when: Domain::All,
            groups: Vec::new(),
            internal_when: Vec::new(),
            cursor: Cursor::default(),
            problems: Vec::new(),
        }
    }

    /// Stays off the paper, which often goes to a customer or a supplier.
    pub fn internal(self) -> Section {
        self.internal_when(Domain::All)
    }

    pub fn internal_when(mut self, condition: Domain) -> Section {
        self.internal_when.push(condition);
        self
    }

    pub fn note(mut self, note: &str) -> Section {
        self.note = note.to_string();
        self
    }

    pub fn after(mut self, path: &str) -> Section {
        self.problems.extend(self.cursor.go(path));
        self
    }

    pub fn item(mut self, item: Item) -> Section {
        self.cursor.insert(&mut self.items, item);
        self
    }

    /// Fields with no options of their own.
    pub fn fields(mut self, paths: &[&str]) -> Section {
        for path in paths {
            self = self.item(Item::new(path));
        }
        self
    }

    pub fn when(mut self, condition: Domain) -> Section {
        self.when = condition;
        self
    }

    pub fn groups(mut self, groups: &[&str]) -> Section {
        self.groups = owned(groups);
        self
    }
}

impl Item {
    pub fn new(path: &str) -> Item {
        Item {
            path: path.to_string(),
            label: String::new(),
            input: None,
            is_wide: false,
            placeholder: String::new(),
            suffix: String::new(),
            is_readonly: false,
            is_once: false,
            readonly_when: Domain::Nothing,
            required_when: Domain::Nothing,
            when: Domain::All,
            groups: Vec::new(),
            is_internal: false,
            hides_zero: false,
            is_page: false,
        }
    }

    /// Stays off the paper, which often goes to a customer or a supplier.
    pub fn internal(mut self) -> Item {
        self.is_internal = true;
        self
    }

    /// For a number whose zero says that nothing is set, such as a weight or a limit. To read, it counts as empty then.
    pub fn hide_zero(mut self) -> Item {
        self.hides_zero = true;
        self
    }

    /// The field has an A2UI page that only shows something, and it is drawn here. Whoever writes the field has to make sure
    /// that nothing in it does or fetches anything.
    pub fn page(mut self) -> Item {
        self.is_page = true;
        self
    }

    pub fn label(mut self, label: &str) -> Item {
        self.label = label.to_string();
        self
    }

    /// `InputKind::Email` or `InputKind::Tel` for a text field, and `InputKind::File` for one with any number of lines, which
    /// gets the text of a file as it is.
    pub fn input(mut self, kind: InputKind) -> Item {
        self.input = Some(kind);
        self
    }

    pub fn wide(mut self) -> Item {
        self.is_wide = true;
        self
    }

    pub fn placeholder(mut self, text: &str) -> Item {
        self.placeholder = text.to_string();
        self
    }

    pub fn suffix(mut self, text: &str) -> Item {
        self.suffix = text.to_string();
        self
    }

    pub fn readonly(mut self) -> Item {
        self.is_readonly = true;
        self
    }

    /// For what the model never changes again, such as a code that others look for.
    pub fn once(mut self) -> Item {
        self.is_once = true;
        self
    }

    pub fn readonly_when(mut self, condition: Domain) -> Item {
        self.readonly_when = condition;
        self
    }

    pub fn required_when(mut self, condition: Domain) -> Item {
        self.required_when = condition;
        self
    }

    pub fn when(mut self, condition: Domain) -> Item {
        self.when = condition;
        self
    }

    pub fn groups(mut self, groups: &[&str]) -> Item {
        self.groups = owned(groups);
        self
    }
}

impl Default for Totals {
    fn default() -> Totals {
        Totals::new()
    }
}

impl Totals {
    pub fn new() -> Totals {
        Totals::named("totals")
    }

    /// For a form with other sums below other lines.
    pub fn named(id: &str) -> Totals {
        Totals {
            id: id.to_string(),
            rows: Vec::new(),
            when: Domain::All,
        }
    }

    pub fn when(mut self, condition: Domain) -> Totals {
        self.when = condition;
        self
    }

    fn add(mut self, label: &str, path: &str, kind: TotalKind, when: Domain) -> Totals {
        self.rows.push(TotalsRow {
            label: label.to_string(),
            path: path.to_string(),
            kind,
            when,
        });
        self
    }

    pub fn row(self, label: &str, path: &str) -> Totals {
        self.add(label, path, TotalKind::Plain, Domain::All)
    }

    pub fn total(self, label: &str, path: &str) -> Totals {
        self.add(label, path, TotalKind::Total, Domain::All)
    }

    /// What is still to be paid.
    pub fn due(self, label: &str, path: &str) -> Totals {
        self.due_when(label, path, Domain::All)
    }

    /// The same for a document that nobody has to pay yet, or never, while the condition doesn't hold.
    pub fn due_when(self, label: &str, path: &str, when: Domain) -> Totals {
        self.add(label, path, TotalKind::Due, when)
    }
}

impl Related {
    pub fn new(id: &str, label: &str, model: &str, path: &str) -> Related {
        Related {
            id: id.to_string(),
            label: label.to_string(),
            model: model.to_string(),
            path: path.to_string(),
            when: Domain::All,
            list: String::new(),
        }
    }

    /// Only those of them.
    pub fn when(mut self, condition: Domain) -> Related {
        self.when = condition;
        self
    }

    /// Another list than the first one of the model. What that list leaves out doesn't count.
    pub fn list(mut self, key: &str) -> Related {
        self.list = key.to_string();
        self
    }
}

impl Step {
    pub fn new(id: &str, label: &str, path: &str) -> Step {
        Step {
            id: id.to_string(),
            label: label.to_string(),
            path: path.to_string(),
            hint: String::new(),
            done_when: None,
        }
    }

    /// The step of the record whose flow this is.
    pub fn this(id: &str, label: &str) -> Step {
        Step::new(id, label, "")
    }

    pub fn hint(mut self, text: &str) -> Step {
        self.hint = text.to_string();
        self
    }

    pub fn done_when(mut self, condition: Domain) -> Step {
        self.done_when = Some(condition);
        self
    }
}
