//! The example in `GUIDE.md`.

mod rental;
mod rental_screens;
mod repair;
mod repair_screens;
#[cfg(test)]
mod same;
#[cfg(test)]
mod story;

const RENTAL: mui::Module = mui::Module {
    models: rental::register,
    screens: rental_screens::screens,
    admin: mui::no_screens,
};
const REPAIR: mui::Module = mui::Module {
    models: repair::register,
    screens: repair_screens::screens,
    admin: mui::no_screens,
};
