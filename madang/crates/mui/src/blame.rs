//! What an error is about. The kernel and the modules name fields by their labels, and a screen marks the input with that
//! label.

/// The fields that an error names.
#[derive(Debug, PartialEq)]
pub enum Blame<'t> {
    /// These have to have a value.
    Missing(Vec<&'t str>),
    /// The one that the sentence starts with.
    Wrong(&'t str),
    Nobody,
}

pub fn of(text: &str) -> Blame<'_> {
    if let Some((_, names)) = text.split_once("필요한 값이 없습니다: ") {
        return Blame::Missing(names.split(", ").collect());
    }
    let label = text
        .strip_prefix('\'')
        .and_then(|rest| rest.split_once('\''));
    label.map_or(Blame::Nobody, |(label, _)| Blame::Wrong(label))
}

/// Whether an error asks for a value that isn't there: "'상품'을 고르십시오."
pub fn asks_for_value(text: &str) -> bool {
    let rest = text.strip_prefix('\'').and_then(|it| it.split_once('\''));
    let words: Vec<&str> = rest.map_or("", |(_, rest)| rest).split(' ').collect();
    matches!(
        words.as_slice(),
        [_, "고르십시오." | "입력하십시오." | "적으십시오."]
    )
}

/// What to say at an empty input.
pub fn lacks(label: &str) -> String {
    format!("'{label}'을(를) 입력하십시오.")
}

/// A label that two inputs share says too little, and a mark at the wrong place is worse than none.
pub fn only_one<T>(mut places: Vec<T>) -> Vec<T> {
    if places.len() > 1 {
        places.clear();
    }
    places
}
