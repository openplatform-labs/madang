//! Where a later module puts its part into a view of an earlier one.

/// Things in their order on the screen, each with a name.
pub trait HasId {
    fn id(&self) -> &str;
}

/// The place that `after` has chosen. What is added goes there, or to the end if nothing was chosen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cursor {
    after: Option<String>,
    is_used: bool,
}

impl Cursor {
    /// Also returns the problem if the last place was never found.
    pub fn go(&mut self, name: &str) -> Option<String> {
        let problem = self.unused();
        *self = Cursor {
            after: Some(name.to_string()),
            is_used: false,
        };
        problem
    }

    pub fn unused(&self) -> Option<String> {
        self.after
            .as_ref()
            .filter(|_| !self.is_used)
            .map(|name| format!("after(\"{name}\")의 자리가 없습니다."))
    }

    /// Puts the item behind the chosen place, or at the end if this list doesn't have it.
    pub fn insert<T: HasId>(&mut self, items: &mut Vec<T>, item: T) {
        let place = self
            .after
            .as_ref()
            .and_then(|name| items.iter().position(|it| it.id() == name.as_str()));
        match place {
            Some(place) => {
                self.after = Some(item.id().to_string());
                self.is_used = true;
                items.insert(place.saturating_add(1), item);
            }
            None => items.push(item),
        }
    }
}

pub fn owned(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| text.to_string()).collect()
}
