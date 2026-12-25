//! Screens for what the kernel keeps and only an administrator looks at.

mod access;
mod numbers;

use mbase::Res;
use mkernel::Builder;
use mui::Screens;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    numbers::register(b)?;
    access::register(b)
}

pub(crate) fn screens(s: &mut Screens) {
    numbers::screens(s);
    access::screens(s);
}
