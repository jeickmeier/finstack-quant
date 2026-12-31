//! Individual arbitrage checks.
//!
//! The surface engine validates forward prices and tolerance before probing.
//! Probes count evaluated nodes separately from violations for coverage reporting.
//!
//! ## Butterfly
//!
//! Butterfly arbitrage check via the Durrleman density condition.
//!
//! Verifies that the implied probability density is non-negative by
//! evaluating Durrleman's g(k) function in log-moneyness space.
//!
//! ### Financial Background
//!
//! A butterfly spread at strike K consists of buying calls at K-d and K+d
//! while selling two calls at K. No-arbitrage requires this portfolio to have
//! non-negative value, which is equivalent to non-negative implied density.
//!
//! The correct condition (Gatheral, *The Volatility Surface*, §3.1) is:
//!
//! ```text
//! g(k) = (1 - k·w'/(2w))² - (w')²/4·(1/w + 1/4) + w''/2 ≥ 0
//! ```
//!
//! where w(k) = σ²·T is total implied variance as a function of
//! log-moneyness k = ln(K/F), and primes denote derivatives w.r.t. k.
//!
//! ### References
//!
//! - Durrleman, V. (2003). *From Implied to Spot Volatilities*. PhD thesis.
//! - Gatheral, J. (2006). *The Volatility Surface*. Wiley. `docs/REFERENCES.md#gatheral-volatility-surface`
//!
//! ## Calendar spread
//!
//! Calendar spread arbitrage check: total variance monotonicity in expiry.
//!
//! Verifies that total variance w(k, T) is non-decreasing in maturity at
//! each log-moneyness k. The check operates in log-moneyness space using
//! per-expiry forward prices, which is the correct no-arbitrage condition
//! when forwards drift across expiries.
//!
//! ### Financial Background
//!
//! For European options, a longer-dated option at the same *log-moneyness*
//! must have at least as much total variance as a shorter-dated one. The
//! condition w(k, T₂) ≥ w(k, T₁) for T₂ > T₁ at each fixed k ensures
//! that undiscounted call prices are non-decreasing in maturity, preventing
//! riskless calendar spread profits.
//!
//! Using fixed cash strikes instead of fixed log-moneyness is only valid
//! when forwards are identical across expiries. When forwards differ, the
//! same cash strike corresponds to different moneyness levels, and the
//! check must account for this.
//!
//! ### References
//!
//! - Gatheral, J. (2006). *The Volatility Surface*. Wiley. Chapter 3. `docs/REFERENCES.md#gatheral-volatility-surface`
//! - Roper, M. (2010). *Arbitrage Free Implied Volatility Surfaces*.
//!
//! ## Local volatility density
//!
//! Local volatility density check via the Dupire formula.
//!
//! Checks the sampled conditions for Dupire inversion. Unsupported stencils
//! limit coverage. The diagnostic does not rule out arbitrage between knots.
//!
//! The formula, its coordinates and its finite differences live in
//! the crate-private `volatility::dupire` module, shared with the
//! local-volatility extractor.
//! The time derivative must be nonnegative and the density strictly positive.

use super::types::{ArbitrageType, ArbitrageViolation, ViolationLocation};
use crate::volatility::dupire::{ImpliedWingPolicy, finite_diff_time, node_density};
use finstack_quant_core::market_data::surfaces::VolSurface;

/// Checks that implied probability density is non-negative via Durrleman's
/// g(k) condition in log-moneyness space.
pub(super) fn butterfly_violations(
    surface: &VolSurface,
    forwards: &[f64],
    evaluated: &mut usize,
) -> finstack_quant_core::Result<Vec<ArbitrageViolation>> {
    let strikes = surface.secondary_values();
    let mut violations = Vec::new();
    for (ei, (&t, &fwd)) in surface.expiries().iter().zip(forwards).enumerate() {
        for (i, &strike) in strikes
            .iter()
            .enumerate()
            .take(strikes.len().saturating_sub(1))
            .skip(1)
        {
            let Some(g) = node_density(surface, fwd, ei, i)? else {
                continue;
            };
            *evaluated += 1;
            if g.significand() < 0.0 {
                let g = g.checked_value()?;
                violations.push(ArbitrageViolation {
                    violation_type: ArbitrageType::Butterfly,
                    location: ViolationLocation {
                        strike,
                        expiry: t,
                        adjacent_expiry: None,
                    },
                    magnitude: -g,
                    description: format!(
                        "Butterfly arbitrage at T={t:.4}, K={strike:.2}: g(k) = {g:.2e}"
                    ),
                });
            }
        }
    }
    Ok(violations)
}

#[derive(Default)]
pub(super) struct CalendarCoverage {
    pub(super) evaluated: usize,
    pub(super) required: usize,
    pub(super) gaps: Vec<String>,
}

/// Form the union before rounding. Using represented K/F for comparisons
/// can merge two distinct ratios or invent a common support endpoint.
fn common_calendar_probes(
    strikes: &[f64],
    f1: f64,
    f2: f64,
) -> finstack_quant_core::Result<Vec<(f64, f64)>> {
    use num_rational::BigRational;
    use num_traits::ToPrimitive;
    if f1.to_bits() == f2.to_bits() {
        return Ok(strikes.iter().map(|&k| (k, k)).collect());
    }
    let error =
        || finstack_quant_core::Error::Validation("unresolved calendar strike geometry".into());
    let exact = |x: f64| BigRational::from_float(x).ok_or_else(error);
    let first = exact(f1)?;
    let second = exact(f2)?;
    let lo = exact(strikes[0])? / (&first).min(&second);
    let hi = exact(strikes[strikes.len() - 1])? / (&first).max(&second);
    let mut knots = std::collections::BTreeSet::new();
    for &strike in strikes {
        let k = exact(strike)?;
        for f in [&first, &second] {
            let ratio = &k / f;
            if ratio >= lo && ratio <= hi {
                knots.insert(ratio);
            }
        }
    }
    knots
        .into_iter()
        .map(|ratio| {
            let strike = |f: &BigRational| {
                (&ratio * f)
                    .to_f64()
                    .filter(|k| k.is_finite() && *k > 0.0)
                    .ok_or_else(error)
            };
            Ok((strike(&first)?, strike(&second)?))
        })
        .collect()
}

/// Compare the complete variance decrease and round only the report value.
fn calendar_drop(
    t1: f64,
    v1: f64,
    t2: f64,
    v2: f64,
    tolerance: f64,
) -> finstack_quant_core::Result<Option<f64>> {
    use num_rational::BigRational;
    use num_traits::ToPrimitive;
    // Two rounded products per row. A clear increase on normal scales
    // cannot breach even a zero tolerance, the common case on clean grids.
    let (s1, s2) = (v1 * v1, v2 * v2);
    let (w1, w2) = (s1 * t1, s2 * t2);
    if [s1, s2, w1, w2].into_iter().all(f64::is_normal) && w2 - w1 > 4.0 * f64::EPSILON * w2 {
        return Ok(None);
    }
    let error = || {
        finstack_quant_core::Error::Validation(
            "calendar variance decrease is not representable".into(),
        )
    };
    let exact = |x: f64| BigRational::from_float(x).ok_or_else(error);
    let drop = exact(v1)?.pow(2) * exact(t1)? - exact(v2)?.pow(2) * exact(t2)?;
    if drop <= exact(tolerance)? {
        return Ok(None);
    }
    let magnitude = drop
        .to_f64()
        .filter(|x| x.is_finite() && *x > 0.0)
        .ok_or_else(error)?;
    Ok(Some(magnitude))
}

pub(super) fn calendar_violations(
    surface: &VolSurface,
    forwards: &[f64],
    tolerance: f64,
    coverage: &mut CalendarCoverage,
) -> finstack_quant_core::Result<Vec<ArbitrageViolation>> {
    let strikes = surface.secondary_values();
    let mut violations = Vec::new();

    for (i, expiries) in surface.expiries().windows(2).enumerate() {
        let (t1, t2) = (expiries[0], expiries[1]);
        let (f1, f2) = (forwards[i], forwards[i + 1]);
        let probes = common_calendar_probes(strikes, f1, f2)?;
        match probes.len() {
            0 => coverage.gaps.push(format!(
                "No common forward-moneyness support between expiries {t1} and {t2}"
            )),
            1 => coverage.gaps.push(format!(
                "Point-only forward-moneyness overlap between expiries {t1} and {t2}"
            )),
            _ => {}
        }
        coverage.evaluated += probes.len();
        coverage.required += probes.len().max(2);
        for (k1, k2) in probes {
            let v1 = crate::volatility::get_surface_vol(surface, t1, k1)?;
            let v2 = crate::volatility::get_surface_vol(surface, t2, k2)?;
            finstack_quant_core::validation::validate_f64_slice_finite(
                &[v1, v2],
                "calendar probe",
            )?;
            if let Some(magnitude) = calendar_drop(t1, v1, t2, v2, tolerance)? {
                violations.push(ArbitrageViolation {
                    violation_type: ArbitrageType::CalendarSpread,
                    location: ViolationLocation {
                        strike: k2,
                        expiry: t2,
                        adjacent_expiry: Some(t1),
                    },
                    magnitude,
                    description: format!(
                        "Calendar spread at K1={k1}, K2={k2}: total variance falls by {magnitude:e} from {t1}y to {t2}y"
                    ),
                });
            }
        }
    }
    Ok(violations)
}

/// Count sampled Dupire densities and time slopes independently.
/// One local-volatility probe family: evaluated count, breaches and the
/// locations it could not evaluate.
pub(super) type ProbeFamily = (usize, Vec<ArbitrageViolation>, Vec<String>);

pub(super) fn local_vol_probes(
    surface: &VolSurface,
    forwards: &[f64],
    [r0, r1, c0, c1]: [usize; 4],
) -> finstack_quant_core::Result<[ProbeFamily; 2]> {
    let expiries = surface.expiries();
    let strikes = surface.secondary_values();
    let mut results = [(0, Vec::new(), Vec::new()), (0, Vec::new(), Vec::new())];
    for (ei, &t) in expiries.iter().enumerate().take(r1).skip(r0) {
        for (si, &strike) in strikes.iter().enumerate().take(c1).skip(c0) {
            let density = node_density(surface, forwards[ei], ei, si)?;
            let slope = finite_diff_time(
                surface,
                expiries,
                forwards,
                ei,
                strike,
                ImpliedWingPolicy::Strict,
            )?;
            for ((count, findings, gaps), (value, label, zero_allowed, missing)) in
                results.iter_mut().zip([
                    (
                        density,
                        "Nonpositive Dupire density",
                        false,
                        "zero centre variance or fewer than three strike nodes",
                    ),
                    (
                        slope,
                        "Negative total variance slope",
                        true,
                        "no neighbouring expiry is quoted at this forward moneyness",
                    ),
                ])
            {
                let Some(v) = value else {
                    gaps.push(format!("T={t:.4}, K={strike:.2}: {missing}"));
                    continue;
                };
                *count += 1;
                if v.significand() < 0.0 || (!zero_allowed && v.is_zero()) {
                    let v = v.checked_value()?;
                    findings.push(ArbitrageViolation {
                        violation_type: if zero_allowed {
                            ArbitrageType::LocalVolTimeSlope
                        } else {
                            ArbitrageType::LocalVolDensity
                        },
                        location: ViolationLocation {
                            strike,
                            expiry: t,
                            adjacent_expiry: None,
                        },
                        magnitude: v.abs(),
                        description: format!("{label} at T={t:.4}, K={strike:.2}: {v:.2e}"),
                    });
                }
            }
        }
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };

    #[test]
    fn time_derivative_holds_log_moneyness_fixed_under_carry() {
        let expiries = [1.0, 2.0];
        let forwards = [100.0, 150.0];
        let strikes: [f64; 7] = [50.0, 75.0, 100.0, 125.0, 150.0, 175.0, 200.0];
        // Independently tabulated w(k,T)=0.04+0.02k+0.001T for log-moneyness k.
        // At cash strike 100 the slope is -0.0071093, versus +0.001 at fixed k.
        let values = [
            0.16473328864804798,
            0.18774013569549902,
            0.2024845673131659,
            0.21322024065806744,
            0.22160618710262422,
            0.22845637605177155,
            0.234228400522223,
            0.10006936151149813,
            0.11861082663231273,
            0.13017430206810543,
            0.13848026730209778,
            0.14491376746189438,
            0.1501382922450918,
            0.15452126301748187,
        ];
        let surface = VolSurface::from_grid(
            "CARRY",
            &expiries,
            &strikes,
            &values,
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .unwrap();
        for ei in 0..2 {
            let derivative = finite_diff_time(
                &surface,
                &expiries,
                &forwards,
                ei,
                forwards[ei],
                ImpliedWingPolicy::Strict,
            )
            .unwrap()
            .unwrap()
            .checked_value()
            .unwrap();
            assert!((derivative - 0.001).abs() < 1e-14);
        }
        assert!(
            finite_diff_time(
                &surface,
                &expiries,
                &forwards,
                0,
                200.0,
                ImpliedWingPolicy::Strict
            )
            .unwrap()
            .is_none(),
            "out-of-grid moneyness must not be replaced by a clamped cash strike"
        );
        let probes = local_vol_probes(&surface, &forwards, [0, 2, 0, 7]).unwrap();
        assert!(
            probes
                .iter()
                .all(|(count, violations, _)| *count > 0 && violations.is_empty()),
            "positive fixed-moneyness slopes must pass: {probes:?}"
        );
    }

    #[test]
    fn density_probes_preserve_flat_rows_and_find_negative_density_or_calendar_slopes() {
        let flat = VolSurface::from_grid(
            "FLAT",
            &[0.25, 0.5, 1.0, 2.0],
            &[80.0, 90.0, 100.0, 110.0, 120.0],
            &[0.2; 20],
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .unwrap();
        let calendar = VolSurface::builder("CALENDAR-BAD")
            .expiries(&[0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.30, 0.25, 0.20, 0.25, 0.30])
            .row(&[0.30, 0.25, 0.25, 0.25, 0.30])
            .row(&[0.20, 0.15, 0.15, 0.15, 0.20])
            .build()
            .unwrap();
        let butterfly = VolSurface::builder("BUTTERFLY-BAD")
            .expiries(&[0.5, 1.0, 2.0])
            .secondary_values(&[70.0, 85.0, 100.0, 115.0, 130.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.20, 0.45, 0.20, 0.45, 0.20])
            .row(&[0.21, 0.46, 0.21, 0.46, 0.21])
            .row(&[0.22, 0.47, 0.22, 0.47, 0.22])
            .build()
            .unwrap();
        let smile = VolSurface::builder("SMILE")
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 90.0, 95.0, 100.0, 105.0, 110.0, 120.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.30, 0.25, 0.22, 0.20, 0.21, 0.23, 0.28])
            .row(&[0.28, 0.24, 0.21, 0.19, 0.20, 0.22, 0.26])
            .row(&[0.26, 0.22, 0.20, 0.18, 0.19, 0.21, 0.24])
            .row(&[0.24, 0.21, 0.19, 0.17, 0.18, 0.20, 0.22])
            .build()
            .unwrap();
        let run = |surface: &VolSurface, forwards: &[f64]| {
            local_vol_probes(
                surface,
                forwards,
                [
                    0,
                    surface.expiries().len(),
                    0,
                    surface.secondary_values().len(),
                ],
            )
            .unwrap()
            .iter()
            .map(|(_, findings, _)| findings.len())
            .sum::<usize>()
        };
        let actual = [
            run(&flat, &[100.0, 101.0, 102.0, 104.0]),
            run(&calendar, &[100.0, 101.0, 102.0]),
            run(&calendar, &[100.0, 100.0, 100.0]),
            run(&butterfly, &[100.0, 100.5, 101.5]),
            run(&smile, &[100.0, 100.5, 101.0, 103.0]),
            run(&smile, &[100.0, 100.0, 100.0, 100.0]),
        ];
        assert_eq!(actual[0], 0);
        assert!(actual[1..].iter().all(|count| *count > 0));
    }
}
