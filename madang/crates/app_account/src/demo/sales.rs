use super::{account_of, ago, item, pay, post, term};
use crate::entry::{self, Kind};
use crate::invoice;
use app_base::{demo, partner};
use mbase::{Dec, Res};
use mkernel::*;

struct Sale {
    days_ago: i32,
    partner: &'static str,
    items: &'static [(&'static str, i32, i32)],
    /// How many days ago what was paid, in percent of the total.
    paid: &'static [(i32, i32)],
}

const SALES: &[Sale] = &[
    Sale {
        days_ago: 54,
        partner: "DC01",
        items: &[
            ("문구 진열대 구성", 1, 1_640_000),
            ("배송과 설치", 2, 45_000),
        ],
        paid: &[(30, 100)],
    },
    Sale {
        days_ago: 51,
        partner: "DC02",
        items: &[("출판 전시회 용품 대여", 3, 380_000)],
        paid: &[(24, 100)],
    },
    Sale {
        days_ago: 47,
        partner: "DC04",
        items: &[
            ("쇼핑백 인쇄판 제작", 4, 40_000),
            ("포장 규격 상담", 16, 55_000),
        ],
        // The rest is late.
        paid: &[(18, 50)],
    },
    Sale {
        days_ago: 43,
        partner: "DC07",
        items: &[("도면 보관함 맞춤 제작", 2, 1_250_000)],
        paid: &[(35, 100)],
    },
    Sale {
        days_ago: 40,
        partner: "DC03",
        items: &[("매장 안내문 인쇄", 600, 900)],
        paid: &[],
    },
    Sale {
        days_ago: 36,
        partner: "DC05",
        items: &[("색상 견본 제작", 32, 28_000), ("시안 인쇄", 30, 3_500)],
        paid: &[(9, 100)],
    },
    Sale {
        days_ago: 29,
        partner: "DC06",
        items: &[("교구 라벨 제작", 450, 1_200)],
        paid: &[(20, 100)],
    },
    Sale {
        days_ago: 26,
        partner: "DC01",
        items: &[("문구 정기 관리", 1, 1_480_000)],
        paid: &[],
    },
    Sale {
        days_ago: 19,
        partner: "DC02",
        items: &[("명함 인쇄", 2_500, 120), ("봉투 인쇄", 4_000, 95)],
        paid: &[(3, 40)],
    },
    Sale {
        days_ago: 15,
        partner: "DC08",
        items: &[("선물 상자 도안과 인쇄", 700, 1_450)],
        paid: &[(4, 100)],
    },
    Sale {
        days_ago: 11,
        partner: "DC04",
        items: &[("연말 포장 상담", 18, 55_000)],
        paid: &[],
    },
    Sale {
        days_ago: 6,
        partner: "DC09",
        items: &[("객실 안내판 제작", 24, 32_000)],
        paid: &[],
    },
    Sale {
        days_ago: 2,
        partner: "DC07",
        items: &[("모형 상자 제작", 9, 86_000), ("배송과 설치", 1, 45_000)],
        paid: &[],
    },
];

pub(super) fn build(tx: &mut Tx) -> Res<()> {
    for (code, key) in [
        ("DC01", "next_month_end"),
        ("DC02", "days_30"),
        ("DC03", "days_30"),
        ("DC04", "split"),
        ("DC05", "days_30"),
        ("DC07", "next_month_10"),
        ("DC09", "days_30"),
    ] {
        let partner = demo::partner(tx, code)?;
        let term = term(tx, key)?;
        tx.set(partner::MODEL, partner, "payment_term_id", term)?;
    }
    let mut made = Vec::new();
    for sale in SALES {
        let vals = vals! {
            "partner_id" => demo::partner(tx, sale.partner)?,
            "invoice_date" => ago(tx, sale.days_ago)?,
        };
        let mut items = Vec::new();
        for (name, quantity, price) in sale.items {
            items.push(service(tx, name, *quantity, *price)?);
        }
        made.push(post(tx, Kind::SaleInvoice, vals, items)?);
    }
    for (sale, id) in SALES.iter().zip(&made) {
        for (days_ago, percent) in sale.paid {
            let total = tx.dec(entry::MODEL, *id, "total")?;
            let amount = mcalc::money::percent_of(total, Dec::from(*percent), Dec::ONE)?;
            pay(
                tx,
                *id,
                vals! { "date" => ago(tx, *days_ago)?, "amount" => amount },
            )?;
        }
    }
    refund(tx, made.get(4).copied())?;
    drafts(tx)
}

/// Work, not goods.
fn service(tx: &mut Tx, name: &str, quantity: i32, price: i32) -> Res<Vals> {
    Ok(item(name, quantity, price).set("account_id", account_of(tx, "4030")?))
}

/// Some of the prints were too pale.
fn refund(tx: &mut Tx, original: Option<i64>) -> Res<()> {
    let Some(original) = original else {
        return Ok(());
    };
    let vals = vals! {
        "partner_id" => demo::partner(tx, "DC03")?,
        "invoice_date" => ago(tx, 33)?,
        "reversed_id" => original,
        "note" => "흐리게 인쇄된 30장",
    };
    let items = vec![service(tx, "매장 안내문 인쇄", 30, 900)?];
    post(tx, Kind::SaleRefund, vals, items)?;
    Ok(())
}

fn drafts(tx: &mut Tx) -> Res<()> {
    for (code, name, quantity, price) in [
        ("DC05", "달력 시안 인쇄", 40, 3_500),
        ("DC10", "이름표 제작", 25, 2_400),
    ] {
        let vals = vals! { "partner_id" => demo::partner(tx, code)?, "invoice_date" => tx.today() };
        let items = vec![service(tx, name, quantity, price)?];
        invoice::create(tx, Kind::SaleInvoice, vals, items)?;
    }
    Ok(())
}
