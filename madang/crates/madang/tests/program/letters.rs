//! Cases about which people outside are written to, and which begin with a letter from there.

use mbase::{Error, Res};
use mkernel::*;
use mui::*;

pub const CASE: &str = "letters.case";
/// How many letters one press of the button writes.
pub const MANY: usize = 60;
const USER: &str = "base.user";

pub const MODULE: Module = Module {
    models,
    screens,
    admin: mui::no_screens,
};

fn models(b: &mut Builder) -> Res<()> {
    b.model(CASE, "사건")
        .field("name", text("제목").required())
        .title("name")
        .talks_for(&[USER], &[USER])
        .permit(USER, "cru", Domain::All)
        .action(Action::new("send_many", "편지 쓰기", send_many).groups(&[USER]))
        .done()?;
    b.receive(
        Receiver::new("letters.new", "편지로 사건 만들기", begin)
            .required("sender", PartKind::Line)
            .required("subject", PartKind::Line)
            .part("body", PartKind::Text),
    );
    Ok(())
}

/// Runs with the rights of the account that belongs to the connection.
fn begin(tx: &mut Tx, parts: &Vals) -> Res<(String, i64)> {
    let case = tx.create(CASE, vals! { "name" => parts.text("subject") })?;
    let letter = Letter {
        way: Way::In,
        other: parts.text("sender"),
        subject: parts.text("subject"),
        body: parts.text("body"),
    };
    tx.add_message(CASE, case, &letter)?;
    Ok((CASE.to_string(), case))
}

/// The letters wait from the moment that this is saved. Nothing is sent from here.
fn send_many(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let [case] = ids else {
        return Err(Error::Invalid("사건 하나를 고르십시오.".to_string()));
    };
    for number in 1..=MANY {
        let letter = Letter {
            way: Way::Out,
            other: format!("reader{number}@example.com"),
            subject: format!("편지 {number}"),
            body: "안녕하십니까.\n마당에서 드립니다.".to_string(),
        };
        tx.add_message(CASE, *case, &letter)?;
    }
    Ok(Outcome::Done)
}

fn screens(s: &mut Screens) {
    s.list(ListView::new(CASE, "사건").columns(&["name"]));
    s.form(FormView::new(CASE).section(Section::new("main", "사건").fields(&["name"])));
}

/// One case, and a connection that may do all of this. Gives the token of the connection.
pub fn load(tx: &mut Tx) -> Res<String> {
    tx.create(CASE, vals! { "name" => "첫 사건" })?;
    let tasks = tx.search("ir.task", field("name").ne("draft/text"))?;
    let connection = tx.create(
        "ir.connection",
        vals! { "name" => "우체국", "task_ids" => tasks },
    )?;
    // A rule of a module file that looks for something finds what the account may read. An administrator chooses this.
    let mut groups = Vec::new();
    for group in tx.search("res.groups", Domain::All)? {
        if tx.text("res.groups", group, "code")?.ends_with(".user") {
            groups.push(group);
        }
    }
    let account = tx.link("ir.connection", connection, "user_id")?;
    let account = account.ok_or_else(|| Error::Bug("no account".to_string()))?;
    tx.write(
        "res.users",
        &[account],
        vals! { "group_ids" => groups.clone() },
    )?;
    // The groups of a module are nobody's at first, not even the administrator's.
    for user in tx.search("res.users", field("login").eq("admin"))? {
        let mut all = tx.links("res.users", user, "group_ids")?;
        all.extend(
            groups
                .iter()
                .filter(|group| !all.contains(group))
                .copied()
                .collect::<Vec<_>>(),
        );
        tx.write("res.users", &[user], vals! { "group_ids" => all })?;
    }
    tx.create(
        "res.partner",
        vals! { "name" => "김손님", "email" => "kim@example.com" },
    )?;
    tx.new_token(connection)
}
