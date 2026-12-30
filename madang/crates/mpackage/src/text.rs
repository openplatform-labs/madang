//! From the text of a file to its lines, each with those that belong to it, and to the words on them.

use crate::fault::{Faults, Got, fault};

/// How deep lines and expressions may stand in each other. Reading, checking and running all call themselves for each
/// level, and a stack overflow would end the server.
pub const MAX_DEPTH: usize = 32;
const INDENT: usize = 2;
/// What follows this line is JSON.
const ABOUT: &str = "about";
const PART: &str = "  part ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Word {
    /// `this.bom_id.name`
    Name(String),
    /// `12`, `0.5` or `1.0.0`
    Number(String),
    /// Without its quotes.
    Text(String),
    Sign(&'static str),
}

#[derive(Debug, Clone)]
pub struct Token {
    pub word: Word,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub no: usize,
    pub tokens: Vec<Token>,
    pub below: Vec<Line>,
}

pub struct Tree {
    pub lines: Vec<Line>,
    /// The line of `about` and what follows.
    pub about: Option<(usize, String)>,
}

const SIGNS: [&str; 20] = [
    "->", "==", "!=", "<=", ">=", "<", ">", "=", "(", ")", "[", "]", ",", ":", "+", "-", "*", "/",
    "{", "}",
];

/// `before` is the number before that of the first line. Only the head of a bundle `has_parts`: lines with the path of a file.
pub fn tree(text: &str, before: usize, has_parts: bool, faults: &mut Faults) -> Tree {
    let mut flat: Vec<(usize, Line)> = Vec::new();
    let mut about = None;
    let mut open = 0usize;
    let mut rest = text;
    let mut no = before;
    while !rest.is_empty() {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        rest = after;
        no = no.saturating_add(1);
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line == ABOUT && open == 0 {
            about = Some((no, rest.to_string()));
            break;
        }
        let part = line.strip_prefix(PART).filter(|_| has_parts && open == 0);
        let words = part.map_or_else(|| words(line, no), |path| Ok(part_words(path, no)));
        let tokens = match words {
            Ok(tokens) if tokens.is_empty() => continue,
            Ok(tokens) => tokens,
            Err(fault) => {
                faults.push(fault);
                continue;
            }
        };
        let is_joined = open > 0;
        for token in &tokens {
            match token.word {
                Word::Sign("(" | "[") => open = open.saturating_add(1),
                Word::Sign(")" | "]") => open = open.saturating_sub(1),
                _ => {}
            }
        }
        if is_joined {
            if let Some((_, last)) = flat.last_mut() {
                last.tokens.extend(tokens);
            }
            continue;
        }
        match level(line, no) {
            Ok(level) => flat.push((
                level,
                Line {
                    no,
                    tokens,
                    below: Vec::new(),
                },
            )),
            Err(fault) => faults.push(fault),
        }
    }
    if open > 0 {
        faults.add(no, "괄호가 닫히지 않았습니다.");
    }
    Tree {
        lines: nest(flat, faults),
        about,
    }
}

fn level(line: &str, no: usize) -> Got<usize> {
    let spaces = line
        .len()
        .saturating_sub(line.trim_start_matches(' ').len());
    if spaces.checked_rem(INDENT) != Some(0) {
        return Err(fault(no, "빈칸을 두 개씩 들여 쓰십시오."));
    }
    let level = spaces.checked_div(INDENT).unwrap_or(0);
    if level >= MAX_DEPTH {
        return Err(fault(no, "너무 깊게 들여 썼습니다."));
    }
    Ok(level)
}

/// Puts each line below the last one that stands further left.
fn nest(flat: Vec<(usize, Line)>, faults: &mut Faults) -> Vec<Line> {
    let mut top: Vec<Line> = Vec::new();
    // The open lines, each below the one before.
    let mut open: Vec<Line> = Vec::new();
    for (level, line) in flat {
        if level > open.len() {
            faults.add(line.no, "윗줄보다 두 칸 넘게 들여 썼습니다.");
            continue;
        }
        close(&mut open, &mut top, level);
        open.push(line);
    }
    close(&mut open, &mut top, 0);
    top
}

fn close(open: &mut Vec<Line>, top: &mut Vec<Line>, level: usize) {
    while open.len() > level {
        let Some(done) = open.pop() else {
            return;
        };
        match open.last_mut() {
            Some(above) => above.below.push(done),
            None => top.push(done),
        }
    }
}

/// A path isn't made of words, so it counts as a text.
fn part_words(path: &str, no: usize) -> Vec<Token> {
    let path = path.split_once('#').map_or(path, |(path, _)| path);
    let words = [
        Word::Name("part".to_string()),
        Word::Text(path.trim_matches(' ').to_string()),
    ];
    let words = words.into_iter();
    words.map(|word| Token { word, line: no }).collect()
}

fn words(line: &str, no: usize) -> Got<Vec<Token>> {
    let mut found = Vec::new();
    let mut rest = line;
    loop {
        rest = rest.trim_start_matches(' ');
        let Some(first) = rest.chars().next() else {
            return Ok(found);
        };
        let (word, after) = match first {
            '#' => return Ok(found),
            '"' => quoted(rest, no)?,
            'a'..='z' => {
                let (name, after) = run(rest, |it| {
                    it.is_ascii_lowercase() || it.is_ascii_digit() || it == '_' || it == '.'
                });
                (Word::Name(name), after)
            }
            '0'..='9' => {
                let (number, after) = run(rest, |it| it.is_ascii_digit() || it == '.');
                (Word::Number(number), after)
            }
            '\t' => return Err(fault(no, "탭은 쓰지 않습니다. 빈칸으로 들여 쓰십시오.")),
            _ => {
                let mut signs = SIGNS.iter();
                let sign = signs.find(|sign: &&&str| rest.starts_with(**sign));
                let sign = sign.ok_or_else(|| fault(no, &format!("모르는 글자입니다: {first}")))?;
                let after = rest.get(sign.len()..).unwrap_or("");
                (Word::Sign(sign), after)
            }
        };
        found.push(Token { word, line: no });
        rest = after;
    }
}

fn run<F: Fn(char) -> bool>(text: &str, fits: F) -> (String, &str) {
    let mut end = text.len();
    for (place, letter) in text.char_indices() {
        if !fits(letter) {
            end = place;
            break;
        }
    }
    let taken = text.get(..end).unwrap_or("").to_string();
    (taken, text.get(end..).unwrap_or(""))
}

fn quoted(text: &str, no: usize) -> Got<(Word, &str)> {
    let mut found = String::new();
    let mut is_escaped = false;
    for (place, letter) in text.char_indices().skip(1) {
        if is_escaped {
            if letter != '"' && letter != '\\' {
                return Err(fault(no, "글 안에서는 \\\"와 \\\\만 쓸 수 있습니다."));
            }
            found.push(letter);
            is_escaped = false;
        } else if letter == '\\' {
            is_escaped = true;
        } else if letter == '"' {
            let after = place.saturating_add(1);
            return Ok((Word::Text(found), text.get(after..).unwrap_or("")));
        } else if letter.is_control() {
            return Err(fault(no, "글 안에 쓸 수 없는 글자가 있습니다."));
        } else {
            found.push(letter);
        }
    }
    Err(fault(no, "글이 \"로 끝나지 않았습니다."))
}
