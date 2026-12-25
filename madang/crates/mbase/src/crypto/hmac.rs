use super::sha256::{Sha256, sha256};
use crate::error::{Error, Res};

const BLOCK: usize = 64;

/// The two hashes after they have taken the padded key. PBKDF2 starts from them in every round.
struct Keyed {
    inner: Sha256,
    outer: Sha256,
}

impl Keyed {
    fn new(key: &[u8]) -> Keyed {
        let mut block = if key.len() > BLOCK {
            sha256(key).to_vec()
        } else {
            key.to_vec()
        };
        block.resize(BLOCK, 0);
        let masked = |mask: u8| -> Sha256 {
            let mut hash = Sha256::new();
            hash.update(&block.iter().map(|byte| byte ^ mask).collect::<Vec<u8>>());
            hash
        };
        Keyed {
            inner: masked(0x36),
            outer: masked(0x5c),
        }
    }

    fn sign(&self, parts: &[&[u8]]) -> [u8; 32] {
        let mut inner = self.inner.clone();
        for part in parts {
            inner.update(part);
        }
        let mut outer = self.outer.clone();
        outer.update(&inner.finish());
        outer.finish()
    }
}

pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    Keyed::new(key).sign(&[message])
}

/// PBKDF2-HMAC-SHA256 (RFC 8018). `iterations` has to be at least 1.
pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32, length: usize) -> Res<Vec<u8>> {
    if iterations == 0 {
        return Err(Error::Bug(
            "PBKDF2 needs at least one iteration".to_string(),
        ));
    }
    let keyed = Keyed::new(password);
    let mut derived = Vec::with_capacity(length);
    let mut number: u32 = 0;
    while derived.len() < length {
        number = number.checked_add(1).ok_or(Error::Overflow)?;
        let mut round = keyed.sign(&[salt, &number.to_be_bytes()]);
        let mut block = round;
        for _ in 1..iterations {
            round = keyed.sign(&[&round]);
            for (mixed, byte) in block.iter_mut().zip(round.iter()) {
                *mixed ^= *byte;
            }
        }
        derived.extend_from_slice(&block);
    }
    derived.truncate(length);
    Ok(derived)
}
