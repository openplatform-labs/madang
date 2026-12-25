//! Units of measure. A unit is so and so many of its base unit: a box is 12 pieces, a gram is 1 per 1,000 kilograms.

mod screens;
mod seed;

pub(crate) use screens::screens;

use crate::{PRODUCT_MANAGER, SYSTEM, USER, refuse};
use mbase::{Dec, Res, Round};
use mcalc::unit::{self, Unit};
use mkernel::*;

pub const MODEL: &str = "uom.uom";

/// For `Field::reads` of a computation that converts quantities.
pub const READS: &[&str] = &[MODEL];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "단위")
        .field("name", text("이름").required())
        .field(
            "root_id",
            many2one("기준 단위", MODEL)
                .on_delete_restrict()
                .limit_to(field("root_id").is_empty())
                .help("비워 두면 이 단위가 기준입니다. 저장한 뒤에는 바꿀 수 없습니다."),
        )
        .field(
            "size",
            decimal("기준 수량")
                .default(1)
                .help("박스 하나가 12개이면 12입니다."),
        )
        .field(
            "per",
            decimal("이 단위 수")
                .default(1)
                .help("이 단위 몇 개가 기준 수량인지입니다. 1분은 60개가 1시간이므로 60입니다."),
        )
        .field(
            "step",
            decimal("반올림 단위")
                .default(1)
                .help("수량을 이 값의 배수로 맞춥니다. 낱개는 1, 무게는 0.001이 알맞습니다."),
        )
        .field("active", boolean("사용").default(true))
        .field("unit_ids", one2many("바꿀 수 있는 단위", MODEL, "root_id"))
        .field(
            "summary",
            text("환산").compute(summary, &["name", "size", "per", "root_id.name"]),
        )
        .order("root_id, size, name")
        .search_by(&["name"])
        .unique_when(
            &["name"],
            field("active").eq(true),
            "'이름'이 같은 단위가 이미 있습니다.",
        )
        .constraint(&["root_id.root_id", "size", "per", "step"], check_unit)
        .on_change(&["root_id", "size", "per"], keep_ratio)
        .permit(USER, "r", Domain::All)
        .permit(PRODUCT_MANAGER, "crud", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .done()?;
    b.seed(seed::seed);
    Ok(())
}

/// The unit as `mcalc` takes it.
pub fn of(tx: &mut Tx, id: i64) -> Res<Unit> {
    tx.sudo(|tx| {
        Ok(Unit {
            id,
            root: tx.link(MODEL, id, "root_id")?.unwrap_or(id),
            size: tx.dec(MODEL, id, "size")?,
            per: tx.dec(MODEL, id, "per")?,
        })
    })
}

/// The smallest quantity in this unit.
pub fn step(tx: &mut Tx, id: i64) -> Res<Dec> {
    tx.sudo(|tx| tx.dec(MODEL, id, "step"))
}

/// The quantity in another unit, rounded to the smallest quantity there. Fails for units with another base.
pub fn convert(tx: &mut Tx, quantity: Dec, from: i64, to: i64, mode: Round) -> Res<Dec> {
    let step = step(tx, to)?;
    let (from, to) = (of(tx, from)?, of(tx, to)?);
    unit::convert(quantity, &from, &to, step, mode)
}

/// The price for one `to`, given the price for one `from`.
pub fn convert_price(tx: &mut Tx, price: Dec, from: i64, to: i64) -> Res<Dec> {
    let (from, to) = (of(tx, from)?, of(tx, to)?);
    unit::convert_price(price, &from, &to)
}

/// Whether quantities in one unit can be given in the other.
pub fn is_same_kind(tx: &mut Tx, first: i64, second: i64) -> Res<bool> {
    Ok(of(tx, first)?.root == of(tx, second)?.root)
}

/// For `Field::limit_to` of a unit field: the units that convert into the one at `path`, which is a unit field of the
/// same record or behind a link. As long as that is empty, these are the base units.
pub fn like(path: &str) -> Domain {
    let own = field("id").eq(this(path));
    let siblings = field("root_id").eq(this(path));
    let root = this(&format!("{path}.root_id"));
    let above = field("id").eq(root.clone());
    // For a base unit the last one would compare with nothing and take all other base units.
    let beside = field("root_id").eq(root).and(field("root_id").is_set());
    own.or(siblings).or(above).or(beside)
}

fn check_unit(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        for (name, label) in [
            ("size", "'기준 수량'은"),
            ("per", "'이 단위 수'는"),
            ("step", "'반올림 단위'는"),
        ] {
            if !tx.dec(MODEL, *id, name)?.is_positive() {
                return Err(refuse(&format!("{label} 0보다 커야 합니다.")));
            }
        }
        if tx.link(MODEL, *id, "root_id")?.is_some() {
            if tx.link(MODEL, *id, "root_id.root_id")?.is_some() {
                return Err(refuse("'기준 단위'는 스스로 기준인 단위여야 합니다."));
            }
        } else if tx.dec(MODEL, *id, "size")? != Dec::ONE || tx.dec(MODEL, *id, "per")? != Dec::ONE
        {
            return Err(refuse("'기준 단위'가 없으면 환산 수량을 정할 수 없습니다."));
        }
    }
    Ok(())
}

/// Every quantity that was ever noted in the unit would change its meaning.
fn keep_ratio(_tx: &mut Tx, _ids: &[i64]) -> Res<()> {
    Err(refuse(
        "단위의 환산은 바꿀 수 없습니다. 이 단위를 보관하고 새 단위를 만들어 주십시오.",
    ))
}

fn summary(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let text = if tx.link(MODEL, *id, "root_id")?.is_some() {
            let (name, root) = (
                tx.text(MODEL, *id, "name")?,
                tx.text(MODEL, *id, "root_id.name")?,
            );
            let (size, per) = (tx.dec(MODEL, *id, "size")?, tx.dec(MODEL, *id, "per")?);
            format!("{per} {name} = {size} {root}")
        } else {
            "기준 단위".to_string()
        };
        tx.assign(MODEL, *id, "summary", text)?;
    }
    Ok(())
}
