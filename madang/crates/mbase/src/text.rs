/// The 19 initial consonants, in the order that the Hangul syllable block uses.
const INITIALS: [char; 19] = [
    'ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ',
    'ㅌ', 'ㅍ', 'ㅎ',
];
const FIRST_SYLLABLE: u32 = 0xAC00;
const LAST_SYLLABLE: u32 = 0xD7A3;
const SYLLABLES_PER_INITIAL: u32 = 588;

/// Also drops zero-width characters and the Hangul filler, which look empty but pass `str::trim`.
pub fn trim(text: &str) -> &str {
    text.trim_matches(|character: char| {
        character.is_whitespace()
            || matches!(
                character,
                '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{3164}' | '\u{FEFF}'
            )
    })
}

/// At most `max_chars` characters. Text that is cut ends in `…`, which counts as one.
pub fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut short: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    if max_chars > 0 {
        short.push('…');
    }
    short
}

/// Whether `text` contains `wanted`, as `Needle` defines it. To search many texts, build one `Needle`.
pub fn contains(text: &str, wanted: &str) -> bool {
    Needle::new(wanted).is_in(text)
}

/// Text to look for. Case and outer spaces don't matter, and a lone initial consonant stands for any syllable
/// that starts with it: `ㄴㄹ`, `누ㄹ` and `누리` all find `누리상사`. An empty needle is in every text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Needle(Vec<char>);

impl Needle {
    pub fn new(wanted: &str) -> Needle {
        Needle(fold(trim(wanted)))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn is_in(&self, text: &str) -> bool {
        if self.is_empty() {
            return true;
        }
        // Numbers, codes and Korean names need no folding, and a search looks at many of them.
        if text.chars().all(is_plain) {
            let mut rest = text.chars();
            loop {
                let mut part = rest.clone();
                let mut wanted = self.0.iter();
                if wanted.all(|want| part.next().is_some_and(|have| fits(*want, have))) {
                    return true;
                }
                if rest.next().is_none() {
                    return false;
                }
            }
        }
        fold(text).windows(self.0.len()).any(|part| {
            let mut pairs = part.iter().zip(self.0.iter());
            pairs.all(|(have, want)| fits(*want, *have))
        })
    }
}

/// Folding would only change the case of ASCII letters.
fn is_plain(character: char) -> bool {
    character.is_ascii() || is_syllable(character)
}

fn is_syllable(character: char) -> bool {
    (FIRST_SYLLABLE..=LAST_SYLLABLE).contains(&u32::from(character))
}

fn fits(want: char, have: char) -> bool {
    want == have.to_ascii_lowercase()
        || (matches!(want, 'ㄱ'..='ㅎ') && initial(have) == Some(want))
}

/// The initial consonant of a Hangul syllable.
fn initial(character: char) -> Option<char> {
    if !is_syllable(character) {
        return None;
    }
    let index = u32::from(character).wrapping_sub(FIRST_SYLLABLE) / SYLLABLES_PER_INITIAL;
    INITIALS.get(usize::try_from(index).ok()?).copied()
}

fn fold(text: &str) -> Vec<char> {
    let mut folded = Vec::new();
    for character in text.to_lowercase().chars() {
        match split_pair(character) {
            Some((first, second)) => folded.extend([first, second]),
            None => folded.push(character),
        }
    }
    folded
}

/// Some input methods join two typed consonants, so `ㄱㅅ` arrives as `ㄳ`.
fn split_pair(character: char) -> Option<(char, char)> {
    Some(match character {
        'ㄳ' => ('ㄱ', 'ㅅ'),
        'ㄵ' => ('ㄴ', 'ㅈ'),
        'ㄶ' => ('ㄴ', 'ㅎ'),
        'ㄺ' => ('ㄹ', 'ㄱ'),
        'ㄻ' => ('ㄹ', 'ㅁ'),
        'ㄼ' => ('ㄹ', 'ㅂ'),
        'ㄽ' => ('ㄹ', 'ㅅ'),
        'ㄾ' => ('ㄹ', 'ㅌ'),
        'ㄿ' => ('ㄹ', 'ㅍ'),
        'ㅀ' => ('ㄹ', 'ㅎ'),
        'ㅄ' => ('ㅂ', 'ㅅ'),
        _ => return None,
    })
}
