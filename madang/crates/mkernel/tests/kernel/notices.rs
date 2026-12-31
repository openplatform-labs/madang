//! What goes to the chat of a person says only which record, and goes only while they may still hear of it.

use crate::messages::{SECRET, connect, declared, letter};
use crate::shop::{Shop, clock, day, fill, open, refused};
use mbase::{Error, Res};
use mkernel::*;

const ORDER: &str = "shop.order";

/// Takes something from a user.
type Loss = fn(&mut Tx, i64) -> Res<()>;

struct Desk {
    shop: Shop,
    order: i64,
    /// Does things.
    kim: i64,
    /// Follows, reads letters, and has a chat.
    lee: i64,
    connection: i64,
    token: String,
}

fn desk() -> Desk {
    let mut b = declared();
    b.group("shop.boss", "이력을 보는 사람", &["shop.clerk"]);
    b.extend(ORDER)
        .change("note", |it| it.tracked())
        .history_for(&["shop.boss"])
        .done()
        .unwrap();
    furnish(open(b).unwrap())
}

fn furnish(mut shop: Shop) -> Desk {
    let tea = shop.tea;
    let order = shop.order(&[(tea, 1)]).unwrap();
    let kim = shop.user("kim", &["shop.mouth", "shop.boss"]).unwrap();
    let lee = shop.user("lee", &["shop.mouth", "shop.boss"]).unwrap();
    let (connection, token) = connect(&mut shop, None);
    shop.run(|tx| tx.set("res.users", lee, "chat_id", "U-LEE"))
        .unwrap();
    let mut desk = Desk {
        shop,
        order,
        kim,
        lee,
        connection,
        token,
    };
    desk.follow(lee);
    desk
}

impl Desk {
    fn as_user<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, who: i64, work: F) -> Res<T> {
        self.shop.db.run(&Ctx::user(who), work)
    }

    fn follow(&mut self, who: i64) {
        let order = self.order;
        self.as_user(who, |tx| tx.follow_record(ORDER, order, true))
            .unwrap();
    }

    fn come<T, F: FnOnce(&mut Tx, i64) -> Res<T>>(&mut self, work: F) -> Res<T> {
        let (connection, token) = (self.connection, self.token.clone());
        let ctx = self.shop.run(|tx| tx.connected(connection, &token))?;
        let ctx = ctx.ok_or_else(|| Error::Access("no token".to_string()))?;
        self.shop.db.run(&ctx, |tx| work(tx, connection))
    }

    fn take(&mut self) -> Vec<Parcel> {
        self.come(|tx, it| tx.take_messages(it, 10)).unwrap()
    }

    fn end(&mut self, parcel: &Parcel, end: End) -> bool {
        self.come(|tx, it| {
            tx.end_parcel(
                it,
                (parcel.no, parcel.mark.as_str(), parcel.attempt),
                end,
                "",
            )
        })
        .unwrap()
    }

    fn note(&mut self, text: &str) {
        let order = self.order;
        self.as_user(self.kim, |tx| tx.post(ORDER, order, text))
            .unwrap();
    }

    fn look(&mut self) {
        let order = self.order;
        self.as_user(self.lee, |tx| tx.see_record(ORDER, order))
            .unwrap();
    }
}

#[test]
fn a_notice_says_which_record_and_no_more() {
    let mut desk = desk();
    desk.note(SECRET);
    let taken = desk.take();
    let [notice] = taken.as_slice() else {
        panic!("{taken:?}");
    };
    assert_eq!(notice.kind, ParcelKind::Notice);
    assert_eq!((notice.model.as_str(), notice.id), (ORDER, desk.order));
    assert_eq!(notice.letter.other, "U-LEE");
    let order = desk.order;
    let number = desk.shop.run(|tx| tx.text(ORDER, order, "name")).unwrap();
    let label = desk
        .shop
        .run(|tx| Ok(tx.registry().model(ORDER)?.label.clone()))
        .unwrap();
    let wanted = if number.is_empty() {
        format!("{label} #{order}")
    } else {
        format!("{label} {number}")
    };
    assert_eq!(notice.letter.subject, wanted);
    assert_eq!(
        (notice.letter.body.as_str(), notice.reply.as_str()),
        ("", "")
    );
    assert!(!format!("{notice:?}").contains(SECRET));
    assert!(desk.end(notice, End::Sent));
    assert!(desk.take().is_empty());
}

#[test]
fn one_is_enough_until_the_user_has_been_there() {
    let mut desk = desk();
    for text in ["하나", "둘", "셋"] {
        desk.note(text);
    }
    let taken = desk.take();
    assert_eq!(taken.len(), 1);
    assert!(desk.end(&taken[0], End::Sent));
    desk.note("넷");
    assert!(desk.take().is_empty(), "still not looked at");
    desk.look();
    desk.note("다섯");
    assert_eq!(desk.take().len(), 1);
    desk.look();
    // Seen before it was taken, and one more thing has happened since: only the new one goes.
    desk.note("여섯");
    desk.look();
    assert!(desk.take().is_empty());
    desk.note("일곱");
    desk.look();
    desk.note("여덟");
    assert_eq!(desk.take().len(), 1);
}

#[test]
fn nobody_without_a_chat_or_a_carrier_leaves_anything() {
    let mut desk = desk();
    let kim = desk.kim;
    desk.follow(kim);
    desk.note("나도 따름");
    assert_eq!(desk.take().len(), 1, "not to whoever has done it");
    desk.look();
    let (lee, connection) = (desk.lee, desk.connection);
    desk.shop
        .run(|tx| tx.set("res.users", lee, "chat_id", ""))
        .unwrap();
    desk.note("채팅 없음");
    desk.shop
        .run(|tx| {
            tx.set("res.users", lee, "chat_id", "U-LEE")?;
            let others = tx.search("ir.task", field("name").starts_with("receive/"))?;
            tx.write(
                "ir.connection",
                &[connection],
                vals! { "task_ids" => others },
            )
        })
        .unwrap();
    desk.look();
    desk.note("나를 사람이 없음");
    let waiting = field("state").eq("waiting");
    let count = desk.shop.run(|tx| tx.count("mail.outbox", waiting));
    assert_eq!(count.unwrap(), 0);
}

/// Each loses something after the notice was put in the queue.
#[test]
fn whoever_lost_the_right_hears_nothing_any_more() {
    let losses: [(&str, Loss); 5] = [
        ("no groups", |tx, lee| {
            tx.write(
                "res.users",
                &[lee],
                vals! { "group_ids" => Vec::<i64>::new() },
            )
        }),
        ("no history", |tx, lee| {
            let group = tx.search("res.groups", field("code").eq("shop.mouth"))?;
            tx.write("res.users", &[lee], vals! { "group_ids" => group })
        }),
        ("not active", |tx, lee| {
            tx.set("res.users", lee, "active", false)
        }),
        ("another company", |tx, lee| {
            let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
            let vals = vals! { "company_id" => other, "company_ids" => vec![other] };
            tx.write("res.users", &[lee], vals)
        }),
        ("no chat", |tx, lee| tx.set("res.users", lee, "chat_id", "")),
    ];
    for (what, lose) in losses {
        let mut desk = desk();
        desk.note("바뀜");
        let lee = desk.lee;
        desk.shop.run(|tx| lose(tx, lee)).unwrap();
        assert!(desk.take().is_empty(), "{what}");
        desk.note("또 바뀜");
        assert!(desk.take().is_empty(), "{what}, later");
    }
}

/// A letter is only for those who may read letters.
/// The chat belongs to a company too, so a record that has gone to another one isn't told of there.
#[test]
fn a_record_that_has_moved_is_not_told_of_in_the_chat_of_the_old_company() {
    let mut desk = desk();
    let (lee, order) = (desk.lee, desk.order);
    desk.note("옮기기 전");
    desk.shop
        .run(|tx| {
            let own = tx.link("res.users", lee, "company_id")?.unwrap();
            let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
            let vals = vals! { "company_ids" => vec![own, other] };
            tx.write("res.users", &[lee], vals)?;
            tx.set(ORDER, order, "company_id", other)
        })
        .unwrap();
    assert!(desk.take().is_empty());
}

#[test]
fn what_was_said_outside_is_told_to_readers_only() {
    let mut desk = desk();
    let (kim, lee, order) = (desk.kim, desk.lee, desk.order);
    desk.as_user(kim, |tx| {
        tx.add_message(ORDER, order, &letter(Way::Out)).map(|_| ())
    })
    .unwrap();
    desk.shop
        .run(|tx| {
            let group = tx.search("res.groups", field("code").eq("shop.boss"))?;
            tx.write("res.users", &[lee], vals! { "group_ids" => group })
        })
        .unwrap();
    let kinds: Vec<ParcelKind> = desk.take().iter().map(|it| it.kind).collect();
    assert_eq!(kinds, [ParcelKind::Letter]);
}

#[test]
fn a_task_is_told_and_a_deleted_record_is_not() {
    let mut desk = desk();
    let (kim, lee, order) = (desk.kim, desk.lee, desk.order);
    desk.as_user(lee, |tx| tx.follow_record(ORDER, order, false))
        .unwrap();
    let task = Task {
        user: lee,
        what: SECRET.to_string(),
        due: day("2027-01-05"),
    };
    desk.as_user(kim, |tx| tx.add_activity(ORDER, order, &task))
        .unwrap();
    let taken = desk.take();
    assert_eq!(taken.len(), 1);
    assert!(!format!("{taken:?}").contains(SECRET));
    desk.look();
    desk.follow(lee);
    desk.note("곧 지움");
    desk.shop.run(|tx| tx.delete(ORDER, &[order])).unwrap();
    assert!(desk.take().is_empty());
    let left = desk.shop.run(|tx| tx.count("mail.outbox", Domain::All));
    assert_eq!(left.unwrap(), 0);
}

/// What may have gone never goes again by itself, and asks nobody.
#[test]
fn a_doubtful_notice_bothers_nobody() {
    let mut desk = desk();
    desk.note("하나");
    let taken = desk.take();
    assert!(desk.end(&taken[0], End::Unsure));
    let admin = desk.shop.user("admin", &["base.system"]).unwrap();
    let stuck = desk
        .shop
        .db
        .run(&Ctx::admin(admin), |tx| tx.stuck_messages())
        .unwrap();
    assert_eq!(stuck, (0, 0));
    assert!(desk.take().is_empty());
    desk.look();
    desk.note("둘");
    desk.shop.run(|tx| tx.close_connections()).unwrap();
    let connection = desk.connection;
    desk.token = desk.shop.run(|tx| tx.new_token(connection)).unwrap();
    assert!(
        desk.take().is_empty(),
        "nothing by itself after an old backup"
    );
}

#[test]
fn nothing_piles_up() {
    let mut desk = desk();
    let (kim, lee, tea) = (desk.kim, desk.lee, desk.shop.tea);
    for _ in 0..205 {
        let order = desk.shop.order(&[(tea, 1)]).unwrap();
        desk.as_user(lee, |tx| tx.follow_record(ORDER, order, true))
            .unwrap();
        desk.as_user(kim, |tx| tx.post(ORDER, order, "새 글"))
            .unwrap();
    }
    let left = desk.shop.run(|tx| tx.count("mail.outbox", Domain::All));
    assert_eq!(left.unwrap(), 200);
}

/// Whoever could write another's chat here would hear of their records.
#[test]
fn only_an_administrator_says_where_somebody_chats() {
    let mut desk = desk();
    let (kim, lee) = (desk.kim, desk.lee);
    let seen = desk.as_user(kim, |tx| tx.text("res.users", lee, "chat_id"));
    assert!(refused(seen).starts_with("access:"));
    let own = desk.as_user(kim, |tx| tx.set("res.users", kim, "chat_id", "U-KIM"));
    assert!(refused(own).starts_with("access:"));
    let twice = desk
        .shop
        .run(|tx| tx.set("res.users", kim, "chat_id", "U-LEE"));
    assert!(refused(twice).contains("채팅 계정"));
    let odd = desk
        .shop
        .run(|tx| tx.set("res.users", kim, "chat_id", "U K"));
    assert!(refused(odd).contains("빈칸"));
}

#[test]
#[ignore = "needs PostgreSQL"]
fn notices_wait_in_postgres() {
    let mut base = mpg::testing::Base::new().unwrap();
    let place = base.place.clone();
    let shop =
        fill(Db::open_in_postgres(place.clone(), declared().build().unwrap(), clock()).unwrap());
    let mut desk = furnish(shop.unwrap());
    let (kim, lee, order) = (desk.kim, desk.lee, desk.order);
    desk.note("하나");
    drop(desk);
    let mut db = Db::open_in_postgres(place, declared().build().unwrap(), clock()).unwrap();
    let (model, to) = db
        .run(&Ctx::system(), |tx| {
            let all = tx.search("mail.outbox", Domain::All)?;
            assert_eq!(all.len(), 1);
            Ok((
                tx.text("mail.outbox", all[0], "model")?,
                tx.link("mail.outbox", all[0], "user_id")?,
            ))
        })
        .unwrap();
    assert_eq!((model.as_str(), to), (ORDER, Some(lee)));
    assert!(kim != lee && order > 0);
    let sql = "select count(*) from madang.\"mail.outbox\" where message_id is null";
    assert_eq!(base.client.simple(sql).unwrap()[0][0].as_deref(), Some("1"));
}
