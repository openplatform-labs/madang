use super::Json;
use crate::error::{Error, Res};

pub const MAX_BYTES: usize = 16 * 1024 * 1024;
/// The parser calls itself for each level, and a stack overflow would end the process.
pub const MAX_DEPTH: usize = 64;

pub(super) fn parse(text: &str) -> Res<Json> {
    if text.len() > MAX_BYTES {
        return Err(Error::Invalid(format!(
            "JSON이 너무 큽니다(최대 {MAX_BYTES}바이트)."
        )));
    }
    let mut parser = Parser { text, pos: 0 };
    let value = parser.value(0)?;
    parser.skip_space();
    if parser.peek().is_some() {
        Err(parser.bad())
    } else {
        Ok(value)
    }
}

/// Length of the JSON number that `text` starts with, and whether it has neither a fraction nor an exponent.
pub(super) fn number_length(text: &str) -> Option<(usize, bool)> {
    let bytes = text.as_bytes();
    let run = |from: usize| {
        bytes
            .iter()
            .skip(from)
            .take_while(|byte| byte.is_ascii_digit())
            .count()
    };
    let mut end = usize::from(bytes.first() == Some(&b'-'));
    let whole = run(end);
    if whole == 0 || (whole > 1 && bytes.get(end) == Some(&b'0')) {
        return None;
    }
    end = end.saturating_add(whole);
    let mut integer = true;
    if bytes.get(end) == Some(&b'.') {
        integer = false;
        end = end.saturating_add(1);
        let fraction = run(end);
        if fraction == 0 {
            return None;
        }
        end = end.saturating_add(fraction);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        integer = false;
        end = end.saturating_add(1);
        if matches!(bytes.get(end), Some(b'+' | b'-')) {
            end = end.saturating_add(1);
        }
        let exponent = run(end);
        if exponent == 0 {
            return None;
        }
        end = end.saturating_add(exponent);
    }
    Some((end, integer))
}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn value(&mut self, depth: usize) -> Res<Json> {
        self.skip_space();
        match self.peek() {
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ if self.eat("null") => Ok(Json::Null),
            _ if self.eat("true") => Ok(Json::Bool(true)),
            _ if self.eat("false") => Ok(Json::Bool(false)),
            _ => Err(self.bad()),
        }
    }

    fn object(&mut self, depth: usize) -> Res<Json> {
        let inner = self.enter("{", depth)?;
        let mut fields: Vec<(String, Json)> = Vec::new();
        if self.eat("}") {
            return Ok(Json::Obj(fields));
        }
        loop {
            self.skip_space();
            let key = self.string()?;
            self.skip_space();
            self.need(":")?;
            fields.push((key, self.value(inner)?));
            self.skip_space();
            if self.eat("}") {
                break;
            }
            self.need(",")?;
        }
        // Readers disagree on which copy of a repeated key counts, so none is accepted.
        if has_repeated_key(&fields) {
            Err(self.bad())
        } else {
            Ok(Json::Obj(fields))
        }
    }

    fn array(&mut self, depth: usize) -> Res<Json> {
        let inner = self.enter("[", depth)?;
        let mut items = Vec::new();
        if self.eat("]") {
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.value(inner)?);
            self.skip_space();
            if self.eat("]") {
                return Ok(Json::Arr(items));
            }
            self.need(",")?;
        }
    }

    /// Reads the opening bracket and gives the depth of what is inside.
    fn enter(&mut self, bracket: &str, depth: usize) -> Res<usize> {
        if depth >= MAX_DEPTH {
            return Err(Error::Invalid(format!(
                "JSON이 너무 깊습니다(최대 {MAX_DEPTH}단계)."
            )));
        }
        self.need(bracket)?;
        self.skip_space();
        Ok(depth.saturating_add(1))
    }

    fn number(&mut self) -> Res<Json> {
        let (length, integer) = number_length(self.rest()).ok_or_else(|| self.bad())?;
        let text = self.rest().get(..length).unwrap_or("");
        self.skip(length);
        match text.parse() {
            Ok(value) if integer => Ok(Json::Int(value)),
            _ => Ok(Json::Num(text.to_string())),
        }
    }

    fn string(&mut self) -> Res<String> {
        self.need("\"")?;
        let mut out = String::new();
        loop {
            let plain = self
                .rest()
                .bytes()
                .take_while(|byte| !matches!(byte, b'"' | b'\\' | 0..=0x1f))
                .count();
            out.push_str(self.rest().get(..plain).unwrap_or(""));
            self.skip(plain);
            if self.eat("\"") {
                return Ok(out);
            }
            self.need("\\")?;
            out.push(self.escape()?);
        }
    }

    fn escape(&mut self) -> Res<char> {
        let kind = self.peek().ok_or_else(|| self.bad())?;
        let character = match kind {
            b'"' | b'\\' | b'/' => char::from(kind),
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => return self.unicode_escape(),
            _ => return Err(self.bad()),
        };
        self.skip(1);
        Ok(character)
    }

    fn unicode_escape(&mut self) -> Res<char> {
        let first = self.unit()?;
        let code = if (0xD800..0xDC00).contains(&first) {
            self.need("\\")?;
            let second = self.unit()?;
            if !(0xDC00..0xE000).contains(&second) {
                return Err(self.bad());
            }
            0x1_0000 | ((first & 0x3FF) << 10) | (second & 0x3FF)
        } else {
            first
        };
        char::from_u32(code).ok_or_else(|| self.bad())
    }

    /// The `uXXXX` of an escape.
    fn unit(&mut self) -> Res<u32> {
        self.need("u")?;
        let digits = self.rest().get(..4).ok_or_else(|| self.bad())?;
        let mut unit: u32 = 0;
        for character in digits.chars() {
            unit = (unit << 4) | character.to_digit(16).ok_or_else(|| self.bad())?;
        }
        self.skip(4);
        Ok(unit)
    }

    fn rest(&self) -> &'a str {
        self.text.get(self.pos..).unwrap_or("")
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn skip(&mut self, count: usize) {
        self.pos = self.pos.saturating_add(count);
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.skip(1);
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        let found = self.rest().starts_with(token);
        if found {
            self.skip(token.len());
        }
        found
    }

    fn need(&mut self, token: &str) -> Res<()> {
        if self.eat(token) {
            Ok(())
        } else {
            Err(self.bad())
        }
    }

    fn bad(&self) -> Error {
        Error::Invalid(format!(
            "JSON 형식이 올바르지 않습니다({}바이트 위치).",
            self.pos
        ))
    }
}

/// Sorting keeps this fast for an object with very many keys.
fn has_repeated_key(fields: &[(String, Json)]) -> bool {
    let mut keys: Vec<&String> = fields.iter().map(|(key, _)| key).collect();
    keys.sort();
    keys.iter()
        .zip(keys.iter().skip(1))
        .any(|(one, next)| one == next)
}
