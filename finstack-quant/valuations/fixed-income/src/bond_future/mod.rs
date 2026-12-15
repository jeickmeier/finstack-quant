//! Deliverable-basket bond futures and CTD-based valuation.
//!
//! Valuation starts from an embedded cheapest-to-deliver (CTD) bond, subtracts
//! the present value of its cashflows through delivery, carries the remaining
//! dirty value to the later of the valuation date and delivery start, removes
//! accrued interest at delivery, and divides the clean price per 100 face by
//! the exchange-published conversion factor. The resulting futures price
//! (`BondFuture::fair_price`) is marked against `terms.entry_price` without
//! further discounting because futures settle through daily variation margin.
//!
//! CTD financing uses `repo_curve_id` when present and otherwise
//! `discount_curve_id`. Before delivery, theta and carry measure the change
//! in the futures mark. The buyer receives no CTD coupons and incurs no
//! separate repo charge. A roll reaching the delivery window requires
//! explicit delivery state.
//! Use a linear yield breakeven with nonzero DV01. The iterative solver
//! needs a standalone payment schedule, which the future does not supply.
//!
//! Callers provide the resolved CTD, its bond terms and the conversion
//! factor stored in the deliverable basket.

pub(crate) mod metrics;
pub(crate) mod pricer;
pub(crate) mod specs;
pub(crate) mod types;

pub use pricer::BondFuturePricer;
pub use specs::{BondFutureSpecs, repo_annualization_denominator};
pub use types::{BondFuture, BondFutureBuilder, DeliverableBond};
