//! Files that are read, checked and added to the program.
use crate::common::{SAMPLES, changed, faults, load};

#[test]
fn the_example_of_the_guide_is_a_module() {
    let (registry, _) = load(&[SAMPLES]).unwrap();
    assert!(registry.has_model("samples.gift"));
    assert!(registry.has_group("samples.manager"));
}

/// The mistakes of the example with this change.
fn wrong(old: &str, new: &str) -> String {
    faults(&[&changed(old, new)])
}

#[test]
fn all_mistakes_come_with_their_lines() {
    let text = changed("set this.state = \"done\"", "set this.stat = \"done\"");
    let text = text.replace("require this.quantity > 0", "require this.amount > 0");
    let all = faults(&[&text]);
    let lines: Vec<&str> = all.lines().collect();
    assert_eq!(lines.len(), 2, "{all}");
    for (line, part) in lines.iter().zip(["set this.stat", "require this.amount"]) {
        let no = text.lines().position(|it| it.contains(part)).unwrap() + 1;
        assert!(line.contains(&format!("→ {no}행: ")), "{all}");
        assert!(line.starts_with("samples → "), "{all}");
    }
}

#[test]
fn nothing_is_used_that_the_head_does_not_name() {
    for (old, new) in [
        ("  uses stock.transfer\n", ""),
        ("  seeds stock.location, account.account\n", ""),
        ("  opens account.account\n", ""),
        (
            "  extends stock.location, stock.value, stock.transfer, stock.move\n",
            "",
        ),
        ("  reads stock.warehouse: company_id\n", ""),
    ] {
        let all = wrong(old, new);
        assert!(all.contains("머리의"), "{old}: {all}");
    }
}

#[test]
fn hidden_amounts_can_not_be_read() {
    let all = wrong(
        "    set this.done_date = today\n",
        "    set this.done_date = today\n    let value = sum(each t in this.transfer_ids: sum(each v in t.value_ids: v.value))\n",
    );
    assert!(all.contains("value_ids"), "{all}");
}

#[test]
fn a_module_does_not_take_what_belongs_to_others() {
    for (old, new, part) in [
        (
            "model samples.gift \"견본\"",
            "model other.gift \"견본\"",
            "samples.",
        ),
        (
            "  needs app_stock, app_valuation",
            "  needs app_stock, app_missing",
            "app_missing",
        ),
        (
            "  needs app_stock, app_valuation",
            "  needs other/thing 1.0",
            "other/thing",
        ),
        ("module samples", "module stock", "마당이 쓰는 이름"),
        ("  language 1", "  language 2", "language 1"),
    ] {
        let all = wrong(old, new);
        assert!(all.contains(part), "{new}: {all}");
    }
}

const ABOUT: &str = r#"about
  {"version": "1.0", "createSurface": {"surfaceId": "about", "catalogId": "urn:madang:catalog:1",
    "components": [{"id": "root", "component": "Text", "text": "가"}]}}
"#;

#[test]
fn two_files_of_one_name_and_circles_are_refused() {
    assert!(faults(&[SAMPLES, SAMPLES]).contains("같은 이름의 모듈이 둘"));
    let head = |name: &str, other: &str| {
        format!(
            "module {name} \"가\"\n  maker m\n  version 1.0.0\n  language 1\n  platform 1\n  summary \"가\"\n  needs app_base, m/{other} 1.0\n\n{ABOUT}"
        )
    };
    let (one, two) = (head("one", "two"), head("two", "one"));
    let all = faults(&[&one, &two]);
    assert!(all.contains("서로를 필요로"), "{all}");
}

#[test]
fn a_module_does_not_make_an_administrator() {
    let seeds = "  seeds stock.location, account.account\n";
    // The last but one says which outside groups give rights, and the last is written by the program alone.
    for model in [
        "res.users",
        "res.groups",
        "ir.xid",
        "hr.directory.group",
        "stock.value",
    ] {
        let all = wrong(
            seeds,
            &format!("  seeds stock.location, account.account, {model}\n"),
        );
        assert!(all.contains("심거나 보이게"), "{model}: {all}");
    }
    let all = wrong(
        "includes samples.user",
        "includes samples.user, base.system",
    );
    assert!(all.contains("관리자의 권한"), "{all}");
    let opens = |model: &str| {
        let line = "  opens account.account\n";
        assert!(SAMPLES.contains(line));
        faults(&[&SAMPLES.replace(line, &format!("  opens account.account, {model}\n"))])
    };
    assert!(opens("hr.directory").contains("심거나 보이게"));
    assert_eq!(opens("stock.value"), "");
    // Not even a rule that sees more than the user reads what stands behind a group.
    let text = changed(
        "  reads stock.warehouse: company_id\n",
        "  reads stock.warehouse: company_id\n  reads res.users: password\n  reads product.product: is_stocked, unit_id, cost\n",
    );
    let text = text.replace("  reads product.product: is_stocked, unit_id\n", "");
    for test in ["this.product_id.cost < 5", "me.password != empty"] {
        let text = text.replace("require this.quantity > 0", &format!("require {test}"));
        assert!(faults(&[&text]).contains("아무나 볼 수 없는"), "{test}");
    }
}

#[test]
fn a_record_is_not_called_like_one_with_a_private_name() {
    let link = "  field product_id link product.product \"상품\" required on_delete refuse\n";
    let more = format!("{link}  field lead_id link crm.lead \"기회\"\n");
    let text = changed(link, &more);
    assert_eq!(faults(&[&text]), "");
    let all = faults(&[&text.replace("  title product_id\n", "  title lead_id\n")]);
    assert!(all.contains("이름을 아무에게나"), "{all}");
}

/// What is said with people outside is not for a module's rules, whatever its head asks for.
#[test]
fn messages_with_people_outside_are_closed_to_files() {
    for (old, new) in [
        (
            "  reads stock.warehouse: company_id\n",
            "  reads stock.warehouse: company_id\n  reads mail.message: body\n",
        ),
        (
            "  extends stock.location, ",
            "  extends mail.message, stock.location, ",
        ),
        (
            "  seeds stock.location, ",
            "  seeds mail.message, stock.location, ",
        ),
        (
            "  opens account.account\n",
            "  opens account.account, mail.message\n",
        ),
    ] {
        let all = wrong(old, new);
        assert!(all.contains("쓸 수 없는 모델"), "{new}: {all}");
    }
}
