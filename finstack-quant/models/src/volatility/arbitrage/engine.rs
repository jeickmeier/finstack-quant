//! Volatility surface arbitrage checking engine.

use super::checks::{
    CalendarCoverage, butterfly_violations, calendar_violations, local_vol_probes,
};
use super::surface_acceptance::{bounds_violations, call_price_violations};
use super::*;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis};

/// Configuration for the arbitrage detection suite.
///
/// Omitted fields take their [`Default`] values. Supply `forward_prices`
/// in expiry order for the default butterfly, calendar and local-volatility checks.
/// Unknown fields are rejected.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ArbitrageCheckConfig {
    /// Run butterfly (strike convexity) check.
    pub check_butterfly: bool,
    /// Run calendar spread (expiry monotonicity) check.
    pub check_calendar_spread: bool,
    /// Run Dupire local vol density check.
    pub check_local_vol_density: bool,
    /// Check undiscounted Black call convexity and vertical-spread payoff bounds.
    pub check_call_price_spreads: bool,
    /// Select the forward-moneyness probes for calendar checks.
    pub calendar_probe_scope: CalendarProbeScope,
    /// When supplied, require each grid volatility to lie in `(0, cap]` in its native annualized quote units.
    pub max_volatility: Option<f64>,
    /// One finite positive forward per expiry in surface order, in the strike's units.
    /// May be omitted only when checking volatility bounds alone.
    pub forward_prices: Option<Vec<f64>>,
    /// Total-variance tolerance; call-price checks multiply its 1e-12 floor by the forward.
    pub tolerance: f64,
}

/// Default violation tolerance of every arbitrage check.
pub const DEFAULT_ARBITRAGE_TOLERANCE: f64 = 1e-10;

impl Default for ArbitrageCheckConfig {
    fn default() -> Self {
        Self {
            check_butterfly: true,
            check_calendar_spread: true,
            check_local_vol_density: true,
            check_call_price_spreads: false,
            calendar_probe_scope: CalendarProbeScope::EarlierClamped,
            max_volatility: None,
            forward_prices: None,
            tolerance: DEFAULT_ARBITRAGE_TOLERANCE,
        }
    }
}

fn validate_tolerance(tolerance: f64) -> finstack_quant_core::Result<()> {
    if !tolerance.is_finite() || tolerance < 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "arbitrage tolerance must be finite and non-negative".into(),
        ));
    }
    Ok(())
}

/// Report the selected arbitrage and volatility bounds checks on a surface.
///
/// # Arguments
///
/// * `surface` - Volatility surface whose expiry and secondary-axis grid is checked.
/// * `config` - Check-selection, forward-price, and tolerance
///   settings applied without mutating `surface`.
///
/// Forward-dependent checks require one finite positive forward per expiry.
/// Volatility bounds alone need no forwards.
/// Every breached criterion remains in the report. Missing probes produce an incomplete verdict.
///
/// Calendar tolerances are in total-variance units. The call-price checks use
/// `max(tolerance, 1e-12) * forward` in undiscounted premium units. This detector reports violations; it does not repair the surface or
/// prove the absence of arbitrage between the sampled checks.
///
/// # Errors
///
/// Returns an error if required forwards are missing, non-finite, non-positive,
/// or have the wrong length, or if tolerance is non-finite or negative.
/// Forward-dependent checks require unshifted Black quotes on a strike axis.
/// Bounds-only checks accept any quoted volatility convention and axis.
pub fn check_surface(
    surface: &VolSurface,
    config: &ArbitrageCheckConfig,
) -> finstack_quant_core::Result<ArbitrageReport> {
    let needs_forwards = config.check_butterfly
        || config.check_calendar_spread
        || config.check_local_vol_density
        || config.check_call_price_spreads;
    if needs_forwards {
        surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
        surface.require_quote_type(VolQuoteType::BlackLognormal)?;
    }
    validate_tolerance(config.tolerance)?;
    if config
        .max_volatility
        .is_some_and(|cap| !cap.is_finite() || cap <= 0.0)
    {
        return Err(finstack_quant_core::Error::Validation(
            "surface volatility cap must be finite and positive".into(),
        ));
    }
    if !needs_forwards && config.max_volatility.is_none() {
        return Err(finstack_quant_core::Error::Validation(
            "select at least one arbitrage or bounds check".into(),
        ));
    }
    let rows = surface.expiries().len();
    let columns = surface.secondary_values().len();
    let forwards = match config.forward_prices.as_deref() {
        None if needs_forwards => {
            return Err(finstack_quant_core::Error::Validation(
                "forward prices are required when arbitrage checks are enabled".into(),
            ));
        }
        Some(values) if values.len() != rows => {
            return Err(finstack_quant_core::Error::Validation(format!(
                "forward_prices must contain one forward per expiry (expected {rows}, got {})",
                values.len()
            )));
        }
        Some(values) if values.iter().any(|f| !f.is_finite() || *f <= 0.0) => {
            return Err(finstack_quant_core::Error::Validation(
                "forward prices must be finite and positive".into(),
            ));
        }
        Some(values) => values,
        None => &[],
    };
    let mut all_violations = Vec::new();
    let mut coverage = Vec::new();
    let mut record =
        |family: &str, evaluated: usize, required: usize, findings: Vec<ArbitrageViolation>| {
            coverage.push(CheckCoverage::new(family, evaluated, required, &findings));
            all_violations.extend(findings);
        };

    if config.check_butterfly {
        let mut evaluated = 0;
        let findings = butterfly_violations(surface, forwards, config.tolerance, &mut evaluated);
        record(
            "butterfly_density",
            evaluated,
            rows * columns.saturating_sub(2).max(1),
            findings,
        );
    }

    let mut calendar = CalendarCoverage::default();
    if config.check_calendar_spread {
        let findings = calendar_violations(
            surface,
            forwards,
            config.tolerance,
            config.calendar_probe_scope,
            &mut calendar,
        )?;
        record(
            "calendar_spread",
            calendar.evaluated,
            calendar.required.max(2),
            findings,
        );
    }

    if config.check_local_vol_density {
        let probes = local_vol_probes(surface, forwards, config.tolerance);
        for (family, (evaluated, findings)) in ["dupire_density", "dupire_time_slope"]
            .into_iter()
            .zip(probes)
        {
            record(family, evaluated, rows * columns, findings);
        }
    }

    if config.check_call_price_spreads {
        let probes = columns + columns.saturating_sub(1);
        record(
            "call_price_spreads",
            rows * probes,
            rows * probes.max(3),
            call_price_violations(surface, forwards, config.tolerance)?,
        );
    }
    if let Some(cap) = config.max_volatility {
        record(
            "volatility_bounds",
            rows * columns,
            rows * columns,
            bounds_violations(surface, cap)?,
        );
    }

    Ok(ArbitrageReport::from_violations(
        surface.id().to_string(),
        all_violations,
        coverage,
        calendar.gaps,
    ))
}
