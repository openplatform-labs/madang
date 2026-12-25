//! What happened to the orders, day by day.

/// Code and quantity, in the unit in which the product is counted.
type Goods = &'static [(&'static str, i64)];

pub(super) enum What {
    Quote,
    Send,
    /// Without a question: the chance of the order is closed already.
    Confirm,
    /// A vendor, his delivery note, and what came with what one costs.
    Arrive(
        &'static str,
        &'static str,
        &'static [(&'static str, i64, i64)],
    ),
    /// All that is planned.
    Ship,
    /// Only these goods. The rest waits.
    ShipSome(Goods),
    /// The rest goes in so many days.
    Later(i32),
    /// A customer brings something back.
    Return(&'static str, i64),
    /// Everything that is due, posted.
    Invoice,
    /// The same as a draft.
    Draft,
    /// So many percent in advance, posted.
    Deposit(i64),
    /// Pays the last invoice.
    Pay,
    Cancel,
}

use What::{
    Arrive, Cancel, Confirm, Deposit, Draft, Invoice, Later, Pay, Quote, Return, Send, Ship,
    ShipSome,
};

/// Days ago, the key of the order, and what happened.
pub(super) const DAYS: &[(i32, &str, What)] = &[
    (53, "design", Quote),
    (52, "design", Confirm),
    (51, "design", Ship),
    (50, "design", Invoice),
    (47, "design", Return("FIL-CL", 5)),
    (46, "design", Invoice),
    (45, "hotel", Quote),
    (44, "hotel", Confirm),
    (44, "paper", Quote),
    (44, "paper", Send),
    (43, "hotel", Ship),
    (42, "hotel", Invoice),
    (41, "menu", Quote),
    (40, "menu", Send),
    (40, "model", Quote),
    (40, "model", Send),
    (38, "diary", Quote),
    (37, "diary", Send),
    (36, "opening", Quote),
    (35, "opening", Send),
    (33, "diary", Confirm),
    (33, "diary", Invoice),
    (30, "books", Quote),
    (30, "books", Send),
    (30, "design", Pay),
    (27, "opening", Confirm),
    (27, "opening", Deposit(30)),
    (25, "opening", Pay),
    (25, "visitor", Quote),
    (25, "visitor", Confirm),
    (25, "visitor", Ship),
    (25, "visitor", Invoice),
    (25, "visitor", Pay),
    (24, "model", Cancel),
    (23, "yearly-old", Quote),
    (23, "yearly-old", Send),
    (22, "abroad", Quote),
    (22, "abroad", Send),
    (
        21,
        "opening",
        Arrive(
            "DV05",
            "HX-20398",
            &[("PCK-BAG-L", 1200, 235), ("PCK-BAG-M", 1500, 205)],
        ),
    ),
    (21, "drawings", Quote),
    (21, "drawings", Send),
    (20, "paper", Confirm),
    (
        20,
        "opening",
        ShipSome(&[
            ("DEV-PC", 1),
            ("DEV-LA", 1),
            ("DEV-CAL", 4),
            ("FIL-PB", 20),
            ("PCK-BAG-M", 700),
        ]),
    ),
    (20, "hotel", Pay),
    (
        19,
        "paper",
        Arrive("DV01", "거래명세서 0438", &[("PAP-A4-75", 600, 3640)]),
    ),
    (19, "gifts", Quote),
    (19, "gifts", Send),
    (19, "abroad", Confirm),
    (18, "paper", ShipSome(&[("PAP-A4-75", 600)])),
    (18, "paper", Later(70)),
    (17, "paper", Invoice),
    (17, "pens", Quote),
    (16, "pens", Confirm),
    (15, "opening", Ship),
    (15, "pens", Ship),
    (15, "pens", Invoice),
    (14, "opening", Invoice),
    (13, "gifts", Confirm),
    (12, "till", Quote),
    (12, "till", Send),
    (12, "diary", Ship),
    (12, "abroad", Ship),
    (12, "abroad", Invoice),
    (11, "shelves", Quote),
    (10, "diary", Pay),
    (10, "winter", Quote),
    (10, "winter", Send),
    (9, "shelves", Confirm),
    (9, "yearly-old", Cancel),
    (8, "cushions", Quote),
    (8, "cushions", Send),
    (
        8,
        "gifts",
        Arrive("DV05", "HX-20455", &[("PCK-BAG-L", 2000, 240)]),
    ),
    (
        7,
        "gifts",
        Arrive(
            "DV03",
            "거래명세서 1294",
            &[("PCK-BX-M", 1500, 355), ("PCK-KP", 200, 1580)],
        ),
    ),
    (7, "shelves", Ship),
    (6, "gifts", Ship),
    (6, "winter", Confirm),
    (6, "school", Quote),
    (6, "school", Send),
    (4, "favours", Quote),
    (4, "favours", Send),
    (
        4,
        "winter",
        Arrive(
            "DV03",
            "거래명세서 1299",
            &[("PCK-KP", 200, 1580), ("PCK-TP-K", 60, 1690)],
        ),
    ),
    (3, "rooms", Quote),
    (3, "abroad", Pay),
    (2, "winter", ShipSome(&[("PCK-KP", 200), ("PCK-TP-K", 60)])),
    (2, "winter", Later(5)),
    (2, "cushions", Confirm),
    (2, "cushions", Deposit(30)),
    (2, "cushions", Later(11)),
    (2, "yearly", Quote),
    (1, "winter", Draft),
    (1, "bakery", Quote),
    (1, "today", Quote),
    (0, "today", Confirm),
    (0, "labels", Quote),
];
