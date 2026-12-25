//! What vendors ask for a product.

mod screens;

pub(crate) use screens::screens;

use crate::{
    COST, PRODUCT_MANAGER, SYSTEM, company, currency, limit, partner, product, refuse, unit,
};
use mbase::{Date, Dec, Res};
use mcalc::vendor::{self, Need, Offer};
use mkernel::*;

pub const MODEL: &str = "product.supplierinfo";

/// For `Field::reads` of a computation that asks for a vendor's price.
pub const READS: &[&str] = &[
    MODEL,
    product::MODEL,
    product::TEMPLATE,
    partner::MODEL,
    unit::MODEL,
    currency::MODEL,
    currency::RATES,
    company::MODEL,
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "공급처 가격")
        .field(
            "partner_id",
            many2one("공급처", partner::MODEL)
                .required()
                .on_delete_cascade()
                // A company or a person, and not somebody or an address there.
                .limit_to(field("parent_id").is_empty())
                .help("회사나 개인입니다. 담당자나 주소는 고를 수 없습니다."),
        )
        .field(
            "template_id",
            many2one("상품", product::TEMPLATE)
                .required()
                .on_delete_cascade(),
        )
        .field(
            "product_id",
            many2one("적용 옵션", product::MODEL)
                .on_delete_cascade()
                .limit_to(field("template_id").eq(this("template_id")))
                .help("비워 두면 모든 옵션에 같은 가격입니다."),
        )
        .field("vendor_code", text("공급처 상품 코드"))
        .field("vendor_name", text("공급처 상품 이름"))
        .field(
            "unit_id",
            many2one("단위", unit::MODEL)
                .required()
                .compute(usual_unit, &["template_id"])
                .reads(&["template_id.unit_id"])
                .stored()
                .editable()
                .limit_to(unit::like("template_id.unit_id")),
        )
        .field(
            "min_quantity",
            decimal("최소 수량").help("이 단위로 이만큼부터 이 가격입니다."),
        )
        .field(
            "currency_id",
            many2one("통화", currency::MODEL)
                .required()
                .default_with(currency::default_currency),
        )
        .field("price", decimal("단가"))
        .field("discount", decimal("할인(%)").digits(2))
        .field("start", date("시작일"))
        .field("end", date("종료일"))
        .field(
            "delay_days",
            integer("납기(일)")
                .default(1)
                .help("발주부터 입고까지 걸리는 날입니다."),
        )
        .field(
            "sequence",
            integer("우선순위")
                .default(10)
                .help("공급처를 정하지 않으면 숫자가 작은 곳에서 삽니다."),
        )
        .field(
            "company_id",
            many2one("우리 회사", "res.company").help("비워 두면 모든 회사가 함께 씁니다."),
        )
        .field("label", related("공급처 이름", "partner_id.label"))
        .title("label")
        .order("sequence, min_quantity desc, price, id")
        .search_by(&["partner_id.label", "template_id.name", "vendor_code"])
        .constraint(
            &[
                "min_quantity",
                "price",
                "discount",
                "delay_days",
                "start",
                "end",
            ],
            check_values,
        )
        .constraint(&["unit_id", "template_id.unit_id"], check_unit)
        .permit(COST, "r", Domain::All)
        .permit(PRODUCT_MANAGER, "crud", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .restrict("crud", in_my_companies_or_shared())
        .done()?;
    b.extend(product::TEMPLATE)
        .field(
            "vendor_price_ids",
            one2many("공급처 가격", MODEL, "template_id").groups(&[COST, SYSTEM]),
        )
        .done()?;
    b.extend(partner::MODEL)
        .on_change(&["parent_id"], prices_go_along)
        .done()
}

/// What somebody wants to buy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Want {
    /// Any record of the vendor, also a contact. `None` for the vendor that comes first.
    pub vendor: Option<i64>,
    pub product: i64,
    pub quantity: Dec,
    pub unit: i64,
    pub date: Date,
}

/// The vendor's price for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorPrice {
    /// The `product.supplierinfo`.
    pub id: i64,
    /// The partner as it stands there.
    pub vendor: i64,
    pub currency: i64,
    /// For one of the unit asked for, before the discount.
    pub price: Dec,
    /// In percent.
    pub discount: Dec,
    pub delay_days: i64,
    pub vendor_code: String,
    pub vendor_name: String,
}

/// Finds the price that applies, or nothing if no vendor offers the product in this quantity on that day.
pub fn choose(tx: &mut Tx, want: &Want) -> Res<Option<VendorPrice>> {
    tx.sudo(|tx| {
        let vendor = match want.vendor {
            Some(vendor) => tx.link(partner::MODEL, vendor, "commercial_id")?,
            None => None,
        };
        let need = Need {
            vendor,
            variant: want.product,
            quantity: want.quantity,
            unit: unit::of(tx, want.unit)?,
            date: want.date,
        };
        let offers = offers(tx, want, vendor)?;
        let Some(offer) = vendor::choose(&offers, &need)? else {
            return Ok(None);
        };
        let Some((vendor, currency)) =
            tx.link(MODEL, offer.id, "partner_id")?
                .zip(tx.link(MODEL, offer.id, "currency_id")?)
        else {
            return Ok(None);
        };
        Ok(Some(VendorPrice {
            id: offer.id,
            vendor,
            currency,
            price: mcalc::unit::convert_price(offer.price, &offer.unit, &need.unit)?,
            discount: offer.discount,
            delay_days: tx.int(MODEL, offer.id, "delay_days")?,
            vendor_code: tx.text(MODEL, offer.id, "vendor_code")?,
            vendor_name: tx.text(MODEL, offer.id, "vendor_name")?,
        }))
    })
}

fn offers(tx: &mut Tx, want: &Want, vendor: Option<i64>) -> Res<Vec<Offer>> {
    let template = tx.link(product::MODEL, want.product, "template_id")?;
    let mut fitting = field("template_id")
        .eq(template)
        .and(field("partner_id.active").eq(true))
        .and(
            field("company_id")
                .is_empty()
                .or(field("company_id").eq(tx.company())),
        );
    if let Some(vendor) = vendor {
        fitting = fitting.and(field("partner_id.commercial_id").eq(vendor));
    }
    let ids = tx.search(MODEL, fitting)?;
    let mut currencies = Vec::new();
    for id in &ids {
        currencies.extend(tx.link(MODEL, *id, "currency_id")?);
    }
    currencies.sort_unstable();
    currencies.dedup();
    let mut offers = Vec::new();
    for id in ids {
        let links = (
            tx.link(MODEL, id, "partner_id.commercial_id")?,
            tx.link(MODEL, id, "unit_id")?,
            tx.link(MODEL, id, "currency_id")?,
        );
        let (Some(vendor), Some(unit), Some(currency)) = links else {
            continue;
        };
        // Prices in one currency compare without any rate. Otherwise only their order counts, so all get the same scale.
        let rate = match currencies.len() {
            0 | 1 => Dec::ONE,
            _ => currency::relative(tx, currency, want.date, Dec::from(1_000_000))?,
        };
        offers.push(Offer {
            id,
            vendor,
            variant: tx.link(MODEL, id, "product_id")?,
            sequence: tx.int(MODEL, id, "sequence")?,
            min_quantity: tx.dec(MODEL, id, "min_quantity")?,
            price: tx.dec(MODEL, id, "price")?,
            discount: tx.dec(MODEL, id, "discount")?,
            unit: unit::of(tx, unit)?,
            rate,
            start: tx.date(MODEL, id, "start")?,
            end: tx.date(MODEL, id, "end")?,
        });
    }
    Ok(offers)
}

/// What a vendor asks for is asked by the company that it now belongs to.
fn prices_go_along(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    tx.sudo(|tx| {
        for id in ids {
            let top = tx.link(partner::MODEL, *id, "commercial_id")?;
            let prices = tx.search(MODEL, field("partner_id").eq(*id))?;
            if top != Some(*id) && !prices.is_empty() {
                tx.write(MODEL, &prices, vals! { "partner_id" => top })?;
            }
        }
        Ok(())
    })
}

fn usual_unit(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let unit = tx.link(MODEL, *id, "template_id.unit_id")?;
        tx.assign(MODEL, *id, "unit_id", unit)?;
    }
    Ok(())
}

fn check_values(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let typed = [("price", "단가"), ("min_quantity", "최소 수량")];
        limit::check(tx, MODEL, *id, &typed)?;
        for (name, text) in [
            ("price", "'단가'는 0보다 작을 수 없습니다."),
            ("min_quantity", "'최소 수량'은 0보다 작을 수 없습니다."),
        ] {
            if tx.dec(MODEL, *id, name)?.is_negative() {
                return Err(refuse(text));
            }
        }
        let discount = tx.dec(MODEL, *id, "discount")?;
        if discount.is_negative() || discount > Dec::from(100) {
            return Err(refuse("'할인(%)'은 0에서 100 사이입니다."));
        }
        if !(0..=3650).contains(&tx.int(MODEL, *id, "delay_days")?) {
            return Err(refuse("'납기(일)'는 0부터 3650까지입니다."));
        }
        let (start, end) = (tx.date(MODEL, *id, "start")?, tx.date(MODEL, *id, "end")?);
        if start.zip(end).is_some_and(|(start, end)| end < start) {
            return Err(refuse("'종료일'은 시작일보다 빠를 수 없습니다."));
        }
    }
    Ok(())
}

fn check_unit(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.link(MODEL, *id, "unit_id")?;
        let of_product = tx.link(MODEL, *id, "template_id.unit_id")?;
        if let Some((own, of_product)) = own.zip(of_product)
            && !unit::is_same_kind(tx, own, of_product)?
        {
            return Err(refuse("'단위'는 상품 단위로 바꿀 수 있는 것이어야 합니다."));
        }
    }
    Ok(())
}
