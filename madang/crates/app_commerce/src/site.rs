//! A shop, and which goods it shows to whom.

use app_base::{PRODUCT_MANAGER, USER, company, partner, product};
use app_crm::MANAGER;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "commerce.site";
pub const CATALOG: &str = "commerce.catalog";
/// The catalogs that have a product besides those with its category.
pub const CATALOGS: &str = "catalog_ids";
/// A list that got empty, since somebody in it was deleted, must not open the catalog to everybody.
const ONLY: &str = "is_closed";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "매장")
        .field("name", text("이름").required().tracked())
        .field(
            "company_id",
            many2one("파는 회사", company::MODEL)
                .required()
                .on_delete_restrict()
                .default(my_company()),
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
                .help("끄면 들어온 주문을 담당자가 확정합니다. 켜도 단가가 0인 품목이 있으면 담당자를 기다립니다."),
        )
        .field(
            "active",
            boolean("사용")
                .default(true)
                .tracked()
                .help("끄면 이 매장의 고객은 아무도 들어오지 못합니다."),
        )
        .field("catalog_ids", one2many("상품 묶음", CATALOG, "site_id"))
        .order("name, id")
        .unique(&["company_id", "name"], "'이름'이 같은 매장이 이미 있습니다.")
        .on_change(&["company_id"], keep_company)
        .logged()
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.model(CATALOG, "상품 묶음")
        .field("name", text("이름").required().tracked())
        .field(
            "site_id",
            many2one("매장", MODEL)
                .required()
                .on_delete_cascade()
                .tracked(),
        )
        .field(
            "company_id",
            related("파는 회사", "site_id.company_id").stored(),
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
                .help("끄고 옆을 비우면 이 매장의 모든 고객이 봅니다."),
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

fn keep_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.count(crate::member::MODEL, field("site_id").eq(*id))? > 0 {
            return Err(crate::refuse(
                "고객의 계정이 있는 매장은 파는 회사를 바꿀 수 없습니다. 매장을 새로 만드십시오.",
            ));
        }
    }
    Ok(())
}

/// The products that this customer may see and order in the shop.
pub(crate) fn visible(tx: &mut Tx, site: i64, company: i64, customer: i64) -> Res<Domain> {
    let for_all = field(ONLY).eq(false).and(field("partner_ids").is_empty());
    let open = field("site_id")
        .eq(site)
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
