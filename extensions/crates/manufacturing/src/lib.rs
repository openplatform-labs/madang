//! Single-step manufacture from a work order.

pub mod demo;

use app_stock::{complete, location, moves, plan, transfer, value, warehouse};
use app_valuation::COUNTER as MOVE_COUNTER;
use mbase::{Date, Dec, Error, Res};
use mkernel::*;
use mui::{
    AskedRow, DialogView, FormView, ListView, Module, Param, Screens, Section, Step, no_screens,
};

pub const BOM: &str = "manufacturing.bom";
pub const WORK: &str = "manufacturing.work";
pub const USER: &str = "manufacturing.user";
pub const MANAGER: &str = "manufacturing.manager";
pub const WORK_LINK: &str = "manufacturing_work_id";
pub const COUNTER: &str = "clearing_account_id";
pub const REVIEW: &str = "review_completion";
pub const FINISH: &str = "finish";
pub const CANCEL: &str = "cancel";
pub const KIND: &str = "manufacturing";
pub const CLEARING_SEED: &str = "manufacturing.clearing";
const WORKSHOP: &str = "manufacturing.workshop";
const DIALOG: &str = "manufacturing.review_completion";
const PRODUCT: &str = "product.product";

pub const MODULE: Module = Module {
    models: register,
    screens,
    admin: no_screens,
};

fn register(b: &mut Builder) -> Res<()> {
    b.group(USER, "제조 담당", &[app_stock::USER]);
    b.group(MANAGER, "제조 관리자", &[USER]);
    for model in [location::MODEL, value::MODEL] {
        b.extend(model)
            .change("kind", |kind| kind.add_options(&[(KIND, "제조")]))
            .done()?;
    }
    b.seed(seed);
    b.extend("account.account")
        .permit(MANAGER, "r", clearing_accounts())
        .done()?;
    b.model(BOM, "배합표")
        .field("name", text("이름").required())
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field(
            "material_id",
            many2one("원재료", PRODUCT).required().on_delete_restrict(),
        )
        .field(
            "product_id",
            many2one("완제품", PRODUCT).required().on_delete_restrict(),
        )
        .field("material_qty", decimal("소비 수량").digits(6).required())
        .field("product_qty", decimal("생산 수량").digits(6).required())
        .field(
            COUNTER,
            many2one("제조 정산 계정", "account.account")
                .on_delete_restrict()
                .groups(&[MANAGER])
                .limit_to(clearing_accounts())
                .default_with(default_clearing),
        )
        .constraint(
            &[
                "material_id",
                "product_id",
                "material_qty",
                "product_qty",
                COUNTER,
            ],
            validate_bom,
        )
        .permit(app_stock::USER, "r", in_my_companies())
        .permit(MANAGER, "crud", in_my_companies())
        .done()?;
    let draft = field("state").eq("draft");
    b.model(WORK, "작업 지시")
        .field("name", text("이름").required())
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field(
            "bom_id",
            many2one("배합표", BOM).required().on_delete_restrict(),
        )
        .field(
            "warehouse_id",
            many2one("창고", warehouse::MODEL)
                .required()
                .default_with(warehouse::default_warehouse),
        )
        .field(
            "state",
            choice(
                "상태",
                &[("draft", "초안"), ("done", "완료"), ("cancelled", "취소")],
            )
            .default("draft")
            .readonly()
            .no_copy()
            .tracked(),
        )
        .field("done_date", date("완료일").readonly().no_copy())
        .field(
            "transfer_ids",
            one2many("입출고", transfer::MODEL, WORK_LINK),
        )
        .permit(app_stock::USER, "r", in_my_companies())
        .permit(USER, "crud", in_my_companies())
        .restrict("ud", draft.clone())
        .constraint(&["state"], validate_done)
        .action(
            Action::new(REVIEW, "완료", review)
                .visible_when(draft.clone())
                .groups(&[USER]),
        )
        .action(
            Action::new(FINISH, "이대로 완료", finish)
                .visible_when(draft.clone())
                .groups(&[USER]),
        )
        .action(
            Action::new(CANCEL, "취소", cancel)
                .visible_when(draft)
                .groups(&[USER]),
        )
        .done()?;
    for model in [transfer::MODEL, moves::MODEL] {
        b.extend(model)
            .field(
                WORK_LINK,
                many2one("작업 지시", WORK)
                    .on_delete_restrict()
                    .carried()
                    .readonly(),
            )
            .done()?;
    }
    b.extend(moves::MODEL).on_create(reject_returns).done()?;
    Ok(())
}

fn seed(tx: &mut Tx) -> Res<()> {
    tx.seed(
        WORKSHOP,
        location::MODEL,
        vals! { "name" => "제조 작업장", "kind" => KIND, "company_id" => Value::Null },
    )?;
    tx.seed(CLEARING_SEED, "account.account", vals! { "code" => "MFG-CLR", "name" => "제조 정산", "type" => "current_asset", "company_id" => Value::Null })?;
    Ok(())
}

fn default_clearing(tx: &mut Tx) -> Res<Value> {
    Ok(Value::Ref(tx.xid(CLEARING_SEED)?))
}

fn clearing_accounts() -> Domain {
    field("type")
        .eq("current_asset")
        .and(field("company_id").is_empty().or(in_my_companies()))
}

fn invalid(message: &str) -> Error {
    Error::Invalid(message.to_string())
}

fn required_link(tx: &mut Tx, model: &str, id: i64, key: &str) -> Res<i64> {
    tx.link(model, id, key)?
        .ok_or_else(|| invalid("회사, 창고, 배합표와 상품의 설정을 확인하십시오."))
}

fn validate_goods(tx: &mut Tx, goods: i64) -> Res<()> {
    if !tx.flag(PRODUCT, goods, "is_stocked")? || tx.text(PRODUCT, goods, "tracking")? != "none" {
        return Err(invalid(
            "로트나 일련번호 없이 재고를 관리하는 상품을 고르십시오.",
        ));
    }
    Ok(())
}

fn validate_bom(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let material = required_link(tx, BOM, *id, "material_id")?;
        let product = required_link(tx, BOM, *id, "product_id")?;
        validate_goods(tx, material)?;
        validate_goods(tx, product)?;
        if material == product
            || tx.dec(BOM, *id, "material_qty")? <= Dec::ZERO
            || tx.dec(BOM, *id, "product_qty")? <= Dec::ZERO
        {
            return Err(invalid(
                "서로 다른 상품과 0보다 큰 소비·생산 수량을 입력하십시오.",
            ));
        }
        if let Some(account) = tx.link(BOM, *id, COUNTER)? {
            let company = tx.link(BOM, *id, "company_id")?;
            let account_company = tx.link("account.account", account, "company_id")?;
            if tx.text("account.account", account, "type")? != "current_asset"
                || (account_company.is_some() && account_company != company)
            {
                return Err(invalid(
                    "배합표의 회사에서 쓸 수 있는 유동자산 정산 계정을 고르십시오.",
                ));
            }
        }
    }
    Ok(())
}

fn validate_done(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(WORK, *id, "state")? == "done"
            && (tx.date(WORK, *id, "done_date")?.is_none()
                || tx.links(WORK, *id, "transfer_ids")?.len() != 2)
        {
            return Err(invalid(
                "작업 지시의 완료 행동으로 소비와 생산을 함께 처리하십시오.",
            ));
        }
    }
    Ok(())
}

fn reject_returns(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(original) = tx.link(moves::MODEL, *id, "return_of_id")?
            && tx.link(moves::MODEL, original, WORK_LINK)?.is_some()
        {
            return Err(invalid("제조 입출고는 반품할 수 없습니다."));
        }
    }
    Ok(())
}

fn single(ids: &[i64]) -> Res<i64> {
    match ids {
        [id] => Ok(*id),
        _ => Err(invalid("작업 지시를 한 건씩 처리하십시오.")),
    }
}

#[derive(PartialEq)]
struct Review {
    work: i64,
    bom: i64,
    company: i64,
    warehouse: i64,
    material: i64,
    product: i64,
    material_unit: i64,
    product_unit: i64,
    used: Dec,
    made: Dec,
    date: Date,
}

impl Review {
    fn read(tx: &mut Tx, work: i64) -> Res<Self> {
        let bom = required_link(tx, WORK, work, "bom_id")?;
        let company = required_link(tx, WORK, work, "company_id")?;
        let warehouse = required_link(tx, WORK, work, "warehouse_id")?;
        if required_link(tx, BOM, bom, "company_id")? != company
            || required_link(tx, warehouse::MODEL, warehouse, "company_id")? != company
        {
            return Err(invalid(
                "작업 지시와 같은 회사의 배합표와 창고를 고르십시오.",
            ));
        }
        let material = required_link(tx, BOM, bom, "material_id")?;
        let product = required_link(tx, BOM, bom, "product_id")?;
        Ok(Self {
            work,
            bom,
            company,
            warehouse,
            material,
            product,
            material_unit: required_link(tx, PRODUCT, material, "unit_id")?,
            product_unit: required_link(tx, PRODUCT, product, "unit_id")?,
            used: tx.dec(BOM, bom, "material_qty")?,
            made: tx.dec(BOM, bom, "product_qty")?,
            date: tx.today(),
        })
    }

    fn args(&self) -> Vals {
        vals! {
            "reviewed_work" => self.work, "reviewed_bom" => self.bom,
            "reviewed_company" => self.company, "reviewed_warehouse" => self.warehouse,
            "reviewed_material" => self.material, "reviewed_product" => self.product,
            "reviewed_material_unit" => self.material_unit, "reviewed_product_unit" => self.product_unit,
            "reviewed_used" => self.used, "reviewed_made" => self.made, "reviewed_date" => self.date,
        }
    }

    fn from_args(args: &Vals) -> Res<Self> {
        let missing = |_| invalid("먼저 완료 내용을 검토하십시오.");
        Ok(Self {
            work: args.int("reviewed_work").map_err(missing)?,
            bom: args.int("reviewed_bom").map_err(missing)?,
            company: args.int("reviewed_company").map_err(missing)?,
            warehouse: args.int("reviewed_warehouse").map_err(missing)?,
            material: args.int("reviewed_material").map_err(missing)?,
            product: args.int("reviewed_product").map_err(missing)?,
            material_unit: args.int("reviewed_material_unit").map_err(missing)?,
            product_unit: args.int("reviewed_product_unit").map_err(missing)?,
            used: args.dec("reviewed_used").map_err(missing)?,
            made: args.dec("reviewed_made").map_err(missing)?,
            date: args.date("reviewed_date").map_err(missing)?,
        })
    }
}

fn review(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let current = Review::read(tx, single(ids)?)?;
    Ok(Outcome::Dialog {
        name: DIALOG.to_string(),
        args: current.args(),
    })
}

fn review_row(
    tx: &mut Tx,
    review: &Review,
    label: &str,
    goods: i64,
    quantity: Dec,
    unit: i64,
) -> Res<AskedRow> {
    let name = tx.name_of(PRODUCT, goods)?;
    let unit = tx.name_of(app_base::unit::MODEL, unit)?;
    let warehouse = tx.name_of(warehouse::MODEL, review.warehouse)?;
    let date = review.date.to_string();
    let cells = vals! { "operation" => label, "goods" => name, "quantity" => format!("{quantity} {unit}"),
    "warehouse" => warehouse, "date" => date };
    Ok(AskedRow::new(goods, cells))
}

fn show_review(tx: &mut Tx, _: &[i64], args: &Vals) -> Res<Vals> {
    let review = Review::from_args(args)?;
    let raw = review_row(
        tx,
        &review,
        "소비",
        review.material,
        review.used,
        review.material_unit,
    )?;
    let product = review_row(
        tx,
        &review,
        "생산",
        review.product,
        review.made,
        review.product_unit,
    )?;
    Ok(vals! { "work_review" => vec![raw.cmd(), product.cmd()] })
}

fn finish(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let reviewed = Review::from_args(args)?;
    let current = Review::read(tx, single(ids)?)?;
    if current != reviewed {
        return Err(invalid(
            "작업 내용이 바뀌었습니다. 작업 지시를 열어 완료 내용을 다시 검토하십시오.",
        ));
    }
    let name = tx.text(WORK, current.work, "name")?;
    tx.sudo(|tx| {
        validate_bom(tx, &[current.bom])?;
        let account = tx
            .link(BOM, current.bom, COUNTER)?
            .ok_or_else(|| invalid("배합표에서 제조 정산 계정을 지정한 뒤 완료하십시오."))?;
        let workshop = tx.xid(WORKSHOP)?;
        let consumption = move_goods(tx, &current, &name, account, workshop, None)?;
        let values = tx.links(transfer::MODEL, consumption, "value_ids")?;
        let [consumed] = values.as_slice() else {
            return Err(Error::Bug(
                "원재료의 소비 평가행이 한 건이어야 합니다.".to_string(),
            ));
        };
        let amount = tx.dec(value::MODEL, *consumed, "amount")?.neg()?;
        move_goods(tx, &current, &name, account, workshop, Some(amount))?;
        tx.write(
            WORK,
            ids,
            vals! { "state" => "done", "done_date" => current.date },
        )
    })?;
    Ok(Outcome::Notice("생산을 완료했습니다.".to_string()))
}

fn move_goods(
    tx: &mut Tx,
    work: &Review,
    name: &str,
    account: i64,
    workshop: i64,
    amount: Option<Dec>,
) -> Res<i64> {
    let mut set = vals! { WORK_LINK => work.work, MOVE_COUNTER => account };
    let (kind, endpoint, goods, quantity, unit) = if let Some(amount) = amount {
        value::give(&mut set, amount);
        (
            transfer::Kind::In,
            "source_id",
            work.product,
            work.made,
            work.product_unit,
        )
    } else {
        (
            transfer::Kind::Out,
            "target_id",
            work.material,
            work.used,
            work.material_unit,
        )
    };
    let request = plan::Plan {
        kind,
        warehouse: work.warehouse,
        partner: None,
        date: work.date,
        origin: name.to_string(),
        set: vals! { endpoint => workshop, WORK_LINK => work.work },
        wants: vec![plan::Want {
            product: goods,
            quantity,
            unit,
            set,
        }],
    };
    let transfer = plan::create(tx, &request)?
        .ok_or_else(|| invalid("배합표에 재고를 관리하는 상품을 지정하십시오."))?;
    complete::complete(tx, transfer, work.date)?;
    let movements = tx.links(transfer::MODEL, transfer, "move_ids")?;
    let [movement] = movements.as_slice() else {
        return Err(Error::Bug(
            "제조 입출고의 품목이 한 건이어야 합니다.".to_string(),
        ));
    };
    if tx.dec(moves::MODEL, *movement, "done")? != quantity {
        return Err(invalid(
            "상품의 재고 단위로 처리할 수 있는 수량을 배합표에 입력하십시오.",
        ));
    }
    Ok(transfer)
}

fn cancel(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = single(ids)?;
    tx.text(WORK, id, "state")?;
    tx.sudo(|tx| tx.set(WORK, id, "state", "cancelled"))?;
    Ok(Outcome::Done)
}

fn screens(s: &mut Screens) {
    s.stage_group("stock", "manufacturing", "제조");
    s.list(
        ListView::new(WORK, "작업 지시")
            .stage("manufacturing")
            .columns(&["name", "bom_id", "warehouse_id", "state", "done_date"])
            .new_button("새 작업 지시"),
    );
    s.list(
        ListView::new(BOM, "배합표")
            .stage("manufacturing")
            .columns(&[
                "name",
                "material_id",
                "material_qty",
                "product_id",
                "product_qty",
            ])
            .new_button("새 배합표"),
    );
    s.form(
        FormView::new(BOM).section(Section::new("main", "배합").fields(&[
            "name",
            "company_id",
            "material_id",
            "material_qty",
            "product_id",
            "product_qty",
            COUNTER,
        ])),
    );
    s.form(
        FormView::new(WORK)
            .track("state", &["cancelled"])
            .facts(&["done_date"])
            .next(REVIEW)
            .hide(FINISH)
            .locked_when(field("state").ne("draft"))
            .step(Step::this("work", "작업 지시"))
            .step(Step::new("transfers", "입출고", "transfer_ids"))
            .step(Step::new(
                "journals",
                "전표",
                "transfer_ids.value_ids.entry_id",
            ))
            .section(Section::new("main", "작업 지시").fields(&[
                "name",
                "company_id",
                "bom_id",
                "warehouse_id",
            ])),
    );
    s.change_form(transfer::MODEL, |form| {
        form.step(Step::new("manufacturing_work", "작업 지시", WORK_LINK))
    });
    s.dialog(
        DialogView::new(DIALOG, "완료할 작업을 검토하십시오", WORK)
            .param(Param::table(
                "work_review",
                "소비와 생산",
                vec![
                    Param::text("operation", "구분").readonly(),
                    Param::text("goods", "상품").readonly(),
                    Param::text("quantity", "수량").readonly(),
                    Param::text("warehouse", "창고").readonly(),
                    Param::text("date", "완료일").readonly(),
                ],
            ))
            .prefill(show_review)
            .run(FINISH, "이대로 완료"),
    );
}
