//! Volatility surface arbitrage checking engine.

use super::checks::{
    CalendarCoverage, butterfly_violations, calendar_violations, local_vol_probes,
};
use super::surface_acceptance::{bounds_violations, call_price_violations};
use super::*;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis};

/// Configuration for the arbitrage detection suite.
///
/// All checks are opt-in. Supply the corresponding tolerance to select a
/// price or calendar check. At least one check must be selected.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ArbitrageCheckConfig {
    /// Check interior Durrleman density at the observed strike knots.
    pub check_butterfly: bool,
    /// Check the signs of Dupire density and time slope on strict matched support.
    pub check_local_vol_density: bool,
    /// Original half-open indices [first row, end row, first strike, end strike].
    /// An enabled Dupire check without this field selects all nodes.
    pub dupire_region: Option<[usize; 4]>,
    /// Maximum nonnegative excess of unit call premiums above sampled price constraints.
    pub price_abs_tol: Option<f64>,
    /// Maximum nonnegative fall in total variance at matched forward moneyness.
    pub total_variance_abs_tol: Option<f64>,
    /// When supplied, require each grid volatility to lie in (0, cap] in its native annualized quote units.
    pub max_volatility: Option<f64>,
    /// One finite positive forward per expiry in surface order, in the strike's units.
    /// May be omitted only when checking volatility bounds alone.
    pub forward_prices: Option<Vec<f64>>,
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
/// The absolute tolerances apply independently in total-variance units for
/// calendar checks and in undiscounted premium units for call-price checks.
/// The report covers only the sampled checks and does not repair the surface.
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
        || config.total_variance_abs_tol.is_some()
        || config.check_local_vol_density
        || config.price_abs_tol.is_some();
    if needs_forwards {
        surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
        surface.require_quote_type(VolQuoteType::BlackLognormal)?;
    }
    for tolerance in [config.total_variance_abs_tol, config.price_abs_tol]
        .into_iter()
        .flatten()
    {
        validate_tolerance(tolerance)?;
    }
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
    if config.dupire_region.is_some() && !config.check_local_vol_density {
        return Err(finstack_quant_core::Error::Validation(
            "dupire_region requires a Dupire sign check".into(),
        ));
    }
    let region = crate::volatility::dupire::checked_region(surface, config.dupire_region)?;
    let mut all_violations = Vec::new();
    let mut coverage = Vec::new();
    let mut record = |family: &str,
                      evaluated: usize,
                      required: usize,
                      findings: Vec<ArbitrageViolation>,
                      gaps: Vec<String>| {
        coverage.push(CheckCoverage::new(
            family, evaluated, required, &findings, gaps,
        ));
        all_violations.extend(findings);
    };

    if config.check_butterfly {
        let mut evaluated = 0;
        let findings = butterfly_violations(surface, forwards, &mut evaluated)?;
        record(
            "butterfly_density",
            evaluated,
            rows * columns.saturating_sub(2).max(1),
            findings,
            Vec::new(),
        );
    }

    if let Some(tolerance) = config.total_variance_abs_tol {
        let mut calendar = CalendarCoverage::default();
        let findings = calendar_violations(surface, forwards, tolerance, &mut calendar)?;
        record(
            "calendar_spread",
            calendar.evaluated,
            calendar.required.max(2),
            findings,
            calendar.gaps,
        );
    }

    if config.check_local_vol_density {
        let probes = local_vol_probes(surface, forwards, region)?;
        let [r0, r1, c0, c1] = region;
        for (family, (evaluated, findings, gaps)) in ["dupire_density", "dupire_time_slope"]
            .into_iter()
            .zip(probes)
        {
            record(family, evaluated, (r1 - r0) * (c1 - c0), findings, gaps);
        }
    }

    if let Some(tolerance) = config.price_abs_tol {
        // One bound and one vertical per observed strike, then one convexity
        // triple per adjacent observed pair, including the zero-strike anchor.
        let probes = 2 * columns + columns.saturating_sub(1);
        record(
            "call_price_spreads",
            rows * probes,
            rows * probes.max(5),
            call_price_violations(surface, forwards, tolerance)?,
            Vec::new(),
        );
    }
    if let Some(cap) = config.max_volatility {
        record(
            "volatility_bounds",
            rows * columns,
            rows * columns,
            bounds_violations(surface, cap)?,
            Vec::new(),
        );
    }

    Ok(ArbitrageReport::from_violations(
        surface.id().to_string(),
        all_violations,
        coverage,
    ))
}
