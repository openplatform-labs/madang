use super::Linker;
use crate::def::kind::Kind;
use crate::def::registry::{ComputeDef, FieldNo, ModelNo, Run};
use crate::def::spec::ComputeSpec;
use mbase::Res;
use std::collections::BTreeSet;

impl Linker {
    /// Gathers the functions that compute fields. `ComputeDef::known` has the fields on the direct dependency paths
    /// for now, and `link_triggers` adds what these depend on in turn.
    pub(super) fn link_computes(&mut self) {
        for model in self.model_numbers() {
            let Ok(spec) = self.spec(model).cloned() else {
                continue;
            };
            for (name, field) in &spec.fields {
                if let Some(compute) = &field.compute {
                    let single = ComputeSpec {
                        fields: vec![name.clone()],
                        run: compute.run,
                        deps: compute.deps.clone(),
                        reads: compute.reads.clone(),
                    };
                    self.link_compute(model, &spec.name, &single);
                }
            }
            for compute in &spec.computes {
                self.link_compute(model, &spec.name, compute);
            }
        }
        self.link_stored_related();
        self.refuse_circles();
    }

    fn link_compute(&mut self, model: ModelNo, name: &str, spec: &ComputeSpec) {
        let place = format!("{name}.{}", spec.fields.join("/"));
        let mut fields = Vec::new();
        for field in &spec.fields {
            let found = self
                .reg
                .model_def(model)
                .and_then(|def| self.reg.named(def, field));
            fields.extend(self.keep(&place, found));
        }
        let mut stored = Vec::new();
        for field in &fields {
            stored.extend(self.reg.def(*field).map(|def| def.stored));
        }
        let first = stored.first().copied().unwrap_or(false);
        if stored.iter().any(|stored| *stored != first) {
            self.problem(
                &place,
                "함께 계산하는 필드는 모두 stored()이거나 모두 아니어야 합니다.",
            );
        }
        let recursive = self.spec(model).is_ok_and(|spec_of_model| {
            let mut declared = spec_of_model.fields.iter();
            declared.any(|(name, field)| field.recursive && spec.fields.contains(name))
        });
        self.add_compute(ComputeDef {
            model,
            fields,
            run: Run::Function(spec.run),
            stored: first,
            recursive,
            known: BTreeSet::new(),
        });
    }

    fn add_compute(&mut self, compute: ComputeDef) {
        let no = self.reg.computes.len();
        for field in &compute.fields {
            self.change_field(*field, |def| def.compute = Some(no));
        }
        self.reg.computes.push(compute);
    }

    fn link_stored_related(&mut self) {
        for no in self.field_numbers() {
            let Ok(def) = self.reg.def(no) else {
                continue;
            };
            if !def.path.is_empty() && def.stored {
                self.add_compute(ComputeDef {
                    model: def.model,
                    fields: vec![no],
                    run: Run::Related(no),
                    stored: true,
                    recursive: false,
                    known: BTreeSet::new(),
                });
            }
        }
    }

    /// The dependency paths of a computation as the module declared them.
    pub(super) fn declared_deps(&self, compute: &ComputeDef) -> Res<(Vec<String>, Vec<String>)> {
        let first = match (compute.run, compute.fields.first()) {
            (Run::Related(_), _) | (_, None) => return Ok((Vec::new(), Vec::new())),
            (_, Some(first)) => self.reg.def(*first)?,
        };
        let spec = self.spec(compute.model)?;
        let shared = spec
            .computes
            .iter()
            .find(|spec| spec.fields.contains(&first.name));
        if let Some(shared) = shared {
            return Ok((shared.deps.clone(), shared.reads.clone()));
        }
        let own = spec
            .fields
            .iter()
            .find(|(name, _)| *name == first.name)
            .and_then(|(_, field)| field.compute.as_ref());
        Ok(own.map_or((Vec::new(), Vec::new()), |own| {
            (own.deps.clone(), own.reads.clone())
        }))
    }

    /// The paths whose changes run a computation again. An amount also depends on its currency, unless users can set it:
    /// that would replace what they have typed.
    pub(super) fn dep_paths(&self, compute: &ComputeDef) -> Res<Vec<Vec<FieldNo>>> {
        let mut paths = Vec::new();
        if let Run::Related(field) = compute.run {
            paths.push(self.reg.def(field)?.path.clone());
        }
        for dep in self.declared_deps(compute)?.0 {
            paths.push(self.reg.walk(compute.model, &dep)?);
        }
        for field in &compute.fields {
            let def = self.reg.def(*field)?;
            if matches!(def.kind, Kind::Money { .. }) && !def.is_alias() && !def.writable {
                paths.push(self.reg.walk(compute.model, currency_name(&def.kind))?);
            }
        }
        // A function may fill an amount and its currency at once.
        paths.retain(|path| match path.as_slice() {
            [only] => !compute.fields.contains(only),
            _ => true,
        });
        Ok(paths)
    }

    /// The paths in `reads`, apart from whole models and from the computation's own fields.
    fn read_paths(&self, compute: &ComputeDef) -> Res<Vec<Vec<FieldNo>>> {
        let mut paths = Vec::new();
        for read in self.declared_deps(compute)?.1 {
            if !self.reg.names.contains_key(&read) {
                paths.push(self.reg.walk(compute.model, &read)?);
            }
        }
        paths.retain(|path| match path.as_slice() {
            [only] => !compute.fields.contains(only),
            _ => true,
        });
        Ok(paths)
    }

    /// A computation that leads back to itself never settles, unless every field on the way is `recursive`. If it only
    /// reads what follows from it, the result depends on which of the two ran first.
    fn refuse_circles(&mut self) {
        let mut next: Vec<BTreeSet<usize>> = Vec::new();
        for no in 0..self.reg.computes.len() {
            let Ok(compute) = self.reg.compute_def(no) else {
                continue;
            };
            let place = self.compute_name(no);
            let paths = self.dep_paths(compute).and_then(|mut paths| {
                paths.extend(self.read_paths(compute)?);
                Ok(paths)
            });
            let mut to = BTreeSet::new();
            for step in self
                .keep(&place, paths)
                .unwrap_or_default()
                .iter()
                .flatten()
            {
                to.extend(self.reg.def(*step).ok().and_then(|def| def.compute));
            }
            next.push(to);
        }
        for start in 0..next.len() {
            if self.reg.compute_def(start).is_ok_and(|def| def.recursive) {
                continue;
            }
            if let Some(way) = way_back(&next, start) {
                let names: Vec<String> = way.iter().map(|no| self.compute_name(*no)).collect();
                let text = format!("계산이 서로에게 의존합니다: {}", names.join(" → "));
                self.problem(&self.compute_name(start), &text);
            }
        }
    }

    pub(super) fn compute_name(&self, no: usize) -> String {
        let mut names = Vec::new();
        for field in self
            .reg
            .compute_def(no)
            .map_or(&[][..], |def| def.fields.as_slice())
        {
            names.extend(self.reg.def(*field).map(|def| self.reg.full_name(def)));
        }
        names.join("/")
    }
}

fn currency_name(kind: &Kind) -> &str {
    match kind {
        Kind::Money { currency } => currency.as_str(),
        _ => "",
    }
}

/// The steps from `start` back to itself.
pub(super) fn way_back(next: &[BTreeSet<usize>], start: usize) -> Option<Vec<usize>> {
    let mut came_from: Vec<Option<usize>> = vec![None; next.len()];
    let mut open = vec![start];
    while let Some(here) = open.pop() {
        for to in next.get(here).into_iter().flatten() {
            if *to == start {
                let mut way = vec![start, here];
                let mut at = here;
                while let Some(Some(before)) = came_from.get(at) {
                    at = *before;
                    way.push(at);
                }
                way.reverse();
                return Some(way);
            }
            if let Some(slot) = came_from.get_mut(*to)
                && slot.is_none()
            {
                *slot = Some(here);
                open.push(*to);
            }
        }
    }
    None
}
