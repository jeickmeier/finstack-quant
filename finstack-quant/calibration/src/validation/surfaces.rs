//! Forward-aware volatility-surface acceptance checks.
//!
//! Input and evaluation errors propagate directly. Only collected acceptance
//! violations may be handled by a calibration report's Warn/Error policy.

use crate::validation::{ValidationConfig, ValidationMode};
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::volatility::arbitrage::{
    ArbitrageCheckConfig, ArbitrageType, CalendarProbeScope, check_surface,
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
            check_calendar_spread: config.check_arbitrage && proportional_carry,
            check_local_vol_density: false,
            check_call_price_spreads: config.check_arbitrage,
            calendar_probe_scope: CalendarProbeScope::CommonOverlap,
            max_volatility: Some(config.max_volatility),
            forward_prices: Some(forwards.to_vec()),
            tolerance: config.tolerance,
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
    findings.extend(report.calendar_coverage_gaps);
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
    fn cash_dividend_calendar_is_incomplete_even_when_normalized_variance_is_flat() -> Result<()> {
        let surface = VolSurface::builder("CASH-DIVIDEND")
            .expiries(&[1.0, 2.0])
            .secondary_values(&[80.0, 90.0, 100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::TotalVariance)
            .row(&[0.20; 3])
            .row(&[0.20 / 2.0_f64.sqrt(); 3])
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
        let row = |f: f64, t: f64, a: f64, b: f64, rho: f64| {
            strikes.map(|strike| {
                let k = (strike / f).ln();
                ((a + b * (rho * k + k.hypot(0.1))) / t).sqrt()
            })
        };
        let surface = VolSurface::builder("EARLIER-BOUNDARY")
            .expiries(&[1.0, 2.0])
            .secondary_values(&strikes)
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::TotalVariance)
            .row(&row(100.0, 1.0, 0.03, 0.10, -0.6))
            .row(&row(110.0, 2.0, 0.055, 0.03, -0.3))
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

        assert!(
            surface_violations(&surface, &config, &[100.0], true, &ValidationMode::Warn).is_err()
        );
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
