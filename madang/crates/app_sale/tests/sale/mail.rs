//! A quotation goes to the customer as a letter, and their answer comes back to it.

use crate::hands::{answer, click, submit, words};
use crate::setup::{Office, dec, goods};
use app_base::partner;
use app_sale::{line, order};
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::Browser;

const HER: &str = "buyer@example.com";

struct Desk {
    office: Office,
    order: i64,
    customer: i64,
}

fn desk() -> Res<Desk> {
    let office = Office::new()?;
    let ann = office.people.ann;
    let (order, customer) = office.system(|tx| {
        let vals = vals! { "name" => "들꽃 문구", "type" => "company", "email" => HER };
        let customer = tx.create(partner::MODEL, vals)?;
        let pencil = goods(tx, "연필", "1200", 30)?;
        let order = tx.create(
            order::MODEL,
            vals! {
                "partner_id" => customer,
                "user_id" => ann,
                "note" => "토요일에도 받습니다.",
                "line_ids" => vec![
                    Cmd::Create(vals! { "product_id" => pencil, "quantity" => dec("10"), "discount" => dec("5") }),
                    Cmd::Create(vals! { "kind" => "note", "name" => "깎아 달라고 할 손님" }),
                ],
            },
        )?;
        tx.post(order::MODEL, order, "외상이 많으니 조심")?;
        Ok((order, customer))
    })?;
    Ok(Desk {
        office,
        order,
        customer,
    })
}

impl Desk {
    /// What an administrator does before anything can go.
    fn connect(&self) -> Res<i64> {
        self.office.system(|tx| {
            let wanted = field("name").is_in(vec![
                Value::from("send/sale.order"),
                Value::from("receive/mail.reply"),
            ]);
            let tasks = tx.search("ir.task", wanted)?;
            assert_eq!(tasks.len(), 2);
            let vals = vals! { "name" => "메일", "task_ids" => tasks };
            let connection = tx.create("ir.connection", vals)?;
            tx.new_token(connection)?;
            Ok(connection)
        })
    }

    fn at_form(&self, user: i64) -> Res<Browser<'_>> {
        let mut page = self.office.browser(user)?;
        page.visit(&format!("form/sale.order/{}", self.order))?;
        Ok(page)
    }

    fn as_connector<T, F: FnOnce(&mut Tx) -> Res<T>>(&self, connection: i64, work: F) -> Res<T> {
        let account = self
            .office
            .system(|tx| tx.link("ir.connection", connection, "user_id"))?;
        self.office.app.run(&Ctx::user(account.unwrap()), work)
    }

    fn state(&self) -> Res<String> {
        let order = self.order;
        self.office
            .system(|tx| tx.text(order::MODEL, order, "state"))
    }
}

#[test]
fn a_quotation_goes_as_a_letter_and_its_answer_comes_back() -> Res<()> {
    let desk = desk()?;
    let connection = desk.connect()?;
    let mut page = desk.at_form(desk.office.people.ann)?;
    click(&mut page, "run_mail")?;
    assert_eq!(words(&page, "dialog", "/answers/to/0/cells/address"), HER);
    let body = words(&page, "dialog", "/answers/body");
    for part in [
        "들꽃 문구 귀하",
        "연필: 10",
        "₩1,200, 할인 5% = ₩11,400",
        "합계: ₩",
        "토요일에도 받습니다.",
    ] {
        assert!(body.contains(part), "{part} in {body}");
    }
    for secret in ["720", "깎아", "외상", "이익", "원가"] {
        assert!(!body.contains(secret), "{secret} in {body}");
    }
    answer(&mut page, "body", Json::from("이렇게 드립니다."));
    submit(&mut page, "mail")?;
    assert!(page.notice().contains("보낼 것에"), "{}", page.notice());
    assert_eq!(desk.state()?, "sent", "a draft counts as sent from now on");

    let parcels = desk.as_connector(connection, |tx| tx.take_messages(connection, 10))?;
    assert_eq!(parcels.len(), 1);
    let letter = &parcels[0].letter;
    assert_eq!(
        (letter.other.as_str(), letter.body.as_str()),
        (HER, "이렇게 드립니다.")
    );
    assert!(letter.subject.contains("견적 S"), "{}", letter.subject);

    let parts = Json::obj(vec![
        ("reply", Json::from(parcels[0].reply.as_str())),
        ("sender", Json::from(HER)),
        ("body", Json::from("그대로 주문합니다.")),
        ("is_verified", Json::from(true)),
        ("is_automatic", Json::from(false)),
    ]);
    desk.as_connector(connection, |tx| {
        tx.receive(connection, "mail.reply", "1", &parts)
    })?;
    let page = desk.at_form(desk.office.people.ann)?;
    assert!(
        page.data("main", "/log")
            .to_string()
            .contains("그대로 주문합니다.")
    );
    // The books read orders, and not what is said with customers.
    let page = desk.at_form(desk.office.people.clerk)?;
    assert!(!page.data("main", "").to_string().contains("그대로 주문"));
    Ok(())
}

#[test]
fn nothing_is_written_that_could_not_go() -> Res<()> {
    let desk = desk()?;
    let mut page = desk.at_form(desk.office.people.ann)?;
    click(&mut page, "run_mail")?;
    assert!(
        page.notice().contains("연결이 없습니다"),
        "{}",
        page.notice()
    );
    desk.connect()?;
    let address = |to: &str| {
        let customer = desk.customer;
        desk.office
            .system(|tx| tx.set(partner::MODEL, customer, "email", to))
    };
    address("")?;
    click(&mut page, "run_mail")?;
    assert!(page.notice().contains("이메일이 적혀"), "{}", page.notice());
    // It goes where the person has seen it to go, or not at all.
    address(HER)?;
    click(&mut page, "run_mail")?;
    address("other@example.com")?;
    submit(&mut page, "mail")?;
    let shown = words(&page, "dialog", "/notice");
    assert!(shown.contains("바뀌었습니다"), "{shown}");
    assert_eq!(desk.state()?, "draft");
    let count = desk
        .office
        .system(|tx| tx.count("mail.message", Domain::All))?;
    assert_eq!(count, 0);
    // Nor does the browser choose the address.
    click(&mut page, "run_mail")?;
    answer(
        &mut page,
        "to/0/cells/address",
        Json::from("thief@example.com"),
    );
    submit(&mut page, "mail")?;
    assert_eq!(desk.state()?, "draft");
    Ok(())
}

#[test]
fn prices_of_lines_are_not_sent_from_an_empty_quotation() -> Res<()> {
    let desk = desk()?;
    desk.connect()?;
    let order = desk.order;
    desk.office.system(|tx| {
        let all = tx.links(order::MODEL, order, "line_ids")?;
        tx.delete(line::MODEL, &all)
    })?;
    let mut page = desk.at_form(desk.office.people.ann)?;
    click(&mut page, "run_mail")?;
    assert!(!page.notice().is_empty());
    Ok(())
}
