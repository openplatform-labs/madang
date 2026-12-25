use crate::error::{Error, Res};

/// Lowercase, two digits a byte.
pub fn to_hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        text.push(digit(byte >> 4));
        text.push(digit(byte & 15));
    }
    text
}

pub fn from_hex(text: &str) -> Res<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 2);
    let mut characters = text.chars();
    while let Some(high) = characters.next() {
        let low = characters.next().ok_or_else(bad_hex)?;
        bytes.push(value(high)? << 4 | value(low)?);
    }
    Ok(bytes)
}

fn digit(value: u8) -> char {
    char::from_digit(u32::from(value), 16).unwrap_or('0')
}

fn value(character: char) -> Res<u8> {
    character
        .to_digit(16)
        .and_then(|digit| u8::try_from(digit).ok())
        .ok_or_else(bad_hex)
}

fn bad_hex() -> Error {
    Error::Invalid("16진수 형식이 올바르지 않습니다.".to_string())
}
