//! Calls of what the program offers, against its description there.

use super::{Checker, Mode, Sort, Typed, fits};
use crate::fault::{Got, fault};
use crate::parse::{Ast, Form};
use mkernel::script::{Call, Expr, Passed, PassedRows};
use mkernel::{Arg, ArgKind, Gives, Value};

impl Checker<'_> {
    pub(super) fn offer(
        &mut self,
        line: usize,
        name: &str,
        given: &[(String, Ast)],
    ) -> Got<(Call, Sort)> {
        let reg = self.reg;
        let offer = reg.offer(name);
        let offer =
            offer.ok_or_else(|| fault(line, &format!("{name}: 마당에 없는 호출입니다.")))?;
        if self.mode != Mode::Button {
            return Err(fault(
                line,
                "마당의 업무는 버튼의 do에서만 부를 수 있습니다.",
            ));
        }
        if !self.pack.head.uses.iter().any(|used| used == name) {
            return Err(fault(
                line,
                &format!("{name}을(를) 부른다고 머리의 uses에 적지 않았습니다."),
            ));
        }
        if offer.gives == Gives::Hidden && !self.is_private {
            return Err(fault(
                line,
                &format!("{name}은(는) private 안에서만 씁니다."),
            ));
        }
        let mut given = given;
        let mut args = Vec::new();
        if !offer.ways.is_empty() {
            let way = match given.split_first() {
                Some(((name, first), rest)) if name.is_empty() => {
                    given = rest;
                    match &first.form {
                        Form::Path(parts) => parts.join("."),
                        _ => String::new(),
                    }
                }
                _ => String::new(),
            };
            if !offer.ways.contains(&way) {
                let ways = offer.ways.join(", ");
                return Err(fault(
                    line,
                    &format!("맨 앞에 {ways} 가운데 하나를 적으십시오."),
                ));
            }
            args.push(("way".to_string(), Passed::One(Expr::Is(Value::Text(way)))));
        }
        args.extend(self.args(line, &offer.args, given)?);
        let sort = match &offer.gives {
            Gives::Hidden => Sort::Hidden,
            Gives::Link(model) => Sort::Link(model.clone()),
        };
        let name = name.to_string();
        Ok((Call { name, args }, sort))
    }

    fn args(
        &mut self,
        line: usize,
        known: &[Arg],
        given: &[(String, Ast)],
    ) -> Got<Vec<(String, Passed)>> {
        let mut found: Vec<(String, Passed)> = Vec::new();
        for (name, value) in given {
            let arg = known.iter().find(|arg| arg.name == *name);
            let arg = arg.ok_or_else(|| {
                fault(value.line, &format!("{name}: 이 호출이 모르는 이름입니다."))
            })?;
            if found.iter().any(|(key, _)| *key == arg.key) {
                return Err(fault(value.line, &format!("{name}: 두 번 적었습니다.")));
            }
            found.push((arg.key.clone(), self.arg(arg, value)?));
        }
        for arg in known.iter().filter(|arg| arg.is_required) {
            if !found.iter().any(|(key, _)| *key == arg.key) {
                return Err(fault(line, &format!("{}을(를) 적어야 합니다.", arg.name)));
            }
        }
        Ok(found)
    }

    fn arg(&mut self, arg: &Arg, ast: &Ast) -> Got<Passed> {
        let line = ast.line;
        let wrong = || fault(line, &format!("{}에 맞지 않는 값입니다.", arg.name));
        match &arg.kind {
            ArgKind::Fields(models) => {
                let Form::Named(values) = &ast.form else {
                    return Err(wrong());
                };
                let mut set = Vec::new();
                for (name, value) in values {
                    let mut models = models.iter();
                    let model = models.find(|model| self.owns(model, name));
                    let model = model.ok_or_else(|| {
                        fault(
                            value.line,
                            &format!("{name}: 이 모듈이 더한 필드가 아닙니다."),
                        )
                    })?;
                    set.push((name.clone(), self.value_for(value, model, name)?));
                }
                Ok(Passed::Set(set))
            }
            ArgKind::Rows(columns) => {
                let mut rows = Vec::new();
                match &ast.form {
                    Form::List(items) => {
                        for item in items {
                            rows.push(self.row(columns, item)?);
                        }
                    }
                    _ => rows.push(self.row(columns, ast)?),
                }
                Ok(Passed::Rows(rows))
            }
            kind => {
                let value = self.expr(ast)?;
                let is_right = match (kind, &value.sort) {
                    (ArgKind::Text, Sort::Text) => true,
                    (ArgKind::Number | ArgKind::Amount, Sort::Whole | Sort::Number) => true,
                    (ArgKind::Amount, Sort::Hidden) => true,
                    (ArgKind::Link(model), Sort::Link(given)) => model == given,
                    (ArgKind::Links(model), Sort::Link(given) | Sort::Links(given)) => {
                        model == given
                    }
                    (ArgKind::Seed(model), Sort::Link(given)) => {
                        model == given && matches!(value.expr, Expr::Seed(_))
                    }
                    _ => false,
                };
                if is_right {
                    Ok(Passed::One(value.expr))
                } else {
                    Err(wrong())
                }
            }
        }
    }

    fn row(&mut self, columns: &[Arg], ast: &Ast) -> Got<PassedRows> {
        let known = self.known();
        let (each, body) = match &ast.form {
            Form::Each(each) => {
                let list = self.each(ast.line, &each.name, &each.list)?;
                (Some((each.name.clone(), list)), &each.body)
            }
            Form::One(body) => (None, body.as_ref()),
            _ => (None, ast),
        };
        let Form::Named(values) = &body.form else {
            return Err(fault(ast.line, "줄은 (이름: 값, …)으로 적으십시오."));
        };
        let mut found = Vec::new();
        for (name, passed) in self.args(ast.line, columns, values)? {
            if let Passed::One(value) = passed {
                found.push((name, value));
            }
        }
        self.forget(known);
        Ok(PassedRows {
            each,
            values: found,
        })
    }

    /// A value for a field of the module.
    pub fn value_for(&mut self, ast: &Ast, model: &str, name: &str) -> Got<Expr> {
        let sort = self.field(ast.line, model, name)?;
        let value: Typed = self.expr(ast)?;
        if !fits(&sort, &value) {
            return Err(fault(ast.line, &format!("{name}에 맞지 않는 값입니다.")));
        }
        Ok(value.expr)
    }
}
