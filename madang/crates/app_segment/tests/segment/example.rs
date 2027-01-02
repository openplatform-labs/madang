//! The table of section 1 of `docs/SEGMENTS.md`. The figures were written there before the module was.

use crate::setup::*;
use app_account::entry;

fn spend(db: &mut Db, user: i64, amount: i64, own: Option<i64>) -> Res<()> {
    db.run(&Ctx::user(user), |tx| {
        let made = cost(tx, "6010", amount, own, TODAY)?;
        entry::post(tx, &[made])
    })
}

#[test]
fn the_table_of_the_design() -> Res<()> {
    let (mut db, views) = db()?;
    let (firm, seller, clerk, maker) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let seller = person(tx, "부품영업", "parts", Some(firm.parts))?;
        let clerk = person(tx, "회계담당", "books", None)?;
        let maker = person(tx, "설비담당", "machines", Some(firm.machines))?;
        Ok((firm, seller, clerk, maker))
    })?;
    // The project: 39,000,000 as in the example of PROJECTS.md, and its first claim.
    step(&mut db, |tx| {
        let (_, part) = project(tx, Some(firm.machines), maker)?;
        let steel = product(tx, "강판", "0")?;
        let goods = [
            (steel, "280", "100000"),
            (firm.work, "1", "10000000"),
            (firm.work, "1", "1000000"),
        ];
        let bought = order(tx, firm.shop, &goods)?;
        for line in lines(tx, bought)? {
            tx.set(LINE, line, app_job::OF, part)?;
        }
        confirm(tx, bought)?;
        receive(tx, bought, &["280"])?;
        let made = bill(tx, bought)?;
        entry::post(tx, &[made])?;
        let out = to_site(tx, part, steel, "280")?;
        finish(tx, out)?;
        // Sold by somebody of the parts, and still the project decides.
        sell(
            tx,
            vals! { "partner_id" => firm.customer, "user_id" => seller },
            vals! {
                "product_id" => firm.work, "quantity" => 1, "unit_price" => 55_000_000,
                app_job::OF => part,
            },
        )?;
        Ok(())
    })?;
    // The parts: sold by somebody of the machines, and still the goods decide. One customer pays in dollars, later.
    step(&mut db, |tx| {
        let bought = ordered(tx, firm.shop, &[(firm.bolt, "1000", "26000")])?;
        receive(tx, bought, &["1000"])?;
        sell(
            tx,
            vals! { "partner_id" => firm.customer, "user_id" => maker },
            vals! { "product_id" => firm.bolt, "quantity" => 600, "unit_price" => 45_000 },
        )?;
        let dollar = rate(tx, "USD", "2026-12-01", "1300")?;
        let list = vals! { "name" => "달러", "currency_id" => dollar };
        let list = tx.create("product.pricelist", list)?;
        let none = field("vat").eq("zero").and(field("use").eq("sale"));
        let none = tx.find("account.tax", none)?.unwrap();
        let abroad = sell(
            tx,
            vals! { "partner_id" => firm.customer, "user_id" => maker, "pricelist_id" => list },
            vals! {
                "product_id" => firm.bolt, "quantity" => 400, "unit_price" => 25,
                "tax_ids" => vec![none],
            },
        )?;
        rate(tx, "USD", TODAY, "1330")?;
        tx.run_action(MOVE, "pay", &[abroad], &vals! { "date" => day(TODAY) })?;
        Ok(())
    })?;
    spend(&mut db, maker, 4_000_000, None)?;
    spend(&mut db, seller, 6_000_000, None)?;
    spend(&mut db, clerk, 5_000_000, Some(firm.common))?;
    spend(&mut db, clerk, 200_000, None)?;
    step(&mut db, |tx| {
        let table = agrees(tx, &views)?;
        for (name, row) in [
            ("설비사업부", [55_000_000, 39_000_000, 4_000_000, 0]),
            ("부품사업부", [40_000_000, 26_000_000, 6_000_000, 0]),
            ("공통", [0, 0, 5_000_000, 300_000]),
            (NOTHING, [0, 0, 200_000, 0]),
        ] {
            let told: Vec<String> = table[name].iter().map(|own| own.to_string()).collect();
            let mut want: Vec<String> = row.iter().map(|own: &i64| own.to_string()).collect();
            want.extend(["0".to_string(), "0".to_string()]);
            assert_eq!(told, want, "{name}");
        }
        assert!(goes_together(tx)? > 4);
        Ok(())
    })?;
    db.audit()
}
