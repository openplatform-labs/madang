//! When a customer asks for prices instead of ordering. What they ask for is a quotation of `app_sale` from the start. They see
//! its prices once we have answered, and may say yes to exactly what the answer was: whatever changes afterwards has to be
//! answered again. Nobody makes an order of it before they have said yes.

use crate::member;
use crate::order as ours;
use crate::{evidence, refuse};
use app_crm::{ALL, OWN};
use app_sale::order;
use mbase::crypto::{sha256, to_hex};
use mbase::{Dec, Error, Res};
use mkernel::*;
use mui::*;

/// Where it stands. Empty for what isn't such a quotation.
pub const STATE: &str = "quote_state";
pub const ASKED: &str = "asked";
pub const ANSWERED: &str = "answered";
pub const ACCEPTED: &str = "accepted";
pub const DECLINED: &str = "declined";
/// What the quotation was when we have answered, and once they have said yes what it was then.
const SEAL: &str = "quote_seal";
/// What was said about it, by both.
pub const WORD: &str = "commerce.word";
const ANSWER: &str = "commerce.answer";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(WORD, "견적에 오간 말")
        .field(
            "order_id",
            many2one("견적", order::MODEL)
                .required()
                .on_delete_cascade()
                .indexed(),
        )
        .field(
            "company_id",
            related("파는 회사", "order_id.company_id").stored(),
        )
        .field(
            "side",
            choice("누가", &[("customer", "고객"), ("us", "우리")]).required(),
        )
        .field("member_id", many2one("고객", member::MODEL))
        .field("user_id", many2one("담당자", "res.users"))
        .field("at", datetime("때").required())
        .field("text", multiline("말"))
        .field("total", decimal("그때의 합계"))
        .title("text")
        .order("id")
        .permit(OWN, "r", field("order_id").allows(Access::Read))
        .permit(ALL, "r", field("order_id").allows(Access::Read))
        .restrict("crud", in_my_companies())
        .done()?;
    let states = [
        (ASKED, "답할 것"),
        (ANSWERED, "답함"),
        (ACCEPTED, "고객이 수락"),
        (DECLINED, "고객이 거절"),
    ];
    let open = field(STATE)
        .is_in([ASKED, ANSWERED, ACCEPTED])
        .and(field("state").is_in(["draft", "sent"]));
    b.extend(order::MODEL)
        .field(
            STATE,
            choice("견적 요청", &states)
                .readonly()
                .no_copy()
                .tracked()
                .indexed(),
        )
        .field(
            SEAL,
            text("답한 내용의 해시").groups(&[]).readonly().no_copy(),
        )
        .field("word_ids", one2many("오간 말", WORD, "order_id"))
        .on_change(&["state"], keep_waiting)
        .action(Action::new("answer_quote", "견적 답하기", answer).visible_when(open))
        .done()
}

/// Whoever confirms, and from wherever: without the yes of the customer it is no order.
fn keep_waiting(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let quote = tx.text(order::MODEL, *id, STATE)?;
        if quote.is_empty() {
            continue;
        }
        match tx.text(order::MODEL, *id, "state")?.as_str() {
            "confirmed" if quote != ACCEPTED => {
                return Err(refuse(
                    "고객이 아직 수락하지 않은 견적 요청입니다. '견적 답하기'로 보내고 고객의 수락을 기다리십시오.",
                ));
            }
            "confirmed" if has_moved(tx, *id)? => {
                return Err(refuse(
                    "고객이 수락한 뒤에 견적의 내용이 바뀌었습니다. '견적 답하기'로 다시 보내고 고객의 수락을 기다리십시오.",
                ));
            }
            // Written again, so the yes or no was to something else.
            "draft" if quote == ACCEPTED || quote == DECLINED => reopen(tx, *id)?,
            _ => {}
        }
    }
    Ok(())
}

/// It is our turn, and no yes from before counts.
pub(crate) fn reopen(tx: &mut Tx, id: i64) -> Res<()> {
    let vals = vals! {
        STATE => ASKED, ours::ACCEPTED => Value::Null, ours::SUM => Value::Null,
        ours::APPROVER => Value::Null,
    };
    tx.write(order::MODEL, &[id], vals)
}

/// Right after their yes: this is what it was to.
pub(crate) fn close(tx: &mut Tx, id: i64) -> Res<()> {
    let seal = seal(tx, id)?;
    tx.set(order::MODEL, id, SEAL, seal)
}

/// Whether it is another offer than the one that the last answer or the last yes was about.
fn has_moved(tx: &mut Tx, id: i64) -> Res<bool> {
    Ok(answered(tx, id)? != seal(tx, id)?)
}

/// Changes with everything that somebody says yes to.
fn seal(tx: &mut Tx, id: i64) -> Res<String> {
    let until = tx.date(order::MODEL, id, "valid_until")?;
    let until = until.map(|it| it.to_string()).unwrap_or_default();
    let all = format!("{} {until}", evidence::print_of_quote(tx, id)?);
    Ok(to_hex(&sha256(all.as_bytes())))
}

fn answer(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [id] = ids else {
        return Err(refuse("한 건씩 하십시오."));
    };
    let id = *id;
    if !tx.may_record(order::MODEL, id, Access::Update)? {
        return Err(Error::Access("견적에 답할 권한이 없습니다.".to_string()));
    }
    let was_accepted = tx.text(order::MODEL, id, STATE)? == ACCEPTED;
    if was_accepted && !tx.sudo(|tx| has_moved(tx, id))? {
        return Err(refuse("고객이 이미 이대로 수락했습니다. 확정하십시오."));
    }
    if !ours::has_prices(tx, id)? {
        return Err(refuse(
            "단가가 0인 품목이 있습니다. 단가를 적은 뒤에 답하십시오.",
        ));
    }
    let until = tx.date(order::MODEL, id, "valid_until")?;
    if until.is_some_and(|until| until < tx.today()) {
        return Err(refuse(
            "'유효 기한'이 지났습니다. 기한을 고친 뒤에 답하십시오.",
        ));
    }
    if tx.text(order::MODEL, id, "state")? == "draft" {
        order::send(tx, id)?;
    }
    let (user, text) = (tx.uid(), args.text("words").trim().to_string());
    tx.sudo(|tx| {
        if was_accepted {
            reopen(tx, id)?;
        }
        let vals = vals! { STATE => ANSWERED, SEAL => seal(tx, id)? };
        tx.write(order::MODEL, &[id], vals)?;
        let total = tx.dec(order::MODEL, id, "total")?;
        say(tx, id, Who::Us(user), &text, Some(total))
    })?;
    Ok(Outcome::Notice(
        "고객에게 답했습니다. 고객이 수락하면 확정할 주문에 나옵니다.".to_string(),
    ))
}

pub(crate) enum Who {
    Us(i64),
    Customer(i64),
}

pub(crate) fn say(tx: &mut Tx, id: i64, who: Who, text: &str, total: Option<Dec>) -> Res<()> {
    let mut vals = vals! { "order_id" => id, "at" => tx.now(), "text" => text };
    if let Some(total) = total {
        vals.put("total", total);
    }
    let vals = match who {
        Who::Us(user) => vals.set("side", "us").set("user_id", user),
        Who::Customer(member) => vals.set("side", "customer").set("member_id", member),
    };
    tx.create(WORD, vals)?;
    Ok(())
}

/// Where it stands for the customer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    /// We have to answer, or change our answer right now.
    Ours,
    /// They may say yes.
    Theirs,
    Late,
    Accepted,
    Declined,
    Cancelled,
}

impl Standing {
    pub fn label(self) -> &'static str {
        match self {
            Standing::Ours => "답을 준비하는 중",
            Standing::Theirs => "답을 받음",
            Standing::Late => "기한이 지남",
            Standing::Accepted => "수락함",
            Standing::Declined => "거절함",
            Standing::Cancelled => "취소",
        }
    }

    /// Before we have answered, the prices are only what we are thinking about.
    pub fn has_prices(self) -> bool {
        matches!(self, Standing::Theirs | Standing::Late | Standing::Accepted)
    }
}

pub(crate) fn standing(tx: &mut Tx, id: i64) -> Res<Standing> {
    let quote = tx.text(order::MODEL, id, STATE)?;
    let state = tx.text(order::MODEL, id, "state")?;
    match quote.as_str() {
        DECLINED => return Ok(Standing::Declined),
        _ if state == "cancelled" => return Ok(Standing::Cancelled),
        // An order may be changed afterwards like any other.
        ACCEPTED if state == "confirmed" || !has_moved(tx, id)? => return Ok(Standing::Accepted),
        ACCEPTED => return Ok(Standing::Ours),
        ASKED => return Ok(Standing::Ours),
        _ => {}
    }
    if has_moved(tx, id)? {
        return Ok(Standing::Ours);
    }
    let until = tx.date(order::MODEL, id, "valid_until")?;
    Ok(if until.is_some_and(|until| until < tx.today()) {
        Standing::Late
    } else {
        Standing::Theirs
    })
}

/// The seal of our last answer, which is what they say yes to.
pub(crate) fn answered(tx: &mut Tx, id: i64) -> Res<String> {
    tx.text(order::MODEL, id, SEAL)
}

pub(crate) fn screens(s: &mut Screens) {
    s.button(
        order::MODEL,
        "answer_quote",
        Button::new().icon(Icon::Send).asks(ANSWER),
    );
    s.dialog(
        DialogView::new(ANSWER, "견적을 답합니다", order::MODEL)
            .note("지금의 품목과 단가, 합계, 유효 기한을 고객에게 보입니다. 나중에 고치면 다시 답할 때까지 고객은 수락하지 못합니다.")
            .param(Param::multiline("words", "고객에게 할 말"))
            .run("answer_quote", "답하기"),
    );
    s.change_form(order::MODEL, |form| {
        let waits = |state: &str| {
            field(STATE)
                .eq(state)
                .and(field("state").is_in(["draft", "sent"]))
        };
        form.warning(
            Tone::Info,
            "고객이 견적을 물었습니다. 단가를 확인하고 '견적 답하기'를 누르십시오.",
            waits(ASKED),
        )
        .warning(
            Tone::Info,
            "고객의 수락을 기다립니다. 내용을 고쳤으면 다시 답해야 고객이 봅니다.",
            waits(ANSWERED),
        )
        .section(
            Section::new("quote", "견적 요청")
                .when(field(STATE).is_set())
                .fields(&[STATE]),
        )
        .lines(
            Lines::new("word_ids", "오간 말")
                .columns(&["at", "side", "text", "total"])
                .readonly()
                .when(field(STATE).is_set())
                .empty("오간 말이 없습니다."),
        )
    });
    let asked = || {
        field(STATE)
            .eq(ASKED)
            .and(field("state").is_in(["draft", "sent"]))
    };
    s.change_list(super::screens::QUOTES, |list| {
        list.facet(Facet::new("asked", "답할 견적 요청", asked()).group("source"))
    });
    s.queue(
        Queue::new("commerce.quote", "답할 견적 요청", super::screens::QUOTES)
            .groups(&[OWN])
            .facets(&["asked"])
            .sort("id")
            .second("partner_id")
            .owner("user_id")
            .amount("total")
            .empty("답을 기다리는 견적 요청이 없습니다."),
    );
}

/// What a request becomes, right after it was made like an order.
pub(crate) fn begin(tx: &mut Tx, id: i64, member: i64, words: &str) -> Res<()> {
    tx.set(order::MODEL, id, STATE, ASKED)?;
    say(tx, id, Who::Customer(member), words, None)
}
