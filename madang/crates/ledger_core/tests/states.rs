use ledger_core::State::{
    Cancelled, Confirmed, Done, Draft, Lost, Open, Partial, Posted, Ready, Sent, ToApprove,
    Waiting, Won,
};
use ledger_core::{Document, State, can_move};

const STATES: [State; 13] = [
    Draft, Sent, ToApprove, Confirmed, Waiting, Partial, Ready, Done, Posted, Open, Won, Lost,
    Cancelled,
];

fn moves(document: Document) -> Vec<(State, State)> {
    let mut found = Vec::new();
    for from in STATES {
        for to in STATES {
            if can_move(document, from, to) {
                found.push((from, to));
            }
        }
    }
    found
}

#[test]
fn an_entry_is_posted_from_draft_only() {
    let expected = [
        (Draft, Posted),
        (Draft, Cancelled),
        (Posted, Draft),
        (Cancelled, Draft),
    ];
    assert_eq!(moves(Document::Entry), expected);
}

#[test]
fn a_sale_goes_from_quotation_to_order() {
    let expected = [
        (Draft, Sent),
        (Draft, Confirmed),
        (Draft, Cancelled),
        (Sent, Draft),
        (Sent, Confirmed),
        (Sent, Cancelled),
        (Confirmed, Cancelled),
        (Cancelled, Draft),
    ];
    assert_eq!(moves(Document::Sale), expected);
}

#[test]
fn a_purchase_may_need_approval() {
    let expected = [
        (Draft, Sent),
        (Draft, ToApprove),
        (Draft, Confirmed),
        (Draft, Cancelled),
        (Sent, ToApprove),
        (Sent, Confirmed),
        (Sent, Cancelled),
        (ToApprove, Confirmed),
        (ToApprove, Cancelled),
        (Confirmed, Cancelled),
        (Cancelled, Draft),
    ];
    assert_eq!(moves(Document::Purchase), expected);
}

#[test]
fn a_transfer_ends_done_or_cancelled() {
    let expected = [
        (Draft, Waiting),
        (Draft, Ready),
        (Draft, Cancelled),
        (Waiting, Partial),
        (Waiting, Ready),
        (Waiting, Done),
        (Waiting, Cancelled),
        (Partial, Waiting),
        (Partial, Ready),
        (Partial, Done),
        (Partial, Cancelled),
        (Ready, Waiting),
        (Ready, Partial),
        (Ready, Done),
        (Ready, Cancelled),
    ];
    assert_eq!(moves(Document::Transfer), expected);
}

#[test]
fn a_lead_can_be_reopened() {
    let expected = [(Open, Won), (Open, Lost), (Won, Open), (Lost, Open)];
    assert_eq!(moves(Document::Lead), expected);
}
