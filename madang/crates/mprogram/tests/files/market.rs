//! The list of a store: how it is made, what it refuses to say, and what a program refuses to believe.
use crate::bundle::whole;
use crate::common::SAMPLES;
use mbase::{Error, Res};
use mpackage::declare::Base;
use mpackage::market::choose::{There, choose};
use mpackage::market::list::{Entry, List, Spot};
use mpackage::market::make::{Made, Wish, make};
use mprogram::standard;
use std::fs;
use std::path::{Path, PathBuf};

const COMMIT: &str = "76197d2f283a99c4c2e51650523d8ff1c5aab4f6";

const SMALL: &str = r#"module NAME "작은 것 NAME"
  maker madang
  version VERSION
  language 1
  platform 1
  summary "NAME을(를) 적습니다."
  needs app_baseMORE

group NAME.user "담당" includes base.user

model NAME.note "메모"
  field name text "이름" required
  allow NAME.user read, create, write, delete

menu crm NAME "메모장"

list NAME.note "메모" in NAME
  columns name

form NAME.note
  section main "메모": name

about
  {"version": "1.0", "createSurface": {"surfaceId": "about", "catalogId": "urn:madang:catalog:1",
    "components": [{"id": "root", "component": "Text", "text": "NAME"}]}}
"#;

/// A module that keeps notes. `more` goes behind what it needs.
pub fn small(name: &str, version: &str, more: &str) -> String {
    let text = SMALL.replace("VERSION", version).replace("MORE", more);
    text.replace("NAME", name)
}

fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(format!("{}/market-{name}", env!("CARGO_TARGET_TMPDIR")));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("modules")).unwrap();
    folder
}

pub fn put(folder: &Path, name: &str, text: &str) {
    fs::write(folder.join("modules").join(name), text).unwrap();
}

pub fn wish(folder: &Path) -> Wish {
    Wish {
        folder: folder.to_str().unwrap().to_string(),
        ..Wish::default()
    }
}

pub fn run(wish: &Wish) -> Res<Made> {
    let names = standard::names_of(standard::MODULES).unwrap();
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    make(&base, wish)
}

pub fn first(folder: &Path) -> Made {
    let named = Wish {
        name: Some("trial".to_string()),
        title: Some("시험 스토어".to_string()),
        ..wish(folder)
    };
    run(&named).unwrap()
}

fn look(folder: &Path) -> Res<Made> {
    run(&Wish {
        only_looks: true,
        ..wish(folder)
    })
}

pub fn text(folder: &Path) -> String {
    fs::read_to_string(folder.join("store.json")).unwrap()
}

fn why<T>(result: Res<T>) -> String {
    match result {
        Err(Error::Invalid(text)) => text,
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("nothing was wrong"),
    }
}

/// The module of the guide, and one that builds on another.
pub fn shelf(name: &str) -> PathBuf {
    let folder = folder(name);
    put(&folder, "samples-1.0.0.madang", &whole());
    put(&folder, "note-1.0.0.mod", &small("note", "1.0.0", ""));
    let above = small("above", "1.0.0", ", madang/note 1.0");
    put(&folder, "above-1.0.0.mod", &above);
    folder
}

#[test]
fn the_same_files_give_the_same_list() {
    let folder = shelf("same");
    let made = first(&folder);
    assert_eq!((made.revision, made.is_changed), (1, true));
    let before = text(&folder);
    let list = List::read(&before).unwrap();
    let names: Vec<String> = list.modules.iter().map(|it| it.full_name()).collect();
    assert_eq!(names, ["madang/above", "madang/note", "madang/samples"]);
    assert_eq!(list.modules[0].needs, ["app_base", "madang/note 1.0"]);
    assert_eq!(list.modules[2].asks.uses, ["stock.transfer"]);
    let again = run(&wish(&folder)).unwrap();
    assert_eq!((again.revision, again.is_changed), (1, false));
    assert_eq!(text(&folder), before);
    look(&folder).unwrap();
}

#[test]
fn what_is_out_stays_as_it_is() {
    let folder = shelf("out");
    first(&folder);
    let before = text(&folder);
    let refused = |wanted: &str| {
        for result in [run(&wish(&folder)), look(&folder)] {
            let told = why(result);
            assert!(told.contains(wanted), "{told}");
        }
        assert_eq!(text(&folder), before);
    };
    let other = small("note", "1.0.0", "").replace("메모장", "공책");
    put(&folder, "note-1.0.0.mod", &other);
    refused("이미 낸 버전의 파일이 바뀌었습니다");
    fs::remove_file(folder.join("modules/note-1.0.0.mod")).unwrap();
    refused("modules/note-1.0.0.mod이(가) 없습니다");
    put(&folder, "note-1.0.0.mod", &small("note", "1.0.0", ""));
    put(&folder, "note-2.mod", &small("note", "2.0.0", ""));
    refused("note-2.0.0.mod여야 합니다");
    fs::remove_file(folder.join("modules/note-2.mod")).unwrap();
    let lost = small("lost", "1.0.0", ", madang/nowhere 1.0");
    put(&folder, "lost-1.0.0.mod", &lost);
    refused("madang/nowhere 1.0이(가) 이 스토어에 없습니다");
    let theirs = small("lost", "1.0.0", "").replace("model lost.note", "model lost,note");
    put(&folder, "lost-1.0.0.mod", &theirs);
    refused("lost");
    let theirs = small("note", "3.0.0", "").replace("maker madang", "maker other");
    fs::remove_file(folder.join("modules/lost-1.0.0.mod")).unwrap();
    put(&folder, "note-3.0.0.mod", &theirs);
    refused("두 제작자");
}

#[test]
fn a_new_version_and_a_withdrawn_one_are_told() {
    let folder = shelf("grows");
    first(&folder);
    put(&folder, "note-1.1.0.mod", &small("note", "1.1.0", ""));
    assert_eq!(run(&wish(&folder)).unwrap().revision, 2);
    let back = |version: &str| Wish {
        withdraw: vec![(
            "madang/note".to_string(),
            version.to_string(),
            "이름을 잘못 적습니다.".to_string(),
        )],
        ..wish(&folder)
    };
    assert_eq!(run(&back("1.1.0")).unwrap().revision, 3);
    let list = List::read(&text(&folder)).unwrap();
    let gone = list.find("madang/note", "1.1.0").unwrap();
    assert_eq!(gone.withdrawn, "이름을 잘못 적습니다.");
    // Nothing would be left for the module that builds on it.
    assert!(why(run(&back("1.0.0"))).contains("이 스토어에 없습니다"));
    assert_eq!(run(&wish(&folder)).unwrap().revision, 3);
    look(&folder).unwrap();
}

#[test]
fn a_list_that_was_written_by_hand_is_found_out() {
    let folder = shelf("hand");
    first(&folder);
    let right = text(&folder);
    for (old, new) in [
        ("\"title\": \"작은 것 note\"", "\"title\": \"큰 것\""),
        ("note을(를) 적습니다.", "모두 합니다."),
        ("\"needs\": [\"app_base\"]", "\"needs\": []"),
        ("\"stock.transfer\",", ""),
        ("modules/note-1.0.0.mod", "modules/note-1.0.1.mod"),
        ("\"sha256\": \"", "\"sha256\": \"0"),
        ("\"language\": 1", "\"language\": 2"),
        ("  \"revision\"", "   \"revision\""),
    ] {
        assert!(right.contains(old), "{old}");
        let mut changed = right.replacen(old, new, 1);
        if old.contains("sha256") {
            // As long as before.
            let at = changed.find("\"sha256\": \"0").unwrap() + 11 + 64;
            changed.remove(at);
        }
        fs::write(folder.join("store.json"), &changed).unwrap();
        why(look(&folder));
        assert_eq!(text(&folder), changed);
    }
}

#[test]
fn a_file_of_another_repository_needs_a_commit_and_a_copy() {
    let folder = folder("others");
    let copy = folder.join("copy.mod");
    fs::write(&copy, SAMPLES).unwrap();
    let spot = Spot::other("somebody/things", COMMIT, "dist/samples.mod").unwrap();
    let from = vec![(spot.clone(), copy.to_str().unwrap().to_string())];
    let named = Wish {
        name: Some("trial".to_string()),
        title: Some("시험".to_string()),
        from: from.clone(),
        ..wish(&folder)
    };
    run(&named).unwrap();
    assert_eq!(List::read(&text(&folder)).unwrap().modules[0].file, spot);
    // The list is right as far as anybody can see, and that isn't enough to say so.
    assert_eq!(run(&wish(&folder)).unwrap().revision, 1);
    assert!(why(look(&folder)).contains("보지 못했습니다"));
    let with_copy = Wish {
        from,
        only_looks: true,
        ..wish(&folder)
    };
    run(&with_copy).unwrap();
    for (repository, commit, path) in [
        ("somebody", COMMIT, "a.mod"),
        ("some body/things", COMMIT, "a.mod"),
        ("somebody/things", "main", "a.mod"),
        ("somebody/things", COMMIT, "../a.mod"),
        ("somebody/things", COMMIT, "a.mod?x=1"),
        ("somebody/things", COMMIT, "a.txt"),
        ("../things", COMMIT, "a.mod"),
    ] {
        assert!(Spot::other(repository, commit, path).is_err(), "{path}");
    }
}

#[test]
fn a_program_reads_only_what_it_knows() {
    let folder = shelf("reads");
    first(&folder);
    let right = text(&folder);
    for (old, new) in [
        ("\"format\": 1", "\"format\": 2"),
        ("\"revision\"", "\"extra\": 1, \"revision\""),
        ("\"size\"", "\"extra\": 1, \"size\""),
        ("\"uses\"", "\"commands\""),
        ("\"path\"", "\"url\": \"https://example.com\", \"path\""),
        ("modules/note-1.0.0.mod", "/etc/note-1.0.0.mod"),
        ("\"version\": \"1.0.0\"", "\"version\": \"1.0\""),
        ("작은 것 note", "작은 것\\nnote"),
    ] {
        assert!(right.contains(old), "{old}");
        assert!(List::read(&right.replacen(old, new, 1)).is_err(), "{new}");
    }
    assert!(List::read(&" ".repeat(600 * 1024)).is_err());
}

#[test]
fn an_old_or_a_changed_list_is_refused() {
    let folder = shelf("follows");
    first(&folder);
    let before = List::read(&text(&folder)).unwrap();
    put(&folder, "note-1.1.0.mod", &small("note", "1.1.0", ""));
    run(&wish(&folder)).unwrap();
    let after = List::read(&text(&folder)).unwrap();
    after.must_follow(&before).unwrap();
    after.must_follow(&after).unwrap();
    assert!(why(before.must_follow(&after)).contains("옛것"));
    let changed = |change: fn(&mut List)| {
        let mut list = after.clone();
        change(&mut list);
        why(list.must_follow(&after))
    };
    assert!(changed(|it| it.store = "other".to_string()).contains("이름"));
    assert!(changed(|it| it.title = "다른 제목".to_string()).contains("개정 번호"));
    assert!(changed(|it| drop(it.modules.pop())).contains("없어졌습니다"));
    assert!(changed(|it| it.modules[0].sha256 = "0".repeat(64)).contains("바뀌었습니다"));
}

fn entry(name: &str, version: &str, needs: &[&str]) -> Entry {
    let mut entry = Entry {
        maker: "madang".to_string(),
        name: name.to_string(),
        version: version.to_string(),
        title: name.to_string(),
        summary: String::new(),
        language: 1,
        platform: 1,
        needs: vec!["app_base".to_string()],
        asks: Default::default(),
        file: Spot::own(&format!("modules/{name}-{version}.mod")),
        size: 1,
        sha256: format!("{name} {version}"),
        withdrawn: String::new(),
    };
    entry.needs.extend(needs.iter().map(|it| it.to_string()));
    entry
}

fn there(name: &str, version: &str) -> There {
    There {
        full_name: format!("madang/{name}"),
        name: name.to_string(),
        version: version.to_string(),
        sha256: format!("{name} {version}"),
        is_off: false,
    }
}

fn chosen(modules: &[Entry], there: &[There]) -> Res<Vec<String>> {
    let mut list = List {
        store: "trial".to_string(),
        title: String::new(),
        revision: 1,
        modules: modules.to_vec(),
    };
    list.sort()?;
    let wanted = list.find("madang/a", "1.0.0").unwrap();
    let found = choose(&list, wanted, there, &["app_base"])?;
    Ok(found
        .iter()
        .map(|it| format!("{} {}", it.name, it.version))
        .collect())
}

/// The table of `docs/PACKAGES.md`, section 7.
#[test]
fn what_a_module_needs_comes_with_it() {
    let a = entry("a", "1.0.0", &["madang/b 1.2"]);
    let all = [
        a.clone(),
        entry("b", "1.1.0", &[]),
        entry("b", "1.2.0", &[]),
        entry("b", "1.10.0", &["madang/c 1.0"]),
        entry("b", "2.0.0", &[]),
        entry("c", "1.0.0", &[]),
    ];
    let is = |there: &[There]| chosen(&all, there).unwrap();
    assert_eq!(is(&[]), ["a 1.0.0", "b 1.10.0", "c 1.0.0"]);
    // What is there stays, though there is something newer.
    assert_eq!(is(&[there("b", "1.2.0")]), ["a 1.0.0"]);
    let not = |there: There| why(chosen(&all, &[there]));
    assert!(not(there("b", "1.1.0")).contains("먼저 새 버전으로"));
    assert!(not(there("b", "2.0.0")).contains("먼저 새 버전으로"));
    let foreign = There {
        sha256: "by hand".to_string(),
        ..there("b", "1.2.0")
    };
    assert!(not(foreign).contains("다른 파일"));
    let namesake = There {
        full_name: "other/b".to_string(),
        ..there("b", "1.2.0")
    };
    assert!(not(namesake).contains("이름이 같은 다른 모듈"));
    let off = There {
        is_off: true,
        ..there("b", "1.2.0")
    };
    assert!(not(off).contains("다시 켜십시오"));
    assert!(why(chosen(&all[..2], &[])).contains("이 스토어에 없습니다"));
}

#[test]
fn a_version_has_to_suit_all_that_ask_for_it() {
    let two = [
        entry("a", "1.0.0", &["madang/b 1.0", "madang/c 1.0"]),
        entry("b", "1.0.0", &[]),
        entry("b", "1.5.0", &[]),
        entry("c", "1.0.0", &["madang/b 1.3"]),
    ];
    assert_eq!(
        chosen(&two, &[]).unwrap(),
        ["a 1.0.0", "b 1.5.0", "c 1.0.0"]
    );
    let mut torn = two.to_vec();
    torn[3] = entry("c", "1.0.0", &["madang/b 2.0"]);
    torn.push(entry("b", "2.0.0", &[]));
    assert!(why(chosen(&torn, &[])).contains("이 스토어에 없습니다"));
    let mut newest = two.to_vec();
    newest[2].withdrawn = "틀립니다.".to_string();
    assert!(why(chosen(&newest, &[])).contains("이 스토어에 없습니다"));
    let round = [
        entry("a", "1.0.0", &["madang/b 1.0"]),
        entry("b", "1.0.0", &["madang/a 1.0"]),
    ];
    assert!(why(chosen(&round, &[])).contains("서로를"));
    let strange = [entry("a", "1.0.0", &["app_nothing"])];
    assert!(why(chosen(&strange, &[])).contains("이 마당에 없는"));
    let mut many = vec![entry("a", "1.0.0", &["madang/m0 1.0"])];
    for n in 0..17 {
        let next = format!("madang/m{} 1.0", n + 1);
        let needs: Vec<&str> = if n < 16 { vec![&next] } else { Vec::new() };
        many.push(entry(&format!("m{n}"), "1.0.0", &needs));
    }
    assert!(why(chosen(&many, &[])).contains("16개"));
}
