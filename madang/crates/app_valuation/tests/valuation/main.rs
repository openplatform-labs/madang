//! What `app_valuation` promises to the accountant. The storms and the small helpers are those of `app_purchase`.

#[cfg(test)]
#[path = "../../../app_purchase/tests/purchase/agreement.rs"]
mod agreement;
#[cfg(test)]
mod archived;
#[cfg(test)]
mod books;
#[cfg(test)]
#[path = "../../../app_purchase/tests/purchase/chance.rs"]
mod chance;
#[cfg(test)]
mod companies;
#[cfg(test)]
mod counter;
#[cfg(test)]
mod demo;
#[cfg(test)]
mod entries;
#[cfg(test)]
mod opening;
#[cfg(test)]
mod screens;
#[cfg(test)]
#[path = "../../../app_purchase/tests/purchase/shared.rs"]
mod shared;
#[cfg(test)]
#[path = "../../../app_purchase/tests/purchase/storm.rs"]
mod storm;
#[cfg(test)]
mod storms;
