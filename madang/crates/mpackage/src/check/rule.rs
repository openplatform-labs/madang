//! Buttons, guards and reactions.

use super::{Checker, Mode, Sort, Typed};
use crate::fault::{Faults, Got, fault};
use crate::parse::{Ast, Form};
use crate::read::{AskDecl, ButtonDecl, KindDecl, ReceiveDecl, ReviewDecl, Said, Say};
use mkernel::script::{Ask, Button, Expr, Receive, Review, Rows, Shown, Statement};

/// Where the statements stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    Button,
    Private,
    Guard,
    React,
    Receive,
}

impl Checker<'_> {
    pub fn body(&mut self, said: &[Said], body: Body, faults: &mut Faults) -> Vec<Statement> {
        let known = self.known();
        let mut found = Vec::new();
        for said in said {
            let line = said.line;
            let statement = self.statement(&said.what, line, body, faults);
            found.extend(faults.keep(statement));
        }
        self.forget(known);
        found
    }

    fn statement(
        &mut self,
        say: &Say,
        line: usize,
        body: Body,
        faults: &mut Faults,
    ) -> Got<Statement> {
        let fits = match say {
            Say::Let(..) | Say::Each(..) => true,
            Say::Require(..) => matches!(body, Body::Button | Body::Guard | Body::Receive),
            Say::If(..) => body != Body::Private,
            Say::Set(..) | Say::Create(..) => {
                matches!(body, Body::Button | Body::React | Body::Receive)
            }
            Say::Call(_) => matches!(body, Body::Button | Body::Private),
            Say::Private(_) | Say::Send(_) => body == Body::Button,
        };
        if !fits {
            return Err(fault(line, "여기에는 쓸 수 없는 문장입니다."));
        }
        Ok(match say {
            Say::Let(name, value) => {
                let value = self.expr(value)?;
                self.name(line, name, &value)?;
                Statement::Let(name.clone(), value.expr)
            }
            Say::Require(test, text) => Statement::Require(self.yes_no(test)?, text.clone()),
            Say::If(test, then, other) => {
                let test = self.yes_no(test)?;
                let then = self.body(then, body, faults);
                Statement::If(test, then, self.body(other, body, faults))
            }
            Say::Each(name, list, inner) => {
                let known = self.known();
                let list = self.each(line, name, list)?;
                let inner = self.body(inner, body, faults);
                self.forget(known);
                Statement::Each(name.clone(), list, inner)
            }
            Say::Set(record, field, value) => {
                let record = self.expr(record)?;
                let Sort::Link(model) = &record.sort else {
                    return Err(fault(line, "set 뒤에는 문서.필드를 적으십시오."));
                };
                self.writable(line, model, field)?;
                Statement::Set {
                    value: self.value_for(value, model, field)?,
                    record: record.expr,
                    model: model.clone(),
                    field: field.clone(),
                }
            }
            Say::Create(model, values, name) => {
                if !self.has_made(model) {
                    return Err(fault(line, "자기 모델의 문서만 만들 수 있습니다."));
                }
                let mut set = Vec::new();
                for (field, value) in values {
                    self.writable(value.line, model, field)?;
                    set.push((field.clone(), self.value_for(value, model, field)?));
                }
                if !name.is_empty() {
                    let made = Typed {
                        expr: Expr::Name(name.clone()),
                        sort: Sort::Link(model.clone()),
                        way: None,
                    };
                    self.name(line, name, &made)?;
                }
                Statement::Create {
                    model: model.clone(),
                    values: set,
                    name: name.clone(),
                }
            }
            Say::Call(ast) => match &ast.form {
                Form::Call(name, args) if name.contains('.') => {
                    Statement::Call(self.offer(ast.line, name, args)?.0)
                }
                _ => return Err(fault(line, "모르는 문장입니다.")),
            },
            Say::Send(to) => {
                let to = self.expr(to)?;
                let this = self.expr(&crate::parse::at(
                    line,
                    Form::Path(vec!["this".to_string()]),
                ))?;
                let Sort::Link(model) = this.sort else {
                    return Err(fault(line, "보낼 문서가 없습니다."));
                };
                Statement::Send { model, to: to.expr }
            }
            Say::Private(inner) => {
                self.is_private = true;
                let inner = self.body(inner, Body::Private, faults);
                self.is_private = false;
                Statement::Private(inner)
            }
        })
    }

    fn writable(&self, line: usize, model: &str, field: &str) -> Got<()> {
        let mut own = self.pack.models.iter().filter(|own| own.name == model);
        let field = own.find_map(|own| own.fields.iter().find(|it| it.name == field));
        match field {
            Some(field)
                if field.formula.is_none()
                    && field.counted.is_none()
                    && !matches!(field.kind, KindDecl::Lines(..)) =>
            {
                Ok(())
            }
            Some(_) => Err(fault(line, "따라 나오는 값과 줄에는 적지 못합니다.")),
            None => Err(fault(line, "이 모듈이 선언한 필드에만 적을 수 있습니다.")),
        }
    }

    pub fn button(&mut self, button: &ButtonDecl, faults: &mut Faults) -> Button {
        self.mode = Mode::User;
        let review = button.review.as_ref().map(|it| self.review(it, faults));
        self.mode = Mode::Button;
        Button {
            review,
            body: self.body(&button.body, Body::Button, faults),
            done: button.done.clone(),
        }
    }

    /// The document that comes of it is the one record of its model that the body creates, whatever else happens.
    pub fn receive(
        &mut self,
        line: usize,
        model: &str,
        decl: &ReceiveDecl,
        faults: &mut Faults,
    ) -> Receive {
        let is_it = |said: &&Said| matches!(&said.what, Say::Create(made, ..) if made == model);
        let top = decl.body.iter().filter(is_it).count();
        if top != 1 || created(&decl.body, model) != 1 {
            let text = format!("do의 맨 바깥에서 {model}을(를) 꼭 한 번 create하십시오.");
            faults.add(line, &text);
        }
        let talks = self.pack.talks.iter().any(|talk| talk.model == model);
        if talks {
            for (name, kind, is_required) in [
                ("sender", KindDecl::Text, true),
                ("subject", KindDecl::Text, false),
                ("body", KindDecl::Multiline, false),
            ] {
                let mut parts = decl.parts.iter();
                let part = parts.find(|part| part.name == name && part.kind == kind);
                if !part.is_some_and(|part| part.is_required || !is_required) {
                    faults.add(line, "대화가 있는 문서로 받을 때에는 sender text required, subject text, body multiline을 적으십시오.");
                    break;
                }
            }
        }
        for part in &decl.parts {
            let sort = match part.kind {
                KindDecl::YesNo => Sort::YesNo,
                KindDecl::Integer => Sort::Whole,
                KindDecl::Number(_) => Sort::Number,
                KindDecl::Date => Sort::Date,
                _ => Sort::Text,
            };
            self.ask(&part.name, sort);
        }
        Receive {
            model: model.to_string(),
            body: self.body(&decl.body, Body::Receive, faults),
            is_letter: talks,
        }
    }

    fn review(&mut self, review: &ReviewDecl, faults: &mut Faults) -> Review {
        let mut found = Review::default();
        for rows in &review.rows {
            let rows = self.rows(rows, review.columns.len());
            found.rows.extend(faults.keep(rows));
        }
        if review.columns.is_empty() != review.rows.is_empty() {
            faults.add(review.line, "columns와 rows는 함께 적습니다.");
        }
        for watch in &review.watch {
            let watch = self.expr(watch);
            found.watch.extend(faults.keep(watch).map(|it| it.expr));
        }
        // Last, so that nothing above can use an answer that isn't there yet.
        for ask in &review.asks {
            let ask = self.asked(ask);
            found.asks.extend(faults.keep(ask));
        }
        found
    }

    fn asked(&mut self, ask: &AskDecl) -> Got<Ask> {
        let mut model = String::new();
        let sort = match &ask.kind {
            KindDecl::Text | KindDecl::Multiline => Sort::Text,
            KindDecl::YesNo => Sort::YesNo,
            KindDecl::Integer => Sort::Whole,
            KindDecl::Number(_) => Sort::Number,
            KindDecl::Date => Sort::Date,
            KindDecl::Link(to) if self.reg.has_model(to) => {
                model = to.clone();
                Sort::Link(to.clone())
            }
            _ => return Err(fault(ask.line, "물을 수 없는 종류이거나 없는 모델입니다.")),
        };
        if ask.name.starts_with("review_") {
            return Err(fault(ask.line, "review_로 시작하는 이름은 마당이 씁니다."));
        }
        self.ask(&ask.name, sort);
        Ok(Ask {
            name: ask.name.clone(),
            label: ask.label.clone(),
            model,
            is_required: ask.is_required,
        })
    }

    fn rows(&mut self, ast: &Ast, columns: usize) -> Got<Rows> {
        let known = self.known();
        let (each, body) = match &ast.form {
            Form::Each(each) => {
                let list = self.each(ast.line, &each.name, &each.list)?;
                (Some((each.name.clone(), list)), &each.body)
            }
            Form::One(body) => (None, body.as_ref()),
            _ => return Err(fault(ast.line, "rows 뒤에는 each나 one을 적으십시오.")),
        };
        let cells = match &body.form {
            Form::List(cells) => cells.clone(),
            _ => vec![body.clone()],
        };
        if cells.len() != columns {
            return Err(fault(ast.line, "칸의 수가 columns와 다릅니다."));
        }
        let mut found = Vec::new();
        for cell in &cells {
            let parts = match &cell.form {
                Form::List(parts) => parts.clone(),
                _ => vec![cell.clone()],
            };
            let mut shown = Vec::new();
            for part in &parts {
                shown.push(self.shown(part)?);
            }
            found.push(shown);
        }
        self.forget(known);
        Ok(Rows { each, cells: found })
    }

    fn shown(&mut self, ast: &Ast) -> Got<Shown> {
        let value = self.expr(ast)?;
        let (model, options) = match value.sort {
            Sort::Link(model) => (model, Vec::new()),
            Sort::Choice(options) => (String::new(), options),
            Sort::Links(_) | Sort::List(_) | Sort::Other => {
                return Err(fault(ast.line, "한 칸에 보일 수 없는 값입니다."));
            }
            _ => (String::new(), Vec::new()),
        };
        Ok(Shown {
            value: value.expr,
            model,
            options,
        })
    }
}

/// How often it stands there, also inside others.
fn created(body: &[Said], model: &str) -> usize {
    let count = |said: &Said| match &said.what {
        Say::Create(made, ..) => usize::from(made == model),
        Say::If(_, then, other) => created(then, model).saturating_add(created(other, model)),
        Say::Each(_, _, inner) | Say::Private(inner) => created(inner, model),
        _ => 0,
    };
    body.iter().map(count).sum()
}
