//! What the books and the stock show of each other.

use app_account::READER;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::{Browser, user};

const FOLDER: &str = env!("CARGO_TARGET_TMPDIR");

/// The rows of a table of the form that is open.
fn cells(browser: &Browser, table: &str) -> Vec<String> {
    let rows = browser.data("main", &format!("/lines/{table}"));
    let rows = rows.as_arr().unwrap_or(&[]);
    rows.iter().map(|row| row.to_string()).collect()
}

#[test]
fn the_books_and_the_stock_lead_to_each_other() -> Res<()> {
    let app = mui::testing::open(&[
        app_base::MODULE,
        app_stock::MODULE,
        app_account::MODULE,
        app_valuation::MODULE,
    ])?;
    app.run(&Ctx::system(), app_valuation::demo::load)?;
    let (transfer, entry, category) = app.run(&Ctx::system(), |tx| {
        let went = field("kind").eq("out").and(field("state").eq("done"));
        let own = field(app_valuation::OWN).eq(true);
        Ok((
            tx.find("stock.transfer", went)?.unwrap(),
            tx.find("account.move", own)?.unwrap(),
            tx.xid("base.category/goods")?,
        ))
    })?;
    let reader = user(&app, "reader", &[READER])?;
    let keeper = user(&app, "keeper", &[app_stock::USER])?;
    let boss = user(&app, "boss", &[app_stock::MANAGER, READER])?;
    let mut reader = Browser::of(&app, reader)?;
    let mut keeper = Browser::of(&app, keeper)?;
    let mut boss = Browser::of(&app, boss)?;
    reader.visit("list/stock.value")?;
    assert!(
        !reader
            .data("main", "/rows")
            .as_arr()
            .unwrap_or(&[])
            .is_empty()
    );
    reader.save(FOLDER, "valuation_list")?;
    reader.visit(&format!("form/account.move/{entry}"))?;
    reader.save(FOLDER, "valuation_entry")?;
    assert_eq!(cells(&reader, "stock_value_ids").len(), 1);
    let table = |browser: &Browser, id: &str| {
        let found = browser.component("main", id);
        found.map(|it| it.to_string()).unwrap_or_default()
    };
    // The sums of the entry stand right below its lines.
    let page = Json::Arr(reader.components("main").to_vec()).to_string();
    let order = r#""line_ids_frame","balance","stock_value_ids_frame""#;
    assert!(page.contains(order), "{page}");
    boss.visit(&format!("form/stock.transfer/{transfer}"))?;
    boss.save(FOLDER, "valuation_transfer")?;
    let values = cells(&boss, "value_ids");
    assert!(!values.is_empty());
    for row in &values {
        assert!(row.contains("\"entry_id\"") && row.contains("GJ/"), "{row}");
    }
    assert!(table(&boss, "value_ids").contains("form/account.move"));
    // The delivery note goes to the customer, who shall not read there what the goods have cost.
    let frame = boss.component("main", "value_ids_frame").unwrap();
    assert_eq!(frame.get("screenOnly"), Some(&Json::from(true)));
    boss.visit(&format!("form/product.category/{category}"))?;
    boss.save(FOLDER, "valuation_category")?;
    let booked = app.run(&Ctx::system(), |tx| {
        let row = tx.links("stock.transfer", transfer, "value_ids")?[0];
        Ok(tx.link("stock.value", row, "entry_id")?.unwrap())
    })?;
    // It is about goods that went, unlike the first one, which is about a count.
    reader.visit(&format!("form/account.move/{booked}"))?;
    assert!(!table(&reader, "stock_value_ids").contains("form/stock.transfer"));
    boss.visit(&format!("form/account.move/{booked}"))?;
    assert!(table(&boss, "stock_value_ids").contains("form/stock.transfer"));
    // What goods are worth isn't for everybody.
    keeper.visit(&format!("form/stock.transfer/{transfer}"))?;
    let shown = keeper.data("main", "").to_string();
    assert!(!shown.contains("GJ/"), "{shown}");
    assert!(cells(&keeper, "value_ids").is_empty());
    keeper.save(FOLDER, "valuation_transfer_keeper")
}
