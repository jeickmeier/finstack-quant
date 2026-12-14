//! Forward curve calibration target.

use crate::CalibrationReport;
use crate::api::schema::ForwardCurveParams;
use crate::build::prepared::PreparedQuote;
use crate::config::CalibrationConfig;
use crate::quotes::MarketQuote;
use crate::quotes::RateQuote;
use crate::solver::global;
use crate::solver::traits::GlobalSolveTarget;
use crate::solver::traits::TimeGridAndGuesses;
use crate::targets::rate_recipe::rate_calibration_recipe;
use crate::targets::setup::{
    ContextScratch, discount_and_forward_curve_ids, prepare_rate_calibration_quotes,
    pv01_residual_weight,
};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
#[cfg(test)]
use finstack_quant_core::market_data::term_structures::RateCalibrationCurveRole;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_rates::deposit::Deposit;
use finstack_quant_valuations_rates::ir_future::InterestRateFuture;
use std::cell::Cell;

/// Parameters for constructing a `ForwardCurveTarget`.
#[derive(Clone)]
pub(crate) struct ForwardCurveTargetParams {
    /// Base date for the curve (valuation date).
    pub(crate) base_date: Date,
    /// Currency of the forward curve (e.g. USD).
    pub(crate) currency: Currency,
    /// Unique identifier for the forward curve being calibrated.
    pub(crate) fwd_curve_id: CurveId,
    /// Contractual index tenor metadata attached to the calibrated curve.
    pub(crate) index_tenor: Option<Tenor>,
    /// Policy controlling queries beyond the final fitted pillar time.
    pub(crate) extrapolation: ExtrapolationPolicy,
    /// Numerical interpolation style used during the solving process.
    pub(crate) solve_interp: InterpStyle,
    /// Global calibration settings (tolerances, rate bounds).
    pub(crate) config: CalibrationConfig,
    /// Convention for converting dates to time axis (year fractions).
    pub(crate) time_day_count: DayCount,
    /// Residual normalization notional (used to scale PV residuals to per-unit notional).
    pub(crate) residual_notional: f64,
}

/// Target for simultaneous forward-curve calibration.
///
/// Maps each quote's projection horizon to an ordered positive pillar grid and
/// solves for piecewise segment continuous forwards parameterizing positive
/// normalized projection factors `P(0) = 1`, `P_i = P_{i-1} * exp(-f_i * dt_i)`.
pub(crate) struct ForwardCurveTarget {
    /// Construction parameters (dates, ids, conventions, config).
    pub(crate) params: ForwardCurveTargetParams,
    /// Reusable scratch context (see [`ContextScratch`]).
    scratch: ContextScratch,
    /// Number of global parameters, populated when the solve grid is built.
    parameter_count: Cell<usize>,
}

impl ForwardCurveTarget {
    /// Create a new `ForwardCurveTarget` from parameters.
    pub(crate) fn new(params: ForwardCurveTargetParams, base_context: MarketContext) -> Self {
        let scratch = ContextScratch::new(base_context);
        Self {
            params,
            scratch,
            parameter_count: Cell::new(0),
        }
    }

    /// Execute the full calibration for a forward curve step.
    pub(crate) fn solve(
        params: &ForwardCurveParams,
        quotes: &[MarketQuote],
        context: &MarketContext,
        global_config: &CalibrationConfig,
    ) -> Result<(ForwardCurve, CalibrationReport)> {
        // Forward-curve preflight: prepare quotes; both the discount curve (already in
        // `context`) and the forward curve being built are registered so projected legs
        // price against the right curves.
        let mut benchmark = None;
        for quote in quotes {
            let MarketQuote::Rates(quote) = quote else {
                return Err(finstack_quant_core::Error::Validation(
                    "Forward curve calibration requires rate quotes".into(),
                ));
            };
            super::setup::validate_rate_currency(quote, params.currency)?;
            let index = super::setup::rate_quote_index_id(quote)?;
            let conventions = super::setup::rate_quote_index(quote)?;
            if benchmark
                .replace(index)
                .is_some_and(|previous| previous != index)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Forward curve {} requires quotes on one fixing benchmark",
                    params.curve_id
                )));
            }
            if params.index_tenor.is_some() && conventions.tenor != params.index_tenor {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Forward quote {} references {} with a different index tenor",
                    quote.id(),
                    index
                )));
            }
        }
        let prepared = prepare_rate_calibration_quotes(
            quotes,
            params.base_date,
            discount_and_forward_curve_ids(
                params.discount_curve_id.as_ref(),
                params.curve_id.as_ref(),
            ),
            params.conventions.curve_day_count,
            1_000_000.0,
            params.conventions.ois_compounding,
        )?;
        let prepared_quotes = prepared.quotes;
        let curve_day_count = prepared.curve_day_count;

        let config = global_config.clone();

        let target = ForwardCurveTarget::new(
            ForwardCurveTargetParams {
                base_date: params.base_date,
                currency: params.currency,
                fwd_curve_id: params.curve_id.clone(),
                index_tenor: params.index_tenor,
                extrapolation: params.extrapolation,
                solve_interp: params.interpolation,
                config: config.clone(),
                time_day_count: curve_day_count,
                residual_notional: 1_000_000.0,
            },
            context.clone(),
        );

        let success_tolerance = config.forward_curve.validation_tolerance;

        // Fit piecewise segment continuous forwards parameterizing positive
        // normalized projection factors simultaneously over all quote pillars.
        let (curve, mut report) =
            global::optimize(&target, &prepared_quotes, &config, success_tolerance, false)?;
        let observations = target.projected_benchmark_rates(&curve, &prepared_quotes)?;
        report = crate::validation::attach_validation_result(
            report,
            target.validate_benchmark_rates(&observations),
            &config,
        );
        let rate_calibration = rate_calibration_recipe(
            crate::api::schema::StepParams::Forward(params.clone()),
            curve_day_count,
            &prepared_quotes,
            global_config,
            &report,
        )?;
        let curve = curve
            .to_builder_with_id(curve.id().clone())
            .rate_calibration(rate_calibration)
            .build()?;
        report.metadata.insert(
            "forward_parameterization".to_string(),
            "positive_projection_factors".to_string(),
        );

        report.update_solver_config(config.solver);

        Ok((curve, report))
    }

    /// Reuse the same instrument schedules and index day counts as quote pricing.
    fn projected_benchmark_rates<'a>(
        &self,
        curve: &ForwardCurve,
        quotes: &'a [PreparedQuote<RateQuote>],
    ) -> Result<Vec<(&'a str, Date, f64)>> {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_valuations_rates::{fra::ForwardRateAgreement, irs::InterestRateSwap};
        let as_of = self.params.base_date;
        self.scratch.with_curve(curve, |ctx| {
            let mut rates = Vec::new();
            for pq in quotes {
                let id = pq.quote.id();
                let invalid_type = || finstack_quant_core::Error::Validation(format!(
                    "Forward benchmark {id} has an inconsistent prepared instrument"
                ));
                let mut record = |date, rate| rates.push((id.as_str(), date, rate));
                match pq.quote.as_ref() {
                    RateQuote::Deposit { .. } => {
                        let (date, rate, _) = Self::deposit_projection(curve, pq)?;
                        record(date, rate);
                    }
                    RateQuote::Fra { .. } => {
                        let fra = pq.instrument.as_any().downcast_ref::<ForwardRateAgreement>().ok_or_else(invalid_type)?;
                        let fixing = fra.resolved_fixing_date()?;
                        if fixing >= as_of && fra.start_date > as_of {
                            let accrual = fra.day_count.year_fraction(fra.start_date, fra.maturity, DayCountContext::default())?;
                            record(fixing, curve.rate_between_dates(fra.start_date, fra.maturity, accrual)?);
                        }
                    }
                    RateQuote::Futures { .. } => {
                        let future = pq.instrument.as_any().downcast_ref::<InterestRateFuture>().ok_or_else(invalid_type)?;
                        for (date, rate) in future.projected_index_rates(ctx, as_of)? {
                            record(date, rate);
                        }
                    }
                    RateQuote::Swap { .. } => {
                        let swap = pq.instrument.as_any().downcast_ref::<InterestRateSwap>().ok_or_else(invalid_type)?;
                        let schedule = swap.raw_cashflow_schedule(ctx, as_of)?;
                        use finstack_quant_cashflows::builder::FloatingLegCompounding;
                        let uses_same_day_print = matches!(swap.float_leg.compounding,
                            FloatingLegCompounding::Simple | FloatingLegCompounding::SimpleAverage);
                        for fixing in &schedule.get_meta().projected_fixings {
                            if fixing.date < as_of {
                                continue;
                            }
                            // Term-rate coupons use an available same-day publication.
                            // Compounded OIS is valued before the overnight publication.
                            if uses_same_day_print && fixing.date == as_of
                                && ctx.get_series(&fixing.series_id)
                                    .and_then(|series| series.get_value_exact(as_of)).is_ok() {
                                continue;
                            }
                            let rate = fixing.value.ok_or_else(|| finstack_quant_core::Error::Validation(format!(
                                "Forward benchmark {id} has an unavailable projected fixing on {}", fixing.date
                            )))?;
                            record(fixing.date, rate);
                        }
                    }
                }
            }
            Ok(rates)
        })
    }

    fn validate_benchmark_rates(&self, observations: &[(&str, Date, f64)]) -> Result<()> {
        let policy = &self.params.config.validation;
        for (id, date, rate) in observations {
            let below_floor = (policy.check_forward_positivity || policy.check_arbitrage)
                && *rate < policy.min_forward_rate;
            if !rate.is_finite() || below_floor || *rate > policy.max_forward_rate {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Forward benchmark {id} projected rate {rate} on {date} outside contractual simple rate limits [{}, {}]",
                    policy.min_forward_rate, policy.max_forward_rate
                )));
            }
        }
        Ok(())
    }

    /// Date, contractual simple index rate, and accrual fraction used by both the fit and the bounds check.
    fn deposit_projection(
        curve: &ForwardCurve,
        pq: &PreparedQuote<RateQuote>,
    ) -> Result<(Date, f64, f64)> {
        let deposit = pq
            .instrument
            .as_any()
            .downcast_ref::<Deposit>()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "Forward deposit quote {} did not build a Deposit instrument",
                    pq.quote.id()
                ))
            })?;
        let accrual = deposit.day_count.year_fraction(
            deposit.start_date,
            deposit.maturity,
            DayCountContext::default(),
        )?;
        let rate = curve.rate_between_dates(deposit.start_date, deposit.maturity, accrual)?;
        Ok((deposit.start_date, rate, accrual))
    }
}

impl GlobalSolveTarget for ForwardCurveTarget {
    type Quote = PreparedQuote<RateQuote>;
    type Curve = ForwardCurve;

    fn build_time_grid_and_guesses(
        &self,
        quotes: &[Self::Quote],
    ) -> Result<TimeGridAndGuesses<Self::Quote>> {
        if quotes.is_empty() {
            return Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::TooFewPoints,
            ));
        }

        let mut entries = Vec::with_capacity(quotes.len());
        for pq in quotes {
            let pillar_date = pq.pillar_date;
            let pillar_time = self.params.time_day_count.year_fraction(
                self.params.base_date,
                pillar_date,
                DayCountContext::default(),
            )?;
            if !pillar_time.is_finite() || pillar_time <= 0.0 {
                return Err(finstack_quant_core::Error::Calibration {
                    message: format!(
                        "Forward quote {} has non-positive pillar time {pillar_time:.12} ({pillar_date})",
                        pq.quote.id()
                    ),
                    category: "global_solve".to_string(),
                });
            }
            entries.push((pillar_time, pillar_date, pq.quote.implied_rate()));
        }
        entries.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let mut times: Vec<f64> = Vec::with_capacity(entries.len());
        let mut initials: Vec<f64> = Vec::with_capacity(entries.len());
        let mut prev_date: Option<Date> = None;
        for (time, date, initial) in entries {
            if let (Some(&last_time), Some(last_date)) = (times.last(), prev_date)
                && (time - last_time).abs() <= 1e-12
            {
                if date != last_date {
                    return Err(finstack_quant_core::Error::Calibration {
                        message: format!(
                            "Distinct forward pillar dates {last_date} and {date} map to identical time t={time:.12} under {:?}",
                            self.params.time_day_count
                        ),
                        category: "global_solve".to_string(),
                    });
                }
                continue;
            }
            times.push(time);
            initials.push(initial);
            prev_date = Some(date);
        }

        self.parameter_count.set(times.len());
        Ok(TimeGridAndGuesses {
            times,
            initials,
            quotes: quotes.to_vec(),
        })
    }

    fn build_curve_from_params(&self, times: &[f64], params: &[f64]) -> Result<Self::Curve> {
        if times.len() != params.len() {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Forward global solve dimension mismatch: {} times vs {} params",
                    times.len(),
                    params.len()
                ),
                category: "global_solve".to_string(),
            });
        }
        if times.is_empty() {
            return Err(finstack_quant_core::Error::Calibration {
                message: "Forward global solve requires at least one positive pillar".to_string(),
                category: "global_solve".to_string(),
            });
        }

        let mut factors = Vec::with_capacity(times.len() + 1);
        factors.push((0.0, 1.0));
        let mut factor = 1.0;
        let mut prev_t = 0.0;
        for (&t, &seg_rate) in times.iter().zip(params.iter()) {
            let dt = t - prev_t;
            if !t.is_finite() || !seg_rate.is_finite() || dt <= 0.0 {
                return Err(finstack_quant_core::Error::Calibration {
                    message: format!(
                        "Invalid forward curve segment: prev_t={prev_t}, t={t}, rate={seg_rate}"
                    ),
                    category: "global_solve".to_string(),
                });
            }
            factor *= Compounding::Continuous.df_from_rate(seg_rate, dt)?;
            factors.push((t, factor));
            prev_t = t;
        }

        ForwardCurve::builder(self.params.fwd_curve_id.clone())
            .base_date(self.params.base_date)
            .index_tenor_opt(self.params.index_tenor)
            .knots(factors)
            .interp(self.params.solve_interp)
            .extrapolation(self.params.extrapolation)
            .day_count(self.params.time_day_count)
            .build()
            .map_err(|error| finstack_quant_core::Error::Calibration {
                message: format!("Failed to build forward projection factor curve: {error}"),
                category: "global_solve".to_string(),
            })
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
        if residuals.len() != quotes.len() {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Forward global solve requires residuals.len() == quotes.len(); got {} vs {}",
                    residuals.len(),
                    quotes.len()
                ),
                category: "global_solve".to_string(),
            });
        }
        self.scratch.with_curve(curve, |ctx| {
            for (residual, pq) in residuals.iter_mut().zip(quotes) {
                if !self.params.residual_notional.is_finite()
                    || self.params.residual_notional <= 0.0
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Invalid residual_notional {}: expected finite positive value",
                        self.params.residual_notional
                    )));
                }
                // Deposits price off the discount curve, not the projection curve
                // being fitted. Convert the index-basis forward error into PV per
                // unit notional (`τ·Δr`) so deposits share residual space with
                // FRA / futures / swap `value_raw / notional`.
                *residual = if let RateQuote::Deposit { rate, .. } = pq.quote.as_ref() {
                    let (_, projected, accrual) = Self::deposit_projection(curve, pq)?;
                    (projected - rate) * accrual
                } else {
                    pq.instrument.value_raw(ctx, self.params.base_date)?
                        / self.params.residual_notional
                };
            }
            Ok(())
        })
    }

    fn quote_value(&self, quote: &Self::Quote) -> Option<f64> {
        Some(quote.quote.value())
    }

    fn residual_key(&self, quote: &Self::Quote, _idx: usize) -> String {
        quote.quote.id().as_str().to_string()
    }

    fn residual_weights(&self, quotes: &[Self::Quote], weights_out: &mut [f64]) -> Result<()> {
        for (quote, weight) in quotes.iter().zip(weights_out.iter_mut()) {
            let time = quote.pillar_time.max(1e-6);
            *weight = pv01_residual_weight(
                quote,
                time,
                &self.params.config.forward_curve.weighting_scheme,
            );
        }
        Ok(())
    }

    fn lower_bounds(&self) -> Option<Vec<f64>> {
        let bounds = self
            .params
            .config
            .effective_rate_bounds(self.params.currency);
        Some(vec![bounds.min_rate; self.parameter_count.get()])
    }

    fn upper_bounds(&self) -> Option<Vec<f64>> {
        let bounds = self
            .params
            .config
            .effective_rate_bounds(self.params.currency);
        Some(vec![bounds.max_rate; self.parameter_count.get()])
    }
}

#[cfg(test)]
#[path = "tests/forward.rs"]
mod tests;
