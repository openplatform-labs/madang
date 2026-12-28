use crate::head::Reject;
use std::sync::Arc;

/// ARCHITECTURE.md section 8. If the renderer ever needs less, write the reason down there first.
const POLICY: &str = "Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; \
    connect-src 'self'";
const SECURITY: &str = "; img-src 'self' data:; font-src 'self'; frame-ancestors 'none'; base-uri 'none'; \
    form-action 'none'\r\n\
    X-Content-Type-Options: nosniff\r\n\
    Referrer-Policy: same-origin\r\n\
    Cross-Origin-Resource-Policy: same-origin\r\n";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Body {
    Owned(Vec<u8>),
    Shared(Arc<Vec<u8>>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Body,
}

impl Response {
    pub fn new(status: u16, content_type: &'static str, body: Vec<u8>) -> Response {
        Response {
            status,
            headers: vec![("Content-Type", content_type.to_string())],
            body: Body::Owned(body),
        }
    }

    pub fn json(status: u16, body: String) -> Response {
        Response::new(status, "application/json", body.into_bytes())
    }

    pub fn text(status: u16, body: &str) -> Response {
        Response::new(
            status,
            "text/plain; charset=utf-8",
            body.as_bytes().to_vec(),
        )
    }

    pub(crate) fn shared(content_type: &'static str, body: Arc<Vec<u8>>) -> Response {
        Response {
            status: 200,
            headers: vec![("Content-Type", content_type.to_string())],
            body: Body::Shared(body),
        }
    }

    pub(crate) fn not_modified() -> Response {
        Response {
            status: 304,
            headers: Vec::new(),
            body: Body::Owned(Vec::new()),
        }
    }

    /// Adds a field. Only printable ASCII of `value` is kept, so that a value can't start another field.
    pub fn header(mut self, name: &'static str, value: &str) -> Response {
        let is_allowed = |character: &char| (' '..='~').contains(character);
        self.headers
            .push((name, value.chars().filter(is_allowed).collect()));
        self
    }

    pub fn status(&self) -> u16 {
        self.status
    }

    pub fn body(&self) -> &[u8] {
        match &self.body {
            Body::Owned(bytes) => bytes.as_slice(),
            Body::Shared(bytes) => bytes.as_slice(),
        }
    }

    /// The first value of a field that `header` added. `name` in any case.
    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(own, _)| own.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The bytes to send: the head with a body of our own, then a shared body.
    pub(crate) fn into_wire(
        self,
        date: &str,
        keeps: bool,
        is_head: bool,
        fetches: &str,
    ) -> (Vec<u8>, Option<Arc<Vec<u8>>>) {
        let status = if (200..600).contains(&self.status) {
            self.status
        } else {
            500
        };
        let mut head = format!("HTTP/1.1 {status} {}\r\nDate: {date}\r\n", reason(status));
        let has_body = status != 204 && status != 304;
        if has_body {
            head.push_str(&format!("Content-Length: {}\r\n", self.body().len()));
        }
        if !keeps {
            head.push_str("Connection: close\r\n");
        }
        if self.header_value("Cache-Control").is_none() {
            head.push_str("Cache-Control: no-store\r\n");
        }
        for (name, value) in &self.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str(POLICY);
        if !fetches.is_empty() {
            head.push(' ');
            head.push_str(fetches);
        }
        head.push_str(SECURITY);
        head.push_str("\r\n");
        let mut bytes = head.into_bytes();
        if is_head || !has_body {
            return (bytes, None);
        }
        match self.body {
            Body::Owned(body) => {
                bytes.extend_from_slice(&body);
                (bytes, None)
            }
            Body::Shared(body) => (bytes, Some(body)),
        }
    }
}

/// What the server answers when a request never reaches the application.
pub fn refusal(reject: Reject) -> Response {
    let text = match reject.status {
        403 => "허용되지 않은 요청입니다.",
        408 => "요청을 제때 받지 못했습니다.",
        413 => "보낸 내용이 너무 큽니다.",
        421 => "이 주소로는 접속할 수 없습니다. 관리자에게 접속 주소를 확인하십시오.",
        503 => "지금은 요청이 많습니다. 잠시 뒤에 다시 시도하십시오.",
        _ => "처리할 수 없는 요청입니다.",
    };
    let response = Response::text(reject.status, text);
    match reject.status {
        405 => response.header("Allow", "GET, HEAD, POST"),
        503 => response.header("Retry-After", "1"),
        _ => response,
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Content Too Large",
        414 => "URI Too Long",
        415 => "Unsupported Media Type",
        417 => "Expectation Failed",
        421 => "Misdirected Request",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        505 => "HTTP Version Not Supported",
        _ => "Other",
    }
}
