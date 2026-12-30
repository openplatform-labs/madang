//! A program that has changed opens the files of the one before.

use crate::crash::{Folder, dump};
use crate::shop::{builder, dec, fill, refused};
use mbase::Res;
use mkernel::*;

fn double(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let total = tx.dec("shop.order", *id, "total")?;
        tx.assign("shop.order", *id, "double", total.add(total)?)?;
    }
    Ok(())
}

/// Files with one order of 3,000.
fn filled(name: &str) -> Folder {
    let folder = Folder::either(name);
    let mut shop = fill(folder.open(builder().unwrap()).unwrap()).unwrap();
    let tea = shop.tea;
    shop.order(&[(tea, 2)]).unwrap();
    folder
}

fn with_more() -> Builder {
    let mut b = builder().unwrap();
    b.model("shop.shelf", "선반")
        .field("name", text("이름"))
        .permit("shop.clerk", "r", Domain::All)
        .done()
        .unwrap();
    b.extend("shop.order")
        .field(
            "double",
            decimal("두 배").compute(double, &["total"]).stored(),
        )
        .field(
            "channel",
            choice("경로", &[("web", "웹"), ("shop", "매장")]).default("shop"),
        )
        .done()
        .unwrap();
    b.sequence(Sequence::new("shop.shelf", "선반", "R"));
    b
}

#[test]
fn opening_again_changes_nothing() {
    let folder = filled("again");
    let files = folder.bytes();
    let first = dump(&mut folder.open(builder().unwrap()).unwrap());
    assert_eq!(folder.bytes(), files);
    assert_eq!(dump(&mut folder.open(builder().unwrap()).unwrap()), first);
}

#[test]
fn new_fields_get_their_values() {
    let folder = filled("more");
    let mut db = folder.open(with_more()).unwrap();
    db.audit().unwrap();
    db.run(&Ctx::system(), |tx| {
        let id = tx.search("shop.order", Domain::All)?[0];
        assert_eq!(tx.dec("shop.order", id, "double")?, dec(6000));
        assert_eq!(tx.text("shop.order", id, "channel")?, "shop");
        assert_eq!(tx.next_number("shop.shelf", tx.today())?, "R00001");
        let rule = field("key").starts_with("shop.shelf/");
        assert_eq!(tx.count("ir.access", rule)?, 1);
        tx.create("shop.shelf", vals! { "name" => "위" })
    })
    .unwrap();
    let after = dump(&mut db);
    drop(db);
    assert_eq!(dump(&mut folder.open(with_more()).unwrap()), after);
}

fn guess(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        tx.assign("shop.order", *id, "place", "가게")?;
    }
    Ok(())
}

fn guess_more(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    guess(tx, ids)?;
    for id in ids {
        tx.assign("shop.order", *id, "place_from", "계산")?;
    }
    Ok(())
}

/// The computation gives several fields, and somebody has typed into one of them before the other was invented.
#[test]
fn a_new_field_leaves_what_was_typed_beside_it() -> Res<()> {
    let folder = filled("beside");
    let place = || text("장소").stored().editable();
    let mut b = builder()?;
    b.extend("shop.order")
        .field("place", place())
        .compute(&["place"], guess, &["partner_id"])
        .done()?;
    let mut db = folder.open(b)?;
    db.run(&Ctx::system(), |tx| {
        let id = tx.search("shop.order", Domain::All)?[0];
        assert_eq!(tx.text("shop.order", id, "place")?, "가게");
        tx.set("shop.order", id, "place", "마당")
    })?;
    drop(db);
    let mut b = builder()?;
    b.extend("shop.order")
        .field("place", place())
        .field("place_from", text("까닭").stored())
        .compute(&["place", "place_from"], guess_more, &["partner_id"])
        .done()?;
    let mut db = folder.open(b)?;
    db.run(&Ctx::system(), |tx| {
        let id = tx.search("shop.order", Domain::All)?[0];
        assert_eq!(tx.text("shop.order", id, "place")?, "마당");
        assert_eq!(tx.text("shop.order", id, "place_from")?, "계산");
        Ok(())
    })
}

#[test]
fn values_are_not_lost_silently() {
    let folder = filled("less");
    let mut db = folder.open(with_more()).unwrap();
    db.run(&Ctx::system(), |tx| {
        tx.create("shop.shelf", vals! { "name" => "위" })
    })
    .unwrap();
    drop(db);
    let files = folder.bytes();
    let text = refused(folder.open(builder().unwrap()));
    assert!(
        text.contains("shop.shelf") || text.contains("shop.order."),
        "{text}"
    );
    assert_eq!(folder.bytes(), files, "the old program can still open them");
    let mut b = with_more();
    b.extend("shop.order")
        .change("channel", |_| integer("경로"))
        .done()
        .unwrap();
    let text = refused(folder.open(b));
    assert!(
        text.contains("shop.order.channel") && text.contains("저장 형식"),
        "{text}"
    );
    assert_eq!(folder.bytes(), files);
}

#[test]
fn a_computed_value_need_not_stay_stored() {
    let folder = filled("lighter");
    drop(folder.open(with_more()).unwrap());
    let mut b = builder().unwrap();
    b.model("shop.shelf", "선반")
        .field("name", text("이름"))
        .done()
        .unwrap();
    b.extend("shop.order")
        .field("double", decimal("두 배").compute(double, &["total"]))
        .field("channel", text("경로"))
        .done()
        .unwrap();
    let opened = folder.open(b);
    // A choice is stored as its key, so it can become a text.
    let mut db = opened.unwrap();
    db.run(&Ctx::system(), |tx| {
        let id = tx.search("shop.order", Domain::All)?[0];
        assert_eq!(tx.dec("shop.order", id, "double")?, dec(6000));
        assert_eq!(tx.text("shop.order", id, "channel")?, "shop");
        assert_eq!(
            tx.count("ir.access", field("key").starts_with("shop.shelf/"))?,
            0
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_program_that_can_not_start_leaves_the_files_alone() {
    let folder = filled("broken");
    let files = folder.bytes();
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .field("must", text("필수").required())
        .done()
        .unwrap();
    let text = refused(folder.open(b));
    assert!(
        text.starts_with("invalid:") && text.contains("필수"),
        "{text}"
    );
    assert_eq!(folder.bytes(), files);
    folder.open(builder().unwrap()).unwrap();
}

/// The history was written when names were for everybody, and doesn't say which records they belonged to.
#[test]
fn old_names_become_private_too() {
    let folder = Folder::either("private");
    let mut shop = fill(folder.open(builder().unwrap()).unwrap()).unwrap();
    let (lee, tea) = (shop.lee, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| tx.set("shop.order", id, "partner_id", lee))
        .unwrap();
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    drop(shop);
    let mut b = builder().unwrap();
    b.extend("shop.partner")
        .restrict("r", field("name").ne("김가네"))
        .private_names()
        .done()
        .unwrap();
    let mut db = folder.open(b).unwrap();
    let told = |tx: &mut Tx| {
        let mut found = Vec::new();
        for entry in tx.history("shop.order", id)? {
            found.extend(entry.changes.into_iter().map(|it| (it.old, it.new)));
        }
        Ok(found)
    };
    let known = ("김가네".to_string(), "이가네".to_string());
    assert_eq!(db.run(&Ctx::system(), told), Ok(vec![known]));
    // Two unknown names are no change that they could understand.
    assert_eq!(db.run(&clerk, told), Ok(Vec::new()));
}
