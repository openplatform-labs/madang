//! The line below the head of a document that a module fills: how many belong to it, and the way to them.

use crate::common::{faults, load};
use mbase::Json;
use mkernel::*;
use mui::App;
use mui::testing::{Browser, open_with, user};

const TRIPS: &str = r#"module visits "방문"
  maker sample
  version 1.0.0
  language 1
  platform 1
  summary "출장과 방문을 적습니다."
  needs app_base
  extends res.partner

group visits.user "방문" includes base.user
group visits.head "방문 책임" includes visits.user

model visits.trip "출장"
  field name text "이름" required
  allow visits.user read, create, write

model visits.visit "방문"
  field name text "이름" required
  field trip_id link visits.trip "출장" required on_delete refuse
  field partner_id link res.partner "거래처"
  field owner_id link res.users "담당" required readonly default me on_delete refuse
  field cost integer "경비" only_for visits.head
  allow visits.user read, create, write where owner_id == me
  allow visits.head read

model visits.secret "평가"
  field name text "이름" required
  field trip_id link visits.trip "출장" required on_delete refuse
  allow visits.head read, create

menu crm visits "방문"

list visits.trip "출장" in visits
  columns name

list visits.visit "방문" in visits
  columns name, trip_id
  only where name != "없던 일"

list visits.secret "평가" in visits
  columns name

form visits.trip
  related visits "방문" visits.visit by trip_id
  related dear "비싼 방문" visits.visit by trip_id where cost > 100
  related secrets "평가" visits.secret by trip_id
  section main "출장": name

form visits.visit
  section main "방문": name, trip_id, partner_id

form visits.secret
  section main "평가": name, trip_id

extend form res.partner
  related visits "방문" visits.visit by partner_id

about
  {"version":"1.0","createSurface":{"surfaceId":"about","catalogId":"urn:madang:catalog:1","components":[
    {"id":"root","component":"Column","children":["intro"]},
    {"id":"intro","component":"Text","text":"출장과 방문을 적습니다."}
  ]}}
"#;
const LINE: &str = "  related visits \"방문\" visits.visit by trip_id\n";
const VISIT: &str = "visits.visit";

struct Office {
    app: App,
    kim: i64,
    lee: i64,
    head: i64,
    trip: i64,
    partner: i64,
}

fn office() -> Office {
    let (registry, views) = load(&[TRIPS]).unwrap();
    let app = open_with(registry, views, None).unwrap();
    let kim = user(&app, "kim", &["visits.user"]).unwrap();
    let lee = user(&app, "lee", &["visits.user"]).unwrap();
    let head = user(&app, "head", &["visits.head"]).unwrap();
    let (trip, partner) = app
        .run(&Ctx::system(), |tx| {
            let trip = tx.create("visits.trip", vals! { "name" => "부산" })?;
            let other = tx.create("visits.trip", vals! { "name" => "대구" })?;
            let partner = tx.create("res.partner", vals! { "name" => "방문 손님" })?;
            for (name, trip, owner, cost) in [
                ("첫 방문", trip, kim, 500),
                ("둘째 방문", trip, kim, 50),
                ("남의 방문", trip, lee, 500),
                ("없던 일", trip, kim, 500),
                ("대구 방문", other, kim, 500),
            ] {
                let vals = vals! {
                    "name" => name, "trip_id" => trip, "owner_id" => owner, "cost" => cost, "partner_id" => partner,
                };
                tx.create(VISIT, vals)?;
            }
            tx.create("visits.secret", vals! { "name" => "낮음", "trip_id" => trip })?;
            Ok((trip, partner))
        })
        .unwrap();
    Office {
        app,
        kim,
        lee,
        head,
        trip,
        partner,
    }
}

/// The line as `visits 2, dear 1`.
fn line(page: &Browser<'_>) -> String {
    let items = page.data("main", "/related");
    let items = items.as_arr().map(<[Json]>::to_vec).unwrap_or_default();
    let told = items.iter().map(|item| {
        let count = item.get("count").map(Json::to_string).unwrap_or_default();
        format!("{} {count}", item.str("id").unwrap())
    });
    told.collect::<Vec<_>>().join(", ")
}

#[test]
fn it_says_where_it_leads() {
    assert_eq!(faults(&[TRIPS]), "");
    for (new, wanted) in [
        (
            "  related visits \"방문\" visits.visit by partner_id\n",
            "visits.trip(으)로 가지 않습니다",
        ),
        (
            "  related visits \"방문\" visits.visit by name\n",
            "visits.trip(으)로 가지 않습니다",
        ),
        (
            "  related visits \"방문\" visits.visit by nothing\n",
            "nothing",
        ),
        (
            "  related visits \"방문\" visits.nothing by trip_id\n",
            "nothing",
        ),
        ("  related visits \"방문\" visits.visit\n", "by"),
        (
            "  related visits \"방문\" visits.visit by trip_id where nothing > 1\n",
            "nothing",
        ),
        ("  related dear \"방문\" visits.visit by trip_id\n", "dear"),
    ] {
        let all = faults(&[&TRIPS.replace(LINE, new)]);
        assert!(!all.is_empty() && all.contains(wanted), "{new}: {all}");
    }
    let all = faults(&[&TRIPS.replace("  extends res.partner\n", "")]);
    assert!(all.contains("extends"), "{all}");
}

/// The number is that of the list behind it, for each user, and what somebody may not know isn't there at all.
#[test]
fn each_user_sees_what_the_list_would_show() {
    let office = office();
    let place = format!("form/visits.trip/{}", office.trip);
    for (who, wanted) in [
        (office.kim, "visits 2"),
        (office.lee, "visits 1"),
        (office.head, "visits 3, dear 2, secrets 1"),
    ] {
        let mut page = Browser::of(&office.app, who).unwrap();
        page.visit(&place).unwrap();
        assert_eq!(line(&page), wanted);
        for item in wanted.split(", ") {
            let (name, count) = item.split_once(' ').unwrap();
            page.visit(&place).unwrap();
            page.press("main", "related", "onOpen", &[("id", name)])
                .unwrap();
            assert!(page.location().starts_with("list/"), "{}", page.location());
            let rows = page.data("main", "/rows");
            assert_eq!(rows.as_arr().unwrap().len().to_string(), count, "{name}");
            let crumbs = page.data("main", "/crumbs").to_string();
            assert!(crumbs.contains(&place), "{crumbs}");
        }
    }
    let mut page = Browser::of(&office.app, office.kim).unwrap();
    page.visit(&format!("form/res.partner/{}", office.partner))
        .unwrap();
    assert_eq!(line(&page), "visits 3");
}

/// By hand, without the button: as if it weren't there.
#[test]
fn what_is_left_out_cannot_be_opened_either() {
    let office = office();
    let mut page = Browser::of(&office.app, office.kim).unwrap();
    page.visit(&format!("form/visits.trip/{}", office.trip))
        .unwrap();
    let mut told = Vec::new();
    for name in ["dear", "secrets", "nothing"] {
        page.press("main", "related", "onOpen", &[("id", name)])
            .unwrap();
        assert!(page.location().starts_with("form/"), "{}", page.location());
        told.push(page.notice());
    }
    assert_eq!(told, ["없는 목록입니다."; 3]);
}
