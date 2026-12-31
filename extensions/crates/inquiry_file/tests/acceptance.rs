use mbase::{Error, Json, Res};
use mkernel::{Ctx, Domain, Received, Way, field, vals};
use mpackage::declare::{self, Base};
use mprogram::standard;
use mui::App;
use mui::testing::{Browser, open_with, user};

const FILE: &str = include_str!("../../../packages/inquiry.mod");
const INQUIRY: &str = "inquiry.request";
const GROUP: &str = "inquiry.user";
const MAIL: &str = r#"{"sender":"boram@example.com","subject":"종이별 견적","body":"열 상자 부탁해요.","is_verified":true}"#;
const NO_SUBJECT: &str = r#"{"sender":"boram@example.com","is_verified":false}"#;

struct Desk {
    app: App,
    clerk: i64,
    company: i64,
    other_company: i64,
    partner: i64,
    connection: i64,
    account: i64,
}

fn desk() -> Res<Desk> {
    let names = standard::names_of(standard::MODULES)?;
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let (registry, channels) = declare::load(&base, &[FILE.to_string()])
        .map_err(|faults| Error::Bug(format!("{faults:?}")))?;
    let app = open_with(registry, channels, None)?;
    let clerk = user(&app, "paperstar-clerk", &[GROUP, "sales.all"])?;
    let (company, other_company, partner, connection, account) = app.run(&Ctx::system(), |tx| {
        let company = tx.xid("base.company")?;
        let currency = tx.get("res.company", company, "currency_id")?;
        let other_company = tx.create(
            "res.company",
            vals! {
                "name" => "여울별 상회", "currency_id" => currency
            },
        )?;
        let partner = tx.create(
            "res.partner",
            vals! {
                "name" => "종이별 공방", "email" => "boram@example.com"
            },
        )?;
        let tasks = tx.search("ir.task", field("name").ne("draft/text"))?;
        let connection = tx.create(
            "ir.connection",
            vals! {
                "name" => "종이별 우체통", "company_id" => company, "task_ids" => tasks
            },
        )?;
        tx.new_token(connection)?;
        let account = tx
            .link("ir.connection", connection, "user_id")?
            .ok_or_else(|| Error::Bug("연결 계정이 없습니다.".to_string()))?;
        let groups = tx.search("res.groups", field("code").eq(GROUP))?;
        tx.write("res.users", &[account], vals! { "group_ids" => groups })?;
        Ok((company, other_company, partner, connection, account))
    })?;
    Ok(Desk {
        app,
        clerk,
        company,
        other_company,
        partner,
        connection,
        account,
    })
}

impl Desk {
    fn receive(&self, key: &str, mail: &str) -> Res<Received> {
        let parts = Json::parse(mail)?;
        let ctx = Ctx::user(self.account).company(self.company);
        self.app.run(&ctx, |tx| {
            tx.receive(self.connection, "inquiry.mail", key, &parts)
        })
    }

    fn bring(&self, key: &str, mail: &str) -> Res<i64> {
        match self.receive(key, mail)? {
            Received::Done { model, id } => {
                assert_eq!(model, INQUIRY);
                Ok(id)
            }
            Received::Different => Err(Error::Bug("같은 키의 다른 내용".to_string())),
        }
    }

    fn partner_of(&self, id: i64) -> Res<Option<i64>> {
        self.app.run(&Ctx::user(self.clerk), |tx| {
            tx.link(INQUIRY, id, "partner_id")
        })
    }
}

#[test]
fn receipt_creates_one_inquiry_and_one_conversation() -> Res<()> {
    let desk = desk()?;
    let id = desk.bring("paperstar-one", MAIL)?;
    assert_eq!(desk.bring("paperstar-one", MAIL)?, id);
    assert!(matches!(
        desk.receive("paperstar-one", NO_SUBJECT)?,
        Received::Different
    ));
    assert_eq!(desk.partner_of(id)?, Some(desk.partner));
    desk.app.run(&Ctx::user(desk.clerk), |tx| {
        assert_eq!(tx.count(INQUIRY, Domain::All)?, 1);
        assert_eq!(tx.text(INQUIRY, id, "name")?, "종이별 견적");
        assert_eq!(tx.text(INQUIRY, id, "state")?, "new");
        assert!(tx.flag(INQUIRY, id, "is_verified")?);
        let letters = tx.messages(INQUIRY, id, 10)?;
        assert_eq!(letters.len(), 1);
        let letter = &letters
            .first()
            .ok_or_else(|| Error::Bug("대화가 없습니다.".to_string()))?
            .letter;
        assert_eq!(letter.way, Way::In);
        assert_eq!(letter.other, "boram@example.com");
        assert_eq!(letter.body, "열 상자 부탁해요.");
        Ok(())
    })
}

#[test]
fn no_subject_and_unverified_addresses_are_kept_without_a_partner() -> Res<()> {
    let desk = desk()?;
    for (key, mail) in [
        ("missing-subject", NO_SUBJECT),
        (
            "blank-subject",
            r#"{"sender":"boram@example.com","subject":"","is_verified":false}"#,
        ),
    ] {
        let id = desk.bring(key, mail)?;
        assert_eq!(desk.partner_of(id)?, None);
        desk.app.run(&Ctx::user(desk.clerk), |tx| {
            assert_eq!(tx.text(INQUIRY, id, "name")?, "(제목 없음)");
            assert!(!tx.flag(INQUIRY, id, "is_verified")?);
            Ok(())
        })?;
    }
    assert!(
        desk.receive("missing-sender", r#"{"is_verified":true}"#)
            .is_err()
    );
    Ok(())
}

#[test]
fn two_matching_partners_leave_the_inquiry_unassigned() -> Res<()> {
    let desk = desk()?;
    desk.app.run(&Ctx::system(), |tx| {
        tx.create("res.partner", vals! {
            "name" => "여울별 가게", "email" => "boram@example.com", "company_id" => desk.other_company
        })?;
        Ok(())
    })?;
    assert_eq!(
        desk.partner_of(desk.bring("one-visible", MAIL)?)?,
        Some(desk.partner)
    );
    desk.app.run(&Ctx::system(), |tx| {
        tx.create("res.partner", vals! {
            "name" => "달그림 공방", "email" => "boram@example.com", "company_id" => desk.company
        })?;
        Ok(())
    })?;
    assert_eq!(desk.partner_of(desk.bring("two-visible", MAIL)?)?, None);
    Ok(())
}

#[test]
fn each_company_and_the_inquiry_group_have_their_own_access() -> Res<()> {
    let desk = desk()?;
    let other = user(&desk.app, "riverstar-clerk", &[GROUP])?;
    let guest = user(&desk.app, "paperstar-guest", &["base.user"])?;
    let id = desk.bring("first-company", MAIL)?;
    let other_id = desk.app.run(&Ctx::system(), |tx| {
        tx.write(
            "res.users",
            &[other],
            vals! {
                "company_id" => desk.other_company, "company_ids" => vec![desk.other_company]
            },
        )?;
        tx.create(
            INQUIRY,
            vals! { "company_id" => desk.other_company, "name" => "여울별 문의" },
        )
    })?;
    for (user, own, hidden) in [(desk.clerk, id, other_id), (other, other_id, id)] {
        desk.app.run(&Ctx::user(user), |tx| {
            assert_eq!(tx.search(INQUIRY, Domain::All)?, vec![own]);
            assert!(tx.messages(INQUIRY, hidden, 10).is_err());
            assert!(tx.set(INQUIRY, hidden, "state", "done").is_err());
            Ok(())
        })?;
    }
    assert!(
        desk.app
            .run(&Ctx::user(guest), |tx| tx.messages(INQUIRY, id, 10))
            .is_err()
    );
    Ok(())
}

#[test]
fn a_quote_must_match_company_and_selected_partner() -> Res<()> {
    let desk = desk()?;
    let id = desk.bring("with-quote", MAIL)?;
    let other_clerk = user(&desk.app, "riverstar-seller", &["sales.all"])?;
    let (quote, wrong_customer, wrong_company) = desk.app.run(&Ctx::system(), |tx| {
        tx.write("res.users", &[other_clerk], vals! {
            "company_id" => desk.other_company, "company_ids" => vec![desk.other_company]
        })?;
        let other_partner = tx.create("res.partner", vals! { "name" => "여울별 상점" })?;
        let quote = tx.create("sale.order", vals! { "partner_id" => desk.partner, "company_id" => desk.company, "user_id" => desk.clerk })?;
        let wrong_customer = tx.create("sale.order", vals! { "partner_id" => other_partner, "company_id" => desk.company, "user_id" => desk.clerk })?;
        let warehouse = tx.create("stock.warehouse", vals! {
            "name" => "여울별 창고", "code" => "RIV", "company_id" => desk.other_company
        })?;
        let wrong_company = tx.create("sale.order", vals! {
            "partner_id" => desk.partner, "company_id" => desk.other_company, "warehouse_id" => warehouse, "user_id" => other_clerk
        })?;
        Ok((quote, wrong_customer, wrong_company))
    })?;
    let clerk = Ctx::user(desk.clerk);
    for mismatched in [wrong_customer, wrong_company] {
        assert!(
            desk.app
                .run(&clerk, |tx| tx.set(INQUIRY, id, "order_id", mismatched))
                .is_err()
        );
    }
    desk.app
        .run(&clerk, |tx| tx.set(INQUIRY, id, "order_id", quote))?;
    assert!(
        desk.app
            .run(&clerk, |tx| {
                let other = tx
                    .link("sale.order", wrong_customer, "partner_id")?
                    .ok_or_else(|| Error::Bug("견적의 거래처가 없습니다.".to_string()))?;
                tx.set("sale.order", quote, "partner_id", other)
            })
            .is_err()
    );
    let without_partner = desk.bring("without-partner", NO_SUBJECT)?;
    desk.app.run(&clerk, |tx| {
        tx.set(INQUIRY, without_partner, "order_id", wrong_customer)
    })?;
    assert!(
        desk.app
            .run(&clerk, |tx| tx.set(
                INQUIRY,
                without_partner,
                "partner_id",
                desk.partner
            ))
            .is_err()
    );
    Ok(())
}

#[test]
fn crm_menu_distinguishes_mail_inquiries_from_sales_inquiries() -> Res<()> {
    let desk = desk()?;
    let page = Browser::of(&desk.app, desk.clerk)?;
    let rail = page.data("shell", "/rail");
    let crm = rail
        .as_arr()
        .and_then(|items| items.iter().find(|item| item.str("id") == Ok("crm")))
        .ok_or_else(|| Error::Bug("기회 메뉴가 없습니다.".to_string()))?;
    let children = crm.arr("children")?;
    for (label, location) in [
        ("문의", "list/crm.inquiry"),
        ("메일 문의", "list/inquiry.request"),
    ] {
        let locations = children
            .iter()
            .filter(|item| item.str("label") == Ok(label))
            .map(|item| item.str("location"))
            .collect::<Res<Vec<_>>>()?;
        assert_eq!(locations, [location], "{label}");
    }
    Ok(())
}

#[test]
fn list_and_document_show_inquiry_work_and_the_send_dialog() -> Res<()> {
    let desk = desk()?;
    let unknown = desk.bring("unchecked", NO_SUBJECT)?;
    let known = desk.bring("checked", MAIL)?;
    let mut page = Browser::of(&desk.app, desk.clerk)?;
    page.visit("list/inquiry.request")?;
    let list = format!("{:?} {}", page.components("main"), page.data("main", ""));
    for label in ["새 문의", "내 문의", "보낸 주소 확인됨"] {
        assert!(list.contains(label), "{label}: {list}");
    }
    page.visit(&format!("form/{INQUIRY}/{unknown}"))?;
    let doc = format!("{:?} {}", page.components("main"), page.data("main", ""));
    assert!(
        doc.contains("메일 서버가 보낸 주소를 확인하지 못했습니다."),
        "{doc}"
    );
    assert!(
        page.press("main", "run_send_to_partner_id", "action", &[])
            .is_err()
    );
    page.visit(&format!("form/{INQUIRY}/{known}"))?;
    page.press("main", "run_send_to_partner_id", "action", &[])?;
    assert!(
        page.data("dialog", "")
            .to_string()
            .contains("boram@example.com")
    );
    page.put("dialog", "/answers/subject", Json::from("종이별 안내"));
    page.put(
        "dialog",
        "/answers/body",
        Json::from("열 상자를 준비했습니다."),
    );
    page.press("dialog", "run_send_to_partner_id_confirm", "action", &[])?;
    let connection = Ctx::user(desk.account).company(desk.company);
    let parcels = desk
        .app
        .run(&connection, |tx| tx.take_messages(desk.connection, 10))?;
    let [parcel] = parcels.as_slice() else {
        return Err(Error::Bug("발신함에 한 건이 있어야 합니다.".to_string()));
    };
    assert_eq!((parcel.model.as_str(), parcel.id), (INQUIRY, known));
    assert_eq!(parcel.letter.other, "boram@example.com");
    assert_eq!(parcel.letter.body, "열 상자를 준비했습니다.");
    Ok(())
}
