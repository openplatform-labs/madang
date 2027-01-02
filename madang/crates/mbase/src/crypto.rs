mod base64;
mod hex;
mod hmac;
mod sha256;

use crate::error::Res;
use std::fs::File;
use std::hint;
use std::io::Read;

pub use base64::{from_base64, from_base64url, to_base64, to_base64url};
pub use hex::{from_hex, to_hex};
pub use hmac::{hmac_sha256, pbkdf2_sha256};
pub use sha256::{Sha256, sha256};

/// Takes the same time wherever the bytes differ. Only the lengths can leak.
pub fn same_bytes(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let difference = left
        .iter()
        .zip(right.iter())
        .fold(0u8, |seen, (one, other)| seen | (one ^ other));
    hint::black_box(difference) == 0
}

/// `count` bytes from the system's secure generator.
pub fn random_bytes(count: usize) -> Res<Vec<u8>> {
    let mut bytes = vec![0u8; count];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes)
}
