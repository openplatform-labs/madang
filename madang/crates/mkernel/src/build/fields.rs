use super::Linker;
use super::inherit::{is_copied, is_writable};
use crate::def::field::{Field, OnDelete, datetime, integer, many2one};
use crate::def::kind::Kind;
use crate::def::registry::{FieldDef, FieldNo, ModelDef, ModelNo};
use std::collections::BTreeMap;

/// Every record has these, in this order at the start of its row.
const ID: &str = "id";
/// Has the models that take something, see `Builder::take_extras`. There may be none.
const FILLED_LATER: &str = "ir.extra.model";
const WRITE_SEQ: &str = "write_seq";
const CREATE_USER: &str = "create_uid";
const CREATE_DATE: &str = "create_date";
const WRITE_USER: &str = "write_uid";
const WRITE_DATE: &str = "write_date";

fn automatic_fields() -> Vec<(String, Field)> {
    let fields = [
        (ID, Field::new("번호", Kind::Id)),
        (WRITE_SEQ, integer("수정 순번")),
        (CREATE_USER, many2one("만든 사람", "res.users")),
        (CREATE_DATE, datetime("만든 때")),
        (WRITE_USER, many2one("고친 사람", "res.users")),
        (WRITE_DATE, datetime("고친 때")),
    ];
    fields
        .into_iter()
        .map(|(name, field)| (name.to_string(), field.readonly().no_copy()))
        .collect()
}

impl Linker {
    /// Gives every model and field its number.
    pub(super) fn number_fields(&mut self) {
        for place in self.model_numbers() {
            let Ok(spec) = self.spec(place) else {
                continue;
            };
            let (name, label) = (spec.name.clone(), spec.label.clone());
            let declared = spec.fields.clone();
            let (logged, actions) = (spec.logged, spec.actions.clone());
            let private_names = spec.private_names;
            let (closed, talks) = (spec.closed, spec.talks.clone());
            let history_groups = spec.history_groups.clone();
            if !is_name(&name.replace('.', "_")) {
                self.problem(&name, "모델 이름은 영문 소문자, 숫자, 점, 밑줄로 짓습니다.");
            }
            let automatic = automatic_fields();
            let reserved = automatic.len();
            let mut model = ModelDef {
                name: name.clone(),
                label,
                logged: logged || declared.iter().any(|(_, field)| field.tracked),
                history_groups,
                private_names,
                closed,
                talks,
                actions,
                no: place,
                names: BTreeMap::new(),
                fields: Vec::new(),
                slots: Vec::new(),
                order_text: String::new(),
                order: Vec::new(),
                title: None,
                search_by: Vec::new(),
                company: None,
                active: None,
                parent: None,
                delegates: Vec::new(),
                incoming: Vec::new(),
                uniques: Vec::new(),
                checks: Vec::new(),
                arrivals: Vec::new(),
                onchanges: Vec::new(),
                on_create: Vec::new(),
                on_delete: Vec::new(),
                before: Vec::new(),
                after: Vec::new(),
            };
            for (index, (field_name, field)) in automatic.into_iter().chain(declared).enumerate() {
                let whole = format!("{name}.{field_name}");
                if !is_name(&field_name) {
                    self.problem(&whole, "필드 이름은 영문 소문자, 숫자, 밑줄로 짓습니다.");
                }
                if model.names.contains_key(&field_name) {
                    self.problem(&whole, "자동으로 있는 필드의 이름입니다.");
                    continue;
                }
                self.check_attributes(&whole, &field);
                let no = FieldNo(self.reg.fields.len());
                model.names.insert(field_name.clone(), no);
                model.fields.push(no);
                self.reg
                    .fields
                    .push(field_def(no, place, field_name, field, index < reserved));
            }
            self.reg.names.insert(name, place);
            self.reg.models.push(model);
        }
    }

    fn check_attributes(&mut self, whole: &str, field: &Field) {
        let related = matches!(field.kind, Kind::Related { .. });
        if related && (field.is_computed() || field.default.is_some()) {
            self.problem(
                whole,
                "related 필드에는 compute와 default를 쓸 수 없습니다.",
            );
        }
        if field.compute.is_some() && field.grouped {
            self.problem(whole, "계산 함수가 둘입니다.");
        }
        if field.is_computed() && field.default.is_some() {
            self.problem(whole, "계산 필드에는 default를 쓸 수 없습니다.");
        }
        let is_many = matches!(field.kind, Kind::Many { .. });
        if is_many && (field.stored || field.is_computed() || field.default.is_some()) {
            self.problem(
                whole,
                "one2many에는 stored, compute, default를 쓸 수 없습니다.",
            );
        }
        if field.is_computed() && field.editable && !field.stored && field.inverse.is_none() {
            self.problem(whole, "편집할 수 있는 계산 필드는 stored()여야 합니다.");
        }
        if !field.is_computed() && !related && (field.stored || field.inverse.is_some()) {
            self.problem(
                whole,
                "stored와 inverse는 계산 필드와 related 필드에만 씁니다.",
            );
        }
        if related && field.inverse.is_some() {
            self.problem(
                whole,
                "related 필드는 editable()로 고칩니다. inverse는 쓸 수 없습니다.",
            );
        }
        let is_link = matches!(field.kind, Kind::One { .. });
        if (field.delegate || field.on_delete.is_some()) && !is_link {
            self.problem(whole, "delegate와 on_delete는 many2one에만 씁니다.");
        }
        if field.delegate && field.is_computed() {
            self.problem(whole, "delegate 필드는 계산할 수 없습니다.");
        }
        if field.delegate && field.on_delete == Some(OnDelete::SetNull) {
            self.problem(whole, "delegate 필드는 비울 수 없습니다.");
        }
        if field.required && field.on_delete == Some(OnDelete::SetNull) {
            self.problem(whole, "필수 필드는 삭제할 때 비울 수 없습니다.");
        }
        // What a related field shows is known only when all models are.
        let is_relation = field.kind.is_relation() || (related && !field.check_company);
        if (field.check_company || field.limit.is_some()) && !is_relation {
            self.problem(whole, "check_company와 limit_to는 관계 필드에만 씁니다.");
        }
        if let Kind::Choice(options) = &field.kind {
            let mut keys: Vec<&String> = options.iter().map(|(key, _)| key).collect();
            keys.sort();
            keys.dedup();
            if keys.len() != options.len() || (options.is_empty() && whole != FILLED_LATER) {
                self.problem(whole, "고를 값이 없거나 같은 값이 두 번 있습니다.");
            }
        }
    }
}

fn is_name(text: &str) -> bool {
    text.starts_with(|first: char| first.is_ascii_lowercase())
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn field_def(no: FieldNo, model: ModelNo, name: String, field: Field, automatic: bool) -> FieldDef {
    let writable = is_writable(&field) && !automatic;
    let on_delete = field.on_delete.unwrap_or(if field.required {
        OnDelete::Restrict
    } else {
        OnDelete::SetNull
    });
    let is_link = matches!(field.kind, Kind::One { .. } | Kind::Links { .. });
    let elsewhere = matches!(field.kind, Kind::Many { .. } | Kind::Related { .. });
    let is_plain = !elsewhere && !field.is_computed();
    FieldDef {
        copied: is_copied(&name, &field),
        carried: field.carried,
        name,
        label: field.label,
        help: field.help,
        kind: field.kind,
        required: field.required,
        readonly: field.readonly || !writable,
        stored: is_plain || field.stored,
        tracked: field.tracked,
        shown: field.shown,
        limit: field.limit,
        groups: field.groups,
        no,
        model,
        slot: None,
        // An index over who made and changed each record would cost more than it helps.
        indexed: (field.indexed || is_link) && !automatic,
        writable,
        default: field.default,
        target: None,
        inverse: None,
        currency: Vec::new(),
        path: Vec::new(),
        compute: None,
        invert: field.inverse,
        on_delete,
        delegate: field.delegate,
        check_company: field.check_company,
        triggers: Vec::new(),
        hooks: Vec::new(),
    }
}
