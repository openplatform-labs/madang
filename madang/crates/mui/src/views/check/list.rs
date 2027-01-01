use super::Checker;
use crate::spot::{Spot, split_period};
use crate::views::list::{
    BoardView, CalendarView, ChartView, Condition, GanttView, ListView, Moves,
};
use mkernel::Kind;

impl<'a> Checker<'a> {
    pub(super) fn list(&mut self, view: &ListView) {
        self.at(format!("목록 {}", view.key));
        for text in view.problems.iter().cloned().chain(view.cursor.unused()) {
            self.problem(&text);
        }
        self.unique_ids("목록", [view.key.as_str()].into_iter());
        self.stage(&view.stage);
        self.groups(&view.groups);
        let model = view.model.as_str();
        if !self.model(model) {
            return;
        }
        self.condition(model, &view.only);
        if view.columns.is_empty() {
            self.problem("열이 없습니다.");
        }
        self.once("열", view.columns.iter().map(|it| it.path.as_str()));
        for unit in view.columns.iter().filter(|it| !it.unit_of.is_empty()) {
            if !view.columns.iter().any(|it| it.path == unit.unit_of) {
                self.problem(&format!("{}은(는) 열이 아닙니다.", unit.unit_of));
            }
        }
        for column in &view.columns {
            if let Some(spot) = self.single(model, &column.path)
                && column.is_summed
                && !spot.field.kind.is_number()
            {
                self.problem(&format!("{}은(는) 더할 수 없습니다.", column.path));
            }
            if let Some(condition) = &column.due {
                self.date_if_set(model, &column.path);
                self.condition(model, condition);
            }
        }
        self.facets(view);
        for path in &view.group_by {
            self.grouping(model, path);
        }
        self.order(model, &view.sort);
        if !view.opens.is_empty()
            && let Some(spot) = self.single(model, &view.opens)
            && !matches!(spot.field.kind, Kind::One { .. })
        {
            self.problem(&format!("{}은(는) many2one 필드가 아닙니다.", view.opens));
        }
        for (_, condition) in &view.marks {
            self.condition(model, condition);
        }
        for action in &view.bulk {
            self.action(model, action);
        }
        for (name, _) in view.defaults.iter() {
            self.field(model, name);
        }
        if let Some(board) = &view.board {
            self.board(model, board);
        }
        if let Some(chart) = &view.chart {
            self.chart(model, chart);
        }
        if let Some(gantt) = &view.gantt {
            self.gantt(model, gantt);
        }
        if let Some(calendar) = &view.calendar {
            self.calendar(model, calendar);
        }
        if !view.modes().contains(&view.mode) {
            let name = view.mode.as_str();
            self.problem(&format!("{name}을(를) 선언하지 않았습니다."));
        }
    }

    /// A path that leads to one value for each record. An x2many at its end counts as one.
    fn single(&mut self, model: &str, path: &str) -> Option<Spot<'a>> {
        let spot = self.field(model, path)?;
        if spot.is_many {
            self.problem(&format!("{path}은(는) 여러 건을 지나므로 쓸 수 없습니다."));
        }
        Some(spot)
    }

    fn single_number(&mut self, model: &str, path: &str) {
        if let Some(spot) = self.single(model, path)
            && !spot.field.kind.is_number()
        {
            self.problem(&format!("{path}은(는) 숫자가 아닙니다."));
        }
    }

    fn facets(&mut self, view: &ListView) {
        let ids = view.facets.iter().map(|facet| facet.id.as_str());
        self.unique_ids("조건", ids);
        for facet in &view.facets {
            match &facet.condition {
                Condition::When(condition) => self.condition(&view.model, condition),
                Condition::Each(field) => {
                    if let Some(spot) = self.field(&view.model, field)
                        && !matches!(spot.field.kind, Kind::Choice(_))
                    {
                        self.problem(&format!("{field}은(는) choice 필드가 아닙니다."));
                    }
                }
                Condition::Computed(_) => {}
            }
        }
        for id in view.selected.iter().chain(view.todo.iter()) {
            self.known_facet(view, id);
        }
    }

    /// The id of a facet, or `field:option` for one of `facet_each`.
    pub(super) fn known_facet(&mut self, view: &ListView, id: &str) {
        if view
            .facets
            .iter()
            .any(|facet| facet.id == id && !matches!(facet.condition, Condition::Each(_)))
        {
            return;
        }
        if let Some((field, option)) = id.split_once(':')
            && view
                .facets
                .iter()
                .any(|facet| matches!(&facet.condition, Condition::Each(each) if each == field))
        {
            if let Some(spot) = self.field(&view.model, field) {
                self.option(spot, option);
            }
            return;
        }
        self.problem(&format!("{}에 {id} 조건이 없습니다.", view.key));
    }

    fn grouping(&mut self, model: &str, text: &str) -> Option<Spot<'a>> {
        let (path, period) = split_period(text);
        let spot = self.single(model, path)?;
        if spot.field.kind.is_x2many() {
            self.problem(&format!("{path}에는 값이 여럿이라 묶을 수 없습니다."));
        }
        let is_date = matches!(spot.field.kind, Kind::Date | Kind::DateTime);
        let periods = ["day", "week", "month", "quarter", "year"];
        if is_date != period.is_some_and(|period| periods.contains(&period)) {
            self.problem(&format!(
                "{text}: 날짜는 date:month처럼 기간과 함께 묶고, 다른 필드는 기간 없이 묶습니다."
            ));
        }
        Some(spot)
    }

    fn board(&mut self, model: &str, board: &BoardView) {
        let paths = [&board.title, &board.second].into_iter();
        for path in paths.chain(&board.note).chain(&board.badges) {
            if !path.is_empty() {
                self.single(model, path);
            }
        }
        if !board.fold_field.is_empty() {
            self.field(model, &format!("{}.{}", board.by, board.fold_field));
        }
        if !board.amount.is_empty() {
            self.single_number(model, &board.amount);
        }
        if !board.sequence.is_empty()
            && let Some(spot) = self.field(model, &board.sequence)
            && (spot.field.kind != Kind::Int || board.sequence.contains('.'))
        {
            self.problem(&format!(
                "{}은(는) 순서를 적을 정수 필드가 아닙니다.",
                board.sequence
            ));
        }
        let Some(spot) = self.single(model, &board.by) else {
            return;
        };
        if !matches!(spot.field.kind, Kind::Choice(_) | Kind::One { .. }) {
            self.problem(&format!(
                "보드의 열은 choice나 many2one이어야 합니다: {}",
                board.by
            ));
        }
        if board.moves == Moves::Write && board.by.contains('.') {
            self.problem(&format!(
                "{}은(는) 다른 레코드의 필드라 옮길 수 없습니다.",
                board.by
            ));
        }
        for option in &board.folded {
            self.option(spot, option);
        }
        match &board.moves {
            Moves::Never | Moves::Write => {}
            Moves::Action(action) => self.action(model, action),
            Moves::Each(pairs) => {
                for (option, action) in pairs {
                    self.option(spot, option);
                    self.action(model, action);
                }
            }
        }
    }

    fn gantt(&mut self, model: &str, gantt: &GanttView) {
        self.kind(model, &gantt.start, "날짜", |kind| *kind == Kind::Date);
        self.kind(model, &gantt.end, "날짜", |kind| *kind == Kind::Date);
        self.kind(model, &gantt.level, "정수", |kind| *kind == Kind::Int);
        self.kind(model, &gantt.percent, "숫자", Kind::is_number);
        self.kind(model, &gantt.sum, "예/아니오", |kind| {
            *kind == Kind::Bool
        });
        self.kind(model, &gantt.fixed, "날짜나 예/아니오", |kind| {
            matches!(kind, Kind::Date | Kind::Bool)
        });
        for badge in &gantt.badges {
            self.kind(model, badge, "예/아니오", |kind| *kind == Kind::Bool);
        }
        for path in [&gantt.title, &gantt.group].into_iter().chain(&gantt.note) {
            self.kind(model, path, "값", |_| true);
        }
        self.order(model, &gantt.sort);
        if gantt.can_move {
            self.own(&gantt.start);
            self.own(&gantt.end);
        }
        if let Some((links, before)) = &gantt.after {
            let path = format!("{links}.{before}");
            if let Some(spot) = self.field(model, &path)
                && !matches!(&spot.field.kind, Kind::One { .. })
            {
                self.problem(&format!("{path}은(는) many2one 필드가 아닙니다."));
            }
        }
    }

    fn calendar(&mut self, model: &str, calendar: &CalendarView) {
        self.kind(model, &calendar.on, "날짜", |kind| *kind == Kind::Date);
        for path in calendar.note.iter().chain(&calendar.badges) {
            self.kind(model, path, "값", |_| true);
        }
        self.kind(model, &calendar.title, "값", |_| true);
        if calendar.can_move {
            self.own(&calendar.on);
        }
    }

    /// What is moved is a field of the record itself.
    fn own(&mut self, path: &str) {
        if path.contains('.') {
            self.problem(&format!(
                "{path}은(는) 다른 레코드의 필드라 옮길 수 없습니다."
            ));
        }
    }

    /// An empty path is nothing that was declared.
    fn kind(&mut self, model: &str, path: &str, name: &str, fits: fn(&Kind) -> bool) {
        if !path.is_empty()
            && let Some(spot) = self.single(model, path)
            && !fits(&spot.field.kind)
        {
            self.problem(&format!("{path}은(는) {name} 필드가 아닙니다."));
        }
    }

    fn chart(&mut self, model: &str, chart: &ChartView) {
        self.grouping(model, &chart.by);
        if let Some(series) = &chart.series {
            self.grouping(model, series);
        }
        if let Some(sum) = &chart.sum {
            self.single_number(model, sum);
        }
    }
}
