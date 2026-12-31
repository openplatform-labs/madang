//! Sends the quotation or the order to the customer as a plain letter. A person sees where it goes and may change every
//! word. What is only for this side, such as costs and the notes among the lines, isn't in what it begins with.

use super::{CANCELLED, CONFIRMED, DRAFT, MODEL, guard, items, state};
use crate::{line, one, refuse};
use app_base::{currency, partner};
use app_crm::OWN;
use mbase::Res;
use mkernel::*;
use mui::*;

const DIALOG: &str = "sale.mail";
const NOWHERE: &str = "고객에게 이메일이 적혀 있지 않습니다. 거래처에 이메일을 적은 뒤 보내십시오.";

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .talks_for(&[OWN], &[OWN])
        .action(
            Action::new("mail", "메일로 보내기", mail)
                .visible_when(field("state").ne(CANCELLED))
                .groups(&[OWN]),
        )
        .done()
}

pub(super) fn screens(s: &mut Screens) {
    s.button(MODEL, "mail", Button::new().icon(Icon::Send));
    s.dialog(
        DialogView::new(DIALOG, "메일로 보냅니다", MODEL)
            .note("고객이 읽을 글입니다. 답장은 이 문서의 이력에 붙습니다.")
            .param(Param::table(
                "to",
                "받는 사람",
                vec![
                    Param::text("name", "이름"),
                    Param::text("address", "주소").readonly(),
                ],
            ))
            .param(Param::text("subject", "제목").required())
            .param(Param::multiline("body", "내용").required())
            .prefill(draft)
            .run("mail", "보내기"),
    );
}

fn mail(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    // Before somebody writes a letter that can't go.
    tx.check_sending(MODEL, id)?;
    let (customer, address) = receiver(tx, id)?;
    if !args.has("body") {
        guard::check_lines(tx, id)?;
        return Ok(Outcome::Dialog {
            name: DIALOG.to_string(),
            args: Vals::new(),
        });
    }
    let shown: Vec<(i64, String)> = args
        .rows("to")
        .iter()
        .map(|row| Ok((row.int("id")?, row.text("address"))))
        .collect::<Res<_>>()?;
    if shown != [(customer, address.clone())] {
        return Err(refuse(
            "그 사이에 고객이나 고객의 이메일이 바뀌었습니다. 닫고 다시 여십시오.",
        ));
    }
    tx.together(|tx| {
        let letter = Letter {
            way: Way::Out,
            other: address,
            subject: args.text("subject"),
            body: args.text("body"),
        };
        tx.add_message(MODEL, id, &letter)?;
        if tx.text(MODEL, id, "state")? == DRAFT {
            state::send(tx, id)?;
        }
        Ok(())
    })?;
    Ok(Outcome::Notice(
        "보낼 것에 넣었습니다. 연결 프로그램이 가져가 보냅니다.".to_string(),
    ))
}

/// The customer of the document, with their own address or that of their company.
fn receiver(tx: &mut Tx, id: i64) -> Res<(i64, String)> {
    let customer = tx
        .link(MODEL, id, "partner_id")?
        .ok_or_else(|| refuse(NOWHERE))?;
    let commercial = tx.link(MODEL, id, "commercial_id")?;
    for who in [Some(customer), commercial].into_iter().flatten() {
        let address = tx.text(partner::MODEL, who, "email")?;
        if !address.trim().is_empty() {
            return Ok((customer, address.trim().to_string()));
        }
    }
    Err(refuse(NOWHERE))
}

fn draft(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let id = one(ids)?;
    let (customer, address) = receiver(tx, id)?;
    let name = tx.label(partner::MODEL, customer)?;
    let company = tx.link_label(MODEL, id, "company_id")?;
    let number = tx.text(MODEL, id, "name")?;
    let is_order = tx.text(MODEL, id, "state")? == CONFIRMED;
    let what = if is_order { "주문" } else { "견적" };
    let row = Cmd::Create(vals! {
        "id" => customer,
        "name" => name.as_str(),
        "address" => address,
    });
    Ok(vals! {
        "to" => vec![row],
        "subject" => format!("[{company}] {what} {number}"),
        "body" => body(tx, id, &name, &company, is_order)?,
    })
}

fn body(tx: &mut Tx, id: i64, name: &str, company: &str, is_order: bool) -> Res<String> {
    let number = tx.text(MODEL, id, "name")?;
    let mut text = vec![format!("{name} 귀하"), String::new()];
    let days = if is_order {
        text.push(format!("아래와 같이 주문을 확인해 드립니다. ({number})"));
        [("주문일", "confirmed_on"), ("출고 예정일", "ship_date")]
    } else {
        text.push(format!("아래와 같이 견적을 드립니다. ({number})"));
        [("견적일", "date"), ("유효 기한", "valid_until")]
    };
    text.push(String::new());
    for (label, name) in days {
        if let Some(day) = tx.date(MODEL, id, name)? {
            text.push(format!("{label}: {day}"));
        }
    }
    text.push(String::new());
    let unit = tx.link(MODEL, id, "currency_id")?;
    let money = |tx: &mut Tx, value| match unit {
        Some(unit) => format::money(tx, currency::MODEL, unit, value),
        None => Ok(value.shown()),
    };
    for item in items(tx, id)? {
        let mut what = tx.text(line::MODEL, item, "product_id.name")?;
        let wording = line::wording(tx, item)?;
        if !wording.is_empty() {
            what = format!("{what} ({wording})");
        }
        let quantity = tx.dec(line::MODEL, item, "quantity")?.shown();
        let measure = tx.link_label(line::MODEL, item, "unit_id")?;
        let price = tx.dec(line::MODEL, item, "unit_price")?;
        let price = money(tx, price)?;
        let discount = tx.dec(line::MODEL, item, "discount")?;
        let less = if discount.is_zero() {
            String::new()
        } else {
            format!(", 할인 {}%", discount.shown())
        };
        let sum = tx.dec(line::MODEL, item, "untaxed")?;
        let sum = money(tx, sum)?;
        text.push(format!(
            "- {what}: {quantity} {measure} × {price}{less} = {sum}"
        ));
    }
    text.push(String::new());
    for (label, name) in [("공급가액", "untaxed"), ("세액", "tax"), ("합계", "total")] {
        let sum = tx.dec(MODEL, id, name)?;
        text.push(format!("{label}: {}", money(tx, sum)?));
    }
    let note = tx.text(MODEL, id, "note")?;
    if !note.trim().is_empty() {
        text.extend([String::new(), note.trim().to_string()]);
    }
    text.extend([String::new(), company.to_string()]);
    let seller = tx.link_label(MODEL, id, "user_id")?;
    if !seller.is_empty() {
        text.push(format!("담당 {seller}"));
    }
    Ok(text.join("\n"))
}
