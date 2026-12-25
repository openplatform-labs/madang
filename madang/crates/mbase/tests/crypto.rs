use mbase::Error;
use mbase::crypto::{
    Sha256, from_hex, hmac_sha256, pbkdf2_sha256, random_bytes, same_bytes, sha256, to_hex,
};

/// FIPS 180-4 examples.
#[test]
fn sha256_published_vectors() {
    for (message, digest) in [
        (
            "",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        ),
        (
            "abc",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        (
            "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
        ),
    ] {
        assert_eq!(to_hex(&sha256(message.as_bytes())), digest, "{message}");
    }
    let million = vec![b'a'; 1_000_000];
    assert_eq!(
        to_hex(&sha256(&million)),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

/// The expected value is Python's hashlib over the digests of bytes 0, 1, 2.. of every length to 299.
#[test]
fn sha256_every_length_around_the_padding() {
    let mut all = Sha256::new();
    for length in 0..300u32 {
        let message: Vec<u8> = (0..length).map(|value| (value % 251) as u8).collect();
        let digest = sha256(&message);
        for split in [1, 55, 64, 65] {
            let mut pieces = Sha256::new();
            message.chunks(split).for_each(|piece| pieces.update(piece));
            assert_eq!(pieces.finish(), digest, "{length} by {split}");
        }
        all.update(&digest);
    }
    assert_eq!(
        to_hex(&all.finish()),
        "fa70b867db0a30acb7218d62945db0df52eb393808b30675ea9aac6b058a9a9d"
    );
}

/// RFC 4231, cases 1, 2, 3, 6 and 7.
#[test]
fn hmac_published_vectors() {
    let long_key = [0xaa; 131];
    let cases: [(&[u8], &[u8], &str); 5] = [
        (&[0x0b; 20], b"Hi There", "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"),
        (b"Jefe", b"what do ya want for nothing?", "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"),
        (&[0xaa; 20], &[0xdd; 50], "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe"),
        (
            &long_key,
            b"Test Using Larger Than Block-Size Key - Hash Key First",
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
        ),
        (
            &long_key,
            b"This is a test using a larger than block-size key and a larger than block-size data. The key needs to be hashed before being used by the HMAC algorithm.",
            "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2",
        ),
    ];
    for (key, message, code) in cases {
        assert_eq!(to_hex(&hmac_sha256(key, message)), code);
    }
}

/// RFC 7914, section 11.
#[test]
fn pbkdf2_published_vectors() {
    for (password, salt, iterations, key) in [
        (
            "passwd",
            "salt",
            1,
            "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783",
        ),
        (
            "Password",
            "NaCl",
            80_000,
            "4ddcd8f60b98be21830cee5ef22701f9641a4418d04c0414aeff08876b34ab56a1d425a1225833549adb841b51c9b3176a272bdebba1d078478f62b397f33c8d",
        ),
    ] {
        let derived = pbkdf2_sha256(password.as_bytes(), salt.as_bytes(), iterations, 64).unwrap();
        assert_eq!(to_hex(&derived), key);
        let short =
            pbkdf2_sha256(password.as_bytes(), salt.as_bytes(), iterations.min(1), 20).unwrap();
        assert_eq!(short.len(), 20);
    }
    assert!(matches!(
        pbkdf2_sha256(b"a", b"b", 0, 32),
        Err(Error::Bug(_))
    ));
}

#[test]
fn same_bytes_compares_all() {
    assert!(same_bytes(b"", b""));
    assert!(same_bytes(b"abc", b"abc"));
    assert!(!same_bytes(b"abc", b"abd"));
    assert!(!same_bytes(b"abc", b"bbc"));
    assert!(!same_bytes(b"abc", b"abcd"));
    // Two differences that would cancel out if they were added or xored together.
    assert!(!same_bytes(&[1, 1], &[2, 2]));
}

#[test]
fn hex_round_trip() {
    let bytes: Vec<u8> = (0..=255).collect();
    assert_eq!(from_hex(&to_hex(&bytes)), Ok(bytes));
    assert_eq!(from_hex("0aFf"), Ok(vec![10, 255]));
    for text in ["0", "0g", "+1", "0x", "가나"] {
        assert!(matches!(from_hex(text), Err(Error::Invalid(_))), "{text}");
    }
}

#[test]
fn random_bytes_differ() {
    let (one, other) = (random_bytes(32).unwrap(), random_bytes(32).unwrap());
    assert_eq!((one.len(), other.len()), (32, 32));
    assert_ne!(one, other);
    assert_eq!(random_bytes(0), Ok(vec![]));
}
