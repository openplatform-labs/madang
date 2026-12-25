//! The few components of the basic catalog that our screens use.

use super::props::{Component, Props, components};
use super::ui::Id;
use super::value::{Text, Wire};
use super::word::{Align, Justify, TextVariant};
use mbase::Json;

components! {
    Column = "Column" (C children: Vec<Id> = "children") {
        align: Align = "align",
        justify: Justify = "justify",
    }
    Row = "Row" (C children: Vec<Id> = "children") {
        align: Align = "align",
        justify: Justify = "justify",
    }
    /// A line of plain text. It understands Markdown, so text of users never goes here.
    TextLine = "Text" (T text: Text = "text") {
        variant: TextVariant = "variant",
    }
    Tabs = "Tabs" (T tabs: Vec<TabItem> = "tabs") {}
}

#[derive(Debug, PartialEq)]
pub struct TabItem {
    pub title: Text,
    pub child: Id,
}

impl Wire for TabItem {
    fn json(&self) -> Json {
        Json::obj(vec![
            ("title", self.title.json()),
            ("child", self.child.json()),
        ])
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Divider;

impl Component for Divider {
    fn into_props(self) -> Props {
        Props::new("Divider")
    }
}
