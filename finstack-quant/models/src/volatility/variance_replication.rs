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
//! Between the outermost quoted strikes the integral is the continuous strike
//! integral over the smile the volatility callback interpolates, not a sum
//! over the quoted strikes alone. Cash-strike trapezoids
//! (`(b − a)/2 · (Q(a)/a² + Q(b)/b²)` per panel) run over the union of
//!
//! - the quoted strikes and the forward, and
//! - a forward-centred refinement `F·exp(j·s/8)` for `|j| ≤ 64`, where
//!   `s = σ_F·√T` uses the volatility sampled at the forward, so the ATM
//!   option's ±8-standard-deviation body is resolved at an eighth of a
//!   standard deviation whatever the quoted spacing (an upward bias of about
//!   `(1/8)²/6 ≈ 0.26%` of the ATM variance from the kink at the forward).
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
//! # Wings
//!
//! Options struck outside `[k_min, k_max]` carry variance too. They are valued
//! with the implied volatility held flat at each edge, down to a strike of
//! zero and up to infinity. A flat-volatility wing of Black premiums has a
//! bounded one-dimensional form, so it needs no synthetic strikes and no
//! cutoff.
//!
//! The flat continuation is a model assumption. A surface quoted over a narrow
//! range takes most of a long-dated variance from it: for strikes 80% to 120%
//! of the forward, five years and 50% volatility, the wings are three quarters
//! of the total. Quote strikes further out when the smile there matters.

use crate::types::OptionType;
use finstack_quant_core::{
    dates::Date,
    market_data::surfaces::VolSurface,
    math::{
        integration::adaptive_simpson, special_functions::norm_cdf_unchecked,
        stable_positive_log_ratio, summation::NeumaierAccumulator,
    },
};

/// Minimum implied volatility considered a usable surface value.
///
/// A quote at or below this threshold at any sampled strike makes the
/// replication fail, including at the endpoints whose volatility the wings hold.
const MIN_USABLE_VOL: f64 = 1e-6;

/// Minimum forward / strike level treated as economically meaningful.
///
/// A forward at or below this level cannot split the replication portfolio,
/// so the integral returns a validation error.
const MIN_USABLE_LEVEL: f64 = 1e-9;

/// Absolute budget of each flat wing's probability integral, which lies
/// between zero and one. In annual variance it is this times `σ_edge²`.
const WING_TOLERANCE: f64 = 1e-11;

/// Deepest bisection of a wing's adaptive Simpson panel.
const WING_MAX_DEPTH: usize = 40;

/// Limit on the samples of one wing panel. Edges and widths met in
/// practice take a few hundred.
const WING_MAX_EVALUATIONS: usize = 4_096;

/// Forward-centred refinement nodes per ATM total standard deviation `σ_F·√T`.
const REFINEMENT_NODES_PER_SD: f64 = 8.0;

/// Forward-centred refinement nodes on each side of the forward.
///
/// Together with [`REFINEMENT_NODES_PER_SD`] the refinement spans ±8 total
/// standard deviations, beyond which an OTM Black premium is below
/// `φ(8)·F·s ≈ 5e-15·F·s` and the remaining quoted nodes suffice.
const REFINEMENT_NODES_PER_SIDE: usize = 64;

/// Upper bound on the Black option evaluations for one expiry of the Carr–Madan strip.
///
/// The bound covers every quoted strike, the forward node priced as both put
/// and call and the forward-centred refinement nodes on both sides. Nodes that
/// coincide or fall outside the quoted range are evaluated once or not at all,
/// so the strip may perform fewer evaluations. The wings price no options;
/// each costs a few hundred normal probabilities.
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
        .checked_add(2 + 2 * REFINEMENT_NODES_PER_SIDE)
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
/// forward-centred refinement of the grid, plus flat-volatility wings from the
/// outermost strikes to zero and infinity (see the module documentation). The
/// result is continuous in `forward` and `time_to_expiry` for any grid that
/// straddles the forward.
///
/// `vol_fn(t, k)` returns implied volatility at time `t` and strike `k`.
/// `bs_price_fn(strike, vol, option_type)` returns the Black-Scholes option price
/// on the same forward, expiry and discounting: the wings are computed from
/// `forward` and `time_to_expiry` alone, without the callback.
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
///   between `k_min` and `k_max`; the wings hold the edge values.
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
    // Quoted strikes, the forward and the forward-centred refinement (module
    // documentation, "Integration mesh").
    let k_min = strikes[0];
    let k_max = strikes[strikes.len() - 1];
    let mut nodes = Vec::with_capacity(strikes.len() + 1 + 2 * REFINEMENT_NODES_PER_SIDE);
    for &k in strikes {
        nodes.push((k, checked_vol(k)?));
    }
    let vol_low = nodes[0].1;
    let vol_high = nodes[nodes.len() - 1].1;
    let forward_vol = checked_vol(forward)?;
    nodes.push((forward, forward_vol));

    let log_step = forward_vol * time_to_expiry.sqrt() / REFINEMENT_NODES_PER_SD;
    for j in 1..=REFINEMENT_NODES_PER_SIDE {
        let offset = log_step * (j as f64);
        for k in [forward * (-offset).exp(), forward * offset.exp()] {
            if k > k_min && k < k_max {
                nodes.push((k, checked_vol(k)?));
            }
        }
    }
    nodes.sort_by(|a, b| a.0.total_cmp(&b.0));
    nodes.dedup_by(|a, b| a.0.total_cmp(&b.0).is_eq());

    // --- Replication integral ∫ Q(K)/K² dK -------------------------------------
    //
    // OTM puts below the forward, OTM calls above it and the shared ATM value
    // at it. The integrand spans a wide dynamic range (deep-OTM option prices
    // are tiny, near-ATM prices are O(F·σ·√T)), so the accumulation uses
    // Neumaier compensation per the workspace summation invariant.
    let mut integral = NeumaierAccumulator::new();
    let mut previous: Option<(f64, f64)> = None;
    for &(k, vol) in &nodes {
        let integrand = otm_option_price(k, forward, vol, &bs_price_fn)? / (k * k);
        if let Some((a, integrand_a)) = previous {
            let width = finite_diff(k, a).ok_or_else(invalid)?;
            integral.add(0.5 * width * (integrand_a + integrand))?;
        }
        previous = Some((k, integrand));
    }

    let strip =
        (2.0 * (risk_free_rate * time_to_expiry).exp() / time_to_expiry) * integral.get_total()?;
    let put_wing = flat_wing_variance(k_min, forward, vol_low, time_to_expiry)?;
    let call_wing = flat_wing_variance(k_max, forward, vol_high, time_to_expiry)?;
    tracing::debug!(
        target = "finstack_quant.variance_replication",
        k_min,
        k_max,
        forward,
        strip,
        put_wing,
        call_wing,
        "Carr-Madan replication: annual variance from the quoted range and the flat wings"
    );
    let variance = strip + put_wing + call_wing;

    if variance.is_finite() && variance > 0.0 {
        Ok(variance)
    } else {
        Err(invalid())
    }
}

/// Annual variance carried by one flat-volatility wing, from the outermost
/// quoted strike to zero or to infinity.
///
/// With `x = K/F`, the derivative of the normalized Black premium in total
/// standard deviation `s` is `φ(d₁)`, and `φ(d₁)/x = φ(d₂)`. Integrating over
/// the wing's strikes and then from zero to `v = σ√T`, with `s = v·u`, gives
///
/// ```text
/// (2/T)·∫_wing Q(K)/K² dK = σ²·∫₀¹ 2u·Φ(η·(ℓ/(v·u) + v·u/2)) du,   ℓ = ln(K_edge/F)
/// ```
///
/// for undiscounted `Q`, with `η = 1` for the put wing and `−1` for the call
/// wing. The integrand is positive and vanishes at `u = 0`, so nothing
/// cancels. A wing whose probability never exceeds [`WING_TOLERANCE`] is
/// below the numerical budget and returns zero.
fn flat_wing_variance(
    edge_strike: f64,
    forward: f64,
    edge_vol: f64,
    time_to_expiry: f64,
) -> finstack_quant_core::Result<f64> {
    let log_moneyness = stable_positive_log_ratio(edge_strike, forward)?;
    let total_sd = edge_vol * time_to_expiry.sqrt();
    let side = -log_moneyness.signum();
    let probability = |u: f64| {
        let sd = total_sd * u;
        norm_cdf_unchecked(side * (log_moneyness / sd + 0.5 * sd))
    };
    // The put-wing probability rises with `u`. The call-wing one peaks where
    // `sd² = 2ℓ`; a node there keeps a narrow peak from being missed.
    let peak = if log_moneyness > 0.0 {
        ((2.0 * log_moneyness).sqrt() / total_sd).min(1.0)
    } else {
        1.0
    };
    if probability(peak) <= WING_TOLERANCE {
        return Ok(0.0);
    }
    let integrand = |u: f64| {
        let weighted = if u > 0.0 {
            2.0 * u * probability(u)
        } else {
            0.0
        };
        // A subnormal sample cannot carry a Simpson panel's weight.
        Ok(if weighted < f64::MIN_POSITIVE {
            0.0
        } else {
            weighted
        })
    };
    let panel = |from: f64, to: f64| {
        adaptive_simpson(
            integrand,
            from,
            to,
            0.5 * WING_TOLERANCE,
            WING_MAX_DEPTH,
            WING_MAX_EVALUATIONS,
        )
    };
    Ok(edge_vol * edge_vol * (panel(0.0, peak)? + panel(peak, 1.0)?))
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
    fn work_counts_include_the_forward_node_and_the_refinement() {
        // 5 quoted strikes, the forward priced as put and call and 64
        // refinement nodes on each side. The wings price no options.
        assert_eq!(carr_madan_option_evaluations(5).unwrap(), 135);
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

    #[test]
    fn replication_propagates_failed_strip_premium() {
        // Equal rates hold the forward fixed. The last quoted strike
        // 3.6e286 × exp(50) exceeds the finite double range.
        let err = carr_madan_forward_variance(
            &[8e285, 9e285, 3.6e286],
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
        .expect_err("out-of-range discounted option strike");
        assert!(err.to_string().contains("discounted strike"), "{err}");
    }

    /// Annual variance of each flat-volatility wing against closed-form
    /// truncated lognormal moments, evaluated offline with
    /// `z = (ln(K/F) + v²/2)/v` and `v = σ√T`:
    /// `∫₀^K P/k² dk = v(zΦ(z) + φ(z)) − Φ(z) + (F/K)Φ(z − v)` and
    /// `∫_K^∞ C/k² dk = (F/K)Φ(v − z) − Φ(−z) − v(φ(z) − zΦ(−z))`, times `2/T`.
    ///
    /// The one-year rows are the fixture of record MODELS-ANALYTIC-21. The
    /// five-year rows are the wings of an 80 to 120 grid at 50% volatility.
    /// In the last pair the upper integrand has a narrow peak near zero total
    /// standard deviation.
    #[test]
    fn flat_wings_match_truncated_lognormal_moments() {
        for (edge, volatility, time, expected) in [
            (0.8, 0.25, 1.0, 0.0069754572297150985),
            (1.2, 0.25, 1.0, 0.007201193926199084),
            (0.8, 0.5, 5.0, 0.1260629000405287),
            (1.2, 0.5, 5.0, 0.06238666830189096),
            (0.99, 4.0, 1.0, 14.139742363994362),
            (1.01, 4.0, 1.0, 1.8221751070006067),
        ] {
            let actual = flat_wing_variance(edge, 1.0, volatility, time).expect("wing");
            assert!(
                (actual - expected).abs() < 2e-9 * volatility * volatility,
                "edge={edge} volatility={volatility} time={time} wing={actual}"
            );
        }
    }

    /// Both wing estimates are zero to their numerical budget when the strike
    /// edge is tens of standard deviations away, as on the daily expiries of
    /// a variance swap.
    #[test]
    fn far_edges_have_no_wing() {
        for edge in [0.1, 6.0] {
            let wing = flat_wing_variance(edge, 1.0, 0.2, 1.0 / 365.0).expect("far wing");
            assert_eq!(wing, 0.0);
        }
    }

    /// A flat surface has annual variance σ² whatever strikes it is quoted
    /// at, because the wings hold the edge volatility to zero and infinity.
    ///
    /// The 0.5% budget covers the trapezoids' upward bias of about 0.26%.
    /// Wings stopped at `k_min/3` and `3·k_max` left out 13% of the variance
    /// in the first case, 3.3 volatility points.
    #[test]
    fn flat_variance_does_not_depend_on_the_quoted_range() {
        for (strikes, volatility, time, expected) in [
            (vec![80.0, 90.0, 100.0, 110.0, 120.0], 0.5, 5.0, 0.25),
            (vec![50.0, 75.0, 100.0, 125.0, 150.0], 0.5, 5.0, 0.25),
            (vec![30.0, 100.0, 250.0], 0.5, 5.0, 0.25),
            (vec![80.0, 100.0, 120.0], 0.4, 5.0, 0.16),
            (vec![90.0, 100.0, 110.0], 1.0, 1.0, 1.0),
        ] {
            let variance = carr_madan_forward_variance(
                &strikes,
                100.0,
                0.0,
                time,
                |_, _| Ok(volatility),
                |strike, volatility, option_type| {
                    bs_price(&crate::types::OptionMarketParams {
                        spot: 100.0,
                        strike,
                        rate: 0.0,
                        dividend_yield: 0.0,
                        volatility,
                        time_to_expiry: time,
                        option_type,
                    })
                },
            )
            .expect("flat strip");
            assert!(
                (variance - expected).abs() < 5e-3 * expected,
                "strikes={strikes:?} volatility={volatility} variance={variance}"
            );
        }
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
    /// wings biases forward variance LOW unless the wings are added.
    ///
    /// Failure mode locked in: without the wings a narrow grid systematically
    /// under-reports flat-vol variance.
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

        // The strip alone under-reports by several percent of variance.
        let target = 0.04;
        assert!(
            (narrow_var - target).abs() < 0.10 * target,
            "the wings should keep narrow-grid variance near \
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
    /// variance from the kink at the forward. A quadrature over the five
    /// quoted strikes alone was off by up to 1.5e-3 here.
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
