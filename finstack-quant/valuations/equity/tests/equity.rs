//! Integration tests for `finstack-quant-valuations-equity`: one target so the crate links once.

mod support;

mod autocallable;
mod cliquet_option;
#[path = "equity/mod.rs"]
mod equity;
mod equity_option;
mod equity_trs;
mod private_markets_fund;
mod variance_swap;
