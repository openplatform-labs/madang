use super::MODEL;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.tones(
        MODEL,
        "state",
        &[
            ("open", Tone::Info),
            ("used", Tone::Good),
            ("void", Tone::Neutral),
        ],
    );
    s.form(
        FormView::new(MODEL)
            .no_create()
            .no_copy()
            .no_delete()
            .flow_of("order_id")
            .facts(&["total", "open"])
            .section(
                Section::new("main", "선급금")
                    .fields(&["order_id", "name", "date", "tax_ids"])
                    .fields(&["total", "charged", "deducted", "open"]),
            ),
    );
}
