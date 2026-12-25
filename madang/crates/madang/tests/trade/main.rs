//! The example in `examples/trade` with the strict kernel of tests. `web/test/e2e-trade.mjs` tries its screens.

#[path = "../../examples/trade/bill.rs"]
mod bill;
#[path = "../../examples/trade/check.rs"]
mod check;
#[path = "../../examples/trade/delivery.rs"]
mod delivery;
#[path = "../../examples/trade/modules.rs"]
mod modules;
#[path = "../../examples/trade/order.rs"]
mod order;
#[path = "../../examples/trade/screens.rs"]
mod screens;

#[cfg(test)]
mod story;
