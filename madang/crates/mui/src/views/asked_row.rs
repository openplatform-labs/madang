use mkernel::{Cmd, Vals};

const CODES: &str = "@codes";
const LOCKS: &str = "@locks";
const SINGLE: &str = "@single";
const WHOLE: &str = "@whole";

/// A row that a `prefill` prepares for a `Param::table`. Plain `Vals` with the columns and an `id` do as well, if a row
/// needs nothing of what is here.
#[derive(Debug, Clone)]
pub struct AskedRow {
    vals: Vals,
}

impl AskedRow {
    /// `id` comes back with the answers. Several rows may have the same one, such as the lots of one line.
    pub fn new(id: i64, cells: Vals) -> AskedRow {
        let mut vals = cells;
        vals.put("id", id);
        AskedRow { vals }
    }

    /// What a barcode scanner may read for this row: reading one of them, or typing it with Enter, leads there. Of
    /// several rows with a code, the first one counts in which a text is still missing.
    pub fn codes(mut self, codes: &[String]) -> AskedRow {
        self.vals.put(CODES, joined(codes));
        self
    }

    /// There is one of it, such as goods with a serial number: scanning a code puts a 1 in its empty number.
    pub fn single(mut self) -> AskedRow {
        self.vals.put(SINGLE, true);
        self
    }

    /// Columns that nobody edits in this row.
    pub fn locks(mut self, columns: &[&str]) -> AskedRow {
        self.vals.put(LOCKS, columns.join("\n"));
        self
    }

    /// Nobody splits this row, see `Param::splits`.
    pub fn whole(mut self) -> AskedRow {
        self.vals.put(WHOLE, true);
        self
    }

    pub fn cmd(self) -> Cmd {
        Cmd::Create(self.vals)
    }
}

pub(crate) fn codes(row: &Vals) -> Vec<String> {
    list(row, CODES)
}

pub(crate) fn locks(row: &Vals) -> Vec<String> {
    list(row, LOCKS)
}

pub(crate) fn is_single(row: &Vals) -> bool {
    row.flag(SINGLE)
}

pub(crate) fn is_whole(row: &Vals) -> bool {
    row.flag(WHOLE)
}

fn list(row: &Vals, key: &str) -> Vec<String> {
    let text = row.text(key);
    let parts = text.split('\n').filter(|part| !part.is_empty());
    parts.map(|part| part.to_string()).collect()
}

fn joined(codes: &[String]) -> String {
    let codes = codes.iter().map(|code| code.trim());
    let codes: Vec<&str> = codes.filter(|code| !code.is_empty()).collect();
    codes.join("\n")
}
