//! Expressions.

use super::{MOST, Run, refuse};
use mbase::{Dec, Error, Res, Round};
use mkernel::script::{Expr, Find, Fold, Hop, Sign, Where};
use mkernel::{Access, Domain, Op, Operand, Query, Tx, Value};

/// Far more than anything costs, and small enough that the stock can go on with it.
const MOST_UNSEEN: i64 = 999_999_999_999;

impl Run<'_> {
    pub fn value(&mut self, tx: &mut Tx, expr: &Expr) -> Res<Value> {
        tx.count_step()?;
        Ok(match expr {
            Expr::Is(value) => value.clone(),
            Expr::Fixed(operand) => fixed(tx, operand),
            Expr::Name(name) => {
                let known = self.names.iter().rev().find(|(known, _)| known == name);
                let known = known.map(|(_, value)| value.clone());
                known.ok_or_else(|| Error::Bug(format!("{name} has no value")))?
            }
            Expr::Ask(name) => self.args.value(name),
            Expr::Seed(key) => Value::Ref(tx.xid(key)?),
            Expr::Get(hop) => {
                let from = self.value(tx, &hop.from)?;
                let found = read(tx, hop, &from)?;
                tx.count_bytes(size(&found))?;
                found
            }
            Expr::List(_) => {
                return Err(Error::Bug("a list stands only behind `in`".to_string()));
            }
            Expr::Not(inner) => Value::Bool(!self.holds(tx, inner)?),
            Expr::And(left, right) => Value::Bool(self.holds(tx, left)? && self.holds(tx, right)?),
            Expr::Or(left, right) => Value::Bool(self.holds(tx, left)? || self.holds(tx, right)?),
            Expr::Two(Sign::In, left, right) => {
                let left = self.value(tx, left)?;
                Value::Bool(self.is_in(tx, &left, right)?)
            }
            Expr::Two(sign, left, right) => {
                let (left, right) = (self.value(tx, left)?, self.value(tx, right)?);
                two(*sign, left, right).map_err(|error| self.hide(error))?
            }
            Expr::Unseen {
                sign,
                amount,
                by,
                is_by_unseen,
            } => {
                let amount = number(&self.value(tx, amount)?)?;
                let by = number(&self.value(tx, by)?)?;
                Value::Dec(unseen(*sign, amount, by, *is_by_unseen)?)
            }
            Expr::Round(value, to) => {
                let (value, to) = (self.value(tx, value)?, self.value(tx, to)?);
                let step = match to {
                    Value::Ref(id) => Some(tx.sudo(|tx| tx.dec("res.currency", id, "rounding"))?),
                    Value::Int(_) => None,
                    _ => return Err(refuse("반올림할 통화가 비어 있습니다.")),
                };
                let rounded = number(&value).and_then(|value| match (step, to) {
                    (Some(step), _) => value.round_step(step, Round::HalfUp),
                    (None, Value::Int(digits)) => {
                        value.round_digits(usize::try_from(digits).unwrap_or(0))
                    }
                    _ => Ok(value),
                });
                Value::Dec(rounded.map_err(|error| self.hide(error))?)
            }
            Expr::Fold {
                fold,
                name,
                list,
                each,
            } => self.fold(tx, *fold, name, list, each)?,
            Expr::Count(list) => Value::from(self.value(tx, list)?.ids().len()),
            Expr::First(list) => {
                let list = self.value(tx, list)?;
                list.ids().first().map_or(Value::Null, |id| Value::Ref(*id))
            }
            Expr::Find(find) => Value::Refs(self.find(tx, find)?),
            Expr::Call(call) => self.call(tx, call)?,
        })
    }

    pub fn holds(&mut self, tx: &mut Tx, test: &Expr) -> Res<bool> {
        Ok(self.value(tx, test)? == Value::Bool(true))
    }

    /// For `each`.
    pub fn records(&mut self, tx: &mut Tx, list: &Expr) -> Res<Vec<i64>> {
        let ids = self.value(tx, list)?.ids().to_vec();
        few(&ids)?;
        Ok(ids)
    }

    /// What went wrong with an amount could tell how large it is.
    fn hide(&self, error: Error) -> Error {
        if self.is_private {
            return refuse("금액을 셈하지 못했습니다.");
        }
        error
    }

    fn is_in(&mut self, tx: &mut Tx, left: &Value, right: &Expr) -> Res<bool> {
        if let Expr::List(items) = right {
            for item in items {
                if is_same(left, &self.value(tx, item)?)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        let many = self.value(tx, right)?;
        Ok(left.as_ref_id().is_some_and(|id| many.ids().contains(&id)))
    }

    fn fold(
        &mut self,
        tx: &mut Tx,
        fold: Fold,
        name: &str,
        list: &Expr,
        each: &Expr,
    ) -> Res<Value> {
        let mut sum = Value::Int(0);
        for id in self.records(tx, list)? {
            self.names.push((name.to_string(), Value::Ref(id)));
            let value = self.value(tx, each)?;
            self.names.pop();
            match fold {
                Fold::Sum => {
                    sum = two(Sign::Plus, sum, value).map_err(|error| self.hide(error))?;
                }
                Fold::All if value != Value::Bool(true) => return Ok(Value::Bool(false)),
                Fold::Any if value == Value::Bool(true) => return Ok(Value::Bool(true)),
                _ => {}
            }
        }
        Ok(match fold {
            Fold::Sum => sum,
            Fold::All => Value::Bool(true),
            Fold::Any => Value::Bool(false),
        })
    }

    fn find(&mut self, tx: &mut Tx, find: &Find) -> Res<Vec<i64>> {
        let domain = self.domain(tx, &find.test)?;
        tx.count_call()?;
        // One more than allowed, to see whether there are too many.
        let most = if find.is_first {
            1
        } else {
            MOST.saturating_add(1)
        };
        let query = Query::new(domain).order(&find.order).page(0, most);
        let found = tx.page_of_few(&find.model, &query)?;
        few(&found)?;
        Ok(found)
    }

    fn domain(&mut self, tx: &mut Tx, test: &Where) -> Res<Domain> {
        Ok(match test {
            Where::All => Domain::All,
            Where::Not(inner) => self.domain(tx, inner)?.negate(),
            Where::And(parts) => Domain::And(self.domains(tx, parts)?),
            Where::Or(parts) => Domain::Or(self.domains(tx, parts)?),
            Where::Test(path, op, right) => Domain::Test {
                path: path.clone(),
                op: *op,
                value: self.operand(tx, *op, right)?,
            },
        })
    }

    fn domains(&mut self, tx: &mut Tx, parts: &[Where]) -> Res<Vec<Domain>> {
        let mut found = Vec::new();
        for part in parts {
            found.push(self.domain(tx, part)?);
        }
        Ok(found)
    }

    fn operand(&mut self, tx: &mut Tx, op: Op, right: &Expr) -> Res<Operand> {
        if let (Op::In, Expr::List(items)) = (op, right) {
            let mut values = Vec::new();
            for item in items {
                values.push(self.value(tx, item)?);
            }
            return Ok(Operand::OneOf(values));
        }
        Ok(match self.value(tx, right)? {
            Value::Refs(ids) => Operand::OneOf(ids.into_iter().map(Value::Ref).collect()),
            value => Operand::Value(value),
        })
    }
}

fn few(ids: &[i64]) -> Res<()> {
    if ids.len() > MOST {
        return Err(refuse(
            "한 번에 32건까지만 다룰 수 있습니다. 문서를 나누십시오.",
        ));
    }
    Ok(())
}

fn fixed(tx: &Tx, operand: &Operand) -> Value {
    match operand {
        Operand::Today => Value::Date(tx.today()),
        Operand::Me => Value::Ref(tx.uid()),
        Operand::MyCompany => tx.company().map_or(Value::Null, Value::Ref),
        Operand::MyCompanies => Value::Refs(tx.companies().to_vec()),
        _ => Value::Null,
    }
}

/// A field with the rights of the user. The fields of the module only need the right to the record.
fn read(tx: &mut Tx, hop: &Hop, from: &Value) -> Res<Value> {
    let Some(id) = from.as_ref_id() else {
        return Ok(tx.registry().field(&hop.model, &hop.field)?.kind.empty());
    };
    if !hop.is_own {
        return tx.get(&hop.model, id, &hop.field);
    }
    if !tx.may_record(&hop.model, id, Access::Read)? {
        return Err(Error::Access(
            "이 일에 필요한 문서를 볼 권한이 없습니다.".to_string(),
        ));
    }
    tx.sudo(|tx| tx.get(&hop.model, id, &hop.field))
}

/// About what a value takes in memory.
fn size(value: &Value) -> usize {
    let more = match value {
        Value::Text(text) => text.len(),
        Value::Refs(ids) => ids.len().saturating_mul(8),
        _ => 0,
    };
    more.saturating_add(32)
}

fn number(value: &Value) -> Res<Dec> {
    match value {
        Value::Dec(value) => Ok(*value),
        Value::Int(value) => Dec::from_int(*value),
        other => Err(Error::Bug(format!("{other:?} is no number"))),
    }
}

fn is_same(left: &Value, right: &Value) -> Res<bool> {
    if matches!(left, Value::Int(_) | Value::Dec(_))
        && matches!(right, Value::Int(_) | Value::Dec(_))
    {
        return Ok(number(left)? == number(right)?);
    }
    Ok((left.is_empty() && right.is_empty()) || left == right)
}

/// No refusal here depends on the amount. One that would be too large stays at the limit.
fn unseen(sign: Sign, amount: Dec, by: Dec, is_by_unseen: bool) -> Res<Dec> {
    let is_bad = by.is_negative() || (sign == Sign::By && by.is_zero());
    if is_bad && !is_by_unseen {
        return Err(refuse(
            "숨은 금액에는 0보다 작은 수를 쓰거나 0으로 나눌 수 없습니다.",
        ));
    }
    let made = match sign {
        Sign::Plus => amount.add(by),
        Sign::Times => amount.mul(by),
        Sign::By => amount.div(by),
        _ => return Err(Error::Bug("not for an unseen amount".to_string())),
    };
    let most = Dec::from_int(MOST_UNSEEN)?;
    Ok(made.map_or(most, |made| made.min(most)))
}

fn two(sign: Sign, left: Value, right: Value) -> Res<Value> {
    match sign {
        Sign::Equal => return Ok(Value::Bool(is_same(&left, &right)?)),
        Sign::Differs => return Ok(Value::Bool(!is_same(&left, &right)?)),
        _ => {}
    }
    if matches!(left, Value::Date(_) | Value::Null) || matches!(right, Value::Date(_) | Value::Null)
    {
        return Ok(dates(sign, left, right));
    }
    let is_whole = matches!((&left, &right), (Value::Int(_), Value::Int(_)));
    let (left, right) = (number(&left)?, number(&right)?);
    let made = match sign {
        Sign::Less => return Ok(Value::Bool(left < right)),
        Sign::LessOrEqual => return Ok(Value::Bool(left <= right)),
        Sign::More => return Ok(Value::Bool(left > right)),
        Sign::MoreOrEqual => return Ok(Value::Bool(left >= right)),
        Sign::Plus => left.add(right)?,
        Sign::Minus => left.sub(right)?,
        Sign::Times => left.mul(right)?,
        Sign::By if right.is_zero() => return Err(refuse("0으로 나눌 수 없습니다.")),
        Sign::By => left.div(right)?,
        Sign::Min => left.min(right),
        Sign::Max => left.max(right),
        Sign::Equal | Sign::Differs | Sign::In => return Err(Error::Bug("not a sum".to_string())),
    };
    if is_whole && sign != Sign::By {
        // Whole numbers stay whole, since a field for them takes nothing else.
        let text = made.shown().replace(',', "");
        if let Ok(whole) = text.parse::<i64>() {
            return Ok(Value::Int(whole));
        }
        return Err(Error::Overflow);
    }
    Ok(Value::Dec(made))
}

/// Dates, one of which may be missing. What isn't there is neither before nor after.
fn dates(sign: Sign, left: Value, right: Value) -> Value {
    let is_there = !left.is_empty() && !right.is_empty();
    match sign {
        Sign::Less => Value::Bool(is_there && left < right),
        Sign::LessOrEqual => Value::Bool(is_there && left <= right),
        Sign::More => Value::Bool(is_there && left > right),
        Sign::MoreOrEqual => Value::Bool(is_there && left >= right),
        Sign::Min if is_there => left.min(right),
        Sign::Max if is_there => left.max(right),
        _ if left.is_empty() => right,
        _ => left,
    }
}
