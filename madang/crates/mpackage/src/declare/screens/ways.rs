//! The other ways to see a list: as a board, a schedule and a calendar.

use super::{Maker, names};
use crate::check::{Mode, Sort};
use crate::fault::{Faults, Got, fault};
use crate::read::{InList, ListDecl, ListPart};
use mui::{BoardView, CalendarView, GanttView, ListView, Moves};

const PERIODS: [&str; 5] = ["day", "week", "month", "quarter", "year"];

/// What `card` names, by how it is shown.
#[derive(Default)]
struct Card {
    words: Vec<String>,
    badges: Vec<String>,
}

impl Maker<'_> {
    /// Each way is there once, and a card belongs to one of them.
    pub(super) fn once(&self, decl: &ListDecl, faults: &mut Faults) {
        let word = |part: &ListPart| match &part.what {
            InList::Board(..) => "board",
            InList::Gantt { .. } => "gantt",
            InList::Calendar(_) => "calendar",
            InList::Card(_) => "card",
            _ => "",
        };
        let words: Vec<&str> = decl.parts.iter().map(word).collect();
        for (place, part) in decl.parts.iter().enumerate() {
            let word = word(part);
            if !word.is_empty() && words.iter().take(place).any(|before| *before == word) {
                faults.add(part.line, &format!("{word}은(는) 한 번만 적습니다."));
            }
            if word == "card"
                && !words
                    .iter()
                    .any(|it| ["board", "gantt", "calendar"].contains(it))
            {
                faults.add(part.line, "card는 board, gantt, calendar와 함께 적습니다.");
            }
        }
    }

    pub(super) fn group(&self, line: usize, model: &str, text: &str) -> Got<()> {
        let (path, period) = match text.split_once(':') {
            Some((path, period)) => (path, Some(period)),
            None => (text, None),
        };
        let sort = self.checker(Mode::User).walk(line, model, path, false)?;
        if matches!(sort, Sort::Links(_)) {
            return Err(fault(
                line,
                &format!("{path}: 값이 여럿이라 묶을 수 없습니다."),
            ));
        }
        let is_date = matches!(sort, Sort::Date);
        if is_date != period.is_some_and(|period| PERIODS.contains(&period)) {
            let text = format!(
                "{text}: 날짜는 {path}:month처럼 day, week, month, quarter, year와 함께 묶고, 다른 필드는 그것 없이 묶습니다."
            );
            return Err(fault(line, &text));
        }
        Ok(())
    }

    fn card(&self, decl: &ListDecl, but: &[&str]) -> Card {
        let mut card = Card::default();
        for part in &decl.parts {
            let InList::Card(paths) = &part.what else {
                continue;
            };
            for path in paths.iter().filter(|path| !but.contains(&path.as_str())) {
                let sort = self
                    .checker(Mode::User)
                    .walk(part.line, &decl.model, path, false);
                // What is wrong with a path is said where it stands.
                match sort {
                    Ok(Sort::Choice(_) | Sort::YesNo | Sort::Date) => {
                        card.badges.push(path.clone());
                    }
                    _ => card.words.push(path.clone()),
                }
            }
        }
        card
    }

    fn day(&self, line: usize, model: &str, field: &str) -> Got<()> {
        match self.checker(Mode::User).field(line, model, field)? {
            Sort::Date => Ok(()),
            _ => Err(fault(line, &format!("{field}: 날짜가 아닙니다."))),
        }
    }

    /// Whoever may write the fields may move what is there. Switched off, a module is only read.
    pub(super) fn way(&self, view: ListView, decl: &ListDecl, part: &ListPart) -> Got<ListView> {
        let (line, model) = (part.line, decl.model.as_str());
        let moves = !self.package.is_off;
        match &part.what {
            InList::Board(by, ways) => {
                let card = self.card(decl, &[by]);
                let (second, note) = match card.words.split_first() {
                    Some((second, note)) => (second.as_str(), note),
                    None => ("", &[][..]),
                };
                Ok(view.board(
                    BoardView::by(by)
                        .second(second)
                        .note(&names(note))
                        .badges(&names(&card.badges))
                        .moves(self.moves(line, model, by, ways)?),
                ))
            }
            InList::Gantt { start, end, by } => {
                self.day(line, model, start)?;
                self.day(line, model, end)?;
                if !by.is_empty() {
                    self.group(line, model, by)?;
                }
                let card = self.card(decl, &[by, start, end]);
                let first = if by.is_empty() {
                    format!("{start}, {end}")
                } else {
                    format!("{by}, {start}, {end}")
                };
                let gantt = GanttView::between(start, end)
                    .group(by)
                    .sort(&first)
                    .note(&names(&[card.words, card.badges].concat()))
                    .sets_aside();
                Ok(view.gantt(if moves { gantt.can_move() } else { gantt }))
            }
            InList::Calendar(on) => {
                self.day(line, model, on)?;
                let card = self.card(decl, &[on]);
                let calendar = CalendarView::on(on)
                    .note(&names(&card.words))
                    .badges(&names(&card.badges));
                Ok(view.calendar(if moves { calendar.can_move() } else { calendar }))
            }
            _ => Ok(view),
        }
    }

    fn moves(&self, line: usize, model: &str, by: &str, ways: &[(String, String)]) -> Got<Moves> {
        let options = match self.checker(Mode::User).field(line, model, by)? {
            Sort::Choice(options) => options,
            Sort::Link(_) => Vec::new(),
            _ => {
                let text = format!("{by}: 보드의 칸은 choice나 link여야 합니다.");
                return Err(fault(line, &text));
            }
        };
        for (option, button) in ways {
            if !options.iter().any(|(key, _)| key == option) {
                let text = format!("{option}: {by}에서 고를 수 없는 값입니다.");
                return Err(fault(line, &text));
            }
            let known = self.reg.model(model).map(|it| it.action(button).is_some());
            // The buttons of a module that is switched off are gone.
            if !self.package.is_off && !known.unwrap_or(false) {
                return Err(fault(line, &format!("{button}: 없는 버튼입니다.")));
            }
        }
        if self.package.is_off {
            return Ok(Moves::Never);
        }
        if ways.is_empty() {
            return Ok(Moves::Write);
        }
        let pairs: Vec<(&str, &str)> = ways
            .iter()
            .map(|(option, button)| (option.as_str(), button.as_str()))
            .collect();
        Ok(Moves::each(&pairs))
    }
}
