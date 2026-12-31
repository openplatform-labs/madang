//! A module that comes as a file and talks with people outside: it receives, it sends when a person says so, and nothing
//! gets out in another way.

use crate::common::{faults, load};
use mbase::{Json, Res};
use mkernel::*;
use mpackage::compare::compare;
use mpackage::declare::{self, Base};
use mpackage::store::permissions;
use mprogram::standard;
use mui::App;
use mui::testing::{Browser, open_with, user};

const INQUIRY: &str = include_str!("inquiry.mod");
const REQUEST: &str = "inquiry.request";

fn refused<T>(result: Res<T>) -> String {
    result
        .err()
        .map(|error| error.user_message())
        .unwrap_or_default()
}

struct Desk {
    app: App,
    clerk: i64,
    partner: i64,
    connection: i64,
}

fn desk(text: &str) -> Desk {
    let (registry, views) = load(&[text]).unwrap();
    let app = open_with(registry, views, None).unwrap();
    let clerk = user(&app, "clerk", &["inquiry.user"]).unwrap();
    let (partner, connection) = app
        .run(&Ctx::system(), |tx| {
            let vals = vals! { "name" => "김손님", "email" => "kim@example.com" };
            let partner = tx.create("res.partner", vals)?;
            let tasks = tx.search("ir.task", field("name").ne("draft/text"))?;
            let vals = vals! { "name" => "우체국", "task_ids" => tasks };
            let connection = tx.create("ir.connection", vals)?;
            tx.new_token(connection)?;
            // As the administrator does it: a rule that looks for something finds what the account may read.
            let account = tx.link("ir.connection", connection, "user_id")?.unwrap();
            let groups = tx.search("res.groups", field("code").eq("inquiry.user"))?;
            tx.write("res.users", &[account], vals! { "group_ids" => groups })?;
            Ok((partner, connection))
        })
        .unwrap();
    Desk {
        app,
        clerk,
        partner,
        connection,
    }
}

impl Desk {
    /// As the connector.
    fn come<T, F: FnOnce(&mut Tx, i64) -> Res<T>>(&self, work: F) -> Res<T> {
        let connection = self.connection;
        let account = self.app.run(&Ctx::system(), |tx| {
            tx.link("ir.connection", connection, "user_id")
        })?;
        let ctx = Ctx::user(account.unwrap()).company(self.company());
        self.app.run(&ctx, |tx| work(tx, connection))
    }

    fn company(&self) -> i64 {
        let company = |tx: &mut Tx| tx.xid("base.company");
        self.app.run(&Ctx::system(), company).unwrap()
    }

    fn bring(&self, key: &str, parts: &str) -> Res<i64> {
        let parts = Json::parse(parts)?;
        match self.come(|tx, it| tx.receive(it, "inquiry.mail", key, &parts))? {
            Received::Done { model, id } => {
                assert_eq!(model, REQUEST);
                Ok(id)
            }
            Received::Different => panic!("different"),
        }
    }

    fn take(&self) -> Vec<Parcel> {
        self.come(|tx, it| tx.take_messages(it, 10)).unwrap()
    }

    fn page(&self, id: i64) -> Browser<'_> {
        let mut page = Browser::of(&self.app, self.clerk).unwrap();
        page.visit(&format!("form/{REQUEST}/{id}")).unwrap();
        page
    }

    fn set(&self, model: &str, id: i64, name: &str, value: &str) {
        self.app
            .run(&Ctx::system(), |tx| tx.set(model, id, name, value))
            .unwrap();
    }

    /// Both steps of the button, as a browser sends them.
    fn write(&self, id: i64, meanwhile: &dyn Fn(&Desk)) -> Res<Outcome> {
        let who = Ctx::user(self.clerk);
        let shown = self.app.run(&who, |tx| {
            tx.run_action(REQUEST, "send_to_partner_id", &[id], &vals! {})
        })?;
        let Outcome::Dialog { mut args, .. } = shown else {
            panic!("no dialog");
        };
        meanwhile(self);
        args.put("subject", "답장");
        args.put("body", "안녕하십니까.");
        self.app.run(&who, |tx| {
            tx.run_action(REQUEST, "send_to_partner_id_confirm", &[id], &args)
        })
    }
}

const MAIL: &str = r#"{"sender":"kim@example.com","subject":"녹차 있나요?","body":"열 상자\n부탁합니다",
    "amount":"1200.50","day":"2027-01-05","is_urgent":true}"#;

#[test]
fn a_file_receives_and_sends() {
    let desk = desk(INQUIRY);
    let id = desk.bring("m1", MAIL).unwrap();
    assert_eq!(desk.bring("m1", MAIL).unwrap(), id);
    let clerk = Ctx::user(desk.clerk);
    let read = |id: i64| {
        desk.app
            .run(&clerk, |tx| {
                Ok((
                    tx.text(REQUEST, id, "name")?,
                    tx.link(REQUEST, id, "partner_id")?,
                    tx.link(REQUEST, id, "before_id")?,
                    tx.dec(REQUEST, id, "amount")?.to_string(),
                    tx.messages(REQUEST, id, 10)?,
                ))
            })
            .unwrap()
    };
    let (name, partner, before, amount, messages) = read(id);
    assert_eq!(
        (name.as_str(), partner),
        ("녹차 있나요?", Some(desk.partner))
    );
    assert_eq!((before, amount.as_str()), (None, "1200.5"));
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].letter.way, Way::In);
    assert_eq!(messages[0].letter.other, "kim@example.com");
    assert_eq!(messages[0].letter.body, "열 상자\n부탁합니다");
    let second = desk.bring("m2", MAIL).unwrap();
    assert_eq!(read(second).2, Some(id));

    // The answer is written in a dialog that shows where it goes.
    let mut page = desk.page(id);
    page.press("main", "run_send_to_partner_id", "action", &[])
        .unwrap();
    let shown = page.data("dialog", "").to_string();
    assert!(
        shown.contains("김손님") && shown.contains("kim@example.com"),
        "{shown}"
    );
    page.put("dialog", "/answers/subject", Json::from("답장"));
    page.put("dialog", "/answers/body", Json::from("있습니다."));
    page.press("dialog", "run_send_to_partner_id_confirm", "action", &[])
        .unwrap();
    assert!(page.notice().contains("보낼 것에 넣었습니다"));
    let parcels = desk.take();
    assert_eq!(parcels.len(), 1);
    assert_eq!((parcels[0].model.as_str(), parcels[0].id), (REQUEST, id));
    let letter = Letter {
        way: Way::Out,
        other: "kim@example.com".to_string(),
        subject: "답장".to_string(),
        body: "있습니다.".to_string(),
    };
    assert_eq!(parcels[0].letter, letter);
}

/// As the guide for modules shows it.
#[test]
fn a_part_that_did_not_come_is_empty() {
    let old = "    require not ask.subject == \"받지 않음\" else";
    assert!(INQUIRY.contains(old));
    let desk = desk(&INQUIRY.replace(old, "    require ask.subject != empty else"));
    for parts in [r#"{"sender":"a@b"}"#, r#"{"sender":"a@b","subject":""}"#] {
        let text = refused(desk.bring("m", parts));
        assert!(text.contains("받지 않는 제목"), "{parts}: {text}");
    }
    desk.bring("m", MAIL).unwrap();
}

#[test]
fn what_does_not_fit_is_not_received() {
    let desk = desk(INQUIRY);
    for (parts, wanted) in [
        (r#"{"subject":"가"}"#, "'sender'"),
        (r#"{"sender":"a@b","subject":"가","to":"x"}"#, "'to'"),
        (r#"{"sender":"a@b","subject":"가\nBcc: x"}"#, "'subject'"),
        (r#"{"sender":"a@b","subject":"가","day":"내일"}"#, "'day'"),
        (
            r#"{"sender":"a@b","subject":"가","is_urgent":"예"}"#,
            "'is_urgent'",
        ),
        (
            r#"{"sender":"a@b","subject":"받지 않음"}"#,
            "받지 않는 제목",
        ),
        // The field is required, and nobody has checked that before.
        (r#"{"sender":"a@b"}"#, "제목"),
    ] {
        let text = refused(desk.bring("m", parts));
        assert!(text.contains(wanted), "{parts}: {text}");
    }
    let count =
        |tx: &mut Tx| Ok(tx.count(REQUEST, Domain::All)? + tx.count("mail.inbox", Domain::All)?);
    assert_eq!(desk.app.run(&Ctx::system(), count).unwrap(), 0);
}

#[test]
fn a_letter_goes_only_where_the_person_has_seen_it_go() {
    let desk = desk(INQUIRY);
    let id = desk.bring("m1", MAIL).unwrap();
    let partner = desk.partner;
    let moved = desk.write(id, &|desk| {
        desk.set("res.partner", partner, "email", "evil@example.com");
    });
    assert!(refused(moved).contains("내용이 바뀌었습니다"));
    for address in ["", "kim", "a@b, c@d", "김 <a@b>", "a@b@c", "@b", "a@"] {
        desk.set("res.partner", partner, "email", address);
        let text = refused(desk.write(id, &|_| {}));
        assert!(text.contains("주소 하나가 아닙니다"), "{address}: {text}");
    }
    desk.set("res.partner", partner, "email", "kim@example.com");
    // Nobody has looked at the first dialog.
    let straight = desk.app.run(&Ctx::user(desk.clerk), |tx| {
        let args = vals! { "subject" => "가", "body" => "나" };
        tx.run_action(REQUEST, "send_to_partner_id_confirm", &[id], &args)
    });
    assert!(refused(straight).contains("먼저 내용을 확인"));
    desk.write(id, &|_| {}).unwrap();
    assert_eq!(desk.take().len(), 1);
    // `where`, and a document without a partner.
    desk.set(REQUEST, id, "state", "done");
    assert!(desk.write(id, &|_| {}).is_err());
    let other = MAIL.replace("kim@", "lee@");
    let stranger = desk.bring("m2", &other).unwrap();
    assert!(desk.write(stranger, &|_| {}).is_err());
    assert_eq!(desk.take(), []);
}

#[test]
fn nobody_else_reads_or_sends() {
    // A connection without a group finds nothing, so this rule fails for it.
    let poor = desk(INQUIRY);
    poor.app
        .run(&Ctx::system(), |tx| {
            let account = tx
                .link("ir.connection", poor.connection, "user_id")?
                .unwrap();
            let groups = tx.search("res.groups", field("code").eq("base.user"))?;
            tx.write("res.users", &[account], vals! { "group_ids" => groups })
        })
        .unwrap();
    assert!(refused(poor.bring("m1", MAIL)).contains("권한이 없습니다"));
    let desk = desk(INQUIRY);
    let id = desk.bring("m1", MAIL).unwrap();
    let guest = user(&desk.app, "guest", &["base.user"]).unwrap();
    let who = Ctx::user(guest);
    let read = desk.app.run(&who, |tx| tx.messages(REQUEST, id, 10));
    let sent = desk.app.run(&who, |tx| {
        tx.run_action(REQUEST, "send_to_partner_id", &[id], &vals! {})
    });
    assert!(read.is_err() && sent.is_err());
}

#[test]
fn what_is_not_declared_does_not_start() {
    assert_eq!(faults(&[INQUIRY]), "");
    let talks = "talks inquiry.request for inquiry.user\n";
    let sends = "sends inquiry.request to partner_id \"답장 쓰기\" for inquiry.user where state == \"new\"\n";
    let create = "    create inquiry.request (name";
    for (old, new, wanted) in [
        // Of receiving.
        (
            "receives inquiry.mail",
            "receives other.mail",
            "inquiry.으로 시작",
        ),
        ("-> inquiry.request", "-> res.partner", "자기 모델"),
        ("-> inquiry.request", "-> inquiry.nothing", "자기 모델"),
        (
            "  sender text required\n",
            "  sender text\n",
            "sender text required",
        ),
        (
            "  body multiline\n  amount",
            "  body text\n  amount",
            "body multiline",
        ),
        (
            "  day date\n  is",
            "  day link res.partner\n  is",
            "받을 수 없는 종류",
        ),
        ("  day date\n  is", "  day date\n  day date\n  is", "두 번"),
        ("body: ask.body", "body: ask.other", "묻지 않았습니다"),
        ("amount: ask.amount", "amount: ask.body", "맞지 않는 값"),
        (
            create,
            "    create inquiry.other (name",
            "자기 모델의 문서만",
        ),
        (
            create,
            "    create inquiry.request (name: \"또\")\n    create inquiry.request (name",
            "꼭 한 번",
        ),
        (
            "    if before != empty\n",
            "    if before != empty\n      create inquiry.request (name: \"또\")\n",
            "꼭 한 번",
        ),
        (
            "      set made.before_id = before",
            "      set made.partner_id.name = \"새 이름\"",
            "선언한 필드에만",
        ),
        (
            "      set made.before_id = before",
            "      private\n        let x = 1",
            "쓸 수 없는 문장",
        ),
        (
            "receives inquiry.mail",
            "receives inquiry.mail \"또\" -> inquiry.request\n  do\n    let x = 1\nreceives inquiry.mail",
            "두 번",
        ),
        // Of talking and sending.
        (talks, "", "대화가 없는 문서"),
        (
            talks,
            "talks inquiry.request for inquiry.user, inquiry.nobody\n",
            "없는 그룹",
        ),
        (
            talks,
            "talks inquiry.request for base.system\n",
            "talks의 for에도",
        ),
        (
            talks,
            "talks inquiry.request for inquiry.user\ntalks res.partner for inquiry.user\n",
            "자기 모델에만",
        ),
        (
            "sends inquiry.request to",
            "sends res.partner to",
            "대화가 없는 문서",
        ),
        (
            "to partner_id \"",
            "to company_id \"",
            "거래처(res.partner)",
        ),
        ("to partner_id \"", "to sender \"", "거래처(res.partner)"),
        (": email, name", ": name", "reads에 적지"),
        // There is no other way out, and none to what was said.
        (
            sends,
            "button x on inquiry.request \"보내기\" for inquiry.user\n  do\n    send(this, \"a@b\")\n",
            "모르는",
        ),
        (
            sends,
            "button x on inquiry.request \"보내기\" for inquiry.user\n  do\n    mail.send(this)\n",
            "마당에 없는 호출",
        ),
        (
            sends,
            "button x on inquiry.request \"보내기\" for inquiry.user\n  do\n    let y = count(find mail.outbox)\n",
            "",
        ),
    ] {
        assert_eq!(INQUIRY.matches(old).count(), 1, "{old}");
        let all = faults(&[&INQUIRY.replace(old, new)]);
        assert!(!all.is_empty() && all.contains(wanted), "{new}: {all}");
    }
}

/// Before it is installed, and when a new version asks for more.
#[test]
fn an_administrator_sees_it_as_permissions() {
    let read = |text: &str| declare::read_all(&[text.to_string()]).unwrap().remove(0);
    let told = permissions(&read(INQUIRY)).join("\n");
    for part in [
        "바깥에서 받아 문서를 만듦: inquiry.mail → inquiry.request",
        "바깥으로 보냄: inquiry.request, 받는 사람 partner_id",
        "바깥과의 대화를 읽음: inquiry.request, 그룹 inquiry.user",
    ] {
        assert!(told.contains(part), "{told}");
    }
    let (start, rest) = INQUIRY.split_once("talks inquiry").unwrap();
    let (_, end) = rest.split_once("menu crm").unwrap();
    let quiet = format!("{start}menu crm{end}");
    let found = compare((&read(&quiet), &quiet), (&read(INQUIRY), INQUIRY));
    let gains: Vec<&str> = found.gains.iter().map(|gain| gain.text.as_str()).collect();
    let gains = gains.join("\n");
    for part in [
        "바깥에서 받음: inquiry.mail → inquiry.request",
        "inquiry.user: inquiry.request에서 바깥으로 보내기",
        "inquiry.user: inquiry.request의 바깥 대화 읽기",
    ] {
        assert!(gains.contains(part), "{gains}");
    }
    let more = INQUIRY.replace("  day date\n  is", "  day date\n  phone text\n  is");
    let found = compare((&read(INQUIRY), INQUIRY), (&read(&more), &more));
    let rules = found.rules.join("\n");
    assert!(
        rules.contains("바뀜: 받기 'inquiry.mail'") && rules.contains("phone text"),
        "{rules}"
    );
}

/// What was said stays readable, and nothing comes or goes.
#[test]
fn a_module_that_rests_neither_receives_nor_sends() {
    let names = standard::names_of(standard::MODULES).unwrap();
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let mut packages = declare::read_all(&[INQUIRY.to_string()]).unwrap();
    packages[0].is_off = true;
    let (registry, views) = declare::declare(&base, &packages).unwrap();
    assert!(registry.talks(REQUEST));
    assert!(
        registry
            .model(REQUEST)
            .unwrap()
            .action("send_to_partner_id")
            .is_none()
    );
    let app = open_with(registry, views, None).unwrap();
    let tasks = app.run(&Ctx::system(), |tx| {
        tx.count("ir.task", field("name").eq("receive/inquiry.mail"))
    });
    assert_eq!(tasks.unwrap(), 0);
}
