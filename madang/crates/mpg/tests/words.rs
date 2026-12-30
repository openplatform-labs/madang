//! What needs no server.

use mpg::{from_base64, prove, to_base64};

#[test]
fn base64_of_rfc_4648() {
    for (bytes, text) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(to_base64(bytes.as_bytes()), text);
        assert_eq!(from_base64(text), Some(bytes.as_bytes().to_vec()));
    }
    for wrong in [
        "Z", "Zg", "Zg=", "Z===", "Zh==", "Zm9v=", "Z*==", "Zg==Zg==",
    ] {
        assert_eq!(from_base64(wrong), None, "{wrong}");
    }
}

/// The example of RFC 7677.
#[test]
fn a_known_login() {
    let first = "n=user,r=rOprNGfwEbeRWgbNEkqO";
    let challenge =
        "r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096";
    let proof = prove("pencil", first, "rOprNGfwEbeRWgbNEkqO", challenge).unwrap();
    assert_eq!(
        proof.message,
        "c=biws,r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,p=dHzbZapWIk4jUhN+Ute9ytag9zjfMHgsqmmiz7AndVQ="
    );
    assert_eq!(
        proof.answer,
        "v=6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4="
    );
}

#[test]
fn a_challenge_that_is_not_for_us() {
    let first = "n=,r=mine";
    for wrong in [
        "",
        "r=mine,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096",
        "r=other1,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096",
        "r=mine1,s=?,i=4096",
        "r=mine1,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=1",
        "r=mine1,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4000000000",
        "r=mine1,s=W22ZaJ0SNY7soEsUEjb6gQ==",
    ] {
        assert!(prove("pencil", first, "mine", wrong).is_err(), "{wrong}");
    }
}
