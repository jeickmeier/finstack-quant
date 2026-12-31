//! Deliverable-basket bond futures, cheapest-to-deliver ranking and basis.
//!
//! The future holds the bonds of its deliverable basket with their conversion
//! factors. Each bond's forward clean price at delivery is its spot dirty
//! value less the present value of its cashflows through delivery, carried to
//! the later of the valuation date and delivery start, less accrued interest
//! there. The seller delivers the bond that costs least, so the model futures
//! price (`BondFuture::fair_price`) is the lowest forward clean price per 100
//! face divided by conversion factor. It is marked against `terms.entry_price`
//! without further discounting because futures settle through daily variation
//! margin. The choice is made again at every valuation, so a rate shock can
//! switch the bond that drives price and DV01.
//!
//! [`bond_future_basis`](crate::bond_future::bond_future_basis) reports each deliverable's prices, basis, carry and
//! implied repo rate, with the cheapest marked.
//! [`ust_conversion_factor`](crate::bond_future::ust_conversion_factor)
//! reproduces the CME conversion factor of a Treasury.
//!
//! The model gives no value to the seller's options (a later switch of bond,
//! delivery timing, the wild card).
//!
//! Financing uses the explicit `repo_curve_id`. Before delivery, theta and carry measure the change
//! in the futures mark. The buyer receives no bond coupons and incurs no
//! separate repo charge. A roll reaching the delivery window requires
//! explicit delivery state.
//! Use a linear yield breakeven with nonzero DV01. The iterative solver
//! needs a standalone payment schedule, which the future does not supply.

mod basis;
mod conversion_factor;
pub(crate) mod metrics;
pub(crate) mod pricer;
mod repo_day_count;
pub(crate) mod types;

pub use basis::{
    BondFutureBasis, BondFutureBasisRow, BondFutureDeliveryInvoice, bond_future_basis,
    delivery_invoice,
};
pub use conversion_factor::{UstContract, ust_conversion_factor};
pub use pricer::BondFuturePricer;
pub use types::{BondFuture, BondFutureBuilder, DeliverableBond};
