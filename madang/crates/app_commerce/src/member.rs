//! The people of our customers. Each has an account, so that the history says who has done something, but nobody can log in
//! with it where we work. What opens the door of the customers is the password here.

use crate::{channel, refuse};
use app_base::{USER, company, partner};
use app_crm::MANAGER;
use mbase::crypto::{from_hex, random_bytes, same_bytes, sha256, to_hex};
use mbase::{Dec, Error, Res};
use mkernel::*;

pub const MODEL: &str = "commerce.member";
pub(crate) const INVITED: &str = "commerce.invited";
/// Each may do what those before it may: look, order, say yes to what others want to order, and decide about the people.
pub const VIEWER: &str = "viewer";
pub const BUYER: &str = "buyer";
pub const APPROVER: &str = "approver";
pub const ADMIN: &str = "admin";
pub(crate) const ROLES: [(&str, &str); 4] = [
    (VIEWER, "조회"),
    (BUYER, "구매자"),
    (APPROVER, "승인자"),
    (ADMIN, "관리자"),
];
/// What somebody may order without asking anybody at their company.
pub const ALONE: &str = "alone";
pub const ALONE_LIMIT: &str = "alone_limit";
pub const ANY: &str = "any";
pub const UP_TO: &str = "limit";
pub const NEVER: &str = "never";
pub(crate) const WAYS: [(&str, &str); 3] = [
    (ANY, "금액 제한 없이"),
    (UP_TO, "정한 금액까지"),
    (NEVER, "언제나 승인을 받음"),
];
/// The field of a customer that lets people say yes to what they have asked for themselves.
pub const OWN_APPROVAL: &str = "approves_own_carts";
/// So that people and programs that look for secrets know it for one.
const START: &str = "madang_i";
const INVITE_BYTES: usize = 32;
const INVITE_SECS: i64 = 7 * 24 * 3600;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(partner::MODEL)
        .field(
            OWN_APPROVAL,
            boolean("올린 사람도 승인함")
                .groups(&[MANAGER])
                .no_copy()
                .tracked()
                .help("고객 사이트에서 자기가 올린 주문을 자기가 승인할 수 있습니다. 그 고객사의 관리자도 바꿉니다."),
        )
        .done()?;
    b.model(MODEL, "고객 계정")
        .field(
            "partner_id",
            many2one("고객사의 사람", partner::MODEL)
                .required()
                .limit_to(field("type").is_in(["contact", "person"]))
                .check_company()
                .on_delete_restrict()
                .tracked()
                .help("거래처의 담당자입니다. 이 사람의 회사의 가격과 문서를 봅니다."),
        )
        .field(
            "customer_id",
            related("고객사", "partner_id.commercial_id").stored(),
        )
        .field(
            "channel_ids",
            many2many("판매 채널", channel::MODEL)
                .check_company()
                .limit_to(field("kind").eq(channel::SITE))
                .tracked()
                .help("이 사람이 들어갈 수 있는 채널입니다. 로그인은 채널마다 따로 합니다."),
        )
        .field(
            "company_id",
            many2one("파는 회사", company::MODEL)
                .required()
                .on_delete_restrict()
                .default(my_company()),
        )
        .field(
            "email",
            text("로그인 이메일")
                .required()
                .indexed()
                .no_copy()
                .tracked(),
        )
        .field(
            "role",
            choice("역할", &ROLES)
                .required()
                .default(BUYER)
                .tracked()
                .help("승인자는 구매자가 하는 일도, 관리자는 승인자가 하는 일도 합니다. 관리자는 자기 회사의 사람과 역할, 금액을 정합니다."),
        )
        .field(
            ALONE,
            choice("혼자 주문", &WAYS)
                .required()
                .default(ANY)
                .tracked()
                .help("넘으면 그 회사의 승인자가 승인해야 주문이 됩니다."),
        )
        .field(
            ALONE_LIMIT,
            money("혼자 주문할 금액", "currency_id")
                .tracked()
                .help("주문 한 건의 세금을 더한 합계이고, 회사의 통화입니다."),
        )
        .field(
            "currency_id",
            related("통화", "company_id.currency_id").stored(),
        )
        .field(
            "sees_prices",
            boolean("단가와 청구를 봄").default(true).tracked(),
        )
        .field("active", boolean("사용").default(true).tracked())
        .field(
            "user_id",
            many2one("계정", "res.users")
                .groups(&[])
                .readonly()
                .no_copy()
                .indexed(),
        )
        .field(
            "password",
            text("비밀번호").groups(&[]).readonly().no_copy(),
        )
        .field(
            "invite_hash",
            text("초대의 해시").groups(&[]).readonly().no_copy(),
        )
        .field(
            "invited_until",
            datetime("초대의 기한").readonly().no_copy(),
        )
        .field(
            "joined",
            datetime("비밀번호를 정한 때").readonly().no_copy(),
        )
        .title("email")
        .order("email, id")
        .search_by(&["email", "partner_id.label"])
        .unique(
            &["email"],
            "이 이메일의 고객 계정이 이미 있습니다. 보관한 계정도 확인해 주십시오.",
        )
        .constraint(&["email"], check_email)
        .constraint(&["role", "sees_prices"], check_role)
        .constraint(&[ALONE, ALONE_LIMIT], check_alone)
        .constraint(&["channel_ids"], check_channels)
        .constraint(&["partner_id", "partner_id.type"], check_person)
        .on_create(make_accounts)
        .on_change(&["partner_id", "company_id", "active"], follow)
        .on_change(&["partner_id", "customer_id"], close)
        .action(
            Action::new("invite", "초대하기", invite_by_hand)
                .groups(&[MANAGER])
                .visible_when(field("active").eq(true))
                .ask("초대할까요? 지금 쓰는 비밀번호와 앞의 초대는 바로 끊깁니다."),
        )
        .action(Action::new("keep_invite", "적어 두었습니다", kept).groups(&[MANAGER]))
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "cru", Domain::All)
        .restrict("cru", in_my_companies())
        .logged()
        .done()
}

/// One spelling, as it is looked for at a login.
pub fn spelling(email: &str) -> String {
    email.trim().to_lowercase()
}

fn check_email(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let email = tx.text(MODEL, *id, "email")?;
        let is_address = email
            .split_once('@')
            .is_some_and(|(name, host)| !name.is_empty() && host.contains('.'));
        if email != spelling(&email) || !is_address || email.contains(char::is_whitespace) {
            return Err(refuse(
                "'로그인 이메일'은 소문자로 적은 이메일 주소여야 합니다.",
            ));
        }
    }
    Ok(())
}

fn check_role(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "role")? != VIEWER && !tx.flag(MODEL, *id, "sees_prices")? {
            return Err(refuse("단가를 보지 않는 사람은 '조회'만 할 수 있습니다."));
        }
    }
    Ok(())
}

fn check_alone(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let limit = tx.dec(MODEL, *id, ALONE_LIMIT)?;
        let is_limited = tx.text(MODEL, *id, ALONE)? == UP_TO;
        if limit.is_negative() || (is_limited && !limit.is_positive()) {
            return Err(refuse("'혼자 주문할 금액'은 0보다 커야 합니다."));
        }
    }
    Ok(())
}

fn check_channels(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let channels = tx.links(MODEL, *id, "channel_ids")?;
        if channels.is_empty() {
            return Err(refuse("들어갈 수 있는 '판매 채널'을 하나 이상 고르십시오."));
        }
        for channel in channels {
            if tx.text(channel::MODEL, channel, "kind")? != channel::SITE {
                return Err(refuse("담당자 채널에는 고객이 들어가지 않습니다."));
            }
        }
    }
    Ok(())
}

fn check_person(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = tx.text(MODEL, *id, "partner_id.type")?;
        if kind != "contact" && kind != "person" {
            return Err(refuse(
                "고객 계정은 거래처의 담당자나 개인에게만 만듭니다. 회사에는 담당자를 먼저 더하십시오.",
            ));
        }
    }
    Ok(())
}

fn account(tx: &mut Tx, id: i64) -> Res<Vals> {
    let company = tx.link(MODEL, id, "company_id")?;
    Ok(vals! {
        "name" => tx.link_label(MODEL, id, "partner_id")?,
        "company_id" => company,
        "company_ids" => company.into_iter().collect::<Vec<i64>>(),
        "active" => tx.flag(MODEL, id, "active")?,
    })
}

fn make_accounts(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let vals = account(tx, *id)?
            .set("login", format!("__member_{id}__"))
            .set("is_outsider", true)
            .set("group_ids", Vec::<i64>::new());
        let user = tx.create("res.users", vals)?;
        tx.set(MODEL, *id, "user_id", user)?;
    }
    Ok(())
}

fn follow(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(user) = tx.link(MODEL, *id, "user_id")? {
            let vals = account(tx, *id)?;
            tx.write("res.users", &[user], vals)?;
        }
    }
    Ok(())
}

/// Another person, or the same one at another company: whoever had the password must not see what this one sees.
fn close(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let vals = vals! {
        "password" => "", "invite_hash" => "",
        "invited_until" => Value::Null, "joined" => Value::Null,
    };
    tx.write(MODEL, ids, vals)
}

/// A code with which this person chooses a password, once. What opened the door before ends now.
pub fn invite(tx: &mut Tx, member: i64) -> Res<String> {
    if !tx.may_record(MODEL, member, Access::Update)? {
        return Err(Error::Access("초대할 권한이 없습니다.".to_string()));
    }
    make_code(tx, member)
}

/// For whom the right to do it has been looked at in another way.
pub(crate) fn make_code(tx: &mut Tx, member: i64) -> Res<String> {
    let code = format!("{START}{member}_{}", to_hex(&random_bytes(INVITE_BYTES)?));
    let vals = vals! {
        "invite_hash" => to_hex(&sha256(code.as_bytes())),
        "invited_until" => tx.now().add_secs(INVITE_SECS)?,
        "password" => "",
        "joined" => Value::Null,
    };
    tx.sudo(|tx| tx.write(MODEL, &[member], vals))?;
    Ok(code)
}

fn invite_by_hand(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let [id] = ids else {
        return Err(refuse("고객 계정 하나를 고르십시오."));
    };
    let code = invite(tx, *id)?;
    tx.post(
        MODEL,
        *id,
        "초대했습니다. 앞의 비밀번호와 초대는 끊겼습니다.",
    )?;
    Ok(Outcome::Dialog {
        name: INVITED.to_string(),
        args: vals! { "code" => code },
    })
}

/// The button of the dialog. There is nothing left to do.
fn kept(_: &mut Tx, _: &[i64], _: &Vals) -> Res<Outcome> {
    Ok(Outcome::Done)
}

/// Whom this invitation is for, if it is still good and they may come into this channel. The program asks this as itself.
pub fn invited(tx: &mut Tx, channel: i64, code: &str) -> Res<Option<i64>> {
    let claimed = code
        .strip_prefix(START)
        .and_then(|rest| rest.split_once('_'))
        .and_then(|(id, _)| id.parse::<i64>().ok());
    let Some(id) = claimed else {
        return Ok(None);
    };
    if !tx.exists(MODEL, id)? || !is_open(tx, id, channel)? {
        return Ok(None);
    }
    let known = tx.text(MODEL, id, "invite_hash")?;
    let until = tx.datetime(MODEL, id, "invited_until")?;
    let is_good = !known.is_empty()
        && until.is_some_and(|until| tx.now() < until)
        && same_bytes(&from_hex(&known)?, &sha256(code.as_bytes()));
    Ok(is_good.then_some(id))
}

/// `hash` is of the password that the person has chosen. Every session from before ends with it.
pub fn set_password(tx: &mut Tx, member: i64, hash: &str) -> Res<()> {
    let vals = vals! {
        "password" => hash,
        "invite_hash" => "",
        "invited_until" => Value::Null,
        "joined" => tx.now(),
    };
    tx.write(MODEL, &[member], vals)
}

/// Who logs in to this channel with this address, and the hash of the password.
pub fn by_email(tx: &mut Tx, channel: i64, email: &str) -> Res<Option<(i64, String)>> {
    let Some(id) = tx.find(MODEL, field("email").eq(spelling(email)))? else {
        return Ok(None);
    };
    let hash = tx.text(MODEL, id, "password")?;
    if hash.is_empty() || !is_open(tx, id, channel)? {
        return Ok(None);
    }
    Ok(Some((id, hash)))
}

/// Whether the member, the channel and the customer are all still in use, and the member still belongs there.
fn is_open(tx: &mut Tx, id: i64, channel: i64) -> Res<bool> {
    Ok(tx.flag(MODEL, id, "active")?
        && tx.links(MODEL, id, "channel_ids")?.contains(&channel)
        && tx.flag(channel::MODEL, channel, "active")?
        && tx.flag(MODEL, id, "partner_id.active")?
        && tx.flag(MODEL, id, "partner_id.commercial_id.active")?)
}

/// As whom a session of this member in this channel works now, and a seal of the password that it was opened with: another seal ends it.
/// `None` if the member may not come in any more.
pub fn entrance(tx: &mut Tx, member: i64, channel: i64) -> Res<Option<(Ctx, String)>> {
    if !tx.exists(MODEL, member)? || !is_open(tx, member, channel)? {
        return Ok(None);
    }
    let hash = tx.text(MODEL, member, "password")?;
    let user = tx.link(MODEL, member, "user_id")?;
    Ok(user
        .filter(|_| !hash.is_empty())
        .map(|user| (Ctx::at(Channel::Customer, user), seal(&hash))))
}

pub fn seal(hash: &str) -> String {
    to_hex(&sha256(hash.as_bytes()))
}

/// For records that come from a backup: an invitation that has been used since must not open anything again. How many
/// there were.
pub fn drop_invites(tx: &mut Tx) -> Res<usize> {
    if !tx.registry().has_model(MODEL) {
        return Ok(0);
    }
    let all = Query::new(field("invite_hash").ne("")).archived();
    let found = tx.page(MODEL, &all)?;
    let none = vals! { "invite_hash" => "", "invited_until" => Value::Null };
    tx.write(MODEL, &found, none)?;
    Ok(found.len())
}

/// Who asks, and what they may hear of.
#[derive(Debug, Clone)]
pub(crate) struct Me {
    pub id: i64,
    pub partner: i64,
    /// Their company. Whatever they hear of is of it.
    pub customer: i64,
    pub channel: i64,
    /// That sells.
    pub company: i64,
    pub buys: bool,
    /// What others at their company want to order.
    pub approves: bool,
    /// The people of their company.
    pub manages: bool,
    pub sees_prices: bool,
}

pub(crate) fn me(tx: &mut Tx, channel: i64) -> Res<Me> {
    let own = field("user_id").eq(tx.uid());
    let found = tx.sudo(|tx| match tx.find(MODEL, own)? {
        Some(id) => of(tx, id, channel),
        None => Ok(None),
    })?;
    found.ok_or_else(|| Error::Access("고객의 계정이 아닙니다.".to_string()))
}

/// Somebody in this channel, if they may still come in there.
pub(crate) fn of(tx: &mut Tx, id: i64, channel: i64) -> Res<Option<Me>> {
    if !is_open(tx, id, channel)? {
        return Ok(None);
    }
    let role = tx.text(MODEL, id, "role")?;
    let partner = tx.link(MODEL, id, "partner_id")?;
    let customer = tx.link(MODEL, id, "partner_id.commercial_id")?;
    let company = tx.link(MODEL, id, "company_id")?;
    let (Some(partner), Some(customer), Some(company)) = (partner, customer, company) else {
        return Ok(None);
    };
    Ok(Some(Me {
        id,
        partner,
        customer,
        channel,
        company,
        buys: role != VIEWER,
        approves: role == APPROVER || role == ADMIN,
        manages: role == ADMIN,
        sees_prices: tx.flag(MODEL, id, "sees_prices")?,
    }))
}

/// Whether they may order for this much without asking. `total` is in the currency of the company that sells.
pub(crate) fn orders_alone(tx: &mut Tx, me: &Me, total: Dec) -> Res<bool> {
    if !me.buys {
        return Ok(false);
    }
    Ok(match tx.text(MODEL, me.id, ALONE)?.as_str() {
        ANY => true,
        UP_TO => total <= tx.dec(MODEL, me.id, ALONE_LIMIT)?,
        _ => false,
    })
}

/// Whether what `asker` wants may be decided by `me`.
pub(crate) fn may_decide(tx: &mut Tx, me: &Me, asker: i64) -> Res<bool> {
    Ok(me.approves && (me.id != asker || tx.flag(partner::MODEL, me.customer, OWN_APPROVAL)?))
}

/// The accounts of the company of `me` in this channel, also those that aren't in use.
pub(crate) fn colleagues(me: &Me) -> Domain {
    field("partner_id.commercial_id")
        .eq(me.customer)
        .and(field("company_id").eq(me.company))
        .and(field("channel_ids").eq(me.channel))
}

/// Whether there is anybody who could say yes to what `me` asks for.
pub(crate) fn has_approver(tx: &mut Tx, me: &Me) -> Res<bool> {
    let could = colleagues(me)
        .and(field("active").eq(true))
        .and(field("partner_id.active").eq(true))
        .and(field("joined").is_set())
        .and(field("role").is_in([APPROVER, ADMIN]));
    for id in tx.search(MODEL, could)? {
        if id != me.id || tx.flag(partner::MODEL, me.customer, OWN_APPROVAL)? {
            return Ok(true);
        }
    }
    Ok(false)
}
