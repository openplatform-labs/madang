//! A new version on the page of the modules: what it says before anybody allows it, and what is there after it, after a start
//! that fails and after one that was cut off.
use crate::bundle::pieces;
use crate::common::{GIFT, SAMPLES};
use crate::manage::{Place, refusal};
use mbase::{Date, Res};
use mkernel::{Ctx, Domain, Vals, field, vals};
use mpackage::bundle::write;
use mpackage::declare::Base;
use mpackage::manage::{self, MODEL};
use mpackage::store::{APPROVALS, FOLDER};
use mprogram::standard;
use mui::testing::{Browser, user};
use std::fs;
use std::path::Path;

const TOTAL: &str = "= sum(each l in line_ids: l.quantity)";
const TWICE: &str = "= sum(each l in line_ids: l.quantity) * 2";
const CANCELLED: &str = "    cancelled \"취소\"\n";
const USER: &str =
    "  allow samples.user read, create, write, delete where company_id in my_companies\n";
const GUARD: &str = "\nguard on samples.gift when done_date\n  require this.done_date == empty else \"날을 비우십시오.\"\n";

/// Needs the first version of the samples.
const EXTRA: &str = "module extra \"덧붙임\"
  maker madang
  version 1.0.0
  language 1
  platform 1
  summary \"견본에 적습니다.\"
  needs madang/samples 1.0, app_base
  extends samples.gift

group extra.user \"덧붙임 담당\" includes base.user

extend samples.gift
  field extra_note text \"덧붙인 말\" readonly
";

fn extra(version: &str, samples: &str) -> String {
    let about = SAMPLES.split("\nabout\n").nth(1).unwrap();
    let text = EXTRA
        .replace("version 1.0.0", &format!("version {version}"))
        .replace("samples 1.0", &format!("samples {samples}"));
    format!("{text}\nabout\n{about}")
}

fn version(number: &str, changes: &[(&str, &str)]) -> String {
    let mut text = SAMPLES.replace("version 1.0.0", &format!("version {number}"));
    for (old, new) in changes {
        assert!(text.contains(old), "{old}");
        text = text.replacen(old, new, 1);
    }
    text
}

fn with_guard(text: &str) -> String {
    text.replacen("\nabout\n", &format!("{GUARD}\nabout\n"), 1)
}

impl Place {
    /// As the thread of the program does it.
    fn try_all(&self) {
        assert!(manage::wants_trial(self.app()).unwrap());
        let names = standard::names_of(standard::MODULES).unwrap();
        let base = Base {
            modules: standard::MODULES,
            names: &names,
        };
        manage::try_new_versions(self.app(), &base, &self.folder).unwrap();
        assert!(!manage::wants_trial(self.app()).unwrap());
        assert!(!self.folder.join("modules.trial").exists());
    }

    /// Uploads it, and says what the try has given.
    fn offer(&self, text: &str) -> (i64, String) {
        let id = self.upload(text).unwrap();
        assert_eq!(self.told(id, "state"), "update");
        assert_eq!(self.told(id, "test"), "asked");
        self.try_all();
        (id, self.told(id, "test"))
    }

    fn said(&self, id: i64) -> String {
        self.see(|tx| {
            let lines = tx.history(MODEL, id)?.into_iter().map(|it| it.body);
            Ok(lines.collect::<Vec<String>>().join("\n"))
        })
    }

    fn files(&self) -> Vec<(String, Vec<u8>)> {
        contents(&self.folder)
    }

    fn gifts(&self) -> usize {
        self.see(|tx| tx.count(GIFT, Domain::All))
    }
}

/// All that a start reads, with the ledger as one text of its records.
fn contents(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = vec![(
        APPROVALS.to_string(),
        fs::read(folder.join(APPROVALS)).unwrap(),
    )];
    for entry in fs::read_dir(folder.join(FOLDER)).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        found.push((name, fs::read(&path).unwrap()));
    }
    found.sort();
    found
}

fn has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "{part} is not in:\n{text}");
    }
}

#[test]
fn a_new_version_says_what_changes_and_takes_the_place_of_the_old_one() {
    let (mut place, id) = Place::with_samples("exchange");
    user(place.app(), "clerk", &["samples.user"]).unwrap();
    user(place.app(), "manager", &["samples.manager"]).unwrap();
    let gift = place.gift();
    let text = version(
        "1.1.0",
        &[
            (TOTAL, TWICE),
            (
                "  field done_date date",
                "  field note text \"메모\" default \"없음\"\n  field done_date date",
            ),
            (
                USER,
                "  allow samples.user read, create, write, delete where state == \"draft\"\n  allow stock.manager write\n",
            ),
            ("  only write, delete where state == \"draft\"\n", ""),
            (
                "opens account.account",
                "opens account.account, stock.location",
            ),
            ("    done \"보냄\"", "    done \"보냈음\""),
            ("name: \"견본 받는 곳\"", "name: \"견본 자리\""),
            (
                "require count(this.line_ids) > 0 else",
                "require count(this.line_ids) > 1 else",
            ),
            (
                "    require this.account_id != empty else \"판촉비 계정을 정한 뒤 보내십시오.\"\n",
                "",
            ),
        ],
    );
    let text = text.replace(
        "  opens account.account, stock.location\n",
        "  opens account.account\n  reads res.partner: name\n",
    );
    let (new, test) = place.offer(&text);
    assert_eq!(test, "passed", "{}", place.told(new, "trouble"));
    let told = |name: &str| place.told(new, name);
    has(
        &told("gains"),
        &[
            "res.partner을(를) 읽음: name",
            "stock.manager: samples.gift 고치기",
            "명이 얻음",
            "없어진 제한: samples.gift 고치기 (where state == \"draft\")",
        ],
    );
    has(
        &told("terms"),
        &[
            "samples.user: samples.gift 읽기",
            "전: where company_id in my_companies",
            "후: where state == \"draft\"",
        ],
    );
    has(
        &told("rules"),
        &[
            "바뀜: 버튼 samples.gift 'send'",
            "전:     require this.account_id != empty",
            "후:     require count(this.line_ids) > 1",
        ],
    );
    has(
        &told("effects"),
        &["'보냄'의 이름이 '보냈음'", "samples.gift '메모'"],
    );
    has(&told("by_hand"), &["samples.outside", "그대로 둡니다"]);
    assert_eq!(told("was"), "1.0.0");
    // Until it is allowed and started, the old one works.
    assert_eq!(fs::read_to_string(place.file()).unwrap(), SAMPLES);
    assert_eq!(place.told(id, "version"), "1.0.0");
    place.press(new, "exchange").unwrap();
    assert_eq!(place.told(new, "wish"), "exchange");
    place.again();
    assert_eq!(fs::read_to_string(place.file()).unwrap(), text);
    assert_eq!(place.told(id, "state"), "on");
    assert_eq!(place.told(id, "version"), "1.1.0");
    assert_eq!(place.told(id, "trouble"), "");
    assert_eq!(place.told(new, "state"), "gone");
    has(&place.said(id), &["1.0.0 → 1.1.0", "바뀐 조건"]);
    assert_eq!(place.told_of(GIFT, gift, "note"), "없음");
    assert!(!place.folder.join("modules.changing").exists());
    // Nothing is left to do.
    place.again();
    assert_eq!(place.told(id, "version"), "1.1.0");
}

#[test]
fn nothing_that_is_other_goes_unsaid() {
    let (place, _) = Place::with_samples("unsaid");
    let (new, test) = place.offer(&version(
        "1.1.0",
        &[
            ("\"번호\" readonly no_copy", "\"번호\" no_copy"),
            ("no_copy tracked default", "no_copy default"),
            (
                "\"받는 곳\" required on_delete refuse",
                "\"받는 곳\" on_delete with",
            ),
            (TOTAL, TWICE),
            ("  order \"id desc\"", "  order \"id\""),
        ],
    ));
    assert_eq!(test, "passed", "{}", place.told(new, "trouble"));
    has(
        &place.told(new, "gains"),
        &[
            "없어진 제한: samples.gift의 'name': 사람이 직접 적지 못함",
            "'state': 고친 것이 이력에 남음",
            "'partner_id': 비워 두지 못함",
            "'partner_id': 쓰는 동안 가리키는 문서를 지우지 못함",
            "'partner_id': 가리키는 문서를 지워도 이 문서는 지워지지 않음",
        ],
    );
    has(
        &place.told(new, "rules"),
        &[
            "바뀜: 필드 samples.gift.total_quantity\n  전: field total_quantity",
            "바뀜: 모델 samples.gift\n  전: order id desc\n  후: order id",
        ],
    );
    // The same lines in another order.
    let send = [
        "    require count(this.line_ids) > 0 else \"보낼 품목을 적으십시오.\"\n",
        "    require this.account_id != empty else \"판촉비 계정을 정한 뒤 보내십시오.\"\n",
    ];
    let turned = format!("{}{}", send[1], send[0]);
    let (new, _) = place.offer(&version("1.2.0", &[(&send.concat(), &turned)]));
    has(
        &place.told(new, "rules"),
        &[
            "바뀜: 버튼 samples.gift 'send'\n  전: button send",
            "\n  후: button send",
        ],
    );
}

#[test]
fn what_the_records_refuse_is_seen_before_anybody_stops() {
    let (place, id) = Place::with_samples("refuse");
    let gift = place.gift();
    place.see(|tx| tx.write(GIFT, &[gift], vals! { "state" => "cancelled" }));
    let before = place.files();
    let (new, test) = place.offer(&version(
        "1.1.0",
        &[(CANCELLED, ""), ("  track state except cancelled\n", "")],
    ));
    assert_eq!(test, "refused");
    has(
        &place.told(new, "trouble"),
        &["없어진 선택지 'cancelled'", "1건"],
    );
    assert!(place.press(new, "exchange").is_err());
    assert_eq!(place.told(new, "wish"), "");
    assert_eq!(place.files(), before);
    assert_eq!(place.told(id, "state"), "on");
    // Another file takes its place.
    let (next, test) = place.offer(&version("1.2.0", &[(TOTAL, TWICE)]));
    assert_eq!(test, "passed");
    assert_eq!(place.told(new, "state"), "gone");
    assert!(refusal(place.press(id, "remove")).contains("새 버전을 올려 두었습니다"));
    place.press(next, "drop").unwrap();
    assert_eq!(place.told(next, "state"), "gone");
}

#[test]
fn only_a_higher_version_of_the_same_maker_is_a_new_one() {
    let (place, _) = Place::with_samples("which");
    for (text, why) in [
        (SAMPLES.to_string(), "이미 쓰는 파일"),
        (
            version("1.0.0", &[(TOTAL, TWICE)]),
            "버전은 1.0.0(으)로 같은데",
        ),
        (version("0.9.12", &[]), "낮은 0.9.12"),
        (
            version("1.1.0", &[("maker madang", "maker other")]),
            "제작자가 다릅니다",
        ),
    ] {
        has(&refusal(place.upload(&text)), &[why]);
    }
    // Numbers, not letters.
    let (place, id) = {
        let mut place = Place::new("numbers");
        let id = place.upload(&version("1.9.0", &[])).unwrap();
        place.press(id, "install").unwrap();
        place.again();
        (place, id)
    };
    let (new, test) = place.offer(&version("1.10.0", &[]));
    assert_eq!(test, "passed");
    has(&place.told(new, "gains"), &["늘어난 권한이 없습니다"]);
    assert_eq!(place.told(id, "version"), "1.9.0");
}

#[test]
fn a_single_file_becomes_a_bundle_and_what_rests_goes_on_resting() {
    let (mut place, id) = Place::with_samples("to-bundle");
    let gift = place.gift();
    place.press(id, "stop").unwrap();
    place.again();
    let mut parts = pieces();
    for piece in &mut parts {
        piece.text = piece.text.replace("version 1.0.0", "version 1.0.1");
    }
    let text = write(parts).unwrap();
    let (new, test) = place.offer(&text);
    assert_eq!(test, "passed", "{}", place.told(new, "trouble"));
    // The same module in other files is no other module.
    for name in ["terms", "losses", "rules", "by_hand"] {
        assert_eq!(place.told(new, name), "없습니다.", "{name}");
    }
    place.press(new, "exchange").unwrap();
    place.again();
    assert_eq!(place.told(id, "state"), "off");
    assert_eq!(place.told(id, "version"), "1.0.1");
    assert!(!place.file().exists());
    let file = place.folder.join(FOLDER).join("samples.madang");
    assert_eq!(fs::read_to_string(file).unwrap(), text);
    assert_eq!(place.told_of(GIFT, gift, "state"), "draft");
    place.press(id, "start").unwrap();
    place.again();
    assert_eq!(place.told(id, "state"), "on");
}

#[test]
fn modules_that_need_each_other_change_together_or_not_at_all() {
    let (mut place, samples) = Place::with_samples("together");
    let other = place.upload(&extra("1.0.0", "1.0")).unwrap();
    place.press(other, "install").unwrap();
    place.again();
    place.gift();
    let before = place.files();
    // Another first number breaks what the other one needs.
    let (first, test) = place.offer(&version("2.0.0", &[(TOTAL, TWICE)]));
    assert_eq!(test, "refused");
    has(&place.told(first, "trouble"), &["samples 1.0이(가) 필요"]);
    let (second, test) = place.offer(&extra("1.1.0", "2.0"));
    assert_eq!(test, "passed", "{}", place.told(second, "trouble"));
    assert_eq!(place.told(first, "test"), "passed");
    // With one that can't be, the other can't either.
    let (bad, test) = place.offer(&extra("1.2.0", "3.0"));
    assert_eq!(test, "refused");
    assert_eq!(place.told(first, "test"), "refused");
    assert!(place.press(first, "exchange").is_err());
    assert_eq!(place.files(), before);
    let (second, _) = {
        place.press(bad, "drop").unwrap();
        place.offer(&extra("1.1.0", "2.0"))
    };
    place.press(first, "exchange").unwrap();
    assert_eq!(place.told(second, "wish"), "exchange");
    // Nor does one of them go back alone.
    place.press(second, "keep").unwrap();
    assert_eq!(place.told(first, "wish"), "");
    place.press(second, "exchange").unwrap();
    place.again();
    assert_eq!(place.told(samples, "version"), "2.0.0");
    assert_eq!(place.told(other, "version"), "1.1.0");
}

#[test]
fn more_than_was_seen_takes_all_back_and_keeps_the_work() {
    let (mut place, id) = Place::with_samples("since");
    fn line(place: &Place) {
        let gift = place.gift();
        place.see(|tx| {
            let goods = vals! { "name" => "견본품", "is_stocked" => true };
            let goods = tx.create("product.product", goods)?;
            let line = vals! { "gift_id" => gift, "product_id" => goods, "quantity" => 2 };
            tx.create("samples.gift_line", line)
        });
    }
    line(&place);
    let (new, _) = place.offer(&version("1.1.0", &[(TOTAL, TWICE)]));
    has(&place.told(new, "effects"), &["1건을 다시 셈했습니다. #"]);
    place.press(new, "exchange").unwrap();
    line(&place);
    let undo = manage::settle(place.app(), &place.folder).unwrap().unwrap();
    let error = place.start(None).unwrap_err().user_message();
    has(&error, &["1건에서 2건으로", "다시 확인"]);
    place.go_back(&undo, &error);
    assert_eq!(place.told(id, "version"), "1.0.0");
    assert_eq!(place.gifts(), 2);
    assert_eq!(fs::read_to_string(place.file()).unwrap(), SAMPLES);
    assert_eq!(place.told(new, "wish"), "");
    has(&place.told(new, "trouble"), &["1건에서 2건으로"]);
    // It needs another look, and then it goes.
    assert!(place.press(new, "exchange").is_err());
    place.press(new, "test").unwrap();
    place.try_all();
    place.press(new, "exchange").unwrap();
    place.again();
    assert_eq!(place.told(id, "version"), "1.1.0");
    assert_eq!(place.gifts(), 2);
}

#[test]
fn a_program_that_is_cut_off_in_between_starts_with_the_old_one() {
    // How much of the change was done.
    for step in 0..5 {
        let (mut place, id) = Place::with_samples(&format!("cut-{step}"));
        place.gift();
        let (new, _) = place.offer(&version("1.1.0", &[(TOTAL, TWICE)]));
        place.press(new, "exchange").unwrap();
        let before = place.files();
        let old = |name: &str| {
            let mut files = before.iter();
            files.find(|(it, _)| it == name).unwrap().1.clone()
        };
        let undo = manage::settle(place.app(), &place.folder).unwrap();
        assert!(undo.is_some());
        assert!(place.folder.join("modules.changing").exists());
        match step {
            // Nothing but the mark.
            0 => {
                fs::write(place.file(), old("samples.mod")).unwrap();
                fs::write(place.folder.join(APPROVALS), old(APPROVALS)).unwrap();
            }
            // The file, but not its permission.
            1 => fs::write(place.folder.join(APPROVALS), old(APPROVALS)).unwrap(),
            2 => {}
            // The new ledger is there, and nobody has worked with it.
            3 => place.start(None).unwrap(),
            // It was cut off once more while it went back.
            _ => {
                place.start(None).unwrap();
                place.close();
                fs::write(place.file(), old("samples.mod")).unwrap();
                if !place.home.is_in_postgres() {
                    fs::remove_file(place.folder.join("wal")).unwrap();
                }
            }
        }
        place.close();
        assert!(manage::recover(&place.home).unwrap());
        assert_eq!(place.files(), before, "{step}");
        assert!(!manage::recover(&place.home).unwrap());
        place.start(Some("꺼졌습니다")).unwrap();
        assert_eq!(place.told(id, "version"), "1.0.0");
        assert_eq!(place.gifts(), 1);
        assert_eq!(place.told(new, "wish"), "");
        assert_eq!(place.told(new, "trouble"), "꺼졌습니다");
    }
}

#[test]
fn nobody_takes_back_what_another_program_is_doing() {
    let (place, _) = Place::with_samples("busy");
    fs::write(place.folder.join("modules.changing"), "20260101").unwrap();
    let error = manage::recover(&place.home).unwrap_err().to_string();
    has(&error, &["다른 프로세스"]);
}

#[test]
fn what_was_seen_counts_only_for_the_same_modules() {
    let (mut place, id) = Place::with_samples("plan");
    let (new, _) = place.offer(&version("1.1.0", &[(TOTAL, TWICE)]));
    let other = place.upload(&extra("1.0.0", "1.0")).unwrap();
    place.press(other, "install").unwrap();
    // It is tried again with the other one.
    place.press(new, "exchange").unwrap();
    assert_eq!(place.told(new, "wish"), "");
    place.try_all();
    place.press(new, "exchange").unwrap();
    // And what changes after that takes the permission away with the start.
    place.press(other, "keep").unwrap();
    place.again();
    assert_eq!(place.told(id, "version"), "1.0.0");
    has(&place.told(new, "trouble"), &["구성이 바뀌었습니다"]);
    assert_eq!(place.told(new, "allowed_by"), "");
}

#[test]
fn what_was_wrong_before_is_not_the_fault_of_the_new_version() {
    let mut place = Place::new("guards");
    let id = place.upload(SAMPLES).unwrap();
    place.press(id, "install").unwrap();
    place.again();
    let gift = place.gift();
    let date = || vals! { "done_date" => Date::EPOCH };
    place.see(|tx| tx.write(GIFT, &[gift], date()));
    let guarded = with_guard(&version("1.1.0", &[]));
    let (new, _) = place.offer(&guarded);
    has(&place.told(new, "effects"), &["있던 1건이 지키기에"]);
    has(
        &place.told(new, "rules"),
        &[
            "새로 생김: 지키기 samples.gift",
            "후:   require this.done_date",
        ],
    );
    place.press(new, "exchange").unwrap();
    place.again();
    // The same guard in the next version.
    let (next, _) = place.offer(&with_guard(&version("1.2.0", &[(TOTAL, TWICE)])));
    assert_eq!(place.told(next, "effects"), "없습니다.");
    // And without it.
    let (next, _) = place.offer(&version("1.3.0", &[]));
    has(
        &place.told(next, "rules"),
        &[
            "없어짐: 지키기 samples.gift",
            "전:   require this.done_date",
        ],
    );
}

#[test]
fn the_page_leads_from_the_file_to_the_new_start() -> Res<()> {
    let (mut place, id) = Place::with_samples("new-page");
    place.gift();
    {
        let app = place.app().admin();
        let mut root = Browser::of(&app, place.root())?;
        root.visit(&format!("form/{MODEL}/new"))?;
        let text = version("1.1.0", &[(TOTAL, TWICE)]);
        root.put("main", "/draft/text", mbase::Json::from(text.as_str()));
        root.press("main", "save", "action", &[])?;
        assert!(root.component("main", "run_look").is_some());
        assert!(root.component("main", "run_exchange").is_none());
        place.try_all();
        root.press("main", "run_look", "action", &[])?;
        assert!(root.component("main", "run_exchange").is_some());
        root.press("main", "run_exchange", "action", &[])?;
        root.press("main", "run_restart", "action", &[])?;
        assert!(manage::wants_restart(&app)?);
    }
    place.again();
    assert_eq!(place.told(id, "version"), "1.1.0");
    // Nobody else can ask for it or see it.
    let clerk = user(place.app(), "clerk", &["base.user"])?;
    let asked = place.app().run(&Ctx::user(clerk), |tx| {
        let any = tx.sudo(|tx| {
            tx.find(
                MODEL,
                field("state").eq("gone").and(field("active").eq(false)),
            )
        })?;
        tx.run_action(MODEL, "exchange", &[any.unwrap_or(id)], &Vals::new())
    });
    assert!(asked.is_err());
    Ok(())
}
