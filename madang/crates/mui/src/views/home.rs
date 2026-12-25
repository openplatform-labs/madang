use super::inside::owned;
use crate::a2ui::Tone;
use mbase::{Dec, Res};
use mkernel::Tx;

/// Work that waits, on the home screen: the first few records of a list, each with its next action.
#[derive(Debug, Clone, PartialEq)]
pub struct Queue {
    pub id: String,
    pub title: String,
    /// The key of a list. Who doesn't see the list doesn't see the queue.
    pub list: String,
    /// The facets of the list that choose the records.
    pub facets: Vec<String>,
    /// As in `Query::order`. The order of the list if it is empty.
    pub sort: String,
    pub second: String,
    /// A many2one to the user whose work it is. Somebody else's name stands behind the second line.
    pub owner: String,
    pub amount: String,
    /// A date, shown as time left or overdue.
    pub due: String,
    /// The first that can run now is the button.
    pub actions: Vec<String>,
    pub limit: usize,
    /// What it says when nothing waits.
    pub empty: String,
    /// Whose work it is. Many more see the list. Everybody who does if it is empty.
    pub groups: Vec<String>,
    /// Stands before the others.
    pub is_first: bool,
}

/// A figure on the home screen.
#[derive(Debug, Clone)]
pub struct Stat {
    pub id: String,
    pub label: String,
    pub source: StatSource,
    /// The stage that it stands with. A figure of a list stands with the list if it is empty.
    pub stage: String,
    pub groups: Vec<String>,
    /// Whether it stands before those of all stages.
    pub is_first: bool,
}

#[derive(Debug, Clone)]
pub enum StatSource {
    /// Counts the matches of a list, or adds up a field: one figure for each currency.
    List {
        list: String,
        facets: Vec<String>,
        sum: Option<String>,
    },
    Computed(StatFn),
}

/// `Ok(None)` hides the figure from this user.
pub type StatFn = fn(&mut Tx) -> Res<Option<StatValue>>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StatValue {
    /// Amounts of different currencies stand side by side.
    pub amounts: Vec<Amount>,
    /// Used if there are no amounts.
    pub text: String,
    pub note: String,
    pub tone: Tone,
    /// At least two values make a small line.
    pub trend: Vec<Dec>,
    /// Where a press leads, such as `report/account.receivable`.
    pub location: String,
}

/// An amount with the id of its currency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amount {
    pub value: Dec,
    pub currency: i64,
}

impl Queue {
    pub fn new(id: &str, title: &str, list: &str) -> Queue {
        Queue {
            id: id.to_string(),
            title: title.to_string(),
            list: list.to_string(),
            facets: Vec::new(),
            sort: String::new(),
            second: String::new(),
            owner: String::new(),
            amount: String::new(),
            due: String::new(),
            actions: Vec::new(),
            limit: 5,
            empty: "지금 할 일이 없습니다.".to_string(),
            groups: Vec::new(),
            is_first: false,
        }
    }

    pub fn facets(mut self, facets: &[&str]) -> Queue {
        self.facets = owned(facets);
        self
    }

    pub fn sort(mut self, order: &str) -> Queue {
        self.sort = order.to_string();
        self
    }

    /// The second line.
    pub fn second(mut self, path: &str) -> Queue {
        self.second = path.to_string();
        self
    }

    /// For those who see the work of others too: names who has it, if it isn't they themselves.
    pub fn owner(mut self, path: &str) -> Queue {
        self.owner = path.to_string();
        self
    }

    pub fn amount(mut self, path: &str) -> Queue {
        self.amount = path.to_string();
        self
    }

    pub fn due(mut self, path: &str) -> Queue {
        self.due = path.to_string();
        self
    }

    /// The next thing to do. Several calls: the first that can run on the record.
    pub fn action(mut self, action: &str) -> Queue {
        self.actions.push(action.to_string());
        self
    }

    pub fn empty(mut self, text: &str) -> Queue {
        self.empty = text.to_string();
        self
    }

    pub fn groups(mut self, groups: &[&str]) -> Queue {
        self.groups = owned(groups);
        self
    }

    /// For a decision that others wait for.
    pub fn first(mut self) -> Queue {
        self.is_first = true;
        self
    }
}

impl Stat {
    pub fn count(id: &str, label: &str, list: &str) -> Stat {
        Stat::new(
            id,
            label,
            StatSource::List {
                list: list.to_string(),
                facets: Vec::new(),
                sum: None,
            },
        )
    }

    pub fn sum(id: &str, label: &str, list: &str, field: &str) -> Stat {
        Stat::new(
            id,
            label,
            StatSource::List {
                list: list.to_string(),
                facets: Vec::new(),
                sum: Some(field.to_string()),
            },
        )
    }

    pub fn computed(id: &str, label: &str, compute: StatFn) -> Stat {
        Stat::new(id, label, StatSource::Computed(compute))
    }

    fn new(id: &str, label: &str, source: StatSource) -> Stat {
        Stat {
            id: id.to_string(),
            label: label.to_string(),
            source,
            stage: String::new(),
            groups: Vec::new(),
            is_first: false,
        }
    }

    /// The facets of the list that choose the records.
    pub fn facets(mut self, chosen: &[&str]) -> Stat {
        if let StatSource::List { facets, .. } = &mut self.source {
            *facets = owned(chosen);
        }
        self
    }

    pub fn stage(mut self, stage: &str) -> Stat {
        self.stage = stage.to_string();
        self
    }

    pub fn groups(mut self, groups: &[&str]) -> Stat {
        self.groups = owned(groups);
        self
    }

    /// For what has to be done before the other figures can say anything.
    pub fn first(mut self) -> Stat {
        self.is_first = true;
        self
    }
}
