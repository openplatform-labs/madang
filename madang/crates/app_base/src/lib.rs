//! What every other module builds on: users, companies, currencies, countries, partners, units, products and prices.
//! `API.md` lists the models, the functions and the places where later modules hook in.

pub mod company;
pub mod country;
pub mod currency;
pub mod demo;
mod home;
pub mod limit;
pub mod partner;
pub mod pricelist;
pub mod product;
mod rail;
mod settings;
pub mod unit;
pub mod user;
pub mod vendor;

use mbase::{Error, Res};
use mkernel::Builder;
use mui::{Module, Screens};

pub const MODULE: Module = Module {
    models: register,
    screens,
    admin,
};

/// May change partners, their contacts and tags.
pub const PARTNER_MANAGER: &str = "base.partner_manager";
/// May change products, categories, prices and vendor prices.
pub const PRODUCT_MANAGER: &str = "base.product_manager";
/// May see what things cost us: the cost of products, the prices of vendors, and price rules that start from the cost.
pub const COST: &str = "base.cost";
pub const USER: &str = "base.user";
pub const SYSTEM: &str = "base.system";

pub fn register(b: &mut Builder) -> Res<()> {
    b.group(PARTNER_MANAGER, "거래처 관리", &[USER]);
    b.group(COST, "원가와 매입 단가 조회", &[USER]);
    b.group(PRODUCT_MANAGER, "상품 관리", &[COST]);
    currency::register(b)?;
    country::register(b)?;
    partner::register(b)?;
    company::register(b)?;
    user::register(b)?;
    unit::register(b)?;
    product::register(b)?;
    vendor::register(b)?;
    b.secret_model(vendor::MODEL);
    pricelist::register(b)?;
    settings::register(b)
}

/// What is decided at the administration. The order here is the order on its rail, below each stage.
pub fn admin(s: &mut Screens) {
    rail::admin(s);
    company::admin(s);
    currency::admin(s);
    country::admin(s);
    user::admin(s);
    settings::admin(s);
    home::admin(s);
}

/// The order here is the order below "기준 정보".
pub fn screens(s: &mut Screens) {
    rail::screens(s);
    partner::screens(s);
    product::screens(s);
    pricelist::screens(s);
    currency::screens(s);
    vendor::screens(s);
    unit::screens(s);
    company::screens(s);
    user::screens(s);
    home::screens(s);
}

/// A mistake of the user, in words for the screen.
pub(crate) fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}
