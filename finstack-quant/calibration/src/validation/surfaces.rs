//! Forward-aware volatility-surface acceptance checks.
//!
//! Input and evaluation errors propagate directly. Only collected acceptance
//! violations may be handled by a calibration report's Warn/Error policy.

use crate::validation::{ValidationConfig, ValidationMode};
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::volatility::arbitrage::{
    ArbitrageCheckConfig, ArbitrageType, check_surface,
};

/// Check that the `forwards` slice matches the surface's expiry grid.
fn validate_forwards_input(surface: &VolSurface, forwards: &[f64]) -> Result<()> {
    let n = surface.expiries().len();
    if forwards.len() != n {
        return Err(Error::Validation(format!(
            "Surface validation requires one forward per expiry: got {} forwards for {} expiries in {}",
            forwards.len(),
            n,
            surface.id().as_str()
        )));
    }
    if let Some(f) = forwards.iter().find(|f| !f.is_finite() || **f <= 0.0) {
        return Err(Error::Validation(format!(
            "Surface validation requires positive finite forwards; got {} in {}",
            f,
            surface.id().as_str()
        )));
    }
    Ok(())
}

pub(crate) fn surface_violations(
    surface: &VolSurface,
    config: &ValidationConfig,
    forwards: &[f64],
    proportional_carry: bool,
    mode: &ValidationMode,
) -> Result<Vec<String>> {
    validate_inputs(surface, config, forwards)?;
    let report = check_surface(
        surface,
        &ArbitrageCheckConfig {
            check_butterfly: false,
            total_variance_abs_tol: (config.check_arbitrage && proportional_carry)
                .then_some(config.tolerance),
            check_local_vol_density: false,
            dupire_region: None,
            price_abs_tol: (config.check_arbitrage).then_some(config.tolerance),
            max_volatility: Some(config.max_volatility),
            forward_prices: Some(forwards.to_vec()),
        },
    )?;
    let mut findings = report
        .coverage
        .iter()
        .filter(|entry| entry.evaluated < entry.required)
        .map(|entry| {
            format!(
                "Incomplete {} coverage on {}: evaluated {} of {} required probes",
                entry.check, report.vol_surface_id, entry.evaluated, entry.required
            )
        })
        .collect::<Vec<_>>();
    findings.extend(
        report
            .coverage
            .iter()
            .flat_map(|entry| entry.gaps.iter().cloned()),
    );
    if config.check_arbitrage && !proportional_carry && surface.expiries().len() > 1 {
        findings.push("Calendar validation incomplete: fixed forward-moneyness is inapplicable to absolute cash dividends".into());
    }
    if !findings.is_empty() && *mode == ValidationMode::Error {
        return Err(Error::Validation(findings.join("; ")));
    }
    let mut calendar = Vec::new();
    let mut call_spreads = Vec::new();
    let mut bounds = Vec::new();
    for violation in report.violations {
        match violation.violation_type {
            ArbitrageType::CalendarSpread => calendar.push(violation.description),
            ArbitrageType::Butterfly | ArbitrageType::VerticalSpread => {
                call_spreads.push(violation.description)
            }
            ArbitrageType::VolatilityBounds => bounds.push(violation.description),
            _ => findings.push(violation.description),
        }
    }
    for (violations, kind, rule) in [
        (
            calendar,
            "Calendar spread arbitrage (fixed forward-moneyness)",
            "Total variance must be non-decreasing in expiry at fixed k = ln(K/F_T).",
        ),
        (
            call_spreads,
            "Call-spread arbitrage",
            "Undiscounted call prices must be convex in strike, and adjacent vertical spreads must cost between zero and their strike width.",
        ),
    ] {
        if !violations.is_empty() {
            findings.push(format!(
                "{kind} at {} point(s) in {}: [{}]. {rule}",
                violations.len(),
                surface.id().as_str(),
                violations
                    .iter()
                    .take(5)
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join("; "),
            ));
        }
    }
    findings.extend(bounds);
    Ok(findings)
}

pub(crate) fn violations_result(violations: Vec<String>) -> Result<()> {
    if violations.is_empty() {
        Ok(())
    } else {
        Err(Error::Validation(violations.join("; ")))
    }
}

fn validate_inputs(
    surface: &VolSurface,
    config: &ValidationConfig,
    forwards: &[f64],
) -> Result<()> {
    config.validate()?;
    validate_forwards_input(surface, forwards)?;
    if surface
        .secondary_values()
        .iter()
        .any(|v| !v.is_finite() || *v <= 0.0)
    {
        return Err(Error::Validation(
            "Surface validation requires positive finite strikes".to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };

    #[test]
    fn disabled_arbitrage_skips_butterfly_and_vertical_spread_breaches() -> Result<()> {
        let enabled = ValidationConfig::default();
        let disabled = ValidationConfig {
            check_arbitrage: false,
            ..Default::default()
        };
        for (vols, cause) in [
            (&[0.20, 0.25, 0.20][..], "Butterfly"),
            (&[0.80, 0.01][..], "Vertical spread"),
            (&[0.80, 0.01, 0.01][..], "Vertical spread"),
        ] {
            let surface = VolSurface::builder("CALL-SPREAD")
                .expiries(&[1.0, 2.0])
                .secondary_values(&[90.0, 100.0, 110.0][..vols.len()])
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .row(vols)
                .row(vols)
                .build()?;
            let findings = surface_violations(
                &surface,
                &enabled,
                &[100.0; 2],
                true,
                &ValidationMode::Error,
            )?;
            assert_eq!(findings.len(), 1, "{findings:?}");
            assert!(findings[0].contains("Call-spread arbitrage"));
            assert!(findings[0].contains(cause), "{findings:?}");
            assert!(
                surface_violations(
                    &surface,
                    &disabled,
                    &[100.0; 2],
                    true,
                    &ValidationMode::Error,
                )?
                .is_empty()
            );
        }
        Ok(())
    }

    #[test]
    fn calendar_checks_fixed_forward_moneyness_and_respects_tolerance() -> Result<()> {
        // Variance rises at both strikes. At K/F = 1, moving the second
        // forward to 190 lowers variance from 0.16 to 2 × 0.21².
        let surface = VolSurface::builder("FORWARD-MONEYNESS")
            .expiries(&[1.0, 2.0])
            .secondary_values(&[100.0, 200.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.4, 0.1])
            .row(&[0.3, 0.2])
            .build()?;
        let config = ValidationConfig::default();
        let check = |config: &ValidationConfig, forward, mode| {
            surface_violations(&surface, config, &[100.0, forward], true, &mode)
        };
        assert!(check(&config, 100.0, ValidationMode::Error)?.is_empty());
        let findings = check(&config, 190.0, ValidationMode::Error)?;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("Calendar spread arbitrage (fixed forward-moneyness)"));
        assert!(matches!(
            violations_result(findings),
            Err(Error::Validation(_))
        ));

        let tolerant = ValidationConfig {
            tolerance: 0.09,
            ..Default::default()
        };
        let disabled = ValidationConfig {
            check_arbitrage: false,
            ..Default::default()
        };
        assert!(check(&tolerant, 190.0, ValidationMode::Error)?.is_empty());
        assert!(check(&disabled, 190.0, ValidationMode::Error)?.is_empty());

        // At F2 = 200 the common support shrinks to a single point.
        let warnings = check(&config, 200.0, ValidationMode::Warn)?;
        assert!(
            warnings
                .iter()
                .any(|finding| finding.contains("Point-only"))
        );
        assert!(matches!(
            check(&config, 200.0, ValidationMode::Error),
            Err(Error::Validation(message)) if message.contains("Incomplete") && message.contains("Point-only")
        ));
        Ok(())
    }

    #[test]
    fn cash_dividend_calendar_is_incomplete_even_when_normalized_variance_is_flat() -> Result<()> {
        let surface = VolSurface::builder("CASH-DIVIDEND")
            .expiries(&[1.0, 2.0])
            .secondary_values(&[80.0, 90.0, 100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::TotalVariance)
            .row(&[0.20; 3])
            .row(&[0.1414213562373095; 3])
            .build()?;
        let config = ValidationConfig::default();
        let findings = surface_violations(
            &surface,
            &config,
            &[100.0, 90.0],
            false,
            &ValidationMode::Warn,
        )?;
        assert!(
            surface_violations(
                &surface,
                &config,
                &[100.0, 90.0],
                false,
                &ValidationMode::Error
            )
            .is_err()
        );
        assert_eq!(findings.len(), 1);
        assert!(findings[0].contains("cash dividends"));
        assert!(
            surface_violations(
                &surface,
                &config,
                &[100.0, 90.0],
                true,
                &ValidationMode::Warn
            )?
            .is_empty()
        );
        Ok(())
    }

    #[test]
    fn earlier_boundary_and_empty_overlap_are_checked() -> Result<()> {
        let strikes = [80.0_f64, 95.0, 100.0, 105.0, 110.0, 120.0];
        // SVI total variance a+b(rho*k+hypot(k,0.1)), k=log(K/F).
        // (F,a,b,rho)=(100,.03,.10,-.6) and (110,.055,.03,-.3), annualized at 1Y and 2Y.
        let surface = VolSurface::builder("EARLIER-BOUNDARY")
            .expiries(&[1.0, 2.0])
            .secondary_values(&strikes)
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::TotalVariance)
            .row(&[
                0.2604634895712458,
                0.21051453809610682,
                0.2,
                0.19544654189437347,
                0.1951816726971387,
                0.19963770459437025,
            ])
            .row(&[
                0.1842276437282221,
                0.17556092363707337,
                0.1732081702197859,
                0.1713584125690371,
                0.17029386365926402,
                0.1705777898402763,
            ])
            .build()?;
        let config = ValidationConfig::default();
        let findings = surface_violations(
            &surface,
            &config,
            &[100.0, 110.0],
            true,
            &ValidationMode::Warn,
        )?;
        assert!(
            findings
                .iter()
                .any(|v| v.contains("Calendar spread arbitrage"))
        );
        let disjoint = surface_violations(
            &surface,
            &config,
            &[100.0, 200.0],
            true,
            &ValidationMode::Warn,
        )?;
        assert!(disjoint.iter().any(|v| v.contains("No common")));
        let point = surface_violations(
            &surface,
            &config,
            &[80.0, 120.0],
            true,
            &ValidationMode::Warn,
        )?;
        assert!(point.iter().any(|v| v.contains("Point-only")));
        Ok(())
    }

    #[test]
    fn calibration_requires_actual_forwards_even_when_only_bounds_are_enabled() -> Result<()> {
        let surface = VolSurface::builder("CALIBRATION")
            .expiries(&[1.0, 2.0])
            .secondary_values(&[90.0, 100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.2, 0.2])
            .row(&[0.2, 0.2])
            .build()?;
        let config = ValidationConfig {
            check_arbitrage: false,
            max_volatility: 0.1,
            ..Default::default()
        };

        for check_arbitrage in [false, true] {
            let policy = ValidationConfig {
                check_arbitrage,
                ..config.clone()
            };
            for forwards in [
                &[][..],
                &[100.0],
                &[100.0, 0.0],
                &[100.0, -1.0],
                &[100.0, f64::NAN],
                &[100.0, f64::INFINITY],
            ] {
                assert!(
                    matches!(
                        surface_violations(&surface, &policy, forwards, true, &ValidationMode::Warn),
                        Err(Error::Validation(message)) if message.contains("forward")
                    ),
                    "invalid forwards {forwards:?} with check_arbitrage={check_arbitrage}"
                );
            }
        }
        let violations = surface_violations(
            &surface,
            &config,
            &[100.0, 110.0],
            true,
            &ValidationMode::Warn,
        )?;
        assert_eq!(violations.len(), 4);
        assert!(violations.iter().all(|v| v.contains("exceeds cap")));
        Ok(())
    }
}
