//! Where customers open a channel. Its address and its look are with the program in front of them, which says with the code here
//! whose site it is.

use crate::{channel, refuse};
use app_base::USER;
use app_crm::MANAGER;
use mbase::Res;
use mbase::crypto::{random_bytes, to_hex};
use mkernel::*;

pub const MODEL: &str = "commerce.site";
const BYTES: usize = 8;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "고객 사이트")
        .field("name", text("이름").required().tracked())
        .field(
            "channel_id",
            many2one("판매 채널", channel::MODEL)
                .on_delete_restrict()
                .limit_to(field("kind").eq(channel::SITE))
                .tracked()
                .help("누가 들어와 무엇을 어떤 조건으로 사는지는 채널이 정합니다."),
        )
        .field(
            "company_id",
            related("파는 회사", "channel_id.company_id").stored(),
        )
        .field(
            "code",
            text("사이트의 표")
                .readonly()
                .no_copy()
                .help("고객 사이트의 프로그램을 켤 때 --code 뒤에 적습니다. 비밀번호가 아니며, 이것만으로 열리는 것은 없습니다."),
        )
        .field(
            "active",
            boolean("사용")
                .default(true)
                .tracked()
                .help("끄면 이 사이트로는 아무도 들어오지 못합니다."),
        )
        .order("name, id")
        .unique(
            &["channel_id"],
            "이 채널에는 사이트가 이미 있습니다. 보관한 사이트도 확인해 주십시오.",
        )
        .unique(&["code"], "이미 있는 표입니다.")
        .constraint(&["channel_id"], check_channel)
        .on_create(name_them)
        .logged()
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()
}

/// Not `required`: those from before there were channels get theirs at the first start.
fn check_channel(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        match tx.link(MODEL, *id, "channel_id")? {
            None => return Err(refuse("사이트가 보일 '판매 채널'을 고르십시오.")),
            Some(own) if tx.text(channel::MODEL, own, "kind")? != channel::SITE => {
                return Err(refuse("담당자 채널에는 사이트를 둘 수 없습니다."));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

pub(crate) fn name_them(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let code = to_hex(&random_bytes(BYTES)?);
        tx.set(MODEL, *id, "code", code)?;
    }
    Ok(())
}

/// The channel that the site with this code opens, while both are in use. The program asks this as itself.
pub fn opens(tx: &mut Tx, code: &str) -> Res<Option<i64>> {
    if code.is_empty() {
        return Ok(None);
    }
    let Some(site) = tx.find(MODEL, field("code").eq(code))? else {
        return Ok(None);
    };
    let Some(channel) = tx.link(MODEL, site, "channel_id")? else {
        return Ok(None);
    };
    Ok(tx
        .flag(channel::MODEL, channel, "active")?
        .then_some(channel))
}
