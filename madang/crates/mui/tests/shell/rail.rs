//! Lists of a stage that fold together.

use crate::office::OFFICE;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};
use mui::*;

const MORE: Module = Module {
    models,
    screens,
    admin: mui::no_screens,
};

fn models(_: &mut Builder) -> Res<()> {
    Ok(())
}

fn screens(s: &mut Screens) {
    s.stage_group("work", "work.books", "장부 묶음");
    s.stage_group("work", "work.none", "빈 묶음");
    s.list(
        ListView::new("office.order", "초안 장부")
            .named("office.drafts")
            .stage("work.books")
            .columns(&["name"])
            .facet_each("state")
            .todo("state:draft"),
    );
    s.list(
        ListView::new("office.book", "다른 장부")
            .named("office.books")
            .stage("work.books")
            .columns(&["name"]),
    );
}

fn work(app: &App, login: &str, group: &str) -> Res<Json> {
    let user = user(app, login, &[group])?;
    let browser = Browser::of(app, user)?;
    Ok(browser.data("shell", "/rail/1"))
}

#[test]
fn a_group_stands_below_the_lists_of_its_stage_with_their_figures() -> Res<()> {
    let app = open(&[OFFICE, MORE])?;
    app.run(&Ctx::system(), |tx| {
        let won = tx.create("res.currency", vals! { "name" => "KRW" })?;
        let order = vals! { "name" => "S1", "currency_id" => won };
        tx.create("office.order", order)
    })?;
    let stage = work(&app, "boss", "office.boss")?;
    let last = stage.arr("children")?.last().cloned().unwrap_or(Json::Null);
    assert_eq!(last.str("label")?, "장부 묶음");
    assert_eq!(last.int("count")?, 1);
    let inside: Vec<_> = last.arr("children")?.iter().collect();
    assert_eq!(inside.len(), 2);
    assert_eq!(inside[0].str("location")?, "list/office.drafts");
    // The list outside of the group counts the same order.
    assert_eq!(stage.int("count")?, 2);

    // One list alone needs no group: a clerk doesn't see the books.
    let stage = work(&app, "clerk", "office.clerk")?;
    let last = stage.arr("children")?.last().cloned().unwrap_or(Json::Null);
    assert_eq!(last.str("label")?, "초안 장부");
    Ok(())
}

/// The clerk only reads the tasks, so those that wait are for the boss.
#[test]
fn the_rail_counts_what_the_user_can_do_something_about() -> Res<()> {
    let tasks = Module {
        models,
        screens: |s: &mut Screens| {
            s.change_list("office.task", |list| {
                list.facet(Facet::new("all", "모두", Domain::All))
                    .todo("all")
            });
        },
        admin: mui::no_screens,
    };
    let app = open(&[OFFICE, tasks])?;
    app.run(&Ctx::system(), |tx| {
        tx.create("office.task", vals! { "name" => "정리" })
    })?;
    for (login, group, count) in [("boss", "office.boss", 1), ("clerk", "office.clerk", 0)] {
        assert_eq!(work(&app, login, group)?.int("count").unwrap_or(0), count);
    }
    Ok(())
}

#[test]
fn the_command_line_names_the_stage_of_a_list_in_a_group() -> Res<()> {
    let app = open(&[OFFICE, MORE])?;
    let boss = user(&app, "boss", &["office.boss"])?;
    let mut browser = Browser::of(&app, boss)?;
    let args = Json::obj(vec![
        ("query", Json::from("초안 장부")),
        ("limit", Json::Int(5)),
    ]);
    let hits = browser.call("commandSearch", args)?;
    assert_eq!(
        hits.path("/0/id").and_then(|id| id.as_str()),
        Some("list/office.drafts")
    );
    assert_eq!(
        hits.path("/0/detail").and_then(|it| it.as_str()),
        Some("업무")
    );
    Ok(())
}
