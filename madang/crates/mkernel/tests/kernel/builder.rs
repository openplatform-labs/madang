//! Mistakes in the declarations are found at start-up, all at once.

use crate::shop::{builder, refused};
use mbase::Res;
use mkernel::*;

fn idle(_: &mut Tx, _: &[i64]) -> Res<()> {
    Ok(())
}

fn problems<F: FnOnce(&mut Builder)>(declare: F) -> String {
    let mut b = builder().unwrap();
    declare(&mut b);
    refused(b.build())
}

/// The problem has to name its place and say this.
fn finds<F: FnOnce(ModelBuilder) -> ModelBuilder>(declare: F, place: &str, text: &str) {
    let mut b = builder().unwrap();
    declare(b.extend("shop.order")).done().unwrap();
    let found = refused(b.build());
    let line = found
        .lines()
        .find(|line| line.contains(place) && line.contains(text));
    assert!(line.is_some(), "no '{text}' at '{place}' in: {found}");
}

#[test]
fn the_shop_itself_is_fine() {
    let reg = builder().unwrap().build().unwrap();
    assert!(reg.has_model("shop.order"));
    let field = reg.field("shop.order", "partner_email").unwrap();
    assert!(!field.readonly && !field.stored && field.kind == Kind::Text);
    assert!(reg.field("shop.order", "total").unwrap().readonly);
    assert!(!reg.field("shop.line", "price").unwrap().readonly);
    assert!(reg.field("shop.member", "full_name").unwrap().readonly);
    // A form marks what the record behind needs, and only that record checks it.
    assert!(reg.field("shop.member", "name").unwrap().required);
    assert!(!reg.field("shop.member", "email").unwrap().required);
}

#[test]
fn broken_names_and_paths() {
    finds(
        |m| m.field("x", many2one("x", "no.model")),
        "shop.order.x",
        "no.model",
    );
    finds(
        |m| m.field("x", one2many("x", "shop.line", "nope")),
        "shop.order.x",
        "nope",
    );
    finds(
        |m| m.field("x", one2many("x", "shop.line", "product_id")),
        "shop.order.x",
        "가리키는",
    );
    finds(
        |m| m.field("x", related("x", "partner_id.nope")),
        "shop.order.x",
        "nope",
    );
    finds(
        |m| m.field("x", related("x", "line_ids.quantity")),
        "shop.order.x",
        "many2one이 아닙니다",
    );
    finds(
        |m| m.field("x", related("x", "x")),
        "shop.order.x",
        "자기 자신",
    );
    finds(
        |m| m.field("x", integer("x").compute(idle, &["line_ids.nope"])),
        "shop.order.x",
        "nope",
    );
    finds(
        |m| m.field("x", integer("x").compute(idle, &["note.length"])),
        "shop.order.x",
        "note.length",
    );
    finds(
        |m| m.field("x", money("x", "partner_id")),
        "shop.order.x",
        "rounding",
    );
    finds(
        |m| m.compute(&["nope"], idle, &["note"]),
        "shop.order.nope",
        "nope",
    );
    finds(|m| m.order("nope"), "shop.order", "nope");
    finds(|m| m.title("total"), "shop.order", "title");
    finds(|m| m.parent("partner_id"), "shop.order", "parent");
    finds(|m| m.unique(&["line_count"], ""), "shop.order", "unique");
    finds(|m| m.constraint(&["nope"], idle), "shop.order", "nope");
    finds(
        |m| m.on_change(&["line_count"], idle),
        "shop.order",
        "on_change",
    );
    finds(|m| m.before("nope", idle), "shop.order", "nope");
    finds(|m| m.change("nope", |field| field), "shop.order", "nope");
    finds(|m| m.field("Note", text("x")), "shop.order.Note", "소문자");
    finds(|m| m.field("note", text("x")), "shop.order", "두 번");
    finds(
        |m| m.field("write_uid", text("x")),
        "shop.order.write_uid",
        "자동",
    );
}

#[test]
fn attributes_that_do_not_go_together() {
    finds(
        |m| m.field("x", integer("x").default("a")),
        "shop.order.x",
        "기본값",
    );
    finds(
        |m| m.field("x", many2one("x", "shop.tag").default(me())),
        "shop.order.x",
        "기본값",
    );
    finds(
        |m| m.field("x", text("x").numbered("nope")),
        "shop.order.x",
        "기본값",
    );
    finds(
        |m| m.field("x", integer("x").compute(idle, &[]).default(1)),
        "shop.order.x",
        "default",
    );
    finds(
        |m| m.field("x", integer("x").compute(idle, &[]).editable()),
        "shop.order.x",
        "stored",
    );
    finds(
        |m| m.field("x", integer("x").stored()),
        "shop.order.x",
        "stored",
    );
    finds(
        |m| m.field("x", integer("x").on_delete_cascade()),
        "shop.order.x",
        "on_delete",
    );
    finds(
        |m| {
            m.field(
                "x",
                many2one("x", "shop.tag").required().on_delete_set_null(),
            )
        },
        "shop.order.x",
        "비울 수 없습니다",
    );
    finds(
        |m| m.field("x", many2one("x", "shop.tag").check_company()),
        "shop.order.x",
        "company_id",
    );
    finds(
        |m| m.field("x", choice("x", &[("a", "A"), ("a", "B")])),
        "shop.order.x",
        "두 번",
    );
    finds(
        |m| m.field("x", text("x").groups(&["nope"])),
        "shop.order.x",
        "nope",
    );
    finds(
        |m| m.field("x", integer("x").compute(idle, &["note"]).tracked()),
        "shop.order.x",
        "이력",
    );
    finds(
        |m| m.field("x", many2one("x", "shop.tag").limit_to(field("nope").eq(1))),
        "shop.order",
        "nope",
    );
    finds(
        |m| {
            m.field(
                "x",
                many2one("x", "shop.tag").limit_to(field("id").eq(this("nope"))),
            )
        },
        "shop.order",
        "nope",
    );
}

#[test]
fn rules_actions_and_groups() {
    finds(|m| m.permit("nope", "r", Domain::All), "shop.order", "nope");
    finds(
        |m| m.permit("base.user", "rx", Domain::All),
        "shop.order",
        "c, r, u, d",
    );
    finds(
        |m| m.restrict("r", field("nope").eq(1)),
        "shop.order",
        "nope",
    );
    finds(
        |m| m.restrict("r", field("note").lt("a")),
        "shop.order",
        "맞지 않는 조건",
    );
    finds(
        |m| m.restrict("r", field("state").eq("nope")),
        "shop.order",
        "맞지 않는 조건",
    );
    finds(
        |m| m.restrict("r", field("company_id").child_of(1)),
        "shop.order",
        "맞지 않는 조건",
    );
    finds(
        |m| m.restrict("r", field("date").eq(me())),
        "shop.order",
        "맞지 않는 조건",
    );
    let action = |name: &str| Action::new(name, "x", |_, _, _| Ok(Outcome::Done));
    finds(|m| m.action(action("confirm")), "shop.order", "두 번");
    finds(
        |m| m.action(action("x").groups(&["nope"])),
        "shop.order/x",
        "nope",
    );
    finds(
        |m| m.action(action("x").visible_when(field("nope").eq(1))),
        "shop.order/x",
        "nope",
    );
    let text = problems(|b| {
        b.model("shop.order", "주문").done().unwrap();
        b.extend("no.model").field("x", text("x")).done().unwrap();
    });
    assert!(
        text.contains("shop.order: 모델을 두 번") && text.contains("no.model: 확장할"),
        "{text}"
    );
    let text = problems(|b| {
        b.group("a", "A", &["b"]);
        b.group("shop.clerk", "점원", &[]);
        b.sequence(Sequence::new("shop.order", "주문", "{nope}"));
    });
    for part in [
        "a: b 그룹",
        "shop.clerk: 그룹을 두 번",
        "shop.order: 번호를 두 번",
        "{nope}",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
}

#[test]
fn computations_in_a_circle() {
    finds(
        |m| {
            m.field(
                "a",
                integer("a")
                    .compute(idle, &["partner_id.order_ids.b"])
                    .stored(),
            )
            .field("b", integer("b").compute(idle, &["a"]).stored())
        },
        "shop.order.a",
        "서로에게 의존합니다: shop.order.a → shop.order.b → shop.order.a",
    );
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .field(
            "a",
            integer("a")
                .compute(idle, &["partner_id.parent_id.order_ids.a"])
                .stored()
                .recursive(),
        )
        .done()
        .unwrap();
    b.build().unwrap();
}

#[test]
fn a_module_changes_a_field_of_another() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .change("state", |field| {
            field.add_options(&[("lost", "잃음")]).label("단계")
        })
        .change("note", |field| field.required())
        .done()
        .unwrap();
    let reg = b.build().unwrap();
    let state = reg.field("shop.order", "state").unwrap();
    assert_eq!(state.label, "단계");
    let Kind::Choice(options) = &state.kind else {
        panic!("{:?}", state.kind)
    };
    assert_eq!(options.last().unwrap().0, "lost");
    assert!(reg.field("shop.order", "note").unwrap().required);
}

fn share(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        // Reads what is computed from it.
        let _ = tx.dec("shop.order", *id, "after")?;
        let total = tx.dec("shop.order", *id, "total")?;
        tx.assign("shop.order", *id, "share", total)?;
    }
    Ok(())
}

fn after(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let share = tx.dec("shop.order", *id, "share")?;
        tx.assign("shop.order", *id, "after", share)?;
    }
    Ok(())
}

#[test]
fn a_computation_that_reads_what_follows_from_it() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .field(
            "share",
            decimal("몫")
                .compute(share, &["total"])
                .reads(&["after"])
                .stored(),
        )
        .field("after", decimal("뒤").compute(after, &["share"]).stored())
        .done()
        .unwrap();
    let text = refused(b.build());
    assert!(text.contains("서로에게 의존"), "{text}");
}

#[test]
fn lines_need_a_stored_link() {
    fn who(_: &mut Tx, _: &[i64]) -> Res<()> {
        Ok(())
    }
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .field(
            "chief_id",
            many2one("대표", "shop.partner").compute(who, &["partner_id"]),
        )
        .done()
        .unwrap();
    b.extend("shop.partner")
        .field("chief_ids", one2many("대표 주문", "shop.order", "chief_id"))
        .done()
        .unwrap();
    assert!(refused(b.build()).contains("shop.partner.chief_ids"));
}

#[test]
fn rules_in_a_circle_are_refused_at_start() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .permit("shop.clerk", "r", field("line_ids").allows(Access::Read))
        .done()
        .unwrap();
    let text = refused(b.build());
    assert!(text.contains("권한이 서로를"), "{text}");
}

#[test]
fn a_related_field_over_fields_of_several_groups() {
    let over = |b: &mut Builder, groups: Option<&[&str]>| {
        b.extend("shop.order")
            .change("partner_id", |field| field.groups(&["shop.clerk"]))
            .done()
            .unwrap();
        let mut limit = related("한도", "partner_id.limit");
        if let Some(groups) = groups {
            limit = limit.groups(groups);
        }
        b.extend("shop.order").field("limit", limit).done().unwrap();
    };
    // Whoever may see the limit may not see whose it is, so the module has to say who may see both.
    let text = problems(|b| over(b, None));
    assert!(
        text.contains("shop.order.limit") && text.contains("groups"),
        "{text}"
    );
    assert_eq!(problems(|b| over(b, Some(&["shop.manager"]))), "it worked");
}

#[test]
fn a_unique_condition_only_looks_at_records() {
    for condition in [
        field("user_id").eq(me()),
        field("date").lt(today()),
        field("partner_id").child_of(1),
        field("partner_id").allows(Access::Read),
    ] {
        let text = problems(|b| {
            b.extend("shop.order")
                .unique_when(&["name"], condition, "두 번")
                .done()
                .unwrap();
        });
        assert!(text.contains("unique_when"), "{text}");
    }
}
