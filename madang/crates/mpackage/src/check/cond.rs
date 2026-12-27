//! Conditions on records of a model, for searches and for declarations.

use super::expr::is_in;
use super::{Checker, Sort, Typed, alike};
use crate::fault::{Got, fault};
use crate::parse::{Ast, Form};
use mkernel::script::{Expr, Sign, Where};
use mkernel::{Domain, Op, Operand, Value};

impl Checker<'_> {
    /// The names on the left are fields of `model`.
    pub fn test(&mut self, ast: &Ast, model: &str) -> Got<Where> {
        let line = ast.line;
        Ok(match &ast.form {
            Form::And(left, right) => {
                let left = self.test(left, model)?;
                Where::And(vec![left, self.test(right, model)?])
            }
            Form::Or(left, right) => {
                let left = self.test(left, model)?;
                Where::Or(vec![left, self.test(right, model)?])
            }
            Form::Not(inner) => Where::Not(Box::new(self.test(inner, model)?)),
            Form::Path(parts) => {
                let path = parts.join(".");
                if self.walk(line, model, &path, false)? != Sort::YesNo {
                    return Err(fault(line, &format!("{path}: 예나 아니오가 아닙니다.")));
                }
                Where::Test(path, Op::In, Expr::Is(Value::Bool(true)))
            }
            Form::Two(sign, left, right) => {
                let Form::Path(parts) = &left.form else {
                    return Err(fault(line, "조건의 왼쪽에는 필드의 이름이 와야 합니다."));
                };
                let path = parts.join(".");
                let left = Typed {
                    expr: Expr::Is(Value::Null),
                    sort: self.walk(line, model, &path, false)?,
                    way: None,
                };
                let right = self.fixed(right)?;
                let fits = match sign {
                    Sign::In => is_in(&left, &right),
                    Sign::Equal | Sign::Differs => {
                        alike(&left, &right) && !matches!(left.sort, Sort::Links(_))
                    }
                    _ => {
                        matches!(left.sort, Sort::Whole | Sort::Number | Sort::Date)
                            && alike(&left, &right)
                            && right.sort != Sort::Empty
                    }
                };
                let op = match sign {
                    Sign::Equal | Sign::Differs | Sign::In => Some(Op::In),
                    Sign::Less => Some(Op::Less),
                    Sign::LessOrEqual => Some(Op::LessOrEqual),
                    Sign::More => Some(Op::Greater),
                    Sign::MoreOrEqual => Some(Op::GreaterOrEqual),
                    _ => None,
                };
                let op = op.filter(|_| fits);
                let op = op.ok_or_else(|| {
                    fault(
                        line,
                        &format!("{path}: 형식이 맞지 않거나 고를 수 없는 값과 견주었습니다."),
                    )
                })?;
                let test = Where::Test(path, op, right.expr);
                if *sign == Sign::Differs {
                    Where::Not(Box::new(test))
                } else {
                    test
                }
            }
            _ => return Err(fault(line, "조건으로 쓸 수 없습니다.")),
        })
    }

    /// The right side stands outside of the model, so its names need `this`.
    fn fixed(&mut self, ast: &Ast) -> Got<Typed> {
        let bare = std::mem::take(&mut self.bare);
        let found = self.expr(ast);
        self.bare = bare;
        found
    }

    /// The condition of a declaration, which is there before any record is.
    pub fn domain(&mut self, ast: Option<&Ast>, model: &str) -> Got<Domain> {
        let Some(ast) = ast else {
            return Ok(Domain::All);
        };
        let test = self.test(ast, model)?;
        domain(&test, ast.line)
    }
}

fn domain(test: &Where, line: usize) -> Got<Domain> {
    let all = |parts: &[Where]| -> Got<Vec<Domain>> {
        parts
            .iter()
            .map(|part: &Where| domain(part, line))
            .collect()
    };
    Ok(match test {
        Where::All => Domain::All,
        Where::Not(inner) => domain(inner, line)?.negate(),
        Where::And(parts) => Domain::And(all(parts)?),
        Where::Or(parts) => Domain::Or(all(parts)?),
        Where::Test(path, op, value) => Domain::Test {
            path: path.clone(),
            op: *op,
            value: operand(value).ok_or_else(|| {
                fault(
                    line,
                    "선언의 조건에는 적어 둔 값과 this의 필드만 쓸 수 있습니다.",
                )
            })?,
        },
    })
}

fn operand(value: &Expr) -> Option<Operand> {
    match value {
        Expr::Is(value) => Some(Operand::Value(value.clone())),
        Expr::Fixed(operand) => Some(operand.clone()),
        Expr::List(items) => {
            let mut values = Vec::new();
            for item in items {
                let Expr::Is(value) = item else {
                    return None;
                };
                values.push(value.clone());
            }
            Some(Operand::OneOf(values))
        }
        Expr::Get(_) => this_path(value).map(Operand::This),
        _ => None,
    }
}

fn this_path(value: &Expr) -> Option<String> {
    let Expr::Get(hop) = value else {
        return None;
    };
    match &hop.from {
        Expr::Name(name) if name == "this" => Some(hop.field.clone()),
        from => this_path(from).map(|way| format!("{way}.{}", hop.field)),
    }
}
