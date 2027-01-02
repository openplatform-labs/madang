//! SCRAM-SHA-256 as in RFC 5802 and 7677, without channel binding, which takes TLS.

use crate::trouble::{Reply, Trouble, odd};
use mbase::crypto::{from_base64, to_base64};
use mbase::crypto::{hmac_sha256, pbkdf2_sha256, sha256};

pub(crate) const MECHANISM: &str = "SCRAM-SHA-256";
/// More rounds than this would only keep the program busy.
const MOST_ROUNDS: u32 = 1_000_000;
const LEAST_ROUNDS: u32 = 4096;

pub struct Proof {
    /// The last message of the client.
    pub message: String,
    /// What the server has to answer, which it can only if it knows the password too.
    pub answer: String,
}

/// `first` is the first message of the client without its head `n,,`, and `challenge` what the server said to it.
pub fn prove(password: &str, first: &str, nonce: &str, challenge: &str) -> Reply<Proof> {
    let mut parts = challenge.split(',');
    let mut part = |name: &str| parts.next().and_then(|part| part.strip_prefix(name));
    let both = part("r=").ok_or_else(|| odd("no nonce"))?;
    let salt = part("s=").and_then(from_base64);
    let salt = salt.ok_or_else(|| odd("no salt"))?;
    let rounds = part("i=").and_then(|text| text.parse::<u32>().ok());
    let rounds = rounds.ok_or_else(|| odd("no number of rounds"))?;
    if !both.starts_with(nonce) || both.len() <= nonce.len() {
        return Err(odd("the nonce of somebody else"));
    }
    if !(LEAST_ROUNDS..=MOST_ROUNDS).contains(&rounds) {
        return Err(odd("a number of rounds that is too low or too high"));
    }
    if !password.is_ascii() || password.is_empty() {
        return Err(Trouble::Lost("the password has to be ASCII".to_string()));
    }
    let salted = pbkdf2_sha256(password.as_bytes(), &salt, rounds, 32)?;
    let key = hmac_sha256(&salted, b"Client Key");
    let bare = format!("c=biws,r={both}");
    let all = format!("{first},{challenge},{bare}");
    let signature = hmac_sha256(&sha256(&key), all.as_bytes());
    let mixed = key.iter().zip(signature.iter());
    let mixed: Vec<u8> = mixed.map(|(one, other)| one ^ other).collect();
    let server = hmac_sha256(&salted, b"Server Key");
    Ok(Proof {
        message: format!("{bare},p={}", to_base64(&mixed)),
        answer: format!("v={}", to_base64(&hmac_sha256(&server, all.as_bytes()))),
    })
}
