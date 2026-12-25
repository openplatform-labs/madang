//! What a company has decided about its quotations.

use crate::refuse;
use app_base::company::MODEL;
use mbase::Res;
use mkernel::*;
use mui::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "quotation_days",
            integer("견적 유효 기간(일)")
                .default(30)
                .help("새 견적의 유효 기한을 이만큼 뒤로 잡습니다. 0이면 기한을 비워 둡니다."),
        )
        .constraint(&["quotation_days"], check_days)
        .done()
}

fn check_days(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !(0..=3650).contains(&tx.int(MODEL, *id, "quotation_days")?) {
            return Err(refuse("'견적 유효 기간(일)'은 0부터 3650까지입니다."));
        }
    }
    Ok(())
}

pub(crate) fn screens(s: &mut Screens) {
    s.change_form(MODEL, |form| {
        form.change_section("rules", |rules| {
            rules.item(Item::new("quotation_days").hide_zero())
        })
    });
}
