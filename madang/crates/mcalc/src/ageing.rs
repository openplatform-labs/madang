//! Open amounts by how long they are overdue.

use mbase::{Date, Dec, Res};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bucket {
    /// Also on the due date itself.
    NotDue,
    UpTo30,
    UpTo60,
    UpTo90,
    UpTo120,
    Older,
}

/// `total` is the sum of the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ageing {
    pub not_due: Dec,
    pub up_to_30: Dec,
    pub up_to_60: Dec,
    pub up_to_90: Dec,
    pub up_to_120: Dec,
    pub older: Dec,
    pub total: Dec,
}

pub fn bucket(due: Date, on: Date) -> Bucket {
    match on.days_since(due) {
        ..=0 => Bucket::NotDue,
        1..=30 => Bucket::UpTo30,
        31..=60 => Bucket::UpTo60,
        61..=90 => Bucket::UpTo90,
        91..=120 => Bucket::UpTo120,
        _ => Bucket::Older,
    }
}

impl Ageing {
    pub fn add(&mut self, due: Date, amount: Dec, on: Date) -> Res<()> {
        let sum = match bucket(due, on) {
            Bucket::NotDue => &mut self.not_due,
            Bucket::UpTo30 => &mut self.up_to_30,
            Bucket::UpTo60 => &mut self.up_to_60,
            Bucket::UpTo90 => &mut self.up_to_90,
            Bucket::UpTo120 => &mut self.up_to_120,
            Bucket::Older => &mut self.older,
        };
        *sum = sum.add(amount)?;
        self.total = self.total.add(amount)?;
        Ok(())
    }
}
