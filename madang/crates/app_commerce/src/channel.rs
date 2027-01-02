//! A channel: on which terms we sell there, and which goods it shows to whom. The goods, the stock and the books stay one set
//! for all channels.

use app_base::{PRODUCT_MANAGER, USER, company, partner, pricelist, product};
use app_crm::MANAGER;
use app_stock::warehouse;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "commerce.channel";
/// Customers order by themselves, at a site.
pub const SITE: &str = "site";
/// Who sells writes down what somebody has said on the telephone.
pub const STAFF: &str = "staff";
pub const CATALOG: &str = "commerce.catalog";
/// The catalogs that have a product besides those with its category.
pub const CATALOGS: &str = "catalog_ids";
pub(crate) const TAKES_QUOTES: &str = "takes_quotes";
/// A list that got empty, since somebody in it was deleted, must not open the catalog to everybody.
const ONLY: &str = "is_closed";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let kinds = [(SITE, "고객 사이트"), (STAFF, "담당자")];
    b.model(MODEL, "판매 채널")
        .field("name", text("이름").required().tracked())
        .field(
            "company_id",
            many2one("파는 회사", company::MODEL)
                .required()
                .on_delete_restrict()
                .default(my_company()),
        )
        .field(
            "kind",
            choice("받는 길", &kinds)
                .required()
                .default(SITE)
                .help("'담당자'는 전화와 메일로 받아 우리가 적는 주문입니다. 가격표와 창고는 그 주문에서 고릅니다."),
        )
        .field(
            "pricelist_id",
            many2one("가격표", pricelist::MODEL)
                .check_company()
                .on_delete_restrict()
                .tracked()
                .help("거래처에 적은 가격표가 먼저입니다. 둘 다 없으면 회사의 기본을 씁니다."),
        )
        .field(
            "warehouse_id",
            many2one("창고", warehouse::MODEL)
                .check_company()
                .on_delete_restrict()
                .tracked()
                .help("재고의 말도 출고도 이 창고입니다. 비우면 회사의 첫 창고입니다."),
        )
        .field(
            "tells_stock",
            boolean("재고를 말로 보이기")
                .default(true)
                .tracked()
                .help("'있음', '들어올 예정', '문의' 가운데 하나입니다. 수량은 보이지 않습니다."),
        )
        .field(
            "confirms_itself",
            boolean("주문을 저절로 확정")
                .tracked()
                .help("끄면 들어온 주문을 담당자가 확정합니다. 켜도 단가가 0인 품목이 있거나 고객의 여신 한도를 넘으면 담당자를 기다립니다."),
        )
        .field(
            TAKES_QUOTES,
            boolean("견적 요청을 받기")
                .tracked()
                .help("켜면 고객이 담은 것의 견적을 물을 수 있습니다. 담당자가 답한 견적을 고객이 수락하면 주문이 됩니다."),
        )
        .field(
            "active",
            boolean("사용")
                .default(true)
                .tracked()
                .help("끄면 이 채널의 고객은 아무도 들어오지 못합니다."),
        )
        .field(
            "catalog_ids",
            many2many("상품 묶음", CATALOG)
                .check_company()
                .copy()
                .tracked()
                .help("묶음 하나를 여러 채널에서 쓸 수 있습니다. 없으면 고객에게 아무 상품도 보이지 않습니다."),
        )
        .order("name, id")
        .unique(&["company_id", "name"], "'이름'이 같은 채널이 이미 있습니다.")
        .unique_when(
            &["company_id"],
            field("kind").eq(STAFF).and(field("active").eq(true)),
            "담당자 채널은 회사마다 하나입니다.",
        )
        .on_change(&["company_id", "kind"], keep_nature)
        .on_delete(keep_used)
        .logged()
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.model(CATALOG, "상품 묶음")
        .field("name", text("이름").required().tracked())
        .field(
            "company_id",
            many2one("파는 회사", company::MODEL)
                .required()
                .on_delete_restrict()
                .default(my_company()),
        )
        .field(
            "category_ids",
            many2many("상품 분류", product::CATEGORY)
                .tracked()
                .help("이 분류와 그 아래의 판매하는 상품을 모두 보입니다. 상품 하나씩은 상품 화면에서 넣습니다."),
        )
        .field(
            "partner_ids",
            many2many("이 고객에게만", partner::MODEL)
                .limit_to(field("parent_id").is_empty())
                .tracked()
                .help("적으면 '정한 고객에게만'이 켜집니다. 거래처를 지워 여기가 비어도 그대로 켜져 있습니다."),
        )
        .field(
            ONLY,
            boolean("정한 고객에게만")
                .tracked()
                .help("끄고 옆을 비우면 그 채널의 모든 고객이 봅니다."),
        )
        .field("active", boolean("사용").default(true).tracked())
        .on_create(close)
        .on_change(&["partner_ids", ONLY], close)
        .order("name, id")
        .logged()
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.extend(product::TEMPLATE)
        .field(
            CATALOGS,
            many2many("고객에게 보이는 묶음", CATALOG).groups(&[PRODUCT_MANAGER, MANAGER]),
        )
        .done()
}

/// The catalogs from before there was the flag.
pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    tx.seed_once("commerce.closed", |tx| {
        let all = tx.page(CATALOG, &Query::new(Domain::All).archived())?;
        close(tx, &all)
    })
}

fn close(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.links(CATALOG, *id, "partner_ids")?.is_empty() && !tx.flag(CATALOG, *id, ONLY)? {
            tx.set(CATALOG, *id, ONLY, true)?;
        }
    }
    Ok(())
}

/// Accounts, catalogs and orders are of the same company, and an order never changes how it came in.
fn keep_nature(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.is_new(MODEL, *id)? {
            return Err(crate::refuse(
                "채널의 회사와 받는 길은 바꿀 수 없습니다. 채널을 새로 만드십시오.",
            ));
        }
    }
    Ok(())
}

fn keep_used(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let members = Query::new(field("channel_ids").is_in(ids.to_vec())).archived();
    if tx.page(crate::member::MODEL, &members)?.is_empty() {
        return Ok(());
    }
    Err(crate::refuse(
        "고객의 계정이 있는 채널은 지울 수 없습니다. '사용'을 끄십시오.",
    ))
}

/// What a customer buys from there: their own list, or else that of the channel, or else what the company has for all.
pub(crate) fn prices(tx: &mut Tx, channel: i64, partner: i64) -> Res<Option<i64>> {
    tx.sudo(|tx| {
        let own = tx.link(partner::MODEL, partner, "pricelist_id")?;
        let here = tx.link(MODEL, channel, "pricelist_id")?;
        for list in own.into_iter().chain(here) {
            if tx.flag(pricelist::MODEL, list, "active")? {
                return Ok(Some(list));
            }
        }
        pricelist::for_partner(tx, partner)
    })
}

/// Where its goods lie. What is said about the stock and what goes out must be of the same one.
pub(crate) fn warehouse(tx: &mut Tx, channel: i64, company: i64) -> Res<i64> {
    match tx.sudo(|tx| tx.link(MODEL, channel, "warehouse_id"))? {
        Some(own) => Ok(own),
        None => warehouse::of_company(tx, company),
    }
}

/// The one for what our people write down, if the company has one.
pub(crate) fn of_staff(tx: &mut Tx, company: Option<i64>) -> Res<Option<i64>> {
    let it = field("kind").eq(STAFF).and(field("company_id").eq(company));
    tx.sudo(|tx| tx.find(MODEL, it))
}

/// The products that this customer may see and order there.
pub(crate) fn visible(tx: &mut Tx, channel: i64, company: i64, customer: i64) -> Res<Domain> {
    let for_all = field(ONLY).eq(false).and(field("partner_ids").is_empty());
    let here = tx.links(MODEL, channel, CATALOGS)?;
    let open = field("id")
        .is_in(here)
        .and(for_all.or(field("partner_ids").eq(customer)));
    let catalogs = tx.search(CATALOG, open)?;
    let mut categories = Vec::new();
    for catalog in &catalogs {
        categories.extend(tx.links(CATALOG, *catalog, "category_ids")?);
    }
    let shown = field("template_id.catalog_ids")
        .is_in(catalogs)
        .or(field("template_id.category_id").child_of(categories));
    let own = field("template_id.company_id")
        .is_empty()
        .or(field("template_id.company_id").eq(company));
    Ok(field("active")
        .eq(true)
        .and(field("template_id.active").eq(true))
        .and(field("template_id.can_sell").eq(true))
        .and(own)
        .and(shown))
}
