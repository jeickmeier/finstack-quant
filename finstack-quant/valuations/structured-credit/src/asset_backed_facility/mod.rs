//! Asset-backed facility (warehouse / forward-flow line): a committed
//! facility lending against a collateral pool under advance rates,
//! concentration limits and a borrowing-base test.
//!
//! The facility reuses the structured-credit engine: [`AssetBackedFacility::synthesized_deal`](crate::asset_backed_facility::AssetBackedFacility::synthesized_deal)
//! builds a two-class deal (facility note + residual) whose
//! `CoverageTestType::BorrowingBase` test enforces the borrowing base every
//! period, whose reinvestment period is the revolving period, and whose
//! early-amortization rules carry the loss / excess-spread amortization
//! events (`CumulativeLoss { max_cumulative_loss }` is the same decimal
//! fraction of the original pool the engine uses). A loss or excess-spread event starts the term-out clock on
//! its payment date, `fees` reach the waterfall ahead of the facility's
//! interest, `draws` and `readvance_to_borrowing_base` lift the
//! facility balance after closing, and the commitment fee accrues only
//! while the line revolves. [`AssetBackedFacility::project`](crate::asset_backed_facility::AssetBackedFacility::project) returns the
//! note's flows, the commitment fee, the draws and the residual; the
//! `Instrument` impl prices the lender's flows on the discount curve.
//!
//! # Credit sensitivities
//!
//! `Cs01` and `BucketedCs01` shift the lender's z-spread. `Hazard01` and
//! `BucketedHazard01` reproject the facility after shifting borrower hazard
//! intensities on bonds, term loans and revolvers that name a credit curve.
//! They report signed lender PV change per basis point of annual intensity,
//! using a normalized central difference, or a forward difference if the
//! downward bump would imply a negative intensity. Calibrated curves are
//! shocked directly in intensity space. The scalar sums the separate moves
//! for each distinct curve (or curve and knot).
//!
//! Asset rows, representative lines and instruments without a credit curve
//! use assumptions for defaults. With no curve-backed collateral, direct
//! hazard metrics return a validation error. Stress default rates and
//! recoveries in the collateral assumptions and compare projected lender flows.
//!
//! # Quick example
//!
//! ```rust
//! use finstack_quant_valuations_structured_credit::asset_backed_facility::AssetBackedFacility;
//!
//! let facility = AssetBackedFacility::example()?;
//! let deal = facility.synthesized_deal()?;
//! assert_eq!(deal.tranches.tranches.len(), 2);
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```

pub(crate) mod metrics;
mod pricing;
mod types;

pub use pricing::{FACILITY_TRANCHE_ID, FacilityProjection, RESIDUAL_TRANCHE_ID};
pub use types::{AmortizationEvent, AssetBackedFacility, AssetBackedFacilityBuilder, TermOutSpec};
