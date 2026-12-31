//! Goldens for valuation functions that do not price an instrument fixture.

#[path = "valuations/attribution.rs"]
mod attribution;
#[path = "valuations/equity_barrier.rs"]
mod equity_barrier;
#[path = "valuations/fx_barrier.rs"]
mod fx_barrier;
#[path = "valuations/merton_mc.rs"]
mod merton_mc;
#[path = "valuations/mortgage_pool.rs"]
mod mortgage_pool;
#[path = "valuations/pool_loss.rs"]
mod pool_loss;
#[path = "valuations/quantlib_parity.rs"]
mod quantlib_parity;
#[path = "valuations/structured_credit.rs"]
mod structured_credit;
#[path = "valuations/vendor_bond.rs"]
mod vendor_bond;
