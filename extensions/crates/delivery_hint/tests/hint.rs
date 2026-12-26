//! What a module from outside should show of itself: that it works among the others, and that it can come into data that is
//! there, stay through another start, and not be taken out by mistake.

use app_base::demo::partner;
use delivery_hint::MODULE;
use mbase::{Error, Res};
use mkernel::*;
use mprogram::standard;
use mui::Module;
use mui::testing::{Browser, open, open_in, user};
use std::fs;
use std::path::{Path, PathBuf};

const HINT: &str = "뒷문으로 들어와 주십시오";

fn with_hint() -> Vec<Module> {
    let mut modules = standard::MODULES.to_vec();
    modules.push(MODULE);
    modules
}

/// A new folder for the data of this test.
fn folder(name: &str) -> Res<PathBuf> {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    if path.exists() {
        fs::remove_dir_all(&path)?;
    }
    Ok(path)
}

/// The name and the bytes of every file.
fn files(folder: &Path) -> Res<Vec<(PathBuf, Vec<u8>)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let bytes = fs::read(&path)?;
        found.push((path, bytes));
    }
    found.sort();
    Ok(found)
}

#[test]
fn the_hint_of_the_customer_is_on_the_delivery() -> Res<()> {
    let app = open(&with_hint())?;
    app.run(&Ctx::system(), standard::load_demo)?;
    app.run(&Ctx::system(), delivery_hint::load_demo)?;
    let worker = user(&app, "worker", &[app_stock::USER])?;
    let delivery = app.run(&Ctx::user(worker), |tx| {
        let customer = partner(tx, "DC01")?;
        let is_theirs = field("partner_id")
            .eq(customer)
            .and(field("kind").eq("out"));
        let found = tx.search("stock.transfer", is_theirs)?;
        Ok(found.first().copied().unwrap_or(0))
    })?;
    assert_ne!(delivery, 0);
    let mut browser = Browser::of(&app, worker)?;
    let shown = browser.visit(&format!("form/stock.transfer/{delivery}"))?;
    assert!(shown.iter().any(|it| it.to_string().contains(HINT)));
    Ok(())
}

#[test]
fn it_comes_into_old_data_and_stays() -> Res<()> {
    let folder = folder("comes")?;
    let before = open_in(standard::MODULES, &folder)?;
    before.run(&Ctx::system(), standard::load_demo)?;
    let partners = before.run(&Ctx::system(), |tx| tx.count("res.partner", Domain::All))?;
    drop(before);

    let app = open_in(&with_hint(), &folder)?;
    app.run(&Ctx::system(), delivery_hint::load_demo)?;
    drop(app);

    let app = open_in(&with_hint(), &folder)?;
    app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.count("res.partner", Domain::All)?, partners);
        let customer = partner(tx, "DC01")?;
        assert_eq!(tx.text("res.partner", customer, "delivery_hint")?, HINT);
        Ok(())
    })?;
    drop(app);
    fs::remove_dir_all(&folder)?;
    Ok(())
}

#[test]
fn without_the_module_its_data_is_refused_and_not_touched() -> Res<()> {
    let folder = folder("without")?;
    let app = open_in(&with_hint(), &folder)?;
    app.run(&Ctx::system(), standard::load_demo)?;
    app.run(&Ctx::system(), delivery_hint::load_demo)?;
    drop(app);
    let kept = files(&folder)?;

    match open_in(standard::MODULES, &folder) {
        Err(Error::Storage(why)) => assert!(why.contains("delivery_hint"), "{why}"),
        Err(other) => return Err(other),
        Ok(_) => panic!("the hint would be lost"),
    }
    assert!(files(&folder)? == kept);
    drop(open_in(&with_hint(), &folder)?);
    fs::remove_dir_all(&folder)?;
    Ok(())
}
