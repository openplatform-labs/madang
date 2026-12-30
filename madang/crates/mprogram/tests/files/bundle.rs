//! Modules of several files: how they become one, and what is refused.
use crate::common::{SAMPLES, faults, load};
use crate::store::{approvals, folder as data_folder, refused, start};
use mbase::Res;
use mbase::crypto::{sha256, to_hex};
use mpackage::Faults;
use mpackage::bundle::{MAX_BYTES, MAX_FILE_BYTES, Piece, open, write};
use mpackage::declare::Base;
use mpackage::pack::{Packed, pack};
use mpackage::read::{Package, read};
use mpackage::store::{self, Change, FOLDER};
use mprogram::standard;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

/// The same on every machine, and with every compiler.
const SUM: &str = "93a516a388dedf61f2fc8187d0abbb23eaf1e2f3224883afd8a29e02af54a203";
const PARTS: [&str; 3] = ["models/gift.mod", "screens/gift.mod", "rules/gift.mod"];

/// The module of the guide, taken apart.
pub fn pieces() -> Vec<Piece> {
    let (head, rest) = SAMPLES.split_once("\n\n").unwrap();
    let cut = |text: &'static str, at: &str| text.split_at(text.find(at).unwrap());
    let (models, rest) = cut(rest, "menu stock");
    let (screens, rest) = cut(rest, "button send");
    let (rules, about) = cut(rest, "about\n");
    let mut head = format!("{head}\n");
    for part in PARTS {
        head.push_str(&format!("  part {part}\n"));
    }
    let about = about.strip_prefix("about\n").unwrap();
    let texts = [head.as_str(), models, screens, rules, about];
    let paths = ["module.mod", PARTS[0], PARTS[1], PARTS[2], "about.a2ui"];
    let all = paths.iter().zip(texts);
    all.map(|(path, text)| piece(path, text)).collect()
}

fn piece(path: &str, text: &str) -> Piece {
    Piece {
        path: path.to_string(),
        text: text.to_string(),
    }
}

pub fn whole() -> String {
    write(pieces()).unwrap()
}

/// With one file changed.
fn with(path: &str, old: &str, new: &str) -> String {
    let mut pieces = pieces();
    let piece = pieces.iter_mut().find(|it| it.path == path).unwrap();
    assert!(piece.text.contains(old), "{old}");
    piece.text = piece.text.replacen(old, new, 1);
    write(pieces).unwrap()
}

fn parsed(text: &str) -> (Package, String) {
    let mut faults = Faults::default();
    let package = read(text, &mut faults);
    (package, mpackage::fault::lines(&faults.list))
}

/// All that a package says, but not where it stands.
fn meaning(text: &str) -> String {
    let (mut package, faults) = parsed(text);
    assert_eq!(faults, "");
    package.head.files.clear();
    let all = format!("{package:#?}");
    let is_place = |line: &&str| line.trim_start().starts_with("line: ");
    let lines: Vec<&str> = all.lines().filter(|line| !is_place(line)).collect();
    lines.join("\n")
}

#[test]
fn a_bundle_means_what_the_single_file_means() {
    let text = whole();
    assert_eq!(meaning(&text), meaning(SAMPLES));
    assert!(load(&[&text]).is_ok());
    assert_eq!(to_hex(&sha256(text.as_bytes())), SUM);
    // Whatever order they are given in.
    let mut turned = pieces();
    turned.reverse();
    assert_eq!(write(turned).unwrap(), text);
}

#[test]
fn a_mistake_is_told_with_its_file_and_its_line() {
    let text = with(PARTS[2], "set this.state =", "set this.stat =");
    let rules = &pieces()[3].text;
    let line = rules.lines().position(|it| it.contains("set this.state"));
    let place = format!(
        "samples → rules/gift.mod → button send on samples.gift → {}행",
        line.unwrap() + 1
    );
    let all = faults(&[&text]);
    assert!(all.contains(&place), "{all}");
    let all = parsed(&with("about.a2ui", "\"1.0\"", "\"2.0\"")).1;
    assert!(all.contains("samples → about.a2ui → about → 1행"), "{all}");
    let all = parsed(&with("module.mod", "language 1", "language 2")).1;
    assert!(all.contains("samples → module.mod → "), "{all}");
    // A bracket that one file leaves open doesn't swallow the next.
    let all = parsed(&with(
        PARTS[0],
        "read where company_id in",
        "read where (company_id in",
    ))
    .1;
    assert!(all.contains("models/gift.mod"), "{all}");
    assert!(!all.contains("screens/"), "{all}");
}

#[test]
fn no_other_bytes_pass_for_the_bundle() {
    let text = whole();
    for end in 0..text.len() {
        if let Some(part) = text.get(..end) {
            assert!(open(part).is_err(), "{end}");
        }
    }
    // Each byte that isn't in a file, with each of a few others in its place.
    let mut places: Vec<usize> = Vec::new();
    let mut at = 0;
    let mut lines = vec!["madang bundle 1\n".len()];
    let mut order = pieces();
    order.sort_by_key(|piece| (piece.path != "module.mod", piece.path.clone()));
    lines.extend(order.iter().map(|it| {
        let line = format!("file {} {}\n", it.path, it.text.len());
        line.len()
    }));
    for (place, length) in lines.iter().enumerate() {
        places.extend(at..at + length);
        at += length;
        if place > 0 {
            at += order[place - 1].text.len();
            places.push(at);
            at += 1;
        }
    }
    places.extend(at..text.len());
    assert_eq!(at + "end\n".len(), text.len());
    for place in places {
        for other in ["0", "7", " ", "\n", "/", ".", "a", "\r"] {
            if text.get(place..place + 1) == Some(other) {
                continue;
            }
            let mut wrong = text.clone();
            wrong.replace_range(place..place + 1, other);
            assert_ne!(parsed(&wrong).1, "", "{place}: {other:?}");
        }
    }
}

#[test]
fn what_could_be_written_in_two_ways_is_refused() {
    let text = whole();
    let head = &pieces()[0];
    let size = format!("file module.mod {}\n", head.text.len());
    for (old, new) in [
        (size.clone(), size.replace("mod ", "mod 0")),
        (size.clone(), size.replace("mod ", "mod +")),
        ("madang bundle 1\n".into(), "madang bundle 2\n".into()),
        ("madang bundle 1\n".into(), "madang bundle 1\r\n".into()),
        ("\nend\n".into(), "\nend\n\n".into()),
        ("\nend\n".into(), "\nend".into()),
        (
            "\nend\n".into(),
            "\nfile about.a2ui 1\nx\nend\n".to_string(),
        ),
        (
            "\nend\n".into(),
            "\nfile a.mod 99999999999999999999\nx\nend\n".to_string(),
        ),
    ] {
        assert!(text.contains(&old), "{old}");
        assert!(open(&text.replacen(&old, &new, 1)).is_err(), "{new}");
    }
    // Two files in the wrong order.
    let place = |path: &str| text.find(&format!("file {path} ")).unwrap();
    let (about, models, rules) = (place("about.a2ui"), place(PARTS[0]), place(PARTS[2]));
    let part = |from: usize, to: usize| text.get(from..to).unwrap();
    let turned = [
        part(0, about),
        part(models, rules),
        part(about, models),
        part(rules, text.len()),
    ];
    assert!(open(&turned.concat()).is_err());
}

#[test]
fn only_plain_files_get_into_a_bundle() {
    let refused = |path: &str, text: &str| {
        let mut all = pieces();
        all.push(piece(path, text));
        write(all).is_err()
    };
    assert!(!refused("a/b/c.mod", ""));
    for path in [
        "",
        "/a.mod",
        "a/",
        "../a.mod",
        "a/../b.mod",
        "a//b.mod",
        "./a.mod",
        ".git",
        "a/b/c/d.mod",
        "A.mod",
        "a b.mod",
        "a\\b.mod",
        "a\nb.mod",
        "가.mod",
        "module.mod",
        "about.a2ui",
        &"a".repeat(101),
    ] {
        assert!(refused(path, ""), "{path:?}");
    }
    for text in ["a\r\nb", "\0", "\u{1b}[2J", &"a".repeat(MAX_FILE_BYTES + 1)] {
        assert!(refused("a.mod", text));
    }
    assert!(!refused("a.mod", &"a".repeat(MAX_FILE_BYTES)));
    let many = |count: usize| {
        let mut all = vec![piece("module.mod", "")];
        all.extend((1..count).map(|no| piece(&format!("{no}.mod"), "")));
        write(all).is_ok()
    };
    assert!(many(64) && !many(65));
    let full = "a".repeat(MAX_FILE_BYTES);
    let mut all = vec![piece("module.mod", "")];
    all.extend((0..4).map(|no| piece(&format!("{no}.mod"), &full)));
    assert!(write(all).is_err());
    assert!(open(&"a".repeat(MAX_BYTES + 1)).is_err());
    assert!(write(vec![piece("a.mod", "")]).is_err());
}

#[test]
fn the_head_says_what_belongs_to_the_module() {
    let head = |old: &str, new: &str| parsed(&with("module.mod", old, new)).1;
    assert!(head("  part rules/gift.mod\n", "").contains("적지 않은 파일"));
    let more = |line: &str| {
        let line = format!("  part rules/gift.mod\n{line}\n");
        head("  part rules/gift.mod\n", &line)
    };
    assert_eq!(more("  # part x.mod"), "");
    assert!(more("  part more.mod").contains("파일이 없습니다"));
    assert!(more("  part rules/gift.mod # again").contains("두 번"));
    for path in [
        "../x.mod",
        "x.txt",
        "module.mod",
        "about.a2ui",
        "\"x.mod\"",
        "x.mod y.mod",
        "",
    ] {
        assert_ne!(more(&format!("  part {path}")), "", "{path}");
    }
    assert!(more("group samples.more \"더\"").contains("머리만"));
    assert!(more("about\n  {}").contains("머리만"));
    let part = |line: &str| parsed(&with(PARTS[1], "menu", &format!("{line}\nmenu"))).1;
    assert!(part("module samples \"견본\"").contains("첫 줄에 한 번만"));
    let mut own = pieces();
    own[3].text.push_str("about\n  {}\n");
    let all = parsed(&write(own).unwrap()).1;
    assert!(all.contains("about.a2ui에만"), "{all}");
    let mut none = pieces();
    none.retain(|piece| piece.path != "about.a2ui");
    assert!(parsed(&write(none).unwrap()).1.contains("about.a2ui가"));
    // One model in two files.
    let twice = "model samples.gift \"견본\"\n  field name text \"번호\"\n";
    assert!(part(twice).contains("두 번 적었습니다"));
    // A single file has no parts.
    for line in ["  part x.mod", "  part \"x.mod\""] {
        let text = SAMPLES.replacen("  platform 1\n", &format!("  platform 1\n{line}\n"), 1);
        let all = parsed(&text).1;
        assert!(all.contains("폴더로 만든 모듈"), "{all}");
    }
}

fn put(folder: &Path, file: &str, text: &str) -> String {
    fs::write(folder.join(FOLDER).join(file), text).unwrap();
    to_hex(&sha256(text.as_bytes()))
}

#[test]
fn a_bundle_gets_in_with_permission_and_a_broken_one_never() {
    let folder = data_folder("bundle");
    let text = whole();
    let sum = put(&folder, "samples.madang", &text);
    let news = start(&folder, &[]).unwrap().news;
    assert!(news.iter().any(|(_, line)| line.contains(&sum)));
    for wrong in [
        text.replacen("\nend\n", "\nEND\n", 1),
        text.replacen("part rules", "part ruler", 1),
        text.replacen("file about.a2ui", "file about.a3ui", 1),
    ] {
        let sum = put(&folder, "samples.madang", &wrong);
        let all = refused(&folder, &[&sum]);
        assert!(all.contains("\nsamples"), "{all}");
        // Without permission it is told, and the program starts.
        let loaded = start(&folder, &[]).unwrap();
        assert!(!loaded.registry.has_model("samples.gift"));
        assert_ne!(loaded.files[0].faults, "");
    }
    // A name that nobody has declared is only noticed with the rest of the program.
    let wrong = put(
        &folder,
        "samples.madang",
        &with(PARTS[1], "samples.gift", "samples.gifs"),
    );
    assert!(refused(&folder, &[&wrong]).contains("screens/gift.mod"));
    put(&folder, "samples.madang", &text);
    let loaded = start(&folder, &[&sum]).unwrap();
    assert!(loaded.registry.has_model("samples.gift"));
    loaded.approvals.save(&folder).unwrap();
    // Any other content, even a good one, is another file.
    let other = with("module.mod", "version 1.0.0", "version 1.0.1");
    put(&folder, "samples.madang", &other);
    assert!(refused(&folder, &[]).contains("허락한 파일이 아닙니다"));
    put(&folder, "samples.madang", &text);
    put(&folder, "samples.mod", SAMPLES);
    assert!(refused(&folder, &[]).contains("함께 있습니다"));
    // The first line decides, not the name.
    fs::remove_file(folder.join(FOLDER).join("samples.madang")).unwrap();
    let sum = put(&folder, "samples.mod", &text);
    assert!(refused(&folder, &[&sum]).contains("samples.madang여야"));
}

#[test]
fn the_page_can_change_the_files_of_a_bundle_and_undo_it() {
    let folder = data_folder("bundle-change");
    let files = || {
        let all = fs::read_dir(folder.join(FOLDER)).unwrap();
        let mut names: Vec<String> = all
            .map(|it| it.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    let change = |change: Change| store::change(&folder, &[("samples".to_string(), change)]);
    put(&folder, "samples.mod", SAMPLES);
    let undo = change(Change::Install {
        text: whole(),
        store: String::new(),
    })
    .unwrap();
    assert_eq!(files(), ["samples.madang"]);
    let loaded = start(&folder, &[]).unwrap();
    assert!(loaded.registry.has_model("samples.gift"));
    undo.restore(&mkernel::Home::new(&folder, None)).unwrap();
    assert_eq!(
        (files(), approvals(&folder)),
        (vec!["samples.mod".to_string()], String::new())
    );
    change(Change::Install {
        text: whole(),
        store: String::new(),
    })
    .unwrap();
    change(Change::Stop).unwrap();
    assert_eq!(start(&folder, &[]).unwrap().files[0].state, "off");
    let undo = change(Change::Remove).unwrap();
    assert_eq!(files(), Vec::<String>::new());
    undo.restore(&mkernel::Home::new(&folder, None)).unwrap();
    assert_eq!(files(), ["samples.madang"]);
    assert!(start(&folder, &[]).is_ok());
}

fn source(name: &str) -> PathBuf {
    let folder = PathBuf::from(format!("{}/pack-{name}", env!("CARGO_TARGET_TMPDIR")));
    let _ = fs::remove_dir_all(&folder);
    for piece in pieces() {
        let path = folder.join(&piece.path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, piece.text).unwrap();
    }
    folder
}

fn packed(folder: &Path, others: &[&Path]) -> Res<Packed> {
    let names = standard::names_of(standard::MODULES)?;
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let others: Vec<String> = others.iter().map(|it| it.display().to_string()).collect();
    pack(&base, folder, &others, &folder.join("out.madang"))
}

#[test]
fn a_folder_becomes_the_same_bundle_each_time() {
    let folder = source("same");
    fs::write(folder.join("README.md"), "읽어 보기").unwrap();
    fs::write(folder.join("rules/old.mod"), "").unwrap();
    fs::create_dir_all(folder.join("tests/a/b")).unwrap();
    fs::create_dir_all(folder.join(".git")).unwrap();
    let done = packed(&folder, &[]).unwrap();
    assert_eq!(done.sha256, SUM);
    assert_eq!(done.files.len(), 5);
    assert_eq!(done.left, ["README.md", "rules/old.mod", "tests/a/b/"]);
    assert!(done.permissions.iter().any(|it| it.contains("stock.user")));
    let text = fs::read_to_string(folder.join("out.madang")).unwrap();
    assert_eq!((text.len(), &text), (done.size, &whole()));
    assert_eq!(packed(&folder, &[]).unwrap().sha256, SUM);
}

#[test]
fn a_link_in_the_folder_does_not_lead_the_bundle_away() {
    let folder = source("led");
    let other = folder.join("README.md");
    for name in ["out.madang", "out.madang.new"] {
        fs::write(&other, "mine").unwrap();
        symlink(&other, folder.join(name)).unwrap();
        assert_eq!(packed(&folder, &[]).unwrap().sha256, SUM);
        assert_eq!(fs::read_to_string(&other).unwrap(), "mine", "{name}");
        let about = fs::symlink_metadata(folder.join("out.madang")).unwrap();
        assert!(about.is_file());
        assert!(fs::symlink_metadata(folder.join("out.madang.new")).is_err());
    }
}

#[test]
fn a_folder_that_could_not_start_becomes_nothing() {
    let refusal = |folder: &Path, others: &[&Path]| {
        let Err(error) = packed(folder, others) else {
            panic!("{}", folder.display());
        };
        assert!(!folder.join("out.madang").exists());
        error.user_message()
    };
    let folder = source("bad");
    let rules = folder.join(PARTS[2]);
    let good = fs::read_to_string(&rules).unwrap();
    fs::write(&rules, good.replace("this.state = ", "this.stat = ")).unwrap();
    let all = refusal(&folder, &[]);
    assert!(all.contains("rules/gift.mod → button send"), "{all}");
    fs::write(&rules, good.replace('\n', "\r\n")).unwrap();
    assert!(refusal(&folder, &[]).contains("LF"));
    fs::write(&rules, [0xff, 0xfe]).unwrap();
    assert!(refusal(&folder, &[]).contains("UTF-8"));
    fs::remove_file(&rules).unwrap();
    assert!(refusal(&folder, &[]).contains(PARTS[2]));
    // A link to a file, and one to a folder on the way.
    let away = source("away");
    symlink(away.join(PARTS[2]), &rules).unwrap();
    assert!(refusal(&folder, &[]).contains("링크"));
    fs::remove_file(&rules).unwrap();
    fs::remove_dir(folder.join("rules")).unwrap();
    symlink(away.join("rules"), folder.join("rules")).unwrap();
    assert!(refusal(&folder, &[]).contains("링크"));

    // One that builds on another module.
    let folder = source("needs");
    let head = fs::read_to_string(folder.join("module.mod")).unwrap();
    let head = head.replace("needs app_stock,", "needs madang/visits 1.2, app_stock,");
    fs::write(folder.join("module.mod"), head).unwrap();
    assert!(refusal(&folder, &[]).contains("madang/visits"));
    let visits = away.join("visits.mod");
    fs::write(&visits, include_str!("visits.mod")).unwrap();
    assert!(packed(&folder, &[&visits]).is_ok());
    let base = Base {
        modules: standard::MODULES,
        names: &[],
    };
    assert!(pack(&base, &folder, &[], &folder.join("module.mod")).is_err());
}
