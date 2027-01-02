//! The modules that come with Madang, and the invented company that shows them.

use mbase::Res;
use mkernel::{Builder, Tx};
use mpackage::manage::Builtin;
use mui::Module;

/// Each module after those that it builds on. It is the order in which they are declared, make their first records, and
/// stand on the rail. A module from elsewhere goes behind them.
pub const MODULES: &[Module] = &[
    app_base::MODULE,
    app_hr::MODULE,
    app_crm::MODULE,
    app_stock::MODULE,
    app_account::MODULE,
    app_sale::MODULE,
    app_commerce::MODULE,
    app_purchase::MODULE,
    app_valuation::MODULE,
    app_job::MODULE,
    app_segment::MODULE,
    mpackage::manage::MODULE,
];

/// A module of these, for those who come after it.
struct Mark {
    /// How a module from a file names it.
    name: &'static str,
    label: &'static str,
    summary: &'static str,
    /// A model and a field that are there only with it.
    sign: (&'static str, &'static str),
}

const fn mark(
    name: &'static str,
    label: &'static str,
    summary: &'static str,
    sign: (&'static str, &'static str),
) -> Mark {
    Mark {
        name,
        label,
        summary,
        sign,
    }
}

const MARKS: &[Mark] = &[
    mark(
        "app_base",
        "기준 정보",
        "회사, 사용자, 거래처, 상품, 단위와 환율",
        ("res.company", "name"),
    ),
    mark(
        "app_hr",
        "사원",
        "사원과 부서, 밖의 명부와 맞추기",
        ("hr.employee", "name"),
    ),
    mark(
        "app_crm",
        "영업 기회",
        "문의부터 수주까지의 단계",
        ("crm.lead", "name"),
    ),
    mark(
        "app_stock",
        "재고",
        "창고와 입출고, 로트와 일련번호",
        ("stock.transfer", "name"),
    ),
    mark(
        "app_account",
        "회계",
        "전표, 청구서, 수금과 지급",
        ("account.move", "name"),
    ),
    mark(
        "app_sale",
        "판매",
        "견적과 주문, 출고와 청구",
        ("sale.order", "name"),
    ),
    mark(
        "app_commerce",
        "고객 창구",
        "고객사가 직접 보고 주문하기",
        ("commerce.member", "email"),
    ),
    mark(
        "app_purchase",
        "구매",
        "발주와 입고, 매입 청구",
        ("purchase.order", "name"),
    ),
    mark(
        "app_valuation",
        "재고 금액",
        "입출고의 금액을 장부에 적기",
        ("product.category", "stock_worth"),
    ),
    mark(
        "app_job",
        "수주 프로젝트",
        "수주한 일의 작업, 작업마다의 약정과 실적",
        ("job.job", "name"),
    ),
    mark(
        "app_segment",
        "부문",
        "장부의 줄마다 어느 사업부의 손익인지",
        ("segment.segment", "name"),
    ),
];

/// Those of `MODULES` that are among these. A program may leave some of them out.
fn marks_of(modules: &[Module]) -> Res<Vec<&'static Mark>> {
    let registry = mui::declare_models(modules, |_: &mut Builder| Ok(()))?;
    let there = MARKS
        .iter()
        .filter(|mark| registry.field(mark.sign.0, mark.sign.1).is_ok());
    Ok(there.collect())
}

pub fn names_of(modules: &[Module]) -> Res<Vec<&'static str>> {
    Ok(marks_of(modules)?.iter().map(|mark| mark.name).collect())
}

/// The same for the page of the modules.
pub fn builtins(modules: &[Module]) -> Res<Vec<Builtin>> {
    let marks = marks_of(modules)?;
    let told = marks.iter().map(|mark| Builtin {
        name: mark.name,
        label: mark.label,
        summary: mark.summary,
    });
    Ok(told.collect())
}

/// The invented company, in the same order. Only its people come last, since each demo makes accounts of its own.
pub fn load_demo(tx: &mut Tx) -> Res<()> {
    app_base::demo::load(tx)?;
    app_crm::demo::load(tx)?;
    app_stock::demo::load(tx)?;
    app_account::demo::load(tx)?;
    app_sale::demo::load(tx)?;
    app_purchase::demo::load(tx)?;
    app_valuation::demo::load(tx)?;
    app_job::demo::load(tx)?;
    app_hr::demo::load(tx)
}
