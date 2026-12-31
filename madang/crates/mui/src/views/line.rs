use super::inside::{Cursor, HasId, owned};
use crate::a2ui::Width;
use mkernel::Domain;

/// The table of a one2many or many2many on a form.
#[derive(Debug, Clone, PartialEq)]
pub struct Lines {
    /// The x2many field. It is also the name of this part for `after`.
    pub field: String,
    pub title: String,
    pub columns: Vec<LineField>,
    pub sections: Option<SectionLines>,
    /// An integer field that keeps the order. Without it, lines can't be moved.
    pub sequence: String,
    /// Shows the lines and never edits them.
    pub is_readonly: bool,
    /// See `Lines::sort`.
    pub sort: String,
    pub can_add: bool,
    pub can_remove: bool,
    /// Lines that can't be deleted, such as those with delivered goods. A condition on the line.
    pub fixed_when: Domain,
    /// A condition on the document. The table shows only while it holds.
    pub when: Domain,
    pub groups: Vec<String>,
    /// Conditions on the document, which may use `any` and `none`. The table stays off the paper while one of them holds.
    pub internal_when: Vec<Domain>,
    pub empty: String,
    pub(super) cursor: Cursor,
    pub(super) problems: Vec<String>,
}

/// Lines that hold no item but a heading or a remark.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionLines {
    /// A choice field in which `section` and `note` mean what they say. Any other value is an item.
    pub kind: String,
    /// The text field that is the heading.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LineField {
    pub path: String,
    pub label: String,
    pub width: Width,
    pub is_readonly: bool,
    /// Zero says nothing here, such as a quantity that has arrived, and leaves the cell empty unless it is an input.
    pub hides_zero: bool,
    /// A condition on the line.
    pub readonly_when: Domain,
    /// A condition on the document. The column shows only while it holds.
    pub when: Domain,
    /// The same for a page to read, on top of `when`.
    pub when_read: Domain,
    pub groups: Vec<String>,
    /// The same for the column.
    pub internal_when: Vec<Domain>,
    /// On a page to read, the name leads to its record.
    pub is_linked: bool,
}

impl Lines {
    pub fn new(field: &str, title: &str) -> Lines {
        Lines {
            field: field.to_string(),
            title: title.to_string(),
            columns: Vec::new(),
            sections: None,
            sequence: String::new(),
            is_readonly: false,
            sort: String::new(),
            can_add: true,
            can_remove: true,
            fixed_when: Domain::Nothing,
            when: Domain::All,
            groups: Vec::new(),
            internal_when: Vec::new(),
            empty: String::new(),
            cursor: Cursor::default(),
            problems: Vec::new(),
        }
    }

    pub fn after(mut self, path: &str) -> Lines {
        self.problems.extend(self.cursor.go(path));
        self
    }

    pub fn column(mut self, column: LineField) -> Lines {
        self.cursor.insert(&mut self.columns, column);
        self
    }

    /// Columns with no options of their own.
    pub fn columns(mut self, paths: &[&str]) -> Lines {
        for path in paths {
            self = self.column(LineField::new(path));
        }
        self
    }

    /// `kind` is a choice field with the options `section` and `note`, `text` is the field with their words.
    pub fn sections(mut self, kind: &str, text: &str) -> Lines {
        self.sections = Some(SectionLines {
            kind: kind.to_string(),
            text: text.to_string(),
        });
        self
    }

    pub fn sequence(mut self, field: &str) -> Lines {
        self.sequence = field.to_string();
        self
    }

    pub fn readonly(mut self) -> Lines {
        self.is_readonly = true;
        self
    }

    /// The order of the lines on a page to read, as in `Query::order`, if it isn't that of their model.
    pub fn sort(mut self, order: &str) -> Lines {
        self.sort = order.to_string();
        self
    }

    pub fn no_add(mut self) -> Lines {
        self.can_add = false;
        self
    }

    pub fn no_remove(mut self) -> Lines {
        self.can_remove = false;
        self
    }

    pub fn fixed_when(mut self, condition: Domain) -> Lines {
        self.fixed_when = condition;
        self
    }

    pub fn when(mut self, condition: Domain) -> Lines {
        self.when = condition;
        self
    }

    pub fn groups(mut self, groups: &[&str]) -> Lines {
        self.groups = owned(groups);
        self
    }

    /// Stays off the paper, which often goes to a customer or a supplier.
    pub fn internal(self) -> Lines {
        self.internal_when(Domain::All)
    }

    pub fn internal_when(mut self, condition: Domain) -> Lines {
        self.internal_when.push(condition);
        self
    }

    pub fn empty(mut self, text: &str) -> Lines {
        self.empty = text.to_string();
        self
    }
}

impl LineField {
    pub fn new(path: &str) -> LineField {
        LineField {
            path: path.to_string(),
            label: String::new(),
            width: Width::Normal,
            is_readonly: false,
            hides_zero: false,
            readonly_when: Domain::Nothing,
            when: Domain::All,
            when_read: Domain::All,
            groups: Vec::new(),
            internal_when: Vec::new(),
            is_linked: false,
        }
    }

    /// Stays off the paper, which often goes to a customer or a supplier.
    pub fn internal(self) -> LineField {
        self.internal_when(Domain::All)
    }

    pub fn internal_when(mut self, condition: Domain) -> LineField {
        self.internal_when.push(condition);
        self
    }

    /// On a page to read, the name leads to its record, and a text leads to the line itself. For what one wants to look
    /// into from here.
    pub fn linked(mut self) -> LineField {
        self.is_linked = true;
        self
    }

    pub fn label(mut self, label: &str) -> LineField {
        self.label = label.to_string();
        self
    }

    pub fn wide(mut self) -> LineField {
        self.width = Width::Wide;
        self
    }

    pub fn narrow(mut self) -> LineField {
        self.width = Width::Narrow;
        self
    }

    pub fn readonly(mut self) -> LineField {
        self.is_readonly = true;
        self
    }

    pub fn hide_zero(mut self) -> LineField {
        self.hides_zero = true;
        self
    }

    pub fn readonly_when(mut self, condition: Domain) -> LineField {
        self.readonly_when = condition;
        self
    }

    pub fn when(mut self, condition: Domain) -> LineField {
        self.when = condition;
        self
    }

    /// For a column to fill in that says nothing afterwards unless this holds, such as the currency of every line.
    pub fn when_read(mut self, condition: Domain) -> LineField {
        self.when_read = condition;
        self
    }

    pub fn groups(mut self, groups: &[&str]) -> LineField {
        self.groups = owned(groups);
        self
    }
}

impl HasId for LineField {
    fn id(&self) -> &str {
        self.path.as_str()
    }
}
