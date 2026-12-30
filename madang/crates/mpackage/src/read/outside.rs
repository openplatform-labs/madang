//! What a module has to do with people outside: what it receives, about what it talks with them, and to whom it sends.

use super::model::kind;
use super::rule::body;
use super::{
    AskDecl, ButtonDecl, KindDecl, Names, ReceiveDecl, ReviewDecl, RuleDecl, RuleKind, Said, Say,
    SendDecl, TalkDecl, alone, title,
};
use crate::fault::{Faults, Got, fault};
use crate::parse::{self, Ast, Cursor, Form};
use crate::text::Line;
use mkernel::Value;
use mkernel::script::Sign;

/// The field of a partner with the address.
const ADDRESS: &str = "email";

pub fn receives(
    at: &mut Cursor<'_>,
    line: &Line,
    names: &mut Names,
    faults: &mut Faults,
) -> Got<RuleDecl> {
    let mut found = ReceiveDecl {
        name: at.name()?,
        label: at.text()?,
        ..ReceiveDecl::default()
    };
    names.take(line.no, "receives", &found.name)?;
    at.must("->")?;
    let model = at.name()?;
    at.end()?;
    let mut has_body = false;
    for below in &line.below {
        let mut at = Cursor::new(below);
        if at.takes_word("do") {
            if has_body {
                faults.add(below.no, "do는 한 번만 적습니다.");
            }
            has_body = true;
            found.body = body(&below.below, faults);
            faults.keep(at.end());
            continue;
        }
        let read = part(&mut at, below, &found.parts);
        found.parts.extend(faults.keep(read));
    }
    if !has_body {
        faults.add(line.no, "receives에 do가 없습니다.");
    }
    Ok(RuleDecl {
        line: line.no,
        title: title(line),
        model,
        what: RuleKind::Receive(Box::new(found)),
    })
}

fn part(at: &mut Cursor<'_>, line: &Line, known: &[AskDecl]) -> Got<AskDecl> {
    let name = at.short_name()?;
    let kind = kind(at)?;
    if matches!(
        kind,
        KindDecl::Choice(_) | KindDecl::Money(_) | KindDecl::Link(_) | KindDecl::Lines(..)
    ) {
        return Err(fault(
            line.no,
            "바깥에서 받을 수 없는 종류입니다. text, multiline, integer, number, yesno, date만 받습니다.",
        ));
    }
    if known.iter().any(|part| part.name == name) {
        return Err(fault(line.no, &format!("{name}: 두 번 적었습니다.")));
    }
    let is_required = at.takes_word("required");
    at.end()?;
    alone(line)?;
    Ok(AskDecl {
        line: line.no,
        label: name.clone(),
        name,
        kind,
        is_required,
    })
}

pub fn talks(at: &mut Cursor<'_>, line: &Line, names: &mut Names) -> Got<TalkDecl> {
    let model = at.name()?;
    names.take(line.no, "talks", &model)?;
    at.must_word("for")?;
    let groups = at.names()?;
    at.end()?;
    alone(line)?;
    Ok(TalkDecl {
        line: line.no,
        model,
        groups,
    })
}

/// A button that shows who gets it at which address and asks for the letter. So a person writes and sends every one, and
/// sees where it goes. Whatever has changed meanwhile is refused, as with any review.
pub fn sends(at: &mut Cursor<'_>, line: &Line, names: &mut Names) -> Got<(SendDecl, RuleDecl)> {
    let model = at.name()?;
    at.must_word("to")?;
    let to = at.short_name()?;
    let label = at.text()?;
    at.must_word("for")?;
    let groups = at.names()?;
    let test = at.condition()?;
    at.end()?;
    alone(line)?;
    let name = format!("send_to_{to}");
    names.take(line.no, &format!("button of {model}"), &name)?;
    let here = |form: Form| parse::at(line.no, form);
    let path = |parts: &[&str]| {
        here(Form::Path(
            parts.iter().map(|part| part.to_string()).collect(),
        ))
    };
    let address = path(&["this", to.as_str(), ADDRESS]);
    let is_there = here(Form::Two(
        Sign::Differs,
        Box::new(path(&[to.as_str()])),
        Box::new(here(Form::Is(Value::Null))),
    ));
    let test: Ast = match test {
        Some(test) => here(Form::And(Box::new(is_there), Box::new(test))),
        None => is_there,
    };
    let ask = |name: &str, label: &str, kind: KindDecl| AskDecl {
        line: line.no,
        name: name.to_string(),
        label: label.to_string(),
        kind,
        is_required: true,
    };
    let review = ReviewDecl {
        line: line.no,
        title: label.clone(),
        confirm: "보내기".to_string(),
        columns: vec!["받는 사람".to_string(), "주소".to_string()],
        rows: vec![here(Form::One(Box::new(here(Form::List(vec![
            path(&["this", to.as_str()]),
            address.clone(),
        ])))))],
        watch: Vec::new(),
        asks: vec![
            ask("subject", "제목", KindDecl::Text),
            ask("body", "내용", KindDecl::Multiline),
        ],
    };
    let button = ButtonDecl {
        name,
        label,
        groups: groups.clone(),
        test: Some(test),
        done: "보낼 것에 넣었습니다. 연결 프로그램이 가져가 보냅니다.".to_string(),
        review: Some(review),
        body: vec![Said {
            line: line.no,
            what: Say::Send(address),
        }],
    };
    let rule = RuleDecl {
        line: line.no,
        title: title(line),
        model: model.clone(),
        what: RuleKind::Button(Box::new(button)),
    };
    let send = SendDecl {
        line: line.no,
        model,
        to,
        groups,
    };
    Ok((send, rule))
}
