//! What people do on a form.

use mbase::{Json, Res};
use mui::testing::Browser;

pub fn record(id: i64, label: &str) -> Json {
    Json::obj(vec![
        ("id", Json::from(id.to_string())),
        ("label", Json::from(label)),
    ])
}

pub trait Hands {
    /// Puts something into an input and leaves it.
    fn fill(&mut self, field: &str, value: Json) -> Res<()>;
    fn write(&mut self, field: &str, text: &str) -> Res<()>;
    /// The same in a cell of a line.
    fn fill_cell(&mut self, row: usize, cell: &str, value: Json) -> Res<()>;
    fn write_cell(&mut self, row: usize, cell: &str, text: &str) -> Res<()>;
    /// Adds a line as the table does, with the cells that it was given for this.
    fn add_line(&mut self, id: &str, kind: &str) -> Res<()>;
    /// Sends the lines in another order, or without some of them.
    fn arrange(&mut self, rows: &[usize]) -> Res<()>;
    fn press_button(&mut self, button: &str) -> Res<()>;

    fn text(&self, path: &str) -> String;
    fn draft(&self, field: &str) -> String;
    fn error(&self, field: &str) -> String;
    fn cell(&self, row: usize, cell: &str) -> String;
    fn cell_error(&self, row: usize, cell: &str) -> String;
    fn rows(&self) -> Vec<String>;
    fn component_type(&self, id: &str) -> String;
}

impl Hands for Browser<'_> {
    fn fill(&mut self, field: &str, value: Json) -> Res<()> {
        self.put("main", &format!("/draft/{field}"), value);
        self.press("main", field, "onChange", &[])?;
        Ok(())
    }

    fn write(&mut self, field: &str, text: &str) -> Res<()> {
        self.fill(field, Json::from(text))
    }

    fn fill_cell(&mut self, row: usize, cell: &str, value: Json) -> Res<()> {
        let path = format!("/draft/line_ids/{row}");
        let id = self.text(&format!("{path}/id"));
        self.put("main", &format!("{path}/cells/{cell}"), value);
        let adds = [("row", id.as_str()), ("field", cell), ("op", "set")];
        self.press("main", "line_ids", "onChange", &adds)?;
        Ok(())
    }

    fn write_cell(&mut self, row: usize, cell: &str, text: &str) -> Res<()> {
        self.fill_cell(row, cell, Json::from(text))
    }

    fn add_line(&mut self, id: &str, kind: &str) -> Res<()> {
        let cells = if kind == "item" {
            let table = self.component("main", "line_ids");
            let cells = table.and_then(|table| table.get("newLine")).cloned();
            cells.unwrap_or(Json::Null)
        } else {
            Json::obj(vec![("name", Json::from(""))])
        };
        let mut rows = self
            .data("main", "/draft/line_ids")
            .as_arr()
            .unwrap()
            .to_vec();
        rows.push(Json::obj(vec![
            ("id", Json::from(id)),
            ("kind", Json::from(kind)),
            ("cells", cells),
        ]));
        self.put("main", "/draft/line_ids", Json::Arr(rows));
        let adds = [("row", id), ("field", ""), ("op", "add")];
        self.press("main", "line_ids", "onChange", &adds)?;
        Ok(())
    }

    fn arrange(&mut self, rows: &[usize]) -> Res<()> {
        let all = self.data("main", "/draft/line_ids");
        let all = all.as_arr().unwrap();
        let rows = rows.iter().map(|row| all[*row].clone()).collect();
        self.put("main", "/draft/line_ids", Json::Arr(rows));
        let adds = [("row", ""), ("field", ""), ("op", "move")];
        self.press("main", "line_ids", "onChange", &adds)?;
        Ok(())
    }

    fn press_button(&mut self, button: &str) -> Res<()> {
        self.press("main", button, "action", &[])?;
        Ok(())
    }

    fn text(&self, path: &str) -> String {
        self.data("main", path).as_str().unwrap_or("").to_string()
    }

    /// The words of a record, or the text of another input.
    fn draft(&self, field: &str) -> String {
        words(&self.data("main", &format!("/draft/{field}")))
    }

    fn error(&self, field: &str) -> String {
        self.text(&format!("/errors/{field}"))
    }

    fn cell(&self, row: usize, cell: &str) -> String {
        words(&self.data("main", &format!("/draft/line_ids/{row}/cells/{cell}")))
    }

    fn cell_error(&self, row: usize, cell: &str) -> String {
        self.text(&format!("/draft/line_ids/{row}/errors/{cell}"))
    }

    fn rows(&self) -> Vec<String> {
        let rows = self.data("main", "/draft/line_ids");
        let rows = rows.as_arr().unwrap_or(&[]).iter();
        rows.map(|row| row.str("id").unwrap().to_string()).collect()
    }

    fn component_type(&self, id: &str) -> String {
        let component = self.component("main", id);
        let kind = component.map(|component| component.str("component").unwrap());
        kind.unwrap_or("").to_string()
    }
}

fn words(value: &Json) -> String {
    if let Some(label) = value.get("label") {
        return label.as_str().unwrap_or("").to_string();
    }
    value.as_str().unwrap_or("").to_string()
}
