//! Approval before confirming an order for a designated customer.

use mbase::{Dec, Error, Res};
use mkernel::{
    Action, Builder, Outcome, Tx, Vals, Value, boolean, datetime, field, many2one, money, vals,
};
use mui::{AskedRow, DialogView, Item, Module, Param, Screens, Section, format, no_screens};

pub const PARTNER: &str = "res.partner";
pub const ORDER: &str = "sale.order";
pub const REQUIRED: &str = "approval_required";
pub const APPROVED_BY: &str = "approved_by_id";
pub const APPROVED_AT: &str = "approved_at";
pub const APPROVED_PARTNER: &str = "approved_partner_id";
pub const APPROVED_CURRENCY: &str = "approved_currency_id";
pub const APPROVED_TOTAL: &str = "approved_total";
pub const APPROVE: &str = "approve";
pub const REVIEW_APPROVAL: &str = "review_approval";

const DIALOG: &str = "approval.review";
const LIMIT_DIALOG: &str = "approval.review_limit";
const REVIEW_LIMIT: &str = "review_limit";
const APPROVE_LIMIT: &str = "approve_limit";
const CURRENCY: &str = "res.currency";
const NEEDS_APPROVAL: &str = "needs_approval";
const REQUIRED_FOR_ORDER: &str = "commercial_id.approval_required";
const MANAGERS: &[&str] = &["sales.manager"];
const MISSING_REVIEW: &str = "먼저 승인할 견적을 확인하십시오.";
const STALE_REVIEW: &str =
    "견적이 바뀌었습니다. 견적을 다시 열어 거래처, 통화와 합계를 확인한 뒤 승인하십시오.";
const NEED_APPROVAL: &str =
    "승인이 필요합니다. 영업 관리자에게 현재 견적의 승인을 요청한 뒤 주문을 확정하십시오.";
const OVER_LIMIT: &str =
    "승인 한도를 넘습니다. 영업 관리자에게 주문의 새 한도 승인을 요청하십시오.";

pub const MODULE: Module = Module {
    models: register,
    screens,
    admin: no_screens,
};

fn register(builder: &mut Builder) -> Res<()> {
    let can_review = field("state")
        .is_in(["draft", "sent"])
        .and(field(REQUIRED_FOR_ORDER).eq(true));
    let can_raise_limit = field("state")
        .eq("confirmed")
        .and(field(REQUIRED_FOR_ORDER).eq(true))
        .and(field(APPROVED_BY).is_set());
    builder
        .extend(PARTNER)
        .field(REQUIRED, boolean("승인 필요").tracked())
        .done()?;
    builder
        .extend(ORDER)
        .field(
            APPROVED_BY,
            many2one("승인자", "res.users")
                .readonly()
                .no_copy()
                .tracked(),
        )
        .field(
            APPROVED_AT,
            datetime("승인 시각").readonly().no_copy().tracked(),
        )
        .field(
            APPROVED_PARTNER,
            many2one("승인 대표 거래처", PARTNER)
                .on_delete_restrict()
                .readonly()
                .no_copy()
                .tracked(),
        )
        .field(
            APPROVED_CURRENCY,
            many2one("승인 통화", CURRENCY)
                .readonly()
                .no_copy()
                .tracked(),
        )
        .field(
            APPROVED_TOTAL,
            money("승인 합계", APPROVED_CURRENCY)
                .readonly()
                .no_copy()
                .tracked(),
        )
        .field(
            NEEDS_APPROVAL,
            boolean("승인 대기").compute(
                compute_needs_approval,
                &[
                    REQUIRED_FOR_ORDER,
                    APPROVED_BY,
                    APPROVED_AT,
                    APPROVED_PARTNER,
                    APPROVED_CURRENCY,
                    APPROVED_TOTAL,
                    "commercial_id",
                    "currency_id",
                    "total",
                ],
            ),
        )
        .action(
            Action::new(REVIEW_APPROVAL, "승인", review)
                .visible_when(can_review.clone())
                .groups(MANAGERS),
        )
        .action(
            Action::new(APPROVE, "승인", approve)
                .visible_when(can_review)
                .groups(MANAGERS),
        )
        .action(
            Action::new(REVIEW_LIMIT, "승인 한도 올리기", review_limit)
                .visible_when(can_raise_limit.clone())
                .groups(MANAGERS),
        )
        .action(
            Action::new(APPROVE_LIMIT, "새 한도 승인", approve_limit)
                .visible_when(can_raise_limit)
                .groups(MANAGERS),
        )
        .on_change(&["state"], check_transition)
        .constraint(&["total"], check_confirmed_total)
        .done()
}

fn screens(s: &mut Screens) {
    s.change_form(PARTNER, |form| {
        form.change_section("main", |main| {
            main.item(Item::new(REQUIRED).when(field("parent_id").is_empty()))
        })
    });
    s.change_form(ORDER, |form| {
        form.hide(APPROVE)
            .hide(APPROVE_LIMIT)
            .after("confirm")
            .next_when(REVIEW_APPROVAL, field(NEEDS_APPROVAL).eq(true))
            .after("more")
            .section(
                Section::new("approval_record", "승인 기록")
                    .when(field(APPROVED_BY).is_set())
                    .fields(&[
                        APPROVED_BY,
                        APPROVED_AT,
                        APPROVED_PARTNER,
                        APPROVED_CURRENCY,
                        APPROVED_TOTAL,
                    ]),
            )
    });
    s.dialog(
        DialogView::new(LIMIT_DIALOG, "확정 주문의 승인 한도 올리기", ORDER)
            .note("현재 주문과 다른 금액을 허용하려면 같은 통화로 새 상한을 입력하십시오.")
            .param(review_table("현재 주문"))
            .param(Param::number("new_limit", "새 승인 한도", 6))
            .prefill(show_review)
            .run(APPROVE_LIMIT, "새 한도 승인"),
    );
    s.dialog(
        DialogView::new(DIALOG, "승인할 견적을 확인하십시오", ORDER)
            .note("아래 거래처, 통화와 합계를 확인한 뒤 승인하십시오.")
            .param(review_table("승인할 내용"))
            .prefill(show_review)
            .run(APPROVE, "이 견적 승인"),
    );
}

fn review_table(title: &str) -> Param {
    Param::table(
        "quote_review",
        title,
        vec![
            Param::text("customer", "고객").readonly(),
            Param::text("representative", "대표 거래처").readonly(),
            Param::text("currency", "통화").readonly(),
            Param::text("total", "합계").readonly(),
        ],
    )
}

#[derive(PartialEq)]
struct Quote {
    id: i64,
    customer: i64,
    representative: i64,
    currency: i64,
    total: Dec,
}

impl Quote {
    fn read(tx: &mut Tx, id: i64) -> Res<Self> {
        let customer = tx.link(ORDER, id, "partner_id")?;
        let representative = tx.link(ORDER, id, "commercial_id")?;
        let currency = tx.link(ORDER, id, "currency_id")?;
        let (Some(customer), Some(representative), Some(currency)) =
            (customer, representative, currency)
        else {
            return Err(Error::Invalid(
                "견적의 거래처와 통화를 먼저 입력하십시오.".to_string(),
            ));
        };
        Ok(Self {
            id,
            customer,
            representative,
            currency,
            total: tx.dec(ORDER, id, "total")?,
        })
    }

    fn from_args(args: &Vals) -> Res<Self> {
        let missing = |_| Error::Invalid(MISSING_REVIEW.to_string());
        Ok(Self {
            id: args.int("reviewed_order").map_err(missing)?,
            customer: args.link("reviewed_customer").map_err(missing)?,
            representative: args.link("reviewed_representative").map_err(missing)?,
            currency: args.link("reviewed_currency").map_err(missing)?,
            total: args.dec("reviewed_total").map_err(missing)?,
        })
    }
}

fn one(ids: &[i64]) -> Res<i64> {
    match ids {
        [id] => Ok(*id),
        _ => Err(Error::Invalid("견적은 한 건씩 승인하십시오.".to_string())),
    }
}

fn review(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    review_dialog(tx, ids, DIALOG)
}

fn review_limit(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    review_dialog(tx, ids, LIMIT_DIALOG)
}

fn review_dialog(tx: &mut Tx, ids: &[i64], dialog: &str) -> Res<Outcome> {
    let quote = Quote::read(tx, one(ids)?)?;
    // The dialog keeps these arguments. Its display table is separate and is never used to approve.
    let args = vals! {
        "reviewed_order" => quote.id, "reviewed_customer" => quote.customer,
        "reviewed_representative" => quote.representative, "reviewed_currency" => quote.currency,
        "reviewed_total" => quote.total,
        "reviewed_limit" => tx.dec(ORDER, quote.id, APPROVED_TOTAL)?,
        "reviewed_total_text" => format::text(tx, ORDER, quote.id, "total")?,
    };
    Ok(Outcome::Dialog {
        name: dialog.to_string(),
        args,
    })
}

fn show_review(tx: &mut Tx, _: &[i64], args: &Vals) -> Res<Vals> {
    let quote = Quote::from_args(args)?;
    let cells = vals! {
        "customer" => tx.name_of(PARTNER, quote.customer)?,
        "representative" => tx.name_of(PARTNER, quote.representative)?,
        "currency" => tx.name_of(CURRENCY, quote.currency)?, "total" => args.text("reviewed_total_text"),
    };
    Ok(vals! { "quote_review" => vec![AskedRow::new(quote.id, cells).cmd()] })
}

fn approve(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let reviewed = Quote::from_args(args)?;
    let current = Quote::read(tx, one(ids)?)?;
    if reviewed != current {
        return Err(Error::Invalid(STALE_REVIEW.to_string()));
    }
    save_approval(tx, &current, current.total)?;
    Ok(Outcome::Notice("견적을 승인했습니다.".to_string()))
}

fn approve_limit(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let reviewed = Quote::from_args(args)?;
    let current = Quote::read(tx, one(ids)?)?;
    let limit = tx.dec(ORDER, current.id, APPROVED_TOTAL)?;
    if reviewed != current || args.dec("reviewed_limit")? != limit {
        return Err(Error::Invalid(
            "주문이나 승인 한도가 바뀌었습니다. 다시 열어 확인하십시오.".to_string(),
        ));
    }
    let new_limit = args.dec("new_limit")?;
    if new_limit <= limit || new_limit < current.total {
        return Err(Error::Invalid(
            "현재 주문 합계 이상이고 기존 승인 한도보다 큰 금액을 입력하십시오.".to_string(),
        ));
    }
    save_approval(tx, &current, new_limit)?;
    Ok(Outcome::Notice("새 승인 한도를 기록했습니다.".to_string()))
}

fn save_approval(tx: &mut Tx, quote: &Quote, total: Dec) -> Res<()> {
    tx.write(
        ORDER,
        &[quote.id],
        vals! {
            APPROVED_BY => tx.uid(), APPROVED_AT => tx.now(),
            APPROVED_PARTNER => quote.representative, APPROVED_CURRENCY => quote.currency,
            APPROVED_TOTAL => total,
        },
    )
}

fn check_confirmed_total(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(ORDER, *id, "state")? == "confirmed"
            && tx.flag(ORDER, *id, REQUIRED_FOR_ORDER)?
            && tx.link(ORDER, *id, APPROVED_BY)?.is_some()
            && tx.dec(ORDER, *id, "total")? > tx.dec(ORDER, *id, APPROVED_TOTAL)?
        {
            return Err(Error::Invalid(OVER_LIMIT.to_string()));
        }
    }
    Ok(())
}

fn check_transition(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(ORDER, *id, "state")?;
        if state == "cancelled" {
            tx.write(
                ORDER,
                &[*id],
                vals! {
                    APPROVED_BY => Value::Null, APPROVED_AT => Value::Null,
                    APPROVED_PARTNER => Value::Null, APPROVED_CURRENCY => Value::Null,
                    APPROVED_TOTAL => Value::Null,
                },
            )?;
        } else if state == "confirmed" && needs_approval(tx, *id)? {
            return Err(Error::Invalid(NEED_APPROVAL.to_string()));
        }
    }
    Ok(())
}

fn compute_needs_approval(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let pending = needs_approval(tx, *id)?;
        tx.assign(ORDER, *id, NEEDS_APPROVAL, pending)?;
    }
    Ok(())
}

fn needs_approval(tx: &mut Tx, id: i64) -> Res<bool> {
    Ok(tx.flag(ORDER, id, REQUIRED_FOR_ORDER)?
        && (tx.link(ORDER, id, APPROVED_BY)?.is_none()
            || tx.datetime(ORDER, id, APPROVED_AT)?.is_none()
            || tx.link(ORDER, id, APPROVED_PARTNER)? != tx.link(ORDER, id, "commercial_id")?
            || tx.link(ORDER, id, APPROVED_CURRENCY)? != tx.link(ORDER, id, "currency_id")?
            || tx.dec(ORDER, id, "total")? > tx.dec(ORDER, id, APPROVED_TOTAL)?))
}
