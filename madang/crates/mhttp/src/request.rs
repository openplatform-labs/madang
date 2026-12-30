use crate::cookie::cookie_value;
use mbase::{Error, Json, Res};
use std::net::{IpAddr, Ipv4Addr};

/// Values that JSON in a request may hold, roughly. One can take 100 times the memory of its text, so the length of the
/// body alone doesn't bound it.
const MAX_JSON_VALUES: usize = 100_000;

/// The server answers HEAD itself, from what the application gives for the same GET.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

impl Method {
    pub fn name(&self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
        }
    }
}

/// Header fields in the order they came. Names are in lower case.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Headers {
    fields: Vec<(String, String)>,
}

impl Headers {
    pub fn add(&mut self, name: &str, value: &str) {
        self.fields
            .push((name.to_ascii_lowercase(), value.to_string()));
    }

    /// The first value. `name` must be in lower case.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(own, _)| own.as_str() == name)
            .map(|(_, value)| value.as_str())
    }

    /// The values of all fields called `name`.
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.fields
            .iter()
            .filter(|(own, _)| own.as_str() == name)
            .map(|(_, value)| value.as_str())
            .collect()
    }

    pub fn count(&self, name: &str) -> usize {
        self.all(name).len()
    }

    pub fn len(&self) -> usize {
        self.fields.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }
}

/// A complete request that has passed every check of the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    /// Decoded, starts with `/`, without `.` or `..` segments and without control characters.
    pub path: String,
    /// What follows `?`, not decoded.
    pub query: String,
    pub headers: Headers,
    pub body: Vec<u8>,
    /// Personal data: use it for login limits, don't log it.
    pub peer: IpAddr,
}

impl Request {
    /// For the tests of an application. The peer is 127.0.0.1.
    pub fn new(method: Method, path: &str, body: &str) -> Request {
        Request {
            method,
            path: path.to_string(),
            query: String::new(),
            headers: Headers::default(),
            body: body.as_bytes().to_vec(),
            peer: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)
    }

    /// `None` if the cookie is missing, and also if it came more than once: then someone else may have set one of them.
    pub fn cookie(&self, name: &str) -> Option<&str> {
        cookie_value(self.headers.get("cookie")?, name)
    }

    /// The token in `Authorization: Bearer …`.
    pub fn bearer(&self) -> Option<&str> {
        let (kind, token) = self.header("authorization")?.split_once(' ')?;
        kind.eq_ignore_ascii_case("bearer").then_some(token.trim())
    }

    pub fn json(&self) -> Res<Json> {
        // Each value but the first follows one of these.
        let marks = self
            .body
            .iter()
            .filter(|byte| matches!(byte, b',' | b'[' | b'{'));
        if marks.count() > MAX_JSON_VALUES {
            return Err(Error::Invalid("요청에 든 값이 너무 많습니다.".to_string()));
        }
        match std::str::from_utf8(&self.body) {
            Ok(text) => Json::parse(text),
            Err(_) => Err(Error::Invalid("요청이 UTF-8이 아닙니다.".to_string())),
        }
    }
}
