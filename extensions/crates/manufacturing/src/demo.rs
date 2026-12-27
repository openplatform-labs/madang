//! A made-up workshop to try the module with: a recipe, rubber in stock, and three people.

use app_stock::{complete, plan, transfer, warehouse};
use mbase::{Dec, Error, Res};
use mkernel::{Tx, field, vals};

/// Comes after the data of the standard modules, once.
pub fn load(tx: &mut Tx) -> Res<()> {
    let company = tx.xid("base.company")?;
    let kg = tx.xid("base.unit/kg")?;
    let each = tx.xid("base.unit/piece")?;
    let material = tx.seed(
        "manufacturing.demo.raw",
        "product.product",
        vals! { "name" => "고무 원료", "is_stocked" => true, "unit_id" => kg },
    )?;
    let product = tx.seed(
        "manufacturing.demo.finished",
        "product.product",
        vals! { "name" => "고무 패드", "is_stocked" => true, "unit_id" => each },
    )?;
    tx.seed("manufacturing.demo.bom", crate::BOM,
        vals! { "name" => "고무 패드 배합표", "company_id" => company,
            "material_id" => material, "material_qty" => 6, "product_id" => product, "product_qty" => 3 })?;

    // The demo starts with an ordinary purchase receipt for raw material. Work orders use the workshop.
    let want = vals! { "unit_cost" => 1250 };
    let date = tx.today();
    let receipt = plan::Plan {
        kind: transfer::Kind::In,
        warehouse: warehouse::of_company(tx, company)?,
        partner: None,
        date,
        origin: "가상 고무 배합소 M-01 기초 재고".to_string(),
        set: mkernel::Vals::new(),
        wants: vec![plan::Want {
            product: material,
            quantity: Dec::from(12),
            unit: kg,
            set: want,
        }],
    };
    let id = plan::create(tx, &receipt)?
        .ok_or_else(|| Error::Bug("제조 체험용 원재료 입고가 없습니다.".to_string()))?;
    complete::complete(tx, id, date)?;
    demo_user(tx, "maker", "제조 시험 담당", &[crate::USER])?;
    demo_user(tx, "factory_manager", "제조 시험 관리자", &[crate::MANAGER])?;
    demo_user(
        tx,
        "factory_reader",
        "제조 장부 조회",
        &[app_stock::USER, app_account::READER],
    )
}

fn demo_user(tx: &mut Tx, login: &str, name: &str, codes: &[&str]) -> Res<()> {
    let groups = tx.search(
        "res.groups",
        field("code").is_in(
            codes
                .iter()
                .map(|code| code.to_string())
                .collect::<Vec<String>>(),
        ),
    )?;
    if groups.len() != codes.len() {
        return Err(Error::Bug("제조 시험 권한을 찾지 못했습니다.".to_string()));
    }
    tx.seed(
        &format!("manufacturing.demo.{login}"),
        "res.users",
        vals! {
            "login" => login, "name" => name, "group_ids" => groups,
        },
    )?;
    Ok(())
}
