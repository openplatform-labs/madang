//! The tree of a project.

use crate::setup::*;
use app_account::entry;
use mbase::Res;
use mkernel::*;

fn numbers(tx: &mut Tx, job: i64) -> Res<Vec<String>> {
    let own = Query::new(field("job_id").eq(job)).order("place");
    let mut told = Vec::new();
    for id in tx.page(ELEMENT, &own)? {
        let number = tx.text(ELEMENT, id, "number")?;
        told.push(format!("{number} {}", tx.text(ELEMENT, id, "name")?));
    }
    Ok(told)
}

fn under(tx: &mut Tx, parent: i64, name: &str) -> Res<i64> {
    let own = part_of(tx, parent, name)?;
    Ok(own)
}

fn part_of(tx: &mut Tx, parent: i64, name: &str) -> Res<i64> {
    let job = tx.link(ELEMENT, parent, "job_id")?;
    let vals = vals! { "name" => name, "job_id" => job, "parent_id" => parent };
    tx.create(ELEMENT, vals)
}

#[test]
fn numbers_follow_the_tree() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let job = job(tx, "설비 납품")?;
        let first = part(tx, job, "제작")?;
        let second = part(tx, job, "설치")?;
        let steel = under(tx, first, "자재")?;
        under(tx, first, "외주")?;
        under(tx, steel, "강판")?;
        let told = ["1 제작", "1.1 자재", "1.1.1 강판", "1.2 외주", "2 설치"];
        assert_eq!(numbers(tx, job)?, told);
        tx.set(ELEMENT, second, "sequence", 1)?;
        let told = ["1 설치", "2 제작", "2.1 자재", "2.1.1 강판", "2.2 외주"];
        assert_eq!(numbers(tx, job)?, told);
        tx.set(ELEMENT, steel, "parent_id", second)?;
        let told = ["1 설치", "1.1 자재", "1.1.1 강판", "2 제작", "2.1 외주"];
        assert_eq!(numbers(tx, job)?, told);
        // No circle, and no other project.
        assert!(
            tx.attempt(|tx| tx.set(ELEMENT, second, "parent_id", steel))
                .is_err()
        );
        let other = self::job(tx, "다른 일")?;
        let there = part(tx, other, "그쪽")?;
        assert!(
            tx.attempt(|tx| tx.set(ELEMENT, there, "parent_id", second))
                .is_err()
        );
        Ok(())
    })?;
    close(db)
}

#[test]
fn an_element_is_the_sum_of_those_below() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (top, shop) = setup(tx)?;
        let (one, two) = (under(tx, top, "자재")?, under(tx, top, "외주")?);
        let work = service(tx, "제작")?;
        buy(tx, shop, one, &[(work, "1", "300")])?;
        let order = buy(tx, shop, two, &[(work, "1", "500")])?;
        let bill = draft(tx, order, "1", TODAY)?;
        entry::post(tx, &[bill])?;
        let row = tx.find(COST, field("element_id").eq(top))?.unwrap();
        assert_eq!(tx.dec(COST, row, "promised")?, dec("300"));
        assert_eq!(tx.dec(COST, row, "spent")?, dec("500"));
        assert_eq!(tx.dec(COST, row, "known")?, dec("800"));
        // Documents stand on the lowest ones only, and those stay the lowest.
        let words = refusal(tx.attempt(|tx| buy(tx, shop, top, &[(work, "1", "1")])));
        assert!(!words.starts_with("not refused"), "{words}");
        let words = refusal(tx.attempt(|tx| under(tx, two, "더 잘게")));
        assert!(
            words.contains("이미 문서, 예산, 진척, 시간, 팀의 일이나 앞뒤 작업이 있어"),
            "{words}"
        );
        assert!(tx.attempt(|tx| tx.delete(ELEMENT, &[two])).is_err());
        Ok(())
    })?;
    close(db)
}
