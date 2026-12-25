//! A record that extends another one (`Field::delegate`) shows the fields of that one as its own.

use super::Linker;
use crate::def::field::{Field, related};
use crate::def::kind::Kind;

impl Linker {
    /// Notes on the fields themselves that a function of their model fills them.
    pub(super) fn mark_grouped(&mut self) {
        for spec in &mut self.specs {
            for (name, field) in &mut spec.fields {
                field.grouped = spec.computes.iter().any(|it| it.fields.contains(name));
            }
        }
    }

    pub(super) fn inherit(&mut self) {
        let mut done = Vec::new();
        for place in 0..self.specs.len() {
            self.inherit_into(place, &mut Vec::new(), &mut done);
        }
    }

    /// Parents first, since a parent may extend another one itself.
    fn inherit_into(&mut self, place: usize, open: &mut Vec<usize>, done: &mut Vec<usize>) {
        if done.contains(&place) {
            return;
        }
        let Some(spec) = self.specs.get(place) else {
            return;
        };
        let name = spec.name.clone();
        if open.contains(&place) {
            self.problem(&name, "delegate가 자기 자신으로 돌아옵니다.");
            return;
        }
        open.push(place);
        let mut links = Vec::new();
        for (link, field) in &spec.fields {
            if let (true, Kind::One { to }) = (field.delegate, &field.kind) {
                links.push((link.clone(), to.clone()));
            }
        }
        for (link, to) in links {
            // `link_relations` reports a model that is missing.
            let Some(parent) = self.specs.iter().position(|spec| spec.name == to) else {
                continue;
            };
            self.inherit_into(parent, open, done);
            self.take_fields(place, parent, &link);
        }
        open.pop();
        done.push(place);
    }

    /// A field that the model declares itself hides the parent's field of the same name.
    fn take_fields(&mut self, place: usize, parent: usize, link: &str) {
        let shown = self.specs.get(parent).map(|spec| spec.fields.clone());
        let Some(spec) = self.specs.get_mut(place) else {
            return;
        };
        for (name, field) in shown.unwrap_or_default() {
            if spec.fields.iter().any(|(own, _)| *own == name) {
                continue;
            }
            let mut mirror = related(&field.label, &format!("{link}.{name}")).help(&field.help);
            mirror.copied = Some(is_copied(&name, &field));
            mirror.required = field.required;
            mirror.editable = is_writable(&field);
            spec.fields.push((name, mirror));
        }
    }
}

/// Code may write the field, directly or through a function that turns the value into other writes.
pub(super) fn is_writable(field: &Field) -> bool {
    let plain = !field.is_computed() && !matches!(field.kind, Kind::Related { .. });
    plain || field.editable || field.inverse.is_some()
}

/// `state` starts anew in a copy unless its field says otherwise.
pub(super) fn is_copied(name: &str, field: &Field) -> bool {
    field.copied.unwrap_or_else(|| {
        let computed = field.is_computed() && !field.editable;
        let elsewhere = matches!(field.kind, Kind::Many { .. } | Kind::Related { .. });
        !computed && !elsewhere && name != "state"
    })
}
