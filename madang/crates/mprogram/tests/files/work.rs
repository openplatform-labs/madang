//! The module of the guide at work.
use crate::common::{GIFT, SAMPLES, START, changed, shop};
use mbase::{Dec, Error};
use mkernel::{Ctx, Tx, Vals, vals};

fn refused<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    result.unwrap_err().user_message()
}

#[test]
fn a_gift_leaves_the_stock_and_the_books() {
    let shop = shop(SAMPLES);
    let gift = shop.gift;
    shop.send().unwrap();
    assert_eq!(shop.stock(), (10, 12_500));
    shop.see(|tx: &mut Tx| {
        assert_eq!(tx.text(GIFT, gift, "state")?, "done");
        assert_eq!(tx.date(GIFT, gift, "done_date")?, Some(tx.today()));
        assert_eq!(tx.text(GIFT, gift, "name")?, "SG26-00001");
        assert_eq!(tx.dec(GIFT, gift, "total_quantity")?, Dec::from_int(2)?);
        let account = tx.xid("samples.promotion")?;
        let own = mkernel::field("account_id").eq(account);
        let lines = tx.search("account.move.line", own)?;
        assert_eq!(
            tx.sum("account.move.line", &lines, "balance")?,
            Dec::from_int(2_500)?
        );
        assert_eq!(tx.links(GIFT, gift, "transfer_ids")?.len(), 1);
        Ok(())
    });
    // It is done, so nobody can do it again.
    assert!(refused(shop.press(shop.clerk, "send", &Vals::new())).contains("지금 상태에서"));
    assert_eq!(shop.stock(), (10, 12_500));
}

#[test]
fn nothing_goes_out_that_the_user_has_not_seen() {
    let shop = shop(SAMPLES);
    let gift = shop.gift;
    let direct = shop.press(shop.clerk, "send_confirm", &Vals::new());
    assert_eq!(refused(direct), "먼저 내용을 확인하십시오.");
    let seen = shop.review();
    shop.app
        .run(&Ctx::user(shop.clerk), |tx: &mut Tx| {
            let line = tx.links(GIFT, gift, "line_ids")?;
            tx.write("samples.gift_line", &line, vals! { "quantity" => 3 })
        })
        .unwrap();
    let late = shop.press(shop.clerk, "send_confirm", &seen);
    assert_eq!(refused(late), "내용이 바뀌었습니다. 다시 확인하십시오.");
    assert_eq!(shop.stock(), (12, 15_000));
    shop.send().unwrap();
    assert_eq!(shop.stock(), (9, 11_250));
}

/// The same goods, the same number, for the same partner: but nobody has looked at it.
#[test]
fn a_review_counts_only_for_its_record() {
    let shop = shop(SAMPLES);
    let gift = shop.gift;
    let twin = shop.app.run(&Ctx::user(shop.clerk), |tx: &mut Tx| {
        let line = vals! { "product_id" => shop.goods, "quantity" => 2 };
        let lines = vec![mkernel::Cmd::Create(line)];
        tx.create(
            GIFT,
            vals! { "partner_id" => shop.partner, "line_ids" => lines },
        )
    });
    let twin = twin.unwrap();
    let seen = shop.review();
    let press = |id: i64| {
        shop.app.run(&Ctx::user(shop.clerk), |tx: &mut Tx| {
            tx.run_action(GIFT, "send_confirm", &[id], &seen)
        })
    };
    assert_eq!(
        refused(press(twin)),
        "내용이 바뀌었습니다. 다시 확인하십시오."
    );
    assert_eq!(shop.stock(), (12, 15_000));
    press(gift).unwrap();
    assert_eq!(shop.stock(), (10, 12_500));
}

#[test]
fn the_guards_see_every_way_to_write() {
    let shop = shop(SAMPLES);
    let gift = shop.gift;
    let line = shop.see(|tx: &mut Tx| tx.links(GIFT, gift, "line_ids"));
    // Not even the program itself gets around them.
    let zero = shop.app.run(&Ctx::system(), |tx: &mut Tx| {
        tx.write("samples.gift_line", &line, vals! { "quantity" => 0 })
    });
    assert_eq!(refused(zero), "'수량'은 0보다 커야 합니다.");
    let service = shop.app.run(&Ctx::system(), |tx: &mut Tx| {
        let service = tx.create(
            "product.product",
            vals! { "name" => "상담", "is_stocked" => false },
        )?;
        tx.write(
            "samples.gift_line",
            &line,
            vals! { "product_id" => service },
        )
    });
    assert!(refused(service).contains("재고로 세는 것"));
}

#[test]
fn a_gift_can_not_come_back() {
    let shop = shop(SAMPLES);
    let gift = shop.gift;
    shop.send().unwrap();
    let back = shop.app.run(&Ctx::system(), |tx: &mut Tx| {
        let sent = tx.links(GIFT, gift, "transfer_ids")?;
        let sent = tx.links("stock.transfer", sent[0], "move_ids")?;
        tx.copy("stock.move", sent[0], vals! { "return_of_id" => sent[0] })
    });
    assert!(back.is_err());
}

#[test]
fn a_document_is_open_to_its_group_and_only_until_it_is_done() {
    let shop = shop(SAMPLES);
    let gift = shop.gift;
    let stranger = mui::testing::user(&shop.app, "stranger", &[]).unwrap();
    let keeper = mui::testing::user(&shop.app, "keeper", &["stock.user"]).unwrap();
    let read = |who: i64| {
        shop.app
            .run(&Ctx::user(who), |tx: &mut Tx| tx.text(GIFT, gift, "state"))
    };
    assert!(read(stranger).is_err());
    assert_eq!(read(keeper).unwrap(), "draft");
    assert!(shop.press(keeper, "send", &Vals::new()).is_err());
    // The account is only for the manager, though the button of the clerk uses it.
    let account = |who: i64| {
        shop.app.run(&Ctx::user(who), |tx: &mut Tx| {
            tx.link(GIFT, gift, "account_id")
        })
    };
    assert!(account(shop.clerk).is_err());
    assert!(account(shop.manager).unwrap().is_some());
    shop.send().unwrap();
    for (field, value) in [("partner_id", shop.partner), ("warehouse_id", 1)] {
        let late = shop.app.run(&Ctx::user(shop.manager), |tx: &mut Tx| {
            tx.set(GIFT, gift, field, value)
        });
        assert!(late.is_err());
    }
    let forged = shop.app.run(&Ctx::user(shop.clerk), |tx: &mut Tx| {
        tx.save(
            GIFT,
            None,
            0,
            vals! { "partner_id" => 1, "state" => "done" },
        )
    });
    assert!(forged.is_err());
}

#[test]
fn an_account_that_no_longer_fits_is_refused() {
    let shop = shop(SAMPLES);
    shop.see(|tx: &mut Tx| {
        let account = tx.xid("samples.promotion")?;
        tx.set("account.account", account, "type", "current_asset")
    });
    assert!(shop.send().is_err());
    assert_eq!(shop.stock(), (12, 15_000));
}

#[test]
fn too_much_is_refused_as_a_whole() {
    let shop = shop(SAMPLES);
    let gift = shop.gift;
    let line = shop.see(|tx: &mut Tx| tx.links(GIFT, gift, "line_ids"));
    shop.see(|tx: &mut Tx| tx.write("samples.gift_line", &line, vals! { "quantity" => 13 }));
    assert!(shop.send().is_err());
    assert_eq!(shop.stock(), (12, 15_000));
    let state = shop.see(|tx: &mut Tx| {
        assert!(tx.links(GIFT, gift, "transfer_ids")?.is_empty());
        tx.text(GIFT, gift, "state")
    });
    assert_eq!(state, "draft");
}

#[test]
fn a_rule_that_does_too_much_is_stopped() {
    // 32 * 32 * 32 steps are more than 20,000.
    let deep = format!(
        "{START}    for each a in this.line_ids\n      for each b in this.line_ids\n        for each c in this.line_ids\n          require sum(each d in this.line_ids: d.quantity) > 0 else \"없음\"\n"
    );
    let shop = shop(&changed(START, &deep));
    let gift = shop.gift;
    let goods = shop.goods;
    shop.see(|tx: &mut Tx| {
        for _ in 0..15 {
            let line = vals! { "gift_id" => gift, "product_id" => goods, "quantity" => 1 };
            tx.create("samples.gift_line", line)?;
        }
        Ok(())
    });
    assert!(refused(shop.send()).contains("한도를 넘었습니다"));
    assert_eq!(shop.stock(), (12, 15_000));
}

#[test]
fn a_rule_that_writes_too_often_is_stopped() {
    let mut many = START.to_string();
    for _ in 0..129 {
        many.push_str("    set this.done_date = today\n");
    }
    let shop = shop(&changed(START, &many));
    assert!(refused(shop.send()).contains("한도를 넘었습니다"));
}

#[test]
fn a_document_with_33_lines_is_refused_and_not_cut() {
    let shop = shop(SAMPLES);
    let (gift, goods) = (shop.gift, shop.goods);
    let many = shop.app.run(&Ctx::system(), |tx: &mut Tx| {
        for _ in 0..32 {
            let line = vals! { "gift_id" => gift, "product_id" => goods, "quantity" => 1 };
            tx.create("samples.gift_line", line)?;
        }
        Ok(())
    });
    assert!(refused(many).contains("32건까지"));
}
