use mbase::{Dec, Json};
use std::marker::PhantomData;

/// Everything that can stand in a message.
pub trait Wire {
    fn json(&self) -> Json;

    /// Whether an optional property with this value is left out.
    fn is_blank(&self) -> bool {
        false
    }
}

impl Wire for Json {
    fn json(&self) -> Json {
        self.clone()
    }

    fn is_blank(&self) -> bool {
        self.is_null()
    }
}

impl Wire for String {
    fn json(&self) -> Json {
        Json::Str(self.clone())
    }

    fn is_blank(&self) -> bool {
        self.is_empty()
    }
}

impl Wire for bool {
    fn json(&self) -> Json {
        Json::Bool(*self)
    }

    fn is_blank(&self) -> bool {
        !*self
    }
}

impl Wire for usize {
    fn json(&self) -> Json {
        Json::Int(i64::try_from(*self).unwrap_or(i64::MAX))
    }

    fn is_blank(&self) -> bool {
        *self == 0
    }
}

/// A `Decimal`: a string without separators.
impl Wire for Dec {
    fn json(&self) -> Json {
        Json::from(*self)
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn json(&self) -> Json {
        Json::Arr(self.iter().map(|item| item.json()).collect())
    }

    fn is_blank(&self) -> bool {
        self.is_empty()
    }
}

impl<T: Wire> Wire for Option<T> {
    fn json(&self) -> Json {
        self.as_ref().map_or(Json::Null, |value| value.json())
    }

    fn is_blank(&self) -> bool {
        self.is_none()
    }
}

/// An object whose keys are data: the cells of a row by their columns.
#[derive(Debug, Clone, PartialEq)]
pub struct Named<T>(pub Vec<(String, T)>);

impl<T> Default for Named<T> {
    fn default() -> Named<T> {
        Named(Vec::new())
    }
}

impl<T: Wire> Wire for Named<T> {
    fn json(&self) -> Json {
        let fields = self.0.iter();
        Json::Obj(
            fields
                .map(|(name, value)| (name.clone(), value.json()))
                .collect(),
        )
    }

    fn is_blank(&self) -> bool {
        self.0.is_empty()
    }
}

/// A place in the data model of a surface that holds a `T`: `At::<Vec<TableRow>>::new("/rows")`. A component that takes
/// it shows whatever is there, now and after an update.
#[derive(Debug)]
pub struct At<T> {
    path: String,
    kind: PhantomData<T>,
}

impl<T> At<T> {
    pub fn new(path: &str) -> At<T> {
        At {
            path: path.to_string(),
            kind: PhantomData,
        }
    }

    pub fn path(&self) -> &str {
        self.path.as_str()
    }
}

impl<T> From<&At<T>> for At<T> {
    fn from(at: &At<T>) -> At<T> {
        at.clone()
    }
}

impl<T> Clone for At<T> {
    fn clone(&self) -> At<T> {
        At::new(&self.path)
    }
}

impl<T> Wire for At<T> {
    fn json(&self) -> Json {
        bound(&self.path)
    }
}

fn bound(path: &str) -> Json {
    Json::obj(vec![("@path", Json::from(path))])
}

/// Text in a component: words of the program, or the text at a path.
#[derive(Debug, Clone, PartialEq)]
pub enum Text {
    Fixed(String),
    Path(String),
}

/// For words of the program, such as a label. What users have typed goes into the data model.
impl From<&str> for Text {
    fn from(words: &str) -> Text {
        Text::Fixed(words.to_string())
    }
}

impl From<&At<String>> for Text {
    fn from(at: &At<String>) -> Text {
        Text::Path(at.path.clone())
    }
}

impl From<At<String>> for Text {
    fn from(at: At<String>) -> Text {
        Text::Path(at.path)
    }
}

impl Wire for Text {
    fn json(&self) -> Json {
        match self {
            Text::Fixed(words) => Json::from(words.as_str()),
            Text::Path(path) => bound(path),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Number {
    Fixed(usize),
    Path(String),
}

impl From<usize> for Number {
    fn from(number: usize) -> Number {
        Number::Fixed(number)
    }
}

impl From<&At<usize>> for Number {
    fn from(at: &At<usize>) -> Number {
        Number::Path(at.path.clone())
    }
}

impl From<At<usize>> for Number {
    fn from(at: At<usize>) -> Number {
        Number::Path(at.path)
    }
}

impl Wire for Number {
    fn json(&self) -> Json {
        match self {
            Number::Fixed(number) => number.json(),
            Number::Path(path) => bound(path),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Flag {
    Fixed(bool),
    Path(String),
}

impl From<bool> for Flag {
    fn from(flag: bool) -> Flag {
        Flag::Fixed(flag)
    }
}

impl From<&At<bool>> for Flag {
    fn from(at: &At<bool>) -> Flag {
        Flag::Path(at.path.clone())
    }
}

impl From<At<bool>> for Flag {
    fn from(at: At<bool>) -> Flag {
        Flag::Path(at.path)
    }
}

impl Wire for Flag {
    fn json(&self) -> Json {
        match self {
            Flag::Fixed(flag) => Json::Bool(*flag),
            Flag::Path(path) => bound(path),
        }
    }
}
