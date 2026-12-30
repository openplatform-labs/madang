//! What a new installation still lacks, on the home screen. Each figure goes away once it is done.

use crate::{company, currency, partner, product, user};
use mbase::{Date, Res};
use mkernel::*;
use mui::{Screens, Stat, StatValue};

/// Rates older than this many days are pointed out.
const OLD_AFTER: i32 = 7;

pub(crate) fn screens(s: &mut Screens) {
    s.stat(Stat::computed("base.partners", "거래처", no_partner).first());
    s.stat(Stat::computed("base.products", "상품", no_product).first());
    s.stat(Stat::computed("base.rates", "환율", old_rates));
}

pub(crate) fn admin(s: &mut Screens) {
    s.stat(Stat::computed("base.company", "우리 회사", company_lacks).first());
    s.stat(Stat::computed(
        "base.outbox",
        "바깥으로 보낼 것",
        stuck_letters,
    ));
    s.stat(Stat::computed("base.users", "사용자", no_colleague).first());
}

fn step(text: &str, note: &str, location: &str) -> Res<Option<StatValue>> {
    Ok(Some(StatValue {
        text: text.to_string(),
        note: note.to_string(),
        location: location.to_string(),
        ..StatValue::default()
    }))
}

fn company_lacks(tx: &mut Tx) -> Res<Option<StatValue>> {
    let Some(own) = tx.company() else {
        return Ok(None);
    };
    if !tx.may_record(company::MODEL, own, Access::Update)?
        || !tx.text(company::MODEL, own, "business_number")?.is_empty()
    {
        return Ok(None);
    }
    step(
        "사업자 정보 없음",
        "거래 문서에 찍힐 번호와 주소를 적으십시오.",
        &format!("form/{}/{own}", company::MODEL),
    )
}

fn no_colleague(tx: &mut Tx) -> Res<Option<StatValue>> {
    let others = user::people().and(field("id").ne(tx.uid()));
    if !tx.may(user::MODEL, Access::Create)? || tx.find(user::MODEL, others)?.is_some() {
        return Ok(None);
    }
    step(
        "관리자뿐",
        "함께 일할 사람을 더하십시오.",
        "form/res.users/new",
    )
}

/// The letters themselves are nobody's business here, only that they don't go.
fn stuck_letters(tx: &mut Tx) -> Res<Option<StatValue>> {
    if !tx.may("ir.connection", Access::Update)? {
        return Ok(None);
    }
    let stopped = tx.count("ir.connection", field("stopped").is_set())?;
    if stopped > 0 {
        return step(
            &format!("연결 {stopped}개가 멈춤"),
            "까닭을 보고 다시 여십시오.",
            "list/ir.connection",
        );
    }
    let (waiting, undecided) = tx.stuck_messages()?;
    if waiting > 0 {
        return step(
            &format!("{waiting}개가 오래 기다림"),
            "연결 프로그램이 도는지 보십시오.",
            "list/ir.connection",
        );
    }
    if undecided > 0 {
        return step(
            &format!("{undecided}개가 갔는지 모르거나 못 감"),
            "보낸 사람이 문서에서 정해야 합니다.",
            "list/ir.connection",
        );
    }
    Ok(None)
}

/// Our own companies are partners as well.
fn no_partner(tx: &mut Tx) -> Res<Option<StatValue>> {
    if !tx.may(partner::MODEL, Access::Create)? {
        return Ok(None);
    }
    let others = tx.sudo(|tx| {
        let mut own = Vec::new();
        for id in tx.page(company::MODEL, &Query::new(Domain::All).archived())? {
            own.extend(tx.link(company::MODEL, id, "partner_id")?);
        }
        tx.find(partner::MODEL, field("id").not_in(own))
    })?;
    if others.is_some() {
        return Ok(None);
    }
    step(
        "아직 없음",
        "첫 고객이나 공급처를 적으십시오.",
        "form/res.partner/new",
    )
}

fn no_product(tx: &mut Tx) -> Res<Option<StatValue>> {
    if !tx.may(product::MODEL, Access::Create)? || tx.find(product::MODEL, Domain::All)?.is_some() {
        return Ok(None);
    }
    step(
        "아직 없음",
        "첫 상품을 만드십시오.",
        "form/product.product/new",
    )
}

fn old_rates(tx: &mut Tx) -> Res<Option<StatValue>> {
    if !tx.may(currency::RATES, Access::Create)? {
        return Ok(None);
    }
    let today = tx.today();
    let mut old: Vec<(Date, String)> = Vec::new();
    for id in tx.search(currency::MODEL, field("rate_ids").is_set())? {
        let noted = field("currency_id").eq(id).and(field("date").le(today));
        let Some(rate) = tx.find(currency::RATES, noted)? else {
            continue;
        };
        if let Some(date) = tx.date(currency::RATES, rate, "date")?
            && today.days_since(date) > OLD_AFTER
        {
            old.push((date, tx.text(currency::MODEL, id, "name")?));
        }
    }
    old.sort();
    let Some((oldest, _)) = old.first() else {
        return Ok(None);
    };
    let names: Vec<&str> = old.iter().map(|(_, name)| name.as_str()).collect();
    step(
        &format!("{} 값", oldest.korean()),
        &format!("{}의 새 환율을 적으십시오.", names.join(", ")),
        "list/res.currency.rate",
    )
}
