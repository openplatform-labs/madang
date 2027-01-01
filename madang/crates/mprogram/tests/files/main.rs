//! Modules that come as files: which ones get in, and what they can and can't do. They are here since only a program has
//! the modules that they build on.
#![allow(
    clippy::unwrap_used,
    clippy::unwrap_in_result,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

#[cfg(test)]
mod automations;
#[cfg(test)]
mod bundle;
#[cfg(test)]
mod common;
#[cfg(test)]
mod counts;
#[cfg(test)]
mod exchange;
#[cfg(test)]
mod extras;
#[cfg(test)]
mod load;
#[cfg(test)]
mod manage;
#[cfg(test)]
mod market;
#[cfg(test)]
mod outside;
#[cfg(test)]
mod related;
#[cfg(test)]
mod rules;
mod shop;
#[cfg(test)]
mod store;
mod updates;
#[cfg(test)]
mod ways;
#[cfg(test)]
mod work;
