//! Which files get in, and what stays when one doesn't.
use crate::common::{SAMPLES, changed};
use mbase::crypto::{sha256, to_hex};
use mbase::{Clock, Res};
use mkernel::{Ctx, Db, Tx, vals};
use mpackage::declare::Base;
use mpackage::store::{APPROVALS, FOLDER, Loaded, load};
use mprogram::standard;
use std::fs;
use std::path::{Path, PathBuf};

pub fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(format!("{}/store-{name}", env!("CARGO_TARGET_TMPDIR")));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join(FOLDER)).unwrap();
    folder
}

fn put(folder: &Path, text: &str) -> String {
    fs::write(folder.join(FOLDER).join("samples.mod"), text).unwrap();
    to_hex(&sha256(text.as_bytes()))
}

pub fn start(folder: &Path, wanted: &[&str]) -> Res<Loaded> {
    let names = standard::names_of(standard::MODULES)?;
    // All but the page of the modules, which nothing builds on.
    assert_eq!(names.len() + 1, standard::MODULES.len());
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let wanted: Vec<(String, String)> = wanted
        .iter()
        .map(|sum| ("samples".to_string(), sum.to_string()))
        .collect();
    load(&base, folder, &wanted)
}

pub fn refused(folder: &Path, wanted: &[&str]) -> String {
    match start(folder, wanted) {
        Ok(_) => String::new(),
        Err(error) => error.user_message(),
    }
}

pub fn approvals(folder: &Path) -> String {
    fs::read_to_string(folder.join(APPROVALS)).unwrap_or_default()
}

#[test]
fn a_file_gets_in_only_with_permission_for_these_bytes() {
    let folder = folder("bytes");
    let sum = put(&folder, SAMPLES);
    let loaded = start(&folder, &[]).unwrap();
    assert!(!loaded.registry.has_model("samples.gift"));
    let news: Vec<&str> = loaded.news.iter().map(|(_, line)| line.as_str()).collect();
    let news = news.join("\n");
    assert!(news.contains("입출고를 만들고 완료함"), "{news}");
    // Whoever gets the group of a module gets what stands behind it.
    let behind = "samples.user 그룹이 이 권한을 가짐: stock.user";
    assert!(news.contains(behind), "{news}");
    assert!(!news.contains("samples.manager 그룹"), "{news}");
    assert!(
        news.contains(&format!("--approve-module samples:{sum}")),
        "{news}"
    );
    assert!(refused(&folder, &[&"0".repeat(64)]).contains(&sum));

    let loaded = start(&folder, &[&sum]).unwrap();
    assert!(loaded.registry.has_model("samples.gift"));
    // Only `save` changes anything.
    assert_eq!(approvals(&folder), "");
    loaded.approvals.save(&folder).unwrap();
    assert!(
        start(&folder, &[])
            .unwrap()
            .registry
            .has_model("samples.gift")
    );
}

#[test]
fn a_changed_missing_or_broken_file_ends_the_start_and_changes_nothing() {
    let folder = folder("changed");
    let sum = put(&folder, SAMPLES);
    start(&folder, &[&sum])
        .unwrap()
        .approvals
        .save(&folder)
        .unwrap();
    let before = approvals(&folder);
    // The same program with one more permission.
    let more = changed(
        "  reads stock.warehouse: company_id\n",
        "  reads stock.warehouse: company_id, name\n",
    );
    let new = put(&folder, &more);
    assert!(refused(&folder, &[]).contains("허락한 파일이 아닙니다"));
    let broken = put(
        &folder,
        &changed("set this.state = \"done\"", "set this.stat = \"done\""),
    );
    assert!(refused(&folder, &[&broken]).contains("선언한 필드에만"));
    fs::remove_file(folder.join(FOLDER).join("samples.mod")).unwrap();
    assert!(refused(&folder, &[]).contains("파일이 없습니다"));
    assert_eq!(approvals(&folder), before);

    put(&folder, &more);
    let loaded = start(&folder, &[&new]).unwrap();
    loaded.approvals.save(&folder).unwrap();
    assert_ne!(approvals(&folder), before);
    loaded.approvals.put_back(&folder).unwrap();
    assert_eq!(approvals(&folder), before);
}

#[test]
fn permissions_that_somebody_has_edited_do_not_count() {
    let folder = folder("edited");
    let sum = put(&folder, SAMPLES);
    start(&folder, &[&sum])
        .unwrap()
        .approvals
        .save(&folder)
        .unwrap();
    let less = approvals(&folder).replace("입출고를 만들고 완료함", "아무것도 하지 않음");
    fs::write(folder.join(APPROVALS), less).unwrap();
    assert!(refused(&folder, &[]).contains("권한이 다릅니다"));
    fs::write(folder.join(APPROVALS), "{").unwrap();
    assert!(refused(&folder, &[]).contains("읽을 수 없습니다"));
}

#[test]
fn the_data_of_a_module_outlives_a_new_start() {
    let folder = folder("again");
    let sum = put(&folder, SAMPLES);
    let open = |wanted: &[&str]| {
        let loaded = start(&folder, wanted)?;
        loaded.approvals.save(&folder)?;
        Db::open(&folder, loaded.registry, Clock::system())
    };
    let mut db = open(&[&sum]).unwrap();
    db.run(&Ctx::system(), |tx: &mut Tx| {
        let partner = tx.create("res.partner", vals! { "name" => "견본 손님" })?;
        tx.create("samples.gift", vals! { "partner_id" => partner })
    })
    .unwrap();
    drop(db);
    drop(open(&[]).unwrap());
    // Without its permission the ledger holds values that nobody knows.
    fs::remove_file(folder.join(APPROVALS)).unwrap();
    assert!(open(&[]).is_err());
}
