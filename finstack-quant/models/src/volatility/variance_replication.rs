//! Carr-Madan discrete variance replication integral.
//!
//! Provides a shared implementation of the log-contract replication approach
//! (Carr & Madan, 1998) used by both equity and FX variance swap pricers.
//!
//! # Methodology
//!
//! Fair forward variance is replicated from a static portfolio of out-of-the-money
//! options (Demeterfi-Derman-Kamal-Zou, 1999; Carr-Madan, 1998):
//!
//! ```text
//! σ²·T = (2·e^{rT}) · ∫₀^∞ Q(K)/K² dK
//!        − 2·[ (F/K₀ − 1) − ln(F/K₀) ]
//! ```
//!
//! where `Q(K)` is the price of the OTM option struck at `K` (put for `K < F`,
//! call for `K > F`) and `K₀` is the highest strike at or below the forward `F`.
//!
//! The anchor term `−2·[(F/K₀−1) − ln(F/K₀)]` is the **exact** Demeterfi
//! correction for the discrete portfolio being struck at `K₀` rather than
//! exactly at `F`; it is *not* the 2nd-order expansion `−(F/K₀−1)²`.
//!
//! # Wing truncation
//!
//! A real strike grid is finite, so the integral `∫₀^∞` is truncated to
//! `[k_min, k_max]`. The contribution of deep-OTM options outside the grid is
//! recovered with an explicit tail term: the implied volatility is held flat at
//! the edge value and the integrand is integrated over a synthetic wing
//! extension. Without this correction a grid that does not reach far into the
//! wings biases forward variance **low**, silently. When even the synthetic
//! wings are too narrow to capture the tail a diagnostic is emitted.

use crate::types::OptionType;
use finstack_quant_core::{dates::Date, market_data::surfaces::VolSurface};

/// Minimum implied volatility considered a usable surface value.
///
/// A quote at or below this threshold at any sampled strike makes the
/// replication fail, including at the endpoints used for synthetic wings.
const MIN_USABLE_VOL: f64 = 1e-6;

/// Minimum forward / strike level treated as economically meaningful.
///
/// A forward or anchor strike at or below this level cannot anchor the
/// log-contract correction, so the integral returns a validation error.
const MIN_USABLE_LEVEL: f64 = 1e-9;

/// Wing half-width (in log-moneyness) below which the strike grid is considered
/// too narrow to capture the variance tails even after synthetic extension.
///
/// `ln(F/k_min)` and `ln(k_max/F)` are each compared against this; a grid
/// reaching ±~3 forward-vol standard deviations is comfortably wider. A grid
/// narrower than this still produces a number, but the tail correction cannot
/// fully compensate, so a diagnostic is logged.
const MIN_WING_LOG_MONEYNESS: f64 = 0.35;

/// Factor by which the synthetic wing extends past the outermost quoted strike.
///
/// The lower wing runs from `k_min / WING_EXTENSION_FACTOR` up to `k_min`; the
/// upper wing from `k_max` to `k_max * WING_EXTENSION_FACTOR`. Flat-vol
/// extrapolation makes the integrand negligible well before these bounds for
/// any realistic surface, so the exact factor is not delicate.
const WING_EXTENSION_FACTOR: f64 = 3.0;

/// Number of trapezoidal sub-intervals used inside each synthetic wing.
const WING_SUBDIVISIONS: usize = 64;

/// Exact Black option evaluation count for one expiry of the fixed Carr–Madan strip.
///
/// # Arguments
///
/// * `strike_count` - Number of quoted strikes, including the anchor priced as both put
///   and call. Both synthetic wings include their boundary nodes separately.
///
/// # Errors
///
/// Rejects an undersized grid or an unrepresentable work count.
pub fn carr_madan_option_evaluations(strike_count: usize) -> finstack_quant_core::Result<usize> {
    strike_count
        .checked_add(1 + 2 * (WING_SUBDIVISIONS + 1))
        .filter(|_| strike_count >= 3)
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "invalid strike count for Carr-Madan replication".into(),
            )
        })
}

/// Resolve the time coordinate used to sample a dated Black strike grid.
///
/// # Arguments
///
/// * `surface` - Black strike grid with its source clock. A time-only grid uses
///   the contract's model clock.
/// * `as_of` - Valuation origin, which must match any dated quote clock.
/// * `end` - Future contractual endpoint of the replicated strip.
/// * `model_time` - Positive finite year fraction from valuation to the endpoint
///   used in option pricing. Preserve quote total variance when converting volatility.
/// * `held_origin` - Opening date of a frozen theta snapshot. Only a grid dated
///   at that opening may be held constant in time-to-expiry coordinates on a roll.
///   Ordinary pricing passes `None` and requires current-origin quotes.
///
/// # Errors
///
/// Rejects inconsistent origins or non-positive expiry times.
pub fn replication_quote_time(
    surface: &VolSurface,
    as_of: Date,
    end: Date,
    model_time: f64,
    held_origin: Option<Date>,
) -> finstack_quant_core::Result<f64> {
    let invalid = || {
        finstack_quant_core::Error::Validation(format!(
            "invalid variance replication clock for '{}' over {as_of} to {end}",
            surface.id()
        ))
    };
    if !model_time.is_finite() || model_time <= 0.0 || end <= as_of {
        return Err(invalid());
    }
    let Some(clock) = surface.expiry_clock() else {
        return Ok(model_time);
    };
    let time = if clock.get_reference_date() == as_of {
        clock.expiry_time(end)?
    } else if held_origin == Some(clock.get_reference_date()) && clock.get_reference_date() < as_of
    {
        clock
            .get_day_count()
            .year_fraction(as_of, end, clock.get_context().to_ctx()?)?
    } else {
        return Err(invalid());
    };
    if !time.is_finite() || time <= 0.0 {
        return Err(invalid());
    }
    Ok(time)
}

/// Carr-Madan discrete variance replication integral.
///
/// Computes forward variance from a discrete strike grid using the
/// log-contract replication approach (Carr & Madan, 1998; Demeterfi et al., 1999).
///
/// `vol_fn(t, k)` returns implied volatility at time `t` and strike `k`.
/// `bs_price_fn(strike, vol, option_type)` returns the Black-Scholes option price.
/// All other parameters (spot, rates, etc.) should be captured by the closures.
///
/// # Arguments
///
/// * `strikes` - At least three finite, strictly increasing positive strikes
///   in the same price units as `forward`; the grid must contain levels below
///   and above the forward.
/// * `forward` - Positive forward price for the option expiry, expressed in
///   the same units as `strikes`.
/// * `risk_free_rate` - Continuously compounded annual risk-free rate used to
///   convert the discounted option-price integral to forward variance.
/// * `time_to_expiry` - Positive option expiry in years.
/// * `vol_fn` - Implied-volatility surface queried as `(expiry_years, strike)`
///   and returning a finite positive annualized decimal volatility.
/// * `bs_price_fn` - Pricing callback receiving `(strike, volatility,
///   option_type)` and returning the discounted call or put value in the same
///   monetary units as the forward.
///
/// # Errors
///
/// Propagates volatility lookup and option pricing errors and rejects the replication if:
/// - the strike grid is too short, non-monotone, or non-finite,
/// - the forward is non-finite or non-positive,
/// - the surface returns a non-positive / sub-floor volatility for a sampled
///   strike (a broken surface is reported, not clamped — see the internal MIN_USABLE_VOL constant),
/// - the result is non-finite or non-positive.
pub fn carr_madan_forward_variance(
    strikes: &[f64],
    forward: f64,
    risk_free_rate: f64,
    time_to_expiry: f64,
    vol_fn: impl Fn(f64, f64) -> finstack_quant_core::Result<f64>,
    bs_price_fn: impl Fn(f64, f64, OptionType) -> finstack_quant_core::Result<f64>,
) -> finstack_quant_core::Result<f64> {
    let invalid = || {
        finstack_quant_core::Error::Validation("Carr-Madan replication requires usable strikes, positive volatility and finite positive replicated variance".into())
    };
    if strikes.len() < 3
        || !forward.is_finite()
        || forward <= MIN_USABLE_LEVEL
        || !risk_free_rate.is_finite()
        || !time_to_expiry.is_finite()
        || time_to_expiry <= 0.0
    {
        return Err(invalid());
    }

    // Strike grid must be strictly increasing and finite. Carr-Madan integration
    // assumes a monotone integration domain; non-monotonic or duplicate strikes
    // produce silently nonsensical variance because `dk` (the trapezoidal width)
    // becomes zero or negative.
    if !strikes.iter().all(|k| k.is_finite() && *k > 0.0) {
        return Err(invalid());
    }
    if !strikes.windows(2).all(|w| w[0] < w[1]) {
        return Err(invalid());
    }
    if strikes.first().is_none_or(|k| *k >= forward) || strikes.last().is_none_or(|k| *k <= forward)
    {
        return Err(invalid());
    }

    // Find the highest strike at or below the forward.
    let k0_idx = {
        let mut idx = 0usize;
        for (i, &k) in strikes.iter().enumerate() {
            if k <= forward {
                idx = i;
            } else {
                break;
            }
        }
        idx
    };
    // The anchor strike must be a genuine market level. A broken grid whose
    // anchor collapses to ~0 is reported rather than clamped into a
    // plausible-but-wrong variance.
    let k0 = strikes[k0_idx];
    if !k0.is_finite() || k0 <= MIN_USABLE_LEVEL {
        return Err(invalid());
    }

    // --- Replication integral ∫ Q(K)/K² dK over the quoted grid ---------------
    //
    // The integrand spans a wide dynamic range (deep-OTM option prices are tiny,
    // near-ATM prices are O(F·σ·√T)), so the trapezoidal accumulation uses
    // Neumaier compensation per the workspace summation invariant.
    //
    // Trapezoidal weights: interior points get the midpoint cell
    // `0.5·(k[i+1]−k[i−1])`; the two **endpoints** get a genuine HALF cell
    // (`0.5·(k₁−k₀)` and `0.5·(kₙ−k_{n-1})`). The endpoint sits exactly on the
    // grid boundary, so half its cell belongs to this core integral and the
    // other half is the first sub-interval of the wing-truncation correction
    // below. (The earlier code used a *full* endpoint cell — an ad-hoc implicit
    // tail; combined with an explicit wing term that would double-count the
    // boundary integrand.)
    let mut integral = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    for i in 0..strikes.len() {
        // Strike positivity already verified above; index is in range.
        let k = strikes[i];
        let dk = if i == 0 {
            // First endpoint: half of the first cell.
            0.5 * finite_diff(strikes[1], strikes[0]).ok_or_else(invalid)?
        } else if i + 1 == strikes.len() {
            // Last endpoint: half of the last cell.
            0.5 * finite_diff(strikes[i], strikes[i - 1]).ok_or_else(invalid)?
        } else {
            0.5 * finite_diff(strikes[i + 1], strikes[i - 1]).ok_or_else(invalid)?
        };

        let vol = vol_fn(time_to_expiry, k)?;
        // A non-positive or sub-floor vol at a sampled strike means the surface
        // is broken. Return an error instead of clamping to 1e-8 and
        // returning a plausible-but-wrong variance.
        if !vol.is_finite() || vol <= MIN_USABLE_VOL {
            tracing::debug!(
                target = "finstack_quant.variance_replication",
                strike = k,
                vol,
                "Carr-Madan replication: surface returned non-usable volatility; \
                 reporting failure rather than clamping"
            );
            return Err(invalid());
        }

        let qk = otm_option_price(k, k0_idx, i, vol, &bs_price_fn)?;
        integral.add((dk / (k * k)) * qk)?;
    }

    // --- Wing-truncation tail correction --------------------------------------
    //
    // The quoted grid stops at `k_min`/`k_max`; deep-OTM options outside it
    // still carry variance. Extend the integrand into both wings with the edge
    // implied vol held flat and integrate the synthetic extension. Skipping
    // this term biases forward variance low for a narrow grid.
    let k_min = strikes[0];
    let k_max = strikes[strikes.len() - 1];
    let vol_low = vol_fn(time_to_expiry, k_min)?;
    let vol_high = vol_fn(time_to_expiry, k_max)?;
    if !vol_low.is_finite()
        || vol_low <= MIN_USABLE_VOL
        || !vol_high.is_finite()
        || vol_high <= MIN_USABLE_VOL
    {
        return Err(invalid());
    }

    let lower_tail = wing_tail_integral(
        k_min / WING_EXTENSION_FACTOR,
        k_min,
        vol_low,
        OptionType::Put,
        &bs_price_fn,
    )?;
    let upper_tail = wing_tail_integral(
        k_max,
        k_max * WING_EXTENSION_FACTOR,
        vol_high,
        OptionType::Call,
        &bs_price_fn,
    )?;
    integral.add(lower_tail)?;
    integral.add(upper_tail)?;

    // Diagnostic: even with the synthetic wings, a grid that barely straddles
    // the forward cannot reproduce the full tail. Warn so a too-narrow surface
    // is visible rather than silently biasing variance low.
    let lower_wing_lm = (forward / k_min).ln();
    let upper_wing_lm = (k_max / forward).ln();
    if lower_wing_lm < MIN_WING_LOG_MONEYNESS || upper_wing_lm < MIN_WING_LOG_MONEYNESS {
        tracing::warn!(
            target = "finstack_quant.variance_replication",
            k_min,
            k_max,
            forward,
            lower_wing_log_moneyness = lower_wing_lm,
            upper_wing_log_moneyness = upper_wing_lm,
            min_wing_log_moneyness = MIN_WING_LOG_MONEYNESS,
            "Carr-Madan replication: strike grid is narrow; the wing-truncation \
             correction may not fully capture the variance tails (forward variance \
             biased low)"
        );
    }

    // Exact Demeterfi anchor term (see `demeterfi_anchor`).
    let anchor = demeterfi_anchor(forward, k0, time_to_expiry);

    let variance = (2.0 * (risk_free_rate * time_to_expiry).exp() / time_to_expiry)
        * integral.get_total()?
        - anchor;

    if variance.is_finite() && variance > 0.0 {
        Ok(variance)
    } else {
        Err(invalid())
    }
}

/// Exact Demeterfi log-contract anchor correction.
///
/// The discrete replication portfolio is struck at `K₀` (the highest grid
/// strike at or below the forward `F`), not exactly at `F`. The correction for
/// that offset is the **exact** log-contract expression
///
/// ```text
/// (2/T) · [ (F/K₀ − 1) − ln(F/K₀) ]
/// ```
///
/// from Demeterfi-Derman-Kamal-Zou (1999), eq. for the "cash flow from
/// rebalancing". The earlier code used the 2nd-order Taylor expansion
/// `(1/T)·(F/K₀ − 1)²`, which under-corrects (the omitted 3rd-order term is
/// `−(1/3T)(F/K₀−1)³`) and biases forward variance whenever the forward does
/// not land exactly on a grid strike.
///
/// `forward` and `k0` are pre-validated by the caller to be finite and
/// `> MIN_USABLE_LEVEL`, and `t > 0`, so `F/K₀` is finite, positive, and the
/// logarithm is well defined.
#[inline]
fn demeterfi_anchor(forward: f64, k0: f64, t: f64) -> f64 {
    let moneyness = forward / k0;
    (2.0 / t) * ((moneyness - 1.0) - moneyness.ln())
}

/// Price of the out-of-the-money option used at grid index `i`.
///
/// The Demeterfi replication portfolio splits the put/call legs at the **anchor
/// strike** `K₀` (`= strikes[k0_idx]`), not at the forward `F`:
///
/// - `i < k0_idx` (`K < K₀`): put,
/// - `i > k0_idx` (`K > K₀`): call,
/// - `i == k0_idx` (`K = K₀`): the boundary cell straddles `K₀`, so the put and
///   call are averaged.
///
/// Splitting at `F` instead of `K₀` (the prior behavior) priced every strike in
/// `(K₀, F)` as a put when the replication portfolio requires a call there. By
/// put-call parity that mis-prices each such strike by `e^{-rT}(F − K)`, and
/// the resulting integral error `(2e^{rT}/T)∫_{K₀}^{F}(F-K)/K² dK` is a *fixed*
/// bias that does **not** vanish as the strike grid is refined — i.e. the
/// replication converged to the wrong variance.
#[inline]
fn otm_option_price(
    k: f64,
    k0_idx: usize,
    i: usize,
    vol: f64,
    bs_price_fn: &impl Fn(f64, f64, OptionType) -> finstack_quant_core::Result<f64>,
) -> finstack_quant_core::Result<f64> {
    use std::cmp::Ordering;
    match i.cmp(&k0_idx) {
        Ordering::Equal => Ok(bs_price_fn(k, vol, OptionType::Put)?.midpoint(bs_price_fn(
            k,
            vol,
            OptionType::Call,
        )?)),
        Ordering::Less => bs_price_fn(k, vol, OptionType::Put),
        Ordering::Greater => bs_price_fn(k, vol, OptionType::Call),
    }
}

/// Trapezoidal integral of `Q(K)/K²` over a synthetic wing `[lo, hi]`.
///
/// The implied volatility is held flat at `vol` (the edge value) — consistent
/// with the flat-strike extrapolation a volatility surface applies past its
/// outermost quote anyway. `option_type` is `Put` for the lower wing and
/// `Call` for the upper wing (both deep OTM throughout the wing).
///
/// Fail if the grid or any sampled option premium cannot be resolved.
fn wing_tail_integral(
    lo: f64,
    hi: f64,
    vol: f64,
    option_type: OptionType,
    bs_price_fn: &impl Fn(f64, f64, OptionType) -> finstack_quant_core::Result<f64>,
) -> finstack_quant_core::Result<f64> {
    if !lo.is_finite() || !hi.is_finite() || hi <= lo || lo <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "invalid replication wing range".into(),
        ));
    }
    let n = WING_SUBDIVISIONS;
    let step = (hi - lo) / (n as f64);
    let mut acc = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    for j in 0..=n {
        let k = lo + step * (j as f64);
        let integrand = bs_price_fn(k, vol, option_type)? / (k * k);
        // Trapezoidal weights: endpoints get half weight.
        let weight = if j == 0 || j == n { 0.5 } else { 1.0 };
        acc.add(weight * step * integrand)?;
    }
    acc.get_total()
}

/// `a - b`, but `None` if the result is non-finite.
///
/// `f64` subtraction never panics, but a non-finite difference (e.g. from an
/// infinite strike that slipped past validation) must not silently poison the
/// integral.
#[inline]
fn finite_diff(a: f64, b: f64) -> Option<f64> {
    let d = a - b;
    d.is_finite().then_some(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::closed_form::bs_price;

    #[test]
    fn work_counts_include_the_double_anchor_and_both_wings() {
        assert_eq!(carr_madan_option_evaluations(5).unwrap(), 136);
        assert!(carr_madan_option_evaluations(2).is_err());
        assert!(carr_madan_option_evaluations(usize::MAX).is_err());
    }

    fn flat_option(
        strike: f64,
        volatility: f64,
        option_type: OptionType,
    ) -> finstack_quant_core::Result<f64> {
        bs_price(&crate::types::OptionMarketParams {
            spot: 100.0,
            strike,
            rate: 0.0,
            dividend_yield: 0.0,
            volatility,
            time_to_expiry: 1.0,
            option_type,
        })
    }

    /// A wide, dense strike grid spanning deep into both wings. With this grid
    /// the discrete replication should reproduce flat-vol variance tightly.
    fn wide_grid() -> Vec<f64> {
        (10..=400).map(|k| k as f64).collect()
    }

    fn overflowing_wing() -> finstack_quant_core::Result<f64> {
        // Equal rates hold the forward fixed. The last quoted discounted
        // strike 3.4e286 × exp(50) fits, but the first interior upper wing
        // point 3.50625e286 × exp(50) exceeds the finite double range.
        carr_madan_forward_variance(
            &[8e285, 1e286, 3.4e286],
            1e286,
            -50.,
            1.,
            |_, _| Ok(0.2),
            |strike, volatility, option_type| {
                bs_price(&crate::types::OptionMarketParams {
                    spot: 1e286,
                    strike,
                    rate: -50.,
                    dividend_yield: -50.,
                    volatility,
                    time_to_expiry: 1.,
                    option_type,
                })
            },
        )
    }

    #[test]
    fn replication_propagates_failed_wing_premium() {
        let err = overflowing_wing().expect_err("out-of-range discounted option strike");
        assert!(err.to_string().contains("discounted strike"), "{err}");
    }

    #[test]
    fn test_carr_madan_atm_flat_vol() {
        let vol = 0.20;
        let t = 1.0;
        let fwd = 100.0;
        let r = 0.05;
        let strikes = wide_grid();
        // First case retains the original input with a split at spot. The
        // second supplies the prepaid forward consistent with the 5% rate.
        for (spot, expected) in [(100.0, 0.0425421927520482), (95.1229424500714, 0.04)] {
            let vol_fn = |_t: f64, _k: f64| Ok(vol);
            let bs_fn = |k: f64, v: f64, opt: OptionType| {
                bs_price(&crate::types::OptionMarketParams {
                    spot,
                    strike: k,
                    rate: r,
                    dividend_yield: 0.0,
                    volatility: v,
                    time_to_expiry: t,
                    option_type: opt,
                })
            };
            let variance = carr_madan_forward_variance(&strikes, fwd, r, t, vol_fn, bs_fn)
                .expect("Expected Some variance");
            // Annual variance from the Black log contract. The unit-spaced
            // strike quadrature admits two basis points of variance error.
            assert!(
                (variance - expected).abs() < 2e-4,
                "spot={spot} variance={variance}"
            );
        }
    }

    #[test]
    fn one_sided_strike_grids_are_rejected() {
        let vol_fn = |_t: f64, _k: f64| Ok(0.2);
        let bs_fn = |k: f64, v: f64, opt: OptionType| {
            bs_price(&crate::types::OptionMarketParams {
                spot: 100.0,
                strike: k,
                rate: 0.0,
                dividend_yield: 0.0,
                volatility: v,
                time_to_expiry: 1.0,
                option_type: opt,
            })
        };
        assert!(
            carr_madan_forward_variance(&[110.0, 120.0, 130.0], 100.0, 0.0, 1.0, vol_fn, bs_fn,)
                .is_err()
        );
        assert!(
            carr_madan_forward_variance(&[70.0, 80.0, 90.0], 100.0, 0.0, 1.0, vol_fn, bs_fn,)
                .is_err()
        );
    }

    #[test]
    fn test_demeterfi_anchor_is_exact_not_taylor() {
        // Offline Demeterfi–Derman–Kamal–Zou log-contract values at
        // K0=100 and T=0.75. Even the smallest Taylor gap exceeds 1e-8.
        for (forward, expected) in [
            (100.6, 4.7808859873430434e-5),
            (102.5, 0.0008196997590093253),
            (109.0, 0.010192810023860447),
            (95.0, 0.0034487850334680896),
        ] {
            let actual = demeterfi_anchor(forward, 100.0, 0.75);
            assert!(
                (actual - expected).abs() < 1e-14,
                "forward={forward} anchor={actual}"
            );
        }
    }

    /// The exact anchor must drive the replicated variance to vol² for a flat
    /// surface when the grid is fine (discretization error negligible) and the
    /// forward is non-trivial (`r ≠ 0`). This is the end-to-end counterpart to
    /// `test_demeterfi_anchor_is_exact_not_taylor`.
    ///
    /// `spot` is chosen so the Black-Scholes forward `spot·e^{rT}` equals the
    /// `forward` argument — otherwise the option prices would encode a
    /// different forward than the anchor uses and the test would conflate that
    /// mismatch with the anchor it is meant to pin down.
    #[test]
    fn test_carr_madan_flat_vol_with_exact_anchor_fine_grid() {
        let vol = 0.25_f64;
        let t = 0.75_f64;
        let r = 0.03_f64;
        let fwd = 100.6_f64;
        let spot = 98.36177446164963;
        // Fine grid: 0.1 spacing — trapezoidal error well below 1e-4 in variance.
        let strikes: Vec<f64> = (1..=4000).map(|i| 0.1 * (i as f64)).collect();
        let vol_fn = |_t: f64, _k: f64| Ok(vol);
        let bs_fn = |k: f64, v: f64, opt: OptionType| {
            bs_price(&crate::types::OptionMarketParams {
                spot,
                strike: k,
                rate: r,
                dividend_yield: 0.0,
                volatility: v,
                time_to_expiry: t,
                option_type: opt,
            })
        };

        let variance = carr_madan_forward_variance(&strikes, fwd, r, t, vol_fn, bs_fn)
            .expect("Expected Some variance");
        // Continuous flat Black variance, allowing the original 5 bp
        // quadrature budget for a finite strike grid.
        assert!((variance - 0.0625).abs() < 5e-4, "variance={variance}");
    }

    /// Regression for [P5-6](b): a strike grid that does not reach into the
    /// wings biases forward variance LOW unless a tail correction is applied.
    ///
    /// Failure mode locked in: without the wing-truncation term a narrow grid
    /// systematically under-reports flat-vol variance. With the correction the
    /// narrow-grid result is materially closer to vol².
    #[test]
    fn test_carr_madan_wing_truncation_recovers_low_bias() {
        let vol = 0.20;
        let t = 1.0;
        let fwd = 100.0;
        let r = 0.0;
        let spot = fwd;
        let vol_fn = |_t: f64, _k: f64| Ok(vol);
        let bs_fn = |k: f64, v: f64, opt: OptionType| {
            bs_price(&crate::types::OptionMarketParams {
                spot,
                strike: k,
                rate: r,
                dividend_yield: 0.0,
                volatility: v,
                time_to_expiry: t,
                option_type: opt,
            })
        };

        // Narrow grid: only ±~18% around the forward — well inside the wings.
        let narrow: Vec<f64> = (82..=118).map(|k| k as f64).collect();
        let narrow_var = carr_madan_forward_variance(&narrow, fwd, r, t, vol_fn, bs_fn)
            .expect("narrow-grid variance");

        // The corrected narrow-grid variance should be close to vol². Before
        // the fix the same grid under-reported by several percent of variance.
        let target = 0.04;
        assert!(
            (narrow_var - target).abs() < 0.10 * target,
            "wing-truncation correction should keep narrow-grid variance near \
             vol²={target}, got {narrow_var}"
        );
        // And it must not collapse to a grossly low value.
        assert!(
            narrow_var > 0.5 * target,
            "narrow-grid variance must not be biased far below vol²: got {narrow_var}"
        );
    }

    /// Regression for [P5-6](a): the replication integral must accumulate with
    /// compensated (Neumaier) summation over a wide-dynamic-range strike grid.
    ///
    /// Failure mode locked in: a very fine, very wide grid mixes O(1e1) ATM
    /// integrand cells with O(1e-12) deep-wing cells; naive `+=` loses the
    /// small terms. The compensated result must match flat-vol variance.
    #[test]
    fn test_carr_madan_compensated_summation_on_fine_wide_grid() {
        let vol = 0.30;
        let t = 2.0;
        let fwd = 100.0;
        let r = 0.0;
        let spot = fwd;
        let vol_fn = |_t: f64, _k: f64| Ok(vol);
        let bs_fn = |k: f64, v: f64, opt: OptionType| {
            bs_price(&crate::types::OptionMarketParams {
                spot,
                strike: k,
                rate: r,
                dividend_yield: 0.0,
                volatility: v,
                time_to_expiry: t,
                option_type: opt,
            })
        };

        // ~8000 strikes from deep ITM to deep OTM: a wide dynamic range.
        let fine: Vec<f64> = (1..=8000).map(|i| 1.0 + 0.25 * (i as f64)).collect();
        let variance = carr_madan_forward_variance(&fine, fwd, r, t, vol_fn, bs_fn)
            .expect("fine-grid variance");
        // Continuous flat Black variance, allowing the original 5 bp
        // quadrature budget for a finite strike grid.
        assert!((variance - 0.09).abs() < 5e-4, "variance={variance}");
    }

    /// Regression for [P5-6](low) / item 5: a broken vol surface returning a
    /// near-zero volatility for a sampled strike must surface as `None`, not be
    /// silently clamped to 1e-8 and turned into a plausible-but-wrong variance.
    #[test]
    fn test_carr_madan_reports_broken_surface_instead_of_clamping() {
        let t = 1.0;
        let fwd = 100.0;
        let r = 0.0;
        let spot = fwd;
        let bs_fn = |k: f64, v: f64, opt: OptionType| {
            bs_price(&crate::types::OptionMarketParams {
                spot,
                strike: k,
                rate: r,
                dividend_yield: 0.0,
                volatility: v,
                time_to_expiry: t,
                option_type: opt,
            })
        };
        let strikes = wide_grid();

        let unqualified = |_: f64, _: f64| {
            Err(finstack_quant_core::Error::Validation(
                "different displacements".into(),
            ))
        };
        let error = carr_madan_forward_variance(&strikes, fwd, r, t, unqualified, bs_fn)
            .expect_err("surface error must reach the replication caller");
        assert!(error.to_string().contains("different displacements"));

        // Surface returns zero vol everywhere: broken.
        let zero_vol = |_t: f64, _k: f64| Ok(0.0);
        assert!(
            carr_madan_forward_variance(&strikes, fwd, r, t, zero_vol, bs_fn).is_err(),
            "a zero-volatility surface must be reported as an error, not clamped"
        );

        // Surface returns a NaN vol for one strike: broken.
        let nan_at_120 = |_t: f64, k: f64| {
            Ok(if (k - 120.0).abs() < 1e-9 {
                f64::NAN
            } else {
                0.2
            })
        };
        assert!(
            carr_madan_forward_variance(&strikes, fwd, r, t, nan_at_120, bs_fn).is_err(),
            "a NaN volatility at a sampled strike must be reported as an error"
        );
    }

    #[test]
    fn test_carr_madan_rejects_too_few_strikes() {
        let vol_fn = |_t: f64, _k: f64| Ok(0.2);
        let bs_fn = flat_option;
        assert!(
            carr_madan_forward_variance(&[100.0, 101.0], 100.0, 0.05, 1.0, vol_fn, bs_fn).is_err()
        );
    }

    #[test]
    fn test_carr_madan_rejects_invalid_forward() {
        let vol_fn = |_t: f64, _k: f64| Ok(0.2);
        let bs_fn = flat_option;
        let strikes: Vec<f64> = (50..=150).map(|k| k as f64).collect();
        assert!(carr_madan_forward_variance(&strikes, f64::NAN, 0.05, 1.0, vol_fn, bs_fn).is_err());
        assert!(carr_madan_forward_variance(&strikes, -1.0, 0.05, 1.0, vol_fn, bs_fn).is_err());
    }

    #[test]
    fn test_carr_madan_rejects_invalid_time() {
        let vol_fn = |_t: f64, _k: f64| Ok(0.2);
        let bs_fn = flat_option;
        let strikes: Vec<f64> = (50..=150).map(|k| k as f64).collect();
        assert!(
            carr_madan_forward_variance(&strikes, 100.0, 0.05, 0.0, vol_fn, bs_fn).is_err(),
            "zero time to expiry must be rejected"
        );
        assert!(
            carr_madan_forward_variance(&strikes, 100.0, 0.05, f64::NAN, vol_fn, bs_fn).is_err(),
            "non-finite time to expiry must be rejected"
        );
    }

    #[test]
    fn test_carr_madan_rejects_non_monotonic_strike_grid() {
        let vol_fn = |_t: f64, _k: f64| Ok(0.2);
        let bs_fn = flat_option;
        // Non-monotonic — third entry breaks the ordering
        let strikes = vec![80.0, 100.0, 95.0, 120.0];
        assert!(
            carr_madan_forward_variance(&strikes, 100.0, 0.05, 1.0, vol_fn, bs_fn).is_err(),
            "non-monotonic strike grid must be rejected"
        );
        // Duplicate strike — the dk for the duplicate is zero
        let dup_strikes = vec![80.0, 100.0, 100.0, 120.0];
        assert!(
            carr_madan_forward_variance(&dup_strikes, 100.0, 0.05, 1.0, vol_fn, bs_fn).is_err(),
            "duplicate strikes must be rejected"
        );
    }

    #[test]
    fn test_carr_madan_rejects_non_finite_strike() {
        let vol_fn = |_t: f64, _k: f64| Ok(0.2);
        let bs_fn = flat_option;
        let strikes = vec![80.0, f64::NAN, 120.0];
        assert!(carr_madan_forward_variance(&strikes, 100.0, 0.05, 1.0, vol_fn, bs_fn).is_err());
    }
}
