//! The screens of the projects, and the element on the lines of the other documents.

mod budget;
mod claim;
mod outlook;
mod time;
mod work;

pub(crate) use budget::admin;

use crate::axis::OF;
use crate::{MANAGER, OWNER, USER, cost, job, kind, site};
use app_account::entry;
use app_purchase::{bill, order};
use app_stock::{transfer, warehouse};
use mkernel::{Domain, field, me};
use mui::*;

/// On the rail of `app_base`.
const STAGE: &str = "job";
const SETUP: &str = "job.setup";

pub(crate) fn screens(s: &mut Screens) {
    s.stage_group("base", SETUP, "수주 프로젝트 설정");
    s.button(job::MODEL, "issue", Button::new().icon(Icon::Truck));
    s.button(
        job::MODEL,
        "plan",
        Button::new().label_when(field("budget_ids.state").eq("approved"), "예산 바꾸기"),
    );
    s.button(job::MODEL, "finish", Button::new().icon(Icon::Check));
    jobs(s);
    work::screens(s);
    costs(s);
    budget::screens(s);
    claim::screens(s);
    outlook::screens(s);
    time::screens(s);
    kinds(s);
    dialogs(s);
    documents(s);
}

fn jobs(s: &mut Screens) {
    s.list(
        ListView::new(job::MODEL, "수주 프로젝트")
            .stage(STAGE)
            .groups(&[USER])
            .columns(&["code", "name", "partner_id", "user_id"])
            .column(Column::new("date").hide_narrow())
            .column(Column::new("due").due_while(field("state").eq(job::OPEN)))
            .columns(&["state"])
            .facet_each("state")
            .facet(Facet::new("mine", "내가 책임자", field("user_id").eq(me())))
            .selected(&["state:open"])
            .group_by(&["user_id", "partner_id", "state"])
            .new_button("새 수주 프로젝트")
            .empty("프로젝트가 없습니다. 맡은 일을 프로젝트로 만들고 작업을 나누십시오."),
    );
    s.form(
        FormView::new(job::MODEL)
            .title("name")
            .track("state", &[])
            .date("date")
            .fact_when("total_id.contract", field("total_id.contract").ne(0))
            .fact_when("total_id.final", field("total_id.is_foreseen").eq(true))
            .fact_when(
                "total_id.profit",
                field("total_id.is_foreseen")
                    .eq(true)
                    .and(field("total_id.contract").ne(0)),
            )
            .fact_when("total_id.percent", field("total_id.is_weighed").eq(true))
            .facts(&["code", "partner_id", "user_id", "due"])
            .fact_when("ends", field("ends").is_set())
            .locked_when(field("state").eq(job::DONE))
            .warning(
                Tone::Info,
                "준공한 프로젝트입니다. 새 문서에 이 작업을 고를 수 없습니다.",
                field("state").eq(job::DONE),
            )
            .warning(
                Tone::Bad,
                "지금 일정대로면 납기를 넘깁니다. '일정'에서 늦은 작업을 보십시오.",
                field("is_late").eq(true).and(field("state").eq(job::OPEN)),
            )
            .warning(
                Tone::Bad,
                "예상 완료 원가가 계약보다 큽니다. 이대로 끝나면 손해입니다.",
                field("total_id.profit").lt(0),
            )
            .related(Related::new(
                "work",
                "작업",
                crate::element::MODEL,
                "job_id",
            ))
            .related(Related::new(
                "budgets",
                "실행예산",
                crate::budget::MODEL,
                "job_id",
            ))
            .related(Related::new(
                "sales",
                "판매 주문",
                app_sale::order::MODEL,
                "line_ids.job_element_id.job_id",
            ))
            .related(Related::new(
                "purchases",
                "발주",
                order::MODEL,
                "line_ids.job_element_id.job_id",
            ))
            .related(Related::new(
                "claims",
                "기성 청구",
                crate::claim::MODEL,
                "job_id",
            ))
            .related(Related::new(
                "hours",
                "투입 시간",
                crate::time::MODEL,
                "element_id.job_id",
            ))
            .step(Step::this("job", "프로젝트"))
            .step(Step::new(
                "sale",
                "판매 주문",
                "element_ids.sale_line_ids.order_id",
            ))
            .step(Step::new(
                "purchase",
                "발주",
                "element_ids.purchase_line_ids.order_id",
            ))
            .step(Step::new(
                "stock",
                "입고와 투입",
                "element_ids.move_ids.transfer_id",
            ))
            .step(Step::new("claim", "기성 청구", "claim_ids"))
            .section(
                Section::new("main", "프로젝트")
                    .fields(&["name", "partner_id", "user_id", "member_ids"])
                    .fields(&["date", "due", "company_id"])
                    .item(Item::new(crate::claim::HELD).internal().groups(&[OWNER]))
                    .item(Item::new("note").wide()),
            )
            .lines(
                Lines::new("cost_ids", "작업별 원가와 예상(세금 제외)")
                    .internal()
                    .groups(&[OWNER])
                    .when(field("cost_ids").is_set())
                    .sort("place, id")
                    .column(LineField::new("number").narrow())
                    .column(LineField::new("name").wide().linked())
                    .column(LineField::new("budget").hide_zero())
                    .column(LineField::new("promised").hide_zero())
                    .column(LineField::new("kept").hide_zero())
                    .column(LineField::new("spent").hide_zero())
                    .column(LineField::new("labour").hide_zero())
                    .column(LineField::new("percent").narrow().hide_zero())
                    .column(LineField::new("earned").hide_zero())
                    .column(LineField::new("final").hide_zero())
                    .readonly(),
            )
            .lines(
                Lines::new("budget_ids", "실행예산과 변경")
                    .internal()
                    .groups(&[OWNER])
                    .when(field("budget_ids").is_set())
                    .column(LineField::new("label").wide().linked())
                    .column(LineField::new("state"))
                    .column(LineField::new("reason"))
                    .column(LineField::new("total"))
                    .column(LineField::new("approved_by_id"))
                    .readonly(),
            )
            .lines(
                Lines::new("claim_ids", "기성 청구")
                    .internal()
                    .groups(&[OWNER])
                    .when(field("claim_ids").is_set())
                    .sort("order_id, turn, id")
                    .column(LineField::new("label").wide().linked())
                    .column(LineField::new("percent").narrow())
                    .column(LineField::new("agreed"))
                    .column(LineField::new("deducted").hide_zero())
                    .column(LineField::new("held").hide_zero())
                    .column(LineField::new("receivable"))
                    .column(LineField::new("state"))
                    .column(LineField::new("invoice_state"))
                    .readonly(),
            )
            .lines(
                Lines::new("snapshot_ids", "월말 손익 기록")
                    .internal()
                    .groups(&[OWNER])
                    .when(field("snapshot_ids").is_set())
                    .column(LineField::new("label").wide().linked())
                    .column(LineField::new("percent").narrow().hide_zero())
                    .column(LineField::new("contract").hide_zero())
                    .column(LineField::new("final").hide_zero())
                    .column(LineField::new("profit").hide_zero())
                    .column(LineField::new("by_id"))
                    .readonly(),
            )
            .lines(
                Lines::new("element_ids", "작업 나누기")
                    .sort("place, id")
                    .column(LineField::new("number").narrow().readonly())
                    .column(LineField::new("name").wide())
                    .column(LineField::new("parent_id"))
                    .column(LineField::new("kind_id"))
                    .column(LineField::new("days").narrow())
                    .column(LineField::new("start_set"))
                    .column(LineField::new("starts").readonly())
                    .column(LineField::new("ends").readonly())
                    .sequence("sequence")
                    .empty("작업이 없습니다. 자재, 외주, 설치처럼 돈을 따로 볼 만큼만 나누십시오."),
            ),
    );
}

fn costs(s: &mut Screens) {
    s.list(
        ListView::new(cost::MODEL, "원가와 예상")
            .stage(STAGE)
            .groups(&[OWNER])
            .columns(&["job_id", "number", "name"])
            .column(Column::new("kind_id").hide_narrow())
            .column(Column::new("budget").hide_zero())
            .column(Column::new("promised").hide_zero())
            .column(Column::new("kept").hide_zero())
            .column(Column::new("spent").hide_zero())
            .column(Column::new("labour").hide_zero())
            .column(Column::new("left").hide_zero().hide_narrow())
            .column(Column::new("percent").hide_zero())
            .column(Column::new("earned").hide_zero().hide_narrow())
            .column(Column::new("final").hide_zero())
            .column(Column::new("profit").hide_zero())
            .mark(Tone::Bad, field("is_over").eq(true))
            .facet(Facet::new("total", "프로젝트마다", field("is_total").eq(true)).group("rows"))
            .facet(Facet::new("each", "작업마다", field("is_total").eq(false)).group("rows"))
            .facet(Facet::new("over", "예산 넘음", field("is_over").eq(true)))
            .facet(Facet::new("loss", "손해 예상", field("profit").lt(0)))
            .facet_each("state")
            .selected(&["total", "state:open"])
            .no_new_button()
            .empty("프로젝트가 없습니다."),
    );
    s.form(
        FormView::new(cost::MODEL)
            .title("name")
            .amount("쓴 돈과 쓸 돈", "known")
            .facts(&["job_id", "number", "kind_id"])
            .fact_when("final", field("is_foreseen").eq(true))
            .warning(
                Tone::Bad,
                "예산을 넘은 작업이 있습니다.",
                field("is_over").eq(true),
            )
            .section(Section::new("main", "금액(세금 제외)").fields(&[
                "budget", "promised", "kept", "spent", "labour", "known", "left",
            ]))
            .section(
                Section::new("outlook", "진척과 예상")
                    .item(Item::new("percent").when(field("is_weighed").eq(true)))
                    .item(Item::new("earned").when(field("budget").ne(0)))
                    .item(Item::new("rest").when(field("is_foreseen").eq(true)))
                    .item(Item::new("is_said").when(field("is_foreseen").eq(true)))
                    .item(Item::new("final").when(field("is_foreseen").eq(true)))
                    .item(Item::new("contract").when(field("contract").ne(0)))
                    .item(
                        Item::new("profit").when(
                            field("is_total")
                                .eq(true)
                                .and(field("is_foreseen").eq(true))
                                .and(field("contract").ne(0)),
                        ),
                    ),
            )
            .lines(
                Lines::new("order_line_ids", "발주 품목")
                    .column(LineField::new("product_id").wide())
                    .columns(&["partner_id", "quantity", "unit_id"])
                    .column(LineField::new("to_receive").hide_zero())
                    .column(LineField::new("to_bill").hide_zero())
                    .column(LineField::new("open_amount").hide_zero())
                    .columns(&["book_untaxed"])
                    .readonly()
                    .empty("확정한 발주가 없습니다."),
            )
            .lines(
                Lines::new("cost_line_ids", "실적을 이룬 전표")
                    .columns(&["date", "number"])
                    .column(LineField::new("account_id"))
                    .column(LineField::new("what").wide())
                    .columns(&["balance"])
                    .readonly()
                    .empty("전기한 비용이 없습니다."),
            ),
    );
}

fn kinds(s: &mut Screens) {
    s.list(
        ListView::new(kind::MODEL, "비목")
            .stage(SETUP)
            .groups(&[MANAGER])
            .columns(&["name", "sequence"])
            .new_button("새 비목"),
    );
    s.form(
        FormView::new(kind::MODEL)
            .section(Section::new("main", "비목").fields(&["name", "sequence", "active"])),
    );
}

fn dialogs(s: &mut Screens) {
    let columns = vec![
        Param::text("element", "작업"),
        Param::text("product", "자재"),
        Param::number("quantity", "투입할 수량", 4),
    ];
    s.dialog(
        DialogView::new("job.issue", "자재를 프로젝트로 보냅니다", job::MODEL)
            .size(DialogSize::Large)
            .note("이 프로젝트의 몫으로 받아 둔 자재입니다. 창고가 출고를 끝내면 그날의 평균 원가로 실적이 됩니다.")
            .param(Param::record("warehouse_id", "창고", warehouse::MODEL).required())
            .param(Param::table("rows", "남은 자재", columns))
            .prefill(site::rows)
            .run("issue", "출고 부탁"),
    );
}

/// Only where the company has projects.
fn works_so() -> Domain {
    field("company_id.has_jobs").eq(true)
}

fn documents(s: &mut Screens) {
    let of_order = field(bill::LINK)
        .is_set()
        .or(field("sale_line_id").is_set());
    s.change_form(app_base::partner::MODEL, |form| {
        form.related(Related::new(
            "jobs",
            "수주 프로젝트",
            job::MODEL,
            "partner_id",
        ))
    });
    s.change_form(order::MODEL, |form| {
        form.change_lines("line_ids", |lines| {
            lines
                .after("name")
                .column(LineField::new(OF).internal().when(works_so()))
        })
    });
    s.change_form(app_sale::order::MODEL, |form| {
        form.warning(
            Tone::Info,
            "기성으로 청구하는 품목이 있습니다. 그 송장은 주문이 아니라 프로젝트의 '기성 청구'에서 만듭니다.",
            field("invoice_state").is_in(["due", "claims"]).and(
                field("line_ids").any(
                    field("is_claimed")
                        .eq(true)
                        .and(field("open_amount").ne(0)),
                ),
            ),
        )
        .change_lines("line_ids", |lines| {
            lines
                .after("name")
                .column(LineField::new(OF).internal().when(works_so()))
        })
    });
    s.change_form(transfer::MODEL, |form| {
        form.change_lines("move_ids", |lines| {
            lines
                .after("product_id")
                .column(LineField::new(OF).internal().when(works_so()))
        })
    });
    s.change_form(entry::MODEL, |form| {
        form.change_lines("item_ids", |lines| {
            lines.after("account_id").column(
                LineField::new(OF)
                    .internal()
                    .readonly_when(of_order)
                    .when(works_so()),
            )
        })
        .change_lines("line_ids", |lines| {
            lines
                .after("name")
                .column(LineField::new(OF).internal().when(works_so()))
        })
    });
    s.change_list(entry::LINE, |list| {
        list.column(Column::new(OF).hide_narrow()).facet(
            Facet::new(
                "no_job",
                "작업 없는 비용",
                cost::is_cost().and(field(OF).is_empty()),
            )
            .group("job"),
        )
    });
}
