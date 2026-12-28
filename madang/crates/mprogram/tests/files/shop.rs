//! A store on the page of the modules. The tests stand in for the browser: they bring what the dialogs ask for.
use crate::manage::{Place, refusal};
use crate::market::{first, put, run, shelf, small, text, wish};
use mbase::Res;
use mkernel::{Ctx, Domain, Outcome, Vals, field, vals};
use mpackage::manage::{MODEL, OFFER, OFFICIAL, STORE};
use mpackage::store::FOLDER;
use std::fs;
use std::path::{Path, PathBuf};

const REPO: &str = "someone/modules";
const RAW: &str = "https://raw.githubusercontent.com/";

struct Shop {
    place: Place,
    /// What GitHub has.
    files: PathBuf,
    store: i64,
}

impl Shop {
    fn new(name: &str) -> Shop {
        let files = shelf(&format!("shop-{name}"));
        first(&files);
        let place = Place::new(&format!("shop-{name}"));
        let store = add(&place, REPO).unwrap();
        Shop {
            place,
            files,
            store,
        }
    }

    fn act(&self, model: &str, id: i64, action: &str, args: &Vals) -> Res<Outcome> {
        let app = self.place.app();
        app.run(&Ctx::admin(self.place.root()), |tx| {
            tx.run_action(model, action, &[id], args)
        })
    }

    /// What a browser finds at the address of a dialog.
    fn fetched(&self, args: &Vals) -> Vals {
        let url = args.text("text_url");
        let path = url
            .strip_prefix(&format!("{RAW}{REPO}/HEAD/"))
            .unwrap_or_else(|| panic!("{url}"));
        let mut args = args.clone();
        args.put("text", fs::read_to_string(self.files.join(path)).unwrap());
        args
    }

    fn read(&self) -> Res<Outcome> {
        let (name, args) = dialog(self.act(STORE, self.store, "read", &Vals::new())?);
        assert_eq!(name, "modules.list");
        self.act(STORE, self.store, "take_list", &self.fetched(&args))
    }

    fn offer(&self, name: &str) -> i64 {
        let wanted = field("store_id").eq(self.store).and(field("name").eq(name));
        self.place.see(|tx| Ok(tx.find(OFFER, wanted)?.unwrap()))
    }

    fn says(&self, name: &str, path: &str) -> String {
        self.place.told_of(OFFER, self.offer(name), path)
    }

    /// Everything for an offer, up to the record that waits for the permission.
    fn fetch(&self, name: &str) -> Res<i64> {
        let offer = self.offer(name);
        let mut outcome = self.act(OFFER, offer, "fetch", &Vals::new())?;
        loop {
            match outcome {
                Outcome::Open { id, .. } => return Ok(id),
                other => {
                    let (name, args) = dialog(other);
                    assert_eq!(name, "modules.file");
                    outcome = self.act(OFFER, offer, "take_file", &self.fetched(&args))?;
                }
            }
        }
    }

    fn count(&self, state: &str) -> usize {
        let every = field("active").eq(true).or(field("active").eq(false));
        self.place
            .see(|tx| tx.count(MODEL, field("state").eq(state).and(every)))
    }

    fn approvals(&self) -> String {
        fs::read_to_string(self.place.folder.join("modules.approved")).unwrap()
    }

    fn has_file(&self, name: &str) -> bool {
        self.place.folder.join(FOLDER).join(name).exists()
    }
}

fn add(place: &Place, repo: &str) -> Res<i64> {
    place.app().run(&Ctx::admin(place.root()), |tx| {
        tx.create(STORE, vals! { "repo" => repo })
    })
}

fn dialog(outcome: Outcome) -> (String, Vals) {
    match outcome {
        Outcome::Dialog { name, args } => (name, args),
        other => panic!("{other:?}"),
    }
}

fn change(folder: &Path, old: &str, new: &str) {
    let path = folder.join("store.json");
    let before = fs::read_to_string(&path).unwrap();
    assert!(before.contains(old), "{before}");
    fs::write(path, before.replace(old, new)).unwrap();
}

#[test]
fn the_official_store_is_there_once_and_others_can_be_added() {
    let mut place = Place::new("shop-known");
    let known = |place: &Place| {
        place.see(|tx| {
            let mut found = Vec::new();
            for id in tx.search(STORE, Domain::All)? {
                found.push(tx.text(STORE, id, "repo")?);
            }
            Ok(found)
        })
    };
    assert_eq!(known(&place), [OFFICIAL]);
    place.start(None).unwrap();
    assert_eq!(known(&place), [OFFICIAL]);
    for wrong in [
        "modules",
        "https://github.com/a/b",
        "a/b/c",
        "a/..",
        "a/b?c",
    ] {
        let told = refusal(add(&place, wrong));
        assert!(told.contains("소유자/저장소"), "{wrong}: {told}");
    }
    assert!(refusal(add(&place, OFFICIAL)).contains("이미 있는 스토어"));
    let root = Ctx::admin(place.root());
    place
        .app()
        .run(&root, |tx| {
            let id = tx.find(STORE, field("repo").eq(OFFICIAL))?.unwrap();
            tx.delete(STORE, &[id])
        })
        .unwrap();
    // Whoever doesn't want it isn't asked again.
    place.start(None).unwrap();
    assert!(known(&place).is_empty());
}

#[test]
fn a_module_comes_with_what_it_needs_after_one_permission() {
    let mut shop = Shop::new("whole");
    shop.read().unwrap();
    assert_eq!(shop.says("above", "state"), "open");
    assert!(
        shop.says("samples", "permissions")
            .contains("입출고를 만들고 완료함")
    );
    let id = shop.fetch("above").unwrap();
    assert_eq!(shop.place.told(id, "name"), "above");
    assert_eq!(shop.count("waiting"), 2);
    assert_eq!(shop.count("gathered"), 0);
    let others = shop.place.told(id, "others");
    assert!(others.contains("madang/note 1.0.0"), "{others}");
    assert!(!shop.has_file("above.mod") && !shop.has_file("note.mod"));

    // Whichever of them the administrator looks at, the answer is for both.
    let note = shop.place.id("note");
    shop.place.press(note, "install").unwrap();
    shop.place.press(id, "keep").unwrap();
    assert_eq!(shop.place.told(note, "wish"), "");
    assert_eq!(shop.place.told(note, "allowed_by"), "");
    shop.place.press(id, "install").unwrap();
    assert_eq!(shop.place.told(note, "wish"), "install");
    shop.place.again();
    for id in [id, note] {
        assert_eq!(shop.place.told(id, "state"), "on");
        assert_eq!(shop.place.told(id, "store"), REPO);
        assert_eq!(shop.place.told(id, "others"), "");
    }
    let approvals = shop.approvals();
    assert_eq!(approvals.matches(REPO).count(), 2, "{approvals}");
    assert_eq!(shop.says("above", "state"), "used");
    assert_eq!(shop.says("note", "state"), "used");
    let told = refusal(shop.act(OFFER, shop.offer("above"), "fetch", &Vals::new()));
    assert!(!told.is_empty());

    // From now on each of them goes its own way.
    shop.place.press(id, "stop").unwrap();
    assert_eq!(shop.place.told(note, "wish"), "");
    shop.place.again();
    assert_eq!(shop.approvals().matches(REPO).count(), 2);
    assert_eq!(shop.place.told(id, "store"), REPO);
}

#[test]
fn a_file_that_is_not_the_one_of_the_list_is_refused() {
    let shop = Shop::new("false");
    shop.read().unwrap();
    let offer = shop.offer("note");
    let (_, args) = dialog(shop.act(OFFER, offer, "fetch", &Vals::new()).unwrap());
    let right = shop.fetched(&args);
    for wrong in [
        String::new(),
        format!("{} ", right.text("text")),
        right.text("text").replace("메모장", "공책장"),
        small("other", "1.0.0", ""),
    ] {
        let mut args = args.clone();
        args.put("text", wrong);
        let told = refusal(shop.act(OFFER, offer, "take_file", &args));
        assert!(told.contains("목록에 적힌 것과 다릅니다"), "{told}");
    }
    let mut late = right.clone();
    late.put("step", 7);
    refusal(shop.act(OFFER, offer, "take_file", &late));
    assert_eq!(shop.count("gathered") + shop.count("waiting"), 0);
}

#[test]
fn a_list_that_says_something_else_than_the_file_is_refused() {
    let shop = Shop::new("lie");
    let before = "\"uses\": [\"stock.transfer\"]";
    let list = text(&shop.files);
    let compact = "\"uses\":[\"stock.transfer\"]";
    if list.contains(before) {
        change(&shop.files, before, "\"uses\": []");
    } else {
        change(&shop.files, compact, "\"uses\":[]");
    }
    shop.read().unwrap();
    let told = refusal(shop.fetch("samples"));
    assert!(told.contains("다르게 말합니다"), "{told}");
}

#[test]
fn an_older_or_a_broken_list_changes_nothing() {
    let shop = Shop::new("older");
    shop.read().unwrap();
    let before = text(&shop.files);
    put(&shop.files, "note-1.1.0.mod", &small("note", "1.1.0", ""));
    run(&wish(&shop.files)).unwrap();
    shop.read().unwrap();
    assert_eq!(shop.says("note", "version"), "1.1.0");
    fs::write(shop.files.join("store.json"), before).unwrap();
    refusal(shop.read());
    fs::write(shop.files.join("store.json"), "<html>").unwrap();
    refusal(shop.read());
    assert_eq!(shop.says("note", "version"), "1.1.0");
}

#[test]
fn whoever_stops_halfway_leaves_nothing() {
    let mut shop = Shop::new("halfway");
    shop.read().unwrap();
    let offer = shop.offer("above");
    let begin = |shop: &Shop| {
        let (_, args) = dialog(shop.act(OFFER, offer, "fetch", &Vals::new()).unwrap());
        let next = shop.act(OFFER, offer, "take_file", &shop.fetched(&args));
        assert_eq!(dialog(next.unwrap()).0, "modules.file");
        assert_eq!((shop.count("gathered"), shop.count("waiting")), (1, 0));
    };
    begin(&shop);
    begin(&shop);
    let id = shop.fetch("above").unwrap();
    assert_eq!((shop.count("gathered"), shop.count("waiting")), (0, 2));
    // To get it once more puts the first ones away.
    let again = shop.fetch("above").unwrap();
    assert_ne!(id, again);
    assert_eq!(shop.count("waiting"), 2);
    shop.place.press(again, "drop").unwrap();
    assert_eq!(shop.count("waiting"), 0);
    begin(&shop);
    shop.place.start(None).unwrap();
    assert_eq!(shop.count("gathered"), 0);
}

#[test]
fn a_new_version_and_a_withdrawn_one_are_only_told() {
    let mut shop = Shop::new("newer");
    shop.read().unwrap();
    let id = shop.fetch("note").unwrap();
    assert_eq!(shop.place.told(id, "others"), "");
    shop.place.press(id, "install").unwrap();
    shop.place.again();
    put(&shop.files, "note-1.1.0.mod", &small("note", "1.1.0", ""));
    let mut wish = wish(&shop.files);
    wish.withdraw = vec![(
        "madang/note".to_string(),
        "1.0.0".to_string(),
        "글을 잃습니다.".to_string(),
    )];
    run(&wish).unwrap();
    shop.read().unwrap();
    assert_eq!(shop.says("note", "state"), "newer");
    let why = shop.says("note", "why");
    assert!(
        why.contains("글을 잃습니다.") && why.contains("1.1.0"),
        "{why}"
    );
    assert_eq!(shop.place.told(id, "state"), "on");

    // The same module from a file is not that of the store.
    let id = shop.place.upload(&small("note", "1.2.0", "")).unwrap();
    assert_eq!(shop.place.told(id, "store"), "");
}

#[test]
fn only_an_administrator_sees_the_stores() {
    let shop = Shop::new("rights");
    shop.read().unwrap();
    let clerk = mui::testing::user(shop.place.app(), "clerk", &["base.user"]).unwrap();
    let app = shop.place.app();
    for ctx in [Ctx::user(clerk), Ctx::admin(clerk)] {
        let read = |model: &'static str| {
            app.run(&ctx, |tx| tx.count(model, Domain::All))
                .unwrap_or_default()
        };
        assert_eq!((read(STORE), read(OFFER)), (0, 0));
        assert!(
            app.run(&ctx, |tx| tx.run_action(
                STORE,
                "read",
                &[shop.store],
                &Vals::new()
            ))
            .is_err()
        );
    }
}

#[test]
fn two_stores_with_the_same_module_are_not_mixed_up() {
    let mut shop = Shop::new("two");
    shop.read().unwrap();
    // The other one has a module of this name with other contents, and one that needs it.
    let other = add(&shop.place, "other/modules").unwrap();
    let files = shelf("shop-two-other");
    let note = small("note", "1.0.0", "").replace("메모장", "공책장");
    put(&files, "note-1.0.0.mod", &note);
    first(&files);
    let read = vals! { "text" => text(&files) };
    shop.act(STORE, other, "take_list", &read).unwrap();
    let of_other = |shop: &Shop, name: &str| {
        let wanted = field("store_id").eq(other).and(field("name").eq(name));
        shop.place.see(|tx| Ok(tx.find(OFFER, wanted)?.unwrap()))
    };
    let id = shop.fetch("note").unwrap();
    shop.place.press(id, "install").unwrap();
    shop.place.again();
    assert_eq!(shop.says("note", "why"), "");
    let foreign = of_other(&shop, "note");
    let why = shop.place.told_of(OFFER, foreign, "why");
    assert!(why.contains("다른 파일입니다"), "{why}");
    // What needs the one doesn't take the other for it.
    let above = of_other(&shop, "above");
    let told = refusal(shop.act(OFFER, above, "fetch", &Vals::new()));
    assert!(told.contains("다른 파일입니다"), "{told}");
    shop.fetch("above").unwrap();
}
