//! Buttons, guards and reactions, and the statements in them.

use super::model::kind;
use super::{
    AskDecl, ButtonDecl, KindDecl, Names, ReviewDecl, RuleDecl, RuleKind, Said, Say, alone, title,
    unknown,
};
use crate::fault::{Faults, Got, fault};
use crate::parse::{self, Cursor, Form};
use crate::text::Line;

pub fn button(
    at: &mut Cursor<'_>,
    line: &Line,
    names: &mut Names,
    faults: &mut Faults,
) -> Got<RuleDecl> {
    let mut button = ButtonDecl {
        name: at.short_name()?,
        ..ButtonDecl::default()
    };
    at.must_word("on")?;
    let model = at.name()?;
    button.label = at.text()?;
    at.must_word("for")?;
    button.groups = at.names()?;
    button.test = at.condition()?;
    at.end()?;
    names.take(line.no, &format!("button of {model}"), &button.name)?;
    let mut has_body = false;
    for below in &line.below {
        let mut at = Cursor::new(below);
        let read = match at.name() {
            Ok(word) => match word.as_str() {
                "done" => at.text().and_then(|text| {
                    button.done = text;
                    at.end()?;
                    alone(below)
                }),
                "review" => review(&mut at, below, faults).map(|it| button.review = Some(it)),
                "do" => {
                    has_body = true;
                    button.body = body(&below.below, faults);
                    at.end()
                }
                _ => unknown(below, &word),
            },
            Err(fault) => Err(fault),
        };
        faults.keep(read);
    }
    if !has_body {
        faults.add(line.no, "버튼에 do가 없습니다.");
    }
    Ok(RuleDecl {
        line: line.no,
        title: title(line),
        model,
        what: RuleKind::Button(Box::new(button)),
    })
}

fn review(at: &mut Cursor<'_>, line: &Line, faults: &mut Faults) -> Got<ReviewDecl> {
    let mut review = ReviewDecl {
        line: line.no,
        title: at.text()?,
        ..ReviewDecl::default()
    };
    at.must_word("confirm")?;
    review.confirm = at.text()?;
    at.end()?;
    for below in &line.below {
        let read = in_review(below, &mut review);
        faults.keep(read);
    }
    Ok(review)
}

fn in_review(line: &Line, review: &mut ReviewDecl) -> Got<()> {
    let mut at = Cursor::new(line);
    let word = at.name()?;
    match word.as_str() {
        "columns" => loop {
            review.columns.push(at.text()?);
            if !at.takes(",") {
                break;
            }
        },
        "rows" => review.rows.push(at.expr()?),
        "watch" => loop {
            review.watch.push(at.expr()?);
            if !at.takes(",") {
                break;
            }
        },
        "ask" => {
            let name = at.short_name()?;
            let kind = kind(&mut at)?;
            if matches!(
                kind,
                KindDecl::Choice(_) | KindDecl::Money(_) | KindDecl::Lines(..)
            ) {
                return Err(fault(line.no, "이 종류는 물을 수 없습니다."));
            }
            if review.asks.iter().any(|ask| ask.name == name) {
                return Err(fault(line.no, &format!("{name}: 두 번 적었습니다.")));
            }
            review.asks.push(AskDecl {
                line: line.no,
                name,
                label: at.text()?,
                kind,
                is_required: at.takes_word("required"),
            });
        }
        _ => return unknown(line, &word),
    }
    at.end()?;
    alone(line)
}

pub fn guard(
    at: &mut Cursor<'_>,
    line: &Line,
    is_guard: bool,
    faults: &mut Faults,
) -> Got<RuleDecl> {
    at.must_word("on")?;
    let model = at.name()?;
    at.must_word("when")?;
    let when = at.names()?;
    at.end()?;
    let body = body(&line.below, faults);
    if body.is_empty() {
        faults.add(line.no, "규칙이 비어 있습니다.");
    }
    Ok(RuleDecl {
        line: line.no,
        title: title(line),
        model,
        what: if is_guard {
            RuleKind::Guard(when, body)
        } else {
            RuleKind::React(when, body)
        },
    })
}

pub(super) fn body(lines: &[Line], faults: &mut Faults) -> Vec<Said> {
    let mut found: Vec<Said> = Vec::new();
    for line in lines {
        let mut at = Cursor::new(line);
        if at.takes_word("else") {
            let other = body(&line.below, faults);
            match found.last_mut().map(|last| &mut last.what) {
                Some(Say::If(_, _, place)) if place.is_empty() && at.is_done() => *place = other,
                _ => faults.add(line.no, "else는 if 다음에 혼자 적습니다."),
            }
            continue;
        }
        let said = statement(line, faults);
        found.extend(faults.keep(said).map(|what| Said {
            line: line.no,
            what,
        }));
    }
    found
}

fn statement(line: &Line, faults: &mut Faults) -> Got<Say> {
    let mut at = Cursor::new(line);
    let start = at.name()?;
    let said = match start.as_str() {
        "if" => {
            let test = at.expr()?;
            at.end()?;
            return Ok(Say::If(test, body(&line.below, faults), Vec::new()));
        }
        "for" => {
            at.must_word("each")?;
            let name = at.short_name()?;
            at.must_word("in")?;
            let list = at.expr()?;
            at.end()?;
            return Ok(Say::Each(name, list, body(&line.below, faults)));
        }
        "private" => {
            at.end()?;
            return Ok(Say::Private(body(&line.below, faults)));
        }
        "let" => {
            let name = at.short_name()?;
            at.must("=")?;
            Say::Let(name, at.expr()?)
        }
        "require" => {
            let test = at.expr()?;
            at.must_word("else")?;
            Say::Require(test, at.text()?)
        }
        "set" => {
            let place = at.line();
            let path = at.name()?;
            let (way, field) = path
                .rsplit_once('.')
                .ok_or_else(|| fault(place, "set 뒤에는 문서.필드를 적으십시오."))?;
            let way = way.split('.').map(|part: &str| part.to_string()).collect();
            at.must("=")?;
            let record = parse::at(place, Form::Path(way));
            Say::Set(record, field.to_string(), at.expr()?)
        }
        "create" => {
            let model = at.name()?;
            let place = at.line();
            let values = match at.expr()?.form {
                Form::Named(values) => values,
                _ => return Err(fault(place, "(필드: 값, …)을 적으십시오.")),
            };
            let name = if at.takes_word("as") {
                at.short_name()?
            } else {
                String::new()
            };
            Say::Create(model, values, name)
        }
        _ => {
            at = Cursor::new(line);
            Say::Call(at.expr()?)
        }
    };
    at.end()?;
    alone(line)?;
    Ok(said)
}
