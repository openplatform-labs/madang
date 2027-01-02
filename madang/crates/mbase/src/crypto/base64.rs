const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn to_base64(bytes: &[u8]) -> String {
    let mut text = String::new();
    for part in bytes.chunks(3) {
        let mut group = 0_u32;
        for place in 0..3 {
            group = group << 8 | u32::from(part.get(place).copied().unwrap_or(0));
        }
        for (place, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            if place > part.len() {
                text.push('=');
                continue;
            }
            let number = usize::try_from(group.wrapping_shr(shift) & 63).unwrap_or(0);
            text.push(char::from(LETTERS.get(number).copied().unwrap_or(b'A')));
        }
    }
    text
}

/// `None` for anything that `to_base64` doesn't write.
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for part in text.as_bytes().chunks(4) {
        let filled = part.iter().take_while(|letter| **letter != b'=').count();
        if part.len() != 4 || filled < 2 {
            return None;
        }
        let mut group = 0_u32;
        for letter in part.iter().take(filled) {
            let number = LETTERS.iter().position(|known| known == letter)?;
            group = group << 6 | u32::try_from(number).ok()?;
        }
        for _ in filled..4 {
            group <<= 6;
        }
        let [_, first, second, third] = group.to_be_bytes();
        bytes.extend([first, second, third].iter().take(filled.wrapping_sub(1)));
    }
    (to_base64(&bytes) == text).then_some(bytes)
}

/// With the letters that may stand in an address, and nothing at the end. Browsers write keys and signatures like this.
pub fn to_base64url(bytes: &[u8]) -> String {
    to_base64(bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

/// `None` for anything that `to_base64url` doesn't write.
pub fn from_base64url(text: &str) -> Option<Vec<u8>> {
    let mut whole = text.replace('-', "+").replace('_', "/");
    while !whole.len().is_multiple_of(4) {
        whole.push('=');
    }
    let bytes = from_base64(&whole)?;
    (to_base64url(&bytes) == text).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_spellings_come_back_and_nothing_else_is_taken() {
        for length in 0..70_u8 {
            let bytes: Vec<u8> = (0..length).map(|it| it.wrapping_mul(251)).collect();
            assert_eq!(from_base64(&to_base64(&bytes)).unwrap(), bytes);
            assert_eq!(from_base64url(&to_base64url(&bytes)).unwrap(), bytes);
        }
        assert_eq!(to_base64url(&[251, 255, 254, 1]), "-__-AQ");
        for wrong in ["-__-AQ==", "+//+AQ", "-__-AR", "A", "A A", "가나"] {
            assert!(from_base64url(wrong).is_none(), "{wrong}");
        }
    }
}
