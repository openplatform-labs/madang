//! The page of the modules: what the administrator asks for there, and what the next start makes of it.
use crate::common::{GIFT, SAMPLES, changed};
use mbase::crypto::{sha256, to_hex};
use mbase::{Clock, DateTime, Json, Res};
use mkernel::{Ctx, Domain, Home, Outcome, Tx, Vals, field, vals};
use mpackage::declare::Base;
use mpackage::manage::{self, MODEL};
use mpackage::store::{self, FOLDER, Undo};
use mprogram::{first_start, standard};
use mui::testing::{Browser, HASH_ROUNDS, user};
use mui::{App, Rules};
use std::fs;
use std::path::PathBuf;

const NOW: i64 = 1_798_070_400;

pub(crate) struct Place {
    pub folder: PathBuf,
    pub home: Home,
    app: Option<App>,
    _base: Option<mkernel::PostgresForTests>,
}

impl Place {
    pub(crate) fn new(name: &str) -> Place {
        let folder = PathBuf::from(format!("{}/manage-{name}", env!("CARGO_TARGET_TMPDIR")));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let (home, base) = Home::for_tests(&folder).unwrap();
        let mut place = Place {
            folder,
            home,
            app: None,
            _base: base,
        };
        place.start(None).unwrap();
        user(place.app(), "root", &["base.user", "base.system"]).unwrap();
        place
    }

    /// As the program does it.
    pub(crate) fn start(&mut self, failed: Option<&str>) -> Res<()> {
        self.app = None;
        let names = standard::names_of(standard::MODULES)?;
        let base = Base {
            modules: standard::MODULES,
            names: &names,
        };
        let loaded = store::load(&base, &self.folder, &[])?;
        loaded.approvals.save(&self.folder)?;
        let clock = || DateTime::from_secs(NOW).map(Clock::fixed);
        let db = self.home.open(loaded.registry, clock()?)?;
        let news = db.news().to_vec();
        let rules = Rules {
            hash_rounds: HASH_ROUNDS,
            ..Rules::default()
        };
        let app = App::new(db, loaded.channels, clock()?, rules);
        manage::agree(&app, &news)?;
        first_start::prepare(&app, &self.folder, Some("a long password"), None)?;
        let own = standard::builtins(standard::MODULES)?;
        app.run(&Ctx::system(), |tx| {
            manage::tell(tx, &own, &loaded.files, failed)
        })?;
        self.app = Some(app);
        Ok(())
    }

    /// Carries the wishes out and starts again.
    pub(crate) fn again(&mut self) {
        let undo = manage::settle(self.app(), &self.folder).unwrap();
        if undo.is_some() {
            self.start(None).unwrap();
            manage::changed(&self.folder).unwrap();
        }
    }

    /// As the program does it if the start after the wishes fails.
    pub(crate) fn go_back(&mut self, undo: &Undo, why: &str) {
        self.app = None;
        undo.restore(&self.home).unwrap();
        self.start(Some(why)).unwrap();
    }

    /// The groups of the samples, and how many of them this user has.
    pub(crate) fn rights(&self, user: i64) -> (Vec<i64>, usize) {
        self.see(|tx| {
            let groups = tx.search("res.groups", field("code").starts_with("samples."))?;
            let has = tx.links("res.users", user, "group_ids")?;
            let own = groups.iter().filter(|group| has.contains(group)).count();
            Ok((groups, own))
        })
    }

    pub(crate) fn app(&self) -> &App {
        self.app.as_ref().unwrap()
    }

    pub(crate) fn see<T, F: FnOnce(&mut Tx) -> Res<T>>(&self, look: F) -> T {
        self.app().run(&Ctx::system(), look).unwrap()
    }

    pub(crate) fn root(&self) -> i64 {
        self.see(|tx| Ok(tx.find("res.users", field("login").eq("root"))?.unwrap()))
    }

    pub(crate) fn upload(&self, text: &str) -> Res<i64> {
        self.app().run(&Ctx::admin(self.root()), |tx| {
            tx.create(MODEL, vals! { "text" => text })
        })
    }

    pub(crate) fn id(&self, name: &str) -> i64 {
        self.see(|tx| Ok(tx.find(MODEL, field("name").eq(name))?.unwrap()))
    }

    pub(crate) fn press(&self, id: i64, action: &str) -> Res<Outcome> {
        self.app().run(&Ctx::admin(self.root()), |tx| {
            tx.run_action(MODEL, action, &[id], &Vals::new())
        })
    }

    pub(crate) fn told(&self, id: i64, path: &str) -> String {
        self.told_of(MODEL, id, path)
    }

    pub(crate) fn told_of(&self, model: &str, id: i64, path: &str) -> String {
        self.see(|tx| match tx.registry().field(model, path)?.kind {
            mkernel::Kind::One { .. } => tx.link_label(model, id, path),
            _ => tx.text(model, id, path),
        })
    }

    /// As if the program had ended.
    pub(crate) fn close(&mut self) {
        self.app = None;
    }

    /// With the samples in use.
    pub(crate) fn with_samples(name: &str) -> (Place, i64) {
        let mut place = Place::new(name);
        let id = place.upload(SAMPLES).unwrap();
        place.press(id, "install").unwrap();
        place.again();
        assert_eq!(place.told(id, "state"), "on");
        (place, id)
    }

    pub(crate) fn gift(&self) -> i64 {
        self.see(|tx| {
            let partner = tx.create("res.partner", vals! { "name" => "견본 손님" })?;
            tx.create(GIFT, vals! { "partner_id" => partner })
        })
    }

    pub(crate) fn file(&self) -> PathBuf {
        self.folder.join(FOLDER).join("samples.mod")
    }
}

pub(crate) fn refusal<T: std::fmt::Debug>(result: Res<T>) -> String {
    result.unwrap_err().user_message()
}

#[test]
fn a_module_comes_in_works_rests_works_again_and_goes() {
    let mut place = Place::new("life");
    assert_eq!(place.told(place.id("app_stock"), "state"), "builtin");
    let id = place.upload(SAMPLES).unwrap();
    assert_eq!(place.told(id, "state"), "waiting");
    assert!(
        place
            .told(id, "permissions")
            .contains("입출고를 만들고 완료함")
    );
    // Nothing is in the folder before the administrator has allowed it.
    assert!(!place.file().exists());
    place.press(id, "install").unwrap();
    assert!(!place.file().exists());
    place.again();
    assert_eq!(fs::read_to_string(place.file()).unwrap(), SAMPLES);
    assert_eq!(place.told(id, "state"), "on");
    assert_eq!(place.told(id, "wish"), "");
    let gift = place.gift();

    // With data it can't go.
    place.press(id, "remove").unwrap();
    assert_eq!(place.told(id, "wish"), "");
    let text = place.told(id, "trouble");
    assert!(text.contains("견본 1건"), "{text}");

    place.press(id, "stop").unwrap();
    place.again();
    assert_eq!(place.told(id, "state"), "off");
    let clerk = user(place.app(), "clerk", &["samples.user"]).unwrap();
    let as_clerk = Ctx::user(clerk);
    let app = place.app();
    assert_eq!(
        app.run(&as_clerk, |tx| tx.text(GIFT, gift, "state"))
            .unwrap(),
        "draft"
    );
    assert!(
        app.run(&as_clerk, |tx| tx.set(GIFT, gift, "done_date", tx.today()))
            .is_err()
    );
    assert!(app.run(&as_clerk, |tx| tx.delete(GIFT, &[gift])).is_err());
    assert!(
        app.run(&as_clerk, |tx| tx.copy(GIFT, gift, Vals::new()))
            .is_err()
    );
    assert!(
        app.run(&as_clerk, |tx| Ok(tx.actions(GIFT, gift)?.len()))
            .unwrap()
            == 0
    );

    place.press(id, "start").unwrap();
    place.again();
    assert_eq!(place.told(id, "state"), "on");
    place.see(|tx| tx.delete(GIFT, &[gift]));
    place.press(id, "remove").unwrap();
    place.again();
    assert!(!place.file().exists());
    assert_eq!(place.told(id, "state"), "gone");
    place.see(|tx| {
        assert!(!tx.registry().has_model(GIFT));
        assert_eq!(tx.count("account.account", field("code").eq("SMP-EXP"))?, 0);
        assert_eq!(
            tx.count("res.groups", field("code").starts_with("samples."))?,
            0
        );
        assert_eq!(tx.count("ir.xid", field("name").contains("samples"))?, 0);
        assert_eq!(
            tx.count("ir.access", field("model").starts_with("samples."))?,
            0
        );
        let said: Vec<String> = tx
            .history(MODEL, id)?
            .into_iter()
            .map(|it| it.body)
            .collect();
        let said = said.join("\n");
        assert!(
            said.contains("설치를 허락했습니다") && said.contains("지웠습니다"),
            "{said}"
        );
        Ok(())
    });
    // A whole copy from before.
    let copies: Vec<PathBuf> = fs::read_dir(place.folder.join("backups"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(copies.len(), 1);
    assert!(copies[0].join("snapshot").exists() && copies[0].join("modules/samples.mod").exists());
    // And it can come again.
    let id = place.upload(SAMPLES).unwrap();
    place.press(id, "install").unwrap();
    place.again();
    assert_eq!(place.told(id, "state"), "on");
}

#[test]
fn the_copy_from_before_a_deletion_is_a_whole_installation() {
    let (mut place, id) = Place::with_samples("copy");
    place.press(id, "remove").unwrap();
    place.again();
    let copy = fs::read_dir(place.folder.join("backups")).unwrap().next();
    place.app = None;
    // In files, wherever the records were.
    let folder = copy.unwrap().unwrap().path();
    let mut old = Place {
        home: Home::new(&folder, None),
        folder,
        app: None,
        _base: None,
    };
    old.start(None).unwrap();
    assert_eq!(old.told(id, "state"), "on");
}

#[test]
fn a_file_that_does_not_fit_does_not_get_in() {
    let place = Place::new("unfit");
    assert!(refusal(place.upload("")).contains("고르십시오"));
    assert!(refusal(place.upload("module x")).contains("행"));
    let broken = changed("set this.state = \"done\"", "set this.stat = \"done\"");
    assert!(refusal(place.upload(&broken)).contains("선언한 필드에만"));
    let id = place.upload(SAMPLES).unwrap();
    // A second one takes the place of what still waits.
    let next = place
        .upload(&changed("version 1.0.0", "version 1.0.1"))
        .unwrap();
    assert_eq!(place.told(id, "state"), "gone");
    place.press(next, "drop").unwrap();
    assert_eq!(place.told(next, "state"), "gone");
    let (place, _) = Place::with_samples("twice");
    assert!(refusal(place.upload(SAMPLES)).contains("이미 쓰는 파일"));
}

#[test]
fn only_the_administrator_sees_the_modules() {
    let place = Place::new("strangers");
    let clerk = user(place.app(), "clerk", &["base.user"]).unwrap();
    let seen = place
        .app()
        .run(&Ctx::user(clerk), |tx| tx.search(MODEL, Domain::All));
    assert!(seen.is_err() || seen.unwrap().is_empty());
    let made = place.app().run(&Ctx::user(clerk), |tx| {
        tx.create(MODEL, vals! { "text" => SAMPLES })
    });
    assert!(made.is_err());
    // Not even he writes the state himself.
    let id = place.upload(SAMPLES).unwrap();
    let written = place.app().run(&Ctx::admin(place.root()), |tx| {
        tx.set(MODEL, id, "state", "on")
    });
    assert!(written.is_err());
}

#[test]
fn what_was_made_since_keeps_the_module() {
    let (mut place, id) = Place::with_samples("since");
    place.press(id, "remove").unwrap();
    place.gift();
    place.again();
    assert_eq!(place.told(id, "state"), "on");
    assert_eq!(place.told(id, "wish"), "");
    assert!(place.told(id, "trouble").contains("견본 1건"));
}

#[test]
fn values_and_seeds_in_use_keep_the_module() {
    let (place, id) = Place::with_samples("left");
    place.see(|tx| {
        let location = vals! { "name" => "안쪽", "kind" => "samples" };
        tx.create("stock.location", location)
    });
    place.press(id, "remove").unwrap();
    assert_eq!(place.told(id, "wish"), "");
    let text = place.told(id, "trouble");
    assert!(text.contains("'견본'인"), "{text}");
}

#[test]
fn a_start_that_fails_goes_back() {
    let (mut place, id) = Place::with_samples("back");
    let before = fs::read_to_string(place.folder.join(store::APPROVALS)).unwrap();
    place.press(id, "stop").unwrap();
    let undo = manage::settle(place.app(), &place.folder).unwrap().unwrap();
    undo.restore(&place.home).unwrap();
    assert_eq!(
        fs::read_to_string(place.folder.join(store::APPROVALS)).unwrap(),
        before
    );
    place.start(Some("시험")).unwrap();
    assert_eq!(place.told(id, "state"), "on");
    assert_eq!(place.told(id, "trouble"), "시험");
    assert_eq!(place.told(id, "wish"), "");
}

#[test]
fn a_module_that_follows_others_cannot_rest() {
    let mut place = Place::new("reacts");
    let text = format!(
        "{}\nreact on samples.gift when state\n  if this.state == \"done\"\n    set this.done_date = today\n",
        SAMPLES.split("\nabout\n").next().unwrap()
    );
    let about = SAMPLES.split("\nabout\n").nth(1).unwrap();
    let id = place.upload(&format!("{text}\nabout\n{about}")).unwrap();
    place.press(id, "install").unwrap();
    place.again();
    assert!(refusal(place.press(id, "stop")).contains("따라 적는 규칙"));
}

#[test]
fn the_page_shows_the_file_its_rights_and_its_own_words() {
    let place = Place::new("page");
    let app = place.app().admin();
    let mut root = Browser::new(&app);
    root.start().unwrap();
    let typed = [("login", "root"), ("password", "rootroot")];
    root.press("main", "root", "onLogin", &typed).unwrap();
    root.visit(&format!("list/{MODEL}")).unwrap();
    let rows = root.data("main", "/rows").to_string();
    assert!(
        rows.contains("재고 금액") && rows.contains("기본 모듈"),
        "{rows}"
    );
    root.visit(&format!("form/{MODEL}/new")).unwrap();
    root.put("main", "/draft/text", Json::from(SAMPLES));
    root.press("main", "save", "action", &[]).unwrap();
    assert_eq!(place.told(place.id("samples"), "text"), SAMPLES);
    let title = root.component("main", "about__how").unwrap().to_string();
    assert!(title.contains("쓰는 차례"), "{title}");
    root.press("main", "run_install", "action", &[]).unwrap();
    assert_eq!(place.told(place.id("samples"), "wish"), "install");
    assert!(!manage::wants_restart(&app).unwrap());
    root.press("main", "run_restart", "action", &[]).unwrap();
    assert!(manage::wants_restart(&app).unwrap());
}

#[test]
fn a_bundle_comes_in_from_the_page_or_the_folder() {
    let text = crate::bundle::whole();
    for is_uploaded in [true, false] {
        let mut place = Place::new(&format!("bundle-{is_uploaded}"));
        let folder = place.folder.join(FOLDER);
        let file = folder.join("samples.madang");
        let id = if is_uploaded {
            place.upload(&text).unwrap()
        } else {
            fs::create_dir_all(&folder).unwrap();
            fs::write(&file, &text).unwrap();
            place.start(None).unwrap();
            place.id("samples")
        };
        assert_eq!(place.told(id, "state"), "waiting");
        assert_eq!(file.exists(), !is_uploaded);
        let files = place.told(id, "files");
        let files: Vec<&str> = files.lines().collect();
        assert_eq!(files.len(), 5);
        assert!(
            files[1].starts_with("models/gift.mod (2,290바이트)"),
            "{files:?}"
        );
        assert!(files[3].starts_with("rules/gift.mod ("), "{files:?}");
        for (action, state) in [("install", "on"), ("stop", "off"), ("start", "on")] {
            place.press(id, action).unwrap();
            place.again();
            assert_eq!(place.told(id, "state"), state);
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
        // The same module as a single file would be another version of it.
        assert!(refusal(place.upload(SAMPLES)).contains("버전은 1.0.0(으)로 같은데"));
        place.press(id, "remove").unwrap();
        place.again();
        assert_eq!(place.told(id, "state"), "gone");
        assert!(!file.exists());
    }
    let mut place = Place::new("bundle-broken");
    let broken = text.replacen("\nend\n", "\nEND\n", 1);
    assert!(refusal(place.upload(&broken)).contains("묶음이 깨졌습니다"));
    let wrong = text.replacen("this.state = \"done\"", "this.stata = \"done\"", 1);
    assert_eq!(wrong.len(), text.len());
    assert!(refusal(place.upload(&wrong)).contains("rules/gift.mod"));
    // A single file has no list, and a bundle takes the place of one that still waits.
    let single = place.upload(SAMPLES).unwrap();
    assert_eq!(place.told(single, "files"), "");
    let id = place.upload(&text).unwrap();
    assert_eq!(place.told(single, "state"), "gone");
    place.press(id, "install").unwrap();
    place.again();
    let names: Vec<_> = fs::read_dir(place.folder.join(FOLDER))
        .unwrap()
        .map(|it| it.unwrap().file_name())
        .collect();
    assert_eq!(names, ["samples.madang"]);
}

#[test]
fn the_form_sends_the_text_of_a_file_only_once() {
    let place = Place::new("once");
    let app = place.app().admin();
    let mut root = Browser::of(&app, place.root()).unwrap();
    root.visit(&format!("form/{MODEL}/new")).unwrap();
    let choose = |root: &mut Browser, text: &str| {
        root.put("main", "/draft/text", Json::from(text));
        root.press("main", "text", "onChange", &[]).unwrap();
        let state = root.data("main", "/form/state").to_string();
        assert!(!state.contains("견본"), "{state}");
        assert!(state.len() < 2_000, "{}", state.len());
        assert_eq!(
            root.data("main", "/draft/text").as_str().unwrap_or(""),
            text
        );
    };
    // Another file, none, and the first again: the last one counts, also if nothing has told of it.
    let other = changed("version 1.0.0", "version 1.0.1");
    choose(&mut root, SAMPLES);
    choose(&mut root, &other);
    choose(&mut root, "");
    root.press("main", "save", "action", &[]).unwrap();
    assert!(
        place
            .see(|tx| tx.find(MODEL, field("name").eq("samples")))
            .is_none()
    );
    choose(&mut root, &other);
    choose(&mut root, &other);
    root.press("main", "save", "action", &[]).unwrap();
    assert_eq!(place.told(place.id("samples"), "text"), other);

    root.visit(&format!("form/{MODEL}/new")).unwrap();
    choose(&mut root, &other);
    root.put("main", "/draft/text", Json::from(SAMPLES));
    root.press("main", "save", "action", &[]).unwrap();
    let id = place
        .see(|tx| tx.find(MODEL, field("state").eq("waiting")))
        .unwrap();
    assert_eq!(place.told(id, "text"), SAMPLES);
}

/// Builds on the samples.
fn child() -> String {
    let about = SAMPLES.split("\nabout\n").nth(1).unwrap();
    [
        "module child \"견본 다음\"",
        "  maker madang",
        "  version 1.0.0",
        "  language 1",
        "  platform 1",
        "  summary \"견본에 기댄다\"",
        "  needs app_base, madang/samples 1.0",
        "",
        "group child.user \"견본 다음\" includes base.user",
        "",
        "model child.thing \"것\"",
        "  field name text \"이름\"",
        "  allow child.user read",
        "",
        "about",
        about,
    ]
    .join("\n")
}

#[test]
fn a_deletion_that_fails_brings_back_who_had_the_module() {
    let (mut place, id) = Place::with_samples("undeleted");
    let clerk = user(place.app(), "clerk", &["samples.user"]).unwrap();
    let before = place.rights(clerk);
    assert!(before.1 > 0);
    place.press(id, "remove").unwrap();
    let undo = manage::settle(place.app(), &place.folder).unwrap().unwrap();
    assert_eq!(undo.has_failed(), None);
    assert!(!place.file().exists() && place.rights(clerk).0.is_empty());
    // The new start comes as far as the ledger, and writes into it.
    place.start(None).unwrap();
    place.see(|tx| tx.create("res.partner", vals! { "name" => "그 사이" }));
    place.app().checkpoint().unwrap();
    place.see(|tx| tx.create("res.partner", vals! { "name" => "그 뒤" }));
    place.go_back(&undo, "시험");
    assert_eq!(place.rights(clerk), before);
    assert_eq!(place.told(id, "state"), "on");
    assert_eq!(place.told(id, "trouble"), "시험");
    assert_eq!(place.told(id, "wish"), "");
    let since = field("name").is_in(["그 사이", "그 뒤"]);
    assert_eq!(place.see(|tx| tx.count("res.partner", since)), 0);
    // All is well after one more start, and with documents of the module.
    place.gift();
    place.start(None).unwrap();
    assert_eq!(place.rights(clerk), before);
}

#[test]
fn a_deletion_that_can_not_change_the_files_brings_the_ledger_back() {
    let (mut place, id) = Place::with_samples("unmoved");
    let clerk = user(place.app(), "clerk", &["samples.user"]).unwrap();
    let before = place.rights(clerk);
    place.press(id, "remove").unwrap();
    // Nobody can read a folder as a file.
    let stone = place.folder.join(FOLDER).join("samples.madang");
    fs::create_dir(&stone).unwrap();
    let undo = manage::settle(place.app(), &place.folder).unwrap().unwrap();
    let why = undo.has_failed().unwrap();
    fs::remove_dir(&stone).unwrap();
    assert!(place.file().exists());
    place.go_back(&undo, &why);
    assert_eq!(place.rights(clerk), before);
    assert_eq!(place.told(id, "state"), "on");
    assert_eq!(place.told(id, "wish"), "");
    assert_eq!(place.told(id, "trouble"), why);
}

#[test]
fn nothing_starts_on_a_module_that_rests() {
    let (mut place, samples) = Place::with_samples("rests");
    place.press(samples, "stop").unwrap();
    place.again();
    let id = place.upload(&child()).unwrap();
    assert!(refusal(place.press(id, "install")).contains("samples이(가) 중지되어"));
    assert_eq!(place.told(id, "wish"), "");
    // Both together are fine, but not if only the first one is taken back.
    place.press(samples, "start").unwrap();
    place.press(id, "install").unwrap();
    assert!(refusal(place.press(samples, "keep")).contains("중지되어"));
    place.again();
    assert_eq!(place.told(id, "state"), "on");
    assert!(refusal(place.press(samples, "stop")).contains("기대는 모듈이 쓰는 중"));
    for one in [id, samples] {
        place.press(one, "stop").unwrap();
    }
    place.again();
    assert!(refusal(place.press(id, "start")).contains("중지되어"));

    // The same from the command line.
    let (mut place, samples) = Place::with_samples("rests-command");
    place.press(samples, "stop").unwrap();
    place.again();
    place.app = None;
    let text = child();
    fs::write(place.folder.join(FOLDER).join("child.mod"), &text).unwrap();
    let names = standard::names_of(standard::MODULES).unwrap();
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let wanted = [("child".to_string(), to_hex(&sha256(text.as_bytes())))];
    let refused = store::load(&base, &place.folder, &wanted).err().unwrap();
    assert!(refused.user_message().contains("samples이(가) 중지되어"));
}

#[test]
fn a_right_that_is_off_is_still_off_after_a_rest() {
    let (mut place, id) = Place::with_samples("off-rest");
    let own = |place: &Place| {
        place.see(|tx| {
            let every = field("active").eq(true).or(field("active").eq(false));
            let own = field("key").starts_with("samples.gift/samples.user/");
            let mut found = Vec::new();
            for id in tx.search("ir.access", every.and(own))? {
                found.push((id, tx.flag("ir.access", id, "active")?));
            }
            Ok(found)
        })
    };
    let first = own(&place);
    assert_eq!(first.len(), 1);
    place.see(|tx| tx.write("ir.access", &[first[0].0], vals! { "active" => false }));
    for action in ["stop", "start"] {
        place.press(id, action).unwrap();
        place.again();
        assert_eq!(own(&place), [(first[0].0, false)], "{action}");
    }
}
