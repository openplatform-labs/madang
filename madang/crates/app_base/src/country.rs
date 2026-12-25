//! Countries and their provinces.

mod seed;

use crate::rail::COMPANY;
use crate::{SYSTEM, USER, refuse};
use mbase::Res;
use mkernel::*;
use mui::{FormView, Lines, ListView, Screens, Section};

pub const MODEL: &str = "res.country";
pub const STATES: &str = "res.country.state";
pub const KOREA: &str = "KR";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let orders = [("large_first", "시·도부터"), ("small_first", "번지부터")];
    b.model(MODEL, "국가")
        .field("name", text("이름").required())
        .field(
            "code",
            text("코드")
                .required()
                .indexed()
                .help("KR, US처럼 영문 대문자 두 글자입니다."),
        )
        .field("phone_code", text("국가 번호"))
        .field("currency_id", many2one("통화", crate::currency::MODEL))
        .field(
            "address_order",
            choice("주소 적는 순서", &orders)
                .required()
                .default("small_first"),
        )
        .field("state_ids", one2many("시·도", STATES, "country_id"))
        .order("name")
        .search_by(&["name", "code"])
        .unique(&["name"], "'이름'이 같은 국가가 이미 있습니다.")
        .unique(&["code"], "'코드'가 같은 국가가 이미 있습니다.")
        .constraint(&["code"], check_code)
        .permit(USER, "r", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .done()?;
    b.model(STATES, "시·도")
        .field(
            "country_id",
            many2one("국가", MODEL).required().on_delete_cascade(),
        )
        .field("name", text("이름").required())
        .field("code", text("코드").required())
        .order("country_id, code")
        .search_by(&["name", "code"])
        .unique(
            &["country_id", "code"],
            "이 국가에 같은 코드의 시·도가 있습니다.",
        )
        .permit(USER, "r", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .done()?;
    b.seed(seed::seed);
    Ok(())
}

pub fn by_code(tx: &mut Tx, code: &str) -> Res<Option<i64>> {
    tx.sudo(|tx| tx.find(MODEL, field("code").eq(code)))
}

fn check_code(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let code = tx.text(MODEL, *id, "code")?;
        if code.len() != 2 || !code.chars().all(|letter| letter.is_ascii_uppercase()) {
            return Err(refuse("'코드'는 영문 대문자 두 글자입니다."));
        }
    }
    Ok(())
}

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "국가")
            .stage(COMPANY)
            .groups(&[SYSTEM])
            .columns(&["name", "code", "phone_code", "currency_id"])
            .new_button("새 국가"),
    );
    s.form(
        FormView::new(MODEL)
            .section(
                Section::new("main", "국가")
                    .fields(&["name", "code", "phone_code", "currency_id"])
                    .fields(&["address_order"]),
            )
            .lines(
                Lines::new("state_ids", "시·도")
                    .columns(&["code", "name"])
                    .empty("시·도가 없습니다. 주소에서 시·도를 고르게 하려면 더하십시오."),
            ),
    );
    s.form(
        FormView::new(STATES).section(Section::new("main", "시·도").fields(&[
            "name",
            "code",
            "country_id",
        ])),
    );
}
