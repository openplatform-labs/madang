//! Carries out what `check` has let through. Everything counts against the limits of the transaction, and every mistake
//! is an error that takes the transaction back.

mod review;
mod value;

use mbase::{Error, Res};
use mkernel::script::{Call, Duty, Expr, Given, Passed, PassedRows, Script, Statement};
use mkernel::{Cmd, Letter, Outcome, Tx, Vals, Value, Way, field};

pub use review::{TABLE, cell};

/// The most records that `each` goes through, and that a search gives.
const MOST: usize = 32;

/// The `ScriptFn` of every script from a file.
pub fn run(tx: &mut Tx, script: &Script, ids: &[i64], args: &Vals) -> Res<Given> {
    let mut run = Run {
        module: &script.module,
        names: Vec::new(),
        args,
        is_private: false,
        made: Vec::new(),
    };
    match &script.duty {
        Duty::Guard(body) | Duty::React(body) => {
            for id in ids {
                run.about(*id);
                run.body(tx, body)?;
            }
        }
        Duty::Default(value) => return Ok(Given::Value(run.value(tx, value)?)),
        Duty::Compute(field, value) => {
            for id in ids {
                run.about(*id);
                let value = run.value(tx, value)?;
                tx.assign(&script.model, *id, field, value)?;
            }
        }
        Duty::Count {
            field: name,
            model,
            link,
            test,
        } => {
            for id in ids {
                tx.count_step()?;
                let count = tx.count(model, field(link).eq(*id).and(test.clone()))?;
                tx.assign(&script.model, *id, name, count)?;
            }
        }
        Duty::Review(review) => {
            run.about(one(ids)?);
            let args = run.review(tx, review)?;
            let name = review.name.clone();
            return Ok(Given::Outcome(Outcome::Dialog { name, args }));
        }
        Duty::Button(button) => {
            run.about(one(ids)?);
            if let Some(review) = &button.review {
                run.compare(tx, review)?;
            }
            run.body(tx, &button.body)?;
            return Ok(Given::Outcome(if button.done.is_empty() {
                Outcome::Done
            } else {
                Outcome::Notice(button.done.clone())
            }));
        }
        Duty::Receive(receive) => {
            run.body(tx, &receive.body)?;
            let made = run.made.iter().find(|(model, _)| *model == receive.model);
            let (model, id) = made
                .cloned()
                .ok_or_else(|| Error::Bug("nothing was made of it".to_string()))?;
            if receive.is_letter {
                tx.count_call()?;
                let letter = Letter {
                    way: Way::In,
                    other: args.text("sender"),
                    subject: args.text("subject"),
                    body: args.text("body"),
                };
                // The account of the connection may bring a letter, and need not be able to read the document.
                tx.sudo(|tx| tx.add_message(&model, id, &letter))?;
            }
            return Ok(Given::Document(model, id));
        }
        Duty::Seed { key, values } => {
            if tx.xid(key).is_err() {
                let values = run.values(tx, values)?;
                tx.seed(key, &script.model, values)?;
            }
        }
    }
    Ok(Given::Nothing)
}

fn one(ids: &[i64]) -> Res<i64> {
    match ids {
        [id] => Ok(*id),
        _ => Err(refuse("한 번에 한 건씩 처리하십시오.")),
    }
}

fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}

/// One address, and nothing with which a mail program would make several of it or call it by another name.
fn is_address(text: &str) -> bool {
    let is_odd = |it: char| it.is_whitespace() || it.is_control() || "<>,;:\"()[]\\".contains(it);
    let (name, place) = text.split_once('@').unwrap_or_default();
    !name.is_empty() && !place.is_empty() && !place.contains('@') && !text.contains(is_odd)
}

struct Run<'s> {
    module: &'s str,
    /// `this` first, then what `let` and `each` have named.
    names: Vec<(String, Value)>,
    /// The answers to a review, and what was shown in it.
    args: &'s Vals,
    is_private: bool,
    /// What `create` has made.
    made: Vec<(String, i64)>,
}

impl Run<'_> {
    /// Starts again with this record.
    fn about(&mut self, id: i64) {
        self.names = vec![("this".to_string(), Value::Ref(id))];
    }

    fn this(&self) -> Vec<i64> {
        let this = self.names.first().and_then(|(_, value)| value.as_ref_id());
        this.into_iter().collect()
    }

    fn body(&mut self, tx: &mut Tx, body: &[Statement]) -> Res<()> {
        let known = self.names.len();
        for statement in body {
            tx.count_step()?;
            self.statement(tx, statement)?;
        }
        self.names.truncate(known);
        Ok(())
    }

    fn statement(&mut self, tx: &mut Tx, statement: &Statement) -> Res<()> {
        match statement {
            Statement::Let(name, value) => {
                let value = self.value(tx, value)?;
                self.names.push((name.clone(), value));
            }
            Statement::Require(test, text) => {
                if !self.holds(tx, test)? {
                    return Err(refuse(text));
                }
            }
            Statement::If(test, then, other) => {
                let body = if self.holds(tx, test)? { then } else { other };
                self.body(tx, body)?;
            }
            Statement::Each(name, list, body) => {
                for id in self.records(tx, list)? {
                    self.names.push((name.clone(), Value::Ref(id)));
                    self.body(tx, body)?;
                    self.names.pop();
                }
            }
            Statement::Set {
                record,
                model,
                field,
                value,
            } => {
                let record = self.value(tx, record)?.as_ref_id();
                let record =
                    record.ok_or_else(|| refuse("비어 있는 연결에는 적을 수 없습니다."))?;
                let value = self.value(tx, value)?;
                tx.count_call()?;
                // The check has made sure that the field is one of the module.
                tx.sudo(|tx| tx.set(model, record, field, value))?;
            }
            Statement::Create {
                model,
                values,
                name,
            } => {
                let values = self.values(tx, values)?;
                tx.count_call()?;
                let made = tx.sudo(|tx| tx.create(model, values))?;
                self.made.push((model.clone(), made));
                if !name.is_empty() {
                    self.names.push((name.clone(), Value::Ref(made)));
                }
            }
            Statement::Call(call) => {
                self.call(tx, call)?;
            }
            Statement::Send { model, to } => {
                let to = match self.value(tx, to)? {
                    Value::Text(to) => to.trim().to_string(),
                    _ => String::new(),
                };
                let this = one(&self.this())?;
                if !is_address(&to) {
                    return Err(refuse(
                        "받는 사람에게 적힌 이메일이 주소 하나가 아닙니다. 거래처에서 고치십시오.",
                    ));
                }
                tx.count_call()?;
                let letter = Letter {
                    way: Way::Out,
                    other: to,
                    subject: self.args.text("subject"),
                    body: self.args.text("body"),
                };
                tx.add_message(model, this, &letter)?;
            }
            Statement::Private(body) => {
                self.is_private = true;
                self.body(tx, body)?;
                self.is_private = false;
            }
        }
        Ok(())
    }

    fn values(&mut self, tx: &mut Tx, values: &[(String, Expr)]) -> Res<Vals> {
        let mut found = Vals::new();
        for (name, value) in values {
            let value = self.value(tx, value)?;
            found.put(name, value);
        }
        Ok(found)
    }

    fn call(&mut self, tx: &mut Tx, call: &Call) -> Res<Value> {
        let offer = tx.registry().offer(&call.name);
        let run = offer
            .map(|offer| offer.run)
            .ok_or_else(|| Error::Bug(format!("{} is not offered", call.name)))?;
        let mut args = Vals::new();
        for (name, passed) in &call.args {
            match passed {
                Passed::One(value) => {
                    let found = self.value(tx, value)?;
                    self.recheck(tx, value, &found)?;
                    args.put(name, found);
                }
                Passed::Set(values) => {
                    let row = self.values(tx, values)?;
                    args.put(name, vec![Cmd::Create(row)]);
                }
                Passed::Rows(rows) => {
                    let mut found = Vec::new();
                    for rows in rows {
                        self.rows(tx, rows, &mut found)?;
                    }
                    args.put(name, found);
                }
            }
        }
        tx.count_call()?;
        run(tx, self.module, &args)
    }

    fn rows(&mut self, tx: &mut Tx, rows: &PassedRows, found: &mut Vec<Cmd>) -> Res<()> {
        let Some((name, list)) = &rows.each else {
            found.push(Cmd::Create(self.values(tx, &rows.values)?));
            return Ok(());
        };
        for id in self.records(tx, list)? {
            self.names.push((name.clone(), Value::Ref(id)));
            found.push(Cmd::Create(self.values(tx, &rows.values)?));
            self.names.pop();
        }
        Ok(())
    }

    /// What `limit` let in when the field was written may have changed since, such as the kind of an account.
    fn recheck(&mut self, tx: &mut Tx, value: &Expr, found: &Value) -> Res<()> {
        let Expr::Get(hop) = value else {
            return Ok(());
        };
        if hop.is_own
            && found.as_ref_id().is_some()
            && let Some(record) = self.value(tx, &hop.from)?.as_ref_id()
        {
            tx.recheck_limit(&hop.model, record, &hop.field)?;
        }
        Ok(())
    }
}
