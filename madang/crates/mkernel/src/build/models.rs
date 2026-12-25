use super::Linker;
use crate::def::kind::Kind;
use crate::def::registry::{FieldNo, HookDef, ModelDef, ModelNo, Registry, SortKey, UniqueDef};
use crate::def::spec::ModelSpec;
use mbase::{Error, Res};

/// How deep a many2one in an order takes in the order of its own model.
const MAX_ORDER_DEPTH: usize = 4;

/// An order as text, in the terms of one model.
#[derive(Clone, Copy)]
pub(crate) struct SortText<'t> {
    pub model: ModelNo,
    pub text: &'t str,
}

impl Linker {
    /// Gives stored fields their place in a row.
    pub(super) fn place_fields(&mut self) {
        for no in self.field_numbers() {
            let Ok(def) = self.reg.def(no).cloned() else {
                continue;
            };
            if def.stored
                && let Some(model) = self.reg.models.get_mut(def.model.0)
            {
                let slot = model.slots.len();
                model.slots.push(no);
                self.change_field(no, |def| def.slot = Some(slot));
            }
            if def.tracked && !def.stored {
                let place = self.reg.full_name(&def);
                self.problem(
                    &place,
                    "저장하지 않는 필드의 변경은 이력에 남길 수 없습니다.",
                );
            }
        }
    }

    pub(super) fn link_models(&mut self) {
        for no in self.model_numbers() {
            let Ok(spec) = self.spec(no).cloned() else {
                continue;
            };
            self.link_special_fields(no, &spec);
            self.link_uniques(no, &spec);
            self.link_events(no, &spec);
            self.link_incoming(no);
        }
        // An order takes in the orders of other models, so all texts have to be there first.
        for no in self.model_numbers() {
            let Ok(model) = self.reg.model_def(no) else {
                continue;
            };
            let (name, text) = (model.name.clone(), model.order_text.clone());
            let keys = sort_keys(
                &self.reg,
                SortText {
                    model: no,
                    text: &text,
                },
            );
            if let Some(keys) = self.keep(&name, keys) {
                let mut keys = keys;
                for step in keys.iter_mut().flat_map(|key| key.path.iter_mut()) {
                    // The module has chosen this order for everybody.
                    step.guarded = false;
                    if self.reg.def(step.field).is_ok_and(|def| !def.stored) {
                        self.problem(&name, "기본 정렬에는 저장하는 필드만 쓸 수 있습니다.");
                    }
                }
                self.change_model(no, |model| model.order = keys);
            }
        }
    }

    fn change_model<F: FnOnce(&mut ModelDef)>(&mut self, no: ModelNo, change: F) {
        if let Some(model) = self.reg.models.get_mut(no.0) {
            change(model);
        }
    }

    fn link_special_fields(&mut self, no: ModelNo, spec: &ModelSpec) {
        let title = self.own_field(no, spec, spec.title.as_deref(), "name");
        if let Some(title) = title
            && !self.reg.def(title).is_ok_and(|def| def.kind.is_text())
        {
            self.problem(&spec.name, "title은 text 필드여야 합니다.");
        }
        let parent = self.own_field(no, spec, spec.parent.as_deref(), "");
        if let Some(parent) = parent
            && !self
                .reg
                .def(parent)
                .is_ok_and(|def| def.target == Some(no) && def.stored && def.indexed)
        {
            self.problem(
                &spec.name,
                "parent는 같은 모델을 가리키는 many2one이어야 합니다.",
            );
        }
        let company = self
            .own_field(no, spec, None, "company_id")
            .filter(|company| {
                let to_company =
                    |kind: &Kind| matches!(kind, Kind::One { to } if to == "res.company");
                self.reg
                    .def(*company)
                    .is_ok_and(|def| to_company(&def.kind))
            });
        let active = self.own_field(no, spec, None, "active").filter(|active| {
            self.reg
                .def(*active)
                .is_ok_and(|def| def.kind == Kind::Bool)
        });
        for path in &spec.search_by {
            let steps = self.reg.walk(no, path);
            let last = self
                .keep(&spec.name, steps)
                .and_then(|steps| steps.last().copied());
            if last.is_some_and(|last| !self.reg.def(last).is_ok_and(|def| def.kind.is_text())) {
                self.problem(
                    &spec.name,
                    &format!("search_by의 {path}는 text가 아닙니다."),
                );
            }
        }
        let search_by = match (spec.search_by.is_empty(), title) {
            (true, Some(title)) => self.reg.def(title).map(|def| vec![def.name.clone()]),
            _ => Ok(spec.search_by.clone()),
        };
        let mut delegates = Vec::new();
        for (name, field) in &spec.fields {
            if field.delegate
                && let Some(link) = self.own_field(no, spec, Some(name), "")
            {
                delegates.push(link);
            }
        }
        self.change_model(no, |model| {
            model.title = title;
            model.parent = parent;
            model.company = company;
            model.active = active;
            model.search_by = search_by.unwrap_or_default();
            model.delegates = delegates;
            model.order_text = spec.order.clone().unwrap_or_else(|| "id".to_string());
        });
    }

    /// The field with the declared name, which has to exist, or else the one with the usual name if there is one.
    fn own_field(
        &mut self,
        no: ModelNo,
        spec: &ModelSpec,
        declared: Option<&str>,
        usual: &str,
    ) -> Option<FieldNo> {
        let model = self.reg.model_def(no).ok()?;
        match declared {
            Some(name) => {
                let found = self.reg.named(model, name);
                self.keep(&spec.name, found)
            }
            None => model.names.get(usual).copied(),
        }
    }

    fn own_fields(&mut self, no: ModelNo, spec: &ModelSpec, names: &[String]) -> Vec<FieldNo> {
        names
            .iter()
            .filter_map(|name| self.own_field(no, spec, Some(name.as_str()), ""))
            .collect()
    }

    fn link_uniques(&mut self, no: ModelNo, spec: &ModelSpec) {
        for unique in &spec.uniques {
            let fields = self.own_fields(no, spec, &unique.fields);
            if fields
                .iter()
                .any(|field| self.reg.def(*field).is_ok_and(|def| !def.stored))
            {
                self.problem(&spec.name, "unique에는 저장하는 필드만 쓸 수 있습니다.");
            }
            let def = UniqueDef {
                fields,
                when: unique.when.clone(),
                message: unique.message.clone(),
            };
            self.change_model(no, |model| model.uniques.push(def));
        }
    }

    fn link_events(&mut self, no: ModelNo, spec: &ModelSpec) {
        for run in &spec.on_create {
            let hook = self.reg.hooks.len();
            self.reg.hooks.push(HookDef {
                model: no,
                run: *run,
            });
            self.change_model(no, |model| model.on_create.push(hook));
        }
        for (names, run) in &spec.on_change {
            let hook = self.reg.hooks.len();
            self.reg.hooks.push(HookDef {
                model: no,
                run: *run,
            });
            for field in self.own_fields(no, spec, names) {
                if self.reg.def(field).is_ok_and(|def| !def.stored) {
                    let text = "on_change에는 저장하는 필드만 쓸 수 있습니다.";
                    self.problem(&spec.name, text);
                }
                self.change_field(field, |def| def.hooks.push(hook));
            }
        }
        for (names, run) in &spec.onchanges {
            let fields = self.own_fields(no, spec, names);
            if fields
                .iter()
                .any(|field| self.reg.def(*field).is_ok_and(|def| def.is_alias()))
            {
                let text = "onchange에는 이 모델 자신의 필드만 쓸 수 있습니다.";
                self.problem(&spec.name, text);
            }
            self.change_model(no, |model| model.onchanges.push((fields, *run)));
        }
        for (action, _) in spec.before.iter().chain(spec.after.iter()) {
            if !spec.actions.iter().any(|known| known.name == *action) {
                self.problem(&spec.name, &format!("{action} 행동이 없습니다."));
            }
        }
        self.change_model(no, |model| {
            model.on_delete = spec.on_delete.clone();
            model.before = spec.before.clone();
            model.after = spec.after.clone();
        });
    }

    /// Tells the target of each stored relation about it.
    fn link_incoming(&mut self, no: ModelNo) {
        let fields = self.reg.model_def(no).map(|model| model.slots.clone());
        for field in fields.unwrap_or_default() {
            if let Ok(def) = self.reg.def(field)
                && def.indexed
                && let Some(target) = def.target
            {
                self.change_model(target, |model| model.incoming.push(field));
            }
        }
    }
}

/// Reads `date desc, partner_id, id`. The id comes last if it isn't there, so an order is always complete.
pub(crate) fn sort_keys(reg: &Registry, order: SortText) -> Res<Vec<SortKey>> {
    let mut keys = Vec::new();
    add_keys(reg, order, 0, &mut keys)?;
    let id = reg.way(order.model, "id")?.steps;
    if !keys.iter().any(|key| key.path == id) {
        keys.push(SortKey {
            path: id,
            descending: false,
        });
    }
    Ok(keys)
}

/// The fields that an order names itself.
pub(crate) fn sort_names(reg: &Registry, order: SortText) -> Res<Vec<FieldNo>> {
    let mut named = Vec::new();
    for part in order.text.split(',') {
        let (path, _) = sort_part(part)?;
        named.extend(reg.way(order.model, path)?.named);
    }
    Ok(named)
}

/// The path, and whether it is descending.
fn sort_part(part: &str) -> Res<(&str, bool)> {
    let words: Vec<&str> = part.split_whitespace().collect();
    match words.as_slice() {
        [path] | [path, "asc"] => Ok((path, false)),
        [path, "desc"] => Ok((path, true)),
        _ => Err(Error::Bug(format!("정렬을 읽을 수 없습니다: {part}"))),
    }
}

fn add_keys(reg: &Registry, order: SortText, depth: usize, keys: &mut Vec<SortKey>) -> Res<()> {
    for part in order.text.split(',') {
        let (path, descending) = sort_part(part)?;
        let steps = reg.way(order.model, path)?.steps;
        let (inner, last) = match steps.split_last() {
            Some((last, inner)) => (inner, reg.def(last.field)?),
            None => continue,
        };
        for step in inner {
            if reg.def(step.field)?.kind.is_x2many() {
                return Err(Error::Bug(format!("{path}로는 정렬할 수 없습니다.")));
            }
        }
        if last.kind.is_x2many() {
            return Err(Error::Bug(format!("{path}로는 정렬할 수 없습니다.")));
        }
        let Some(target) = last.target.filter(|_| depth < MAX_ORDER_DEPTH) else {
            keys.push(SortKey {
                path: steps,
                descending,
            });
            continue;
        };
        let target = reg.model_def(target)?;
        let mut steps = steps;
        if let Some(link) = steps.last_mut() {
            // The place in a list tells much of a name.
            link.guarded = target.private_names;
        }
        let text = &target.order_text;
        let mut below = Vec::new();
        let order = SortText {
            model: target.no,
            text: if text.is_empty() { "id" } else { text.as_str() },
        };
        add_keys(reg, order, depth.saturating_add(1), &mut below)?;
        for key in below {
            keys.push(SortKey {
                path: steps.iter().chain(key.path.iter()).copied().collect(),
                descending: descending != key.descending,
            });
        }
    }
    Ok(())
}
