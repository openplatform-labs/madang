//! What a company adds to its documents: the definitions, which an administrator writes, and the values. See
//! `Builder::take_extras` and `tx::extras`.

use crate::def::action::{Action, Outcome};
use crate::def::builder::Builder;
use crate::def::field::{
    boolean, choice, date, decimal, integer, many2one, multiline, one2many, text,
};
use crate::domain::{Domain, field, my_company};
use crate::tx::{EXTRA, EXTRA_OPTION, EXTRA_VALUE, Tx};
use crate::vals;
use crate::vals::Vals;
use mbase::{Error, Res};

/// Of one company for one kind of document, also those that are hidden.
const MAX_EXTRAS: usize = 20;
const MAX_OPTIONS: usize = 30;
/// In characters.
const MAX_NAME: usize = 40;
/// The argument of `erase` with the number that the administrator has seen.
const SEEN: &str = "count";

pub(super) fn register(b: &mut Builder) {
    let kinds = [
        ("text", "글자"),
        ("number", "숫자"),
        ("date", "날짜"),
        ("choice", "고르기"),
    ];
    b.model(EXTRA, "더한 항목")
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        // `Builder::take_extras` gives it its options.
        .field("model", choice("문서", &[]).required())
        .field("name", text("항목 이름").required().tracked())
        .field("kind", choice("종류", &kinds).required().default("text"))
        .field("option_ids", one2many("선택지", EXTRA_OPTION, "extra_id"))
        .field(
            "in_list",
            boolean("목록에서 쓰기").default(true).help("목록의 열과 조건이 되고, 고르기이면 묶는 기준도 됩니다. 꺼도 찾기에는 걸립니다.").tracked(),
        )
        .field("sequence", integer("순서").default(10))
        .field(
            "is_hidden",
            boolean("숨김")
                .default(false)
                .readonly()
                .no_copy()
                .tracked(),
        )
        .field("kept", integer("적힌 값").compute(count_values, &["name"]))
        .order("company_id, model, sequence, id")
        .unique(
            &["company_id", "model", "name"],
            "같은 이름의 항목이 이미 있습니다.",
        )
        .constraint(&["company_id", "model", "name"], check_name)
        .constraint(&["kind", "option_ids"], check_options)
        .on_change(&["company_id", "model", "kind"], keep_kind)
        .action(Action::new("hide", "숨기기", hide).visible_when(field("is_hidden").eq(false)))
        .action(Action::new("show", "되살리기", show).visible_when(field("is_hidden").eq(true)))
        .action(
            Action::new("erase", "완전히 지우기", erase).visible_when(field("is_hidden").eq(true)),
        )
        .logged()
        // There is no right to delete one: `erase` says first how much goes with it.
        .permit("base.system", "cru", Domain::All)
        .end();
    b.model(EXTRA_OPTION, "더한 항목의 선택지")
        .field(
            "extra_id",
            many2one("항목", EXTRA)
                .required()
                .indexed()
                .on_delete_cascade(),
        )
        .field("name", text("선택지").required())
        .field("sequence", integer("순서").default(10))
        .order("sequence, id")
        .unique(&["extra_id", "name"], "같은 선택지가 이미 있습니다.")
        .constraint(&["name"], check_option)
        .permit("base.system", "crud", Domain::All)
        .end();
    b.model(EXTRA_VALUE, "더한 항목의 값")
        .field(
            "extra_id",
            many2one("항목", EXTRA)
                .required()
                .indexed()
                .on_delete_cascade(),
        )
        .field("model", text("모델").required())
        .field("res_id", integer("번호").required().indexed())
        .field("text", multiline("글자"))
        .field("number", decimal("숫자").digits(6))
        .field("day", date("날짜"))
        .field(
            "option_id",
            many2one("선택지", EXTRA_OPTION)
                .indexed()
                .on_delete_restrict(),
        )
        .title("text")
        .unique(&["extra_id", "res_id"], "이미 적은 값입니다.")
        .private_names()
        .closed()
        .end();
}

fn refuse<T>(text: String) -> Res<T> {
    Err(Error::Invalid(text))
}

fn is_name(text: &str) -> bool {
    text.trim() == text
        && !text.is_empty()
        && text.chars().count() <= MAX_NAME
        && !text.chars().any(|it| it.is_control())
}

/// Names that look the same are the same.
fn plain(text: &str) -> String {
    text.split_whitespace().collect::<String>().to_lowercase()
}

fn check_name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text(EXTRA, *id, "name")?;
        let model = tx.text(EXTRA, *id, "model")?;
        if !is_name(&name) {
            return refuse(format!(
                "'항목 이름'은(는) {MAX_NAME}자까지의 한 줄로 적으십시오."
            ));
        }
        let reg = tx.registry();
        if !reg.takes_extras(&model) {
            return refuse("항목을 더할 수 없는 문서입니다.".to_string());
        }
        // Two of the same name on one screen, and nobody knows which of them counts.
        let wanted = plain(&name);
        for def in reg.fields(&model)? {
            if plain(&def.label) == wanted {
                return refuse(format!(
                    "'{name}'은(는) 이 문서에 이미 있는 항목의 이름입니다. 다른 이름을 적으십시오."
                ));
            }
        }
        let company = tx.link(EXTRA, *id, "company_id")?;
        let beside = field("company_id")
            .eq(company)
            .and(field("model").eq(model.as_str()));
        let beside = tx.search(EXTRA, beside)?;
        if beside.len() > MAX_EXTRAS {
            return refuse(format!(
                "한 회사가 {MAX_EXTRAS}개까지 더할 수 있습니다. 숨긴 항목도 셉니다."
            ));
        }
        for other in beside {
            if other != *id && plain(&tx.text(EXTRA, other, "name")?) == wanted {
                return refuse(format!("'{name}'과(와) 같은 이름의 항목이 이미 있습니다."));
            }
        }
    }
    Ok(())
}

fn check_options(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let count = tx.links(EXTRA, *id, "option_ids")?.len();
        if tx.text(EXTRA, *id, "kind")? == "choice" && count == 0 {
            return refuse("고르기에는 '선택지'가 하나 이상 있어야 합니다.".to_string());
        }
        if count > MAX_OPTIONS {
            return refuse(format!("'선택지'는 {MAX_OPTIONS}개까지 적을 수 있습니다."));
        }
    }
    Ok(())
}

fn check_option(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !is_name(&tx.text(EXTRA_OPTION, *id, "name")?) {
            return refuse(format!("'선택지'는 {MAX_NAME}자까지의 한 줄로 적으십시오."));
        }
    }
    Ok(())
}

/// The values that are there would be of another kind, or of another company.
fn keep_kind(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.count(EXTRA_VALUE, field("extra_id").eq(*id))? > 0 {
            return refuse(
                "값이 적힌 항목은 회사, 문서, 종류를 바꿀 수 없습니다. 새 항목을 만드십시오."
                    .to_string(),
            );
        }
    }
    Ok(())
}

fn count_values(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let count = tx.sudo(|tx| tx.count(EXTRA_VALUE, field("extra_id").eq(*id)))?;
        let count = i64::try_from(count).map_err(|_| Error::Overflow)?;
        tx.assign(EXTRA, *id, "kept", count)?;
    }
    Ok(())
}

fn hide(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write(EXTRA, ids, vals! { "is_hidden" => true })?;
    Ok(Outcome::Notice(
        "숨겼습니다. 적힌 값은 그대로 있고 언제든 되살릴 수 있습니다.".to_string(),
    ))
}

fn show(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write(EXTRA, ids, vals! { "is_hidden" => false })?;
    Ok(Outcome::Notice("되살렸습니다.".to_string()))
}

/// Asks first, with the number of values that go with it, and does it only for just this number.
fn erase(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [id] = ids else {
        return refuse("한 항목씩 지우십시오.".to_string());
    };
    let id = *id;
    let count = tx.sudo(|tx| tx.count(EXTRA_VALUE, field("extra_id").eq(id)))?;
    let count = i64::try_from(count).map_err(|_| Error::Overflow)?;
    if !args.has(SEEN) {
        return Ok(Outcome::Dialog {
            name: "extra.erase".to_string(),
            args: vals! { SEEN => count },
        });
    }
    if args.int(SEEN)? != count {
        return refuse(format!(
            "그 사이에 값이 {count}건으로 바뀌었습니다. 창을 닫고 다시 확인하십시오."
        ));
    }
    let name = tx.text(EXTRA, id, "name")?;
    tx.sudo(|tx| {
        let values = tx.search(EXTRA_VALUE, field("extra_id").eq(id))?;
        tx.delete(EXTRA_VALUE, &values)?;
        tx.delete(EXTRA, &[id])
    })?;
    Ok(Outcome::Notice(format!(
        "'{name}'과(와) 적힌 값 {count}건을 지웠습니다."
    )))
}
