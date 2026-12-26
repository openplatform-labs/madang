use crate::request::{Headers, Method};
use crate::target::parse_target;

/// Bytes of the request line and all header fields.
pub const MAX_HEAD: usize = 16 * 1024;
const MAX_TARGET: usize = 4 * 1024;
const MAX_FIELDS: usize = 100;

/// If one of these came twice, two readers could disagree about which one counts.
const SINGLE: &[&str] = &[
    "host",
    "content-length",
    "content-type",
    "transfer-encoding",
    "cookie",
    "authorization",
    "origin",
    "expect",
    "x-madang",
];

/// Why a request is not taken. `why` goes to the log, so it holds nothing from the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reject {
    pub status: u16,
    pub why: &'static str,
}

impl Reject {
    pub fn new(status: u16, why: &'static str) -> Reject {
        Reject { status, why }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub method: Method,
    /// HEAD is a GET whose answer has no body.
    pub is_head: bool,
    pub path: String,
    pub query: String,
    pub headers: Headers,
    /// Bytes of the body.
    pub length: usize,
    /// Whether the connection may carry another request.
    pub keeps: bool,
}

/// `bytes` ends with the empty line, and every CR and LF in it is part of a CRLF. `Inbox` makes sure of that.
pub fn parse_head(bytes: &[u8]) -> Result<Head, Reject> {
    let text = String::from_utf8_lossy(bytes).to_string();
    let (first, rest) = text.split_once("\r\n").unwrap_or((text.as_str(), ""));
    let (method, is_head, target, is_old) = parse_first_line(first)?;
    let (path, query) = parse_target(target).ok_or(Reject::new(400, "bad target"))?;
    let headers = parse_fields(rest)?;
    let length = body_length(&headers, method)?;
    let keeps = !is_old && !wants_close(&headers);
    Ok(Head {
        method,
        is_head,
        path,
        query,
        headers,
        length,
        keeps,
    })
}

fn parse_first_line(line: &str) -> Result<(Method, bool, &str, bool), Reject> {
    let mut parts = line.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Reject::new(400, "bad request line"));
    };
    if !is_token(method) {
        return Err(Reject::new(400, "bad method"));
    }
    let is_old = match version {
        "HTTP/1.1" => false,
        "HTTP/1.0" => true,
        _ if version.starts_with("HTTP/") => return Err(Reject::new(505, "version")),
        _ => return Err(Reject::new(400, "bad request line")),
    };
    if target.len() > MAX_TARGET {
        return Err(Reject::new(414, "long target"));
    }
    match method {
        "GET" => Ok((Method::Get, false, target, is_old)),
        "HEAD" => Ok((Method::Get, true, target, is_old)),
        "POST" => Ok((Method::Post, false, target, is_old)),
        _ => Err(Reject::new(405, "method")),
    }
}

fn parse_fields(text: &str) -> Result<Headers, Reject> {
    let mut headers = Headers::default();
    for line in text.split("\r\n") {
        if line.is_empty() {
            break;
        }
        // A folded line starts with a space, which no name has.
        let (name, value) = line.split_once(':').ok_or(Reject::new(400, "bad field"))?;
        if !is_token(name) {
            return Err(Reject::new(400, "bad field name"));
        }
        if headers.len() >= MAX_FIELDS {
            return Err(Reject::new(431, "too many fields"));
        }
        headers.add(name, value.trim_matches([' ', '\t']));
    }
    for name in SINGLE {
        if headers.count(name) > 1 {
            return Err(Reject::new(400, "repeated field"));
        }
    }
    Ok(headers)
}

fn body_length(headers: &Headers, method: Method) -> Result<usize, Reject> {
    let length = headers.get("content-length");
    if headers.get("transfer-encoding").is_some() {
        let status = if length.is_some() { 400 } else { 501 };
        return Err(Reject::new(status, "transfer-encoding"));
    }
    let Some(length) = length else {
        return match method {
            Method::Get => Ok(0),
            Method::Post => Err(Reject::new(411, "no length")),
        };
    };
    if length.is_empty() || !length.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Reject::new(400, "bad length"));
    }
    let length = length
        .parse::<usize>()
        .map_err(|_| Reject::new(413, "large body"))?;
    if length > 0 && method == Method::Get {
        return Err(Reject::new(400, "body in GET"));
    }
    Ok(length)
}

fn wants_close(headers: &Headers) -> bool {
    headers
        .all("connection")
        .iter()
        .flat_map(|value| value.split(','))
        .any(|option: &str| option.trim().eq_ignore_ascii_case("close"))
}

/// The `token` of RFC 9110.
fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
}
