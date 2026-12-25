use super::change::no_record;
use super::{Mode, Tx};
use crate::def::field::OnDelete;
use crate::def::kind::Kind;
use crate::def::registry::{FieldDef, ModelDef};
use crate::vals::{Cmd, Input, Vals};
use crate::value::Value;
use mbase::{Error, Res};
use std::collections::BTreeSet;

/// What a draft has to know to say how to repeat it.
#[derive(Debug, Clone, Default)]
pub(super) struct Drafted {
    /// The lines before the draft.
    pub before: Vec<i64>,
    /// The new lines in the order in which they were made. `None` was taken back.
    pub new: Vec<Option<i64>>,
}

/// An x2many that is being changed.
struct Lines<'a> {
    def: &'a FieldDef,
    /// The record that has it.
    id: i64,
    target: &'a ModelDef,
    /// The new lines so far, by their place.
    new: Vec<Option<i64>>,
    /// If the record itself keeps the links: what they will be. They are written all at once, since each write marks
    /// everything that depends on any of them.
    links: Option<BTreeSet<i64>>,
}

impl<'a> Tx<'a> {
    /// Changes the records behind an x2many. A command can refer to a line that an earlier one of the same list
    /// creates: the first new line is `-1`, the second `-2`. A new line that is deleted again is never made.
    pub(super) fn change_lines(
        &mut self,
        def: &'a FieldDef,
        id: i64,
        commands: Vec<Cmd>,
    ) -> Res<bool> {
        if commands.is_empty() {
            return Ok(false);
        }
        let start: BTreeSet<i64> = self.value_of(def, id)?.ids().iter().copied().collect();
        let mut dropped = BTreeSet::new();
        for command in &commands {
            if let Cmd::Delete(line) | Cmd::Unlink(line) = command {
                dropped.insert(*line);
            }
        }
        let key = (def.no, id);
        let known = self.work.drafted.remove(&key);
        let (before, new) = match known {
            Some(drafted) => (drafted.before, drafted.new),
            None => (start.iter().copied().collect(), Vec::new()),
        };
        let mut lines = Lines {
            def,
            id,
            target: self.reg.model_def(self.reg.target_of(def)?)?,
            new,
            links: def.inverse.is_none().then(|| start.clone()),
        };
        for command in commands {
            match command {
                Cmd::Create(_) if dropped.contains(&handle(lines.new.len())) => {
                    lines.new.push(None);
                }
                Cmd::Create(vals) => {
                    let line = self.create_line(&mut lines, vals)?;
                    lines.new.push(Some(line));
                }
                Cmd::Update(line, vals) => {
                    if let Some(line) = self.line_of(&lines, line)? {
                        self.op(|tx| tx.write_in(lines.target, &[line], vals))?;
                    }
                }
                // It has gone with another line that was just deleted.
                Cmd::Delete(line) | Cmd::Unlink(line)
                    if start.contains(&line) && !self.has_row(lines.target.no, line)? => {}
                Cmd::Delete(line) => {
                    if let Some(line) = self.line_of(&lines, line)? {
                        self.op(|tx| tx.delete_in(lines.target, &[line]))?;
                        lines.forget(line);
                    }
                }
                Cmd::Unlink(line) => {
                    if let Some(line) = self.line_of(&lines, line)? {
                        self.unlink_line(&mut lines, line)?;
                    }
                }
                Cmd::Link(line) => self.link_line(&mut lines, line)?,
                Cmd::Clear => self.keep_only(&mut lines, &BTreeSet::new())?,
                Cmd::Set(wanted) => {
                    self.keep_only(&mut lines, &wanted.iter().copied().collect())?;
                    for line in wanted {
                        self.link_line(&mut lines, line)?;
                    }
                }
            }
        }
        if let Some(links) = lines.links {
            self.put_links(def, id, links)?;
        }
        if self.mode == Mode::Draft {
            let new = lines.new;
            self.work.drafted.insert(key, Drafted { before, new });
        }
        Ok(true)
    }

    fn put_links(&mut self, def: &FieldDef, id: i64, links: BTreeSet<i64>) -> Res<()> {
        let rows = &self.store.table(self.reg.target_of(def)?)?.rows;
        // Some may have gone with a line that was deleted.
        let ids = links.into_iter().filter(|id| rows.has(*id));
        let new = Value::Refs(ids.collect());
        let old = self.value_of(def, id)?;
        self.check_choice(def, &old, &new)?;
        self.note_written(def, id);
        self.put(def, id, new)?;
        Ok(())
    }

    /// Unlinks all others. What the user can't see stays too: they don't know that they would take it off.
    fn keep_only(&mut self, lines: &mut Lines<'a>, wanted: &BTreeSet<i64>) -> Res<()> {
        let current: Vec<i64> = match &lines.links {
            Some(links) => links.iter().copied().collect(),
            None => self.value_of(lines.def, lines.id)?.ids().to_vec(),
        };
        for line in current {
            // It may have gone with the one before.
            if wanted.contains(&line) || !self.has_row(lines.target.no, line)? {
                continue;
            }
            if lines.new.contains(&Some(line)) || self.may_read(lines.target.no, line)? {
                self.unlink_line(lines, line)?;
            }
        }
        Ok(())
    }

    /// The record that a command means. `None` for a new line that was deleted.
    fn line_of(&mut self, lines: &Lines<'a>, line: i64) -> Res<Option<i64>> {
        let unknown = || Error::NotFound(format!("'{}'에 없는 줄입니다.", lines.def.label));
        if line < 0 {
            let place = line.checked_neg().and_then(|line| line.checked_sub(1));
            let place = place.and_then(|place| usize::try_from(place).ok());
            let found = place.and_then(|place| lines.new.get(place));
            return Ok(match found.copied().ok_or_else(unknown)? {
                Some(line) if self.has_row(lines.target.no, line)? => Some(line),
                _ => None,
            });
        }
        // Without this, a user could change any record by way of a document that they may edit.
        if self.is_line(lines, line)? {
            Ok(Some(line))
        } else {
            Err(unknown())
        }
    }

    fn is_line(&mut self, lines: &Lines<'a>, line: i64) -> Res<bool> {
        if !self.has_row(lines.target.no, line)? {
            return Ok(false);
        }
        if let Some(links) = &lines.links {
            return Ok(links.contains(&line));
        }
        let back = self.back_of(lines.def)?;
        Ok(self.value_of(back, line)?.ids().contains(&lines.id))
    }

    /// The link on the other side of an x2many.
    fn back_of(&self, def: &FieldDef) -> Res<&'a FieldDef> {
        let back = def
            .inverse
            .ok_or_else(|| Error::Bug(format!("{} has no inverse", self.reg.full_name(def))))?;
        self.reg.def(back)
    }

    fn create_line(&mut self, lines: &mut Lines<'a>, vals: Vals) -> Res<i64> {
        let mut vals = vals;
        if lines.links.is_none() {
            let back = self.back_of(lines.def)?;
            let link = match back.kind {
                Kind::One { .. } => Value::Ref(lines.id),
                _ => Value::Refs(vec![lines.id]),
            };
            vals.put(&back.name, link);
        }
        let line = self.op(|tx| tx.create_in(lines.target, vals))?;
        if let Some(links) = &mut lines.links {
            links.insert(line);
        }
        Ok(line)
    }

    fn link_line(&mut self, lines: &mut Lines<'a>, line: i64) -> Res<()> {
        if !self.has_row(lines.target.no, line)? {
            return Err(no_record(lines.target, line));
        }
        if let Some(links) = &mut lines.links {
            links.insert(line);
            return Ok(());
        }
        if self.is_line(lines, line)? {
            return Ok(());
        }
        let back = self.back_of(lines.def)?;
        let link = match back.kind {
            Kind::One { .. } => Input::Value(Value::Ref(lines.id)),
            _ => Input::Lines(vec![Cmd::Link(lines.id)]),
        };
        let vals = Vals::new().set(&back.name, link);
        self.op(|tx| tx.write_in(lines.target, &[line], vals))
    }

    fn unlink_line(&mut self, lines: &mut Lines<'a>, line: i64) -> Res<()> {
        lines.forget(line);
        if lines.links.is_some() {
            return Ok(());
        }
        let back = self.back_of(lines.def)?;
        let link = match back.kind {
            Kind::One { .. } if back.required || back.on_delete == OnDelete::Cascade => {
                return self.op(|tx| tx.delete_in(lines.target, &[line]));
            }
            Kind::One { .. } => Input::Value(Value::Null),
            _ => Input::Lines(vec![Cmd::Unlink(lines.id)]),
        };
        let vals = Vals::new().set(&back.name, link);
        self.op(|tx| tx.write_in(lines.target, &[line], vals))
    }
}

impl Lines<'_> {
    fn forget(&mut self, line: i64) {
        for known in &mut self.new {
            if *known == Some(line) {
                *known = None;
            }
        }
        if let Some(links) = &mut self.links {
            links.remove(&line);
        }
    }
}

/// The number of a new line by its place among the new ones.
pub(super) fn handle(place: usize) -> i64 {
    i64::try_from(place).map_or(i64::MIN, |place| place.saturating_neg().saturating_sub(1))
}
