//! Reads the words of a line one after the other, and expressions.

use crate::fault::{Got, fault};
use crate::text::{Line, MAX_DEPTH, Token, Word};
use mbase::Dec;
use mkernel::Value;
use mkernel::script::{Fold, Sign};

/// An expression as it is written.
#[derive(Debug, Clone)]
pub struct Ast {
    pub line: usize,
    /// How many expressions stand in each other here.
    pub depth: usize,
    pub form: Form,
}

#[derive(Debug, Clone)]
pub enum Form {
    Is(Value),
    /// `this.bom_id.name`, `today`, `state`
    Path(Vec<String>),
    List(Vec<Ast>),
    Not(Box<Ast>),
    And(Box<Ast>, Box<Ast>),
    Or(Box<Ast>, Box<Ast>),
    Two(Sign, Box<Ast>, Box<Ast>),
    Fold(Fold, Box<Each>),
    Find(Box<FindAst>),
    /// `count(…)`, `stock.transfer(…)`. An argument may have a name.
    Call(String, Vec<(String, Ast)>),
    /// `(name: …, name: …)`
    Named(Vec<(String, Ast)>),
    /// `each x in …: …`
    Each(Box<Each>),
    /// `one (…)`
    One(Box<Ast>),
}

#[derive(Debug, Clone)]
pub struct Each {
    pub name: String,
    pub list: Ast,
    pub body: Ast,
}

#[derive(Debug, Clone)]
pub struct FindAst {
    pub model: String,
    pub test: Option<Ast>,
    pub order: String,
}

pub struct Cursor<'l> {
    tokens: &'l [Token],
    at: usize,
    line: usize,
    depth: usize,
}

impl<'l> Cursor<'l> {
    pub fn new(line: &'l Line) -> Cursor<'l> {
        Cursor {
            tokens: &line.tokens,
            at: 0,
            line: line.no,
            depth: 0,
        }
    }

    fn peek(&self) -> Option<&'l Word> {
        self.tokens.get(self.at).map(|token| &token.word)
    }

    /// The line of the next word.
    pub fn line(&self) -> usize {
        let token = self.tokens.get(self.at);
        token.map_or(self.line, |token| token.line)
    }

    fn step(&mut self) {
        self.line = self.line();
        self.at = self.at.saturating_add(1);
    }

    pub fn bad<T>(&self, text: &str) -> Got<T> {
        Err(fault(self.line(), text))
    }

    pub fn is_done(&self) -> bool {
        self.at >= self.tokens.len()
    }

    /// Nothing may follow.
    pub fn end(&self) -> Got<()> {
        if self.is_done() {
            return Ok(());
        }
        self.bad("이 줄의 뒷부분을 읽을 수 없습니다.")
    }

    pub fn takes(&mut self, sign: &str) -> bool {
        let is_it = matches!(self.peek(), Some(Word::Sign(next)) if *next == sign);
        if is_it {
            self.step();
        }
        is_it
    }

    pub fn takes_word(&mut self, word: &str) -> bool {
        let is_it = matches!(self.peek(), Some(Word::Name(next)) if next == word);
        if is_it {
            self.step();
        }
        is_it
    }

    pub fn must(&mut self, sign: &str) -> Got<()> {
        if self.takes(sign) {
            return Ok(());
        }
        self.bad(&format!("여기에는 {sign}이(가) 와야 합니다."))
    }

    pub fn must_word(&mut self, word: &str) -> Got<()> {
        if self.takes_word(word) {
            return Ok(());
        }
        self.bad(&format!("여기에는 {word}이(가) 와야 합니다."))
    }

    /// With points in it or not.
    pub fn name(&mut self) -> Got<String> {
        match self.peek() {
            Some(Word::Name(name)) if !name.ends_with('.') && !name.contains("..") => {
                self.step();
                Ok(name.clone())
            }
            _ => self.bad("여기에는 이름이 와야 합니다."),
        }
    }

    /// Without points.
    pub fn short_name(&mut self) -> Got<String> {
        let line = self.line();
        let name = self.name()?;
        if name.contains('.') {
            return Err(fault(
                line,
                &format!("{name}: 이 이름에는 점을 쓰지 않습니다."),
            ));
        }
        Ok(name)
    }

    pub fn text(&mut self) -> Got<String> {
        match self.peek() {
            Some(Word::Text(text)) => {
                self.step();
                Ok(text.clone())
            }
            _ => self.bad("여기에는 \"글\"이 와야 합니다."),
        }
    }

    pub fn may_text(&mut self) -> Option<String> {
        self.text().ok()
    }

    pub fn number(&mut self) -> Got<String> {
        match self.peek() {
            Some(Word::Number(number)) => {
                self.step();
                Ok(number.clone())
            }
            _ => self.bad("여기에는 수가 와야 합니다."),
        }
    }

    /// At least one.
    pub fn names(&mut self) -> Got<Vec<String>> {
        let mut found = vec![self.name()?];
        while self.takes(",") {
            found.push(self.name()?);
        }
        Ok(found)
    }

    pub fn condition(&mut self) -> Got<Option<Ast>> {
        if self.takes_word("where") {
            return self.expr().map(Some);
        }
        Ok(None)
    }

    pub fn expr(&mut self) -> Got<Ast> {
        self.depth = self.depth.saturating_add(1);
        if self.depth > MAX_DEPTH {
            return self.bad("식이 너무 깊습니다.");
        }
        let mut left = self.both()?;
        while self.takes_word("or") {
            let right = self.both()?;
            left = shallow(left.line, Form::Or(Box::new(left), Box::new(right)))?;
        }
        self.depth = self.depth.saturating_sub(1);
        Ok(left)
    }

    fn both(&mut self) -> Got<Ast> {
        let mut left = self.test()?;
        while self.takes_word("and") {
            let right = self.test()?;
            left = shallow(left.line, Form::And(Box::new(left), Box::new(right)))?;
        }
        Ok(left)
    }

    fn test(&mut self) -> Got<Ast> {
        let line = self.line();
        if self.takes_word("not") {
            self.depth = self.depth.saturating_add(1);
            if self.depth > MAX_DEPTH {
                return self.bad("식이 너무 깊습니다.");
            }
            let inner = self.test()?;
            self.depth = self.depth.saturating_sub(1);
            return Ok(at(line, Form::Not(Box::new(inner))));
        }
        let left = self.sum()?;
        let sign = match self.peek() {
            Some(Word::Sign("==")) => Sign::Equal,
            Some(Word::Sign("!=")) => Sign::Differs,
            Some(Word::Sign("<")) => Sign::Less,
            Some(Word::Sign("<=")) => Sign::LessOrEqual,
            Some(Word::Sign(">")) => Sign::More,
            Some(Word::Sign(">=")) => Sign::MoreOrEqual,
            Some(Word::Name(name)) if name == "in" => Sign::In,
            _ => return Ok(left),
        };
        self.step();
        let right = self.sum()?;
        Ok(at(line, Form::Two(sign, Box::new(left), Box::new(right))))
    }

    fn sum(&mut self) -> Got<Ast> {
        let mut left = self.product()?;
        loop {
            let sign = if self.takes("+") {
                Sign::Plus
            } else if self.takes("-") {
                Sign::Minus
            } else {
                return Ok(left);
            };
            let right = self.product()?;
            left = shallow(left.line, Form::Two(sign, Box::new(left), Box::new(right)))?;
        }
    }

    fn product(&mut self) -> Got<Ast> {
        let mut left = self.single()?;
        loop {
            let sign = if self.takes("*") {
                Sign::Times
            } else if self.takes("/") {
                Sign::By
            } else {
                return Ok(left);
            };
            let right = self.single()?;
            left = shallow(left.line, Form::Two(sign, Box::new(left), Box::new(right)))?;
        }
    }

    fn single(&mut self) -> Got<Ast> {
        let line = self.line();
        if self.takes("-") {
            let zero = at(line, Form::Is(Value::Int(0)));
            let form = Form::Two(Sign::Minus, Box::new(zero), Box::new(self.plain()?));
            return Ok(at(line, form));
        }
        self.plain()
    }

    fn plain(&mut self) -> Got<Ast> {
        let line = self.line();
        let form = match self.peek() {
            Some(Word::Text(text)) => {
                self.step();
                Form::Is(Value::Text(text.clone()))
            }
            Some(Word::Number(number)) => {
                self.step();
                Form::Is(numeral(number, line)?)
            }
            Some(Word::Sign("(")) => return self.bracket(")", line),
            Some(Word::Sign("[")) => return self.bracket("]", line),
            Some(Word::Name(_)) => return self.word(line),
            _ => return self.bad("여기에는 값이 와야 합니다."),
        };
        Ok(at(line, form))
    }

    /// `(a)` is `a`, `(a, b)` a list, and `(name: a)` named values.
    fn bracket(&mut self, end: &str, line: usize) -> Got<Ast> {
        self.step();
        self.bracket_of(end, line)
    }

    fn bracket_of(&mut self, end: &str, line: usize) -> Got<Ast> {
        let mut plain = Vec::new();
        let mut named = Vec::new();
        for (name, value) in self.args(end)? {
            if name.is_empty() {
                plain.push(value);
            } else {
                named.push((name, value));
            }
        }
        if !named.is_empty() {
            if !plain.is_empty() {
                return Err(fault(line, "이름이 있는 값과 없는 값을 섞지 못합니다."));
            }
            return Ok(at(line, Form::Named(named)));
        }
        if end == ")"
            && plain.len() == 1
            && let Some(only) = plain.pop()
        {
            return Ok(only);
        }
        Ok(at(line, Form::List(plain)))
    }

    /// Up to the closing sign, which is taken too.
    fn args(&mut self, end: &str) -> Got<Vec<(String, Ast)>> {
        let mut found = Vec::new();
        if self.takes(end) {
            return Ok(found);
        }
        loop {
            let next = self.tokens.get(self.at.saturating_add(1));
            let is_named = next.is_some_and(|next| next.word == Word::Sign(":"));
            let name = if is_named {
                let name = self.short_name()?;
                self.must(":")?;
                name
            } else {
                String::new()
            };
            found.push((name, self.expr()?));
            if self.takes(end) {
                return Ok(found);
            }
            self.must(",")?;
        }
    }

    pub fn each(&mut self) -> Got<Each> {
        let name = self.short_name()?;
        self.must_word("in")?;
        let list = self.expr()?;
        self.must(":")?;
        let body = self.expr()?;
        Ok(Each { name, list, body })
    }

    fn word(&mut self, line: usize) -> Got<Ast> {
        let name = self.name()?;
        let form = match name.as_str() {
            "yes" => Form::Is(Value::Bool(true)),
            "no" => Form::Is(Value::Bool(false)),
            "empty" => Form::Is(Value::Null),
            "find" => Form::Find(Box::new(self.find()?)),
            "each" => Form::Each(Box::new(self.each()?)),
            "one" => {
                self.must("(")?;
                Form::One(Box::new(self.bracket_of(")", line)?))
            }
            "sum" | "all" | "any" => {
                let fold = match name.as_str() {
                    "sum" => Fold::Sum,
                    "all" => Fold::All,
                    _ => Fold::Any,
                };
                self.must("(")?;
                self.must_word("each")?;
                let each = self.each()?;
                self.must(")")?;
                Form::Fold(fold, Box::new(each))
            }
            _ if self.takes("(") => Form::Call(name, self.args(")")?),
            _ => Form::Path(name.split('.').map(|part| part.to_string()).collect()),
        };
        Ok(at(line, form))
    }

    fn find(&mut self) -> Got<FindAst> {
        let model = self.name()?;
        let test = self.condition()?;
        let order = if self.takes_word("order") {
            self.text()?
        } else {
            String::new()
        };
        Ok(FindAst { model, test, order })
    }
}

/// For what grows with each sign of a long line. Even to forget a tree takes as much stack as it is deep.
fn shallow(line: usize, form: Form) -> Got<Ast> {
    let made = at(line, form);
    if made.depth > MAX_DEPTH {
        return Err(fault(line, "식이 너무 깊거나 깁니다."));
    }
    Ok(made)
}

pub fn at(line: usize, form: Form) -> Ast {
    let depth = match &form {
        Form::Is(_) => 0,
        Form::Path(parts) => parts.len(),
        Form::List(items) => items.iter().map(|it| it.depth).max().unwrap_or(0),
        Form::Call(_, items) | Form::Named(items) => {
            items.iter().map(|(_, it)| it.depth).max().unwrap_or(0)
        }
        Form::Not(inner) | Form::One(inner) => inner.depth,
        Form::And(left, right) | Form::Or(left, right) | Form::Two(_, left, right) => {
            left.depth.max(right.depth)
        }
        Form::Fold(_, each) | Form::Each(each) => each.list.depth.max(each.body.depth),
        Form::Find(find) => find.test.as_ref().map_or(0, |test| test.depth),
    };
    Ast {
        line,
        depth: depth.saturating_add(1),
        form,
    }
}

fn numeral(text: &str, line: usize) -> Got<Value> {
    if let Ok(whole) = text.parse::<i64>() {
        return Ok(Value::Int(whole));
    }
    let number = Dec::parse(text).map_err(|_| fault(line, &format!("수가 아닙니다: {text}")))?;
    Ok(Value::Dec(number))
}
