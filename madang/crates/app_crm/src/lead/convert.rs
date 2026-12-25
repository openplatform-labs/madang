//! From an inquiry to a chance: it gets a partner, one that we know or a new one.

use super::MODEL;
use super::rules::one;
use crate::refuse;
use app_base::partner;
use mbase::Res;
use mkernel::*;

/// Whom a chance can be with: not an address for bills or deliveries.
pub(super) fn linkable() -> Domain {
    field("type").is_in(["company", "person", "contact"])
}

pub(super) fn convert(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    let (partner, is_new) = match args.link("partner") {
        Ok(known) => (known, false),
        Err(_) => (new_partner(tx, id, args)?, true),
    };
    tx.set(MODEL, id, "partner_id", partner)?;
    let name = tx.link_label(MODEL, id, "partner_id")?;
    let text = if is_new {
        format!("새 거래처 '{name}'을(를) 만들고 기회로 바꾸었습니다.")
    } else {
        format!("'{name}'의 기회로 바꾸었습니다.")
    };
    Ok(Outcome::Notice(text))
}

/// A company with its contact, or a person. Whoever may work on the inquiry may make the partner for it, without the
/// right to change partners in general.
fn new_partner(tx: &mut Tx, lead: i64, args: &Vals) -> Res<i64> {
    let company = args.text("company_name").trim().to_string();
    let contact = args.text("contact_name").trim().to_string();
    let (kind, name) = match (company.is_empty(), contact.is_empty()) {
        (true, true) => {
            return Err(refuse(
                "'회사 이름'이나 '고객 담당자'를 적거나, 있는 거래처를 고르십시오.",
            ));
        }
        (true, false) => ("person", &contact),
        (false, _) => ("company", &company),
    };
    let addresses = vals! {
        "email" => args.text("email").trim(),
        "phone" => args.text("phone").trim(),
    };
    let user = tx.link(MODEL, lead, "user_id")?;
    let vals = addresses
        .clone()
        .set("name", name)
        .set("type", kind)
        .set("user_id", user);
    tx.sudo(|tx| {
        let top = tx.create(partner::MODEL, vals)?;
        if kind == "person" || contact.is_empty() {
            return Ok(top);
        }
        let vals = addresses
            .set("name", &contact)
            .set("type", "contact")
            .set("parent_id", top);
        tx.create(partner::MODEL, vals)
    })
}

/// The answers that the dialog starts with: what the inquiry says, and the partner if we know them.
pub(super) fn known(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let id = one(ids)?;
    let mut vals = Vals::new();
    for name in ["company_name", "contact_name", "email", "phone"] {
        vals.put(name, tx.text(MODEL, id, name)?);
    }
    if let Some(partner) = same_partner(tx, id)? {
        vals.put("partner", Value::Ref(partner));
    }
    Ok(vals)
}

/// The partner with the same address, or else the same name.
fn same_partner(tx: &mut Tx, id: i64) -> Res<Option<i64>> {
    let mail = tx.text(MODEL, id, "email")?;
    let phone = tx.text(MODEL, id, "phone")?;
    let company = tx.text(MODEL, id, "company_name")?;
    let signs = [
        (field("email").eq(mail.as_str()), mail.is_empty()),
        (
            field("phone")
                .eq(phone.as_str())
                .or(field("mobile").eq(phone.as_str())),
            phone.is_empty(),
        ),
        (field("name").eq(company.as_str()), company.is_empty()),
    ];
    for (sign, is_missing) in signs {
        if !is_missing && let Some(found) = tx.find(partner::MODEL, linkable().and(sign))? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}
