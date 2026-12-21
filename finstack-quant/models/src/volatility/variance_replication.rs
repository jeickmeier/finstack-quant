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
//! ```
//!
//! where `Q(K)` is the discounted price of the OTM option struck at `K` (put
//! for `K < F`, call for `K > F`). The put/call split is at the **exact
//! forward** `F`: `F` is a quadrature node sampled from the same volatility
//! source, so the OTM integrand is continuous and its only kink sits on a
//! node. With the split at `F` the log-contract anchor correction
//! `(F/K₀ − 1) − ln(F/K₀)` of a `K₀`-split portfolio is exactly zero and does
//! not appear.
//!
//! # Integration mesh
//!
//! The integral is the continuous strike integral over the smile the
//! volatility callback interpolates, not a sum over the quoted strikes
//! alone. Cash-strike trapezoids (`(b − a)/2 · (Q(a)/a² + Q(b)/b²)` per panel)
//! run over the union of
//!
//! - the quoted strikes and the forward,
//! - a forward-centred refinement `F·exp(j·s/8)` for `|j| ≤ 64`, where
//!   `s = σ_F·√T` uses the volatility sampled at the forward, so the ATM
//!   option's ±8-standard-deviation body is resolved at an eighth of a
//!   standard deviation whatever the quoted spacing (an upward bias of about
//!   `(1/8)²/6 ≈ 0.26%` of the ATM variance from the kink at the forward),
//!   and
//! - the uniform synthetic wing nodes described below.
//!
//! Every node moves continuously with `F` and `T` and leaves the mesh only by
//! merging with an outer endpoint, so the replicated variance is continuous
//! in the forward and the expiry on any grid. On a coarse grid a quadrature
//! over the quoted strikes alone is not: its error is of the order of the
//! variance itself when the option's width `F·σ·√T` is small against the
//! strike spacing, and it changes with the forward's position between
//! strikes. A `K₀`-split portfolio on such a grid also jumps when the forward
//! crosses a quoted strike and can turn the replicated variance negative at
//! short expiries.
//!
//! # Wing truncation
//!
//! A real strike grid is finite. Deep-OTM options outside `[k_min, k_max]`
//! are recovered with synthetic wings: the implied volatility is held flat at
//! the edge value from `k_min / 3` to `k_min` and from `k_max` to `3·k_max`,
//! each sampled at 64 uniform panels. Without them a grid that does not reach
//! far into the wings biases forward variance **low**, silently. When even the
//! synthetic wings are too narrow to capture the tail a diagnostic is emitted.

use crate::types::OptionType;
use finstack_quant_core::{dates::Date, market_data::surfaces::VolSurface};

/// Minimum implied volatility considered a usable surface value.
///
/// A quote at or below this threshold at any sampled strike makes the
/// replication fail, including at the endpoints used for synthetic wings.
const MIN_USABLE_VOL: f64 = 1e-6;

/// Minimum forward / strike level treated as economically meaningful.
///
/// A forward at or below this level cannot split the replication portfolio,
/// so the integral returns a validation error.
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

/// Forward-centred refinement nodes per ATM total standard deviation `σ_F·√T`.
const REFINEMENT_NODES_PER_SD: f64 = 8.0;

/// Forward-centred refinement nodes on each side of the forward.
///
/// Together with [`REFINEMENT_NODES_PER_SD`] the refinement spans ±8 total
/// standard deviations, beyond which an OTM Black premium is below
/// `φ(8)·F·s ≈ 5e-15·F·s` and the remaining quoted and wing nodes suffice.
const REFINEMENT_NODES_PER_SIDE: usize = 64;

/// Upper bound on the Black option evaluations for one expiry of the Carr–Madan strip.
///
/// The bound covers every quoted strike, the forward node priced as both put
/// and call, the forward-centred refinement nodes on both sides and the
/// interior nodes of both synthetic wings. Nodes that coincide or fall
/// outside the wings are evaluated once or not at all, so the strip may
/// perform fewer evaluations.
///
/// # Arguments
///
/// * `strike_count` - Number of quoted strikes on the volatility surface grid.
///
/// # Errors
///
/// Rejects an undersized grid or an unrepresentable work count.
pub fn carr_madan_option_evaluations(strike_count: usize) -> finstack_quant_core::Result<usize> {
    strike_count
        .checked_add(2 + 2 * WING_SUBDIVISIONS + 2 * REFINEMENT_NODES_PER_SIDE)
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
/// Computes forward variance from a quoted strike grid using the
/// log-contract replication approach (Carr & Madan, 1998; Demeterfi et al., 1999).
/// The put/call split is at the forward and the strike integral runs over a
/// forward-centred refinement of the grid (see the module documentation), so
/// the result is continuous in `forward` and `time_to_expiry` for any grid
/// that straddles the forward.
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
///   and returning a finite positive annualized decimal volatility. It is
///   sampled at the quoted strikes, at the forward and at refinement strikes
///   between `k_min` and `k_max`; the synthetic wings reuse the edge values.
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

    let checked_vol = |k: f64| -> finstack_quant_core::Result<f64> {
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
        Ok(vol)
    };

    // --- Integration mesh: (strike, implied vol) nodes ------------------------
    //
    // Quoted strikes and the forward, the flat-vol synthetic wings and the
    // forward-centred refinement (module documentation, "Integration mesh").
    let k_min = strikes[0];
    let k_max = strikes[strikes.len() - 1];
    let lower = k_min / WING_EXTENSION_FACTOR;
    let upper = k_max * WING_EXTENSION_FACTOR;
    let mut nodes = Vec::with_capacity(
        strikes.len() + 1 + 2 * WING_SUBDIVISIONS + 2 * REFINEMENT_NODES_PER_SIDE,
    );
    for &k in strikes {
        nodes.push((k, checked_vol(k)?));
    }
    let vol_low = nodes[0].1;
    let vol_high = nodes[nodes.len() - 1].1;
    let forward_vol = checked_vol(forward)?;
    nodes.push((forward, forward_vol));

    let lower_step = (k_min - lower) / (WING_SUBDIVISIONS as f64);
    let upper_step = (upper - k_max) / (WING_SUBDIVISIONS as f64);
    for j in 0..WING_SUBDIVISIONS {
        nodes.push((lower + lower_step * (j as f64), vol_low));
        nodes.push((k_max + upper_step * ((j + 1) as f64), vol_high));
    }

    let log_step = forward_vol * time_to_expiry.sqrt() / REFINEMENT_NODES_PER_SD;
    for j in 1..=REFINEMENT_NODES_PER_SIDE {
        let offset = log_step * (j as f64);
        for k in [forward * (-offset).exp(), forward * offset.exp()] {
            if k <= lower || k >= upper {
                continue;
            }
            let vol = if k < k_min {
                vol_low
            } else if k > k_max {
                vol_high
            } else {
                checked_vol(k)?
            };
            nodes.push((k, vol));
        }
    }
    if !nodes.iter().all(|&(k, _)| k.is_finite() && k > 0.0) {
        return Err(invalid());
    }
    nodes.sort_by(|a, b| a.0.total_cmp(&b.0));
    nodes.dedup_by(|a, b| a.0.total_cmp(&b.0).is_eq());

    // --- Replication integral ∫ Q(K)/K² dK -------------------------------------
    //
    // OTM puts below the forward, OTM calls above it and the shared ATM value
    // at it. The integrand spans a wide dynamic range (deep-OTM option prices
    // are tiny, near-ATM prices are O(F·σ·√T)), so the accumulation uses
    // Neumaier compensation per the workspace summation invariant.
    let mut integral = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let mut previous: Option<(f64, f64)> = None;
    for &(k, vol) in &nodes {
        let integrand = otm_option_price(k, forward, vol, &bs_price_fn)? / (k * k);
        if let Some((a, integrand_a)) = previous {
            let width = finite_diff(k, a).ok_or_else(invalid)?;
            integral.add(0.5 * width * (integrand_a + integrand))?;
        }
        previous = Some((k, integrand));
    }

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

    let variance =
        (2.0 * (risk_free_rate * time_to_expiry).exp() / time_to_expiry) * integral.get_total()?;

    if variance.is_finite() && variance > 0.0 {
        Ok(variance)
    } else {
        Err(invalid())
    }
}

/// Price of the out-of-the-money option at mesh strike `k`.
///
/// The replication portfolio splits its put and call legs at the forward:
/// a put for `k < forward`, a call for `k > forward`. At the forward node the
/// put and call agree under put-call parity on a consistent forward, and their
/// average is used as the single ATM value.
#[inline]
fn otm_option_price(
    k: f64,
    forward: f64,
    vol: f64,
    bs_price_fn: &impl Fn(f64, f64, OptionType) -> finstack_quant_core::Result<f64>,
) -> finstack_quant_core::Result<f64> {
    if k < forward {
        bs_price_fn(k, vol, OptionType::Put)
    } else if k > forward {
        bs_price_fn(k, vol, OptionType::Call)
    } else {
        Ok(bs_price_fn(k, vol, OptionType::Put)?.midpoint(bs_price_fn(k, vol, OptionType::Call)?))
    }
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
    fn work_counts_include_the_forward_node_and_both_wings() {
        // 5 quoted strikes, the forward priced as put and call, 64 refinement
        // nodes and 64 interior wing nodes on each side.
        assert_eq!(carr_madan_option_evaluations(5).unwrap(), 263);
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
        // strike 3.4e286 × exp(50) fits, but upper wing points from
        // 3.50625e286 × exp(50) exceed the finite double range.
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

    /// The forward-split replication must reproduce vol² for a flat surface
    /// when the grid is fine and the forward falls between two grid strikes
    /// with a non-trivial carry (`r ≠ 0`).
    ///
    /// `spot` is chosen so the Black-Scholes forward `spot·e^{rT}` equals the
    /// `forward` argument, so the inserted forward node prices a consistent
    /// ATM option.
    #[test]
    fn test_carr_madan_flat_vol_off_grid_forward_fine_grid() {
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

    /// Five-strike SPX-style grid with 400-point panels and a flat 20% vol.
    const COARSE_GRID: [f64; 5] = [4400.0, 4800.0, 5200.0, 5600.0, 6000.0];

    fn coarse_flat_variance(forward: f64, time_to_expiry: f64) -> finstack_quant_core::Result<f64> {
        carr_madan_forward_variance(
            &COARSE_GRID,
            forward,
            0.0,
            time_to_expiry,
            |_, _| Ok(0.2),
            |strike, volatility, option_type| {
                bs_price(&crate::types::OptionMarketParams {
                    spot: forward,
                    strike,
                    rate: 0.0,
                    dividend_yield: 0.0,
                    volatility,
                    time_to_expiry,
                    option_type,
                })
            },
        )
    }

    /// A coarse grid still replicates flat-vol variance and stays continuous
    /// as the forward crosses a quoted strike.
    ///
    /// The flat Black log contract gives exactly σ² = 0.04. The 2e-4 budget
    /// (0.5% of variance) covers trapezoids at an eighth of a total standard
    /// deviation, which carry an upward bias of about (1/8)²/6 ≈ 0.26% of
    /// variance from the kink at the forward, plus the flat wings truncated
    /// at k_min/3 and 3·k_max. A quadrature over the five quoted strikes
    /// alone was off by up to 1.5e-3 here.
    ///
    /// Continuity: a forward move of 0.1 points changes the replicated
    /// variance by its forward slope times 0.1. Offline evaluation of the
    /// refined mesh gives a slope below 1e-6 per point, so 1e-6 bounds the
    /// gap with a wide margin. A K₀-split portfolio jumped by about 3.7e-3
    /// across 4800.
    #[test]
    fn coarse_grid_replication_is_accurate_and_continuous_across_strikes() {
        for forward in [
            4410.0, 4700.0, 4799.9, 4800.0, 4800.1, 5199.9, 5200.1, 5900.0,
        ] {
            let variance = coarse_flat_variance(forward, 1.0).expect("coarse strip");
            assert!(
                (variance - 0.04).abs() < 2e-4,
                "forward={forward} variance={variance}"
            );
        }
        for strike in [4800.0, 5200.0, 5600.0] {
            let below = coarse_flat_variance(strike - 0.1, 1.0).expect("below strike");
            let at = coarse_flat_variance(strike, 1.0).expect("at strike");
            let above = coarse_flat_variance(strike + 0.1, 1.0).expect("above strike");
            assert!(
                (below - at).abs() < 1e-6 && (above - at).abs() < 1e-6,
                "strike={strike} below={below} at={at} above={above}"
            );
        }
    }

    /// One-day to three-day expiries on a coarse grid: a K₀-split portfolio
    /// returned negative variance for a forward 300 points above its anchor
    /// (its half-weighted first strike under-counted the ITM call half of the
    /// anchor value). The strip must price, and its integrated variance σ²·T
    /// must grow with the expiry and stay within 1% of the flat Black value
    /// 0.04·T: the refinement resolves the one-day option width F·σ·√T ≈ 50
    /// points that 400-point quoted panels cannot.
    #[test]
    fn coarse_grid_short_expiries_price_with_increasing_total_variance() {
        for forward in [4700.5, 4790.0, 5100.5, 5500.5] {
            let mut previous = 0.0;
            for days in 1..=3 {
                let t = f64::from(days) / 365.0;
                let variance = coarse_flat_variance(forward, t).expect("short expiry strip");
                assert!(
                    variance * t > previous && (variance - 0.04).abs() < 4e-4,
                    "forward={forward} days={days} variance={variance}"
                );
                previous = variance * t;
            }
        }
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
