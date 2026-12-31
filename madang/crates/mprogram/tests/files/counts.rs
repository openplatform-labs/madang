//! A module that comes as a file and counts what its people have finished for a piece of a project's work.

use crate::common::{faults, load};
use app_job::{element, job, progress};
use mbase::Res;
use mkernel::*;
use mpackage::compare::compare;
use mpackage::declare::{self, Base};
use mpackage::store::permissions;
use mprogram::standard;
use mui::App;
use mui::testing::open_with;

const CHORES: &str = r#"module chores "잔일"
  maker sample
  version 1.0.0
  language 1
  platform 1
  summary "잔일을 셉니다."
  needs app_job
  reads job.element: label, is_leaf
  extends job.element

group chores.user "잔일" includes base.user

model chores.chore "잔일"
  field name text "이름" required
  field state choice "상태" default "open"
    open "남음"
    done "끝남"
    dropped "그만둠"
  field until date "언제까지"
  field element_id link job.element "수주 작업" on_delete refuse
  allow chores.user read, create, write, delete

extend job.element
  field chores_chore_ids lines chores.chore.element_id "잔일" readonly

counts chores_chore_ids of job.element
  done where state == "done"
  out where state == "dropped"

about
  {"version":"1.0","createSurface":{"surfaceId":"about","catalogId":"urn:madang:catalog:1","components":[
    {"id":"root","component":"Column","children":["intro"]},
    {"id":"intro","component":"Text","text":"잔일을 셉니다."}
  ]}}
"#;
const CHORE: &str = "chores.chore";
const COUNTS: &str = "counts chores_chore_ids of job.element\n  done where state == \"done\"\n  out where state == \"dropped\"\n";

/// The module with something more.
fn with(more: &str) -> String {
    CHORES.replace("\nabout\n", &format!("\n{more}\nabout\n"))
}

struct Yard {
    app: App,
    element: i64,
    chores: Vec<i64>,
}

fn yard(registry: Registry, views: mui::Channels, many: usize) -> Yard {
    let app = open_with(registry, views, None).unwrap();
    let (element, chores) = app
        .run(&Ctx::system(), |tx| {
            let chief = tx.find("res.users", field("login").eq("admin"))?;
            let own = tx.create(job::MODEL, vals! { "name" => "설비", "user_id" => chief })?;
            let vals = vals! { "name" => "설계", "job_id" => own, "way" => progress::TASKS };
            let element = tx.create(element::MODEL, vals)?;
            let mut chores = Vec::new();
            for at in 0..many {
                let vals = vals! { "name" => format!("{at}"), "element_id" => element };
                chores.push(tx.create(CHORE, vals)?);
            }
            Ok((element, chores))
        })
        .unwrap();
    Yard {
        app,
        element,
        chores,
    }
}

impl Yard {
    fn set(&self, chores: &[i64], state: &str) {
        self.app
            .run(&Ctx::system(), |tx| {
                tx.write(CHORE, chores, vals! { "state" => state })
            })
            .unwrap();
    }

    fn seen(&self) -> (i64, i64, String) {
        let read = |tx: &mut Tx| -> Res<(i64, i64, String)> {
            Ok((
                tx.int(element::MODEL, self.element, "chores_chore_ids_done")?,
                tx.int(element::MODEL, self.element, "chores_chore_ids_all")?,
                tx.dec(element::MODEL, self.element, "percent")?.to_string(),
            ))
        };
        self.app.run(&Ctx::system(), read).unwrap()
    }
}

/// More of them than a list of the language can have.
#[test]
fn a_file_counts_many() {
    let (registry, views) = load(&[CHORES]).unwrap();
    let yard = yard(registry, views, 80);
    assert_eq!(yard.seen(), (0, 80, "0".to_string()));
    yard.set(&yard.chores[..40], "done");
    assert_eq!(yard.seen(), (40, 80, "50".to_string()));
    yard.set(&yard.chores[60..], "dropped");
    assert_eq!(yard.seen(), (40, 60, "66.66".to_string()));
    yard.set(&yard.chores[..60], "done");
    assert_eq!(yard.seen(), (60, 60, "100".to_string()));
}

/// Its tasks stay, so what they come to does too.
#[test]
fn a_module_that_rests_still_counts() {
    let names = standard::names_of(standard::MODULES).unwrap();
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let mut packages = declare::read_all(&[CHORES.to_string()]).unwrap();
    packages[0].is_off = true;
    let (registry, views) = declare::declare(&base, &packages).unwrap();
    let yard = yard(registry, views, 4);
    yard.set(&yard.chores[..1], "done");
    assert_eq!(yard.seen(), (1, 4, "25".to_string()));
}

#[test]
fn what_can_not_be_counted_does_not_start() {
    assert_eq!(faults(&[CHORES]), "");
    for (old, new, wanted) in [
        ("  done where state == \"done\"\n", "", "done where로"),
        ("  out where state", "  done where state", "두 번"),
        ("  out where state", "  rest where state", "rest"),
        (
            "done where state == \"done\"",
            "done where state == \"over\"",
            "state",
        ),
        (
            "done where state == \"done\"",
            "done where nothing == \"done\"",
            "nothing",
        ),
        // Nobody would notice when these change.
        (
            "done where state == \"done\"",
            "done where until < today",
            "자신의 필드와 적어 둔 값만",
        ),
        (
            "done where state == \"done\"",
            "done where element_id.is_leaf",
            "자신의 필드와 적어 둔 값만",
        ),
        (
            "counts chores_chore_ids of",
            "counts chores_other_ids of",
            "lines가 아닙니다",
        ),
        (
            "of job.element\n  done",
            "of res.partner\n  done",
            "extend res.partner",
        ),
        ("  extends job.element\n", "", "extends"),
    ] {
        assert_eq!(CHORES.matches(old).count(), 1, "{old}");
        let all = faults(&[&CHORES.replace(old, new)]);
        assert!(!all.is_empty() && all.contains(wanted), "{new}: {all}");
    }
    let twice = with(COUNTS);
    assert!(faults(&[&twice]).contains("두 번"));
    // A document for which nobody asks how much is done.
    let elsewhere = CHORES
        .replace("needs app_job", "needs app_base")
        .replace(
            "reads job.element: label, is_leaf",
            "reads res.partner: name",
        )
        .replace("extends job.element", "extends res.partner")
        .replace("extend job.element", "extend res.partner")
        .replace("link job.element", "link res.partner")
        .replace("of job.element", "of res.partner");
    let all = faults(&[&elsewhere]);
    assert!(all.contains("셀 자리가 없는"), "{all}");
    // The numbers are not for a rule to write.
    let forged = with(
        "button forge on chores.chore \"고침\" for chores.user\n  do\n    set this.element_id.chores_chore_ids_done = 9\n",
    );
    assert_ne!(faults(&[&forged]), "");
}

#[test]
fn an_administrator_sees_it_as_a_permission() {
    let read = |text: &str| declare::read_all(&[text.to_string()]).unwrap().remove(0);
    let told = permissions(&read(CHORES)).join("\n");
    assert!(
        told.contains("진척에 넣을 것을 셈: job.element ← chores.chore"),
        "{told}"
    );
    let quiet = CHORES.replace(COUNTS, "");
    let found = compare((&read(&quiet), &quiet), (&read(CHORES), CHORES));
    let gains: Vec<&str> = found.gains.iter().map(|gain| gain.text.as_str()).collect();
    assert!(
        gains
            .join("\n")
            .contains("진척에 넣을 것을 셈: job.element ← chores.chore"),
        "{gains:?}"
    );
    // Which of them count is a rule that somebody may want to look at.
    let other = CHORES.replace(
        "done where state == \"done\"",
        "done where state in (\"done\", \"dropped\")",
    );
    let found = compare((&read(CHORES), CHORES), (&read(&other), &other));
    let rules = found.rules.join("\n");
    assert!(
        rules.contains("바뀜: 셈 job.element 'chores_chore_ids'"),
        "{rules}"
    );
}
