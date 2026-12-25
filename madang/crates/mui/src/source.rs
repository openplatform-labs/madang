//! Says where a picker looks for records, as a text that goes to the browser and back.

use mbase::{Error, Res};

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// A relation on a form: `sale.order/partner_id`, or `sale.order/line_ids/product_id` in its lines.
    Field {
        model: String,
        field: String,
        /// The relation of the line, if `field` is an x2many with lines.
        column: Option<String>,
    },
    /// A param of a dialog: `dialog:sale.cancel/reason_id`, or with the column of a table behind it.
    Dialog { name: String, param: String },
    /// A param of a report: `report:account.ledger/journal_id`.
    Report { key: String, param: String },
}

impl Source {
    pub fn text(&self) -> String {
        match self {
            Source::Field {
                model,
                field,
                column: None,
            } => format!("{model}/{field}"),
            Source::Field {
                model,
                field,
                column: Some(column),
            } => format!("{model}/{field}/{column}"),
            Source::Dialog { name, param } => format!("dialog:{name}/{param}"),
            Source::Report { key, param } => format!("report:{key}/{param}"),
        }
    }

    pub fn parse(text: &str) -> Res<Source> {
        let (kind, rest) = text.split_once(':').unwrap_or(("", text));
        let steps: Vec<&str> = rest.split('/').collect();
        let source = match (kind, steps.as_slice()) {
            ("", [model, field]) => Source::Field {
                model: model.to_string(),
                field: field.to_string(),
                column: None,
            },
            ("", [model, field, column]) => Source::Field {
                model: model.to_string(),
                field: field.to_string(),
                column: Some(column.to_string()),
            },
            ("dialog", [name, param @ ..]) if !param.is_empty() => Source::Dialog {
                name: name.to_string(),
                param: param.join("/"),
            },
            ("report", [key, param]) => Source::Report {
                key: key.to_string(),
                param: param.to_string(),
            },
            _ => return Err(Error::Invalid("검색할 곳을 알 수 없습니다.".to_string())),
        };
        Ok(source)
    }
}
