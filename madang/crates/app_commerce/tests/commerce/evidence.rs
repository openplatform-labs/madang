//! What was agreed on can't be changed without somebody finding it, and nothing that is done as it should be looks like it.

use crate::setup::*;
use app_account::{entry, term};
use app_base::{partner, pricelist, product, unit};
use app_commerce::evidence::{self, check, sign, watch};
use app_commerce::{desk, key, mark};
use app_sale::{billing, line, order};
use app_stock::{complete, transfer};
use mbase::crypto::{sha256, to_base64url, to_hex};
use mbase::{Error, Json, Res};
use mkernel::*;

struct Proof {
    shop: Shop,
    watch: i64,
    /// The program that keeps the hashes.
    keeper: i64,
}

fn proof() -> Res<Proof> {
    let mut shop = Shop::new()?;
    let (watch, keeper) = shop.work(|tx| {
        let managers = group(tx, app_crm::MANAGER)?;
        let boss = tx.create(
            "res.users",
            vals! { "name" => "팀장", "login" => "boss", "group_ids" => vec![managers] },
        )?;
        let watch = tx.create(watch::MODEL, vals! { "person_id" => boss })?;
        tx.run_action(watch::MODEL, "start", &[watch], &Vals::new())?;
        let task = tx.find("ir.task", field("name").eq("serve/evidence"))?;
        let vals = vals! { "name" => "증거", "task_ids" => vec![task.unwrap()] };
        Ok((watch, tx.create("ir.connection", vals)?))
    })?;
    let bolt = shop.bolt;
    shop.work(|tx| give(tx, bolt, "500"))?;
    Ok(Proof {
        shop,
        watch,
        keeper,
    })
}

impl Proof {
    fn check(&mut self) -> Res<check::Report> {
        let watch = self.watch;
        self.shop.work(|tx| {
            let company = tx.link(watch::MODEL, watch, "company_id")?.unwrap();
            check::company(tx, company)
        })
    }

    fn is_right(&mut self, when: &str) -> Res<()> {
        let report = self.check()?;
        let found = self.found()?;
        assert!(
            report.troubles == 0 && found.is_empty(),
            "{when}: {found:?}"
        );
        Ok(())
    }

    /// What is open now.
    fn found(&mut self) -> Res<Vec<String>> {
        self.shop.work(|tx| {
            let mut all = Vec::new();
            for id in tx.search(evidence::TROUBLE, field("state").ne("over"))? {
                let what = tx.text(evidence::TROUBLE, id, "what")?;
                let about = tx.text(evidence::TROUBLE, id, "about")?;
                let detail = tx.text(evidence::TROUBLE, id, "detail")?;
                all.push(format!("{what} {about} {detail}"));
            }
            Ok(all)
        })
    }

    /// All evidence from the first to the last, as kind, edition and reason.
    fn chain(&mut self) -> Res<Vec<(i64, String)>> {
        self.shop.work(|tx| {
            let mut all = Vec::new();
            let query = Query::new(Domain::All).order("no");
            for id in tx.page(evidence::MODEL, &query)? {
                let kind = tx.text(evidence::MODEL, id, "kind")?;
                let edition = tx.int(evidence::MODEL, id, "edition")?;
                let reason = tx.text(evidence::MODEL, id, "reason")?;
                all.push((id, format!("{kind} {edition} {reason}").trim().to_string()));
            }
            Ok(all)
        })
    }

    fn ask_keeper(&mut self, what: &str, body: &str) -> Res<Json> {
        let (keeper, body) = (self.keeper, Json::parse(body)?);
        let ctx = self.shop.work(|tx| {
            let token = tx.new_token(keeper)?;
            Ok(tx.connected(keeper, &token)?.unwrap())
        })?;
        self.shop
            .db
            .run(&ctx, |tx| tx.serve(keeper, "evidence", what, &body))
    }

    /// An order of a customer with its goods and its invoice.
    fn deal(&mut self) -> Res<(i64, i64, i64)> {
        let (gap, mark) = (self.shop.gap.clone(), self.shop.mark.clone());
        self.shop.order(&gap, &mark, 120)?;
        let order = self.shop.work(|tx| {
            let all = tx.search(order::MODEL, Domain::All)?;
            let order = *all.iter().max().unwrap();
            order::confirm(tx, order)?;
            Ok(order)
        })?;
        let out = self.shop.work(|tx| {
            let out = tx.find(transfer::MODEL, field("sale_id").eq(order))?;
            let (out, today) = (out.unwrap(), tx.today());
            complete::complete(tx, out, today)?;
            Ok(out)
        })?;
        let bill = self.shop.work(|tx| {
            let due = billing::due(tx, order)?;
            let bill = billing::create(tx, &[due])?;
            entry::post(tx, &bill)?;
            Ok(bill[0])
        })?;
        Ok((order, out, bill))
    }

    fn mark(&mut self, model: &str, id: i64) -> Res<String> {
        self.shop.work(|tx| mark::of(tx, model, id))
    }

    fn rows(&mut self, side: &Side, order: i64) -> Res<Vec<Json>> {
        let body = format!(r#"{{"order":"{}"}}"#, self.mark(order::MODEL, order)?);
        let told = self.shop.ask(side, "evidence", &body)?;
        Ok(told.arr("rows")?.to_vec())
    }
}

fn of_mark(mark: &str) -> String {
    format!(r#"{{"mark":"{mark}"}}"#)
}

#[test]
fn a_deal_leaves_its_evidence_and_nobody_reads_our_secrets_in_it() -> Res<()> {
    let mut it = proof()?;
    let gap = it.shop.gap.clone();
    let (order, out, bill) = it.deal()?;
    let kinds: Vec<String> = it.chain()?.into_iter().map(|(_, it)| it).collect();
    assert_eq!(kinds, ["quote 1", "order 1", "invoice 1"]);
    let body = of_mark(&it.mark(transfer::MODEL, out)?);
    let told = it.shop.ask(&gap, "shipments/receive", &body)?;
    assert_eq!(
        told.path("/evidence/agreement").unwrap().as_str(),
        Some("click")
    );
    // A second time it is the same one.
    let again = it.shop.ask(&gap, "shipments/receive", &body)?;
    assert_eq!(told, again);
    let rows = it.rows(&gap, order)?;
    let kinds: Vec<&str> = rows.iter().map(|it| it.str("kind").unwrap()).collect();
    assert_eq!(
        kinds,
        ["고객이 수락한 것", "확정한 주문", "청구서", "납품 확인"]
    );
    let body = format!(r#"{{"order":"{}"}}"#, it.mark(order::MODEL, order)?);
    let file = it.shop.ask(&gap, "evidence/file", &body)?.to_string();
    for word in [SECRET, "구매자", "gap@example.com", "을회사"] {
        assert!(!file.contains(word), "{word}");
    }
    assert!(file.contains("갑회사") && file.contains("볼트"), "{file}");
    // Each has the hash of the one before, and the order that of what the customer has said yes to.
    let (texts, hashes) = it.shop.work(|tx| {
        let (mut texts, mut hashes) = (Vec::new(), Vec::new());
        for id in tx.page(evidence::MODEL, &Query::new(Domain::All).order("no"))? {
            let text = tx.text(evidence::MODEL, id, "text")?;
            hashes.push(to_hex(&sha256(text.as_bytes())));
            assert_eq!(hashes.last(), Some(&tx.text(evidence::MODEL, id, "hash")?));
            texts.push(Json::parse(&text)?);
        }
        Ok((texts, hashes))
    })?;
    assert_eq!(texts[0].get("previous"), Some(&Json::Null));
    for (one, before) in texts.iter().skip(1).zip(&hashes) {
        assert_eq!(one.str("previous")?, before);
        assert_eq!(one.arr("deal")?[0].as_str(), Some(before.as_str()));
    }
    assert_eq!(
        texts[1].path("/document/total").unwrap().as_str(),
        Some("105600")
    );
    assert_eq!(
        texts[2].path("/document/state").unwrap().as_str(),
        Some("posted")
    );
    it.is_right("after a deal")?;
    let report = it.check()?;
    assert_eq!((report.evidence, report.documents), (4, 3));
    // And nobody of us changes one or throws it away.
    let (first, _) = it.chain()?[0].clone();
    let changed = it
        .shop
        .work(|tx| tx.set(evidence::MODEL, first, "text", "x"));
    assert!(matches!(changed, Err(Error::Invalid(_))), "{changed:?}");
    assert!(
        it.shop
            .work(|tx| tx.delete(evidence::MODEL, &[first]))
            .is_err()
    );
    assert!(bill > 0);
    it.shop.end()
}

#[test]
fn nobody_sees_the_evidence_of_another() -> Res<()> {
    let mut it = proof()?;
    let (gap, eul) = (it.shop.gap.clone(), it.shop.eul.clone());
    let (order, out, _) = it.deal()?;
    let first = it.rows(&gap, order)?[0].str("mark")?.to_string();
    let hash = it.shop.ask(&gap, "evidence/one", &of_mark(&first))?;
    let hash = hash.str("hash")?.to_string();
    let order = format!(r#"{{"order":"{}"}}"#, it.mark(order::MODEL, order)?);
    let out = of_mark(&it.mark(transfer::MODEL, out)?);
    let sign = format!(r#"{{"mark":"{first}","hash":"{hash}"}}"#);
    let nowhere = of_mark(&"0".repeat(32));
    for (path, body) in [
        ("evidence", order.clone()),
        ("evidence/file", order.clone()),
        ("evidence/one", of_mark(&first)),
        ("evidence/sign", sign.clone()),
        ("shipments/receive", out.clone()),
        ("keys/end", nowhere.clone()),
    ] {
        let told = said(&it.shop.ask(&eul, path, &body));
        assert_eq!(
            told,
            said(&it.shop.ask(&eul, "evidence/one", &nowhere)),
            "{path}"
        );
    }
    // Who only looks doesn't say yes, and who sees no prices sees none here either.
    let member = gap.member;
    it.shop
        .work(|tx| tx.set("commerce.member", member, "role", "viewer"))?;
    assert!(it.shop.ask(&gap, "evidence", &order).is_ok());
    for (path, body) in [("evidence/sign", &sign), ("shipments/receive", &out)] {
        assert!(
            said(&it.shop.ask(&gap, path, body)).starts_with("403"),
            "{path}"
        );
    }
    it.shop
        .work(|tx| tx.set("commerce.member", member, "sees_prices", false))?;
    for path in ["evidence", "evidence/file"] {
        assert!(
            said(&it.shop.ask(&gap, path, &order)).starts_with("403"),
            "{path}"
        );
    }
    it.shop.end()
}

#[test]
fn what_changes_as_it_should_is_no_alarm() -> Res<()> {
    let mut it = proof()?;
    let (gap, bolt) = (it.shop.gap.clone(), it.shop.bolt);
    let (order, _, bill) = it.deal()?;
    it.is_right("a deal")?;
    let before = it.chain()?.len();
    // Names and addresses become others, and things are put away.
    it.shop.work(|tx| {
        tx.set(partner::MODEL, gap.customer, "name", "갑산업")?;
        tx.set(partner::MODEL, gap.customer, "street", "새길 9")?;
        tx.set(partner::MODEL, gap.person, "name", "다른 사람")?;
        tx.set(product::MODEL, bolt, "name", "육각 볼트")?;
        tx.set(product::MODEL, bolt, "list_price", 5000)?;
        for (model, name) in [
            (unit::MODEL, "name"),
            (term::MODEL, "name"),
            (pricelist::MODEL, "name"),
        ] {
            for id in tx.search(model, Domain::All)? {
                let was = tx.text(model, id, name)?;
                tx.set(model, id, name, format!("{was} 새"))?;
            }
        }
        Ok(())
    })?;
    it.is_right("other names")?;
    assert_eq!(it.chain()?.len(), before);
    // The note is for the customer, so another one is another edition.
    it.shop
        .work(|tx| tx.set(order::MODEL, order, "note", "문 앞에"))?;
    it.is_right("a note")?;
    // Two writes are one change, and one that is taken back is none.
    it.shop.work(|tx| {
        tx.set(order::MODEL, order, "customer_ref", "PO-1")?;
        tx.set(order::MODEL, order, "customer_ref", "PO-2")
    })?;
    it.is_right("a number of the customer")?;
    it.shop.work(|tx| {
        tx.set(order::MODEL, order, "user_id", Value::Null)?;
        order::lock(tx, order)?;
        order::unlock(tx, order)
    })?;
    let now: Vec<String> = it.chain()?.into_iter().map(|(_, it)| it).collect();
    assert_eq!(
        now[before..],
        ["order 2 바뀐 것: 할 말", "order 3 바뀐 것: 고객의 번호"]
    );
    // The invoice goes back to a draft, gets another day and is posted again.
    it.shop.work(|tx| {
        tx.run_action(entry::MODEL, "reset", &[bill], &Vals::new())?;
        Ok(())
    })?;
    it.is_right("a draft again")?;
    it.shop.work(|tx| {
        tx.set(entry::MODEL, bill, "ref", "다시")?;
        entry::post(tx, &[bill])
    })?;
    it.is_right("posted again")?;
    let now: Vec<String> = it.chain()?.into_iter().map(|(_, it)| it).collect();
    assert_eq!(
        now[before + 2..],
        ["invoice 2 초안으로 되돌림", "invoice 3 다시 확정"]
    );
    // An order of ours that is given up, and one that never was any.
    let (person, seller) = (gap.person, it.shop.seller);
    it.shop.work(|tx| {
        let work = vals! { "name" => "조립", "type" => "service", "list_price" => 10 };
        let work = tx.create(product::MODEL, work)?;
        let lines = || vec![Cmd::Create(vals! { "product_id" => work, "quantity" => 2 })];
        let made = tx.create(
            order::MODEL,
            vals! { "partner_id" => person, "user_id" => seller, "line_ids" => lines() },
        )?;
        tx.create(
            order::MODEL,
            vals! { "partner_id" => person, "user_id" => seller, "line_ids" => lines() },
        )?;
        order::confirm(tx, made)
    })?;
    let made = it.shop.work(|tx| {
        let query = Query::new(field("state").eq("confirmed")).order("id desc");
        Ok(tx.page(order::MODEL, &query)?[0])
    })?;
    it.shop.work(|tx| {
        let first = tx.links(order::MODEL, made, "line_ids")?[0];
        tx.set(line::MODEL, first, "quantity", 3)
    })?;
    it.is_right("another quantity")?;
    it.shop.work(|tx| order::cancel(tx, made))?;
    it.is_right("cancelled")?;
    it.shop.work(|tx| order::reset(tx, made))?;
    it.is_right("a quotation again")?;
    it.shop.work(|tx| tx.delete(order::MODEL, &[made]))?;
    it.is_right("deleted")?;
    let now: Vec<String> = it.chain()?.into_iter().map(|(_, it)| it).collect();
    assert_eq!(
        now[before + 4..],
        [
            "order 1",
            "order 2 바뀐 것: 품목, 공급가액, 세액, 합계",
            "order 3 취소",
            "order 4 초안으로 되돌림",
            "order 5 지움",
        ]
    );
    it.shop.end()
}

#[test]
fn whoever_changes_a_document_past_us_is_found() -> Res<()> {
    let mut it = proof()?;
    let (order, out, bill) = it.deal()?;
    let gap = it.shop.gap.clone();
    let body = of_mark(&it.mark(transfer::MODEL, out)?);
    it.shop.ask(&gap, "shipments/receive", &body)?;
    it.is_right("before")?;
    let (item, billed, moved) = it.shop.work(|tx| {
        let item = tx.links(order::MODEL, order, "line_ids")?[0];
        let billed = tx.links(entry::MODEL, bill, "item_ids")?[0];
        Ok((item, billed, tx.links(transfer::MODEL, out, "move_ids")?[0]))
    })?;
    let forged: Vec<(&str, i64, &str, Value, &str)> = vec![
        (line::MODEL, item, "unit_price", dec("999").into(), "품목"),
        (line::MODEL, item, "quantity", dec("121").into(), "품목"),
        (order::MODEL, order, "total", dec("1").into(), "합계"),
        (
            order::MODEL,
            order,
            "customer_ref",
            "X".into(),
            "고객의 번호",
        ),
        (order::MODEL, order, "state", "cancelled".into(), "상태"),
        (entry::LINE, billed, "name", "다른 것".into(), "품목"),
        (entry::MODEL, bill, "state", "draft".into(), "상태"),
        ("stock.move", moved, "done", dec("7").into(), "품목"),
    ];
    for (model, id, name, value, says) in forged {
        let was = it.shop.work(|tx| tx.get(model, id, name))?;
        it.shop.db.forge(model, id, name, value)?;
        assert_eq!(it.check()?.troubles, 1, "{model} {name}");
        let found = it.found()?;
        assert!(
            found[0].starts_with("document") && found[0].contains(says),
            "{found:?}"
        );
        // Seen twice it is still one.
        it.check()?;
        assert_eq!(it.found()?.len(), 1);
        it.shop.db.forge(model, id, name, was)?;
        it.is_right(name)?;
    }
    // The person has got something to do for each.
    let count = it
        .shop
        .work(|tx| tx.count("mail.activity", field("model").eq(evidence::TROUBLE)))?;
    assert_eq!(count, 8);
    Ok(())
}

type Forge = fn(&mut Proof, &[i64]) -> Res<()>;

#[test]
fn whoever_changes_the_evidence_is_found() -> Res<()> {
    let forge: [(&str, Forge); 7] = [
        ("text", |it, ids| {
            it.shop.db.forge(evidence::MODEL, ids[1], "text", "{}")
        }),
        ("text", |it, ids| {
            it.shop.db.forge(evidence::MODEL, ids[1], "reason", "x")
        }),
        ("text", |it, ids| {
            it.shop.db.forge(evidence::MODEL, ids[1], "hash", "00")
        }),
        ("chain", |it, ids| {
            it.shop.db.forge(evidence::MODEL, ids[1], "hash", "00")
        }),
        ("gap", |it, ids| {
            it.shop.db.forge_gone(evidence::MODEL, ids[1])
        }),
        ("gap", |it, ids| {
            it.shop.db.forge_gone(evidence::MODEL, ids[2])
        }),
        ("missing", |it, ids| {
            for id in ids {
                it.shop.db.forge_gone(evidence::MODEL, *id)?;
            }
            Ok(())
        }),
    ];
    for (place, (what, forge)) in forge.into_iter().enumerate() {
        let mut it = proof()?;
        it.deal()?;
        let ids: Vec<i64> = it.chain()?.into_iter().map(|(id, _)| id).collect();
        forge(&mut it, &ids)?;
        it.check()?;
        let found = it.found()?;
        assert!(
            found.iter().any(|it| it.starts_with(what)),
            "{place}: {found:?}"
        );
    }
    Ok(())
}

/// Changes the order and its invoice and makes all evidence after that again, as somebody would who knows how it is made.
fn rewrite(it: &mut Proof, order: i64) -> Res<()> {
    let item = it
        .shop
        .work(|tx| Ok(tx.links(order::MODEL, order, "line_ids")?[0]))?;
    it.shop
        .db
        .forge(line::MODEL, item, "quantity", dec("121"))?;
    let mut changed: Vec<(String, String)> = Vec::new();
    for (id, _) in it.chain()? {
        let kind = it.shop.work(|tx| tx.text(evidence::MODEL, id, "kind"))?;
        let mut text = it.shop.work(|tx| tx.text(evidence::MODEL, id, "text"))?;
        let was = to_hex(&sha256(text.as_bytes()));
        if kind == "order" || kind == "quote" {
            text = text.replace(r#""quantity":"120""#, r#""quantity":"121""#);
        }
        for (old, new) in &changed {
            text = text.replace(old, new);
        }
        let now = to_hex(&sha256(text.as_bytes()));
        it.shop.db.forge(evidence::MODEL, id, "text", text)?;
        it.shop.db.forge(evidence::MODEL, id, "hash", now.clone())?;
        changed.push((was, now));
    }
    let head = it
        .shop
        .work(|tx| tx.find("commerce.head", Domain::All))?
        .unwrap();
    let last = changed.last().unwrap().1.clone();
    it.shop.db.forge("commerce.head", head, "last_hash", last)?;
    assert!(changed.iter().all(|(was, now)| was != now));
    Ok(())
}

#[test]
fn only_what_is_kept_elsewhere_finds_whoever_makes_everything_again() -> Res<()> {
    let mut it = proof()?;
    let gap = it.shop.gap.clone();
    let (order, _, _) = it.deal()?;
    let body = format!(r#"{{"order":"{}"}}"#, it.mark(order::MODEL, order)?);
    let kept = it.shop.ask(&gap, "evidence/file", &body)?;
    let first = it.ask_keeper("take", r#"{"after":0}"#)?;
    let heads = first.arr("heads")?;
    assert_eq!(heads.len(), 3);
    let last = heads[2].str("hash")?.to_string();
    it.ask_keeper("same", r#"{"no":3}"#)?;
    assert_eq!(it.ask_keeper("take", r#"{"after":3}"#)?.str("here")?, last);

    rewrite(&mut it, order)?;
    // Here everything fits, which is why it isn't enough to look here.
    assert_eq!(it.check()?.troubles, 0, "{:?}", it.found()?);
    let now = it.ask_keeper("take", r#"{"after":3}"#)?;
    assert_ne!(now.str("here")?, last);
    it.ask_keeper("differs", r#"{"no":3}"#)?;
    let found = it.found()?;
    assert!(
        found.len() == 1 && found[0].starts_with("kept 3번"),
        "{found:?}"
    );
    // And so does the customer: the same number has another hash.
    let other = it.shop.ask(&gap, "evidence/file", &body)?;
    let of = |file: &Json, place: usize| -> Option<(i64, String)> {
        let one = file.path(&format!("/file/evidence/{place}"))?;
        let text = Json::parse(one.str("text").ok()?).ok()?;
        Some((text.int("no").ok()?, one.str("hash").ok()?.to_string()))
    };
    for place in 0..3 {
        let (was, now) = (of(&kept, place).unwrap(), of(&other, place).unwrap());
        assert!(was.0 == now.0 && was.1 != now.1);
    }
    // Once the program says that it is the same again, it is over.
    it.ask_keeper("same", r#"{"no":3}"#)?;
    it.is_right("accepted")
}

#[test]
fn a_company_begins_with_what_it_has_and_others_keep_nothing() -> Res<()> {
    let mut shop = Shop::new()?;
    let (gap, mark, bolt) = (shop.gap.clone(), shop.mark.clone(), shop.bolt);
    shop.work(|tx| give(tx, bolt, "500"))?;
    shop.order(&gap, &mark, 10)?;
    shop.work(|tx| {
        let order = tx.search(order::MODEL, Domain::All)?[0];
        order::confirm(tx, order)
    })?;
    assert_eq!(shop.work(|tx| tx.count(evidence::MODEL, Domain::All))?, 0);
    assert!(shop.work(check::all)?.is_empty());
    let keys = shop.ask(&gap, "keys", "{}")?;
    assert_eq!(keys.get("on").and_then(Json::as_bool), Some(false));
    let watch = shop.work(|tx| tx.create(watch::MODEL, vals! {}))?;
    shop.work(|tx| {
        tx.run_action(watch::MODEL, "start", &[watch], &Vals::new())
            .map(|_| ())
    })?;
    shop.work(|tx| {
        let first = tx.search(evidence::MODEL, Domain::All)?;
        assert_eq!(first.len(), 1);
        let reason = tx.text(evidence::MODEL, first[0], "reason")?;
        assert!(reason.contains("남기기 전에"), "{reason}");
        let reports = check::all(tx)?;
        assert_eq!((reports.len(), reports[0].troubles), (1, 0));
        Ok(())
    })?;
    assert!(shop.work(|tx| tx.delete(watch::MODEL, &[watch])).is_err());
    shop.end()
}

/// What a device would give for this hash.
fn device(place: &str, origin: &str, hash: &str, bits: u8) -> String {
    let mut told = sha256(place.as_bytes()).to_vec();
    told.extend([bits, 0, 0, 0, 1]);
    let challenge = to_base64url(&mbase::crypto::from_hex(hash).unwrap());
    let client = format!(
        r#"{{"type":"webauthn.get","challenge":"{challenge}","origin":"{origin}","crossOrigin":false}}"#
    );
    format!(
        r#""credential":"abc","device":"{}","client":"{}","signature":"c2ln""#,
        to_base64url(&told),
        to_base64url(client.as_bytes())
    )
}

#[test]
fn a_key_signs_what_was_read_and_nothing_else() -> Res<()> {
    let mut it = proof()?;
    let (gap, channel) = (it.shop.gap.clone(), it.shop.channel);
    let (order, _, _) = it.deal()?;
    let claim = Json::parse(
        r#"{"algorithm":"ES256","public":"cHVibGlj","credential":"abc","place":"shop.example.com"}"#,
    )?;
    it.shop
        .db
        .run(&gap.ctx, |tx| desk::new_key(tx, channel, &claim))?;
    let chain = it.chain()?;
    assert_eq!(chain.last().unwrap().1, "key 1");
    it.is_right("a key")?;
    let count = it
        .shop
        .work(|tx| tx.count("mail.activity", field("model").eq(key::MODEL)))?;
    assert_eq!(count, 1);
    let rows = it.rows(&gap, order)?;
    let (mark, invoice) = (rows[1].str("mark")?, rows[2].str("mark")?);
    let one = it.shop.ask(&gap, "evidence/one", &of_mark(mark))?;
    let hash = one.str("hash")?;
    assert_eq!(hash, to_hex(&sha256(one.str("text")?.as_bytes())));
    let here = "https://shop.example.com:8443";
    let body =
        |mark: &str, signed: &str| format!(r#"{{"mark":"{mark}","hash":"{hash}",{signed}}}"#);
    let other = "0".repeat(64);
    for (why, signed) in [
        ("another hash", device("shop.example.com", here, &other, 5)),
        ("another place", device("evil.example.com", here, hash, 5)),
        (
            "another page",
            device("shop.example.com", "https://evil.example", hash, 5),
        ),
        (
            "a page that ends like it",
            device("shop.example.com", "https://xshop.example.com", hash, 5),
        ),
        ("nobody there", device("shop.example.com", here, hash, 4)),
        ("not made sure", device("shop.example.com", here, hash, 1)),
        (
            "another key",
            device("shop.example.com", here, hash, 5).replace("abc", "abd"),
        ),
    ] {
        let told = said(&it.shop.ask(&gap, "evidence/sign", &body(mark, &signed)));
        assert!(told.starts_with("422"), "{why}: {told}");
    }
    let good = device("shop.example.com", here, hash, 5);
    // It is not for invoices, and what they have read has to be what there is.
    let told = said(&it.shop.ask(&gap, "evidence/sign", &body(invoice, &good)));
    assert!(told.starts_with("409"), "{told}");
    let told = it.shop.ask(&gap, "evidence/sign", &body(mark, &good))?;
    assert_eq!(
        told.path("/evidence/agreement").unwrap().as_str(),
        Some("waiting")
    );
    let waiting = it.ask_keeper("take", r#"{"after":0}"#)?;
    let waiting = waiting.arr("signatures")?;
    assert_eq!(waiting.len(), 1);
    let id = waiting[0].int("id")?;
    it.ask_keeper(
        "done",
        &format!(r#"{{"checked":[{{"id":{id},"good":true}}]}}"#),
    )?;
    let told = it.shop.ask(&gap, "evidence/one", &of_mark(mark))?;
    assert_eq!(
        told.path("/evidence/agreement").unwrap().as_str(),
        Some("good")
    );
    // Another edition has to be read and signed again.
    it.shop
        .work(|tx| tx.set(order::MODEL, order, "note", "문 앞에"))?;
    let rows = it.rows(&gap, order)?;
    let last = rows.last().unwrap();
    assert_eq!(last.str("agreement")?, "again");
    let told = said(&it.shop.ask(&gap, "evidence/sign", &body(mark, &good)));
    assert!(told.starts_with("409"), "{told}");
    // One that doesn't fit is found, and says so.
    let last = last.str("mark")?.to_string();
    let hash = it.shop.ask(&gap, "evidence/one", &of_mark(&last))?;
    let hash = hash.str("hash")?;
    let signed = device("shop.example.com", here, hash, 5);
    let body = format!(r#"{{"mark":"{last}","hash":"{hash}",{signed}}}"#);
    it.shop.ask(&gap, "evidence/sign", &body)?;
    let waiting = it.ask_keeper("take", r#"{"after":0}"#)?;
    let id = waiting.arr("signatures")?[0].int("id")?;
    it.ask_keeper(
        "done",
        &format!(r#"{{"checked":[{{"id":{id},"good":false}}]}}"#),
    )?;
    assert_eq!(
        it.rows(&gap, order)?.last().unwrap().str("agreement")?,
        "bad"
    );
    assert!(it.found()?[0].starts_with("signature"));
    // A key that isn't used any more signs nothing, and its end is in the chain.
    let keys = it.shop.ask(&gap, "keys", "{}")?;
    let own = keys.arr("rows")?[0].str("mark")?.to_string();
    it.shop.ask(&gap, "keys/end", &of_mark(&own))?;
    assert_eq!(it.chain()?.last().unwrap().1, "key 2 쓰지 않기로 함");
    assert!(said(&it.shop.ask(&gap, "evidence/sign", &body)).starts_with("422"));
    let none = it
        .shop
        .work(|tx| tx.count(sign::MODEL, field("state").eq("waiting")))?;
    assert_eq!(none, 0);
    Ok(())
}

#[test]
fn our_program_signs_each_once_and_only_what_is_there() -> Res<()> {
    let mut it = proof()?;
    it.deal()?;
    let heads = it.ask_keeper("take", r#"{"after":0}"#)?;
    let hash = heads.arr("heads")?[0].str("hash")?.to_string();
    let own = it.ask_keeper("key", r#"{"algorithm":"ES256","public":"b3Vycw"}"#)?;
    let print = own.str("print")?.to_string();
    let again = it.ask_keeper("key", r#"{"algorithm":"ES256","public":"b3Vycw"}"#)?;
    assert_eq!(own, again);
    let done = |print: &str, hash: &str| {
        format!(r#"{{"print":"{print}","signed":[{{"no":1,"hash":"{hash}","signature":"c2ln"}}]}}"#)
    };
    assert!(it.ask_keeper("done", &done("00", &hash)).is_err());
    assert!(it.ask_keeper("done", &done(&print, "00")).is_err());
    for _ in 0..2 {
        it.ask_keeper("done", &done(&print, &hash))?;
    }
    assert_eq!(
        it.shop
            .work(|tx| tx.count(sign::MODEL, field("owner").eq("seller")))?,
        1
    );
    it.is_right("signed")?;
    // A connection for something else gets nothing.
    it.keeper = it
        .shop
        .work(|tx| tx.create("ir.connection", vals! { "name" => "다른 것" }))?;
    let told = it.ask_keeper("take", r#"{"after":0}"#);
    assert!(matches!(told, Err(Error::Access(_))), "{told:?}");
    it.shop.end()
}

/// Milliseconds.
#[cfg(test)]
fn timed<T, F: FnOnce() -> T>(what: &str, work: F) -> T {
    let start = mbase::platform::now_millis();
    let result = work();
    let took = mbase::platform::now_millis().saturating_sub(start);
    println!("{what}: {took} ms");
    result
}

/// `cargo test --release -p app_commerce --test commerce how_long -- --ignored --nocapture --test-threads 1`
#[test]
#[ignore = "measures, checks little"]
fn how_long_it_takes_without_evidence() -> Res<()> {
    how_long(false)
}

#[test]
#[ignore = "measures, checks little"]
fn how_long_it_takes_with_evidence() -> Res<()> {
    how_long(true)
}

/// Orders of 10 lines, confirmed one after the other.
#[cfg(test)]
fn how_long(is_on: bool) -> Res<()> {
    const ORDERS: usize = 1_500;
    let mut shop = Shop::new()?;
    let (gap, seller, bolt) = (shop.gap.person, shop.seller, shop.bolt);
    let order = || {
        let line = || Cmd::Create(vals! { "product_id" => bolt, "quantity" => 2 });
        let lines: Vec<Cmd> = (0..10).map(|_| line()).collect();
        vals! { "partner_id" => gap, "user_id" => seller, "line_ids" => lines }
    };
    let company = shop.work(|tx| {
        let watch = tx.create(watch::MODEL, Vals::new())?;
        if is_on {
            tx.run_action(watch::MODEL, "start", &[watch], &Vals::new())?;
        }
        Ok(tx.link(watch::MODEL, watch, "company_id")?.unwrap())
    })?;
    let all =
        shop.work(|tx| tx.create_many(order::MODEL, (0..ORDERS).map(|_| order()).collect()))?;
    for (no, some) in all.chunks(ORDERS / 5).enumerate() {
        timed(&format!("evidence {is_on}, part {no} of 5"), || {
            for id in some {
                shop.work(|tx| order::confirm(tx, *id)).unwrap();
            }
        });
    }
    if is_on {
        let report = timed("check all as at the start of the program", || {
            shop.work(|tx| check::company(tx, company))
        })?;
        assert_eq!((report.evidence, report.troubles), (ORDERS, 0));
        let bytes = shop.work(|tx| {
            let mut bytes = 0_usize;
            for id in tx.search(evidence::MODEL, Domain::All)? {
                bytes = bytes.saturating_add(tx.text(evidence::MODEL, id, "text")?.len());
            }
            Ok(bytes)
        })?;
        println!("{} bytes of text for each", bytes / ORDERS);
    }
    shop.end()
}
