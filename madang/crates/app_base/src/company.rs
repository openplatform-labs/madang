//! The companies of this installation. What others need to know about one, such as its address and business number, is
//! on its partner.

mod screens;
mod seed;

pub(crate) use screens::{admin, screens};

use crate::{SYSTEM, currency, partner, refuse};
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "res.company";

/// What the company shows of its partner, under the same names.
const SHOWN: [(&str, &str); 14] = [
    ("business_number", "사업자등록번호"),
    ("representative", "대표자"),
    ("business_type", "업태"),
    ("business_item", "종목"),
    ("country_id", "국가"),
    ("zip", "우편번호"),
    ("state_id", "시·도"),
    ("city", "시·군·구"),
    ("street", "도로명 주소"),
    ("street2", "상세 주소"),
    ("phone", "전화"),
    ("email", "이메일"),
    ("website", "홈페이지"),
    ("address", "주소"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let mut company = b
        .extend(MODEL)
        .field(
            "currency_id",
            many2one("통화", currency::MODEL)
                .required()
                .default_with(currency::default_currency)
                .help("장부의 통화입니다. 환율을 적은 뒤에는 바꿀 수 없습니다."),
        )
        .field(
            "partner_id",
            many2one("거래처", partner::MODEL)
                .required()
                .readonly()
                .no_copy(),
        )
        .order("name")
        .unique(&["partner_id"], "한 거래처는 한 회사만 나타냅니다.")
        .constraint(&["currency_id.active"], check_currency)
        .on_create(make_partner)
        .on_create(use_currency)
        .on_change(&["currency_id"], use_currency)
        .on_change(&["currency_id"], keep_rates)
        .on_change(&["name"], name_partner);
    for (name, label) in SHOWN {
        let shown = related(label, &format!("partner_id.{name}"));
        let shown = match name {
            "address" => shown,
            "state_id" => shown
                .editable()
                .limit_to(field("country_id").eq(this("country_id"))),
            _ => shown.editable(),
        };
        company = company.field(name, shown);
    }
    company.done()?;
    b.extend(partner::MODEL)
        .field(
            "own_company_ids",
            one2many("나타내는 회사", MODEL, "partner_id"),
        )
        // The form of a company writes its address here. All other partners are none of the administrators' business.
        .permit(SYSTEM, "u", field("own_company_ids").is_set())
        .on_change(&["name"], name_company)
        .on_change(&["active"], keep_active)
        .done()?;
    b.seed(seed::seed);
    Ok(())
}

/// What a printed page says about the company of the user, besides its name.
pub(crate) fn letterhead(tx: &mut Tx) -> Res<String> {
    let Some(company) = tx.company() else {
        return Ok(String::new());
    };
    let mut lines = Vec::new();
    for parts in [
        [
            ("business_number", "사업자등록번호 "),
            ("representative", "대표자 "),
        ],
        [("address", ""), ("", "")],
        [("phone", "전화 "), ("email", "")],
    ] {
        let mut line = Vec::new();
        for (name, before) in parts.iter().filter(|(name, _)| !name.is_empty()) {
            let text = tx.text(MODEL, company, name)?;
            if !text.is_empty() {
                line.push(format!("{before}{}", text.replace('\n', " ")));
            }
        }
        if !line.is_empty() {
            lines.push(line.join(", "));
        }
    }
    Ok(lines.join("\n"))
}

/// The company that this partner stands for.
pub fn of_partner(tx: &mut Tx, partner: i64) -> Res<Option<i64>> {
    tx.sudo(|tx| {
        let mine = Query::new(field("partner_id").eq(partner)).archived();
        Ok(tx.page(MODEL, &mine)?.first().copied())
    })
}

fn make_partner(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(MODEL, *id, "partner_id")?.is_none() {
            let name = tx.text(MODEL, *id, "name")?;
            let country = crate::country::by_code(tx, crate::country::KOREA)?;
            // The first company is there before the numbers are.
            let vals = vals! {
                "name" => name,
                "code" => format!("자사{id}"),
                "country_id" => country,
            };
            let partner = tx.create(partner::MODEL, vals)?;
            tx.set(MODEL, *id, "partner_id", partner)?;
        }
    }
    Ok(())
}

fn use_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(currency) = tx.link(MODEL, *id, "currency_id")?
            && !tx.flag(currency::MODEL, currency, "active")?
        {
            tx.set(currency::MODEL, currency, "active", true)?;
        }
    }
    Ok(())
}

/// The rates of a company are in its currency, so in another one they would all be wrong.
fn keep_rates(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let known = field("company_id").is_in(ids.to_vec());
    if tx.count(currency::RATES, known)? > 0 {
        return Err(refuse(
            "환율이 있는 회사의 통화는 바꿀 수 없습니다. 환율을 먼저 지워 주십시오.",
        ));
    }
    Ok(())
}

fn check_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(MODEL, *id, "currency_id")?.is_some()
            && !tx.flag(MODEL, *id, "currency_id.active")?
        {
            return Err(refuse("회사가 쓰는 통화는 보관할 수 없습니다."));
        }
    }
    Ok(())
}

fn name_partner(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text(MODEL, *id, "name")?;
        if let Some(partner) = tx.link(MODEL, *id, "partner_id")?
            && tx.text(partner::MODEL, partner, "name")? != name
        {
            tx.set(partner::MODEL, partner, "name", name)?;
        }
    }
    Ok(())
}

fn name_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text(partner::MODEL, *id, "name")?;
        if let Some(company) = of_partner(tx, *id)?
            && tx.text(MODEL, company, "name")? != name
        {
            tx.set(MODEL, company, "name", name)?;
        }
    }
    Ok(())
}

fn keep_active(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(company) = of_partner(tx, *id)?
            && tx.flag(MODEL, company, "active")?
            && !tx.flag(partner::MODEL, *id, "active")?
        {
            return Err(refuse("우리 회사의 거래처는 보관할 수 없습니다."));
        }
    }
    Ok(())
}
