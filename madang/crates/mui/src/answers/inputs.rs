use crate::a2ui::{
    At, Event, Id, InputField, InputKind, Line, LineCell, LineCellKind, LineColumn, LineItems,
    Named, RecordPicker, Ref, Section, SelectOption, Ui, Width,
};
use crate::paths;
use crate::source::Source;
use crate::views::{Param, ParamKind, codes, is_single, is_whole, locks};
use mbase::{Dec, Error, Res};
use mkernel::{Input, Tx, Vals, Value};
use std::collections::BTreeSet;

/// Who asks. It decides where the pickers search.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Asker<'a> {
    Dialog(&'a str),
    Report(&'a str),
}

impl Asker<'_> {
    /// A report starts with an answer to everything that it needs, so there the mark is only for what is still missing.
    fn marks(&self, param: &Param, value: &Value) -> bool {
        param.is_required && (matches!(self, Asker::Dialog(_)) || value.is_empty())
    }

    fn source(&self, param: &str) -> String {
        let source = match self {
            Asker::Dialog(name) => Source::Dialog {
                name: name.to_string(),
                param: param.to_string(),
            },
            Asker::Report(key) => Source::Report {
                key: key.to_string(),
                param: param.to_string(),
            },
        };
        source.text()
    }
}

/// The values to start with: what `given` has, then the defaults. Values of `given` without a param stay in it.
pub fn start(tx: &mut Tx, params: &[Param], given: Vals) -> Res<Vals> {
    let mut vals = given;
    for param in params {
        if let Some(value) = param.start(tx, &vals)? {
            vals.put(&param.name, value);
        }
    }
    Ok(vals)
}

/// One input for each param, with its value at `paths::answer` and its error at `paths::error`. A report also needs to
/// know when an answer changes.
pub fn inputs(
    ui: &mut Ui,
    tx: &mut Tx,
    asker: Asker<'_>,
    params: &[Param],
    values: &Vals,
    on_change: Option<&Event>,
) -> Res<Vec<Id>> {
    let mut ids = Vec::new();
    for param in params {
        let id = input(ui, tx, asker, param, values, on_change)?;
        ids.push(match &param.only_for {
            Some((choice, answer)) => {
                let frame = Section::new(vec![id])
                    .columns(1usize)
                    .shown_by(paths::answer::<String>(choice))
                    .shown_for(answer.as_str());
                ui.add(&format!("{}_frame", param.name), frame)
            }
            None => id,
        });
    }
    Ok(ids)
}

fn input(
    ui: &mut Ui,
    tx: &mut Tx,
    asker: Asker<'_>,
    param: &Param,
    values: &Vals,
    on_change: Option<&Event>,
) -> Res<Id> {
    let name = param.name.as_str();
    let value = values.value(name);
    let is_marked = asker.marks(param, &value);
    let (kind, is_wide) = match &param.kind {
        ParamKind::Record { model, .. } => {
            let one = record(tx, model, &value)?;
            let at = ui.put(paths::answer::<Ref>(name), one);
            let picker = RecordPicker::new(param.label.as_str(), asker.source(name), at);
            return Ok(ui.add(name, dressed_picker(picker, param, is_marked, on_change)));
        }
        ParamKind::Records { model, .. } => {
            let some = records(tx, model, &value)?;
            let at = ui.put(paths::answer::<Vec<Ref>>(name), some);
            let picker =
                RecordPicker::new(param.label.as_str(), asker.source(name), at).multiple(true);
            return Ok(ui.add(name, dressed_picker(picker, param, is_marked, on_change)));
        }
        ParamKind::Table(columns) => return table(ui, tx, asker, param, columns, values),
        ParamKind::Check => {
            let at = ui.put(paths::answer::<bool>(name), values.flag(name));
            let input = InputField::new(param.label.as_str(), at).kind(InputKind::Check);
            return Ok(ui.add(name, dressed(input, param, is_marked, on_change)));
        }
        ParamKind::Download => {
            let at = ui.put(paths::answer::<String>(name), String::new());
            let input = InputField::new(param.label.as_str(), at)
                .kind(InputKind::Download)
                .source(values.text(&format!("{name}_url")))
                .help(values.text(&format!("{name}_note")).as_str());
            return Ok(ui.add(name, input.error(paths::error(name))));
        }
        ParamKind::Text => (InputKind::Text, false),
        ParamKind::Multiline => (InputKind::Multiline, true),
        ParamKind::Number { .. } => (InputKind::Number, false),
        ParamKind::Date => (InputKind::Date, false),
        ParamKind::Choice(_) => (InputKind::Select, false),
        ParamKind::NewPassword => (InputKind::Password, false),
        ParamKind::CurrentPassword => (InputKind::CurrentPassword, false),
    };
    let at = ui.put(paths::answer::<String>(name), edited(&value));
    let mut input = InputField::new(param.label.as_str(), at)
        .kind(kind)
        .wide(is_wide);
    if let ParamKind::Number { digits } = param.kind {
        input = input.digits(digits);
    }
    if let ParamKind::Choice(options) = &param.kind {
        let at = At::new(&format!("/options/{name}"));
        input = input.options(ui.put(at, select_options(options)));
    }
    Ok(ui.add(name, dressed(input, param, is_marked, on_change)))
}

fn dressed(
    mut input: InputField,
    param: &Param,
    is_marked: bool,
    on_change: Option<&Event>,
) -> InputField {
    input = input.required(is_marked).error(paths::error(&param.name));
    if !param.placeholder.is_empty() {
        input = input.placeholder(param.placeholder.as_str());
    }
    if !param.help.is_empty() {
        input = input.help(param.help.as_str());
    }
    match on_change {
        Some(event) => input.on_change(event.clone()),
        None => input,
    }
}

fn dressed_picker(
    mut picker: RecordPicker,
    param: &Param,
    is_marked: bool,
    on_change: Option<&Event>,
) -> RecordPicker {
    picker = picker.required(is_marked).error(paths::error(&param.name));
    if !param.placeholder.is_empty() {
        picker = picker.placeholder(param.placeholder.as_str());
    }
    if !param.help.is_empty() {
        picker = picker.help(param.help.as_str());
    }
    match on_change {
        Some(event) => picker.on_change(event.clone()),
        None => picker,
    }
}

/// The text of a value as an input edits it.
pub fn edited(value: &Value) -> String {
    match value {
        Value::Null | Value::Ref(_) | Value::Refs(_) => String::new(),
        Value::Bool(value) => value.to_string(),
        Value::Int(value) => value.to_string(),
        Value::Dec(value) => value.to_string(),
        Value::Text(value) => value.clone(),
        Value::Date(value) => value.to_string(),
        Value::DateTime(value) => value.to_string(),
    }
}

fn record(tx: &mut Tx, model: &str, value: &Value) -> Res<Ref> {
    Ok(records(tx, model, value)?
        .into_iter()
        .next()
        .unwrap_or_default())
}

fn records(tx: &mut Tx, model: &str, value: &Value) -> Res<Vec<Ref>> {
    let mut found = Vec::new();
    for id in value.ids() {
        found.push(Ref {
            id: id.to_string(),
            label: tx.name_of(model, *id)?,
        });
    }
    Ok(found)
}

fn select_options(options: &[(String, String)]) -> Vec<SelectOption> {
    options
        .iter()
        .map(|(value, label)| SelectOption {
            value: value.clone(),
            label: label.clone(),
            ..SelectOption::default()
        })
        .collect()
}

/// The rows that a table was prepared with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KnownRows {
    /// The name of the param.
    pub table: String,
    pub ids: Vec<String>,
    /// Those that the user may split.
    pub splits: Vec<String>,
}

/// The rows in all tables.
pub fn known_rows(params: &[Param], values: &Vals) -> Vec<KnownRows> {
    let mut found = Vec::new();
    for param in params {
        if let ParamKind::Table(_) = param.kind {
            let rows = values.rows(&param.name);
            let ids = row_ids(&rows);
            let mut splits = Vec::new();
            for (id, row) in ids.iter().zip(&rows) {
                if param.can_split && !is_whole(row) {
                    splits.push(id.clone());
                }
            }
            found.push(KnownRows {
                table: param.name.clone(),
                ids,
                splits,
            });
        }
    }
    found
}

/// Stands between the id of a record and the number of the row, where a record has several rows.
pub const AGAIN: char = '+';

fn row_ids(rows: &[&Vals]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut ids = Vec::new();
    for (number, row) in rows.iter().enumerate() {
        ids.push(match row.value("id") {
            Value::Int(id) => {
                if seen.insert(id) {
                    id.to_string()
                } else {
                    format!("{id}{AGAIN}{number}")
                }
            }
            _ => format!("row_{number}"),
        });
    }
    ids
}

/// Rows that the program has prepared. The first column names the row, so it can't be edited if it is text.
fn table(
    ui: &mut Ui,
    tx: &mut Tx,
    asker: Asker<'_>,
    param: &Param,
    columns: &[Param],
    values: &Vals,
) -> Res<Id> {
    let mut lines = Vec::new();
    let rows = values.rows(&param.name);
    for (id, row) in row_ids(&rows).into_iter().zip(rows) {
        let mut cells = Vec::new();
        for column in columns {
            cells.push((column.name.clone(), line_cell(tx, column, row)?));
        }
        lines.push(Line {
            id,
            cells: Named(cells),
            readonly: locks(row),
            fixed: is_whole(row),
            codes: codes(row),
            single: is_single(row),
            ..Line::default()
        });
    }
    let title = columns.first().map(|column| column.name.clone());
    let title = title.ok_or_else(|| Error::Bug(format!("{} 표에 열이 없습니다.", param.name)))?;
    let mut line_columns: Vec<LineColumn> = columns
        .iter()
        .map(|column| line_column(asker, param, column))
        .collect();
    if let (Some(first), Some(shown)) = (columns.first(), line_columns.first_mut()) {
        shown.readonly |= matches!(first.kind, ParamKind::Text);
        shown.width = Width::Wide;
    }
    let at = ui.put(paths::answer::<Vec<Line>>(&param.name), lines);
    let items = LineItems::new(line_columns, at, title)
        .can_add(false)
        .can_remove(false)
        .can_reorder(false)
        .can_split(param.can_split)
        .error(paths::error(&param.name));
    Ok(ui.add(&param.name, items))
}

fn line_column(asker: Asker<'_>, table: &Param, column: &Param) -> LineColumn {
    let mut out = LineColumn {
        field: column.name.clone(),
        label: column.label.clone(),
        required: column.is_required,
        readonly: column.is_readonly,
        placeholder: column.placeholder.clone(),
        help: column.help.clone(),
        ..LineColumn::default()
    };
    let source = || asker.source(&format!("{}/{}", table.name, column.name));
    match &column.kind {
        ParamKind::Number { digits } => {
            out.kind = LineCellKind::Number;
            out.digits = Some(*digits);
        }
        ParamKind::Check => out.kind = LineCellKind::Check,
        ParamKind::Choice(options) => {
            out.kind = LineCellKind::Select;
            out.options = select_options(options);
        }
        ParamKind::Record { .. } => {
            out.kind = LineCellKind::Record;
            out.source = source();
        }
        ParamKind::Records { .. } => {
            out.kind = LineCellKind::Records;
            out.source = source();
        }
        _ => {}
    }
    out
}

fn line_cell(tx: &mut Tx, column: &Param, row: &Vals) -> Res<LineCell> {
    let value = row.value(&column.name);
    Ok(match &column.kind {
        ParamKind::Number { .. } => LineCell::Number(match value {
            Value::Dec(value) => Some(value),
            Value::Int(value) => Some(Dec::from_int(value)?),
            _ => None,
        }),
        ParamKind::Check => LineCell::Check(value == Value::Bool(true)),
        ParamKind::Record { model, .. } => LineCell::Record(record(tx, model, &value)?),
        ParamKind::Records { model, .. } => LineCell::Records(records(tx, model, &value)?),
        _ => LineCell::Text(match row.get(&column.name) {
            Some(Input::Value(value)) => edited(value),
            _ => String::new(),
        }),
    })
}
