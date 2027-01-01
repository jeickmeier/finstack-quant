//! CMS static replication under a finite-support piecewise-linear call-price
//! chord law with normalized dated payment-measure weighting.
//!
//! For each live expiry strip, the caller supplies explicit finite support
//! endpoints `0 < L < F < U` with every quoted strike `K_i` strictly inside
//! `(L, U)`. Adding the call-price anchors `(L, F - L)` and `(U, 0)` produces a
//! piecewise-linear unit call-price curve `C(K)` with exterior slopes `-1`
//! below `L` and `0` above `U`.
//!
//! Adjacent secants are verified in `[-1, 0]` and nondecreasing across the
//! strip using intrinsic-plus-OTM decomposition (avoiding catastrophic
//! cancellation for deep-ITM strikes). Exact discrete probability masses
//! `p_i = s_i - s_{i-1}` recover an annuity-measure distribution with verified
//! nonnegativity, unit total mass, and first moment `F`. When every active
//! nodal sigma is literally zero, the distribution collapses to a point mass
//! at `F` after validating terms, quote scope, and support.
//!
//! Payment-measure expectations normalize the dated flat-yield weight ratio
//! `h_i = w(r_i) / w(F)` in log space:
//!
//! ```text
//! Z = sum_i p_i * h_i
//! E^{T_pay}[g(S)] = sum_i p_i * h_i * g(r_i) / Z
//! ```
//!
//! No log-strike tail heuristic, flat-vol wing clamping, or negative-result
//! clipping is performed.
//!
//! References:
//! - Davis & Hobson (2007), "The Range of Traded Option Prices."
//! - Hagan (2003), "Convexity Conundrums: Pricing CMS Swaps, Caps, and Floors."
//! - Henrard (2008), "CMS Wing Sensitivity and Smile Extrapolation."

use crate::cms_common::{
    cms_fixing_published, cms_tenor_months, dated_flat_annuity, historical_cms_fixing,
    regular_fixed_schedule, signed_act365f_year_fraction,
};
use crate::cms_option::types::CmsOption;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::black76_price;
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::VolBoundary;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Explicit aggregate node-count limit for preflighting discrete chord work.
pub const MAX_REPLICATION_NODES: usize = 4_096;

/// Explicit aggregate fixed-schedule payment limit for preflighting work.
pub const MAX_FIXED_SCHEDULE_PAYMENTS: usize = 10_000;

/// Relative rounding allowance for verifying discrete atom mass sum and mean
/// reconstructed from binary64 Black call prices on the original nodes.
const MASS_MOMENT_REL_FACTOR: f64 = 128.0;

/// Authored finite support endpoints `[lower, upper]` for a live CMS
/// replication strip.
///
/// The support is an explicit economic input satisfying `0 < lower < F < upper`
/// with every quoted strike strictly in `(lower, upper)`. It is never inferred
/// from market quotes or surface boundaries.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ReplicationSupport {
    /// Strictly positive lower support endpoint in decimal rate units.
    pub lower: f64,
    /// Finite upper support endpoint in decimal rate units (`upper > F`).
    pub upper: f64,
}

impl ReplicationSupport {
    /// Construct and validate explicit finite support endpoints.
    ///
    /// # Arguments
    ///
    /// * `lower` - Strictly positive finite lower support endpoint in decimal rate units.
    /// * `upper` - Finite upper support endpoint strictly greater than `lower`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if either bound is non-finite, `lower <= 0`,
    /// or `upper <= lower`.
    pub fn new(lower: f64, upper: f64) -> Result<Self> {
        if !lower.is_finite() || !upper.is_finite() || lower <= 0.0 || upper <= lower {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ReplicationSupport requires finite 0 < lower < upper, got [{lower}, {upper}]"
            )));
        }
        Ok(Self { lower, upper })
    }
}

/// One discrete probability atom in the annuity-measure chord distribution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChordAtom {
    /// Reference swap rate location in decimal rate units.
    pub rate: f64,
    /// Nonnegative probability mass under the annuity measure.
    pub mass: f64,
}

/// Validated discrete annuity-measure distribution recovered from a
/// finite-support piecewise-linear call-price chord law.
#[derive(Debug, Clone, PartialEq)]
pub struct ChordAtomDistribution {
    /// Unadjusted reference forward swap rate `F`.
    pub forward_rate: f64,
    /// Authored finite support `[L, U]`.
    pub support: ReplicationSupport,
    /// Ordered atoms `(rate, mass)` with strictly increasing rates.
    pub atoms: Vec<ChordAtom>,
    /// True when every active nodal volatility was literally zero and the
    /// distribution collapsed to a point mass at `F`.
    pub is_degenerate_zero_vol: bool,
}

/// Payment-measure normalized distribution and diagnostic report for one
/// replicated CMS expiry.
#[derive(Debug, Clone, PartialEq)]
pub struct CmsReplicationReport {
    /// Unadjusted reference forward swap rate `F`.
    pub forward_rate: f64,
    /// Authored finite support `[L, U]`.
    pub support: ReplicationSupport,
    /// Payment-measure normalizer `Z = sum_i p_i * h_i` (with `h_i = w(r_i)/w(F)`).
    pub normalizer: f64,
    /// Undiscounted payment-measure expected CMS rate `M = E^{T_pay}[S]`.
    pub payment_mean: f64,
    /// Convexity adjustment diagnostic `M - F` on the payment measure.
    pub mean_shift: f64,
    /// Signed ACT/365F payment delay from reference-swap start to payment.
    pub payment_delay: f64,
    /// Discount factor from valuation date to coupon payment date.
    pub df_pay: f64,
    /// Number of discrete atoms in the validated distribution.
    pub atom_count: usize,
    /// True when all nodal volatilities were literally zero.
    pub is_degenerate_zero_vol: bool,
    /// Annuity-measure atoms and corresponding normalized payment probabilities.
    atoms: Vec<(f64, f64)>,
}

impl CmsReplicationReport {
    /// Evaluate an arbitrary payoff `g(r)` under the normalized payment-measure
    /// distribution without applying the payment discount factor.
    ///
    /// # Arguments
    ///
    /// * `payoff` - Deterministic payoff function mapping decimal swap rate `r`
    ///   to undiscounted unit payoff.
    ///
    /// # Errors
    ///
    /// Returns a validation error if any payoff sample or the accumulated
    /// expectation is non-finite.
    pub fn evaluate_payoff(&self, payoff: impl Fn(f64) -> f64) -> Result<f64> {
        let mut acc = NeumaierAccumulator::new();
        for &(rate, prob) in &self.atoms {
            let g = payoff(rate);
            if !g.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CMS replication payoff evaluated to non-finite value {g} at rate {rate}"
                )));
            }
            acc.add(prob * g)?;
        }
        let value = acc.get_total()?;
        if !value.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "CMS replication expectation is non-finite".into(),
            ));
        }
        Ok(value)
    }

    /// Price an undiscounted unit CMS call or put under the payment measure.
    ///
    /// Strikes at or below `support.lower` give linear call `M - K` and zero
    /// put; strikes at or above `support.upper` give zero call and linear put
    /// `K - M`.
    ///
    /// # Arguments
    ///
    /// * `strike` - Economic strike in decimal rate units (may be nonpositive).
    /// * `option_type` - Call for a caplet, put for a floorlet.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `strike` is non-finite or the option bounds
    /// or put-call parity check fail.
    pub fn option_price_undiscounted(&self, strike: f64, option_type: OptionType) -> Result<f64> {
        if !strike.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication strike must be finite, got {strike}"
            )));
        }
        let value = match option_type {
            OptionType::Call => {
                if strike <= self.support.lower {
                    self.payment_mean - strike
                } else if strike >= self.support.upper {
                    0.0
                } else {
                    self.evaluate_payoff(|r| (r - strike).max(0.0))?
                }
            }
            OptionType::Put => {
                if strike <= self.support.lower {
                    0.0
                } else if strike >= self.support.upper {
                    strike - self.payment_mean
                } else {
                    self.evaluate_payoff(|r| (strike - r).max(0.0))?
                }
            }
        };
        if !value.is_finite() || value < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication produced invalid unit option price {value} at strike {strike}"
            )));
        }
        // Check fundamental option bounds without clipping.
        let intrinsic = match option_type {
            OptionType::Call => (self.payment_mean - strike).max(0.0),
            OptionType::Put => (strike - self.payment_mean).max(0.0),
        };
        let scale = 1.0_f64
            .max(self.support.upper)
            .max(strike.abs())
            .max(self.payment_mean.abs());
        let tol = 64.0 * f64::EPSILON * scale;
        if value + tol < intrinsic {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication option value {value} violates intrinsic lower bound {intrinsic}"
            )));
        }
        Ok(value)
    }

    /// Price a discounted unit CMS call or put (`df_pay * undiscounted`).
    ///
    /// # Arguments
    ///
    /// * `strike` - Economic strike in decimal rate units.
    /// * `option_type` - Call for a caplet, put for a floorlet.
    pub fn option_price_discounted(&self, strike: f64, option_type: OptionType) -> Result<f64> {
        Ok(self.df_pay * self.option_price_undiscounted(strike, option_type)?)
    }

    /// Expected undiscounted CMS coupon rate with spread and optional
    /// contractual cap/floor, evaluated directly at each atom state to avoid
    /// cancellation from separate option subtractions.
    ///
    /// # Arguments
    ///
    /// * `spread` - Additive decimal spread on the CMS rate.
    /// * `cap` - Optional contractual decimal cap on `r + spread`.
    /// * `floor` - Optional contractual decimal floor on `r + spread`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if any bound is non-finite, `floor > cap`,
    /// or the resulting coupon violates its contractual bounds.
    pub fn coupon_rate(&self, spread: f64, cap: Option<f64>, floor: Option<f64>) -> Result<f64> {
        if !spread.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS coupon spread must be finite, got {spread}"
            )));
        }
        if let Some(c) = cap
            && !c.is_finite()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS coupon cap must be finite, got {c}"
            )));
        }
        if let Some(fl) = floor
            && !fl.is_finite()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS coupon floor must be finite, got {fl}"
            )));
        }
        if let (Some(fl), Some(c)) = (floor, cap) {
            if fl > c {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CMS coupon floor ({fl}) must not exceed cap ({c})"
                )));
            }
            if fl >= c {
                return Ok(fl);
            }
        }
        let rate = self.evaluate_payoff(|r| {
            let mut coupon = r + spread;
            if let Some(c) = cap {
                coupon = coupon.min(c);
            }
            if let Some(fl) = floor {
                coupon = coupon.max(fl);
            }
            coupon
        })?;
        let scale = 1.0_f64
            .max(self.support.upper)
            .max(spread.abs())
            .max(rate.abs());
        let tol = 64.0 * f64::EPSILON * scale;
        if let Some(c) = cap
            && rate > c + tol
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication coupon {rate} exceeds cap {c}"
            )));
        }
        if let Some(fl) = floor
            && rate < fl - tol
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication coupon {rate} falls below floor {fl}"
            )));
        }
        Ok(rate)
    }

    /// Discounted payment probabilities `(rate, prob)` for diagnostics and
    /// independent audit export.
    pub fn payment_probabilities(&self) -> &[(f64, f64)] {
        &self.atoms
    }
}

/// Build and validate the discrete annuity-measure distribution directly from
/// quoted unit call prices on a finite support `[L, U]`.
///
/// Each quoted strike `K_i` must satisfy `L < K_1 < ... < K_n < U`. Anchors
/// `(L, F - L)` and `(U, 0)` are added, original call bounds and nondecreasing
/// secants in `[-1, 0]` are checked via intrinsic-plus-OTM decomposition, and
/// exact masses `p_i = s_i - s_{i-1}` are verified for nonnegativity, unit
/// total, and first moment `F`.
///
/// # Arguments
///
/// * `forward_rate` - Strictly positive finite reference forward swap rate `F`.
/// * `support` - Authored finite support endpoints `0 < L < F < U`.
/// * `quotes` - Strictly increasing `(strike, call_price)` pairs inside `(L, U)`.
///
/// # Errors
///
/// Returns a validation error if support bounds, strike ordering, call bounds,
/// secant monotonicity/convexity, atom nonnegativity, unit mass, or first
/// moment checks fail.
pub fn build_chord_distribution_from_calls(
    forward_rate: f64,
    support: ReplicationSupport,
    quotes: &[(f64, f64)],
) -> Result<ChordAtomDistribution> {
    let mut otm_nodes = Vec::with_capacity(quotes.len());
    for &(k, call) in quotes {
        if !k.is_finite() || !call.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication quote must be finite, got ({k}, {call})"
            )));
        }
        let intrinsic = (forward_rate - k).max(0.0);
        if call < intrinsic || call > forward_rate {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication call quote {call} at strike {k} violates bounds [{intrinsic}, {forward_rate}]"
            )));
        }
        let otm = call - intrinsic;
        otm_nodes.push((k, otm));
    }
    build_chord_distribution_from_otm(forward_rate, support, &otm_nodes, false)
}

/// Build and validate the discrete annuity-measure distribution from an
/// explicit strip of unshifted Black volatilities on finite support `[L, U]`.
///
/// When every nodal volatility is literally `0.0`, validates terms and support
/// and returns the exact point mass at `F`. Otherwise converts each quote to
/// its intrinsic + OTM Black price on the common unadjusted forward `F` and
/// validates the piecewise-linear chord law.
///
/// # Arguments
///
/// * `forward_rate` - Strictly positive finite reference forward swap rate `F`.
/// * `time_to_fixing` - Strictly positive finite ACT/365F time to fixing.
/// * `strikes` - Strictly increasing quoted strikes inside `(support.lower, support.upper)`.
/// * `vols` - Annualized unshifted Black volatilities matching `strikes` elementwise.
/// * `support` - Authored finite support endpoints `0 < L < F < U`.
///
/// # Errors
///
/// Returns a validation error for invalid inputs, work-limit overflow,
/// arbitrage violations (bounds or non-convex secants), or mass/moment
/// inconsistencies.
pub fn build_chord_distribution(
    forward_rate: f64,
    time_to_fixing: f64,
    strikes: &[f64],
    vols: &[f64],
    support: ReplicationSupport,
) -> Result<ChordAtomDistribution> {
    if !forward_rate.is_finite() || forward_rate <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication requires positive finite forward rate, got {forward_rate}"
        )));
    }
    if !time_to_fixing.is_finite() || time_to_fixing <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication live strip requires positive finite time_to_fixing, got {time_to_fixing}"
        )));
    }
    if strikes.len() != vols.len() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication strike and volatility lengths must match: {} vs {}",
            strikes.len(),
            vols.len()
        )));
    }
    let total_nodes = strikes.len().checked_add(2).ok_or_else(|| {
        finstack_quant_core::Error::Validation("CMS replication node count overflow".into())
    })?;
    if total_nodes > MAX_REPLICATION_NODES {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication node count {total_nodes} exceeds limit {MAX_REPLICATION_NODES}"
        )));
    }
    validate_support_and_strikes(forward_rate, support, strikes)?;
    for (i, &vol) in vols.iter().enumerate() {
        if !vol.is_finite() || vol < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication volatility[{i}] must be finite and nonnegative, got {vol}"
            )));
        }
    }
    if vols.iter().all(|&v| v == 0.0) {
        return Ok(ChordAtomDistribution {
            forward_rate,
            support,
            atoms: vec![ChordAtom {
                rate: forward_rate,
                mass: 1.0,
            }],
            is_degenerate_zero_vol: true,
        });
    }
    let mut otm_nodes = Vec::with_capacity(strikes.len());
    for (&k, &vol) in strikes.iter().zip(vols.iter()) {
        let otm = if vol == 0.0 {
            0.0
        } else {
            let side = if k < forward_rate {
                OptionType::Put
            } else {
                OptionType::Call
            };
            let price = match black76_price(forward_rate, k, vol, time_to_fixing, side) {
                Ok(p) => p,
                Err(finstack_quant_core::Error::Internal(ref msg))
                    if msg.contains("Black-76 premium is outside the representable range") && {
                        let sigma_sqrt_t = vol * time_to_fixing.sqrt();
                        sigma_sqrt_t > 0.0 && ((forward_rate / k).ln().abs() / sigma_sqrt_t) > 38.0
                    } =>
                {
                    // Deep-OTM wing strike on a static-replication chord grid (>38 sigma OTM):
                    // the true Black-76 OTM tail lies below binary64 subnormal range (~1e-314),
                    // so its chord contribution is identically 0.0.
                    0.0
                }
                Err(err) => return Err(err),
            };
            if !price.is_finite() || price < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CMS replication Black OTM price at strike {k} is invalid: {price}"
                )));
            }
            let max_otm = if k < forward_rate { k } else { forward_rate };
            if price > max_otm {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CMS replication Black OTM price {price} at strike {k} exceeds upper bound {max_otm}"
                )));
            }
            price
        };
        otm_nodes.push((k, otm));
    }
    build_chord_distribution_from_otm(forward_rate, support, &otm_nodes, false)
}

fn validate_support_and_strikes(
    forward_rate: f64,
    support: ReplicationSupport,
    strikes: &[f64],
) -> Result<()> {
    let _ = ReplicationSupport::new(support.lower, support.upper)?;
    if !forward_rate.is_finite() || forward_rate <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication requires positive finite forward rate, got {forward_rate}"
        )));
    }
    if !(support.lower < forward_rate && forward_rate < support.upper) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication requires 0 < L < F < U, got L={}, F={forward_rate}, U={}",
            support.lower, support.upper
        )));
    }
    let mut prev = support.lower;
    for (i, &k) in strikes.iter().enumerate() {
        if !k.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication strike[{i}] must be finite, got {k}"
            )));
        }
        if k <= prev || k >= support.upper {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication strike[{i}]={k} must be strictly increasing inside ({}, {})",
                support.lower, support.upper
            )));
        }
        prev = k;
    }
    Ok(())
}

/// Core intrinsic-plus-OTM chord builder.
///
/// Storing `otm(K) = C(K) - (F - K)+` separately preserves small wing time
/// value at deep-ITM strikes where subtracting `F - K` would erase slope jumps.
fn build_chord_distribution_from_otm(
    forward_rate: f64,
    support: ReplicationSupport,
    otm_nodes: &[(f64, f64)],
    is_degenerate_zero_vol: bool,
) -> Result<ChordAtomDistribution> {
    let total_nodes = otm_nodes.len().checked_add(2).ok_or_else(|| {
        finstack_quant_core::Error::Validation("CMS replication node count overflow".into())
    })?;
    if total_nodes > MAX_REPLICATION_NODES {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication node count {total_nodes} exceeds limit {MAX_REPLICATION_NODES}"
        )));
    }
    let strikes: Vec<f64> = otm_nodes.iter().map(|&(k, _)| k).collect();
    validate_support_and_strikes(forward_rate, support, &strikes)?;

    // Build augmented nodes: anchor L (otm=0), quoted strikes, anchor U (otm=0).
    let mut nodes: Vec<(f64, f64)> = Vec::with_capacity(total_nodes);
    nodes.push((support.lower, 0.0));
    for &(k, otm) in otm_nodes {
        if !otm.is_finite() || otm < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication OTM value at strike {k} must be finite and nonnegative, got {otm}"
            )));
        }
        nodes.push((k, otm));
    }
    nodes.push((support.upper, 0.0));

    let n_seg = nodes.len() - 1;
    let mut slopes = Vec::with_capacity(n_seg);
    for i in 0..n_seg {
        let (k0, otm0) = nodes[i];
        let (k1, otm1) = nodes[i + 1];
        let dx = k1 - k0;
        if !dx.is_finite() || dx <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication strike spacing must be positive and finite between {k0} and {k1}"
            )));
        }
        let d_intrinsic = (forward_rate - k1).max(0.0) - (forward_rate - k0).max(0.0);
        let d_otm = otm1 - otm0;
        // Exact decomposition of s_i = (C1 - C0) / dx, plus s_i + 1 and -s_i.
        let d_call = d_intrinsic + d_otm;
        let slope = d_call / dx;
        let one_plus_slope = (d_intrinsic + dx + d_otm) / dx;
        let neg_slope = -d_call / dx;
        let slope_tol =
            16.0 * f64::EPSILON * (1.0_f64.max(d_intrinsic.abs() / dx).max(d_otm.abs() / dx));
        if !slope.is_finite() || one_plus_slope < -slope_tol || neg_slope < -slope_tol {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication secant slope {slope:.16} on [{k0}, {k1}] violates [-1, 0]"
            )));
        }
        slopes.push(slope);
    }

    // Exterior slopes are -1 below L and 0 above U.
    let mut atoms = Vec::with_capacity(nodes.len());
    let mut mass_sum = NeumaierAccumulator::new();
    let mut mean_sum = NeumaierAccumulator::new();

    for (i, &(rate, _)) in nodes.iter().enumerate() {
        let left_slope = if i == 0 { -1.0 } else { slopes[i - 1] };
        let right_slope = if i == n_seg { 0.0 } else { slopes[i] };
        let mass = if i == 0 {
            let (k0, otm0) = nodes[0];
            let (k1, otm1) = nodes[1];
            let dx = k1 - k0;
            let d_intrinsic = (forward_rate - k1).max(0.0) - (forward_rate - k0).max(0.0);
            let raw = (d_intrinsic + dx + (otm1 - otm0)) / dx;
            let tol = 16.0 * f64::EPSILON * (1.0_f64.max(otm1 / dx));
            if raw < 0.0 && raw >= -tol { 0.0 } else { raw }
        } else if i == n_seg {
            let (k0, otm0) = nodes[n_seg - 1];
            let (k1, otm1) = nodes[n_seg];
            let dx = k1 - k0;
            let d_intrinsic = (forward_rate - k1).max(0.0) - (forward_rate - k0).max(0.0);
            let raw = -(d_intrinsic + (otm1 - otm0)) / dx;
            let tol = 16.0 * f64::EPSILON * (1.0_f64.max(otm0 / dx));
            if raw < 0.0 && raw >= -tol { 0.0 } else { raw }
        } else {
            // Check convexity via cross-product:
            // (dc_1 * dx_0 - dc_0 * dx_1) >= 0 (allowing only binary64 rounding).
            let (k0, otm0) = nodes[i - 1];
            let (k1, otm1) = nodes[i];
            let (k2, otm2) = nodes[i + 1];
            let dx0 = k1 - k0;
            let dx1 = k2 - k1;
            let d_intr0 = (forward_rate - k1).max(0.0) - (forward_rate - k0).max(0.0);
            let d_intr1 = (forward_rate - k2).max(0.0) - (forward_rate - k1).max(0.0);
            let dc0 = d_intr0 + (otm1 - otm0);
            let dc1 = d_intr1 + (otm2 - otm1);
            let cross = dc1 * dx0 - dc0 * dx1;
            let cross_scale = (dc1.abs() * dx0).max(dc0.abs() * dx1).max(dx0 * dx1);
            let cross_tol = 16.0 * f64::EPSILON * cross_scale;
            if !cross.is_finite() || cross < -cross_tol {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CMS replication call-price strip is non-convex at strike {rate}: \
                     left slope {left_slope:.16} > right slope {right_slope:.16}"
                )));
            }
            if cross < 0.0 {
                0.0
            } else {
                cross / (dx0 * dx1)
            }
        };
        if !mass.is_finite() || mass < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication recovered negative or invalid probability mass {mass} at strike {rate}"
            )));
        }
        mass_sum.add(mass)?;
        mean_sum.add(mass * rate)?;
        atoms.push(ChordAtom { rate, mass });
    }

    let total_mass = mass_sum.get_total()?;
    let mass_tol = MASS_MOMENT_REL_FACTOR * f64::EPSILON * (nodes.len() as f64);
    if !total_mass.is_finite() || (total_mass - 1.0).abs() > mass_tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication atom masses sum to {total_mass:.16}, expected 1.0 within {mass_tol:.3e}"
        )));
    }
    let first_moment = mean_sum.get_total()?;
    let moment_tol =
        MASS_MOMENT_REL_FACTOR * f64::EPSILON * (nodes.len() as f64) * support.upper.max(1.0);
    if !first_moment.is_finite() || (first_moment - forward_rate).abs() > moment_tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication first moment {first_moment:.16} disagrees with forward {forward_rate:.16}"
        )));
    }
    Ok(ChordAtomDistribution {
        forward_rate,
        support,
        atoms,
        is_degenerate_zero_vol,
    })
}

/// Normalize a validated annuity-measure chord distribution under the dated
/// flat-yield payment weight `h_i = w(r_i) / w(F)`.
///
/// # Arguments
///
/// * `distribution` - Validated discrete annuity-measure distribution.
/// * `fixed_schedule` - Dated fixed-leg `(alpha_j, u_j)` schedule (ACT/365F times).
/// * `payments_per_year` - Positive fixed-leg compounding frequency `m`.
/// * `payment_delay` - Signed ACT/365F years from reference-swap start to CMS payment.
/// * `df_pay` - Discount factor from valuation date to CMS payment date.
///
/// # Errors
///
/// Returns a validation error if the fixed schedule exceeds work limits, any
/// weight ratio overflows/underflows, or the normalizer is not finite and positive.
pub fn normalize_payment_measure(
    distribution: &ChordAtomDistribution,
    fixed_schedule: &[(f64, f64)],
    payments_per_year: f64,
    payment_delay: f64,
    df_pay: f64,
) -> Result<CmsReplicationReport> {
    if fixed_schedule.is_empty() || fixed_schedule.len() > MAX_FIXED_SCHEDULE_PAYMENTS {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication fixed schedule length {} must be in 1..={MAX_FIXED_SCHEDULE_PAYMENTS}",
            fixed_schedule.len()
        )));
    }
    if !df_pay.is_finite() || df_pay < 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication requires finite nonnegative df_pay, got {df_pay}"
        )));
    }
    let f = distribution.forward_rate;
    let base_weight = dated_flat_annuity(f, payments_per_year, fixed_schedule, payment_delay)?;

    let mut log_h = Vec::with_capacity(distribution.atoms.len());
    let mut max_log_h = f64::NEG_INFINITY;
    for atom in &distribution.atoms {
        let w = dated_flat_annuity(atom.rate, payments_per_year, fixed_schedule, payment_delay)?;
        let lh = w.log_weight - base_weight.log_weight;
        if !lh.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication weight ratio log(h) is non-finite at rate {}",
                atom.rate
            )));
        }
        if atom.mass > 0.0 && lh > max_log_h {
            max_log_h = lh;
        }
        log_h.push(lh);
    }
    if !max_log_h.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "CMS replication distribution has no positive-mass atoms".into(),
        ));
    }

    let mut scaled_z = NeumaierAccumulator::new();
    let mut scaled_weights = Vec::with_capacity(distribution.atoms.len());
    for (atom, &lh) in distribution.atoms.iter().zip(&log_h) {
        let sw = atom.mass * (lh - max_log_h).exp();
        if !sw.is_finite() || sw < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication scaled payment weight invalid at rate {}",
                atom.rate
            )));
        }
        scaled_z.add(sw)?;
        scaled_weights.push((atom.rate, sw));
    }
    let z_scaled = scaled_z.get_total()?;
    if !z_scaled.is_finite() || z_scaled <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "CMS replication normalizer Z must be finite and positive".into(),
        ));
    }
    let normalizer = (max_log_h + z_scaled.ln()).exp();
    if !normalizer.is_finite() || normalizer <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication normalizer Z={normalizer} is outside representable positive range"
        )));
    }

    let mut atoms = Vec::with_capacity(scaled_weights.len());
    let mut mean_acc = NeumaierAccumulator::new();
    let mut shift_acc = NeumaierAccumulator::new();
    for (rate, sw) in scaled_weights {
        let prob = sw / z_scaled;
        atoms.push((rate, prob));
        mean_acc.add(prob * rate)?;
        // Centered numerator preserves cancellation in M - F.
        shift_acc.add(prob * (rate - f))?;
    }
    let payment_mean = mean_acc.get_total()?;
    let mean_shift = shift_acc.get_total()?;
    if !payment_mean.is_finite() || !mean_shift.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "CMS replication payment mean is non-finite".into(),
        ));
    }

    Ok(CmsReplicationReport {
        forward_rate: f,
        support: distribution.support,
        normalizer,
        payment_mean,
        mean_shift,
        payment_delay,
        df_pay,
        atom_count: distribution.atoms.len(),
        is_degenerate_zero_vol: distribution.is_degenerate_zero_vol,
        atoms,
    })
}

/// Evaluate a fixed-expiry Black strike slice from `surface` at exact nodal
/// strikes, strictly within the surface's expiry support (no clamping).
///
/// # Arguments
///
/// * `surface` - Unshifted Black lognormal swaption strike surface.
/// * `expiry` - Exact ACT/365F time to fixing, within `surface.expiries()`.
///
/// # Errors
///
/// Returns a validation error if the surface is not a strike-axis
/// `BlackLognormal` surface, `expiry` is outside the surface domain, or any
/// nodal quote is invalid.
pub fn extract_strike_slice(surface: &VolSurface, expiry: f64) -> Result<(Vec<f64>, Vec<f64>)> {
    surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
    surface.require_quote_type(VolQuoteType::BlackLognormal)?;
    let strikes = surface.secondary_values().to_vec();
    if strikes.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS replication surface '{}' has no strike nodes",
            surface.id()
        )));
    }
    let source =
        finstack_quant_models::volatility::VolSource::Surface(std::sync::Arc::new(surface.clone()));
    let mut vols = Vec::with_capacity(strikes.len());
    for &k in &strikes {
        let quote = source.quote(
            finstack_quant_models::volatility::VolPoint::Strike { expiry, strike: k },
            VolBoundary::Strict,
        )?;
        let sigma = quote.sigma;
        if !sigma.is_finite() || sigma < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS replication surface '{}' returned invalid vol {sigma} at (T={expiry}, K={k})",
                surface.id()
            )));
        }
        vols.push(sigma);
    }
    Ok((strikes, vols))
}

/// Inputs shared by CMS options and CMS swap embedded options using the
/// finite-support chord replication law.
pub struct CmsOptionletInputs<'a> {
    /// Positive forward reference-swap rate, in decimal units.
    pub forward_rate: f64,
    /// ACT/365F years to fixing on the volatility expiry axis.
    pub time_to_fixing: f64,
    /// Discount factor from valuation to coupon payment.
    pub df_pay: f64,
    /// Lognormal swaption strike surface evaluated at its original strike nodes.
    pub vol_surface: &'a VolSurface,
    /// Reference-swap tenor in years (used when `fixed_schedule` is `None`).
    pub cms_tenor: f64,
    /// Reference fixed-leg payments per year.
    pub payments_per_year: f64,
    /// ACT/365F years from reference-swap start to coupon payment.
    pub payment_delay: f64,
    /// Optional dated fixed-leg `(alpha_j, u_j)` schedule (stubs and lags).
    pub fixed_schedule: Option<&'a [(f64, f64)]>,
    /// Explicit authored finite support endpoints `[L, U]`.
    pub support: ReplicationSupport,
}

/// Build the full payment-measure report for one CMS expiry.
pub(crate) fn evaluate_cms_optionlet_report(
    inputs: &CmsOptionletInputs<'_>,
) -> Result<CmsReplicationReport> {
    inputs
        .vol_surface
        .require_secondary_axis(VolSurfaceAxis::Strike)?;
    inputs
        .vol_surface
        .require_quote_type(VolQuoteType::BlackLognormal)?;
    let (strikes, vols) = extract_strike_slice(inputs.vol_surface, inputs.time_to_fixing)?;
    let dist = build_chord_distribution(
        inputs.forward_rate,
        inputs.time_to_fixing,
        &strikes,
        &vols,
        inputs.support,
    )?;
    let owned_schedule;
    let schedule = match inputs.fixed_schedule {
        Some(s) => s,
        None => {
            owned_schedule = regular_fixed_schedule(inputs.cms_tenor, inputs.payments_per_year)?;
            &owned_schedule
        }
    };
    normalize_payment_measure(
        &dist,
        schedule,
        inputs.payments_per_year,
        inputs.payment_delay,
        inputs.df_pay,
    )
}

/// Replicate a discounted CMS optionlet per unit notional and accrual using
/// the finite-support chord law.
///
/// # Arguments
/// * `inputs` - Forward, smile, discounting, dated schedule, authored support,
///   and reference-swap conventions.
/// * `strike` - Economic strike in decimal rate units, including nonpositive strikes.
/// * `option_type` - Call for a caplet, put for a floorlet.
///
/// # Errors
///
/// Returns a validation error if the surface, expiry, support, chord
/// convexity, or payment normalization checks fail.
pub fn replicated_cms_optionlet(
    inputs: &CmsOptionletInputs<'_>,
    strike: f64,
    option_type: OptionType,
) -> Result<f64> {
    let report = evaluate_cms_optionlet_report(inputs)?;
    report.option_price_discounted(strike, option_type)
}

/// Per-period replication diagnostic export for a `CmsOption` or `CmsSwap`.
#[derive(Debug, Clone, PartialEq)]
pub struct CmsPeriodReplicationExport {
    /// Observation/fixing date.
    pub fixing_date: Date,
    /// Payment date.
    pub payment_date: Date,
    /// Contractual accrual fraction.
    pub accrual_fraction: f64,
    /// True when valued from an exact published fixing rather than live replication.
    pub is_observed_fixing: bool,
    /// Observed fixing rate when `is_observed_fixing` is true.
    pub observed_rate: Option<f64>,
    /// Live replication report when `is_observed_fixing` is false.
    pub report: Option<CmsReplicationReport>,
    /// Discounted cash amount for this period in native currency units.
    pub present_value: f64,
}

/// CMS option pricer using finite-support piecewise-linear call-price chord
/// replication with normalized dated payment-measure weighting.
pub struct CmsReplicationPricer;

impl CmsReplicationPricer {
    /// Price a `CmsOption` with explicit authored finite support `[L, U]`.
    ///
    /// # Arguments
    ///
    /// * `inst` - CMS option instrument.
    /// * `curves` - Market context supplying discount/forward curves, vol surface,
    ///   and any historical fixings.
    /// * `as_of` - Valuation date.
    /// * `support` - Authored finite support endpoints `0 < L < F < U`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if any live strip violates support, convexity,
    /// expiry, or quote-convention checks, or if a required fixing is missing.
    pub fn price_with_support(
        inst: &CmsOption,
        curves: &MarketContext,
        as_of: Date,
        support: ReplicationSupport,
    ) -> Result<Money> {
        let pv = Self::price_with_support_raw(inst, curves, as_of, support)?;
        Money::from_model_value(pv, inst.notional.currency())
    }

    /// Raw signed PV (in currency units) of a `CmsOption` with explicit
    /// authored finite support `[L, U]`.
    ///
    /// # Arguments
    ///
    /// * `inst` - CMS option instrument.
    /// * `curves` - Market context.
    /// * `as_of` - Valuation date.
    /// * `support` - Authored finite support endpoints `0 < L < F < U`.
    pub fn price_with_support_raw(
        inst: &CmsOption,
        curves: &MarketContext,
        as_of: Date,
        support: ReplicationSupport,
    ) -> Result<f64> {
        let exports = Self::export_periods(inst, curves, as_of, Some(support))?;
        let mut total = NeumaierAccumulator::new();
        for period in exports {
            total.add(period.present_value)?;
        }
        total.get_total()
    }

    /// Export per-period replication diagnostics (support, normalizer, payment
    /// mean, delay, and PV) matching the exact valuation path.
    ///
    /// # Arguments
    ///
    /// * `inst` - CMS option instrument.
    /// * `curves` - Market context.
    /// * `as_of` - Valuation date.
    /// * `support` - Optional authored finite support endpoints; required when
    ///   any period remains live (unfixed and unpaid).
    ///
    /// # Errors
    ///
    /// Returns a validation error when a live period requires support that was
    /// not supplied, or when any input fails chord-law validation.
    pub fn export_periods(
        inst: &CmsOption,
        curves: &MarketContext,
        as_of: Date,
        support: Option<ReplicationSupport>,
    ) -> Result<Vec<CmsPeriodReplicationExport>> {
        inst.validate()?;
        let strike = inst.strike_f64()?;
        let notional = inst.notional.amount();
        let discount_curve = curves.get_discount(inst.discount_curve_id.as_ref())?;
        let reference_swap = inst.reference_swap();
        let mut exports = Vec::new();
        let mut cached_vol_surface = None;

        for (i, &fixing_date) in inst.fixing_dates.iter().enumerate() {
            let payment_date = inst.payment_dates[i];
            let accrual_fraction = inst.accrual_fractions[i];
            if payment_date <= as_of {
                continue;
            }
            let df_pay = discount_curve
                .as_ref()
                .df_between_dates(as_of, payment_date)?;

            // Known/published fixing requires no vol surface, support, or forward.
            if cms_fixing_published(
                curves,
                as_of,
                fixing_date,
                inst.cms_fixing_index_id.as_ref(),
            ) {
                let observed = historical_cms_fixing(
                    curves,
                    inst.cms_fixing_index_id.as_ref(),
                    &inst.forward_curve_id,
                    inst.index_id.as_ref(),
                    fixing_date,
                )?;
                let intrinsic = match inst.option_type {
                    OptionType::Call => (observed - strike).max(0.0),
                    OptionType::Put => (strike - observed).max(0.0),
                };
                let pv = df_pay * intrinsic * accrual_fraction * notional;
                exports.push(CmsPeriodReplicationExport {
                    fixing_date,
                    payment_date,
                    accrual_fraction,
                    is_observed_fixing: true,
                    observed_rate: Some(observed),
                    report: None,
                    present_value: pv,
                });
                continue;
            }

            let vol_surface = match &cached_vol_surface {
                Some(s) => std::sync::Arc::clone(s),
                None => {
                    let s = curves.get_surface(inst.vol_surface_id.as_str())?;
                    s.require_secondary_axis(VolSurfaceAxis::Strike)?;
                    s.require_quote_type(VolQuoteType::BlackLognormal)?;
                    cached_vol_surface = Some(std::sync::Arc::clone(&s));
                    s
                }
            };

            let authored_support = support.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "CMS static replication requires explicit finite support endpoints 0 < L < F < U \
                     (use CmsReplicationPricer::price_with_support or supply authored support)"
                        .into(),
                )
            })?;

            let ttf =
                DayCount::Act365F.year_fraction(as_of, fixing_date, DayCountContext::default())?;
            if ttf <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Unpublished CMS fixing on {fixing_date} has non-positive time to fixing {ttf}; \
                     live replication requires a strictly positive remaining interval"
                )));
            }

            let tenor_months = cms_tenor_months(inst.cms_tenor, "CmsOption cms_tenor")?;
            let (swap_start, forward_rate) =
                reference_swap.forward_at_fixing(curves, as_of, fixing_date, tenor_months)?;
            if !forward_rate.is_finite() || forward_rate <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Forward swap rate {forward_rate:.6} is non-positive for fixing date {fixing_date}; \
                     CMS finite-support Black replication requires positive forward rates"
                )));
            }
            let (_, fixed_schedule) =
                reference_swap.fixed_schedule_times(fixing_date, tenor_months)?;
            let m = reference_swap.payments_per_year()?;
            let payment_delay = signed_act365f_year_fraction(swap_start, payment_date)?;

            let report = evaluate_cms_optionlet_report(&CmsOptionletInputs {
                forward_rate,
                time_to_fixing: ttf,
                df_pay,
                vol_surface: vol_surface.as_ref(),
                cms_tenor: inst.cms_tenor.to_years_approx(),
                payments_per_year: m,
                payment_delay,
                fixed_schedule: Some(&fixed_schedule),
                support: authored_support,
            })?;
            let period_pv = report.option_price_discounted(strike, inst.option_type)?
                * accrual_fraction
                * notional;
            exports.push(CmsPeriodReplicationExport {
                fixing_date,
                payment_date,
                accrual_fraction,
                is_observed_fixing: false,
                observed_rate: None,
                report: Some(report),
                present_value: period_pv,
            });
        }
        Ok(exports)
    }
}

impl Pricer for CmsReplicationPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::CmsOption, ModelKey::StaticReplication)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let cms = finstack_quant_valuations_core::pricer::expect_inst::<CmsOption>(
            instrument,
            InstrumentType::CmsOption,
        )?;
        let exports = Self::export_periods(cms, market, as_of, cms.replication_support)?;
        let mut total = NeumaierAccumulator::new();
        for period in exports {
            total.add(period.present_value)?;
        }
        let pv = Money::from_model_value(total.get_total()?, cms.notional.currency())?;
        Ok(ValuationResult::stamped(cms.id(), as_of, pv))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let cms = finstack_quant_valuations_core::pricer::expect_inst::<CmsOption>(
            instrument,
            InstrumentType::CmsOption,
        )?;
        let exports = Self::export_periods(cms, market, as_of, cms.replication_support)?;
        let mut total = NeumaierAccumulator::new();
        for period in exports {
            total.add(period.present_value)?;
        }
        Ok((total.get_total()?, cms.notional.currency()))
    }
}
