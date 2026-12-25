use mbase::text::{Needle, contains, trim, truncate};

#[test]
fn trim_drops_what_looks_empty() {
    assert_eq!(trim(" \t\u{3000}누리 상사\u{200b}\n"), "누리 상사");
    assert_eq!(trim("\u{3164}\u{feff} "), "");
    assert_eq!(trim(""), "");
}

#[test]
fn truncate_counts_characters() {
    assert_eq!(truncate("누리상사", 4), "누리상사");
    assert_eq!(truncate("누리상사", 3), "누리…");
    assert_eq!(truncate("누리상사", 1), "…");
    assert_eq!(truncate("누리상사", 0), "");
    assert_eq!(truncate("", 0), "");
}

#[test]
fn finds_syllables_consonants_and_mixes() {
    for wanted in [
        "ㄴㄹ",
        "누리",
        "누ㄹ",
        "ㄴ리",
        "ㅅㅅ",
        "ㄹㅅ",
        "상사",
        "ㄴㄹㅅㅅ",
        " 누리 ",
        "",
    ] {
        assert!(contains("(주)누리상사", wanted), "{wanted}");
    }
    for wanted in ["ㄹㄴ", "ㄴㅅ", "노리", "누리상사 1"] {
        assert!(!contains("(주)누리상사", wanted), "{wanted}");
    }
}

#[test]
fn a_consonant_covers_exactly_its_own_syllables() {
    assert!(contains("가", "ㄱ") && contains("깋", "ㄱ"));
    assert!(!contains("까", "ㄱ") && contains("까", "ㄲ"));
    assert!(contains("힣", "ㅎ") && contains("하", "ㅎ"));
    // Only the first consonant of a syllable counts.
    assert!(!contains("각", "ㄱㄱ"));
    // A vowel or a syllable without its last consonant stands for itself.
    assert!(!contains("가", "ㅏ") && !contains("강", "가"));
}

#[test]
fn consonants_joined_by_an_input_method_still_match() {
    assert!(contains("기술", "ㄳ"));
    assert!(contains("한국상사", "ㄳ"));
    assert!(contains("바삭", "ㅄ"));
    assert!(contains("ㄳ", "ㄱㅅ"));
}

#[test]
fn case_does_not_matter_and_consonants_only_stand_for_hangul() {
    assert!(contains("Nuri Trading", "nUrI t"));
    assert!(contains("ÉCOLE", "école"));
    assert!(contains("ㄴㄹ", "ㄴㄹ"));
    assert!(!contains("nuri", "ㄴㄹ"));
    assert!(!contains("", "a"));
}

#[test]
fn a_needle_serves_many_texts() {
    let needle = Needle::new("ㅅㅇ");
    let found: Vec<&str> = ["서울", "부산", "수원", "인천"]
        .into_iter()
        .filter(|city| needle.is_in(city))
        .collect();
    assert_eq!(found, ["서울", "수원"]);
    assert!(Needle::new(" \u{200b}").is_empty());
}

/// Most texts go a shorter way, which must not find anything else. The last character sends them the long way.
#[test]
fn plain_text_is_found_like_any_other() {
    let texts = [
        "",
        "A",
        "S2026-0017",
        "aAb aB\u{7f}",
        "Blue  box",
        "k",
        "(주)누리 상사 Box",
        "까까 각",
        "힣",
    ];
    let wanted = [
        "a",
        "ab",
        "AB",
        "s2026",
        "0017",
        "17 ",
        "e  B",
        "ㄱ",
        "ㄲㄱ",
        "ㅏ",
        "각",
        "ㄴㄹ ㅅ",
        "사 b",
        "ㅅ box",
        "ㅎ",
        "ㄳ",
        "ㅄ",
        "b\u{e9}",
        "\u{212a}",
    ];
    for text in texts {
        for wanted in wanted {
            let other = format!("{text}é");
            assert_eq!(
                contains(text, wanted),
                contains(&other, wanted),
                "{text} {wanted}"
            );
        }
    }
    assert!(contains("k", "\u{212a}"));
}
