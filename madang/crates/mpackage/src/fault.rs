//! What is wrong in a file. All of it is gathered, so that nobody has to start again for each mistake.

use mbase::Error;
use std::fmt;

/// One mistake, for the log now and for a screen later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub module: String,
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
        if !self.rule.is_empty() {
            write!(f, " → {}", self.rule)?;
        }
        if self.line > 0 {
            write!(f, " → {}행", self.line)?;
        }
        write!(f, ": {}", self.text)
    }
}

/// The mistakes of one file.
#[derive(Debug, Default)]
pub struct Faults {
    pub module: String,
    /// Where the next ones belong.
    pub rule: String,
    pub list: Vec<Fault>,
}

impl Faults {
    pub fn of(module: &str) -> Faults {
        Faults {
            module: module.to_string(),
            ..Faults::default()
        }
    }

    pub fn push(&mut self, mut fault: Fault) {
        fault.module = self.module.clone();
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
