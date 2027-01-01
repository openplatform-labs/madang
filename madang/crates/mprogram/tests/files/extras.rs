//! A module that comes as a file and lets each company add something to its documents.

use crate::common::{faults, load};
use mbase::Json;
use mkernel::*;
use mpackage::compare::compare;
use mpackage::declare;
use mpackage::store::{Asks, permissions};
use mui::testing::{Browser, open_with, user};

const VISITS: &str = r#"module visits "방문"
  maker sample
  version 1.0.0
  language 1
  platform 1
  summary "방문을 적습니다."
  needs app_base

group visits.user "방문" includes base.user

model visits.trip "출장"
  field name text "이름" required
  field company_id link res.company "회사" required readonly default my_company
  allow visits.user read, create, write where company_id in my_companies

model visits.visit "방문"
  field name text "이름" required tracked
  field trip_id link visits.trip "출장" required on_delete refuse
  field partner_id link res.partner "거래처"
  allow visits.user read, create, write with trip_id

extras visits.visit in trip_id.company_id

menu crm visits "방문"

list visits.visit "방문" in visits
  columns name, trip_id
  new "새 방문"

form visits.visit
  section main "방문": name, trip_id

about
  {"version":"1.0","createSurface":{"surfaceId":"about","catalogId":"urn:madang:catalog:1","components":[
    {"id":"root","component":"Column","children":["intro"]},
    {"id":"intro","component":"Text","text":"방문을 적습니다."}
  ]}}
"#;
const LINE: &str = "extras visits.visit in trip_id.company_id\n";
const VISIT: &str = "visits.visit";

#[test]
fn only_its_own_documents_with_a_company_take_some() {
    assert_eq!(faults(&[VISITS]), "");
    for (new, wanted) in [
        (
            "extras res.partner in company_id\n",
            "이 모듈의 모델이 아닙니다",
        ),
        ("extras visits.visit in trip_id\n", "회사로 가는 link"),
        ("extras visits.visit in name\n", "회사로 가는 link"),
        (
            "extras visits.visit in partner_id.company_id\n",
            "회사로 가는 link",
        ),
        (
            "extras visits.visit in trip_id.nothing\n",
            "회사로 가는 link",
        ),
        ("extras visits.visit\n", "in"),
        (
            "extras visits.visit in trip_id.company_id\n  name\n",
            "들여 쓴 줄",
        ),
        (
            "extras visits.visit in trip_id.company_id\nextras visits.visit in trip_id.company_id\n",
            "두 번",
        ),
    ] {
        let all = faults(&[&VISITS.replace(LINE, new)]);
        assert!(!all.is_empty() && all.contains(wanted), "{new}: {all}");
    }
}

#[test]
fn an_administrator_sees_it_as_a_permission() {
    let read = |text: &str| declare::read_all(&[text.to_string()]).unwrap().remove(0);
    let wanted = "회사마다 항목을 더할 수 있음: visits.visit";
    let told = permissions(&read(VISITS)).join("\n");
    assert!(told.contains(wanted), "{told}");
    assert_eq!(Asks::of(&read(VISITS)).extras, [VISIT]);
    let without = VISITS.replace(LINE, "");
    let found = compare((&read(&without), &without), (&read(VISITS), VISITS));
    assert!(found.gains.iter().any(|gain| gain.text.contains(wanted)));
}

/// As people do it: the administrator makes one, and it stands on the form, in the list and among its conditions.
#[test]
fn it_is_made_and_used_without_a_restart() {
    let (registry, views) = load(&[VISITS]).unwrap();
    let app = open_with(registry, views, None).unwrap();
    let kim = user(&app, "kim", &["visits.user"]).unwrap();
    let root = user(&app, "boss", &["base.system"]).unwrap();
    let visit = app
        .run(&Ctx::user(kim), |tx| {
            let trip = tx.create("visits.trip", vals! { "name" => "부산" })?;
            tx.create(VISIT, vals! { "name" => "첫 방문", "trip_id" => trip })
        })
        .unwrap();
    let door = app.admin();
    let mut admin = Browser::of(&door, root).unwrap();
    admin.visit("form/ir.extra/new").unwrap();
    admin.put("main", "/draft/name", Json::from("장비 번호"));
    admin.put("main", "/draft/model", Json::from(VISIT));
    admin.press("main", "save", "action", &[]).unwrap();
    assert!(
        admin.location().starts_with("form/ir.extra/"),
        "{} {:?} {:?}",
        admin.location(),
        admin.data("main", "/notice"),
        admin.data("main", "/errors")
    );
    let id = admin.location().rsplit('/').next().unwrap().to_string();
    let key = format!("extra.{id}");

    let mut page = Browser::of(&app, kim).unwrap();
    page.visit(&format!("form/{VISIT}/{visit}")).unwrap();
    page.press("main", "edit", "action", &[]).unwrap();
    page.put("main", &format!("/draft/{key}"), Json::from("A-100"));
    page.press("main", "save", "action", &[]).unwrap();
    let shown = page.data("main", &format!("/shown/{key}"));
    assert_eq!(shown, Json::from("A-100"), "{:?}", page.notice());
    let log = page.data("main", "/log").to_string();
    assert!(log.contains("더한 항목을 바꿨습니다: 장비 번호"), "{log}");
    assert!(!log.contains("A-100"), "{log}");
    for (query, count) in [
        (String::new(), 1),
        ("&q=a-100".to_string(), 1),
        ("&q=B-7".to_string(), 0),
        (format!("&facets={key}:filled"), 1),
        (format!("&facets={key}:empty"), 0),
    ] {
        page.visit(&format!("list/{VISIT}?view=table{query}"))
            .unwrap();
        let rows = page.data("main", "/rows");
        assert_eq!(rows.as_arr().unwrap().len(), count, "{query}");
        if count == 1 {
            assert!(rows.to_string().contains("A-100"), "{rows}");
        }
    }
    // One that is gone meanwhile loses nothing else of the form.
    page.visit(&format!("form/{VISIT}/{visit}")).unwrap();
    page.press("main", "edit", "action", &[]).unwrap();
    admin.press("main", "run_hide", "action", &[]).unwrap();
    page.put("main", "/draft/name", Json::from("다른 이름"));
    page.press("main", "save", "action", &[]).unwrap();
    let told = page.data("main", "/notice").to_string();
    assert!(
        told.contains("고칠 수 없는 항목이라 되돌렸습니다: 더한 항목"),
        "{told}"
    );
    page.press("main", "save", "action", &[]).unwrap();
    let name = app.run(&Ctx::system(), |tx| tx.text(VISIT, visit, "name"));
    assert_eq!(name.unwrap(), "다른 이름");
}
