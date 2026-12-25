//! Products. A `product.template` holds what all variants share, and a `product.product` is what is bought, kept and
//! sold: every document points to that one. A product without options is one of each, and `product.product` shows the
//! fields of its template as its own.

mod archive;
mod attribute;
mod category;
mod combine;
mod option;
mod screens;
mod seed;
mod template;
mod variant;
mod variants;

pub use category::path as category_path;
pub use option::{choices, extra_of};
pub(crate) use screens::screens;
pub use variant::item;

use mbase::Res;
use mkernel::Builder;

/// What documents point to.
pub const MODEL: &str = "product.product";
pub const TEMPLATE: &str = "product.template";
pub const CATEGORY: &str = "product.category";
pub(crate) const ATTRIBUTE: &str = "product.attribute";
pub(crate) const VALUE: &str = "product.attribute.value";
/// A value that a template offers.
pub const OPTION: &str = "product.option";
pub(crate) const EXCLUSION: &str = "product.exclusion";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    category::register(b)?;
    attribute::register(b)?;
    template::register(b)?;
    option::register(b)?;
    variant::register(b)?;
    variants::register(b)?;
    archive::register(b)?;
    b.seed(seed::seed);
    Ok(())
}
