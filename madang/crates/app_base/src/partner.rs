//! Partners: companies and people that we trade with, and below them their contacts and further addresses.

mod address;
mod follow;
pub mod number;
mod screens;
mod tag;

pub use address::address_for;
pub(crate) use follow::{follow, must_follow};
pub(crate) use screens::screens;

use crate::{PARTNER_MANAGER, SYSTEM, USER, country, refuse};
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "res.partner";

/// Those who may buy from us: everybody but who is only a vendor. Forms leave out what is only about selling for the others.
pub fn may_buy() -> Domain {
    field("is_customer")
        .eq(true)
        .or(field("is_vendor").eq(false))
}

/// Those from whom we may buy.
pub fn may_deliver() -> Domain {
    field("is_vendor")
        .eq(true)
        .or(field("is_customer").eq(false))
}
pub(crate) const TAGS: &str = "res.partner.tag";

/// The first two stand on their own, the others belong to one of those.
const TYPES: [(&str, &str); 6] = [
    ("company", "회사"),
    ("person", "개인"),
    ("contact", "담당자"),
    ("invoice", "청구지"),
    ("delivery", "배송지"),
    ("other", "기타 주소"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.sequence(Sequence::new("base.partner", "거래처 코드", "C"));
    tag::register(b)?;
    register_partner(b)?;
    number::register(b)?;
    address::register(b)
}

fn register_partner(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "거래처")
        .field("name", text("이름").tracked())
        .field(
            "label",
            text("표시 이름")
                .compute(label, &["name", "type", "parent_id", "commercial_id.name"])
                .stored(),
        )
        .field(
            "type",
            choice("종류", &TYPES)
                .required()
                .compute(usual_type, &["parent_id"])
                .stored()
                .editable(),
        )
        .field(
            "code",
            text("거래처 코드")
                .indexed()
                .no_copy()
                .help("비워 두면 저장할 때 번호가 붙습니다."),
        )
        .field("parent_id", many2one("소속 회사", MODEL))
        .field("child_ids", one2many("담당자와 주소", MODEL, "parent_id"))
        .field(
            "commercial_id",
            many2one("대표 거래처", MODEL)
                .compute(commercial, &["parent_id", "parent_id.commercial_id"])
                .stored()
                .recursive(),
        )
        .field(
            "company_id",
            many2one("우리 회사", "res.company")
                .compute(follow_company, &["parent_id.company_id"])
                .stored()
                .editable()
                .recursive()
                .help("비워 두면 모든 회사가 함께 씁니다."),
        )
        .field("representative", text("대표자"))
        .field("business_type", text("업태"))
        .field("business_item", text("종목"))
        .field("email", text("이메일"))
        .field("phone", text("전화"))
        .field("mobile", text("휴대전화"))
        .field("website", text("홈페이지"))
        .field("position", text("직책"))
        .field("is_customer", boolean("고객"))
        .field("is_vendor", boolean("공급처"))
        .field("user_id", many2one("우리 담당자", "res.users").tracked())
        .field("tag_ids", many2many("태그", TAGS))
        .field("note", multiline("내부 메모"))
        .field("active", boolean("사용").default(true).tracked())
        .parent("parent_id")
        .title("label")
        .order("label, id desc")
        .search_by(&[
            "label",
            "code",
            "email",
            "business_number",
            "number_digits",
            "child_ids.name",
        ])
        .unique(
            &["code"],
            "'거래처 코드'가 같은 거래처가 이미 있습니다. 보관한 거래처도 확인해 주십시오.",
        )
        .constraint(&["name", "type", "parent_id"], check_kind)
        .constraint(&["parent_id", "company_id"], check_company)
        .on_create(give_code)
        .on_change(&["active"], archive_below)
        .permit(USER, "r", Domain::All)
        .permit(PARTNER_MANAGER, "crud", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .restrict("crud", in_my_companies_or_shared())
        .done()
}

fn type_label(key: &str) -> &'static str {
    let found = TYPES.iter().find(|(known, _)| *known == key);
    found.map_or("", |(_, label)| *label)
}

/// Somebody who moves into a company becomes its contact, and somebody who leaves stands alone again.
fn usual_type(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let usual = match tx.link(MODEL, *id, "parent_id")? {
            Some(_) => "contact",
            None => "company",
        };
        tx.assign(MODEL, *id, "type", usual)?;
    }
    Ok(())
}

fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut label = tx.text(MODEL, *id, "name")?;
        if tx.link(MODEL, *id, "parent_id")?.is_some() {
            if label.is_empty() {
                label = type_label(&tx.text(MODEL, *id, "type")?).to_string();
            }
            let company = tx.text(MODEL, *id, "commercial_id.name")?;
            label = format!("{company}, {label}");
        }
        tx.assign(MODEL, *id, "label", label)?;
    }
    Ok(())
}

/// Always the top of the tree.
fn commercial(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let top = match tx.link(MODEL, *id, "parent_id")? {
            Some(_) => tx.link(MODEL, *id, "parent_id.commercial_id")?,
            None => Some(*id),
        };
        tx.assign(MODEL, *id, "commercial_id", top)?;
    }
    Ok(())
}

fn follow_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    follow(tx, ids, &["company_id"])
}

fn check_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    must_follow(tx, ids, "company_id")
}

fn check_kind(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = tx.text(MODEL, *id, "type")?;
        let stands_alone = matches!(kind.as_str(), "company" | "person");
        let has_parent = tx.link(MODEL, *id, "parent_id")?.is_some();
        if stands_alone && has_parent {
            return Err(refuse(
                "'종류'는 소속 회사가 있으면 담당자, 청구지, 배송지, 기타 주소 중 하나입니다.",
            ));
        }
        if !stands_alone && !has_parent {
            return Err(refuse(
                "'소속 회사'가 있어야 담당자나 주소를 적을 수 있습니다.",
            ));
        }
        let needs_name = stands_alone || kind == "contact";
        if needs_name && tx.text(MODEL, *id, "name")?.trim().is_empty() {
            return Err(refuse("'이름'을 적어 주십시오."));
        }
    }
    Ok(())
}

/// Nobody writes to the people of a company that we no longer deal with. Who comes back with it is for the user to say.
fn archive_below(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let in_use = tx.flag(MODEL, *id, "active")?;
        let below = field("parent_id").eq(*id).and(field("active").eq(!in_use));
        let below = tx.search(MODEL, below)?;
        if below.is_empty() {
            continue;
        }
        if in_use {
            tx.notice("담당자와 주소 가운데 보관된 것이 있습니다. 필요하면 따로 되살리십시오.");
        } else {
            tx.write(MODEL, &below, vals! { "active" => false })?;
        }
    }
    Ok(())
}

/// Contacts have none, or they would use up numbers.
fn give_code(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_top = tx.link(MODEL, *id, "parent_id")?.is_none();
        if is_top && tx.text(MODEL, *id, "code")?.is_empty() {
            let today = tx.today();
            let code = tx.next_number("base.partner", today)?;
            tx.set(MODEL, *id, "code", code)?;
        }
    }
    Ok(())
}

/// The country of the company that the user works in.
fn home_country(tx: &mut Tx) -> Res<Option<i64>> {
    let own = match tx.company() {
        Some(company) => tx.sudo(|tx| tx.link("res.company", company, "country_id"))?,
        None => None,
    };
    match own {
        Some(country) => Ok(Some(country)),
        None => country::by_code(tx, country::KOREA),
    }
}
