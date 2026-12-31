//! Models, what is added to those of the program, and first records.

use super::{
    AllowDecl, FieldDecl, KindDecl, ModelDecl, Names, OptionDecl, SeedDecl, alone, unknown,
};
use crate::fault::{Faults, Got, fault};
use crate::parse::Cursor;
use crate::text::{Line, Token, Word};
use std::collections::BTreeSet;

const MARKS: [&str; 7] = [
    "required", "readonly", "no_copy", "copy", "carried", "tracked", "indexed",
];
/// The kernel keeps no more.
const MOST_DIGITS: usize = 6;

pub fn model(
    at: &mut Cursor<'_>,
    line: &Line,
    names: &mut Names,
    faults: &mut Faults,
) -> Got<ModelDecl> {
    let mut model = ModelDecl {
        line: line.no,
        name: at.name()?,
        label: at.text()?,
        is_new: true,
        ..ModelDecl::default()
    };
    at.end()?;
    names.take(line.no, "model", &model.name)?;
    parts(line, &mut model, names, faults);
    Ok(model)
}

pub fn extend(
    at: &mut Cursor<'_>,
    line: &Line,
    names: &mut Names,
    faults: &mut Faults,
) -> Got<ModelDecl> {
    let mut model = ModelDecl {
        line: line.no,
        name: at.name()?,
        ..ModelDecl::default()
    };
    at.end()?;
    names.take(line.no, "extend", &model.name)?;
    parts(line, &mut model, names, faults);
    Ok(model)
}

fn parts(line: &Line, model: &mut ModelDecl, names: &mut Names, faults: &mut Faults) {
    for below in &line.below {
        let read = part(below, model, names);
        faults.keep(read);
    }
}

fn part(line: &Line, model: &mut ModelDecl, names: &mut Names) -> Got<()> {
    let mut at = Cursor::new(line);
    let word = at.name()?;
    match word.as_str() {
        "field" => {
            let field = field(&mut at, line)?;
            names.take(line.no, &format!("field of {}", model.name), &field.name)?;
            model.fields.push(field);
            return Ok(());
        }
        "option" if !model.is_new => model.options.push(OptionDecl {
            line: line.no,
            field: at.short_name()?,
            key: at.short_name()?,
            label: at.text()?,
        }),
        "allow" => {
            let group = at.name()?;
            let letters = letters(&mut at)?;
            let with = if at.takes_word("with") {
                at.short_name()?
            } else {
                String::new()
            };
            model.allows.push(AllowDecl {
                line: line.no,
                group,
                letters,
                test: at.condition()?,
                with,
            });
        }
        "order" if model.is_new => model.order = at.text()?,
        "title" if model.is_new => model.title = at.short_name()?,
        "private_names" if model.is_new => {
            if model.has_private_names {
                return Err(fault(line.no, "private_names: 두 번 적었습니다."));
            }
            model.has_private_names = true;
        }
        "unique" if model.is_new => {
            let fields = at.names()?;
            model.uniques.push((fields, at.text()?));
        }
        "only" if model.is_new => {
            let letters = letters(&mut at)?;
            at.must_word("where")?;
            model.only.push((letters, at.expr()?));
        }
        _ => return unknown(line, &word),
    }
    at.end()?;
    alone(line)
}

fn letters(at: &mut Cursor<'_>) -> Got<String> {
    let mut found = String::new();
    loop {
        let line = at.line();
        let letter = match at.name()?.as_str() {
            "create" => 'c',
            "read" => 'r',
            "write" => 'u',
            "delete" => 'd',
            other => {
                let text = format!("{other}: read, create, write, delete 가운데 하나여야 합니다.");
                return Err(fault(line, &text));
            }
        };
        if !found.contains(letter) {
            found.push(letter);
        }
        if !at.takes(",") {
            return Ok(found);
        }
    }
}

pub fn kind(at: &mut Cursor<'_>) -> Got<KindDecl> {
    let line = at.line();
    let word = at.short_name()?;
    Ok(match word.as_str() {
        "text" => KindDecl::Text,
        "multiline" => KindDecl::Multiline,
        "yesno" => KindDecl::YesNo,
        "integer" => KindDecl::Integer,
        "date" => KindDecl::Date,
        "choice" => KindDecl::Choice(Vec::new()),
        "link" => KindDecl::Link(at.name()?),
        "number" => {
            at.must("(")?;
            let digits = at.number()?.parse::<usize>().unwrap_or(usize::MAX);
            if digits == 0 || digits > MOST_DIGITS {
                return Err(fault(
                    line,
                    "자릿수는 1에서 6까지입니다. 정수는 integer입니다.",
                ));
            }
            at.must(")")?;
            KindDecl::Number(digits)
        }
        "money" => {
            at.must("(")?;
            let currency = at.name()?;
            at.must(")")?;
            KindDecl::Money(currency)
        }
        "lines" => {
            let line = at.line();
            let path = at.name()?;
            let (model, field) = path
                .rsplit_once('.')
                .ok_or_else(|| fault(line, "lines 뒤에는 모델.필드를 적으십시오."))?;
            KindDecl::Lines(model.to_string(), field.to_string())
        }
        _ => return Err(fault(line, &format!("{word}: 모르는 종류입니다."))),
    })
}

fn field(at: &mut Cursor<'_>, line: &Line) -> Got<FieldDecl> {
    let name = at.short_name()?;
    let kind = kind(at)?;
    let mut field = FieldDecl {
        line: line.no,
        name,
        label: at.text()?,
        kind,
        help: String::new(),
        default: None,
        formula: None,
        number: String::new(),
        limit: None,
        only_for: Vec::new(),
        on_delete: String::new(),
        marks: BTreeSet::new(),
        counted: None,
    };
    while !at.is_done() {
        mark(at, &mut field)?;
    }
    for below in &line.below {
        alone(below)?;
        if let KindDecl::Choice(options) = &mut field.kind
            && let Some(option) = option(&below.tokens)
        {
            if options.iter().any(|(key, _)| *key == option.0) {
                return Err(fault(below.no, &format!("{}: 두 번 적었습니다.", option.0)));
            }
            options.push(option);
            continue;
        }
        let mut at = Cursor::new(below);
        while !at.is_done() {
            mark(&mut at, &mut field)?;
        }
    }
    if field.kind == KindDecl::Choice(Vec::new()) {
        return Err(fault(line.no, "고를 것을 아래에 적으십시오."));
    }
    Ok(field)
}

fn option(tokens: &[Token]) -> Option<(String, String)> {
    let mut words = tokens.iter().map(|token| &token.word);
    match (words.next(), words.next(), words.next()) {
        (Some(Word::Name(key)), Some(Word::Text(label)), None)
            if !["help", "number"].contains(&key.as_str()) =>
        {
            Some((key.clone(), label.clone()))
        }
        _ => None,
    }
}

fn mark(at: &mut Cursor<'_>, field: &mut FieldDecl) -> Got<()> {
    let line = at.line();
    if at.takes("=") {
        field.formula = Some(at.expr()?);
        return Ok(());
    }
    let word = at.name()?;
    match word.as_str() {
        "default" => field.default = Some(at.expr()?),
        "number" => field.number = at.text()?,
        "help" => field.help = at.text()?,
        "limit" => field.limit = Some(at.expr()?),
        "only_for" => field.only_for = at.names()?,
        "on_delete" => {
            field.on_delete = at.short_name()?;
            if !["refuse", "clear", "with"].contains(&field.on_delete.as_str()) {
                return Err(fault(
                    line,
                    "on_delete 뒤에는 refuse, clear, with 가운데 하나를 적으십시오.",
                ));
            }
        }
        _ if MARKS.contains(&word.as_str()) => {
            field.marks.insert(word);
        }
        _ => {
            return Err(fault(
                line,
                &format!("{word}: 필드에 붙일 수 없는 말입니다."),
            ));
        }
    }
    Ok(())
}

pub fn seed(
    at: &mut Cursor<'_>,
    line: &Line,
    names: &mut Names,
    faults: &mut Faults,
) -> Got<SeedDecl> {
    let name = at.short_name()?;
    let model = at.name()?;
    at.end()?;
    names.take(line.no, "seed", &name)?;
    let mut values = Vec::new();
    for below in &line.below {
        let value = seed_value(below);
        values.extend(faults.keep(value));
    }
    Ok(SeedDecl {
        line: line.no,
        name,
        model,
        values,
    })
}

fn seed_value(line: &Line) -> Got<(String, crate::parse::Ast)> {
    let mut at = Cursor::new(line);
    let name = at.short_name()?;
    at.must(":")?;
    let value = at.expr()?;
    at.end()?;
    alone(line)?;
    Ok((name, value))
}
