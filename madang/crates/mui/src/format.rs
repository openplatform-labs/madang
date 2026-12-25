//! Values as people read them. Everything a screen shows without editing goes through here, so the same value looks the
//! same everywhere.

use crate::a2ui::{BadgeValue, Cell, CellKind, Tone};
use crate::shell::COMPANY;
use crate::spot::{Spot, options, spot, target};
use crate::views::{Amount, Views};
use mbase::{Date, Dec, Res};
use mkernel::{Access, Domain, FieldDef, Kind, Tx, Value};

/// The model of the currencies in `Amount` and `ReportCell::Money`. `app_base` declares it. A model of currencies has
/// `rounding`, and `symbol` if the amounts are to show one.
pub const CURRENCY: &str = "res.currency";

/// The kind of column that shows a field.
pub fn cell_kind(views: &Views, at: Spot<'_>) -> CellKind {
    match &at.field.kind {
        Kind::Id | Kind::Int | Kind::Dec { .. } => CellKind::Number,
        Kind::Money { .. } => CellKind::Money,
        Kind::Date | Kind::DateTime => CellKind::Date,
        Kind::Choice(_) if !views.is_state(at) => CellKind::Text,
        Kind::Choice(_) => CellKind::Badge,
        Kind::Bool => CellKind::Check,
        Kind::Text
        | Kind::LongText
        | Kind::One { .. }
        | Kind::Links { .. }
        | Kind::Many { .. }
        | Kind::Related { .. } => CellKind::Text,
    }
}

/// A field for a cell of a table. Blank if the user may not see it.
pub fn cell(views: &Views, tx: &mut Tx, model: &str, id: i64, path: &str) -> Res<Cell> {
    let at = spot(tx.registry(), model, path)?;
    if !tx.may_see(model, path)? {
        return Ok(Cell::Text(String::new()));
    }
    Ok(match &at.field.kind {
        Kind::Bool if !at.is_many => match holder(tx, model, id, path)? {
            Some((model, id, name)) => Cell::Check(tx.flag(model, id, name)?),
            None => Cell::Text(String::new()),
        },
        Kind::Choice(_) if views.is_state(at) => {
            Cell::Badges(badge(views, tx, model, id, path)?.into_iter().collect())
        }
        _ => Cell::Text(text(tx, model, id, path)?),
    })
}

/// The option of a choice field with its tone. `None` if there is none or the user may not see it.
pub fn badge(
    views: &Views,
    tx: &mut Tx,
    model: &str,
    id: i64,
    path: &str,
) -> Res<Option<BadgeValue>> {
    if !tx.may_see(model, path)? {
        return Ok(None);
    }
    let at = spot(tx.registry(), model, path)?;
    let Some((model, id, name)) = holder(tx, model, id, path)? else {
        return Ok(None);
    };
    let option = tx.text(model, id, name)?;
    Ok((!option.is_empty()).then(|| BadgeValue {
        text: option_label(at.field, &option),
        tone: views.tone(at.model, &at.field.name, &option),
    }))
}

/// The record that has the last field of a path, with its model and the name of the field. `None` if a link on the way is
/// empty or leads to a record that the user may not see: one such row must not keep the others from being shown.
fn holder<'p, 'a: 'p>(
    tx: &mut Tx<'a>,
    model: &'p str,
    id: i64,
    path: &'p str,
) -> Res<Option<(&'p str, i64, &'p str)>> {
    let Some((way, name)) = path.rsplit_once('.') else {
        return Ok(Some((model, id, path)));
    };
    let at = spot(tx.registry(), model, way)?;
    let to = target(at.field)?;
    let rows = tx.read(model, &[id], &[way])?;
    match rows.into_iter().flatten().next() {
        Some(Value::Ref(next)) if tx.may_record(to, next, Access::Read)? => {
            Ok(Some((to, next, name)))
        }
        _ => Ok(None),
    }
}

/// The records at the end of a path of relations of any kind that the user may see, and their model.
pub fn behind(tx: &mut Tx, model: &str, id: i64, path: &str) -> Res<(String, Vec<i64>)> {
    let mut model = model.to_string();
    let mut here = vec![id];
    for name in path.split('.') {
        let to = target(tx.registry().field(&model, name)?)?.to_string();
        let mut next: Vec<i64> = Vec::new();
        for value in tx.read(&model, &here, &[name])?.into_iter().flatten() {
            for id in value.ids() {
                if !next.contains(id) && tx.may_record(&to, *id, Access::Read)? {
                    next.push(*id);
                }
            }
        }
        (model, here) = (to, next);
    }
    Ok((model, here))
}

/// Any field as text. Blank if it is empty or the user may not see it.
pub fn text(tx: &mut Tx, model: &str, id: i64, path: &str) -> Res<String> {
    if !tx.may_see(model, path)? {
        return Ok(String::new());
    }
    let at = spot(tx.registry(), model, path)?;
    if at.field.kind.is_x2many() {
        let (to, linked) = behind(tx, model, id, path)?;
        let mut names = Vec::new();
        for id in linked {
            names.push(tx.label(&to, id)?);
        }
        return Ok(names.join(", "));
    }
    if at.is_many
        && let Some((way, name)) = path.rsplit_once('.')
    {
        let (to, linked) = behind(tx, model, id, way)?;
        let mut texts = Vec::new();
        for id in linked {
            texts.push(text(tx, &to, id, name)?);
        }
        texts.retain(|text| !text.is_empty());
        return Ok(texts.join(", "));
    }
    let Some((model, id, name)) = holder(tx, model, id, path)? else {
        return Ok(String::new());
    };
    if matches!(at.field.kind, Kind::One { .. }) {
        return tx.link_label(model, id, name);
    }
    let value = tx.get(model, id, name)?;
    if matches!(at.field.kind, Kind::Money { .. }) {
        let currency = tx.currency_of(model, id, name)?;
        return match value {
            Value::Dec(value) => amount_of(tx, at, value, currency),
            _ => Ok(String::new()),
        };
    }
    Ok(plain(tx, at.field, &value))
}

/// Like `text`, but blank for a zero where that only says that nothing is known or set yet.
pub fn text_unless_zero(tx: &mut Tx, model: &str, id: i64, path: &str) -> Res<String> {
    let shown = text(tx, model, id, path)?;
    if shown.is_empty() {
        return Ok(shown);
    }
    let zero = match holder(tx, model, id, path)? {
        Some((model, id, name)) => match tx.get(model, id, name)? {
            Value::Dec(number) => number.is_zero(),
            Value::Int(number) => number == 0,
            _ => false,
        },
        None => false,
    };
    Ok(if zero { String::new() } else { shown })
}

/// A value that isn't an amount or a relation. For values of a draft, which are in no record.
pub fn plain(tx: &Tx, field: &FieldDef, value: &Value) -> String {
    match value {
        Value::Null | Value::Ref(_) | Value::Refs(_) => String::new(),
        Value::Bool(value) => if *value { "예" } else { "아니요" }.to_string(),
        Value::Int(value) => match Dec::from_int(*value) {
            Ok(value) => value.grouped(0),
            Err(_) => value.to_string(),
        },
        // `12` and `0.125` rather than `12.000000`, as in the inputs and tables of a form.
        Value::Dec(value) => value.grouped(digits_to_read(field, *value)),
        Value::Text(value) => option_label(field, value),
        Value::Date(value) => value.to_string(),
        Value::DateTime(value) => value.korean_in(tx.zone()),
    }
}

/// What would round to nothing is shown as it is.
fn digits_to_read(field: &FieldDef, value: Dec) -> usize {
    let all = digits_of(value);
    let few = field.shown.unwrap_or(all).min(all);
    match value.round_digits(few) {
        Ok(rounded) if !rounded.is_zero() => digits_of(rounded),
        _ => all,
    }
}

fn option_label(field: &FieldDef, option: &str) -> String {
    let found = options(field).iter().find(|(key, _)| key == option);
    found
        .map_or(option, |(_, label)| label.as_str())
        .to_string()
}

/// The currency of an amount at the end of a path.
pub fn currency(tx: &mut Tx, model: &str, id: i64, path: &str) -> Res<Option<i64>> {
    match holder(tx, model, id, path)? {
        Some((model, id, name)) => tx.currency_of(model, id, name),
        None => Ok(None),
    }
}

/// An amount of the field at `at`. Without a currency it has two digits and no symbol.
pub fn amount_of(tx: &mut Tx, at: Spot<'_>, value: Dec, currency: Option<i64>) -> Res<String> {
    let model = tx.registry().currency_model(at.model, &at.field.name)?;
    match currency {
        Some(currency) => money(tx, model, currency, value),
        None => Ok(value.grouped(2)),
    }
}

/// `₩3,630,000`. Anybody may see how a currency is written.
pub fn money(tx: &mut Tx, model: &str, currency: i64, value: Dec) -> Res<String> {
    let symbol = if tx.registry().model(model)?.has_field("symbol") {
        tx.sudo(|tx| tx.text(model, currency, "symbol"))?
    } else {
        String::new()
    };
    let figure = figure(tx, model, currency, value.abs()?)?;
    let sign = if value.is_negative() { "-" } else { "" };
    Ok(format!("{sign}{symbol}{figure}"))
}

/// `3,630,000`, for a table that names the currency once for all of its amounts.
pub fn figure(tx: &mut Tx, model: &str, currency: i64, value: Dec) -> Res<String> {
    let rounding = tx.sudo(|tx| tx.dec(model, currency, "rounding"))?;
    Ok(value.grouped(digits_of(rounding)))
}

/// How a table names the currency of its amounts: "원" in the books of a Korean company, "미국 달러" for any other than
/// that of the company.
pub fn unit(tx: &mut Tx, currency: i64) -> Res<String> {
    if !tx.registry().model(CURRENCY)?.has_field("full_name") {
        return tx.sudo(|tx| tx.label(CURRENCY, currency));
    }
    let name = tx.sudo(|tx| tx.text(CURRENCY, currency, "full_name"))?;
    if name.is_empty() {
        return tx.sudo(|tx| tx.label(CURRENCY, currency));
    }
    let short = name.rsplit(' ').next().unwrap_or(&name).to_string();
    let is_own = own_currency(tx)? == Some(currency);
    Ok(if is_own { short } else { name })
}

/// Amounts of several currencies side by side: `₩1,000 · $20.00`.
pub fn amounts(tx: &mut Tx, amounts: &[Amount]) -> Res<String> {
    let mut texts = Vec::new();
    for amount in amounts {
        texts.push(money(tx, CURRENCY, amount.currency, amount.value)?);
    }
    Ok(texts.join(" · "))
}

/// How many digits an amount has after the point: 2 for a rounding of 0.01, none for 1 or 10.
pub fn digits_of(rounding: Dec) -> usize {
    let text = rounding.to_string();
    text.split_once('.').map_or(0, |(_, digits)| digits.len())
}

/// A sum in one currency, or of plain numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sum {
    pub value: Dec,
    pub currency: Option<i64>,
}

/// Adds up a field over all matches, for each currency on its own.
pub fn sums(tx: &mut Tx, model: &str, domain: &Domain, path: &str) -> Res<Vec<Sum>> {
    if !tx.may_see(model, path)? {
        return Ok(Vec::new());
    }
    let currency = tx.registry().currency_path(model, path)?;
    let by: Vec<&str> = currency.as_deref().into_iter().collect();
    let mut sums = Vec::new();
    for group in tx.group(model, domain.clone(), &by, &[path])? {
        sums.push(Sum {
            value: group.sums.first().copied().unwrap_or(Dec::ZERO),
            currency: group.keys.first().and_then(|key| key.as_ref_id()),
        });
    }
    Ok(sums)
}

/// The currency of the company, which stands before the others.
fn own_currency(tx: &mut Tx) -> Res<Option<i64>> {
    let companies = tx.registry().model(COMPANY);
    if !companies.is_ok_and(|model| model.has_field("currency_id")) {
        return Ok(None);
    }
    match tx.company() {
        Some(company) => tx.sudo(|tx| tx.link(COMPANY, company, "currency_id")),
        None => Ok(None),
    }
}

/// The sums of a field side by side, the one in our own currency first. Empty if there is nothing to add up.
pub fn sums_text(tx: &mut Tx, model: &str, path: &str, sums: &[Sum]) -> Res<String> {
    let mut sums = sums.to_vec();
    if sums.len() > 1
        && let Some(own) = own_currency(tx)?
    {
        sums.sort_by_key(|sum| sum.currency != Some(own));
    }
    let at = spot(tx.registry(), model, path)?;
    let mut texts = Vec::new();
    for sum in sums {
        texts.push(match at.field.kind {
            Kind::Money { .. } => amount_of(tx, at, sum.value, sum.currency)?,
            _ => plain(tx, at.field, &Value::Dec(sum.value)),
        });
    }
    Ok(texts.join(" · "))
}

/// The day of a date or a time, for `due`. `None` if it is empty or the user may not see it.
pub fn day(tx: &mut Tx, model: &str, id: i64, path: &str) -> Res<Option<Date>> {
    if !tx.may_see(model, path)? {
        return Ok(None);
    }
    let Some((model, id, name)) = holder(tx, model, id, path)? else {
        return Ok(None);
    };
    Ok(match tx.get(model, id, name)? {
        Value::Date(day) => Some(day),
        Value::DateTime(time) => Some(time.date_in(tx.zone())),
        _ => None,
    })
}

/// How long until a day: "3일 지남", "오늘", "12일 남음". What is still to come asks for nothing, so it has no tone.
pub fn due(day: Date, today: Date) -> BadgeValue {
    let left = day.days_since(today);
    let (text, tone) = match left {
        ..0 => (format!("{}일 지남", left.unsigned_abs()), Tone::Bad),
        0 => ("오늘".to_string(), Tone::Warn),
        1 => ("내일".to_string(), Tone::Neutral),
        _ => (format!("{left}일 남음"), Tone::Neutral),
    };
    BadgeValue { text, tone }
}
