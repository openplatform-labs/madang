use super::action::Action;
use super::automation::Automation;
use super::extras::ExtraPlace;
use super::field::Field;
use super::offer::{Arg, Offer};
use super::receiver::Receiver;
use super::registry::Registry;
use super::rules::{GroupSpec, RuleSpec, Sequence};
use super::script::{Batch, Court, Judge, Script, Source, Start};
use super::service::Service;
use super::spec::{BatchFn, ComputeSpec, ModelSpec, RecordFn, SeedFn, Talks, UniqueSpec};
use super::tally::{Joint, Tally, TallyPlace};
use crate::domain::Domain;
use mbase::Res;
use std::collections::{BTreeMap, BTreeSet};

/// Collects what the modules declare, in the order of the modules. Mistakes are collected too, and `build` reports
/// them all at once.
#[derive(Debug, Default)]
pub struct Builder {
    pub(crate) models: Vec<ModelSpec>,
    pub(crate) names: BTreeMap<String, usize>,
    pub(crate) groups: Vec<GroupSpec>,
    pub(crate) rules: Vec<RuleSpec>,
    pub(crate) sequences: Vec<Sequence>,
    pub(crate) seeds: Vec<Start>,
    pub(crate) scripts: Vec<Script>,
    pub(crate) sources: Vec<Source>,
    pub(crate) offers: BTreeMap<String, Offer>,
    pub(crate) tallies: BTreeMap<String, TallyPlace>,
    pub(crate) joints: Vec<Joint>,
    pub(crate) automations: Vec<Automation>,
    pub(crate) extras: BTreeMap<String, ExtraPlace>,
    pub(crate) secrets: BTreeSet<(String, String)>,
    pub(crate) receivers: BTreeMap<String, Receiver>,
    pub(crate) services: BTreeMap<String, Service>,
    pub(crate) court: Court,
    pub(crate) problems: Vec<String>,
    /// Takes what is declared on a model that doesn't exist.
    lost: ModelSpec,
}

/// Declares one model, or a module's additions to it. End with `done`.
#[must_use = "a declaration ends with done()"]
pub struct ModelBuilder<'b> {
    spec: &'b mut ModelSpec,
    rules: &'b mut Vec<RuleSpec>,
    problems: &'b mut Vec<String>,
}

impl Builder {
    /// Has the models of the platform itself.
    pub fn new() -> Builder {
        let mut builder = Builder::default();
        crate::system::register(&mut builder);
        builder
    }

    pub fn model(&mut self, name: &str, label: &str) -> ModelBuilder<'_> {
        if self.names.contains_key(name) {
            self.problems
                .push(format!("{name}: 모델을 두 번 선언했습니다."));
            return self.on(None);
        }
        let place = self.models.len();
        self.names.insert(name.to_string(), place);
        self.models.push(ModelSpec {
            name: name.to_string(),
            label: label.to_string(),
            ..ModelSpec::default()
        });
        self.on(Some(place))
    }

    /// Adds to a model that an earlier module declared.
    pub fn extend(&mut self, name: &str) -> ModelBuilder<'_> {
        let place = self.names.get(name).copied();
        if place.is_none() {
            self.problems
                .push(format!("{name}: 확장할 모델이 아직 없습니다."));
        }
        self.on(place)
    }

    fn on(&mut self, place: Option<usize>) -> ModelBuilder<'_> {
        let spec = match place.and_then(|place| self.models.get_mut(place)) {
            Some(spec) => spec,
            None => &mut self.lost,
        };
        ModelBuilder {
            spec,
            rules: &mut self.rules,
            problems: &mut self.problems,
        }
    }

    /// A group of users. Its members are in the groups of `implies` as well.
    pub fn group(&mut self, code: &str, label: &str, implies: &[&str]) {
        self.groups.push(GroupSpec {
            code: code.to_string(),
            label: label.to_string(),
            implies: implies.iter().map(|group| group.to_string()).collect(),
        });
    }

    pub fn sequence(&mut self, sequence: Sequence) {
        self.sequences.push(sequence);
    }

    /// Runs at every start, in the order of the modules. Use `Tx::seed` in it, which makes a record only once.
    pub fn seed(&mut self, run: SeedFn) {
        self.seeds.push(Start::Function(run));
    }

    /// The same with a script.
    pub fn seed_scripted(&mut self, script: usize) {
        self.seeds.push(Start::Script(script));
    }

    /// Keeps a rule that came as data, and gives the number by which declarations name it.
    pub fn script(&mut self, script: Script) -> usize {
        self.scripts.push(script);
        self.scripts.len().saturating_sub(1)
    }

    /// Says which file a module came from, and what it declares there.
    pub fn source(&mut self, source: Source) {
        self.sources.push(source);
    }

    /// Lets actions ask whether files of modules would fit.
    pub fn judge(&mut self, judge: Judge) {
        self.court = Court(Some(judge));
    }

    /// Lets scripts call a function of this module.
    pub fn offer(&mut self, offer: Offer) {
        self.offers.insert(offer.name.clone(), offer);
    }

    /// Lets connections bring something from outside, if an administrator allows it to them.
    pub fn receive(&mut self, receiver: Receiver) {
        let name = receiver.name.clone();
        if self.receivers.insert(name.clone(), receiver).is_some() {
            self.problems
                .push(format!("{name}: 받는 일을 두 번 선언했습니다."));
        }
    }

    /// Lets connections ask this module, if an administrator allows it to them.
    pub fn serve(&mut self, service: Service) {
        let name = service.name.clone();
        if self.services.insert(name.clone(), service).is_some() {
            self.problems
                .push(format!("{name}: 묻는 일을 두 번 선언했습니다."));
        }
    }

    /// Adds an argument to what an earlier module offers.
    pub fn offer_more(&mut self, name: &str, arg: Arg) {
        match self.offers.get_mut(name) {
            Some(offer) => offer.args.push(arg),
            None => self
                .problems
                .push(format!("{name}: 먼저 내놓은 호출이 없습니다.")),
        }
    }

    /// Lets later modules count for records of this model what they have people finish. `follow` runs after such a number
    /// has changed, and `Registry::tallies` names them all. It runs for whoever finishes something, who may have no right
    /// to the record. So `admit` is asked before: it gets the records that somebody wants to have something counted for,
    /// also when a program or a script writes the link, and refuses who has no part in them.
    pub fn take_tallies(&mut self, model: &str, follow: BatchFn, admit: BatchFn) {
        let place = TallyPlace {
            follow,
            admit,
            tallies: Vec::new(),
        };
        if self.tallies.insert(model.to_string(), place).is_some() {
            self.problems
                .push(format!("{model}: 세는 자리를 두 번 선언했습니다."));
        }
    }

    /// Counts for records of a model that takes it. The two fields are declared as any other.
    pub fn tally(&mut self, model: &str, tally: Tally) -> Res<()> {
        let Some(place) = self.tallies.get_mut(model) else {
            self.problems
                .push(format!("{model}: 다른 모듈이 셀 수 있는 모델이 아닙니다."));
            return Ok(());
        };
        let (follow, admit) = (place.follow, place.admit);
        place.tallies.push(tally.clone());
        let joint = Batch::Joint(self.joints.len());
        self.joints.push(Joint {
            model: tally.model.clone(),
            link: tally.link.clone(),
            admit,
        });
        let counted = self.extend(&tally.model);
        counted.spec.on_create.push(joint);
        let link = names(&[tally.link.as_str()]);
        counted.spec.on_change.push((link, joint));
        counted.done()?;
        self.extend(model)
            .on_change(&[tally.done.as_str(), tally.all.as_str()], follow)
            .done()
    }

    /// Lets people write rules for the changes of a model, as records of another one. Both are declared as any other.
    pub fn automate(&mut self, automation: Automation) -> Res<()> {
        let mut covered: Vec<String> = Automation::FIELDS.iter().map(|it| it.to_string()).collect();
        covered.retain(|name| !name.starts_with("problem") && name != "failed_id");
        let model = self.models.iter().find(|it| it.name == automation.rules);
        let fields = model.into_iter().flat_map(|it| &it.fields);
        let own = fields.map(|(name, _)| name);
        covered.extend(own.filter(|it| it.starts_with("when_")).cloned());
        let people = automation.people.iter();
        covered.extend(people.map(|path| Automation::person_field(path)));
        let mut signed = covered.clone();
        // What is missing is told where the rules are checked.
        let model = self.models.iter().find(|it| it.name == automation.rules);
        let has = |name: &String| {
            model.is_some_and(|it| it.fields.iter().any(|(known, _)| known == name))
        };
        signed.retain(|name| name != "author_id" && has(name));
        let (check, sign) = (
            Batch::Rules(self.automations.len()),
            Batch::Signed(self.automations.len()),
        );
        let rules = self.extend(&automation.rules);
        rules.spec.constraints.push((covered, check));
        rules.spec.on_change.push((signed, sign));
        rules.done()?;
        self.automations.push(automation);
        Ok(())
    }

    /// Lets each company add up to twenty things to the documents of this model: texts, numbers, days and choices. People
    /// read, write, filter and group by them, and nothing else in the program can name one. `company` is the way from a
    /// document to its company.
    pub fn take_extras(&mut self, model: &str, company: &str) -> Res<()> {
        let Some(label) = self.models.iter().find(|it| it.name == model) else {
            self.problems
                .push(format!("{model}: 항목을 더할 모델이 없습니다."));
            return Ok(());
        };
        let label = label.label.clone();
        let place = ExtraPlace {
            model: model.to_string(),
            company: company.to_string(),
        };
        if self.extras.insert(model.to_string(), place).is_some() {
            self.problems
                .push(format!("{model}: 항목을 더하는 자리를 두 번 선언했습니다."));
            return Ok(());
        }
        self.extend("ir.extra")
            .change("model", |field| {
                field.add_options(&[(model, label.as_str())])
            })
            .done()
    }

    /// Values that a script must never read where it reads more than the user may, since what it does would tell them. The
    /// same goes for every field with `Field::groups`.
    pub fn secret(&mut self, model: &str, fields: &[&str]) {
        for field in fields {
            self.secrets.insert((model.to_string(), field.to_string()));
        }
    }

    /// The same for all records of a model: not even whether there is one may be told.
    pub fn secret_model(&mut self, model: &str) {
        self.secrets.insert((model.to_string(), String::new()));
    }

    /// Links and checks everything. The error lists all problems, one on each line.
    pub fn build(self) -> Res<Registry> {
        crate::build::build(self)
    }
}

impl ModelBuilder<'_> {
    /// All mistakes are kept for `Builder::build`, so this doesn't fail.
    pub fn done(self) -> Res<()> {
        Ok(())
    }

    pub(crate) fn end(self) {}

    pub fn field(mut self, name: &str, field: Field) -> Self {
        if self
            .spec
            .fields
            .iter()
            .any(|(known, _)| known.as_str() == name)
        {
            self.problem(&format!("{name} 필드를 두 번 선언했습니다."));
        } else {
            self.spec.fields.push((name.to_string(), field));
        }
        self
    }

    /// Changes a field that is already there: `.change("state", |field| field.add_options(&[("done", "완료")]))`.
    pub fn change<F: FnOnce(Field) -> Field>(mut self, name: &str, change: F) -> Self {
        let found = self
            .spec
            .fields
            .iter_mut()
            .find(|(known, _)| known.as_str() == name);
        match found {
            Some((_, field)) => *field = change(field.clone()),
            None => self.problem(&format!("바꿀 {name} 필드가 없습니다.")),
        }
        self
    }

    /// One function that fills several fields, which are declared without `compute`.
    pub fn compute(self, fields: &[&str], run: BatchFn, deps: &[&str]) -> Self {
        self.compute_reading(fields, run, deps, &[])
    }

    /// The same, where the function also reads fields whose changes shall not run it again.
    pub fn compute_reading(
        self,
        fields: &[&str],
        run: BatchFn,
        deps: &[&str],
        reads: &[&str],
    ) -> Self {
        // A later module replaces the function of an earlier one.
        self.spec.computes.retain(|known| {
            !known
                .fields
                .iter()
                .any(|name| fields.contains(&name.as_str()))
        });
        self.spec.computes.push(ComputeSpec {
            fields: names(fields),
            run: Batch::Function(run),
            deps: names(deps),
            reads: names(reads),
        });
        self
    }

    /// The default order: `date desc, id`. A many2one sorts by the order of its own model.
    pub fn order(self, order: &str) -> Self {
        self.spec.order = Some(order.to_string());
        self
    }

    /// The text field that names a record on screens and in messages. Without this it is `name`.
    pub fn title(self, field: &str) -> Self {
        self.spec.title = Some(field.to_string());
        self
    }

    /// The text fields that `Tx::suggest` looks in. Without this it is the title.
    pub fn search_by(self, paths: &[&str]) -> Self {
        self.spec.search_by = names(paths);
        self
    }

    /// The many2one that makes this model a tree. A circle is refused.
    pub fn parent(self, field: &str) -> Self {
        self.spec.parent = Some(field.to_string());
        self
    }

    /// No two records have the same values here. Records where a text among them is empty are left out; an empty
    /// many2one counts as a value.
    pub fn unique(self, fields: &[&str], message: &str) -> Self {
        self.unique_when(fields, Domain::All, message)
    }

    /// The same among the records that meet `when`.
    pub fn unique_when(self, fields: &[&str], when: Domain, message: &str) -> Self {
        self.spec.uniques.push(UniqueSpec {
            fields: names(fields),
            when,
            message: message.to_string(),
        });
        self
    }

    /// Checked before a commit for new records and for those where something in `deps` changed. `deps` are paths as
    /// in `compute`, so a change to a line can check its document. The function only reads.
    pub fn constraint(self, deps: &[&str], check: BatchFn) -> Self {
        let check = Batch::Function(check);
        self.spec.constraints.push((names(deps), check));
        self
    }

    /// The same with a script of `Builder::script`.
    pub fn constraint_scripted(self, deps: &[&str], script: usize) -> Self {
        let check = Batch::Script(script);
        self.spec.constraints.push((names(deps), check));
        self
    }

    /// Runs only in a draft, after the user changed one of the fields. Use `Tx::write` and `Tx::notice` in it. If the
    /// value should follow without a screen too, use an editable computed field instead.
    pub fn onchange(self, fields: &[&str], run: RecordFn) -> Self {
        self.spec.onchanges.push((names(fields), run));
        self
    }

    /// After records were created with all their lines.
    pub fn on_create(self, run: BatchFn) -> Self {
        self.spec.on_create.push(Batch::Function(run));
        self
    }

    /// After one of the fields got another value, by a write or by a computation. Not for new records.
    pub fn on_change(self, fields: &[&str], run: BatchFn) -> Self {
        let run = Batch::Function(run);
        self.spec.on_change.push((names(fields), run));
        self
    }

    /// The same with a script of `Builder::script`.
    pub fn on_change_scripted(self, fields: &[&str], script: usize) -> Self {
        let run = Batch::Script(script);
        self.spec.on_change.push((names(fields), run));
        self
    }

    /// Before records are deleted, also when they go with another one. An error keeps them.
    pub fn on_delete(self, run: BatchFn) -> Self {
        self.spec.on_delete.push(run);
        self
    }

    pub fn action(mut self, action: Action) -> Self {
        if self
            .spec
            .actions
            .iter()
            .any(|known| known.name == action.name)
        {
            self.problem(&format!("{} 행동을 두 번 선언했습니다.", action.name));
        } else {
            self.spec.actions.push(action);
        }
        self
    }

    /// Runs before an action that may be another module's. An error stops the action.
    pub fn before(self, action: &str, run: BatchFn) -> Self {
        self.spec.before.push((action.to_string(), run));
        self
    }

    pub fn after(self, action: &str, run: BatchFn) -> Self {
        self.spec.after.push((action.to_string(), run));
        self
    }

    /// Members of `group` may do what the letters say: `c`reate, `r`ead, `u`pdate, `d`elete. What no rule grants is
    /// refused.
    pub fn permit(self, group: &str, letters: &str, domain: Domain) -> Self {
        self.rule(Some(group), letters, domain)
    }

    /// Nobody gets past this, whatever other rules grant.
    pub fn restrict(self, letters: &str, domain: Domain) -> Self {
        self.rule(None, letters, domain)
    }

    /// Keeps a history even without tracked fields.
    pub fn logged(self) -> Self {
        self.spec.logged = true;
        self
    }

    /// Keeps a history that only users in one of these groups read and add notes to. Without this everybody does who
    /// may read the record.
    pub fn history_for(self, groups: &[&str]) -> Self {
        self.spec.logged = true;
        self.spec.history_groups = names(groups);
        self
    }

    /// Who may not read a record of this model doesn't learn its name from the records that lead to it either: screens,
    /// searches, histories and messages say "비공개" there. Without this, a document shows the name of whatever it leads
    /// to.
    pub fn private_names(self) -> Self {
        self.spec.private_names = true;
        self
    }

    /// What is said with people outside about a record: `readers` may read it and `senders` may write to them, if they may
    /// also read the record. It is kept apart from the history and its notes, see `Tx::messages`.
    pub fn talks_for(self, readers: &[&str], senders: &[&str]) -> Self {
        self.spec.talks = Some(Talks {
            readers: names(readers),
            senders: names(senders),
        });
        self
    }

    /// Only the kernel reads and writes these records. No rule opens them to anybody, no relation of another model leads
    /// to them, and there is no view of them for SQL.
    pub(crate) fn closed(self) -> Self {
        self.spec.closed = true;
        self
    }

    fn rule(self, group: Option<&str>, letters: &str, domain: Domain) -> Self {
        let base = format!("{}/{}/{letters}", self.spec.name, group.unwrap_or("*"));
        let same = format!("{base}#");
        let count = self
            .rules
            .iter()
            .filter(|rule| rule.key == base || rule.key.starts_with(&same))
            .count();
        let key = if count == 0 {
            base
        } else {
            format!("{same}{}", count.saturating_add(1))
        };
        self.rules.push(RuleSpec {
            key,
            model: self.spec.name.clone(),
            group: group.map(|group| group.to_string()),
            letters: letters.to_string(),
            domain,
        });
        self
    }

    fn problem(&mut self, text: &str) {
        self.problems.push(format!("{}: {text}", self.spec.name));
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}
