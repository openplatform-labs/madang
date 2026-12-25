use super::Tx;
use crate::def::rules::numbered;
use crate::domain::field;
use crate::vals;
use mbase::{Date, Error, Res};

impl Tx<'_> {
    /// The next number of a sequence, for a document of this date. The number is only used up if the transaction
    /// commits, so there are no gaps.
    pub fn next_number(&mut self, sequence: &str, date: Date) -> Res<String> {
        self.op(|tx| tx.sudo(|tx| tx.take_number(sequence, date)))
    }

    /// What `next_number` would give, by the id of the sequence. It doesn't use the number up.
    pub fn coming_number(&mut self, sequence: i64, date: Date) -> Res<String> {
        self.sudo(|tx| {
            let number = if !tx.flag("ir.sequence", sequence, "yearly")? {
                tx.int("ir.sequence", sequence, "next")?
            } else {
                match tx.known_year(sequence, date)? {
                    Some(year) => tx.int("ir.sequence.year", year, "next")?,
                    None => 1,
                }
            };
            tx.number_text(sequence, number, date)
        })
    }

    fn take_number(&mut self, code: &str, date: Date) -> Res<String> {
        let sequence = self.sequence_for(code)?;
        let (model, counter) = if self.flag("ir.sequence", sequence, "yearly")? {
            ("ir.sequence.year", self.year_of(sequence, date)?)
        } else {
            ("ir.sequence", sequence)
        };
        let number = self.int(model, counter, "next")?;
        let next = number.checked_add(1).ok_or(Error::Overflow)?;
        self.set(model, counter, "next", next)?;
        self.number_text(sequence, number, date)
    }

    fn number_text(&mut self, sequence: i64, number: i64, date: Date) -> Res<String> {
        let prefix = self.text("ir.sequence", sequence, "prefix")?;
        let padding = self.int("ir.sequence", sequence, "padding")?;
        numbered(&prefix, padding, number, date)
    }

    /// The one of the company, or else the one for all.
    fn sequence_for(&mut self, code: &str) -> Res<i64> {
        let known = field("code").eq(code);
        let mut shared = None;
        for sequence in self.search("ir.sequence", known)? {
            match self.link("ir.sequence", sequence, "company_id")? {
                None => shared = Some(sequence),
                company if company == self.company => return Ok(sequence),
                Some(_) => {}
            }
        }
        shared.ok_or_else(|| Error::Invalid(format!("'{code}' 번호 규칙이 없습니다.")))
    }

    fn known_year(&mut self, sequence: i64, date: Date) -> Res<Option<i64>> {
        let year = field("year").eq(i64::from(date.year()));
        let known = field("sequence_id").eq(sequence).and(year);
        self.find("ir.sequence.year", known)
    }

    fn year_of(&mut self, sequence: i64, date: Date) -> Res<i64> {
        match self.known_year(sequence, date)? {
            Some(found) => Ok(found),
            None => self.create(
                "ir.sequence.year",
                vals! { "sequence_id" => sequence, "year" => i64::from(date.year()) },
            ),
        }
    }
}
