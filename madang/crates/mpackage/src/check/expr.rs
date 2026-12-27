//! Expressions.

use super::{Checker, Mode, Named, Sort, Typed, alike};
use crate::fault::{Got, fault};
use crate::parse::{Ast, Each, FindAst, Form};
use mkernel::script::{Expr, Find, Fold, Hop, Sign, Where};
use mkernel::{Operand, Value};

const COMPANY: &str = "res.company";
const CURRENCY: &str = "res.currency";

fn typed(expr: Expr, sort: Sort) -> Typed {
    Typed {
        expr,
        sort,
        way: None,
    }
}

impl Checker<'_> {
    pub fn expr(&mut self, ast: &Ast) -> Got<Typed> {
        let line = ast.line;
        Ok(match &ast.form {
            Form::Is(value) => {
                let sort = match value {
                    Value::Null => Sort::Empty,
                    Value::Bool(_) => Sort::YesNo,
                    Value::Int(_) => Sort::Whole,
                    Value::Dec(_) => Sort::Number,
                    _ => Sort::Text,
                };
                typed(Expr::Is(value.clone()), sort)
            }
            Form::Path(parts) => self.path(line, parts)?,
            Form::List(items) => {
                let mut found = Vec::new();
                for item in items {
                    found.push(self.expr(item)?);
                }
                let exprs = found.iter().map(|it| it.expr.clone()).collect();
                typed(Expr::List(exprs), Sort::List(found))
            }
            Form::Not(inner) => {
                let inner = Box::new(self.yes_no(inner)?);
                typed(Expr::Not(inner), Sort::YesNo)
            }
            Form::And(left, right) => {
                let left = Box::new(self.yes_no(left)?);
                typed(Expr::And(left, Box::new(self.yes_no(right)?)), Sort::YesNo)
            }
            Form::Or(left, right) => {
                let left = Box::new(self.yes_no(left)?);
                typed(Expr::Or(left, Box::new(self.yes_no(right)?)), Sort::YesNo)
            }
            Form::Two(sign, left, right) => {
                let (left, right) = (self.expr(left)?, self.expr(right)?);
                two(line, *sign, left, right)?
            }
            Form::Fold(fold, each) => self.fold(*fold, each)?,
            Form::Find(find) => self.find(line, find, false)?,
            Form::Call(name, args) => self.call(line, name, args)?,
            Form::Named(_) | Form::Each(_) | Form::One(_) => {
                return Err(fault(line, "여기에는 값 하나가 와야 합니다."));
            }
        })
    }

    pub fn yes_no(&mut self, ast: &Ast) -> Got<Expr> {
        let found = self.expr(ast)?;
        if found.sort != Sort::YesNo {
            return Err(fault(
                ast.line,
                "여기에는 예나 아니오가 되는 조건이 와야 합니다.",
            ));
        }
        Ok(found.expr)
    }

    fn path(&mut self, line: usize, parts: &[String]) -> Got<Typed> {
        let Some((first, mut rest)) = parts.split_first() else {
            return Err(fault(line, "이름이 비어 있습니다."));
        };
        let known = self.names.iter().rev().find(|known| known.name == *first);
        let is_fixed = self.mode == Mode::Formula;
        let mut found = match first.as_str() {
            _ if known.is_some() => {
                let known = known.cloned().ok_or_else(|| fault(line, ""))?;
                Typed {
                    expr: Expr::Name(known.name),
                    sort: known.sort,
                    way: known.way,
                }
            }
            _ if !self.bare.is_empty() && self.reg.field(&self.bare, first).is_ok() => {
                rest = parts;
                Typed {
                    expr: Expr::Name("this".to_string()),
                    sort: Sort::Link(self.bare.clone()),
                    way: Some(String::new()),
                }
            }
            "today" | "me" | "my_company" | "my_companies" if is_fixed => {
                let text = format!("{first}: 늘 따라 나오는 값에는 문서의 값만 쓸 수 있습니다.");
                return Err(fault(line, &text));
            }
            "today" => typed(Expr::Fixed(Operand::Today), Sort::Date),
            "me" => typed(
                Expr::Fixed(Operand::Me),
                Sort::Link("res.users".to_string()),
            ),
            "my_company" => typed(
                Expr::Fixed(Operand::MyCompany),
                Sort::Link(COMPANY.to_string()),
            ),
            "my_companies" => typed(
                Expr::Fixed(Operand::MyCompanies),
                Sort::Links(COMPANY.to_string()),
            ),
            "seed" => {
                let name = rest.first().cloned().unwrap_or_default();
                let mut seeds = self.pack.seeds.iter();
                let seed = seeds.find(|seed| seed.name == name);
                let seed =
                    seed.ok_or_else(|| fault(line, &format!("{name}: 심은 적이 없습니다.")))?;
                rest = rest.get(1..).unwrap_or(&[]);
                typed(
                    Expr::Seed(format!("{}.{name}", self.pack.head.name)),
                    Sort::Link(seed.model.clone()),
                )
            }
            "ask" => {
                let name = rest.first().cloned().unwrap_or_default();
                let ask = self.asks.iter().find(|(known, _)| *known == name);
                let (_, sort) =
                    ask.ok_or_else(|| fault(line, &format!("{name}: 묻지 않았습니다.")))?;
                rest = rest.get(1..).unwrap_or(&[]);
                typed(Expr::Ask(name), sort.clone())
            }
            _ => return Err(fault(line, &format!("{first}: 모르는 이름입니다."))),
        };
        for name in rest {
            found = self.hop(line, found, name)?;
        }
        Ok(found)
    }

    fn hop(&mut self, line: usize, from: Typed, name: &str) -> Got<Typed> {
        let model = match &from.sort {
            Sort::Link(model) => model.clone(),
            Sort::Links(_) => {
                return Err(fault(
                    line,
                    &format!("{name}: 앞이 목록이므로 each로 하나씩 읽으십시오."),
                ));
            }
            _ => return Err(fault(line, &format!("{name}: 앞이 문서가 아닙니다."))),
        };
        let sort = self.field(line, &model, name)?;
        let way = from.way.as_ref().map(|way| join(way, name));
        self.reads.extend(way.clone());
        Ok(Typed {
            expr: Expr::Get(Box::new(Hop {
                from: from.expr,
                is_own: self.owns(&model, name),
                model,
                field: name.to_string(),
            })),
            sort,
            way,
        })
    }

    /// Gives a name to something from here on. A name never changes, so it can't be given twice.
    pub fn name(&mut self, line: usize, name: &str, value: &Typed) -> Got<()> {
        let is_known = self.names.iter().any(|known| known.name == name);
        if is_known || crate::read::RESERVED.contains(&name) {
            return Err(fault(line, &format!("{name}: 이미 쓰이는 이름입니다.")));
        }
        if matches!(value.sort, Sort::List(_)) {
            return Err(fault(line, "적어 둔 목록에는 이름을 붙이지 못합니다."));
        }
        self.names.push(Named {
            name: name.to_string(),
            sort: value.sort.clone(),
            way: value.way.clone(),
        });
        Ok(())
    }

    /// How many names there are, for `forget`.
    pub fn known(&self) -> usize {
        self.names.len()
    }

    pub fn forget(&mut self, known: usize) {
        self.names.truncate(known);
    }

    pub fn ask(&mut self, name: &str, sort: Sort) {
        self.asks.push((name.to_string(), sort));
    }

    /// The list, and the name for each of its records. The name is known until `forget`.
    pub fn each(&mut self, line: usize, name: &str, list: &Ast) -> Got<Expr> {
        let list = self.expr(list)?;
        let Sort::Links(model) = &list.sort else {
            return Err(fault(line, "each는 문서의 목록에만 씁니다."));
        };
        let one = Typed {
            expr: Expr::Name(name.to_string()),
            sort: Sort::Link(model.clone()),
            way: list.way.clone(),
        };
        self.reads.extend(list.way.clone());
        self.name(line, name, &one)?;
        Ok(list.expr)
    }

    fn fold(&mut self, fold: Fold, each: &Each) -> Got<Typed> {
        let line = each.body.line;
        let known = self.known();
        let list = self.each(line, &each.name, &each.list)?;
        let body = self.expr(&each.body)?;
        self.forget(known);
        let is_unseen = body.sort == Sort::Hidden;
        let sort = match (fold, &body.sort) {
            (Fold::All | Fold::Any, Sort::YesNo) => Sort::YesNo,
            (Fold::Sum, Sort::Whole | Sort::Number | Sort::Hidden) => body.sort.clone(),
            _ => return Err(fault(line, "sum에는 수, all과 any에는 조건이 와야 합니다.")),
        };
        let expr = Expr::Fold {
            fold,
            name: each.name.clone(),
            list: Box::new(list),
            each: Box::new(body.expr),
        };
        if is_unseen {
            // Holds the sum below the limit too.
            return Ok(unseen(Sign::Plus, expr, Expr::Is(Value::Int(0)), false));
        }
        Ok(typed(expr, sort))
    }

    fn find(&mut self, line: usize, find: &FindAst, is_first: bool) -> Got<Typed> {
        if self.mode == Mode::Formula {
            return Err(fault(line, "늘 따라 나오는 값에서는 찾을 수 없습니다."));
        }
        if !self.reg.has_model(&find.model) {
            return Err(fault(line, &format!("{}: 없는 모델입니다.", find.model)));
        }
        if !self.has_made(&find.model) && !self.pack.head.reads.contains_key(&find.model) {
            let text = format!(
                "{}을(를) 읽는다고 머리의 reads에 적지 않았습니다.",
                find.model
            );
            return Err(fault(line, &text));
        }
        if self.mode == Mode::Full && self.reg.is_secret_model(&find.model) {
            let text = format!(
                "{}은(는) 아무나 볼 수 없어 여기서 찾지 못합니다.",
                find.model
            );
            return Err(fault(line, &text));
        }
        let test = match &find.test {
            Some(test) => self.test(test, &find.model)?,
            None => Where::All,
        };
        self.order(line, &find.model, &find.order)?;
        let expr = Expr::Find(Box::new(Find {
            model: find.model.clone(),
            test,
            order: find.order.clone(),
            is_first,
        }));
        Ok(typed(expr, Sort::Links(find.model.clone())))
    }

    /// `name, date desc`
    pub fn order(&self, line: usize, model: &str, order: &str) -> Got<()> {
        if order.is_empty() {
            return Ok(());
        }
        let bad = |_| fault(line, &format!("{order}: 차례를 알 수 없습니다."));
        self.reg.check_order(model, order).map_err(bad)?;
        for key in order.split(',') {
            let path = key.split_whitespace().next().unwrap_or_default();
            if path != "id" {
                self.walk(line, model, path, false)?;
            }
        }
        Ok(())
    }

    fn call(&mut self, line: usize, name: &str, args: &[(String, Ast)]) -> Got<Typed> {
        if name.contains('.') {
            let (call, sort) = self.offer(line, name, args)?;
            return Ok(typed(Expr::Call(Box::new(call)), sort));
        }
        let wrong = || fault(line, &format!("{name}에 준 값이 맞지 않습니다."));
        if args.iter().any(|(name, _)| !name.is_empty()) {
            return Err(wrong());
        }
        let values: Vec<&Ast> = args.iter().map(|(_, value)| value).collect();
        match (name, values.as_slice()) {
            ("first", [one]) if matches!(one.form, Form::Find(_)) => {
                let Form::Find(find) = &one.form else {
                    return Err(wrong());
                };
                let found = self.find(line, find, true)?;
                let sort = Sort::Link(find.model.clone());
                Ok(typed(Expr::First(Box::new(found.expr)), sort))
            }
            ("count" | "first", [one]) => {
                let list = self.expr(one)?;
                let Sort::Links(model) = list.sort else {
                    return Err(wrong());
                };
                if name == "count" {
                    return Ok(typed(Expr::Count(Box::new(list.expr)), Sort::Whole));
                }
                Ok(Typed {
                    expr: Expr::First(Box::new(list.expr)),
                    sort: Sort::Link(model),
                    way: list.way,
                })
            }
            ("min" | "max", [left, right]) => {
                let (left, right) = (self.expr(left)?, self.expr(right)?);
                let sign = if name == "min" { Sign::Min } else { Sign::Max };
                two(line, sign, left, right)
            }
            ("round", [value, to]) => {
                let (value, to) = (self.expr(value)?, self.expr(to)?);
                let is_unit = to.sort == Sort::Link(CURRENCY.to_string());
                let is_digits = matches!(to.expr, Expr::Is(Value::Int(0..=6)));
                if !(is_unit || is_digits) || number(&value.sort).is_none() {
                    return Err(wrong());
                }
                let sort = match value.sort {
                    Sort::Hidden => Sort::Hidden,
                    _ => Sort::Number,
                };
                let expr = Expr::Round(Box::new(value.expr), Box::new(to.expr));
                Ok(typed(expr, sort))
            }
            ("count" | "first" | "min" | "max" | "round", _) => Err(wrong()),
            _ => Err(fault(line, &format!("{name}: 모르는 셈입니다."))),
        }
    }
}

fn join(way: &str, name: &str) -> String {
    if way.is_empty() {
        name.to_string()
    } else {
        format!("{way}.{name}")
    }
}

fn number(sort: &Sort) -> Option<Sort> {
    match sort {
        Sort::Whole | Sort::Number | Sort::Hidden => Some(sort.clone()),
        _ => None,
    }
}

fn unseen(sign: Sign, amount: Expr, by: Expr, is_by_unseen: bool) -> Typed {
    let expr = Expr::Unseen {
        sign,
        amount: Box::new(amount),
        by: Box::new(by),
        is_by_unseen,
    };
    typed(expr, Sort::Hidden)
}

fn two(line: usize, sign: Sign, left: Typed, right: Typed) -> Got<Typed> {
    let is_seen = |typed: &Typed| matches!(typed.sort, Sort::Whole | Sort::Number);
    let is_unseen = |typed: &Typed| typed.sort == Sort::Hidden;
    if is_unseen(&left) || is_unseen(&right) {
        // Whether it works out must never depend on the amount: the user sees whether it has.
        return match sign {
            Sign::Plus if is_unseen(&left) && is_unseen(&right) => {
                Ok(unseen(sign, left.expr, right.expr, true))
            }
            Sign::Plus | Sign::Times | Sign::By if is_unseen(&left) && is_seen(&right) => {
                Ok(unseen(sign, left.expr, right.expr, false))
            }
            Sign::Plus | Sign::Times if is_seen(&left) => {
                Ok(unseen(sign, right.expr, left.expr, false))
            }
            _ => Err(fault(
                line,
                "숨은 금액에는 더하기, 보이는 수를 곱하기, 보이는 수로 나누기만 할 수 있습니다.",
            )),
        };
    }
    let is_ordered = |sort: &Sort| matches!(sort, Sort::Whole | Sort::Number | Sort::Date);
    let sort = match sign {
        Sign::Equal | Sign::Differs => alike(&left, &right).then_some(Sort::YesNo),
        Sign::Less | Sign::LessOrEqual | Sign::More | Sign::MoreOrEqual => {
            (is_ordered(&left.sort) && alike(&left, &right)).then_some(Sort::YesNo)
        }
        Sign::In => is_in(&left, &right).then_some(Sort::YesNo),
        Sign::Min | Sign::Max if left.sort == Sort::Date && right.sort == Sort::Date => {
            Some(Sort::Date)
        }
        Sign::Plus | Sign::Minus | Sign::Times | Sign::By | Sign::Min | Sign::Max => {
            match (number(&left.sort), number(&right.sort)) {
                (Some(Sort::Whole), Some(Sort::Whole)) if sign != Sign::By => Some(Sort::Whole),
                (Some(_), Some(_)) => Some(Sort::Number),
                _ => None,
            }
        }
    };
    let sort = sort.ok_or_else(|| {
        fault(
            line,
            "두 값의 형식이 맞지 않거나, 고를 수 없는 값과 견주었습니다.",
        )
    })?;
    let expr = Expr::Two(sign, Box::new(left.expr), Box::new(right.expr));
    Ok(typed(expr, sort))
}

pub fn is_in(left: &Typed, right: &Typed) -> bool {
    match (&left.sort, &right.sort) {
        (Sort::Link(one), Sort::Links(many)) => one == many,
        (_, Sort::List(items)) => items.iter().all(|item| alike(left, item)),
        _ => false,
    }
}
