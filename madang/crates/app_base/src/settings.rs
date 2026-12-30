//! Screens for what the kernel keeps and only an administrator looks at.

mod access;
mod connections;
mod numbers;

use mbase::Res;
use mkernel::Builder;
use mui::Screens;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    numbers::register(b)?;
    connections::register(b)?;
    access::register(b)
}

pub(crate) fn admin(s: &mut Screens) {
    numbers::admin(s);
    access::admin(s);
    connections::admin(s);
}
