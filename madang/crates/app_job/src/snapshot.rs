//! The figures of a project at the end of a day, such as the last of a month, as they were told then. Entries for that
//! day may still come later, and orders don't keep what they were. So the figures are written down once and closed, and
//! whoever asks for them again gets the same.

use crate::seal::{Part, fingerprint};
use crate::{MANAGER, OWNER, cost, element, forecast, job, refuse};
use mbase::{Date, Error, Res};
use mkernel::*;

pub const MODEL: &str = "job.snapshot";
pub const LINE: &str = "job.snapshot.line";

/// What is closed. The text of the fingerprint is made of these names, so they stay as they are.
const HEAD: Part = (MODEL, &["job_id", "date", "by_id", "made_on", "note"]);
const LINES: Part = (
    LINE,
    &[
        "element_id",
        "is_total",
        "number",
        "name",
        "budget",
        "promised",
        "kept",
        "spent",
        "labour",
        "known",
        "left",
        "is_weighed",
        "is_foreseen",
        "percent",
        "earned",
        "rest",
        "final",
        "contract",
        "profit",
    ],
);

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let own = |label: &str, path: &str| related(label, path).stored();
    b.model(MODEL, "월말 손익 기록")
        .field(
            "job_id",
            many2one("프로젝트", job::MODEL)
                .required()
                .readonly()
                .on_delete_restrict(),
        )
        .field("date", date("기준일").required().readonly().indexed())
        .field(
            "by_id",
            many2one("기록한 사람", "res.users")
                .readonly()
                .on_delete_restrict(),
        )
        .field("made_on", datetime("기록한 때").readonly())
        .field("note", multiline("메모").readonly())
        .field("seal", text("봉인").readonly().groups(&[]))
        .field("line_ids", one2many("작업별", LINE, "snapshot_id"))
        .field("company_id", own("회사", "job_id.company_id"))
        .field("currency_id", own("통화", "job_id.company_id.currency_id"))
        .field(
            "total_id",
            many2one("모두", LINE)
                .compute(total_of, &["line_ids.is_total"])
                .stored(),
        )
        .field("contract", own("계약", "total_id.contract"))
        .field("final", own("예상 완료 원가", "total_id.final"))
        .field("profit", own("예상 이익", "total_id.profit"))
        .field("percent", own("진척(%)", "total_id.percent"))
        .field(
            "label",
            text("월말 손익 기록")
                .compute(label, &["job_id.label", "date"])
                .stored(),
        )
        .title("label")
        .order("date desc, id desc")
        .search_by(&["label"])
        .private_names()
        .constraint(
            &[
                "job_id",
                "date",
                "by_id",
                "made_on",
                "note",
                "seal",
                "line_ids.element_id",
                "line_ids.is_total",
                "line_ids.number",
                "line_ids.name",
                "line_ids.budget",
                "line_ids.promised",
                "line_ids.kept",
                "line_ids.spent",
                "line_ids.labour",
                "line_ids.known",
                "line_ids.left",
                "line_ids.percent",
                "line_ids.is_weighed",
                "line_ids.is_foreseen",
                "line_ids.earned",
                "line_ids.rest",
                "line_ids.final",
                "line_ids.contract",
                "line_ids.profit",
            ],
            check_seal,
        )
        .on_change(&["seal"], keep_seal)
        .on_delete(keep)
        .permit(OWNER, "r", job::led_by_me("job_id.user_id"))
        .permit(MANAGER, "r", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    let amount = |label: &str| money(label, "currency_id").readonly();
    b.model(LINE, "월말 손익의 작업")
        .field(
            "snapshot_id",
            many2one("월말 손익 기록", MODEL)
                .required()
                .readonly()
                .on_delete_cascade(),
        )
        .field(
            "element_id",
            many2one("작업", element::MODEL)
                .readonly()
                .on_delete_restrict(),
        )
        .field("is_total", boolean("모두").readonly())
        .field("number", text("번호").readonly())
        .field("name", text("작업 이름").readonly())
        .field(
            "currency_id",
            related("통화", "snapshot_id.currency_id").stored(),
        )
        .field("budget", amount("예산"))
        .field("promised", amount("약정"))
        .field("kept", amount("확보한 자재"))
        .field("spent", amount("실적"))
        .field("labour", amount("투입 노무"))
        .field("known", amount("쓴 돈과 쓸 돈"))
        .field("left", amount("남은 예산"))
        .field("percent", decimal("진척(%)").digits(2).readonly())
        .field("is_weighed", boolean("진척을 셈할 수 있음").readonly())
        .field("is_foreseen", boolean("예상할 수 있음").readonly())
        .field("earned", amount("기성고"))
        .field("rest", amount("남은 예상"))
        .field("final", amount("예상 완료 원가"))
        .field("contract", amount("계약"))
        .field("profit", amount("예상 이익"))
        .title("name")
        .order("snapshot_id, id")
        .private_names()
        .on_change(&["snapshot_id"], keep)
        .on_create(line_added)
        .on_delete(keep)
        .permit(OWNER, "r", job::led_by_me("snapshot_id.job_id.user_id"))
        .permit(MANAGER, "r", Domain::All)
        .restrict(
            "crud",
            field("snapshot_id.company_id").is_in(my_companies()),
        )
        .done()?;
    b.extend(job::MODEL)
        .field("snapshot_ids", one2many("월말 손익 기록", MODEL, "job_id"))
        .action(
            Action::new("record", "월말 손익 기록", record_action)
                .visible_when(field("element_ids").is_set())
                .groups(&[OWNER]),
        )
        .done()?;
    b.secret_model(MODEL);
    b.secret_model(LINE);
    Ok(())
}

fn total_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut total = None;
        for line in tx.links(MODEL, *id, "line_ids")? {
            if tx.flag(LINE, line, "is_total")? {
                total = Some(line);
            }
        }
        tx.assign(MODEL, *id, "total_id", total)?;
    }
    Ok(())
}

fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let job = tx.text(MODEL, *id, "job_id.label")?;
        let day = tx.date(MODEL, *id, "date")?;
        let day = day.map(|day| day.to_string()).unwrap_or_default();
        tx.assign(MODEL, *id, "label", format!("{job} · {day}"))?;
    }
    Ok(())
}

/// The last day of the month before this one.
pub(crate) fn last_month(today: Date) -> Res<Date> {
    today.month_start().add_days(-1)
}

/// The last day whose figures are recorded.
fn closed(tx: &mut Tx, job: i64) -> Res<Option<Date>> {
    let last = Query::new(field("job_id").eq(job))
        .order("date desc, id desc")
        .page(0, 1);
    tx.sudo(|tx| match tx.page(MODEL, &last)?.first() {
        Some(last) => tx.date(MODEL, *last, "date"),
        None => Ok(None),
    })
}

/// Refuses what would change the figures of a finished project, or of a day that is recorded. The books have their own
/// lock.
pub(crate) fn check_open(tx: &mut Tx, job: i64, date: Date) -> Res<()> {
    if tx.text(job::MODEL, job, "state")? != job::OPEN {
        return Err(refuse(
            "준공한 프로젝트의 진척, 시간, 예상은 적거나 고치거나 지울 수 없습니다. 먼저 프로젝트를 다시 여십시오.",
        ));
    }
    match closed(tx, job)? {
        Some(day) if date <= day => Err(Error::Invalid(format!(
            "이 프로젝트는 {day}까지의 손익을 이미 기록했습니다. 그 뒤의 날짜로 적으십시오."
        ))),
        _ => Ok(()),
    }
}

/// Writes down the figures at the end of a day that is over, for each element and the whole project. In the name of the
/// user, who has to be in charge.
pub fn record(tx: &mut Tx, job: i64, date: Date, note: &str) -> Res<i64> {
    if !tx.may_record(job::MODEL, job, Access::Update)? {
        return Err(refuse("이 프로젝트의 손익을 기록할 권한이 없습니다."));
    }
    if date >= tx.today() {
        return Err(refuse(
            "'기준일'은 오늘보다 앞이어야 합니다. 하루가 끝나야 그날의 숫자가 정해집니다.",
        ));
    }
    if closed(tx, job)?.is_some_and(|last| date < last) {
        return Err(refuse(
            "더 늦은 날의 기록이 이미 있습니다. 앞의 날은 새로 기록할 수 없습니다.",
        ));
    }
    tx.together(|tx| {
        tx.sudo(|tx| {
            let vals = vals! {
                "job_id" => job,
                "date" => date,
                "by_id" => tx.uid(),
                "made_on" => tx.now(),
                "note" => note,
            };
            let made = tx.create(MODEL, vals)?;
            write_lines(tx, made, job, date)?;
            let seal = fingerprint(tx, made, HEAD, LINES)?;
            tx.set(MODEL, made, "seal", seal)?;
            Ok(made)
        })
    })
}

fn write_lines(tx: &mut Tx, made: i64, job: i64, date: Date) -> Res<()> {
    let step = forecast::step_of(tx, job)?;
    let own = Query::new(field("job_id").eq(job)).archived();
    let mut all = Vec::new();
    for id in tx.page(element::MODEL, &own.clone().order("place, id"))? {
        let below = field("id").child_of(id).and(field("is_leaf").eq(true));
        let mut parts = Vec::new();
        for leaf in tx.page(element::MODEL, &Query::new(below).archived())? {
            parts.push(forecast::forecast(tx, leaf, Some(date), step)?);
        }
        let sum = forecast::together(&parts)?;
        if tx.flag(element::MODEL, id, "is_leaf")? {
            all.push(sum);
        }
        let vals = vals! {
            "snapshot_id" => made,
            "element_id" => id,
            "number" => tx.text(element::MODEL, id, "number")?,
            "name" => tx.text(element::MODEL, id, "name")?,
        };
        write_line(tx, vals, &sum, false)?;
    }
    let vals = vals! { "snapshot_id" => made, "is_total" => true, "name" => "모두" };
    write_line(tx, vals, &forecast::together(&all)?, true)
}

fn write_line(tx: &mut Tx, mut vals: Vals, sum: &forecast::Forecast, is_total: bool) -> Res<()> {
    for (name, value) in cost::told(sum, is_total)? {
        vals.put(name, value);
    }
    tx.create(LINE, vals)?;
    Ok(())
}

fn fixed() -> Error {
    refuse("기록한 손익은 고치거나 지울 수 없습니다. 같은 날로 다시 기록하면 나란히 남습니다.")
}

/// Holds whoever changes it, and the check of all data asks again.
fn check_seal(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let seal = tx.text(MODEL, *id, "seal")?;
        if seal.is_empty() || fingerprint(tx, *id, HEAD, LINES)? != seal {
            return Err(fixed());
        }
    }
    Ok(())
}

/// A record gets its seal once, when it is made.
fn keep_seal(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.is_new(MODEL, *id)? {
            return Err(fixed());
        }
    }
    Ok(())
}

fn keep(_: &mut Tx, _: &[i64]) -> Res<()> {
    Err(fixed())
}

fn line_added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        match tx.link(LINE, *id, "snapshot_id")? {
            Some(own) if tx.is_new(MODEL, own)? => {}
            _ => return Err(fixed()),
        }
    }
    Ok(())
}

fn record_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [job] = ids else {
        return Err(refuse("프로젝트 하나를 고르십시오."));
    };
    if !args.has("date") {
        return Ok(Outcome::Dialog {
            name: "job.record".to_string(),
            args: Vals::new(),
        });
    }
    let made = record(tx, *job, args.date("date")?, &args.text("note"))?;
    Ok(Outcome::open(MODEL, made))
}

pub(crate) fn prefill(tx: &mut Tx, _: &[i64], _: &Vals) -> Res<Vals> {
    Ok(vals! { "date" => last_month(tx.today())? })
}
