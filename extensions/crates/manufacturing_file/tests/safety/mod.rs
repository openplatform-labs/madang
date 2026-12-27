//! Negative tests of the documented package and action boundaries.

use super::*;
use mbase::Json;
use std::io::{self, Write};

const PROBES: &str = include_str!("probes.mod");
const JOB: &str = "probes.job";
const CASES: &[&str] = &[
    "실행·호출 한도",
    "잘못된 파일",
    "연쇄 반응",
    "회사·창고 범위",
    "정산 계정",
    "비공개 원가",
    "검토 없는 직접 호출",
    "유효하지 않은 화면 요청",
];

struct Boundary {
    probes: App,
    probe_user: i64,
    job: i64,
    factory: Fixture,
    foreign_user: i64,
    foreign_work: i64,
    wrong_warehouse_work: i64,
    account: Fixture,
    low: Fixture,
    high: Fixture,
    invalid_files: Vec<String>,
}

fn fixture_at_cost(price: i64, text: &str) -> Res<Fixture> {
    setup(open_texts(&[text.to_string()], &[])?, &[(12, price)], 6)
}

fn boundary() -> Res<Boundary> {
    let probes = open_texts(&[PROBES.to_string()], &[])?;
    let probe_user = user(&probes, "limit-tester", &["probes.user"])?;
    let job = probes.run(&Ctx::user(probe_user), |tx| {
        let lines: Vec<Cmd> = (0..16)
            .map(|_| Cmd::Create(vals! { "name" => "입력" }))
            .collect();
        tx.create(JOB, vals! { "name" => "거래 검사", "line_ids" => lines })
    })?;
    let factory = fixture()?;
    let foreign_user = user(&factory.app, "other-company", &[USER])?;
    let (foreign_work, wrong_warehouse_work) = factory.app.run(&Ctx::system(), |tx| {
        let home = tx.xid("base.company")?;
        let currency = reference(tx, "res.company", home, "currency_id")?;
        let company = tx.create(
            "res.company",
            vals! { "name" => "모의 제2 회사", "currency_id" => currency },
        )?;
        let warehouse = warehouse::of_company(tx, company)?;
        tx.write(
            "res.users",
            &[foreign_user],
            vals! { "company_ids" => vec![company], "company_id" => company },
        )?;
        let foreign_work = tx.create(
            WORK,
            vals! { "name" => "제2 회사 지시", "company_id" => company,
            "bom_id" => factory.bom, "warehouse_id" => warehouse },
        )?;
        let wrong = tx.create(
            WORK,
            vals! { "name" => "창고 범위 검사", "company_id" => home,
            "bom_id" => factory.bom, "warehouse_id" => warehouse },
        )?;
        Ok((foreign_work, wrong))
    })?;
    let account = fixture()?;
    account.app.run(&Ctx::system(), |tx| {
        let id = tx.xid(CLEARING_SEED)?;
        tx.set(ACCOUNT, id, "type", "expense")
    })?;
    // Both amounts are known only to the test. The same invalid arithmetic must
    // look the same from the worker's review and confirmation screens.
    let bad_amount = rename_once(PACKAGE, "amount: total))", "amount: total / (1 - 1)))")?;
    let low = fixture_at_cost(123456, &bad_amount)?;
    let high = fixture_at_cost(234567, &bad_amount)?;
    let invalid_files = vec![
        "module".to_string(),
        rename_once(
            PACKAGE,
            "set this.done_date = today",
            "set this.missing_date = today",
        )?,
        rename_once(
            PACKAGE,
            "  uses stock.transfer, stock.cost",
            "  uses stock.transfer",
        )?,
        rename_once(
            PACKAGE,
            "      let total = stock.cost(went)",
            "      set this.name = \"금지\"\n      let total = stock.cost(went)",
        )?,
    ];
    Ok(Boundary {
        probes,
        probe_user,
        job,
        factory,
        foreign_user,
        foreign_work,
        wrong_warehouse_work,
        account,
        low,
        high,
        invalid_files,
    })
}

fn rename_once(text: &str, old: &str, new: &str) -> Res<String> {
    if text.matches(old).count() != 1 {
        return Err(Error::Bug(
            "시험 자료의 변경 위치가 한 곳이어야 합니다.".to_string(),
        ));
    }
    Ok(text.replace(old, new))
}

fn refused<T>(result: Res<T>, messages: &[&str]) -> Res<()> {
    match result {
        Err(error)
            if messages
                .iter()
                .any(|part| error.user_message().contains(part)) =>
        {
            Ok(())
        }
        Err(error) => Err(Error::Bug(format!(
            "예상 밖의 거절: {}",
            error.user_message()
        ))),
        Ok(_) => Err(Error::Bug("거절해야 하는 요청을 허용했습니다.".to_string())),
    }
}

fn review_at(f: &Fixture, who: i64, id: i64) -> Res<Outcome> {
    f.app.run(&Ctx::user(who), |tx| {
        tx.run_action(WORK, REVIEW, &[id], &Vals::new())
    })
}

fn reviewed(f: &Fixture, id: i64, worker: &mut Browser<'_>) -> Res<Vec<Json>> {
    worker.visit(&format!("form/{WORK}/{id}"))?;
    let before = worker.press("main", "run_finish", "action", &[])?;
    if !worker.has("dialog") {
        return Err(Error::Bug(format!("검토 대화상자가 없습니다: {}", f.work)));
    }
    Ok(before)
}

type PublicView = (Vec<Json>, String, String);

fn public_view(f: &Fixture) -> Res<PublicView> {
    let mut worker = Browser::of(&f.app, f.clerk)?;
    let before = reviewed(f, f.work, &mut worker)?;
    let after = worker.press("dialog", "run_finish_confirm", "action", &[])?;
    let mut messages = before;
    messages.extend(after);
    let notice = worker.data("dialog", "/notice").to_string();
    Ok((messages, notice, worker.notice()))
}

fn no_hidden_value(messages: &[Json], notice: &str, toast: &str) -> bool {
    let surface = Json::Arr(messages.to_vec()).to_string();
    let digits: String = [surface.as_str(), notice, toast]
        .join(" ")
        .chars()
        .filter(|c| *c != ',')
        .collect();
    ![
        "123456", "234567", "740736", "1407402", "1481472", "2814804",
    ]
    .iter()
    .any(|amount| digits.contains(amount))
}

fn check_refusal_view(view: &PublicView) -> Res<()> {
    let (messages, notice, toast) = view;
    if !no_hidden_value(messages, notice, toast) {
        return Err(Error::Bug(
            "업무 화면에 비공개 금액이 노출되었습니다.".to_string(),
        ));
    }
    if !notice.contains("숨은 금액에는 0보다 작은 수를 쓰거나 0으로 나눌 수 없습니다.")
    {
        return Err(Error::Bug("비공개 계산 거절 문구가 다릅니다.".to_string()));
    }
    Ok(())
}

impl Boundary {
    fn applications(&self, kind: usize) -> Vec<&App> {
        match kind {
            0 | 2 => vec![&self.probes],
            4 => vec![&self.account.app],
            5 => vec![&self.low.app, &self.high.app],
            _ => vec![&self.factory.app],
        }
    }

    fn request(&self, kind: usize, round: usize, expected: &PublicView) -> Res<()> {
        match kind {
            0 => {
                let action = if round.checked_rem(2) == Some(0) {
                    "steps"
                } else {
                    "calls"
                };
                refused(
                    self.probes.run(&Ctx::user(self.probe_user), |tx| {
                        tx.run_action(JOB, action, &[self.job], &Vals::new())
                    }),
                    &["한도를 넘었습니다"],
                )
            }
            1 => {
                let index = round
                    .checked_rem(self.invalid_files.len())
                    .ok_or(Error::Overflow)?;
                let text = need(self.invalid_files.get(index), "잘못된 파일")?;
                let names = standard::names_of(standard::MODULES)?;
                let base = Base {
                    modules: standard::MODULES,
                    names: &names,
                };
                match declare::load(&base, std::slice::from_ref(text)) {
                    Err(messages) if !messages.is_empty() => Ok(()),
                    _ => Err(Error::Bug(
                        "잘못된 파일이 진단 없이 통과했습니다.".to_string(),
                    )),
                }
            }
            2 => match self.probes.run(&Ctx::user(self.probe_user), |tx| {
                tx.write(
                    JOB,
                    &[self.job],
                    vals! { "armed" => true, "first_count" => 1 },
                )
            }) {
                Err(Error::Bug(reason)) if reason.contains("without end") => Ok(()),
                result => refused(result, &["한도를 넘었습니다"]),
            },
            3 => match round.checked_rem(3) {
                Some(0) => refused(
                    review_at(&self.factory, self.foreign_user, self.factory.work),
                    &["작업 지시 레코드를 볼 권한이 없습니다."],
                ),
                Some(1) => refused(
                    review_at(&self.factory, self.factory.clerk, self.foreign_work),
                    &["작업 지시 레코드를 볼 권한이 없습니다."],
                ),
                _ => {
                    let id = self.wrong_warehouse_work;
                    match review_at(&self.factory, self.factory.clerk, id) {
                        Ok(Outcome::Dialog { args, .. }) => refused(
                            self.factory.app.run(&Ctx::user(self.factory.clerk), |tx| {
                                tx.run_action(WORK, FINISH, &[id], &args)
                            }),
                            &["창고 레코드를 볼 권한이 없습니다."],
                        ),
                        result => refused(result, &["창고 레코드를 볼 권한이 없습니다."]),
                    }
                }
            },
            4 => refused(
                finish(&self.account, &review(&self.account)?),
                &["'제조 정산 계정'에 여기에서 고를 수 없는 것이 있습니다."],
            ),
            5 => {
                let f = if round.checked_rem(2) == Some(0) {
                    &self.low
                } else {
                    &self.high
                };
                let observed = public_view(f)?;
                check_refusal_view(&observed)?;
                if &observed != expected {
                    return Err(Error::Bug(
                        "원가만 다른 자료에서 작업자 화면 응답이 달랐습니다.".to_string(),
                    ));
                }
                Ok(())
            }
            6 => refused(
                finish(&self.factory, &Vals::new()),
                &["먼저 내용을 확인하십시오."],
            ),
            7 => {
                let f = &self.factory;
                let mut browser = Browser::of(&f.app, f.clerk)?;
                reviewed(f, f.work, &mut browser)?;
                let unanswered = Json::obj(vec![
                    ("here", Json::from(format!("form/{WORK}/{}", f.work))),
                    ("dialog", Json::from("없는 검토 번호")),
                    ("action", Json::from(FINISH)),
                ]);
                let result = Json::Arr(browser.act("dialog.submit", unanswered)?).to_string();
                if result.contains("오래되었습니다") {
                    Ok(())
                } else {
                    Err(Error::Bug(
                        "존재하지 않는 검토 요청의 거절 응답이 없습니다.".to_string(),
                    ))
                }
            }
            _ => Err(Error::Bug("알 수 없는 시험 분류".to_string())),
        }
    }
}

#[derive(Default)]
struct ResultCount {
    total: usize,
    passed: usize,
    changed: usize,
    first_problem: Option<String>,
}

fn request_order() -> Res<Vec<usize>> {
    let mut order = Vec::new();
    for _ in 0..125 {
        order.extend(0..CASES.len());
    }
    let mut seed = 0x4d41_4441_usize;
    for end in (1..order.len()).rev() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let span = end.checked_add(1).ok_or(Error::Overflow)?;
        let index = seed.checked_rem(span).ok_or(Error::Overflow)?;
        order.swap(end, index);
    }
    Ok(order)
}

#[test]
fn one_thousand_rejections_leave_the_office_usable() -> Res<()> {
    let fixture = boundary()?;
    let before_reference = dump(&fixture.low.app)?;
    let expected = public_view(&fixture.low)?;
    check_refusal_view(&expected)?;
    assert_eq!(dump(&fixture.low.app)?, before_reference);
    let mut counts: Vec<ResultCount> = (0..CASES.len()).map(|_| ResultCount::default()).collect();
    for kind in request_order()? {
        let count = counts
            .get_mut(kind)
            .ok_or_else(|| Error::Bug("분류 번호".to_string()))?;
        let apps = fixture.applications(kind);
        let before: Vec<String> = apps.iter().map(|app| dump(app)).collect::<Res<_>>()?;
        let result = fixture.request(kind, count.total, &expected);
        let after: Vec<String> = apps.iter().map(|app| dump(app)).collect::<Res<_>>()?;
        count.total = count.total.saturating_add(1);
        if before != after {
            count.changed = count.changed.saturating_add(1);
        }
        if let Err(error) = result {
            if count.first_problem.is_none() {
                count.first_problem = Some(error.user_message());
            }
        } else if before == after {
            count.passed = count.passed.saturating_add(1);
        }
    }
    let mut passed = 0usize;
    let mut total = 0usize;
    for (label, count) in CASES.iter().zip(&counts) {
        let note = count.first_problem.as_deref().unwrap_or("");
        writeln!(
            io::stderr(),
            "{label}: {}/{} 통과, 자료 변경 {}건 {note}",
            count.passed,
            count.total,
            count.changed
        )?;
        passed = passed.saturating_add(count.passed);
        total = total.saturating_add(count.total);
    }
    assert_eq!(total, 1000);
    assert_eq!(passed, total);
    for app in [
        &fixture.factory.app,
        &fixture.account.app,
        &fixture.low.app,
        &fixture.high.app,
    ] {
        app.run(&Ctx::system(), check::invariants)?;
    }
    Ok(())
}
