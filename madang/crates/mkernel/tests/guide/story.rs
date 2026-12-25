use crate::{rental, repair};
use mbase::{Clock, DateTime, Dec, Error, Res};
use mkernel::*;

fn open() -> Res<Db> {
    let mut b = Builder::new();
    rental::register(&mut b)?;
    repair::register(&mut b)?;
    Db::in_memory(
        b.build()?,
        Clock::fixed(DateTime::from_secs(1_798_000_000)?),
    )
}

fn user(tx: &mut Tx, login: &str, group: &str) -> Res<Ctx> {
    let groups = tx.search("res.groups", field("code").eq(group))?;
    let vals = vals! { "name" => login, "login" => login, "group_ids" => groups };
    Ok(Ctx::user(tx.create("res.users", vals)?))
}

#[test]
fn a_drill_goes_out_and_comes_back() -> Res<()> {
    let mut db = open()?;
    let (clerk, boss, drill) = db.run(&Ctx::system(), |tx| {
        let drill = tx.create("rental.item", vals! { "name" => "드릴", "price" => 5000 })?;
        let clerk = user(tx, "clerk", "rental.clerk")?;
        Ok((clerk, user(tx, "boss", "rental.manager")?, drill))
    })?;
    let loan = db.run(&clerk, |tx| {
        let line = Cmd::Create(vals! { "item_id" => drill, "days" => 3 });
        let loan = tx.create(
            "rental.loan",
            vals! { "customer" => "김가네", "line_ids" => vec![line] },
        )?;
        assert_eq!(tx.text("rental.loan", loan, "name")?, "R26-00001");
        assert_eq!(tx.dec("rental.loan", loan, "total")?, Dec::from(15_000));
        tx.run_action("rental.loan", "hand_out", &[loan], &vals! {})?;
        Ok(loan)
    })?;
    // Only a manager takes it back, and a loan that went out can't be deleted.
    let back = |tx: &mut Tx| {
        tx.run_action(
            "rental.loan",
            "take_back",
            &[loan],
            &vals! { "note" => "이상 없음" },
        )
    };
    assert!(matches!(db.run(&clerk, back), Err(Error::Access(_))));
    assert!(matches!(
        db.run(&clerk, |tx| tx.delete("rental.loan", &[loan])),
        Err(Error::Access(_))
    ));
    db.run(&boss, back)?;
    // The repair module has seen it.
    let again = db.run(&clerk, |tx| {
        assert!(tx.flag("rental.item", drill, "is_broken")?);
        let copy = tx.copy("rental.loan", loan, vals! {})?;
        tx.run_action("rental.loan", "hand_out", &[copy], &vals! {})
    });
    assert_eq!(
        again,
        Err(Error::Invalid("'드릴'은(는) 수리 중입니다.".to_string()))
    );
    db.audit()
}
