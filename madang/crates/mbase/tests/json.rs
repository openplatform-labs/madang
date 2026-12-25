use mbase::json::{MAX_BYTES, MAX_DEPTH};
use mbase::{Date, DateTime, Dec, Error, Json};

#[cfg(test)]
fn parse(text: &str) -> Json {
    Json::parse(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn refused(text: &str) -> bool {
    matches!(Json::parse(text), Err(Error::Invalid(_)))
}

#[test]
fn reads_and_writes_every_kind_in_order() {
    let text = r#"{"b":[1,-2,3.50,1e3,{}],"a":null,"가":"나\n\"\\/","t":true,"f":false,"e":[]}"#;
    assert_eq!(parse(text).to_string(), text);
    assert_eq!(
        parse(" [ 1 ,\t{ \"a\" : [ ] } \r\n] ").to_string(),
        r#"[1,{"a":[]}]"#
    );
    assert_eq!(parse("\"\"").to_string(), "\"\"");
}

#[test]
fn integers_that_fit_are_int_and_the_rest_keep_their_text() {
    assert_eq!(parse("9223372036854775807"), Json::Int(i64::MAX));
    assert_eq!(parse("-9223372036854775808"), Json::Int(i64::MIN));
    assert_eq!(parse("-0"), Json::Int(0));
    for text in ["9223372036854775808", "0.10", "1E5", "-1.5e-7", "2e+3"] {
        assert_eq!(parse(text), Json::Num(text.to_string()));
        assert_eq!(parse(text).to_string(), text);
    }
}

#[test]
fn refuses_what_is_not_json() {
    for text in [
        "",
        " ",
        "{",
        "[",
        "[1",
        "[1,",
        "[1,]",
        "[,1]",
        "{\"a\"}",
        "{\"a\":}",
        "{\"a\":1,}",
        "{a:1}",
        "{1:1}",
        "[1 2]",
        "1 2",
        "nul",
        "True",
        "nullx",
        "'a'",
        "\"",
        "\"a",
        "\"\\\"",
        "\"\\x\"",
        "\"\\u12\"",
        "\"\\u12G4\"",
        "\"\\u+123\"",
        "\"a\nb\"",
        "\"\\ud800\"",
        "\"\\ud800x\"",
        "\"\\ud800\\u0041\"",
        "\"\\udc00\"",
        "01",
        "-",
        "+1",
        "1.",
        ".5",
        "1e",
        "1e+",
        "--1",
        "0x1",
        "NaN",
        "Infinity",
        "\u{feff}1",
        "\u{a0}1",
        "[1]]",
        "/**/1",
        "\"\\u가나\"",
    ] {
        assert!(refused(text), "{text}");
    }
}

#[test]
fn repeated_keys_are_refused_even_when_escaped() {
    assert!(refused(r#"{"a":1,"b":2,"a":3}"#));
    assert!(refused(r#"{"a":1,"\u0061":2}"#));
    assert!(!refused(r#"{"a":{"a":1},"A":2}"#));
}

#[test]
fn escapes() {
    assert_eq!(
        parse(r#""\u0041\u00e9\uac00\ud83d\ude00\b\f\n\r\t\/""#),
        Json::from("Aé가😀\u{8}\u{c}\n\r\t/")
    );
    assert_eq!(
        Json::from("\u{0}\u{1f}\u{7f}\"\\\n가😀").to_string(),
        "\"\\u0000\\u001f\u{7f}\\\"\\\\\\n가😀\""
    );
    let every: String = (0..=0x250).filter_map(char::from_u32).collect();
    assert_eq!(
        parse(&Json::from(every.as_str()).to_string()).as_str(),
        Some(every.as_str())
    );
}

#[test]
fn depth_and_size_are_limited() {
    let nested = |depth: usize| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
    assert_eq!(parse(&nested(MAX_DEPTH)).to_string(), nested(MAX_DEPTH));
    assert!(refused(&nested(MAX_DEPTH + 1)));
    assert!(refused(&"[".repeat(1_000_000)));
    assert!(refused(&"{\"a\":".repeat(100_000)));
    assert!(!refused(&" ".repeat(MAX_BYTES - 1).replacen("", "1", 1)));
    assert!(refused(&" ".repeat(MAX_BYTES).replacen("", "1", 1)));
}

#[test]
fn writing_is_not_limited_by_depth() {
    let mut value = Json::Int(1);
    for _ in 0..1000 {
        value = Json::obj(vec![("a", Json::Arr(vec![value, Json::Null]))]);
    }
    let text = value.to_string();
    assert!(text.starts_with("{\"a\":[{\"a\":["));
    assert!(text.ends_with(",null]},null]}"));
}

#[test]
fn a_num_that_is_not_a_number_is_written_as_a_string() {
    assert_eq!(
        Json::Num("1,\"x\":2".to_string()).to_string(),
        r#""1,\"x\":2""#
    );
    assert_eq!(Json::Num("1.".to_string()).to_string(), "\"1.\"");
    assert_eq!(Json::Num(String::new()).to_string(), "\"\"");
}

#[test]
fn accessors() {
    let value = parse(
        r#"{"name":"누리","n":3,"on":true,"list":[{"qty":"1.50"},2],"price":12.5,"a/b":{"~":1},"none":null}"#,
    );
    assert_eq!(value.str("name"), Ok("누리"));
    assert_eq!(value.int("n"), Ok(3));
    assert_eq!(value.bool("on"), Ok(true));
    assert_eq!(value.arr("list").unwrap().len(), 2);
    assert_eq!(value.dec("price").unwrap().to_string(), "12.5");
    assert_eq!(value.dec("n").unwrap(), Dec::from(3));
    assert!(value.get("none").unwrap().is_null());
    assert_eq!(value.get("missing"), None);
    for error in [
        value.str("n").unwrap_err(),
        value.str("missing").unwrap_err(),
        value.dec("name").unwrap_err(),
    ] {
        assert!(matches!(error, Error::Invalid(_)));
    }
    assert!(Json::Int(1).str("name").is_err());

    assert_eq!(
        value.path("/list/0/qty").and_then(|qty| qty.as_dec()),
        Some(Dec::parse("1.5").unwrap())
    );
    assert_eq!(value.path("/a~1b/~0"), Some(&Json::Int(1)));
    assert_eq!(value.path(""), Some(&value));
    for pointer in [
        "list",
        "/list/2",
        "/list/00",
        "/list/-",
        "/list/+1",
        "/list/",
        "/name/0",
        "/list/99999999999999999999",
    ] {
        assert_eq!(value.path(pointer), None, "{pointer}");
    }
}

#[test]
fn values_convert() {
    let date = Date::from_ymd(2026, 12, 24).unwrap();
    let value = Json::obj(vec![
        ("price", Dec::parse("1200.50").unwrap().into()),
        ("date", date.into()),
        ("at", DateTime::EPOCH.into()),
        (
            "tags",
            vec![
                Json::from("a"),
                Json::from(1),
                Json::from(true),
                String::from("b").into(),
            ]
            .into(),
        ),
    ]);
    assert_eq!(
        value.to_string(),
        r#"{"price":"1200.5","date":"2026-12-24","at":"1970-01-01T00:00:00Z","tags":["a",1,true,"b"]}"#
    );
}

/// Damaged input has to give a value or an error, never a panic, and what is accepted has to read back the same.
#[test]
fn damaged_text_never_panics() {
    let source: Vec<char> = r#"{"a":[1,-2.5e3,"\u00e9\ud83d\ude00가\n",true,null],"b":{"c":[]}}"#
        .chars()
        .collect();
    let extra = [
        '"', '\\', '{', '}', '[', ']', ',', ':', '0', '-', 'e', '.', 'u', ' ', '\n', '가', '\u{0}',
    ];
    let mut accepted = 0;
    for start in 0..source.len() {
        for other in extra {
            let mut replaced = source.clone();
            replaced[start] = other;
            let mut inserted = source.clone();
            inserted.insert(start, other);
            let mut cut = source.clone();
            cut.truncate(start);
            cut.push(other);
            for text in [replaced, inserted, cut] {
                let text: String = text.into_iter().collect();
                if let Ok(value) = Json::parse(&text) {
                    assert_eq!(parse(&value.to_string()), value, "{text}");
                    accepted += 1;
                }
            }
        }
    }
    assert!(accepted > 100, "{accepted}");
}
