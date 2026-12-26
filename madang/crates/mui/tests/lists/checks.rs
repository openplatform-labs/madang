//! What a list can't do is said when the program starts, not when somebody opens it.

use crate::demo::*;
use mbase::{Error, Res};
use mkernel::*;
use mui::*;

fn nothing(_: &mut Builder) -> Res<()> {
    Ok(())
}

fn wrong(s: &mut Screens) {
    let list = ListView::new("demo.job", "수리 2")
        .named("demo.wrong")
        .columns(&["name", "part_ids.name"])
        .column(Column::new("part_ids.count").sum())
        .column(Column::new("state").sum())
        .group_by(&["tag_ids", "part_ids.name"])
        .board(
            BoardView::by("partner_id.city")
                .amount("name")
                .badges(&["part_ids.name"])
                .sequence("hours"),
        )
        .chart(ChartView::bar("tag_ids").sum("part_ids.count"));
    s.list(list);
    let of_others = BoardView::by("job_id.stage_id").moves(Moves::Write);
    let parts = ListView::new("demo.part", "부품 2").named("demo.others");
    s.list(parts.columns(&["name"]).board(of_others));
}

#[test]
fn a_list_has_one_value_in_each_place() {
    let extra = Module {
        models: nothing,
        screens: wrong,
        admin: mui::no_screens,
    };
    let Err(Error::Bug(text)) = declare(&[MODULE, extra]) else {
        panic!("nobody has said anything");
    };
    let problems: Vec<&str> = text.lines().skip(1).collect();
    for wanted in [
        "demo.wrong: part_ids.name은(는) 여러 건을",
        "demo.wrong: part_ids.count은(는) 여러 건을",
        "demo.wrong: state은(는) 더할 수",
        "demo.wrong: tag_ids에는 값이 여럿이라",
        "demo.wrong: name은(는) 숫자가",
        "demo.wrong: hours은(는) 순서를",
        "demo.wrong: 보드의 열은",
        "demo.others: job_id.stage_id은(는) 다른 레코드의",
    ] {
        assert!(
            problems.iter().any(|line| line.contains(wanted)),
            "nobody misses {wanted}: {problems:#?}"
        );
    }
}
