//! Repair jobs of a workshop: two currencies, stages, jobs that not everybody may see, and costs that only the boss sees.

use mbase::{Clock, Date, DateTime, Dec, Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};
use mui::views::ReportChart;
use mui::*;
use std::path::Path;

pub const MODULE: Module = Module {
    models,
    screens,
    admin: mui::no_screens,
};

fn models(b: &mut Builder) -> Res<()> {
    b.group("demo.clerk", "점원", &["base.user"]);
    b.group("demo.boss", "사장", &["demo.clerk"]);
    b.model("res.currency", "통화")
        .field("name", text("코드").required())
        .field("symbol", text("기호"))
        .field("rounding", decimal("최소 단위").default(Dec::from(1)))
        .permit("base.user", "r", Domain::All)
        .done()?;
    b.model("demo.stage", "단계")
        .field("name", text("이름").required())
        .field("sequence", integer("순서"))
        .field("is_folded", boolean("접기"))
        .field("active", boolean("사용").default(true))
        .order("sequence, id")
        .permit("demo.clerk", "r", Domain::All)
        .permit("demo.boss", "crud", Domain::All)
        .done()?;
    b.model("demo.tag", "꼬리표")
        .field("name", text("이름").required())
        .permit("demo.clerk", "r", Domain::All)
        .done()?;
    b.model("demo.partner", "거래처")
        .field("name", text("이름").required())
        .field("city", text("도시"))
        .field("points", integer("점수"))
        .field("is_secret", boolean("비공개"))
        .field("active", boolean("사용").default(true))
        .search_by(&["name"])
        .permit("demo.clerk", "crud", field("is_secret").eq(false))
        .permit("demo.boss", "crud", Domain::All)
        .done()?;
    let states = [
        ("draft", "접수"),
        ("open", "수리 중"),
        ("done", "완료"),
        ("lost", "취소"),
    ];
    b.model("demo.job", "수리")
        .field("name", text("번호").required())
        .field("partner_id", many2one("거래처", "demo.partner"))
        .field("date", date("날짜"))
        .field("moment", datetime("때"))
        .field("state", choice("상태", &states).default("draft").readonly())
        .field("stage_id", many2one("단계", "demo.stage"))
        .field("sequence", integer("순서").default(10))
        .field("currency_id", many2one("통화", "res.currency").required())
        .field("total", money("합계", "currency_id"))
        .field("hours", decimal("시간").digits(1))
        .field("cost", decimal("원가").digits(0).groups(&["demo.boss"]))
        .field("remark", text("뒷말").groups(&["demo.boss"]))
        .field("is_urgent", boolean("급함"))
        .field("is_hidden", boolean("숨김"))
        .field("tag_ids", many2many("꼬리표", "demo.tag"))
        .field("part_ids", one2many("부품", "demo.part", "job_id"))
        .field(
            "weight",
            decimal("무게")
                .digits(0)
                .compute(weigh, &["part_ids.count"]),
        )
        .search_by(&["name", "partner_id.name", "remark"])
        .order("date desc, name")
        .constraint(&["stage_id"], check_stage)
        .action(Action::new("start", "수리 시작", start).visible_when(field("state").eq("draft")))
        .action(
            Action::new("finish", "수리 완료", finish)
                .visible_when(field("state").eq("open"))
                .groups(&["demo.boss"]),
        )
        .action(
            Action::new("lose", "취소", lose)
                .ask("수리를 취소할까요?")
                .visible_when(field("state").ne("done")),
        )
        .action(Action::new("send_away", "보내기", start).visible_when(field("state").ne("lost")))
        .permit("demo.clerk", "crud", field("is_hidden").eq(false))
        .permit("demo.boss", "crud", Domain::All)
        .done()?;
    b.model("demo.part", "부품")
        .field(
            "job_id",
            many2one("수리", "demo.job").required().on_delete_cascade(),
        )
        .field("name", text("이름"))
        .field("count", integer("수량").default(1))
        .field("price", related("수리 금액", "job_id.total"))
        .permit("demo.clerk", "crud", Domain::All)
        .done()
}

fn weigh(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let parts = tx.links("demo.job", *id, "part_ids")?;
        let weight = tx.sum("demo.part", &parts, "count")?;
        tx.assign("demo.job", *id, "weight", weight)?;
    }
    Ok(())
}

fn check_stage(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text("demo.job", *id, "stage_id.name")? == "출고"
            && tx.dec("demo.job", *id, "total")?.is_zero()
        {
            return Err(mbase::Error::Invalid(
                "금액이 없으면 출고할 수 없습니다.".to_string(),
            ));
        }
    }
    Ok(())
}

fn start(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write("demo.job", ids, vals! { "state" => "open" })?;
    Ok(Outcome::Done)
}

fn finish(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write("demo.job", ids, vals! { "state" => "done" })?;
    Ok(Outcome::Notice("찾아가라고 알리십시오.".to_string()))
}

fn lose(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write("demo.job", ids, vals! { "state" => "lost" })?;
    Ok(Outcome::Done)
}

fn screens(s: &mut Screens) {
    s.stage("demo", "수리", StageIcon::Sale);
    s.tones(
        "demo.job",
        "state",
        &[("open", Tone::Info), ("done", Tone::Good)],
    );
    s.button("demo.job", "send_away", Button::new().asks("demo.send"));
    s.dialog(DialogView::new("demo.send", "보내기", "demo.job").run("start", "보내기"));
    s.list(jobs());
    s.list(
        ListView::new("demo.job", "단계별 수리")
            .named("demo.stages")
            .stage("demo")
            .only(field("name").ne("없는 것"))
            .sort("name")
            .columns(&["name", "stage_id"])
            .group_by(&["stage_id"])
            .board(
                BoardView::by("stage_id")
                    .second("partner_id")
                    .amount("total")
                    .note(&["date", "cost"])
                    .badges(&["is_urgent", "tag_ids", "state"])
                    .sequence("sequence")
                    .fold_field("is_folded")
                    .moves(Moves::Write),
            )
            .opens_as(Mode::Board),
    );
    s.list(
        ListView::new("demo.part", "부품")
            .stage("demo")
            .columns(&["name", "job_id", "job_id.cost"])
            .column(Column::new("price").sum())
            .column(Column::new("job_id.total").sum()),
    );
    s.list(
        ListView::new("demo.partner", "거래처")
            .stage("demo")
            .columns(&["name", "city"])
            .column(Column::new("points").sum())
            .facet(Facet::new("stored", "보관", field("active").eq(false)))
            .group_by(&["city"])
            .empty("거래처가 없습니다. 새로 만드십시오."),
    );
    s.form(FormView::new("demo.job"));
    s.form(FormView::new("demo.partner"));
    s.report(
        ReportView::new("demo.sums", "거래처별 금액", sums_by_partner)
            .stage("demo")
            .note("취소한 수리도 셉니다.")
            .param(Param::date("from", "부터"))
            .param(Param::date("until", "까지").default_with(this_day))
            .param(Param::check("by_month", "달마다")),
    );
    s.report(
        ReportView::new("demo.costs", "원가", costs)
            .stage("demo")
            .groups(&["demo.boss"]),
    );
    s.report(ReportView::new("demo.numbers", "숫자", numbers).stage("demo"));
}

pub fn jobs() -> ListView {
    ListView::new("demo.job", "수리")
        .stage("demo")
        .only(field("name").ne("없는 것"))
        .columns(&["name", "partner_id", "state"])
        .column(Column::new("date").due())
        .column(Column::new("total").sum())
        .column(Column::new("cost").sum())
        .column(Column::new("hours").sum().hide_narrow())
        .columns(&["partner_id.points", "is_urgent", "tag_ids", "weight"])
        .facet_each("state")
        .facet(Facet::new("urgent", "급함", field("is_urgent").eq(true)))
        .facet(Facet::computed("late", "지남", is_late).group("time"))
        .facet(Facet::new("today", "오늘", field("date").eq(today())).group("time"))
        .facet(Facet::new("dear", "비쌈", field("cost").gt(100)))
        .group_by(&["partner_id", "state", "date:month", "moment:day", "cost"])
        .mark(Tone::Bad, field("cost").gt(1000))
        .mark(Tone::Warn, field("is_urgent").eq(true))
        .mark(Tone::Info, field("state").eq("open"))
        .bulk("start")
        .bulk("finish")
        .bulk("send_away")
        .board(
            BoardView::by("state")
                .amount("total")
                .badges(&["date"])
                .moves(Moves::each(&[
                    ("open", "start"),
                    ("done", "finish"),
                    ("lost", "lose"),
                ])),
        )
        .chart(ChartView::bar("date:month").sum("total"))
}

fn this_day(tx: &mut Tx) -> Res<Input> {
    Ok(tx.today().into())
}

fn is_late(tx: &mut Tx) -> Res<Domain> {
    Ok(field("date").lt(tx.today()))
}

fn sums_by_partner(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let mut which = Domain::All;
    if let Value::Date(from) = params.value("from") {
        which = which.and(field("date").ge(from));
    }
    if let Value::Date(until) = params.value("until") {
        if let Value::Date(from) = params.value("from")
            && until < from
        {
            return Err(mbase::Error::Invalid("끝이 처음보다 이릅니다.".to_string()));
        }
        which = which.and(field("date").le(until));
    }
    let by_month = params.flag("by_month");
    let mut columns = vec![ReportColumn::text("거래처"), ReportColumn::money("금액")];
    let mut ways = vec!["partner_id", "currency_id"];
    if by_month {
        columns.push(ReportColumn::text("달"));
        ways.push("date:month");
    }
    let mut report = Report::new(columns);
    let mut all = Vec::new();
    for group in tx.group("demo.job", which.clone(), &ways, &["total"])? {
        let currency = group.keys[1].as_ref_id().unwrap_or(0);
        let mut cells = vec![
            ReportCell::Text(group.labels[0].clone()),
            ReportCell::Money(group.sums[0], currency),
        ];
        if by_month {
            cells.push(ReportCell::Text(group.labels[2].clone()));
        }
        let row = ReportRow::new(cells);
        report.row(match group.keys[0].as_ref_id() {
            Some(_) => row.opens(Outcome::OpenList {
                model: "demo.job".to_string(),
                domain: group.domain,
                title: format!("{}의 수리", group.labels[0]),
            }),
            None => row.tone(Tone::Warn),
        });
    }
    for group in tx.group("demo.job", which, &["currency_id"], &["total"])? {
        all.push(Amount {
            value: group.sums[0],
            currency: group.keys[0].as_ref_id().unwrap_or(0),
        });
    }
    report.totals = vec![
        ReportCell::Text("모두".to_string()),
        ReportCell::Amounts(all),
    ];
    report.note = format!("{} 기준", tx.today());
    if !by_month {
        report.chart = Some(ReportChart {
            kind: ChartKind::Bar,
            title: "금액".to_string(),
            names: 0,
            values: vec![1],
        });
    }
    Ok(report)
}

fn costs(tx: &mut Tx, _: &Vals) -> Res<Report> {
    let mut report = Report::new(vec![ReportColumn::number("원가").digits(0)]);
    let ids = tx.search("demo.job", Domain::All)?;
    let sum = tx.sum("demo.job", &ids, "cost")?;
    report.row(ReportRow::new(vec![ReportCell::Number(sum)]));
    Ok(report)
}

fn numbers(_: &mut Tx, _: &Vals) -> Res<Report> {
    let columns = vec![
        ReportColumn::text("이름"),
        ReportColumn::number("수").digits(0),
    ];
    let mut report = Report::new(columns);
    for number in 1..=1_200 {
        let cells = vec![
            ReportCell::Text(format!("#{number}")),
            ReportCell::Number(Dec::from(number)),
        ];
        report.row(ReportRow::new(cells));
    }
    report.totals = vec![ReportCell::Blank, ReportCell::Number(Dec::from(720_600))];
    report.chart = Some(ReportChart {
        kind: ChartKind::Line,
        title: "수".to_string(),
        names: 0,
        values: vec![1],
    });
    Ok(report)
}

/// A job as the tests write it down.
#[derive(Clone, Copy)]
pub struct Job {
    pub name: &'static str,
    pub partner: &'static str,
    pub date: &'static str,
    pub state: &'static str,
    pub total: &'static str,
    pub is_dollar: bool,
}

const fn job(
    name: &'static str,
    partner: &'static str,
    date: &'static str,
    state: &'static str,
    total: &'static str,
) -> Job {
    Job {
        name,
        partner,
        date,
        state,
        total,
        is_dollar: false,
    }
}

/// Today is 2026-12-24.
pub const JOBS: [Job; 7] = [
    job("J1", "김가네", "2026-12-24", "draft", "100"),
    job("J2", "박가네", "2026-12-20", "open", "200"),
    Job {
        is_dollar: true,
        ..job("J3", "김가네", "2026-10-05", "draft", "5.5")
    },
    job("J4", "비밀상사", "2026-10-05", "done", "400"),
    job("J5", "", "", "draft", "0"),
    job("없는 것", "김가네", "2026-12-01", "draft", "7000"),
    job("숨은 것", "김가네", "2026-12-01", "draft", "8000"),
];

pub struct Demo {
    pub app: App,
    pub clerk: i64,
    pub boss: i64,
}

impl Demo {
    /// The jobs above. The clerk may not see "숨은 것" nor the partner "비밀상사".
    pub fn new() -> Demo {
        Demo::filled(&[MODULE])
    }

    pub fn filled(modules: &[Module]) -> Demo {
        let demo = Demo::with(modules);
        demo.run(|tx| JOBS.iter().try_for_each(|job| add(tx, job).map(|_| ())))
            .unwrap();
        demo
    }

    pub fn empty() -> Demo {
        Demo::with(&[MODULE])
    }

    pub fn with(modules: &[Module]) -> Demo {
        Demo::of(open(modules).unwrap())
    }

    /// With files as in a real program.
    pub fn on_disk(dir: &Path, modules: &[Module]) -> Demo {
        let (registry, views) = declare(modules).unwrap();
        let clock = || Clock::fixed(DateTime::from_secs(1_798_070_400).unwrap());
        let db = Db::open(dir, registry, clock()).unwrap();
        Demo::of(App::new(db, views, clock(), Rules::default()))
    }

    fn of(app: App) -> Demo {
        app.run(&Ctx::system(), |tx| {
            let cent = Dec::parse("0.01")?;
            for (name, symbol, rounding) in [("KRW", "₩", Dec::from(1)), ("USD", "$", cent)] {
                let vals = vals! { "name" => name, "symbol" => symbol, "rounding" => rounding };
                tx.create("res.currency", vals)?;
            }
            for (name, is_secret) in [("김가네", false), ("박가네", false), ("비밀상사", true)]
            {
                let points = if is_secret { 99 } else { 7 };
                let vals = vals! { "name" => name, "is_secret" => is_secret, "points" => points };
                tx.create("demo.partner", vals)?;
            }
            Ok(())
        })
        .unwrap();
        let clerk = user(&app, "clerk", &["demo.clerk"]).unwrap();
        let boss = user(&app, "boss", &["demo.boss"]).unwrap();
        Demo { app, clerk, boss }
    }

    /// Runs with all rights.
    pub fn run<T, F: FnOnce(&mut Tx) -> Res<T>>(&self, work: F) -> Res<T> {
        self.app.run(&Ctx::system(), work)
    }

    pub fn clerk(&self) -> Browser<'_> {
        Browser::of(&self.app, self.clerk).unwrap()
    }

    pub fn boss(&self) -> Browser<'_> {
        Browser::of(&self.app, self.boss).unwrap()
    }

    pub fn id(&self, name: &str) -> i64 {
        self.run(|tx| named(tx, "demo.job", name)).unwrap()
    }

    pub fn text(&self, name: &str, path: &str) -> String {
        let id = self.id(name);
        self.run(|tx| tx.text("demo.job", id, path)).unwrap()
    }

    pub fn change(&self, name: &str, vals: Vals) {
        let id = self.id(name);
        self.run(|tx| tx.write("demo.job", &[id], vals)).unwrap();
    }
}

pub fn named(tx: &mut Tx, model: &str, name: &str) -> Res<i64> {
    let found = tx.find(model, field("name").eq(name))?;
    found.ok_or_else(|| mbase::Error::NotFound(name.to_string()))
}

pub fn add(tx: &mut Tx, job: &Job) -> Res<i64> {
    let currency = if job.is_dollar { "USD" } else { "KRW" };
    let currency = named(tx, "res.currency", currency)?;
    let mut vals = vals! {
        "name" => job.name,
        "state" => job.state,
        "total" => Dec::parse(job.total)?,
        "currency_id" => currency,
        "is_urgent" => job.name == "J2",
        "is_hidden" => job.name == "숨은 것",
        "cost" => Dec::from(if job.name == "J1" { 5000 } else { 50 }),
        "hours" => Dec::parse("1.5")?,
        "remark" => format!("뒷말 {}", job.name),
    };
    if !job.partner.is_empty() {
        vals.put("partner_id", named(tx, "demo.partner", job.partner)?);
    }
    if !job.date.is_empty() {
        let day = Date::parse(job.date)?;
        vals.put("date", day);
        vals.put("moment", DateTime::start_of(day, tx.zone())?);
    }
    tx.create("demo.job", vals)
}

/// The texts of one column of the table.
pub fn column(browser: &Browser, field: &str) -> Vec<String> {
    let rows = browser.data("main", "/rows");
    let rows = rows.as_arr().unwrap_or(&[]);
    rows.iter()
        .map(|row| shown(row.get("cells").and_then(|cells| cells.get(field))))
        .collect()
}

/// A cell as one word: a text, the texts of the badges, or `true`.
pub fn shown(cell: Option<&Json>) -> String {
    match cell {
        None => "-".to_string(),
        Some(Json::Str(text)) => text.clone(),
        Some(Json::Arr(badges)) => {
            let texts: Vec<&str> = badges.iter().map(|one| one.str("text").unwrap()).collect();
            texts.join("+")
        }
        Some(other) => other.to_string(),
    }
}

pub fn text_at(browser: &Browser, path: &str) -> String {
    browser
        .data("main", path)
        .as_str()
        .unwrap_or("-")
        .to_string()
}

pub fn number(browser: &Browser, path: &str) -> i64 {
    browser.data("main", path).as_int().unwrap_or(-1)
}

/// What the page says instead of a screen that can't be shown.
pub fn is_error_page(browser: &Browser) -> bool {
    browser.component("main", "home").is_some() && browser.component("main", "table").is_none()
}

pub fn strings(items: &[&str]) -> Json {
    Json::Arr(items.iter().map(|item| Json::from(*item)).collect())
}
