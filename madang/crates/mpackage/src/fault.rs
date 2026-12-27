//! What is wrong in a file. All of it is gathered, so that nobody has to start again for each mistake.

use crate::read::Head;
use mbase::Error;
use std::fmt;

/// The lines of the files of a bundle are counted on, each file from the next multiple of this. None is so long.
const SPAN: usize = 1 << 20;

/// The number before the first line of a file.
pub fn before(file: usize) -> usize {
    file.saturating_mul(SPAN)
}

/// One mistake, for the log now and for a screen later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub module: String,
    /// Empty if the module is a single file.
    pub file: String,
    /// The declaration or the rule, such as `button send on samples.gift`.
    pub rule: String,
    /// `0` if it is about the whole file.
    pub line: usize,
    pub text: String,
}

pub type Got<T> = Result<T, Fault>;

pub fn fault(line: usize, text: &str) -> Fault {
    Fault {
        module: String::new(),
        file: String::new(),
        rule: String::new(),
        line,
        text: text.to_string(),
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The program itself doesn't always know where a mistake comes from.
        if self.module.is_empty() && self.line == 0 {
            return write!(f, "{}", self.text);
        }
        write!(f, "{}", self.module)?;
        if !self.file.is_empty() {
            write!(f, " → {}", self.file)?;
        }
        if !self.rule.is_empty() {
            write!(f, " → {}", self.rule)?;
        }
        if self.line > 0 {
            write!(f, " → {}행", self.line)?;
        }
        write!(f, ": {}", self.text)
    }
}

/// The mistakes of one module.
#[derive(Debug, Default)]
pub struct Faults {
    pub module: String,
    /// Those of a bundle, in the order in which they are read.
    pub files: Vec<String>,
    /// Where the next ones belong.
    pub rule: String,
    pub list: Vec<Fault>,
}

impl Faults {
    pub fn of(head: &Head) -> Faults {
        Faults {
            module: head.name.clone(),
            files: head.files.clone(),
            ..Faults::default()
        }
    }

    pub fn push(&mut self, mut fault: Fault) {
        fault.module = self.module.clone();
        if fault.line > 0 {
            let file = self
                .files
                .get(fault.line.checked_div(SPAN).unwrap_or_default());
            fault.file = file.cloned().unwrap_or_default();
            fault.line = fault.line.checked_rem(SPAN).unwrap_or_default();
        }
        if fault.rule.is_empty() {
            fault.rule = self.rule.clone();
        }
        self.list.push(fault);
    }

    pub fn add(&mut self, line: usize, text: &str) {
        self.push(fault(line, text));
    }

    pub fn keep<T>(&mut self, result: Got<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(fault) => {
                self.push(fault);
                None
            }
        }
    }
}

/// All of them in one error, one on each line.
pub fn refuse(faults: &[Fault]) -> Error {
    Error::Invalid(format!(
        "모듈에 문제가 있어 시작하지 않습니다.\n{}",
        lines(faults)
    ))
}

pub fn lines(faults: &[Fault]) -> String {
    let lines: Vec<String> = faults.iter().map(|fault| fault.to_string()).collect();
    lines.join("\n")
}
