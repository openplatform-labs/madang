//! Menus, lists and forms.

use super::{
    FormDecl, FormPart, InForm, InList, ListDecl, ListPart, MenuDecl, Names, alone, unknown,
};
use crate::fault::{Faults, Got};
use crate::parse::Cursor;
use crate::text::Line;

pub fn menu(at: &mut Cursor<'_>, line: &Line, names: &mut Names) -> Got<MenuDecl> {
    let menu = MenuDecl {
        line: line.no,
        stage: at.short_name()?,
        name: at.short_name()?,
        label: at.text()?,
    };
    at.end()?;
    alone(line)?;
    names.take(line.no, "menu", &menu.name)?;
    Ok(menu)
}

pub fn list(at: &mut Cursor<'_>, line: &Line, is_new: bool, faults: &mut Faults) -> Got<ListDecl> {
    let mut list = ListDecl {
        line: line.no,
        model: at.name()?,
        is_new,
        ..ListDecl::default()
    };
    if is_new {
        list.title = at.text()?;
        at.must_word("in")?;
        list.menu = at.short_name()?;
    }
    at.end()?;
    for below in &line.below {
        let part = in_list(below, is_new);
        list.parts.extend(faults.keep(part));
    }
    Ok(list)
}

fn behind(at: &mut Cursor<'_>) -> Got<String> {
    if at.takes_word("after") {
        return at.name();
    }
    Ok(String::new())
}

fn in_list(line: &Line, is_new: bool) -> Got<ListPart> {
    let mut at = Cursor::new(line);
    let after = behind(&mut at)?;
    let word = at.name()?;
    let what = match word.as_str() {
        "columns" => InList::Columns(at.names()?),
        "filter" => {
            let name = at.short_name()?;
            let title = at.text()?;
            at.must_word("where")?;
            InList::Filter(name, title, at.expr()?)
        }
        "selected" if is_new => InList::Selected(at.names()?),
        "sort" if is_new => InList::Sort(at.text()?),
        "only" if is_new => {
            at.must_word("where")?;
            InList::Only(at.expr()?)
        }
        "todo" if is_new => InList::Todo(at.short_name()?),
        "new" if is_new => InList::New(at.text()?),
        "group" if is_new => InList::Group(groups(&mut at)?),
        "board" if is_new => InList::Board(at.short_name()?, ways(&mut at)?),
        "card" if is_new => InList::Card(at.names()?),
        "gantt" if is_new => {
            let start = at.short_name()?;
            at.must_word("to")?;
            InList::Gantt {
                start,
                end: at.short_name()?,
                by: if at.takes_word("by") {
                    at.name()?
                } else {
                    String::new()
                },
            }
        }
        "calendar" if is_new => InList::Calendar(at.short_name()?),
        _ => return unknown(line, &word),
    };
    at.end()?;
    alone(line)?;
    Ok(ListPart {
        line: line.no,
        after,
        what,
    })
}

/// `state, due_date:month`.
fn groups(at: &mut Cursor<'_>) -> Got<Vec<String>> {
    let mut found = Vec::new();
    loop {
        let path = at.name()?;
        found.push(if at.takes(":") {
            format!("{path}:{}", at.short_name()?)
        } else {
            path
        });
        if !at.takes(",") {
            return Ok(found);
        }
    }
}

/// `(running: start, done: complete)`, or nothing.
fn ways(at: &mut Cursor<'_>) -> Got<Vec<(String, String)>> {
    let mut found = Vec::new();
    if !at.takes("(") {
        return Ok(found);
    }
    loop {
        let option = at.short_name()?;
        at.must(":")?;
        found.push((option, at.short_name()?));
        if !at.takes(",") {
            at.must(")")?;
            return Ok(found);
        }
    }
}

pub fn form(at: &mut Cursor<'_>, line: &Line, is_new: bool, faults: &mut Faults) -> Got<FormDecl> {
    let mut form = FormDecl {
        line: line.no,
        model: at.name()?,
        is_new,
        parts: Vec::new(),
    };
    at.end()?;
    for below in &line.below {
        let part = in_form(below, is_new);
        form.parts.extend(faults.keep(part));
    }
    Ok(form)
}

fn in_form(line: &Line, is_new: bool) -> Got<FormPart> {
    let mut at = Cursor::new(line);
    let after = behind(&mut at)?;
    let word = at.name()?;
    let what = match word.as_str() {
        "section" | "table" => {
            let name = at.short_name()?;
            let title = at.text()?;
            at.must(":")?;
            let fields = at.names()?;
            if word == "section" {
                InForm::Section(name, title, fields)
            } else {
                InForm::Table(name, title, fields)
            }
        }
        "step" => {
            let name = at.short_name()?;
            let title = at.text()?;
            let path = if name == "this" {
                String::new()
            } else {
                at.name()?
            };
            InForm::Step(name, title, path)
        }
        "related" => {
            let name = at.short_name()?;
            let title = at.text()?;
            let model = at.name()?;
            at.must_word("by")?;
            let path = at.name()?;
            let when = if at.takes_word("where") {
                Some(at.expr()?)
            } else {
                None
            };
            InForm::Related {
                name,
                title,
                model,
                path,
                when,
            }
        }
        "warning" => {
            let text = at.text()?;
            at.must_word("where")?;
            InForm::Warning(text, at.expr()?)
        }
        "track" if is_new => {
            let field = at.short_name()?;
            let off = if at.takes_word("except") {
                at.names()?
            } else {
                Vec::new()
            };
            InForm::Track(field, off)
        }
        "facts" if is_new => InForm::Facts(at.names()?),
        "next" if is_new => InForm::Next(at.names()?),
        "locked" if is_new => {
            at.must_word("where")?;
            InForm::Locked(at.expr()?)
        }
        _ => return unknown(line, &word),
    };
    at.end()?;
    alone(line)?;
    Ok(FormPart {
        line: line.no,
        after,
        what,
    })
}
