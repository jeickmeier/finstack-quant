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
//! σ²·T = 2 · ∫₀^∞ Q(K)/K² dK
//! ```
//!
//! where `Q(K)` is the undiscounted price of the OTM option struck at `K` (put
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

use crate::closed_form::black_log_time_value;
use finstack_quant_core::{Error, Result};
use finstack_quant_core::{
    dates::Date,
    market_data::surfaces::VolSurface,
    math::{
        integration::adaptive_simpson, special_functions::norm_cdf, stable_positive_log_ratio,
        summation::NeumaierAccumulator,
    },
};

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
/// The bound covers every quoted strike, a conservative allowance of two
/// premiums at the shared ATM split and the forward-centred refinement nodes on both sides. Nodes that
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

/// Continuation outside the supplied cash strikes.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum VarianceWings {
    /// Measure only the supplied strip, leaving the two tails unknown.
    FiniteStrip,
    /// Continue each edge's annual Black volatility to zero or infinity.
    FlatBlack,
}

/// One modeled tail of the log-contract strip.
#[derive(Debug, Clone, Copy)]
pub struct WingEstimate {
    /// Annualized variance from the selected continuation.
    pub variance: f64,
    /// Absolute quadrature budget in annual variance.
    pub tolerance: f64,
    /// Actual Simpson integrand evaluations, excluding the initial peak check.
    pub evaluations: usize,
}

/// Log-contract result in decimal annual variance units.
#[derive(Debug, Clone, Copy)]
pub struct VarianceReplication {
    /// Annual variance including the selected wings.
    pub variance: f64,
    /// Forward used for the split and option premiums.
    pub forward: f64,
    /// Horizon in model years.
    pub time_to_expiry: f64,
    /// Whether the split was added to the original grid.
    pub forward_inserted: bool,
    /// First and last supplied strikes, in forward units.
    pub strike_range: [f64; 2],
    /// Annual Black volatilities at the first and last strikes.
    pub edge_vols: [f64; 2],
    /// Original grid with the forward inserted, excluding wings.
    pub coarse_strip: f64,
    /// Forward-centred refined strip, excluding wings.
    pub strip: f64,
    /// Absolute coarse-to-refined difference, reported without a mesh gate.
    pub mesh_difference: f64,
    /// Actual unique strike samples, including the forward.
    pub quote_count: usize,
    /// Lower and upper flat Black tails. Both are unknown for a finite strip.
    pub wings: Option<[WingEstimate; 2]>,
}

/// Compute annualized log-contract variance using undiscounted Black premiums.
///
/// Sample the forward once to set the refinement width, then all other
/// unique strikes in order. Full wings have an absolute budget of 1e-11
/// times edge variance, at most 40 bisections and 4096 calls per panel.
///
/// # Arguments
///
/// * `strikes` - At least three strictly increasing finite positive cash
///   strikes straddling the forward, in the same units and price basis.
/// * `forward` - Positive finite outright price for the replicated horizon.
/// * `time_to_expiry` - Positive finite horizon in model years.
/// * `wings` - Explicit finite-strip or two-sided flat Black continuation.
/// * `vol_fn` - Fallible unshifted Black quote by cash strike for this
///   horizon, as nonnegative annual decimal volatility on the model clock.
///
/// # Errors
///
/// Rejects invalid input geometry before querying the source. Propagates
/// quote, Black premium, integration and numerical range failures.
pub fn carr_madan_forward_variance(
    strikes: &[f64],
    forward: f64,
    time_to_expiry: f64,
    wings: VarianceWings,
    mut vol_fn: impl FnMut(f64) -> Result<f64>,
) -> Result<VarianceReplication> {
    let work = carr_madan_option_evaluations(strikes.len())?;
    let k_min = strikes[0];
    let k_max = strikes[strikes.len() - 1];
    if !forward.is_finite()
        || !time_to_expiry.is_finite()
        || time_to_expiry <= 0.0
        || k_min >= forward
        || k_max <= forward
        || !strikes.iter().all(|k| k.is_finite() && *k > 0.0)
        || !strikes.windows(2).all(|w| w[0] < w[1])
    {
        return Err(Error::Validation("Carr-Madan requires positive expiry and increasing positive finite strikes straddling the forward".into()));
    }
    let mut checked_vol = |k: f64| -> Result<f64> {
        let vol = vol_fn(k)
            .map_err(|err| Error::Validation(format!("Carr-Madan quote at strike {k}: {err}")))?;
        if !vol.is_finite() || vol < 0.0 {
            return Err(Error::Validation(format!(
                "invalid Black volatility {vol} at strike {k}"
            )));
        }
        Ok(vol)
    };
    let mut nodes = Vec::new();
    nodes
        .try_reserve_exact(work)
        .map_err(|_| Error::Validation("variance strip exceeds allocation limits".into()))?;
    nodes.extend_from_slice(strikes);
    let forward_inserted = strikes.binary_search_by(|k| k.total_cmp(&forward)).is_err();
    nodes.push(forward);
    let forward_vol = checked_vol(forward)?;
    let sd = forward_vol * time_to_expiry.sqrt();
    if !sd.is_finite() || (forward_vol > 0.0 && sd / REFINEMENT_NODES_PER_SD == 0.0) {
        return Err(Error::Validation(
            "unrepresentable ATM refinement width".into(),
        ));
    }
    if sd > 0.0 {
        let log_step = sd / REFINEMENT_NODES_PER_SD;
        for j in 1..=REFINEMENT_NODES_PER_SIDE {
            let offset = log_step * (j as f64);
            for step in [-offset, offset] {
                let factor = step.exp();
                let k = if factor.is_normal() {
                    forward * factor
                } else {
                    (forward.ln() + step).exp()
                };
                if j == 1 && k.to_bits() == forward.to_bits() {
                    return Err(Error::Validation("unresolved ATM refinement strike".into()));
                }
                if k > k_min && k < k_max {
                    nodes.push(k);
                }
            }
        }
    }
    nodes.sort_by(f64::total_cmp);
    nodes.dedup();
    let mut edge_vols = [0.0; 2];
    let mut fine = StripSum::default();
    let mut coarse = StripSum::default();
    let mut original = strikes.iter().copied().peekable();
    for &k in &nodes {
        let sigma = if k.to_bits() == forward.to_bits() {
            forward_vol
        } else {
            checked_vol(k)?
        };
        if k.to_bits() == k_min.to_bits() {
            edge_vols[0] = sigma;
        }
        if k.to_bits() == k_max.to_bits() {
            edge_vols[1] = sigma;
        }
        // Black time value equals the OTM premium on either side and the
        // common ATM premium at the split. Apply the complete annualized
        // weight before exponentiation, even when K² or the cash premium
        // alone lies outside binary64.
        let log_density = if sigma == 0.0 {
            f64::NEG_INFINITY
        } else {
            let distance = stable_positive_log_ratio(forward, k)?.abs();
            let log_price =
                black_log_time_value(distance, sigma * time_to_expiry.sqrt()).map_err(|err| {
                    Error::Validation(format!("Carr-Madan Black price at strike {k}: {err}"))
                })?;
            log_price + forward.max(k).ln() - 2.0 * k.ln() - time_to_expiry.ln()
        };
        fine.push(k, log_density)?;
        if original.next_if_eq(&k).is_some() || k.to_bits() == forward.to_bits() {
            coarse.push(k, log_density)?;
        }
    }
    let strip = fine.sum.get_total()?;
    let coarse_strip = coarse.sum.get_total()?;
    if forward_vol > 0.0 && (strip == 0.0 || coarse_strip == 0.0) {
        return Err(Error::Validation(
            "unrepresentable positive Carr-Madan strip".into(),
        ));
    }
    let wings = match wings {
        VarianceWings::FiniteStrip => None,
        VarianceWings::FlatBlack => Some([
            flat_wing_variance(k_min, forward, edge_vols[0], time_to_expiry)?,
            flat_wing_variance(k_max, forward, edge_vols[1], time_to_expiry)?,
        ]),
    };
    if let Some(estimates) = wings {
        for estimate in estimates {
            fine.sum.add(estimate.variance)?;
        }
    }
    Ok(VarianceReplication {
        variance: fine.sum.get_total()?,
        forward,
        time_to_expiry,
        forward_inserted,
        strike_range: [k_min, k_max],
        edge_vols,
        strip,
        coarse_strip,
        mesh_difference: (strip - coarse_strip).abs(),
        quote_count: nodes.len(),
        wings,
    })
}

/// Trapezoid half-weights cancel the log contract's factor of two.
#[derive(Default)]
struct StripSum {
    sum: NeumaierAccumulator,
    previous: Option<(f64, f64)>,
}

impl StripSum {
    fn push(&mut self, strike: f64, log_density: f64) -> Result<()> {
        if let Some((previous_strike, previous_density)) = self.previous {
            let log_width = (strike - previous_strike).ln();
            self.sum.add((log_width + previous_density).exp())?;
            self.sum.add((log_width + log_density).exp())?;
        }
        self.previous = Some((strike, log_density));
        Ok(())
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
) -> Result<WingEstimate> {
    let tolerance = WING_TOLERANCE * edge_vol * edge_vol;
    if !tolerance.is_finite() {
        return Err(Error::Validation(
            "unrepresentable Black wing budget".into(),
        ));
    }
    let mut estimate = WingEstimate {
        variance: 0.0,
        tolerance,
        evaluations: 0,
    };
    if edge_vol == 0.0 {
        return Ok(estimate);
    }
    let log_moneyness = stable_positive_log_ratio(edge_strike, forward)?;
    let total_sd = edge_vol * time_to_expiry.sqrt();
    let side = -log_moneyness.signum();
    let probability = |u: f64| {
        let sd = total_sd * u;
        norm_cdf(side * (log_moneyness / sd + 0.5 * sd))
    };
    // The put-wing probability rises with `u`. The call-wing one peaks where
    // `sd² = 2ℓ`; a node there keeps a narrow peak from being missed.
    let peak = if log_moneyness > 0.0 {
        ((2.0 * log_moneyness).sqrt() / total_sd).min(1.0)
    } else {
        1.0
    };
    if probability(peak)? <= WING_TOLERANCE {
        return Ok(estimate);
    }
    let mut integrand = |u: f64| {
        estimate.evaluations += 1;
        let weighted = if u > 0.0 {
            2.0 * u * probability(u)?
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
    let mut panel = |from: f64, to: f64| {
        adaptive_simpson(
            &mut integrand,
            from,
            to,
            0.5 * WING_TOLERANCE,
            WING_MAX_DEPTH,
            WING_MAX_EVALUATIONS,
        )
    };
    estimate.variance = (panel(0.0, peak)? + panel(peak, 1.0)?) * edge_vol * edge_vol;
    if !estimate.variance.is_finite() || estimate.variance <= 0.0 {
        return Err(Error::Validation(format!(
            "unresolved Black wing at strike {edge_strike}"
        )));
    }
    Ok(estimate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use VarianceWings::{FiniteStrip, FlatBlack};

    #[test]
    fn work_counts_include_the_forward_node_and_the_refinement() {
        // 5 quoted strikes, the conservative two-option allowance at F and 64
        // refinement nodes on each side. The wings price no options.
        assert_eq!(carr_madan_option_evaluations(5).unwrap(), 135);
        assert!(carr_madan_option_evaluations(2).is_err());
        assert!(carr_madan_option_evaluations(usize::MAX).is_err());
    }

    /// A wide, dense strike grid spanning deep into both wings. With this grid
    /// the discrete replication should reproduce flat-vol variance tightly.
    fn wide_grid() -> Vec<f64> {
        (10..=400).map(|k| k as f64).collect()
    }

    #[test]
    fn common_price_scale_and_explicit_wings() {
        // Flat 25% variance is 0.0625. Allow 0.5% for the eighth-SD mesh.
        // First two grids would overflow or underflow raw strike squares.
        for (strikes, forward) in [
            ([8e285, 9e285, 3.6e286], 1e286),
            ([8e-286, 9e-286, 3.6e-285], 1e-285),
            ([0.8, 0.9, 3.6], 1.0),
        ] {
            let result =
                carr_madan_forward_variance(&strikes, forward, 1.0, FlatBlack, |_| Ok(0.25))
                    .unwrap();
            assert!((result.variance - 0.0625).abs() < 0.0003125);
            assert!(result.forward_inserted);
            let [lower, _] = result.wings.unwrap();
            assert!((lower.variance - 0.0069754572297150985).abs() < 1.25e-10);
            assert!(lower.evaluations > 0);
        }
    }

    #[test]
    fn finite_strip_samples_each_strike_once_and_leaves_tails_unknown() {
        let mut seen = std::collections::HashSet::new();
        let result = carr_madan_forward_variance(&[0.7, 0.9, 1.2, 1.5], 1., 1., FiniteStrip, |k| {
            assert!(seen.insert(k.to_bits()));
            assert!((0.7..=1.5).contains(&k));
            Ok(0.25)
        })
        .unwrap();
        assert_eq!(result.quote_count, seen.len());
        assert!(result.wings.is_none());
        assert_eq!(result.variance, result.strip);
        // Record 21, independent cash-strike trapezoids rounded to 8 places.
        assert!((result.coarse_strip - 0.06606708).abs() < 5e-9);
        // Independent erfc evaluation on the amended eighth-SD mesh.
        // The budget covers binary64 CDF subtraction and log reconstruction.
        assert!((result.strip - 0.05969919417751355).abs() < 1e-14);
        assert!(result.mesh_difference > 0.002);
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
            let actual = flat_wing_variance(edge, 1.0, volatility, time)
                .expect("wing")
                .variance;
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
            let wing = flat_wing_variance(edge, 1.0, 0.2, 1.0 / 365.0)
                .expect("far wing")
                .variance;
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
            let variance =
                carr_madan_forward_variance(&strikes, 100.0, time, FlatBlack, |_| Ok(volatility))
                    .expect("flat strip")
                    .variance;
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
        let strikes = wide_grid();
        // The forward is the sole price anchor. A mismatched spot-price
        // callback is no longer an admissible input.
        let variance = carr_madan_forward_variance(&strikes, fwd, t, FlatBlack, |_| Ok(vol))
            .unwrap()
            .variance;
        assert!((variance - 0.04).abs() < 2e-4, "variance={variance}");
    }

    #[test]
    fn one_sided_strike_grids_are_rejected() {
        let vol_fn = |_k: f64| Ok(0.2);
        assert!(
            carr_madan_forward_variance(&[110.0, 120.0, 130.0], 100.0, 1.0, FlatBlack, vol_fn,)
                .is_err()
        );
        assert!(
            carr_madan_forward_variance(&[70.0, 80.0, 90.0], 100.0, 1.0, FlatBlack, vol_fn,)
                .is_err()
        );
    }

    /// The split lies between strikes on a fine grid.
    #[test]
    fn test_carr_madan_flat_vol_off_grid_forward_fine_grid() {
        let vol = 0.25_f64;
        let t = 0.75_f64;
        let fwd = 100.6_f64;
        // Fine grid: 0.1 spacing — trapezoidal error well below 1e-4 in variance.
        let strikes: Vec<f64> = (1..=4000).map(|i| 0.1 * (i as f64)).collect();
        let vol_fn = |_k: f64| Ok(vol);

        let variance = carr_madan_forward_variance(&strikes, fwd, t, FlatBlack, vol_fn)
            .expect("Expected Some variance")
            .variance;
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
        let vol_fn = |_k: f64| Ok(vol);

        // Narrow grid: only ±~18% around the forward — well inside the wings.
        let narrow: Vec<f64> = (82..=118).map(|k| k as f64).collect();
        let narrow_var = carr_madan_forward_variance(&narrow, fwd, t, FlatBlack, vol_fn)
            .expect("narrow-grid variance")
            .variance;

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
        let vol_fn = |_k: f64| Ok(vol);

        // ~8000 strikes from deep ITM to deep OTM: a wide dynamic range.
        let fine: Vec<f64> = (1..=8000).map(|i| 1.0 + 0.25 * (i as f64)).collect();
        let variance = carr_madan_forward_variance(&fine, fwd, t, FlatBlack, vol_fn)
            .expect("fine-grid variance")
            .variance;
        // Continuous flat Black variance, allowing the original 5 bp
        // quadrature budget for a finite strike grid.
        assert!((variance - 0.09).abs() < 5e-4, "variance={variance}");
    }

    /// Quote failures propagate while exact zero is admissible.
    #[test]
    fn test_carr_madan_reports_broken_surface_instead_of_clamping() {
        let t = 1.0;
        let fwd = 100.0;
        let strikes = wide_grid();

        let unqualified = |_: f64| {
            Err(finstack_quant_core::Error::Validation(
                "different displacements".into(),
            ))
        };
        let error = carr_madan_forward_variance(&strikes, fwd, t, FlatBlack, unqualified)
            .expect_err("surface error must reach the replication caller");
        assert!(error.to_string().contains("different displacements"));

        let zero = carr_madan_forward_variance(&strikes, fwd, t, FlatBlack, |_| Ok(0.0)).unwrap();
        assert_eq!(zero.variance, 0.0);
        assert_eq!(zero.quote_count, 391);
        assert!(!zero.forward_inserted);
        for wing in zero.wings.unwrap() {
            assert_eq!(wing.variance, 0.0);
            assert_eq!(wing.evaluations, 0);
        }

        // Surface returns a NaN vol for one strike: broken.
        let nan_at_120 = |k: f64| {
            Ok(if (k - 120.0).abs() < 1e-9 {
                f64::NAN
            } else {
                0.2
            })
        };
        assert!(
            carr_madan_forward_variance(&strikes, fwd, t, FlatBlack, nan_at_120).is_err(),
            "a NaN volatility at a sampled strike must be reported as an error"
        );
    }

    /// Five-strike SPX-style grid with 400-point panels and a flat 20% vol.
    const COARSE_GRID: [f64; 5] = [4400.0, 4800.0, 5200.0, 5600.0, 6000.0];

    fn coarse_flat_variance(forward: f64, time_to_expiry: f64) -> finstack_quant_core::Result<f64> {
        carr_madan_forward_variance(&COARSE_GRID, forward, time_to_expiry, FlatBlack, |_| {
            Ok(0.2)
        })
        .map(|result| result.variance)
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
        // ACT/365F times for one, two and three days. The annual 1% bands
        // imply disjoint integrated-variance bands, in units of 1e-6,
        // of [108.49, 110.69], [216.98, 221.37] and [325.47, 332.06]
        // (Decimal, rounded outwards). Check the native annual result.
        let expiries = [
            0.0027397260273972603,
            0.005479452054794521,
            0.00821917808219178,
        ];
        for forward in [4700.5, 4790.0, 5100.5, 5500.5] {
            for t in expiries {
                let variance = coarse_flat_variance(forward, t).expect("short expiry strip");
                assert!(
                    (variance - 0.04).abs() < 4e-4,
                    "forward={forward} t={t} variance={variance}"
                );
            }
        }
    }

    #[test]
    fn test_carr_madan_rejects_too_few_strikes() {
        let vol_fn = |_k: f64| Ok(0.2);
        assert!(
            carr_madan_forward_variance(&[100.0, 101.0], 100.0, 1.0, FlatBlack, vol_fn).is_err()
        );
    }

    #[test]
    fn test_carr_madan_rejects_invalid_forward() {
        let vol_fn = |_k: f64| Ok(0.2);
        let strikes: Vec<f64> = (50..=150).map(|k| k as f64).collect();
        assert!(carr_madan_forward_variance(&strikes, f64::NAN, 1.0, FlatBlack, vol_fn).is_err());
        assert!(carr_madan_forward_variance(&strikes, -1.0, 1.0, FlatBlack, vol_fn).is_err());
    }

    #[test]
    fn test_carr_madan_rejects_invalid_time() {
        let vol_fn = |_k: f64| Ok(0.2);
        let strikes: Vec<f64> = (50..=150).map(|k| k as f64).collect();
        assert!(
            carr_madan_forward_variance(&strikes, 100.0, 0.0, FlatBlack, vol_fn).is_err(),
            "zero time to expiry must be rejected"
        );
        assert!(
            carr_madan_forward_variance(&strikes, 100.0, f64::NAN, FlatBlack, vol_fn).is_err(),
            "non-finite time to expiry must be rejected"
        );
    }

    #[test]
    fn test_carr_madan_rejects_non_monotonic_strike_grid() {
        let vol_fn = |_k: f64| Ok(0.2);
        // Non-monotonic — third entry breaks the ordering
        let strikes = vec![80.0, 100.0, 95.0, 120.0];
        assert!(
            carr_madan_forward_variance(&strikes, 100.0, 1.0, FlatBlack, vol_fn).is_err(),
            "non-monotonic strike grid must be rejected"
        );
        // Duplicate strike — the dk for the duplicate is zero
        let dup_strikes = vec![80.0, 100.0, 100.0, 120.0];
        assert!(
            carr_madan_forward_variance(&dup_strikes, 100.0, 1.0, FlatBlack, vol_fn).is_err(),
            "duplicate strikes must be rejected"
        );
    }

    #[test]
    fn test_carr_madan_rejects_non_finite_strike() {
        let vol_fn = |_k: f64| Ok(0.2);
        let strikes = vec![80.0, f64::NAN, 120.0];
        assert!(carr_madan_forward_variance(&strikes, 100.0, 1.0, FlatBlack, vol_fn).is_err());
    }
}
