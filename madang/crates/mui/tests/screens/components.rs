//! Every component with every property, for `tests/validate.mjs`, and a comparison with the catalog of the browser.

use mbase::{Dec, Json, Res};
use mui::a2ui::*;
use mui::place::Place;
use mui::{act, paths};
use std::collections::BTreeMap;

const CATALOG_JSON: &str = include_str!("../../../../web/src/catalog.json");
const OUT: &str = env!("CARGO_TARGET_TMPDIR");

fn text(words: &str) -> String {
    words.to_string()
}

fn badge(words: &str, tone: Tone) -> BadgeValue {
    BadgeValue {
        text: text(words),
        tone,
    }
}

fn option(value: &str, label: &str) -> SelectOption {
    SelectOption {
        value: text(value),
        label: text(label),
        tone: Some(Tone::Good),
    }
}

fn save(id: &mut Ui) -> Id {
    let button = ActionButton::new("저장", act::save(&Place::form("a.b", None)))
        .icon(Icon::Check)
        .variant(Variant::Default)
        .disabled(false)
        .reason("바뀐 것이 없습니다.")
        .confirm("저장할까요?");
    id.add("save", button)
}

fn shell() -> Surface {
    let mut ui = Ui::new();
    let leaf = RailLeaf {
        id: text("sale.quote"),
        label: text("견적"),
        location: text("list/sale.quote"),
        count: 3,
    };
    let rail = vec![RailItem {
        id: text("sale"),
        label: text("판매"),
        icon: StageIcon::Sale,
        location: text("list/sale.quote"),
        count: 3,
        children: vec![
            RailEntry::Leaf(leaf.clone()),
            RailEntry::Group(RailGroup {
                id: text("sale.settings"),
                label: text("설정"),
                children: vec![leaf],
                count: 3,
            }),
        ],
    }];
    let notice = ShellNotice {
        id: text("1"),
        text: text("저장했습니다."),
        tone: Tone::Good,
    };
    let root = AppShell::new(
        ui.put(paths::company(), text("다온무역")),
        ui.put(paths::user(), text("김서연")),
        ui.put(paths::rail(), rail),
        ui.put(paths::location(), text("home")),
        act::command(),
        act::logout(),
    )
    .account("form/res.users/3")
    .elsewhere("http://localhost:8901/")
    .elsewhere_label("관리 창구로")
    .letterhead("사업자등록번호 000-00-00000\n전화 02-000-0000")
    .active(ui.put(paths::active(), text("sale.quote")))
    .title(ui.put(paths::tab_title(), text("오늘")))
    .notice(ui.put(paths::shell_notice(), notice));
    ui.surface(SurfaceId::Shell, root)
}

fn header(ui: &mut Ui) -> Id {
    let new =
        ActionButton::new("새로 만들기", act::new(&Place::list("a.b"))).variant(Variant::Primary);
    let new = ui.add("new", new);
    let more = save(ui);
    let fact = Fact {
        label: text("고객"),
        value: text("김가네"),
        location: text("form/res.partner/1"),
    };
    let crumb = Crumb {
        label: text("견적"),
        location: text("list/sale.quote"),
    };
    let header = PageHeader::new(ui.put(At::new("/name"), text("S00001")))
        .kind("견적")
        .note("이번 달까지")
        .badge(ui.put(At::new("/state"), badge("초안", Tone::Neutral)))
        .amount(ui.put(At::new("/amount"), text("₩3,630,000")))
        .amount_label("총액")
        .facts(ui.put(At::new("/facts"), vec![fact]))
        .crumbs(ui.put(At::new("/crumbs"), vec![crumb]))
        .primary(new)
        .actions(vec![more]);
    ui.add("header", header)
}

fn document(ui: &mut Ui, here: &Place) -> Vec<Id> {
    let stage = |value: &str, off| Stage {
        value: text(value),
        label: text(value),
        off,
    };
    let stages = vec![stage("draft", false), stage("cancel", true)];
    let track = StageTrack::new(ui.put(At::new("/stages"), stages), "draft")
        .on_select(act::run(here, "set_stage"));
    let doc = FlowDoc {
        id: text("1"),
        title: text("S00001"),
        state: badge("확정", Tone::Info),
        amount: text("₩1,000"),
        date: text("2026-12-24"),
        location: text("form/sale.order/1"),
        current: true,
    };
    let step = |id: &str, status, docs| FlowStep {
        id: text(id),
        label: text(id),
        status,
        docs,
        hint: text("출고 뒤에 청구"),
    };
    let steps = vec![
        step("order", StepStatus::Active, vec![doc]),
        step("bill", StepStatus::Todo, Vec::new()),
    ];
    let flow = FlowStrip::new(ui.put(At::new("/flow"), steps));
    let orders = RelatedItem {
        id: text("orders"),
        label: text("주문"),
        count: 12,
    };
    let related = RelatedLine::new(
        ui.put(At::new("/related"), vec![orders]),
        act::related(here),
    );
    let action = save(ui);
    let notice = Notice::new(ui.put(paths::notice(), text("기한이 지났습니다.")))
        .title("확인하십시오")
        .tone(Tone::Warn.as_str())
        .actions(vec![action]);
    let tags = vec![badge("우수 고객", Tone::Neutral)];
    let records = vec![Crumb {
        label: text("S00012"),
        location: text("form/sale.order/12"),
    }];
    let field = Field::new("고객")
        .value(ui.put(At::new("/customer"), text("김가네")))
        .kind(FieldKind::Text)
        .tags(ui.put(At::new("/tags"), tags))
        .records(ui.put(At::new("/records"), records))
        .location("form/res.partner/1")
        .help("주문한 사람")
        .wide(true)
        .screen_only(true);
    let field = ui.add("field", field);
    let state = Badge::new(ui.put(At::new("/state_text"), text("초안"))).tone("info");
    let state = ui.add("state", state);
    let section = Section::new(vec![field, state])
        .title("기본 정보")
        .note("필수")
        .columns(2usize)
        .shown_by(paths::answer::<String>("way"))
        .shown_for("ship")
        .screen_only(true);
    let change = Change {
        label: text("상태"),
        from: text("초안"),
        to: text("확정"),
    };
    let entry = TimelineEntry {
        id: text("1"),
        kind: EntryKind::Change,
        at: text("2026년 12월 24일 09:00"),
        author: text("김서연"),
        text: text("바꿨습니다."),
        changes: vec![change],
        ..TimelineEntry::default()
    };
    let letter = TimelineEntry {
        id: text("m1"),
        kind: EntryKind::Sent,
        at: text("2026년 12월 24일 09:05"),
        author: text("김서연"),
        text: text("확인 부탁드립니다."),
        other: text("kim@example.com"),
        subject: text("견적"),
        state: Some(BadgeValue {
            text: text("갔는지 모름"),
            tone: Tone::Warn,
        }),
        reason: text("선이 끊겼습니다."),
        undecided: true,
        held: false,
        changes: Vec::new(),
    };
    let log = Timeline::new(ui.put(At::new("/log"), vec![entry, letter]))
        .title("이력")
        .on_post(act::post(here))
        .on_settle(act::settle(here));
    let main = ui.add("section", section);
    let side = ui.add("log", log);
    let ids = [
        ui.add("track", track),
        ui.add("related", related),
        ui.add("flow", flow),
        ui.add("notice", notice),
        ui.add("split", Split::new(main, side)),
    ];
    ids.into_iter().collect()
}

fn lists(ui: &mut Ui, here: &Place) -> Vec<Id> {
    let facet = Facet {
        id: text("state:draft"),
        label: text("초안"),
        group: text("state"),
        count: Some(0),
    };
    let bar = FilterBar::new(ui.put(paths::list_words(), String::new()), act::query(here))
        .placeholder("번호나 고객")
        .facets(ui.put(paths::facets(), vec![facet]))
        .selected(ui.put(paths::list_facets(), vec![text("state:draft")]))
        .group_options(ui.put(At::new("/grouping"), vec![option("state", "상태")]))
        .group_by(ui.put(paths::list_group(), String::new()))
        .offset(ui.put(paths::list_offset(), 0usize))
        .views(vec![Mode::Table, Mode::Board, Mode::Chart])
        .view(Mode::Table)
        .on_view(act::view(here));
    let period = PeriodBar::new(
        ui.put(
            At::new("/shortcuts"),
            vec![option("on=2026-12-31", "이달 말")],
        ),
        act::query(&Place::report("account.balance")),
    )
    .value(ui.put(At::new("/shortcut"), String::new()))
    .before(ui.put(At::new("/before"), option("on=2026-11-30", "11월 말")))
    .after(ui.put(At::new("/after"), option("", "")));
    let period = ui.add("period", period);
    let column = |field: &str, kind| TableColumn {
        field: text(field),
        label: text(field),
        kind,
        sortable: true,
        hide_narrow: true,
        unit_of: text(if field == "active" { "total" } else { "" }),
    };
    let columns = vec![
        column("name", CellKind::Text),
        column("state", CellKind::Badge),
        column("active", CellKind::Check),
        column("total", CellKind::Money),
    ];
    let row = TableRow {
        id: text("1"),
        cells: Named(vec![
            (text("name"), Cell::Text(text("S00001"))),
            (
                text("state"),
                Cell::Badges(vec![badge("초안", Tone::Neutral)]),
            ),
            (text("active"), Cell::Check(true)),
        ]),
        tone: Some(Tone::Warn),
    };
    let sums = Named(vec![(text("total"), text("₩1,000 · $5.50"))]);
    let group = TableGroup {
        key: text("draft"),
        label: text("초안"),
        count: 1,
        totals: sums.clone(),
        rows: vec![row.clone()],
    };
    let bulk = ui.add(
        "bulk",
        ActionButton::new("확정", act::run_rows(here, "confirm")),
    );
    let new = ui.add(
        "empty_new",
        ActionButton::new("새로 만들기", act::new(here)),
    );
    let table = DataTable::new(columns)
        .rows(ui.put(paths::rows(), vec![row]))
        .groups(ui.put(paths::groups(), vec![group]))
        .open_groups(ui.put(paths::list_open(), vec![text("draft")]))
        .totals(ui.put(paths::totals(), sums))
        .selectable(true)
        .selection(ui.put(paths::list_selection(), Vec::new()))
        .bulk_actions(vec![bulk])
        .sort(ui.put(paths::list_sort(), text("name desc")))
        .offset(paths::list_offset())
        .limit(40usize)
        .total(ui.put(paths::total_count(), 1usize))
        .empty_text("없습니다.")
        .empty_action(new)
        .on_open(act::row(here))
        .on_query(act::query(here));
    let card = BoardCard {
        id: text("1"),
        title: text("김가네"),
        sub: text("S00001"),
        amount: text("₩1,000"),
        note: text("김서연"),
        badges: vec![badge("급함", Tone::Bad)],
        locked: true,
    };
    let columns = vec![BoardColumn {
        id: text("draft"),
        label: text("초안"),
        count: 1,
        cards: vec![card],
        total: text("₩1,000"),
        locked: true,
        folded: true,
        location: text("list/a.b?facets=state:draft"),
    }];
    let board = Board::new(ui.put(paths::board(), columns))
        .can_move(ui.put(At::new("/movable"), true))
        .empty_text("비었습니다.")
        .on_open(act::row(here))
        .on_move(act::card(here));
    let category = ChartCategory {
        id: text("1"),
        label: text("12월"),
    };
    let series = ChartSeries {
        id: text("won"),
        label: text("KRW"),
        points: vec![Dec::from(1000)],
        texts: vec![text("₩1,000")],
    };
    let data = ChartData {
        categories: vec![category],
        series: vec![series],
    };
    let chart = Chart::new(ChartKind::Bar, "달마다", ui.put(paths::chart(), data))
        .note("원")
        .stacked(true)
        .empty_text("자료가 없습니다.")
        .on_select(act::pick(here));
    let gantt = Gantt::new(ui.put(paths::gantt(), schedule()))
        .empty_text("일정이 없습니다.")
        .aside(true)
        .can_move(true)
        .on_open(act::row(here))
        .on_move(act::days(here));
    let item = CalendarItem {
        id: text("1"),
        label: text("설계"),
        day: text("2026-12-24"),
        note: text("김서연"),
        badges: vec![badge("예정", Tone::Neutral)],
        tone: Some(Tone::Bad),
        locked: true,
    };
    let data = CalendarData {
        today: text("2026-12-24"),
        label: text("마감일"),
        rows: vec![item],
    };
    let calendar = Calendar::new(ui.put(paths::calendar(), data))
        .empty_text("작업이 없습니다.")
        .can_move(true)
        .on_open(act::row(here))
        .on_move(act::days(here));
    [
        ui.add("filter", bar),
        period,
        ui.add("table", table),
        ui.add("board", board),
        ui.add("chart", chart),
        ui.add("gantt", gantt),
        ui.add("calendar", calendar),
    ]
    .into_iter()
    .collect()
}

fn schedule() -> GanttData {
    let row = GanttRow {
        id: text("2"),
        label: text("제작"),
        group: text("포장 설비"),
        depth: Some(1),
        start: text("2026-12-01"),
        end: text("2026-12-10"),
        percent: Some(Dec::from(40)),
        text: text("2026-12-01 ~ 2026-12-10 · 10일 · 40%"),
        tone: Some(Tone::Bad),
        badge: text("늦음"),
        sum: true,
        fixed: true,
        after: vec![text("1")],
        note: text("김서연"),
        locked: true,
    };
    let undated = GanttRow {
        id: text("1"),
        label: text("설계"),
        ..GanttRow::default()
    };
    GanttData {
        from: text("2026-12-01"),
        until: text("2026-12-31"),
        today: text("2026-12-24"),
        rows: vec![undated, row],
        start_label: text("시작일"),
        end_label: text("마감일"),
    }
}

fn home(ui: &mut Ui) -> Vec<Id> {
    let item = WorkItem {
        id: text("1"),
        title: text("S00001"),
        location: text("form/sale.order/1"),
        sub: text("김가네"),
        amount: text("₩1,000"),
        due: Some(badge("오늘", Tone::Warn)),
        action: Some(WorkAction {
            id: text("confirm"),
            label: text("확정"),
        }),
    };
    let queue = WorkQueue::new(
        "확정할 견적",
        ui.put(At::new("/queue_count"), 1usize),
        ui.put(At::new("/queue"), vec![item]),
    )
    .location("list/sale.quote")
    .empty_text("없습니다.")
    .on_action(act::run_queue("sale.confirm"));
    let trend = vec![Dec::from(1), Dec::from(3)];
    let tile = StatTile::new("매출", ui.put(At::new("/sales"), text("₩1,000")))
        .note("지난달보다 많음")
        .tone(Tone::Good.as_str())
        .trend(ui.put(At::new("/trend"), trend))
        .location("report/sale.sales");
    let queue = ui.add("queue", queue);
    let tile = ui.add("tile", tile);
    let caption = ui.add(
        "caption",
        TextLine::new("오늘").variant(TextVariant::Caption),
    );
    let line = ui.add("line", Divider);
    let row = Row::new(vec![caption, line])
        .align(Align::Center)
        .justify(Justify::SpaceBetween);
    let row = ui.add("row", row);
    let tab = |title: &str, child| TabItem {
        title: Text::from(title),
        child,
    };
    let tabs = Tabs::new(vec![tab("할 일", queue), tab("지표", tile)]);
    vec![row, ui.add("tabs", tabs)]
}

fn form(ui: &mut Ui, here: &Place) -> Vec<Id> {
    let input = InputField::new("방법", ui.put(paths::draft::<String>("how"), text("all")))
        .kind(InputKind::Select)
        .options(ui.put(At::new("/hows"), vec![option("all", "모두")]))
        .source("https://raw.githubusercontent.com/a/b/HEAD/c")
        .suffix("원")
        .digits(2usize)
        .placeholder("고르십시오")
        .help("나중에 바꿀 수 있습니다.")
        .required(true)
        .readonly(false)
        .error(ui.put(paths::error("how"), String::new()))
        .wide(true)
        .on_change(act::change(here, "how"));
    let check = InputField::new("사용", ui.put(paths::draft::<bool>("active"), true))
        .kind(InputKind::Check);
    let one = Ref {
        id: text("1"),
        label: text("김가네"),
    };
    let one_at = ui.put(paths::draft::<Ref>("partner_id"), one.clone());
    let picker = RecordPicker::new("고객", "a.b/partner_id", one_at)
        .placeholder("이름")
        .help("거래처")
        .required(true)
        .readonly(false)
        .error(ui.put(paths::error("partner_id"), String::new()))
        .wide(true)
        .on_change(act::change(here, "partner_id"));
    let many_at = ui.put(paths::draft::<Vec<Ref>>("tag_ids"), vec![one.clone()]);
    let many = RecordPicker::new("꼬리표", "a.b/tag_ids", many_at).multiple(true);
    let totals = vec![TotalRow {
        label: text("합계"),
        value: text("₩1,000"),
        kind: TotalKind::Total,
    }];
    let totals = Totals::new(ui.put(At::new("/sums"), totals)).note("부가세 포함");
    let button = save(ui);
    let bar = ActionBar::new(vec![button])
        .text("저장하지 않은 것이 있습니다.")
        .visible(ui.put(paths::dirty(), false));
    let items = line_items(ui, here, one);
    [
        ui.add("how", input),
        ui.add("active", check),
        ui.add("partner", picker),
        ui.add("tags_input", many),
        items,
        ui.add("totals", totals),
        ui.add("bar", bar),
    ]
    .into_iter()
    .collect()
}

fn line_items(ui: &mut Ui, here: &Place, one: Ref) -> Id {
    let column = |field: &str, kind| LineColumn {
        field: text(field),
        label: text(field),
        kind,
        width: Width::Wide,
        readonly: true,
        required: true,
        source: match kind {
            LineCellKind::Record | LineCellKind::Records => format!("a.b/line_ids/{field}"),
            _ => String::new(),
        },
        digits: Some(0),
        options: vec![option("a", "가")],
        placeholder: text("예: 3"),
        help: text("세어 본 수량입니다."),
        opens: text("form/deal.item"),
        screen_only: true,
    };
    let columns = vec![
        column("name", LineCellKind::Text),
        column("count", LineCellKind::Number),
        column("item", LineCellKind::Record),
        column("taxes", LineCellKind::Records),
        column("done", LineCellKind::Check),
    ];
    let line = Line {
        id: text("new_1"),
        cells: Named(vec![
            (text("name"), LineCell::Text(text("책상"))),
            (text("count"), LineCell::Number(Some(Dec::from(3)))),
            (text("item"), LineCell::Record(one.clone())),
            (text("taxes"), LineCell::Records(vec![one])),
            (text("done"), LineCell::Check(false)),
        ]),
        kind: LineKind::Item,
        readonly: vec![text("name")],
        fixed: true,
        errors: Named(vec![(text("count"), text("너무 많습니다."))]),
        codes: vec![text("8801234567890")],
        single: true,
        of: text("1"),
    };
    let heading = Line {
        id: text("2"),
        cells: Named(vec![(text("name"), LineCell::Text(text("가구")))]),
        kind: LineKind::Section,
        ..Line::default()
    };
    let new_line = Named(vec![(text("count"), LineCell::Number(None))]);
    let items = LineItems::new(
        columns,
        ui.put(paths::draft::<Vec<Line>>("line_ids"), vec![line, heading]),
        "name",
    )
    .new_line(new_line)
    .readonly(false)
    .can_add(true)
    .can_remove(true)
    .can_reorder(true)
    .can_split(true)
    .sections(true)
    .empty_text("품목이 없습니다.")
    .error(ui.put(paths::error("line_ids"), String::new()))
    .on_change(act::change_lines(here, "line_ids"));
    ui.add("lines", items)
}

fn main_surface() -> Surface {
    let mut ui = Ui::new();
    let list = Place::list("a.b");
    let here = Place::form("a.b", Some(1));
    let mut ids = vec![header(&mut ui)];
    ids.extend(document(&mut ui, &here));
    ids.extend(lists(&mut ui, &list));
    ids.extend(home(&mut ui));
    ids.extend(form(&mut ui, &here));
    let root = Column::new(ids)
        .align(Align::Stretch)
        .justify(Justify::Start);
    ui.surface(SurfaceId::Main, root).sends_data()
}

fn dialog() -> Surface {
    let mut ui = Ui::new();
    let card = LoginCard::new(act::login_again())
        .company("다온무역")
        .error(ui.put(paths::notice(), String::new()));
    let card = ui.add("card", card);
    let submit = act::submit(&Place::Home, "1", "cancel");
    let button = ActionButton::new("취소", submit).variant(Variant::Danger);
    let button = ui.add("button", button);
    let root = Dialog::new("취소할까요?", vec![button], act::close_dialog())
        .note("되돌릴 수 없습니다.")
        .size(DialogSize::Small)
        .child(card);
    ui.surface(SurfaceId::Dialog, root)
}

fn surfaces() -> [Surface; 3] {
    [shell(), main_surface(), dialog()]
}

#[test]
fn a_session_with_every_component() -> Res<()> {
    let mut messages: Vec<Json> = Vec::new();
    for surface in surfaces() {
        let id = surface.id;
        messages.push(Message::delete(id).json());
        messages.push(Message::create(surface).json());
    }
    let hits = vec![RecordHit {
        id: text("1"),
        label: text("김가네"),
        detail: text("120-81"),
    }];
    let commands = vec![CommandHit {
        id: text("home"),
        label: text("오늘"),
        kind: CommandKind::Go,
        detail: text("화면"),
    }];
    messages.push(Message::set(SurfaceId::Main, &paths::list_offset(), &40usize).json());
    messages.push(Message::clear(SurfaceId::Main, &paths::groups()).json());
    messages.push(Message::answer("1", &hits).json());
    messages.push(Message::answer("2", &commands).json());
    messages.push(Message::refuse("3", "refused", "권한이 없습니다.").json());
    messages.push(Message::delete(SurfaceId::Dialog).json());
    let session = Json::obj(vec![("messages", Json::Arr(messages))]);
    let folder = std::path::Path::new(OUT).join("a2ui");
    std::fs::create_dir_all(folder.as_path())?;
    std::fs::write(
        folder.join("components.jsonl").as_path(),
        session.to_string(),
    )?;
    Ok(())
}

/// The properties of a component in the catalog, and the words of those that have a fixed choice.
fn known(catalog: &Json, component: &str) -> BTreeMap<String, Vec<String>> {
    let schema = catalog.path(&format!("/components/{component}")).unwrap();
    let mut parts = vec![schema];
    parts.extend(
        schema
            .get("allOf")
            .and_then(|it| it.as_arr())
            .unwrap_or(&[]),
    );
    let mut found = BTreeMap::new();
    for part in parts {
        for (name, property) in part
            .get("properties")
            .and_then(|it| it.as_obj())
            .unwrap_or(&[])
        {
            let words = property.get("enum").and_then(|it| it.as_arr());
            let words = words.unwrap_or(&[]).iter();
            let words = words.map(|it| it.as_str().unwrap().to_string()).collect();
            found.insert(name.clone(), words);
        }
    }
    found
}

/// A property that is new in the catalog, or gone from it, shows here.
#[test]
fn the_builders_know_the_whole_catalog() -> Res<()> {
    let catalog = Json::parse(CATALOG_JSON)?;
    let mut used: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for surface in surfaces() {
        for component in &surface.components {
            let names = used
                .entry(component.str("component")?.to_string())
                .or_default();
            let fields = component.as_obj().unwrap();
            names.extend(fields.iter().map(|(name, _)| name.clone()));
        }
    }
    let ours = [
        "AppShell",
        "LoginCard",
        "PageHeader",
        "StageTrack",
        "RelatedLine",
        "FlowStrip",
        "FilterBar",
        "PeriodBar",
        "DataTable",
        "Board",
        "Section",
        "Split",
        "Field",
        "InputField",
        "RecordPicker",
        "LineItems",
        "Totals",
        "Chart",
        "Gantt",
        "Calendar",
        "WorkQueue",
        "StatTile",
        "Timeline",
        "Badge",
        "Notice",
        "ActionBar",
        "ActionButton",
        "Dialog",
    ];
    for component in ours {
        let names = &used[component];
        for property in known(&catalog, component).keys() {
            assert!(
                names.contains(property),
                "{component}.{property} has no builder"
            );
        }
    }
    Ok(())
}

/// Each word of the catalog is one of ours.
fn covers<T>(words: &[String], parse: fn(&str) -> Option<T>) {
    assert!(!words.is_empty());
    for word in words {
        assert!(parse(word).is_some(), "{word}");
    }
}

#[test]
fn the_words_are_those_of_the_catalog() -> Res<()> {
    let catalog = Json::parse(CATALOG_JSON)?;
    let words = |component: &str, property: &str| known(&catalog, component)[property].clone();
    covers(&words("ActionButton", "icon"), Icon::parse);
    covers(&words("ActionButton", "variant"), Variant::parse);
    covers(&words("InputField", "kind"), InputKind::parse);
    covers(&words("Field", "kind"), FieldKind::parse);
    covers(&words("Chart", "kind"), ChartKind::parse);
    covers(&words("Dialog", "size"), DialogSize::parse);
    covers(&words("FilterBar", "view"), Mode::parse);
    let shape = |path: &str| -> Vec<String> {
        let found = catalog.path(&format!("/$defs/{path}/enum")).unwrap();
        let words = found.as_arr().unwrap().iter();
        words.map(|it| it.as_str().unwrap().to_string()).collect()
    };
    covers(&shape("Tone"), Tone::parse);
    covers(&shape("RailItem/properties/icon"), StageIcon::parse);
    covers(&shape("Column/properties/type"), CellKind::parse);
    covers(&shape("LineColumn/properties/kind"), LineCellKind::parse);
    covers(&shape("LineColumn/properties/width"), Width::parse);
    covers(&shape("Line/properties/kind"), LineKind::parse);
    covers(&shape("FlowStep/properties/status"), StepStatus::parse);
    covers(&shape("TotalRow/properties/kind"), TotalKind::parse);
    covers(&shape("TimelineEntry/properties/kind"), EntryKind::parse);
    covers(&shape("CommandHit/properties/kind"), CommandKind::parse);
    Ok(())
}
