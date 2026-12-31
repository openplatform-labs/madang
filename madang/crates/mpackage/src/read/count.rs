//! What a module counts for a document of the program, such as the tasks for a piece of a project's work.

use super::{CountDecl, Counted, FieldDecl, KindDecl, Names, Package, alone, unknown};
use crate::fault::{Faults, Got, fault};
use crate::parse::{self, Cursor, Form};
use crate::text::Line;
use std::collections::BTreeSet;

/// `counts project_task_ids of job.element`, with `done where …` and perhaps `out where …` below it.
pub fn counts(at: &mut Cursor<'_>, line: &Line, names: &mut Names) -> Got<CountDecl> {
    let lines = at.short_name()?;
    at.must_word("of")?;
    let model = at.name()?;
    at.end()?;
    names.take(line.no, &format!("counts of {model}"), &lines)?;
    for name in [done(&lines), all(&lines)] {
        names.take(line.no, &format!("field of {model}"), &name)?;
    }
    let (mut finished, mut out) = (None, None);
    for below in &line.below {
        let mut at = Cursor::new(below);
        let word = at.name()?;
        let place = match word.as_str() {
            "done" => &mut finished,
            "out" => &mut out,
            _ => return unknown(below, &word),
        };
        if place.is_some() {
            return Err(fault(below.no, &format!("{word}: 두 번 적었습니다.")));
        }
        at.must_word("where")?;
        *place = Some(at.expr()?);
        at.end()?;
        alone(below)?;
    }
    let Some(finished) = finished else {
        return Err(fault(
            line.no,
            "끝난 것이 무엇인지 done where로 적으십시오.",
        ));
    };
    Ok(CountDecl {
        line: line.no,
        lines,
        model,
        done: finished,
        out,
    })
}

/// The names of the two fields that hold the numbers.
pub fn done(lines: &str) -> String {
    format!("{lines}_done")
}

pub fn all(lines: &str) -> String {
    format!("{lines}_all")
}

/// Once everything is read: the two fields belong to the module like those that it writes out.
pub fn fields(package: &mut Package, faults: &mut Faults) {
    for count in &package.counts {
        faults.rule = format!("counts {}", count.lines);
        let mut models = package.models.iter_mut();
        let model = models.find(|it| !it.is_new && it.name == count.model);
        let Some(model) = model else {
            let text = format!(
                "extend {}에 {}을(를) 먼저 적으십시오.",
                count.model, count.lines
            );
            faults.add(count.line, &text);
            continue;
        };
        let mut known = model.fields.iter();
        let Some((label, owner, link)) = known.find_map(|it| match &it.kind {
            KindDecl::Lines(owner, link) if it.name == count.lines => {
                Some((it.label.clone(), owner.clone(), link.clone()))
            }
            _ => None,
        }) else {
            let text = format!(
                "{}: extend {}의 lines가 아닙니다.",
                count.lines, count.model
            );
            faults.add(count.line, &text);
            continue;
        };
        let counted = |test| Counted {
            model: owner.clone(),
            link: link.clone(),
            test,
        };
        let number = |name: String, label: String, test| FieldDecl {
            line: count.line,
            name,
            label,
            kind: KindDecl::Integer,
            help: String::new(),
            default: None,
            formula: None,
            number: String::new(),
            limit: None,
            only_for: Vec::new(),
            on_delete: String::new(),
            marks: BTreeSet::from(["readonly".to_string()]),
            counted: Some(counted(test)),
        };
        // What is out counts neither as done nor as something to do.
        let stays = count.out.as_ref().map(|out| {
            let out = Box::new(out.clone());
            parse::at(count.line, Form::Not(out))
        });
        let finished = match &stays {
            Some(stays) => {
                let both = Form::And(Box::new(count.done.clone()), Box::new(stays.clone()));
                parse::at(count.line, both)
            }
            None => count.done.clone(),
        };
        let finished = number(done(&count.lines), format!("{label} 끝남"), Some(finished));
        let total = number(all(&count.lines), format!("{label} 모두"), stays);
        model.fields.extend([finished, total]);
    }
    faults.rule = String::new();
}
