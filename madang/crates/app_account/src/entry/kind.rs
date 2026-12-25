use super::MODEL;
use mbase::{Error, Res};
use mkernel::Tx;

/// The field `kind` of an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Entry,
    SaleInvoice,
    SaleRefund,
    PurchaseBill,
    PurchaseRefund,
}

const ALL: [Kind; 5] = [
    Kind::Entry,
    Kind::SaleInvoice,
    Kind::SaleRefund,
    Kind::PurchaseBill,
    Kind::PurchaseRefund,
];

pub(super) const OPTIONS: [(&str, &str); 5] = [
    ("entry", "일반 전표"),
    ("sale_invoice", "매출 송장"),
    ("sale_refund", "매출 환불"),
    ("purchase_bill", "매입 청구서"),
    ("purchase_refund", "매입 환불"),
];

pub(crate) const SALE: [&str; 2] = ["sale_invoice", "sale_refund"];
pub(crate) const PURCHASE: [&str; 2] = ["purchase_bill", "purchase_refund"];
/// Those that have items.
pub(crate) const DOCUMENTS: [&str; 4] = [
    "sale_invoice",
    "sale_refund",
    "purchase_bill",
    "purchase_refund",
];

impl Kind {
    pub fn code(&self) -> &'static str {
        match self {
            Kind::Entry => "entry",
            Kind::SaleInvoice => "sale_invoice",
            Kind::SaleRefund => "sale_refund",
            Kind::PurchaseBill => "purchase_bill",
            Kind::PurchaseRefund => "purchase_refund",
        }
    }

    pub fn from_code(code: &str) -> Option<Kind> {
        ALL.iter().copied().find(|kind| kind.code() == code)
    }

    /// That of a record.
    pub fn of(tx: &mut Tx, id: i64) -> Res<Kind> {
        let code = tx.text(MODEL, id, "kind")?;
        Kind::from_code(&code).ok_or_else(|| Error::Bug(format!("{MODEL} has no kind {code:?}")))
    }

    pub fn label(&self) -> &'static str {
        let found = OPTIONS.iter().find(|(code, _)| *code == self.code());
        found.map_or("", |(_, label)| *label)
    }

    /// Whether it is an invoice, a bill or a refund, which have items.
    pub fn is_document(&self) -> bool {
        *self != Kind::Entry
    }

    pub fn is_sale(&self) -> bool {
        matches!(self, Kind::SaleInvoice | Kind::SaleRefund)
    }

    /// What is charged, not given back.
    pub(crate) fn is_invoice(&self) -> bool {
        self.is_document() && !self.is_refund()
    }

    pub fn is_refund(&self) -> bool {
        matches!(self, Kind::SaleRefund | Kind::PurchaseRefund)
    }

    /// Whether its items are debits, and what is due a credit.
    pub(crate) fn has_debit_items(&self) -> bool {
        matches!(self, Kind::SaleRefund | Kind::PurchaseBill)
    }

    pub(crate) fn journal_type(&self) -> &'static str {
        match self {
            Kind::Entry => "general",
            _ if self.is_sale() => "sale",
            _ => "purchase",
        }
    }

    /// What takes it back.
    pub(crate) fn reversed(&self) -> Kind {
        match self {
            Kind::Entry => Kind::Entry,
            Kind::SaleInvoice => Kind::SaleRefund,
            Kind::SaleRefund => Kind::SaleInvoice,
            Kind::PurchaseBill => Kind::PurchaseRefund,
            Kind::PurchaseRefund => Kind::PurchaseBill,
        }
    }
}
