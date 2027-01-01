//! Calibration target construction and shared input validation.
//!
use crate::CalibrationReport;
use crate::api::schema::InflationCurveParams;
use crate::build::prepared::PreparedQuote;
use crate::config::{CalibrationConfig, CalibrationMethod};
use crate::constants::WEIGHT_MIN_FLOOR;
use crate::quotes::InflationQuote;
use crate::quotes::{ExtractQuotes, MarketQuote};
use crate::solver::bootstrap;
use crate::solver::global;
use crate::solver::traits::TimeGridAndGuesses;
use crate::solver::traits::{BootstrapTarget, GlobalSolveTarget};
use crate::targets::setup::{ContextScratch, scheme_factor, sorted_knot_grid};
use finstack_quant_core::math::elementary;

use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::InflationLag;
use finstack_quant_core::market_data::term_structures::InflationCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{Instrument, PayReceive};
use finstack_quant_valuations_core::market::conventions::ConventionRegistry;
use finstack_quant_valuations_rates::inflation_swap::{
    FixedCompoundingBasis, InflationSwap, YoYInflationSwap,
};
use std::sync::Arc;

// CPI hard bounds are now configurable via InflationCurveSolveConfig.
// See `config.rs` for the default values (1.0 and 10_000.0).

/// Bootstrapper for inflation curves from inflation swap quotes.
///
/// Implements sequential bootstrapping and global optimization of inflation curves
/// using zero-coupon inflation swap (ZCIS) and year-on-year (YoY) swap quotes
/// with different maturities. The bootstrapper prices synthetic inflation swaps
/// to solve for CPI values that match market quotes.
///
/// # Supported Methods
/// - **Bootstrap**: Sequential solving, one knot at a time (default).
/// - **GlobalSolve**: Simultaneous Levenberg-Marquardt fit of all CPI knots.
pub(crate) struct InflationCurveTarget {
    /// Parameters for the inflation curve (ID, interpolation, etc).
    pub(crate) params: InflationCurveParams,
    /// Baseline market context containing discount curves.
    pub(crate) base_context: MarketContext,
    /// Global calibration settings (used for solver controls and weights).
    pub(crate) config: CalibrationConfig,
    /// Reusable scratch context (see [`ContextScratch`]).
    scratch: ContextScratch,
}

/// Parse the contractual month-lag profile supported by inflation calibration.
///
/// # Arguments
///
/// * `spec` - Explicit month-lag label such as `3M` or `none`. Day lags
///   are outside the supported calibration reference profile.
///
/// # Errors
///
/// Returns an error if `spec` does not parse or requests a day-based lag.
pub(crate) fn parse_observation_lag(spec: &str) -> Result<Option<u8>> {
    let lag = spec.parse::<InflationLag>()?;
    match lag {
        InflationLag::Months(months) => Ok(Some(months.get())),
        InflationLag::None => Ok(None),
        _ => Err(finstack_quant_core::Error::Validation(format!(
            "Inflation calibration observation_lag '{spec}' is unsupported: use a month lag or no lag; this calibration profile does not support day-based observation lags"
        ))),
    }
}

fn validate_quote_identity(quote_index: &str, parameter_index: &str) -> Result<()> {
    if quote_index != parameter_index {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Quote index {quote_index} does not match calibrator index {parameter_index}"
        )));
    }
    Ok(())
}

impl InflationCurveTarget {
    /// Creates a new inflation curve bootstrapper.
    ///
    /// # Arguments
    ///
    /// * `params` - Parameters defining the inflation curve structure
    /// * `base_context` - Market context containing discount curves
    /// * `config` - Global calibration settings (solver controls and weights)
    ///
    /// # Returns
    ///
    /// A new `InflationCurveTarget` instance ready for calibration.
    pub(crate) fn new(
        params: InflationCurveParams,
        base_context: MarketContext,
        config: CalibrationConfig,
    ) -> Self {
        Self {
            params,
            scratch: ContextScratch::new(base_context.clone()),
            base_context,
            config,
        }
    }

    /// Pre-build per-quote instruments so solver residual evaluation is allocation-free.
    pub(crate) fn prepare_quotes(
        &self,
        quotes: Vec<InflationQuote>,
    ) -> Result<Vec<PreparedQuote<InflationQuote>>> {
        quotes.into_iter().map(|q| self.prepare_single(q)).collect()
    }

    fn prepare_single(&self, raw: InflationQuote) -> Result<PreparedQuote<InflationQuote>> {
        let maturity = raw.maturity();
        let rate = raw.rate();
        let index_name = raw.index();
        let convention_id = raw.convention();
        let frequency = match &raw {
            InflationQuote::InflationSwap { .. } => None,
            InflationQuote::YoYInflationSwap { frequency, .. } => Some(*frequency),
        };

        // Load conventions
        let conventions =
            ConventionRegistry::try_global()?.require_inflation_swap(convention_id)?;

        validate_quote_identity(index_name, &self.params.index)?;

        let base_date = self.params.base_date;
        if maturity <= base_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Inflation quote '{}' maturity {maturity} must follow its start {base_date}",
                raw.id()
            )));
        }
        let lag = parse_observation_lag(&self.params.observation_lag)?
            .map_or(InflationLag::None, InflationLag::months);
        let index = self
            .base_context
            .get_inflation_index(self.params.curve_id.as_str())?;
        let base_cpi = self.params.base_cpi;

        let reference_dates;
        let swap: Arc<dyn Instrument> = if let Some(frequency) = frequency {
            let instrument = YoYInflationSwap::builder()
                .id("CALIB_YOY".into())
                .notional(Money::new(self.params.notional, self.params.currency)?)
                .start_date(base_date)
                .maturity(maturity)
                .fixed_rate(finstack_quant_core::decimal::f64_to_decimal(rate)?)
                .frequency(frequency)
                .base_cpi_opt(Some(base_cpi))
                .inflation_index_id(self.params.curve_id.clone())
                .inflation_series(index.get_series().clone())
                .discount_curve_id(self.params.discount_curve_id.clone())
                .day_count(conventions.day_count)
                .side(PayReceive::Pay)
                .lag_opt(Some(lag))
                .interpolation_opt(Some(conventions.interpolation))
                .business_day_convention(conventions.business_day_convention)
                .calendar_id_opt(Some(conventions.calendar_id.clone().into()))
                .build()
                .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;
            reference_dates = instrument.live_reference_dates(base_date)?;
            Arc::new(instrument)
        } else {
            let instrument = InflationSwap::builder()
                .id("CALIB_ZCIS".into())
                .notional(Money::new(self.params.notional, self.params.currency)?)
                .start_date(base_date)
                .maturity(maturity)
                .fixed_rate(finstack_quant_core::decimal::f64_to_decimal(rate)?)
                .inflation_index_id(self.params.curve_id.clone())
                .inflation_series(index.get_series().clone())
                .discount_curve_id(self.params.discount_curve_id.clone())
                .day_count(conventions.day_count)
                .fixed_compounding_basis(
                    if conventions.day_count == finstack_quant_core::dates::DayCount::OneOne {
                        FixedCompoundingBasis::AnnualGridShortFront
                    } else {
                        FixedCompoundingBasis::DayCount
                    },
                )
                .side(PayReceive::Pay)
                .lag_opt(Some(lag))
                .interpolation_opt(Some(conventions.interpolation))
                .base_cpi_opt(Some(base_cpi))
                .business_day_convention(conventions.business_day_convention)
                .calendar_id_opt(Some(conventions.calendar_id.clone().into()))
                .build()
                .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;
            reference_dates = if instrument
                .last_payment_date(&self.base_context, base_date)?
                .is_some_and(|pay| pay > base_date)
            {
                vec![maturity]
            } else {
                Vec::new()
            };
            Arc::new(instrument)
        };

        let mut final_month = None;
        for date in reference_dates {
            for month in finstack_quant_valuations_core::instruments::pricing::inflation::projected_reference_months(
                &index, date, base_date, lag, conventions.interpolation,
            )? {
                if month < self.params.source_base_date {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Inflation quote '{}' requires projected CPI for {month} before source origin {}",
                        raw.id(), self.params.source_base_date
                    )));
                }
                if month > self.params.source_base_date {
                    final_month = final_month.max(Some(month));
                }
            }
        }
        let fixing_date = final_month.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "Inflation quote '{}' has no live projected CPI exposure beyond source origin {}",
                raw.id(),
                self.params.source_base_date
            ))
        })?;
        let source = self.curve_from_knots(vec![
            (0.0, self.params.source_base_cpi),
            (1.0, self.params.source_base_cpi),
        ])?;
        let pillar_time = self.params.day_count.year_fraction(
            self.params.source_base_date,
            fixing_date,
            source.day_count_context(),
        )?;

        if !pillar_time.is_finite() || pillar_time <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Inflation quote '{}' has no positive source-clock pillar at {fixing_date}",
                raw.id()
            )));
        }
        Ok(PreparedQuote::new(
            Arc::new(raw),
            swap,
            fixing_date,
            pillar_time,
        ))
    }

    /// Build the CPI curve from knots that already include the `(0, base_cpi)` point.
    fn curve_from_knots(&self, knots: Vec<(f64, f64)>) -> Result<InflationCurve> {
        InflationCurve::builder(self.params.curve_id.to_string())
            .series(
                self.base_context
                    .get_inflation_index(self.params.curve_id.as_str())?
                    .get_series()
                    .clone(),
            )
            .base_date(self.params.source_base_date)
            .day_count(self.params.day_count)
            .calendar_id_opt(self.params.calendar_id.clone())
            .knots(knots)
            .interp(self.params.interpolation)
            .extrapolation(self.params.extrapolation)
            .build()
    }

    /// Execute the full calibration for an inflation curve step.
    pub(crate) fn solve(
        params: &InflationCurveParams,
        quotes: &[MarketQuote],
        context: &MarketContext,
        global_config: &CalibrationConfig,
    ) -> Result<(InflationCurve, CalibrationReport)> {
        let inflation_quotes: Vec<InflationQuote> = quotes.extract_quotes();

        if inflation_quotes.is_empty() {
            return Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::TooFewPoints,
            ));
        }

        let config = global_config.clone();

        let target = InflationCurveTarget::new(params.clone(), context.clone(), config.clone());
        let prepared_quotes = target.prepare_quotes(inflation_quotes)?;

        // Target-specific validation tolerance for inflation curves.
        let success_tolerance = config.inflation_curve.validation_tolerance;

        let (curve, mut report) = match params.method {
            CalibrationMethod::Bootstrap => bootstrap::bootstrap(
                &target,
                &prepared_quotes,
                Vec::new(),
                &config,
                success_tolerance,
            )?,
            CalibrationMethod::GlobalSolve {
                use_analytical_jacobian,
            } => global::optimize(
                &target,
                &prepared_quotes,
                &config,
                success_tolerance,
                use_analytical_jacobian,
            )?,
        };

        report.update_solver_config(config.solver);
        report.metadata.insert(
            "calibration_type".to_string(),
            "inflation_curve".to_string(),
        );
        report
            .metadata
            .insert("curve_id".to_string(), params.curve_id.to_string());
        report
            .metadata
            .insert("index".to_string(), params.index.clone());

        Ok((curve, report))
    }

    /// Compute CPI bounds for a given time based on reasonable inflation rate bounds.
    fn cpi_bounds_for_time(&self, time: f64) -> Result<(f64, f64)> {
        let base_cpi = self.params.source_base_cpi;
        let min_inflation = -0.10_f64;
        let max_inflation = 0.50_f64;
        let cpi_lo = (base_cpi * elementary::pow(1.0 + min_inflation, time))
            .max(self.config.inflation_curve.cpi_hard_min);
        let cpi_hi = (base_cpi * elementary::pow(1.0 + max_inflation, time))
            .min(self.config.inflation_curve.cpi_hard_max);
        Ok((cpi_lo, cpi_hi))
    }

    /// Validate a CPI knot value.
    fn validate_cpi_knot(&self, time: f64, value: f64) -> Result<()> {
        let cpi_min = self.config.inflation_curve.cpi_hard_min;
        let cpi_max = self.config.inflation_curve.cpi_hard_max;
        if !value.is_finite() {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Non-finite CPI value for {} at t={:.6}",
                    self.params.curve_id, time
                ),
                category: "bootstrapping".to_string(),
            });
        }
        if value < cpi_min {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "CPI value too low for {} at t={:.6}: {:.6} (min {:.6})",
                    self.params.curve_id, time, value, cpi_min
                ),
                category: "bootstrapping".to_string(),
            });
        }
        if value > cpi_max {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "CPI value too high for {} at t={:.6}: {:.6} (max {:.6})",
                    self.params.curve_id, time, value, cpi_max
                ),
                category: "bootstrapping".to_string(),
            });
        }
        Ok(())
    }
}

impl BootstrapTarget for InflationCurveTarget {
    type Quote = PreparedQuote<InflationQuote>;
    type Curve = InflationCurve;

    fn quote_value(&self, quote: &Self::Quote) -> Option<f64> {
        Some(quote.quote.rate())
    }

    fn residual_key(&self, quote: &Self::Quote, _idx: usize) -> String {
        quote.quote.id().as_str().to_string()
    }

    fn quote_time(&self, quote: &Self::Quote) -> Result<f64> {
        Ok(quote.pillar_time)
    }

    fn build_curve_for_solver(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
        let base_cpi = self.params.source_base_cpi;
        let mut full_knots = Vec::with_capacity(knots.len() + 1);
        full_knots.push((0.0, base_cpi));
        full_knots.extend_from_slice(knots);
        self.curve_from_knots(full_knots)
    }

    fn residual_units(&self) -> crate::report::ResidualUnits {
        crate::report::ResidualUnits::PvPerUnitNotional
    }

    fn calculate_residual(&self, curve: &Self::Curve, quote: &Self::Quote) -> Result<f64> {
        let base_date = self.params.base_date;
        // Context needs the curve being calibrated + discount curve
        self.scratch.with_curve(curve, |ctx| {
            let pv = quote.instrument.value_raw(ctx, base_date)?;
            Ok(pv / self.params.notional)
        })
    }

    fn initial_guess(&self, quote: &Self::Quote, _previous_knots: &[(f64, f64)]) -> Result<f64> {
        let t = self.quote_time(quote)?;
        let rate = quote.quote.rate();
        let base_cpi = self.params.source_base_cpi;
        Ok(base_cpi * elementary::exp(elementary::log1p(rate) * t))
    }

    fn validate_knot(&self, time: f64, value: f64) -> Result<()> {
        self.validate_cpi_knot(time, value)
    }

    fn knot_bounds(&self, _quote: &Self::Quote, _time: f64) -> (Option<f64>, Option<f64>) {
        (
            Some(self.config.inflation_curve.cpi_hard_min),
            Some(self.config.inflation_curve.cpi_hard_max),
        )
    }
}

impl GlobalSolveTarget for InflationCurveTarget {
    type Quote = PreparedQuote<InflationQuote>;
    type Curve = InflationCurve;

    fn build_time_grid_and_guesses(
        &self,
        quotes: &[Self::Quote],
    ) -> Result<TimeGridAndGuesses<Self::Quote>> {
        let base_cpi = self.params.source_base_cpi;

        let mut entries = Vec::with_capacity(quotes.len());

        for quote in quotes {
            let t = self.quote_time(quote)?;

            let rate = quote.quote.rate();

            // Initial guess: CPI = base_cpi * (1 + rate)^t
            let cpi_guess = base_cpi * elementary::exp(elementary::log1p(rate) * t);
            let (cpi_lo, cpi_hi) = self.cpi_bounds_for_time(t)?;
            let clamped_guess = cpi_guess.clamp(cpi_lo, cpi_hi);

            entries.push((t, clamped_guess, quote.clone()));
        }

        sorted_knot_grid(entries, "inflation")
    }

    fn build_curve_from_params(&self, times: &[f64], params: &[f64]) -> Result<Self::Curve> {
        let base_cpi = self.params.source_base_cpi;
        let mut knots = Vec::with_capacity(times.len() + 1);
        knots.push((0.0, base_cpi));

        for (&t, &cpi) in times.iter().zip(params.iter()) {
            self.validate_cpi_knot(t, cpi)?;
            knots.push((t, cpi));
        }

        self.curve_from_knots(knots)
    }

    fn residual_units(&self) -> crate::report::ResidualUnits {
        crate::report::ResidualUnits::PvPerUnitNotional
    }

    fn calculate_residuals(
        &self,
        curve: &Self::Curve,
        quotes: &[Self::Quote],
        residuals: &mut [f64],
    ) -> Result<()> {
        self.scratch.with_curve(curve, |ctx| {
            for (residual, quote) in residuals.iter_mut().zip(quotes) {
                *residual =
                    quote.instrument.value_raw(ctx, self.params.base_date)? / self.params.notional;
            }
            Ok(())
        })
    }

    fn quote_value(&self, quote: &Self::Quote) -> Option<f64> {
        Some(quote.quote.rate())
    }

    fn residual_key(&self, quote: &Self::Quote, _idx: usize) -> String {
        quote.quote.id().as_str().to_string()
    }

    fn residual_weights(&self, quotes: &[Self::Quote], weights_out: &mut [f64]) -> Result<()> {
        for (i, quote) in quotes.iter().enumerate() {
            let t = self.quote_time(quote)?.max(1e-6);

            // Use inflation-curve-specific weighting scheme, not discount curve's.
            weights_out[i] = scheme_factor(&self.config.inflation_curve.weighting_scheme, t)
                .max(WEIGHT_MIN_FLOOR);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::validate_quote_identity;

    #[test]
    fn inflation_quote_identity_uses_the_configured_index_not_output_curve_id() {
        assert!(validate_quote_identity("USA-CPI-U", "USA-CPI-U").is_ok());
        let error = validate_quote_identity("USD-CPI", "USA-CPI-U")
            .expect_err("output curve ID must not stand in for the quote index");
        assert!(
            error
                .to_string()
                .contains("does not match calibrator index")
        );
    }
}
