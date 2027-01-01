use super::check;
use super::command::Command;
use super::dialog::DialogView;
use super::form::FormView;
use super::home::{Queue, Stat, StatSource};
use super::list::ListView;
use super::look::{Button, StageDef, StageGroup, ToneTable};
use super::report::ReportView;
use crate::a2ui::{StageIcon, Tone};
use crate::spot::Spot;
use mbase::{Error, Res};
use mkernel::{Registry, Tx};
use std::collections::BTreeMap;

/// Collects the screens of all modules. Mistakes are kept until `build`, which reports all of them at once.
#[derive(Debug, Default)]
pub struct Screens {
    views: Views,
    problems: Vec<String>,
}

/// The screens of the program, checked against its models.
#[derive(Debug, Default)]
pub struct Views {
    /// In the order of the rail. "오늘" isn't here, it always comes first.
    pub stages: Vec<StageDef>,
    /// In the order of the rail, below the lists that stand in a stage directly.
    pub stage_groups: Vec<StageGroup>,
    /// In the order of declaration, which is their order below a stage.
    pub lists: Vec<ListView>,
    pub reports: Vec<ReportView>,
    pub forms: BTreeMap<String, FormView>,
    pub dialogs: BTreeMap<String, DialogView>,
    /// In the order of the rail, and within a stage in that of declaration. The same goes for `stats`.
    pub queues: Vec<Queue>,
    pub stats: Vec<Stat>,
    pub commands: Vec<Command>,
    /// By model and action.
    pub buttons: BTreeMap<(String, String), Button>,
    /// By model and choice field.
    pub tones: BTreeMap<(String, String), ToneTable>,
    /// By model, the path of what pickers show beside the name.
    pub details: BTreeMap<String, String>,
    pub letterhead: Option<fn(&mut Tx) -> Res<String>>,
    /// The way to the other channel, for administrators. The program sets it, since only its options know the address.
    pub elsewhere: Option<Elsewhere>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Elsewhere {
    pub label: String,
    /// With `http://` or `https://`.
    pub url: String,
}

impl Screens {
    pub fn new() -> Screens {
        Screens::default()
    }

    /// Adds a stage to the rail. The order of the calls is the order on the screen.
    pub fn stage(&mut self, key: &str, label: &str, icon: StageIcon) {
        if self.is_taken(key) {
            return;
        }
        self.views.stages.push(StageDef {
            key: key.to_string(),
            label: label.to_string(),
            icon,
        });
    }

    /// Adds a group to a stage: `stage_group("base", "base.prices", "가격")`. A list joins it with `stage("base.prices")`.
    pub fn stage_group(&mut self, stage: &str, key: &str, label: &str) {
        if self.is_taken(key) {
            return;
        }
        self.views.stage_groups.push(StageGroup {
            key: key.to_string(),
            stage: stage.to_string(),
            label: label.to_string(),
        });
    }

    fn is_taken(&mut self, key: &str) -> bool {
        let stages = self.views.stages.iter().map(|stage| &stage.key);
        let groups = self.views.stage_groups.iter().map(|group| &group.key);
        let is_taken = stages.chain(groups).any(|known| known == key);
        if is_taken {
            self.problem(key, "단계나 묶음을 두 번 선언했습니다.");
        }
        is_taken
    }

    /// The tones of a choice field. A second call for the same field adds to the first.
    pub fn tones(&mut self, model: &str, field: &str, tones: &[(&str, Tone)]) {
        let key = (model.to_string(), field.to_string());
        let table = self.views.tones.entry(key).or_default();
        table.tones.extend(ToneTable::new(tones).tones);
    }

    /// What pickers show beside the name of a record of this model, for names that don't say enough.
    pub fn detail(&mut self, model: &str, path: &str) {
        let details = &mut self.views.details;
        details.insert(model.to_string(), path.to_string());
    }

    /// How the button of an action looks. The last call wins.
    pub fn button(&mut self, model: &str, action: &str, button: Button) {
        let key = (model.to_string(), action.to_string());
        self.views.buttons.insert(key, button);
    }

    pub fn list(&mut self, list: ListView) {
        if self.views.lists.iter().any(|known| known.key == list.key) {
            self.problem(
                &list.key,
                "목록을 두 번 선언했습니다. named로 이름을 나누십시오.",
            );
            return;
        }
        self.views.lists.push(list);
    }

    pub fn change_list<F: FnOnce(ListView) -> ListView>(&mut self, key: &str, change: F) {
        match self.views.lists.iter().position(|list| list.key == key) {
            Some(place) => {
                let list = self.views.lists.remove(place);
                self.views.lists.insert(place, change(list));
            }
            None => self.problem(key, "바꿀 목록이 없습니다."),
        }
    }

    pub fn form(&mut self, form: FormView) {
        if self.views.forms.contains_key(&form.model) {
            self.problem(&form.model, "폼을 두 번 선언했습니다.");
            return;
        }
        self.views.forms.insert(form.model.clone(), form);
    }

    pub fn change_form<F: FnOnce(FormView) -> FormView>(&mut self, model: &str, change: F) {
        match self.views.forms.remove(model) {
            Some(form) => {
                self.views.forms.insert(model.to_string(), change(form));
            }
            None => self.problem(model, "바꿀 폼이 없습니다."),
        }
    }

    pub fn dialog(&mut self, dialog: DialogView) {
        if self.views.dialogs.contains_key(&dialog.name) {
            self.problem(&dialog.name, "대화상자를 두 번 선언했습니다.");
            return;
        }
        self.views.dialogs.insert(dialog.name.clone(), dialog);
    }

    pub fn change_dialog<F: FnOnce(DialogView) -> DialogView>(&mut self, name: &str, change: F) {
        match self.views.dialogs.remove(name) {
            Some(dialog) => {
                self.views.dialogs.insert(name.to_string(), change(dialog));
            }
            None => self.problem(name, "바꿀 대화상자가 없습니다."),
        }
    }

    pub fn report(&mut self, report: ReportView) {
        if self.views.reports.iter().any(|it| it.key == report.key) {
            self.problem(&report.key, "보고서를 두 번 선언했습니다.");
            return;
        }
        self.views.reports.push(report);
    }

    pub fn queue(&mut self, queue: Queue) {
        self.views.queues.push(queue);
    }

    /// A later module may give the work of an earlier one its action.
    pub fn change_queue<F: FnOnce(Queue) -> Queue>(&mut self, id: &str, change: F) {
        match self.views.queues.iter().position(|queue| queue.id == id) {
            Some(place) => {
                let queue = self.views.queues.remove(place);
                self.views.queues.insert(place, change(queue));
            }
            None => self.problem(id, "바꿀 할 일이 없습니다."),
        }
    }

    pub fn stat(&mut self, stat: Stat) {
        self.views.stats.push(stat);
    }

    pub fn command(&mut self, command: Command) {
        self.views.commands.push(command);
    }

    /// What a printed page says about the company of the user beside its name, in short lines.
    pub fn letterhead(&mut self, lines: fn(&mut Tx) -> Res<String>) {
        self.views.letterhead = Some(lines);
    }

    fn problem(&mut self, place: &str, text: &str) {
        self.problems.push(format!("{place}: {text}"));
    }

    /// Checks every name against the models. The error lists all problems, one on each line.
    pub fn build(self, registry: &Registry) -> Res<Views> {
        let mut problems = self.problems;
        problems.extend(check::problems(registry, &self.views));
        if problems.is_empty() {
            let mut views = self.views;
            views.order_home();
            return Ok(views);
        }
        Err(Error::Bug(format!(
            "화면 선언에 문제가 있습니다.\n{}",
            problems.join("\n")
        )))
    }
}

impl Views {
    fn order_home(&mut self) {
        let mut queues = std::mem::take(&mut self.queues);
        queues.sort_by_key(|queue| self.place_of_list(&queue.list));
        self.queues = queues;
        let mut stats = std::mem::take(&mut self.stats);
        stats.sort_by_key(|stat| {
            let place = match &stat.source {
                StatSource::List { list, .. } if stat.stage.is_empty() => self.place_of_list(list),
                _ => self.place_of(&stat.stage),
            };
            (!stat.is_first, place)
        });
        self.stats = stats;
    }

    fn place_of_list(&self, key: &str) -> usize {
        let list = self.lists.iter().find(|list| list.key == key);
        list.map_or(self.stages.len(), |list| self.place_of(&list.stage))
    }

    /// Where a stage or the stage of a group stands on the rail. What has none comes last.
    fn place_of(&self, key: &str) -> usize {
        let stage = self.stage(key).map(|stage| &stage.key);
        let mut stages = self.stages.iter();
        let place = stages.position(|known| Some(&known.key) == stage);
        place.unwrap_or(self.stages.len())
    }

    /// The stage with this key, or the one that a group with this key belongs to.
    pub fn stage(&self, key: &str) -> Option<&StageDef> {
        let group = self.stage_groups.iter().find(|group| group.key == key);
        let key = group.map_or(key, |group| group.stage.as_str());
        self.stages.iter().find(|stage| stage.key == key)
    }

    pub fn list(&self, key: &str) -> Res<&ListView> {
        let found = self.lists.iter().find(|list| list.key == key);
        found.ok_or_else(gone)
    }

    pub fn form(&self, model: &str) -> Res<&FormView> {
        self.forms.get(model).ok_or_else(gone)
    }

    pub fn report(&self, key: &str) -> Res<&ReportView> {
        let found = self.reports.iter().find(|report| report.key == key);
        found.ok_or_else(gone)
    }

    pub fn dialog(&self, name: &str) -> Res<&DialogView> {
        self.dialogs.get(name).ok_or_else(gone)
    }

    /// The first list of a model, which the crumbs of its form lead to.
    pub fn list_of(&self, model: &str) -> Option<&ListView> {
        self.lists.iter().find(|list| list.model == model)
    }

    /// The list with this key if it is one of the model, or the first one of the model without a key.
    pub fn list_for(&self, model: &str, key: &str) -> Option<&ListView> {
        let mut own = self.lists.iter().filter(|list| list.model == model);
        own.find(|list| key.is_empty() || list.key == key)
    }

    pub fn button(&self, model: &str, action: &str) -> Button {
        let key = (model.to_string(), action.to_string());
        self.buttons.get(&key).cloned().unwrap_or_default()
    }

    /// Whether the options of a choice field are states, which carry a mark. Others are words like any text.
    pub fn is_state(&self, at: Spot<'_>) -> bool {
        let key = (at.model.to_string(), at.field.name.clone());
        self.tones.contains_key(&key)
    }

    pub fn tone(&self, model: &str, field: &str, option: &str) -> Tone {
        let key = (model.to_string(), field.to_string());
        let table = self.tones.get(&key);
        table.map(|table| table.of(option)).unwrap_or_default()
    }
}

/// The same words as for a record that isn't there or that the user may not see.
fn gone() -> Error {
    Error::NotFound("찾는 화면이 없습니다.".to_string())
}
