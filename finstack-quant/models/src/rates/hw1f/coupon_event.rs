//! Coupon event state shared by TARN and snowball products.

use crate::rates::hw1f::PeriodForwardCoeffs;

/// One coupon's worth of pre-computed state for a path-dependent rate exotic
/// that fixes **in advance** (e.g. TARN, Snowball / inverse floater).
///
/// The floating rate `L` is set at the period start and applies over
/// `[start, end]`. The index is the `[start, end]`-tenor simple forward,
/// reconstructed via the affine HW1F bond formula from the short rate
/// sampled **at the period start** — which is when the event fires.
#[derive(Debug, Clone, Copy)]
pub struct CouponEvent {
    /// Contractual date on which this coupon and any associated redemption are paid.
    pub payment_date: finstack_quant_core::dates::Date,
    /// Year fraction of the accrual period under the contract day-count.
    pub accrual_fraction: f64,
    /// Risk-free discount factor from `as_of` to the coupon payment date.
    pub discount_factor: f64,
    /// HW1F bond-reconstruction coefficients for the coupon's floating index.
    pub forward_coeffs: PeriodForwardCoeffs,
    /// True when the live fixing needs a path observation. A known rate
    /// is retained literally and consumes no fixing event.
    pub needs_path_sample: bool,
}
