use crate::guard;
use crate::head::{Head, MAX_HEAD, Reject, parse_head};
use crate::request::Request;

/// What the owner of the server decides about requests.
#[derive(Debug, Clone)]
pub struct Rules {
    pub hosts: Vec<String>,
    pub body_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrived {
    pub request: Request,
    pub is_head: bool,
    pub keeps: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// The next request is not complete yet.
    More,
    Ready(Box<Arrived>),
    /// Nothing after this can be read, so the connection has to end.
    Refused(Reject),
}

/// Turns the bytes of a connection into requests. How the bytes are cut into pieces makes no difference.
#[derive(Debug, Default)]
pub struct Inbox {
    bytes: Vec<u8>,
    /// How many bytes of an incomplete head have been looked at.
    scanned: usize,
    /// While its body is still arriving. `bytes` then starts with the body.
    head: Option<Head>,
}

impl Inbox {
    pub fn push(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// Whether no part of a request is here.
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty() && self.head.is_none()
    }

    pub fn take_request(&mut self, rules: &Rules) -> Step {
        match self.advance(rules) {
            Ok(None) => Step::More,
            Ok(Some(arrived)) => Step::Ready(Box::new(arrived)),
            Err(reject) => Step::Refused(reject),
        }
    }

    fn advance(&mut self, rules: &Rules) -> Result<Option<Arrived>, Reject> {
        let head = match self.head.take() {
            Some(head) => head,
            None => match self.find_end()? {
                Some(end) => self.start(end, rules)?,
                None => return Ok(None),
            },
        };
        if self.bytes.len() < head.length {
            self.head = Some(head);
            return Ok(None);
        }
        let body = self.cut(head.length);
        let mut request = Request::new(head.method, &head.path, "");
        request.query = head.query;
        request.headers = head.headers;
        request.body = body;
        Ok(Some(Arrived {
            request,
            is_head: head.is_head,
            keeps: head.keeps,
        }))
    }

    /// Checks the head before its body is read.
    fn start(&mut self, end: usize, rules: &Rules) -> Result<Head, Reject> {
        let head = parse_head(&self.cut(end))?;
        guard::check(&head, &rules.hosts)?;
        if head.length > rules.body_bytes {
            return Err(Reject::new(413, "large body"));
        }
        if head.headers.get("expect").is_some() {
            return Err(Reject::new(417, "expect"));
        }
        Ok(head)
    }

    /// Where the head ends. Refuses at once what can't become a head, such as a TLS greeting or lines that end with LF only.
    fn find_end(&mut self) -> Result<Option<usize>, Reject> {
        let mut last_four = self.before(self.scanned);
        let fresh = self.bytes.iter().enumerate().skip(self.scanned);
        for (index, byte) in fresh {
            let [_, second, third, previous] = last_four;
            let is_line_end = previous == b'\r' && *byte == b'\n';
            if (previous == b'\r' || *byte == b'\n') && !is_line_end {
                return Err(Reject::new(400, "bad line end"));
            }
            if byte.is_ascii_control() && !matches!(*byte, b'\r' | b'\n' | b'\t') {
                return Err(Reject::new(400, "control character"));
            }
            if index >= MAX_HEAD {
                return Err(Reject::new(431, "large head"));
            }
            last_four = [second, third, previous, *byte];
            if last_four == *b"\r\n\r\n" {
                return Ok(index.checked_add(1));
            }
        }
        self.scanned = self.bytes.len();
        Ok(None)
    }

    /// The four bytes before `index`, with zeros for those that don't exist.
    fn before(&self, index: usize) -> [u8; 4] {
        let byte = |back: usize| {
            let place = index.checked_sub(back);
            place
                .and_then(|place| self.bytes.get(place))
                .copied()
                .unwrap_or(0)
        };
        [byte(4), byte(3), byte(2), byte(1)]
    }

    /// Removes and returns the first `count` bytes.
    fn cut(&mut self, count: usize) -> Vec<u8> {
        self.scanned = 0;
        let rest = if count < self.bytes.len() {
            self.bytes.split_off(count)
        } else {
            Vec::new()
        };
        std::mem::replace(&mut self.bytes, rest)
    }
}
