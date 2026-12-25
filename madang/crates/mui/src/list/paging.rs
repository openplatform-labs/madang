//! Which records are on the page, and in which order.

use crate::place::ListQuery;
use crate::views::ListView;
use mbase::Res;
use mkernel::{Domain, Query, Tx};

#[derive(Debug, Clone, PartialEq)]
pub struct PageOfIds {
    pub ids: Vec<i64>,
    /// Smaller than asked for if there are fewer matches by now.
    pub offset: usize,
    pub total: usize,
}

/// The page that `query.offset` is on, in the chosen order. `chosen` has checked the query.
pub fn page(tx: &mut Tx, view: &ListView, query: &ListQuery, matches: &Domain) -> Res<PageOfIds> {
    let order = order(tx, view, &query.sort)?;
    let total = tx.count(&view.model, matches.clone())?;
    let size = view.page_size.max(1);
    let last = total.saturating_sub(1);
    let offset = page_start(query.offset.min(last), size);
    let page = Query::new(matches.clone()).order(&order);
    Ok(PageOfIds {
        ids: tx.page(&view.model, &page.page(offset, size))?,
        offset,
        total,
    })
}

fn page_start(offset: usize, size: usize) -> usize {
    let page = offset.checked_div(size).unwrap_or(0);
    page.saturating_mul(size)
}

/// The chosen column, and then the order of the list, so that equal rows keep their places from page to page.
pub fn order(tx: &mut Tx, view: &ListView, first: &str) -> Res<String> {
    let usual = if view.sort.is_empty() {
        tx.registry().model(&view.model)?.order()
    } else {
        view.sort.as_str()
    };
    visible_order(tx, &view.model, &format!("{first},{usual}"))
}

/// Without the parts that the user can't see, which the kernel refuses to sort by, and each path once.
pub fn visible_order(tx: &mut Tx, model: &str, order: &str) -> Res<String> {
    let mut paths: Vec<&str> = Vec::new();
    let mut parts: Vec<&str> = Vec::new();
    for part in order.split(',') {
        let part = part.trim();
        let path = path_of(part);
        if !path.is_empty() && !paths.contains(&path) && tx.may_see(model, path)? {
            paths.push(path);
            parts.push(part);
        }
    }
    Ok(parts.join(", "))
}

/// `date` of `date desc, name`.
pub fn path_of(order: &str) -> &str {
    words_of(order).0
}

/// Whether the order starts with the highest values of its first path.
pub fn is_descending(order: &str) -> bool {
    words_of(order).1 == "desc"
}

fn words_of(order: &str) -> (&str, &str) {
    let first = order.split(',').next().unwrap_or("");
    let mut words = first.split_whitespace();
    (words.next().unwrap_or(""), words.next().unwrap_or(""))
}
