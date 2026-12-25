/// The decoded path and the raw query of an origin-form target such as `/a%20b?c=d`. `None` if it is not a clean one.
pub fn parse_target(target: &str) -> Option<(String, String)> {
    let is_clean = target
        .bytes()
        .all(|byte| byte.is_ascii_graphic() && byte != b'#' && byte != b'\\');
    if !is_clean || !target.starts_with('/') || target.starts_with("//") {
        return None;
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = decode_path(path)?;
    if path
        .split('/')
        .any(|part: &str| part == "." || part == "..")
    {
        return None;
    }
    Some((path, query.to_string()))
}

/// Refuses what could be read as something else later on: encoded separators, control characters, bad UTF-8.
fn decode_path(path: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let high = hex_digit(rest.next()?)?;
        let low = hex_digit(rest.next()?)?;
        let decoded = high.checked_mul(16)?.checked_add(low)?;
        if decoded == b'/' || decoded == b'\\' {
            return None;
        }
        bytes.push(decoded);
    }
    let text = String::from_utf8(bytes).ok()?;
    let has_control = text.chars().any(|character| character.is_control());
    (!has_control).then_some(text)
}

fn hex_digit(byte: u8) -> Option<u8> {
    let digit = char::from(byte).to_digit(16)?;
    u8::try_from(digit).ok()
}
