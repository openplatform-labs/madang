//! A wrong name stops the program before anybody sees a screen.

use crate::shop;
use mbase::{Error, Res};
use mkernel::*;
use mui::*;

fn nothing(_: &mut Builder) -> Res<()> {
    Ok(())
}

/// The problems of these screens above the models of the shop.
fn problems_of(screens: fn(&mut Screens)) -> Vec<String> {
    let extra = Module {
        models: nothing,
        screens,
        admin: mui::no_screens,
    };
    match declare(&[shop::MODULE, extra]) {
        Err(Error::Bug(text)) => text.lines().skip(1).map(|line| line.to_string()).collect(),
        Err(other) => panic!("{other}"),
        Ok(_) => Vec::new(),
    }
}

fn wrong_list(s: &mut Screens) {
    s.list(
        ListView::new("shop.order", "주문 2")
            .named("shop.second")
            .stage("shed")
            .groups(&["shop.boss"])
            .only(field("sate").eq("draft"))
            .columns(&["nmae", "customer.name", "date", "date"])
            .column(Column::new("customer").sum())
            .column(Column::new("state").unit_of("weight"))
            .facet(Facet::new("Big one", "큼", Domain::All))
            .facet_each("customer")
            .group_by(&["date", "state:month"])
            .sort("total down")
            .todo("state:gone")
            .bulk("fly")
            .board(BoardView::by("customer").moves(Moves::action("fly")))
            .chart(ChartView::bar("state").sum("name")),
    );
}

#[test]
fn every_wrong_name_of_a_list_is_reported_at_once() {
    let problems = problems_of(wrong_list);
    for wanted in [
        "shed 단계",
        "shop.boss 그룹",
        "sate",
        "nmae",
        "weight은(는) 열이",
        "customer은(는) 관계가",
        "customer은(는) 더할 수",
        "'Big one'",
        "customer은(는) choice",
        "date: 날짜는",
        "state:month: 날짜는",
        "열 date이(가) 두 번",
        "total down",
        "state:gone",
        "fly 행동",
        "보드의 열은",
        "name은(는) 숫자가",
    ] {
        assert!(
            problems.iter().any(|line| line.contains(wanted)),
            "nobody misses {wanted}: {problems:#?}"
        );
    }
    assert!(
        problems
            .iter()
            .all(|line| line.starts_with("목록 shop.second: "))
    );
}

fn wrong_form(s: &mut Screens) {
    s.change_form("shop.order", |form| {
        form.title("nmae")
            .track("state", &["cancel"])
            .may_skip(&["asleep"])
            .next("fly")
            .locked_when(field("line_ids").any(field("name").is_set()))
            .section(Section::new("main", "주문").fields(&["line_ids"]))
            .edit_first_when(field("line_ids.name").is_set())
            .section(Section::new("main", "또").fields(&["name", "name"]))
            .lines(Lines::new("customer", "품목").columns(&["name"]))
            .lines(
                Lines::new("line_ids", "품목")
                    .sections("name", "name")
                    .sort("place down"),
            )
            .totals(Totals::new().total("합계", "customer"))
            .step(Step::new("lines", "품목", "line_ids"))
            .flow_of("currency_id")
            .after("nowhere")
            .change_section("nothing", |section| section)
    });
    s.change_form("shop.tag", |form| form);
    s.change_queue("nothing", |queue| queue);
    s.form(FormView::new("shop.order"));
}

#[test]
fn every_wrong_name_of_a_form_is_reported_at_once() {
    let problems = problems_of(wrong_form);
    for wanted in [
        "nmae",
        "cancel 선택지",
        "asleep 선택지",
        "fly 행동",
        "any, none",
        "지나는 line_ids.name",
        "line_ids은(는) one2many",
        "부분 main",
        "항목 name이(가) 두 번",
        "customer은(는) 여러 건이",
        "line_ids 표에 열이",
        "section과 note",
        "place down",
        "customer은(는) 숫자가",
        "shop.line의 폼이",
        "res.currency 폼에는",
        "after(\"nowhere\")",
        "nothing 부분이",
        "shop.tag: 바꿀 폼이",
        "nothing: 바꿀 할 일이",
        "shop.order: 폼을 두 번",
    ] {
        assert!(
            problems.iter().any(|line| line.contains(wanted)),
            "nobody misses {wanted}: {problems:#?}"
        );
    }
}

fn lines_of_another_record(s: &mut Screens) {
    s.form(
        FormView::new("shop.line")
            .lines(Lines::new("order_id.tag_ids", "꼬리표").columns(&["name"])),
    );
}

#[test]
fn a_form_shows_only_its_own_lines_as_a_table() {
    let problems = problems_of(lines_of_another_record);
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(problems[0].contains("order_id.tag_ids은(는) 다른 기록의 줄"));
}

fn wrong_rest(s: &mut Screens) {
    s.stage_group("shop", "shop.old", "헌것");
    s.stage_group("shop.old", "shop.older", "더 헌것");
    s.stage_group("shop", "shop.old", "또 헌것");
    s.stage_group("shed", "shed.new", "새것");
    s.tones("shop.order", "state", &[("gone", Tone::Bad)]);
    s.detail("shop.order", "remark");
    s.button("shop.order", "confirm", Button::new().asks("shop.ask"));
    s.dialog(
        DialogView::new("shop.empty", "묻기", "shop.order")
            .param(Param::record("tag", "꼬리표", "shop.tga"))
            .param(Param::text("tag", "꼬리표"))
            .param(Param::table("rows", "줄", vec![Param::text("what", "무엇")]).help("안내"))
            .param(Param::text("where", "어디").only_for("ways", "post"))
            .param(Param::choice("way", "운송", &[("truck", "화물")]))
            .param(Param::text("who", "누구").only_for("way", "post")),
    );
    s.report(ReportView::new("shop.sales", "매출", no_report).param(Param::multiline("a", "글")));
    s.queue(Queue::new("a", "할 일", "shop.gone"));
    s.queue(
        Queue::new("b", "할 일", "shop.order")
            .facets(&["gone"])
            .due("name")
            .action("fly"),
    );
    s.stat(Stat::sum("c", "합계", "shop.order", "customer"));
    s.command(Command::go("d", "어디", "list/shop.gone"));
    s.command(Command::go("e", "어디", "nowhere"));
    s.command(Command::go(
        "f",
        "지난 주문",
        "list/shop.order?facets=late,state:open",
    ));
}

fn no_report(_: &mut Tx, _: &Vals) -> Res<Report> {
    Ok(Report::new(Vec::new()))
}

#[test]
fn every_other_wrong_name_is_reported_too() {
    let problems = problems_of(wrong_rest);
    for wanted in [
        "shop.old: 단계나 묶음을 두 번",
        "묶음 shop.older: 묶음 안에는",
        "묶음 shed.new: shed 단계가",
        "색 shop.order.state: state에 gone",
        "고를 때의 설명 shop.order: ",
        "버튼 shop.order/confirm: shop.ask 대화상자가",
        "대화상자 shop.empty: 입력 tag이(가) 두 번",
        "대화상자 shop.empty: shop.tga",
        "대화상자 shop.empty: run으로",
        "대화상자 shop.empty: 표 입력 rows에는 도움말이",
        "대화상자 shop.empty: 입력 where: ways에는 post 답이",
        "대화상자 shop.empty: 입력 who: way에는 post 답이",
        "보고서 shop.sales: 보고서에는 긴 글",
        "할 일 a: shop.gone 목록이",
        "할 일 b: shop.order에 gone 조건이",
        "할 일 b: name은(는) 날짜가",
        "할 일 b: shop.order에 fly 행동이",
        "지표 c: customer은(는) 숫자가",
        "명령 d: shop.gone 목록이",
        "명령 e: nowhere 화면이",
    ] {
        assert!(
            problems.iter().any(|line| line.contains(wanted)),
            "nobody misses {wanted}: {problems:#?}"
        );
    }
    assert!(!problems.iter().any(|line| line.contains("명령 f")));
}

fn additions(s: &mut Screens) {
    s.change_list("shop.order", |list| {
        list.after("name")
            .columns(&["date", "is_urgent"])
            .after("late")
            .facet(Facet::new("tagged", "꼬리표", field("tag_ids").is_set()))
    });
    s.change_form("shop.order", |form| {
        form.section(Section::new("main", "주문").fields(&["name", "date"]))
            .section(Section::new("last", "끝"))
            .after("main")
            .section(Section::new("more", "더"))
            .change_section("main", |it| it.after("name").fields(&["customer"]))
    });
}

#[test]
fn a_later_module_puts_things_where_it_wants_them() -> Res<()> {
    let extra = Module {
        models: nothing,
        screens: additions,
        admin: mui::no_screens,
    };
    let (_, views) = declare(&[shop::MODULE, extra])?;
    let list = views.office.list("shop.order")?;
    let columns: Vec<&str> = list.columns.iter().map(|it| it.path.as_str()).collect();
    assert_eq!(
        columns,
        ["name", "date", "is_urgent", "customer", "state", "total"]
    );
    let facets: Vec<&str> = list.facets.iter().map(|it| it.id.as_str()).collect();
    assert_eq!(facets, ["state", "urgent", "late", "tagged", "today"]);
    let form = views.office.form("shop.order")?;
    let mut sections = Vec::new();
    for part in &form.parts {
        if let mui::views::Part::Section(section) = part {
            let items: Vec<&str> = section.items.iter().map(|it| it.path.as_str()).collect();
            sections.push((section.id.as_str(), items));
        }
    }
    assert_eq!(
        sections,
        [
            ("main", vec!["name", "customer", "date"]),
            ("more", vec![]),
            ("last", vec![])
        ]
    );
    Ok(())
}
