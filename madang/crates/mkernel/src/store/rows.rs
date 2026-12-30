use super::row::Row;
use mbase::{Error, Res};
use std::slice::Iter;
use std::sync::Arc;

/// So many ids share a page.
const PAGE: usize = 256;
/// The list of pages stays short enough, and an index has four bytes for an id.
const MOST_ID: i64 = 0xffff_fffe;

/// The rows of a table by their ids, which are given in turn and never again. A clone takes no time worth speaking of: it
/// shares the pages, and a page is copied when one of the two changes a row in it. So a snapshot can be written while
/// work goes on.
#[derive(Clone, Default)]
pub(crate) struct Rows {
    pages: Vec<Arc<Page>>,
    count: usize,
}

/// By the place in the page. It ends with the last row that there was.
type Page = Vec<Option<Row>>;

/// The page and the place in it, or `None` for an id that no record can have.
fn place(id: i64) -> Option<(usize, usize)> {
    let place = usize::try_from(number_of(id).ok()?).ok()?;
    Some((place.wrapping_div(PAGE), place.wrapping_rem(PAGE)))
}

/// The id as an index has it.
pub(super) fn number_of(id: i64) -> Res<u32> {
    let number = u32::try_from(id)
        .ok()
        .filter(|_| (1..=MOST_ID).contains(&id));
    number.ok_or_else(|| no_place(id))
}

fn no_place(id: i64) -> Error {
    Error::Storage(format!("#{id}은(는) 저장할 수 있는 번호가 아닙니다."))
}

impl Rows {
    /// Where the two are not the same.
    pub fn difference(&self, other: &Rows) -> Option<String> {
        if self.len() != other.len() {
            return Some(format!("{}개, {}개", self.len(), other.len()));
        }
        for ((id, row), (other_id, other_row)) in self.iter().zip(other.iter()) {
            let (mut left, mut right) = (Vec::new(), Vec::new());
            row.put(&mut left);
            other_row.put(&mut right);
            if id != other_id || left != right {
                return Some(id.to_string());
            }
        }
        None
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn get(&self, id: i64) -> Option<&Row> {
        let (page, place) = place(id)?;
        self.pages.get(page)?.get(place)?.as_ref()
    }

    pub fn has(&self, id: i64) -> bool {
        self.get(id).is_some()
    }

    pub fn insert(&mut self, id: i64, row: Row) -> Res<()> {
        let (page, place) = place(id).ok_or_else(|| no_place(id))?;
        if self.pages.len() <= page {
            self.pages
                .resize(page.saturating_add(1), Arc::new(Page::new()));
        }
        if let Some(page) = self.pages.get_mut(page) {
            let page = Arc::make_mut(page);
            if page.len() <= place {
                page.resize(place.saturating_add(1), None);
            }
            if let Some(cell) = page.get_mut(place)
                && cell.replace(row).is_none()
            {
                self.count = self.count.saturating_add(1);
            }
        }
        Ok(())
    }

    pub fn remove(&mut self, id: i64) -> Option<Row> {
        self.get(id)?;
        let (page, place) = place(id)?;
        let page = self.pages.get_mut(page)?;
        let old = Arc::make_mut(page).get_mut(place)?.take();
        if page.iter().all(|row| row.is_none()) {
            *page = Arc::new(Page::new());
        }
        self.count = self.count.saturating_sub(1);
        old
    }

    pub fn ids(&self) -> Vec<i64> {
        self.iter().map(|(id, _)| id).collect()
    }

    /// In the order of their ids.
    pub fn iter(&self) -> Walk<'_> {
        let none: &[Option<Row>] = &[];
        Walk {
            pages: self.pages.iter(),
            page: none.iter(),
            start: 0,
            next: 0,
        }
    }
}

pub(crate) struct Walk<'s> {
    pages: Iter<'s, Arc<Page>>,
    page: Iter<'s, Option<Row>>,
    /// The first id of the next page.
    start: i64,
    /// The id of the next row in this page.
    next: i64,
}

impl<'s> Iterator for Walk<'s> {
    type Item = (i64, &'s Row);

    fn next(&mut self) -> Option<(i64, &'s Row)> {
        loop {
            for row in self.page.by_ref() {
                let id = self.next;
                self.next = id.saturating_add(1);
                if let Some(row) = row {
                    return Some((id, row));
                }
            }
            self.page = self.pages.next()?.iter();
            self.next = self.start;
            self.start = self.start.saturating_add(i64::try_from(PAGE).unwrap_or(0));
        }
    }
}
