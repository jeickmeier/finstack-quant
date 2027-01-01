//! Autocallable Monte Carlo pricer.

use crate::autocallable::types::Autocallable;
use crate::past_fixings::fixing_on;
use crate::piecewise_gbm::{GbmVolSource, PiecewiseGbmMc, bootstrap_forward_gbm};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::payoff::autocallable::AutocallableParams;
use finstack_quant_models::monte_carlo::payoff::autocallable::AutocallablePayoff;
use finstack_quant_models::monte_carlo::payoff::autocallable::TriggerConvention::ContractDecimal;
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;
use finstack_quant_valuations_core::instruments::{Instrument, PaymentDisposition};
use finstack_quant_valuations_core::metrics::PeriodCash;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;
use rust_decimal::Decimal;

/// Cash fixed by the observations on or before one date, per unit of notional.
struct ObservedHistory {
    /// Number of observation dates passed.
    observed: usize,
    /// Earned coupons by fixing row, payment date and signed fraction.
    coupons: Vec<(usize, Date, Decimal)>,
    /// Payment date of an early redemption at par. Observation stops there.
    called: Option<Date>,
    /// Lowest observed level.
    min_spot: Option<f64>,
    /// Coupons missed so far that a later observation can still pay.
    unpaid_memory: Decimal,
}

impl ObservedHistory {
    /// Redemption paid at expiry, once the last observation passed uncalled.
    fn redemption_ratio(&self, inst: &Autocallable, s0: Option<f64>) -> Result<Option<f64>> {
        let Some(last) = inst
            .observations
            .last()
            .filter(|_| self.called.is_none() && self.observed == inst.observations.len())
        else {
            return Ok(None);
        };
        let s0 = s0.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "Autocallable '{}' requires initial_level to compute redemption ratio",
                inst.id
            ))
        })?;
        Ok(Some(inst.final_payoff_type.redemption_ratio(
            observed_level(inst, last.date, last.date)?,
            self.min_spot,
            s0,
            ContractDecimal,
        )?))
    }
}

fn observed_level(inst: &Autocallable, date: Date, through: Date) -> Result<f64> {
    fixing_on(&inst.past_fixings, date)?.ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "Autocallable '{}': observation date {date} is on or before {through} but has \
             no entry in past_fixings; provide the observed fixing to price this \
             seasoned trade",
            inst.id
        ))
    })
}

/// Evaluate every observation dated on or before `through` on its recorded level.
fn observed_history(
    inst: &Autocallable,
    s0: Option<f64>,
    through: Date,
) -> Result<ObservedHistory> {
    let observed = inst
        .observations
        .iter()
        .take_while(|row| row.date <= through)
        .count();
    let mut history = ObservedHistory {
        observed,
        coupons: Vec::new(),
        called: None,
        min_spot: None,
        unpaid_memory: Decimal::ZERO,
    };
    if observed == 0 {
        return Ok(history);
    }
    let s0 = s0.ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "Autocallable '{}' has {observed} past observation dates but no initial_level; \
             the strike-set level is required to evaluate past barriers",
            inst.id
        ))
    })?;
    for idx in 0..observed {
        let row = inst.observations[idx];
        let level = observed_level(inst, row.date, through)?;
        let payment_date = || {
            row.payment_date.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "missing payment date for earned autocall cash".into(),
                )
            })
        };
        let decision = row.terms().observe(
            level,
            s0,
            inst.memory_coupons.then_some(history.unpaid_memory),
            ContractDecimal,
        )?;
        history.min_spot = Some(history.min_spot.map_or(level, |min| min.min(level)));
        history.unpaid_memory = decision.memory;
        if let Some(earned) = decision.earned {
            history.coupons.push((idx, payment_date()?, earned));
        }
        if decision.called {
            history.called = Some(payment_date()?);
            break;
        }
    }
    Ok(history)
}

/// Build the cashflow schedule with separate dated confirmed coupon and
/// principal legs rather than collapsing earned intermediate coupons to expiry.
pub(super) fn confirmed_cashflow_schedule(
    inst: &Autocallable,
    curves: &MarketContext,
    as_of: Date,
) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
    use finstack_quant_core::market_data::traits::Discounting;
    use finstack_quant_valuations_core::instruments::Instrument;

    inst.validate()?;
    let mut flows = Vec::new();
    let history = observed_history(inst, inst.initial_level, as_of)?;
    for row in &inst.observations[history.observed..] {
        if let (Some(status), Some(due)) = (row.coupon_status, row.payment_date) {
            PaymentDisposition::payable(Some(status), due, as_of)?;
        }
    }
    let redemption = history.redemption_ratio(inst, inst.initial_level)?;
    let fully_observed = history.called.is_some() || redemption.is_some();
    let principal_date = history.called.unwrap_or(inst.expiry);
    let principal_due = PaymentDisposition::payable(inst.principal_status, principal_date, as_of)?;

    let factor_on = |date: Date| {
        if date == as_of {
            Ok(1.0)
        } else {
            curves
                .get_discount(inst.discount_curve_id.as_str())?
                .df_between_dates(as_of, date)
        }
    };
    let ccy = inst.notional.currency();
    let mut known_pv = 0.0;

    for &(idx, pay_date, coupon) in &history.coupons {
        let status = inst.observations[idx].coupon_status;
        if PaymentDisposition::payable(status, pay_date, as_of)? {
            let amt = inst.notional.checked_mul(coupon)?;
            if amt.amount() != 0.0 {
                if !fully_observed {
                    known_pv += amt.amount() * factor_on(pay_date)?;
                }
                flows.push((pay_date, amt));
            }
        }
    }

    if fully_observed && principal_due {
        let amt = inst.notional.checked_mul_f64(redemption.unwrap_or(1.0))?;
        if amt.amount() != 0.0 {
            flows.push((principal_date, amt));
        }
    }

    let repr = if fully_observed {
        if flows.is_empty() {
            finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
        } else {
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual
        }
    } else {
        let total_pv = inst.base_value_raw(curves, as_of)?;
        let residual_pv = total_pv - known_pv;
        if residual_pv != 0.0 {
            let df = factor_on(inst.expiry)?;
            let expected = if df > 0.0 {
                residual_pv / df
            } else {
                residual_pv
            };
            flows.push((inst.expiry, Money::from_model_value(expected, ccy)?));
        }
        finstack_quant_cashflows::builder::CashflowRepresentation::Projected
    };

    flows.sort_by_key(|(date, _)| *date);
    finstack_quant_cashflows::schedule_from_dated_flows(
        flows,
        finstack_quant_core::cashflow::CFKind::Fixed,
        None,
        finstack_quant_cashflows::builder::CashFlowMeta::new(repr),
    )
}

/// Coupons and redemption paid in `(start, end]` from recorded fixings.
///
/// Does not fabricate missing fixings from held opening spot (consistent with
/// `theta_observed_state` returning `Ok(None)`).
pub(crate) fn paid_cash(
    inst: &Autocallable,
    market: &MarketContext,
    (start, end): (Date, Date),
    base_currency: finstack_quant_core::currency::Currency,
) -> Result<PeriodCash> {
    let mut cash = PeriodCash::zero(base_currency);
    let mut pay = |date: Date, paid: Money, is_income: bool| -> Result<()> {
        if date > start && date <= end {
            let paid = PeriodCash::paid_on(paid, is_income, market, date, base_currency)?;
            cash = cash.checked_add(paid)?;
        }
        Ok(())
    };
    let s0 = inst.initial_level;
    let history = observed_history(inst, s0, end)?;
    for &(_, date, coupon) in &history.coupons {
        pay(date, inst.notional.checked_mul(coupon)?, true)?;
    }
    if let Some(date) = history.called {
        pay(date, inst.notional, false)?;
    } else if let Some(ratio) = history.redemption_ratio(inst, s0)? {
        pay(inst.expiry, inst.notional.checked_mul_f64(ratio)?, false)?;
    }
    Ok(cash)
}

/// Autocallable Monte Carlo pricer.
pub struct AutocallableMcPricer {
    config: PathDependentPricerConfig,
}

impl AutocallableMcPricer {
    /// Create an autocallable MC pricer with antithetic variance reduction.
    pub fn new() -> Self {
        Self {
            config: PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), true)
            },
        }
    }

    /// Price an autocallable using Monte Carlo.
    fn price_internal(
        &self,
        inst: &Autocallable,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<(
        finstack_quant_core::money::Money,
        Option<finstack_quant_models::monte_carlo::results::MoneyEstimate>,
    )> {
        inst.validate()?;

        // Use explicit expiry as the contractual settlement/maturity date.
        //
        // The instrument clock measures process time and scalar volatility.
        // Surface variance and discounting each use their own dated basis.
        let final_date = inst.expiry;
        let model_day_count = inst.day_count;

        // Every observation date on or before as_of must have an observed
        // fixing: evaluating past dates against simulated spot would both
        // randomize already-known outcomes and future-value past cashflows
        // (df_ratio > 1).
        if inst.strike_setting_date.is_some_and(|date| date > as_of)
            || (inst.initial_level.is_none() && inst.strike_setting_date != Some(as_of))
        {
            return Err(finstack_quant_core::Error::Validation(
                "Autocallable requires a known initial_level except on the strike-setting date"
                    .into(),
            ));
        }
        let history = observed_history(inst, inst.initial_level, as_of)?;
        let future = &inst.observations[history.observed..];
        // Future payoff terms describe contingent amounts only. Check any
        // recorded disposition before converting the rows to those terms.
        for row in future {
            if let (Some(status), Some(due)) = (row.coupon_status, row.payment_date) {
                PaymentDisposition::payable(Some(status), due, as_of)?;
            }
        }
        let past_min_spot = history.min_spot;
        let prior_memory_coupons = history.unpaid_memory;
        let mut fixed_coupons = Money::zero(inst.notional.currency());
        let redemption = history.redemption_ratio(inst, inst.initial_level)?;
        let known = history.called.is_some() || redemption.is_some();
        let principal_date = history.called.unwrap_or(final_date);
        let principal_due =
            PaymentDisposition::payable(inst.principal_status, principal_date, as_of)?;
        let factor_on = |date| {
            if date == as_of {
                Ok(1.0)
            } else {
                curves
                    .get_discount(inst.discount_curve_id.as_str())?
                    .df_between_dates(as_of, date)
            }
        };
        // A known note is priced directly on the payment dates. Only live
        // simulation needs an equivalent amount at the expiry reference.
        let discount_factor = if known { 1.0 } else { factor_on(final_date)? };
        let capture_cash =
            finstack_quant_models::capture::path_request().is_some_and(|req| req.cashflows);
        let mut pending_coupons = Vec::new();
        for &(row, payment_date, coupon) in &history.coupons {
            let status = inst.observations[row].coupon_status;
            if PaymentDisposition::payable(status, payment_date, as_of)? {
                let payment_df = factor_on(payment_date)?;
                let factor = if known {
                    payment_df
                } else {
                    payment_df / discount_factor
                };
                let cash = inst.notional.checked_mul(coupon)?.checked_mul_f64(factor)?;
                fixed_coupons = fixed_coupons.checked_add(cash)?;
                if capture_cash {
                    pending_coupons.push((payment_date, coupon, payment_df));
                }
            }
        }
        if known {
            if principal_due {
                let principal = inst
                    .notional
                    .checked_mul_f64(redemption.unwrap_or(1.0))?
                    .checked_mul_f64(factor_on(principal_date)?)?;
                fixed_coupons = fixed_coupons.checked_add(principal)?;
            }
            return Ok((fixed_coupons, None));
        }

        let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;
        let initial_spot = finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(curves.get_price(&inst.spot_id)?,inst.notional.currency())?;
        let s0 = inst.initial_level.unwrap_or(initial_spot);
        let future_dates: Vec<_> = future.iter().map(|row| row.date).collect();

        let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            curves,
            inst.div_yield_id.as_ref(),
        )?;

        // Map future observations to the instrument's process clock.
        let observation_times: Vec<f64> = future_dates
            .iter()
            .map(|&date| model_day_count.year_fraction(as_of, date, DayCountContext::default()))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;

        // The last fixing closes the stochastic path. A later payment
        // changes the discount factor only.
        if observation_times.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "Autocallable needs a future observation".into(),
            ));
        }
        let check_points: Vec<_> = observation_times
            .iter()
            .copied()
            .zip(future_dates.iter().copied())
            .collect();
        let process = bootstrap_forward_gbm(
            disc_curve.as_ref(),
            GbmVolSource {
                curves,
                market_quotes: &inst.instrument_pricing_overrides.market_quotes,
                vol_surface_id: inst.vol_surface_id.as_str(),
            },
            as_of,
            initial_spot,
            q,
            &check_points,
            &format!("Autocallable {}", inst.id),
        )?;

        // Convert each observation's contractual payment to expiry-value units
        // because the engine applies `DF(as_of, expiry)` once to the path payoff.
        let mut future_payments = Vec::new();
        let payment_df_ratios: Vec<f64> = future
            .iter()
            .map(|row| {
                let factor = row.payment_date.map(factor_on).transpose()?;
                if capture_cash {
                    future_payments.push(row.payment_date.zip(factor));
                }
                // A pure observation has no intermediate payment to convert.
                Ok(factor.map_or(1., |df| df / discount_factor))
            })
            .collect::<Result<Vec<_>>>()?;

        let payoff = AutocallablePayoff::new(AutocallableParams {
            trigger_convention: ContractDecimal,
            observation_dates: observation_times.clone(),
            observations: future.iter().map(|row| row.terms()).collect(),
            memory_coupons: inst.memory_coupons,
            final_payoff_type: inst.final_payoff_type,
            notional: inst.notional,
            initial_spot: s0,
            payment_df_ratios,
        })?
        .with_seasoned_state(past_min_spot, prior_memory_coupons, fixed_coupons)?;

        let payoff = if capture_cash {
            payoff.with_payment_schedule(future_payments, final_date, pending_coupons)?
        } else {
            payoff
        };

        let model_cfg = &inst.instrument_pricing_overrides.model_config;
        let num_paths = model_cfg.mc_paths.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "Autocallable '{}' requires explicit model_config.mc_paths",
                inst.id
            ))
        })?;
        let scenario = model_cfg.mc_seed_scenario.as_deref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "Autocallable '{}' requires explicit model_config.mc_seed_scenario",
                inst.id
            ))
        })?;
        // Exact event-only nodes: PiecewiseExactGbm is exact across each checkpoint interval.
        let grid_times = std::iter::once(0.0)
            .chain(observation_times.iter().copied())
            .collect();
        let time_grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(grid_times)?;
        const MAX_TRAJECTORY_STEPS: usize = 50_000_000;
        let trajectory_steps = num_paths
            .checked_mul(time_grid.get_num_steps())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "Autocallable MC trajectory-step budget overflow".into(),
                )
            })?;
        if trajectory_steps > MAX_TRAJECTORY_STEPS {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Autocallable '{}' MC trajectory steps ({trajectory_steps}) exceed maximum budget {MAX_TRAJECTORY_STEPS}",
                inst.id
            )));
        }
        let seed = finstack_quant_models::monte_carlo::seed::derive_seed(&inst.id, scenario);
        let mut merged_cfg = self.config.clone();
        merged_cfg.num_paths = num_paths;
        merged_cfg.seed = seed;
        if let Some(antithetic) = model_cfg.mc_antithetic {
            merged_cfg.antithetic = antithetic;
        }
        merged_cfg.validate()?;

        let payoff = payoff.with_observation_dates(
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                &time_grid,
                as_of,
                future_dates[future_dates.len() - 1],
                check_points.iter().copied(),
            ),
        );

        // Mirror `PathDependentPricer::price` (non-Sobol path) but drive
        // the piecewise process with its exact discretization.
        let result = PiecewiseGbmMc {
            config: &merged_cfg,
            overrides: &inst.instrument_pricing_overrides,
            time_grid,
            process: &process,
            initial_spot,
            currency: inst.notional.currency(),
            settlement_date: inst.expiry,
            discount_factor,
        }
        .price(&payoff)?;

        let mean = result.mean;
        Ok((mean, Some(result)))
    }

    pub(crate) fn paired_spot_greek(
        &self,
        inst: &Autocallable,
        curves: &MarketContext,
        as_of: Date,
        bump_fraction: f64,
        unit: finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffUnit,
    ) -> Result<Option<finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffEstimate>>
    {
        use finstack_quant_models::monte_carlo::process::piecewise_gbm::PiecewiseExactGbm;
        use finstack_quant_valuations_core::instruments::pricing::monte_carlo::{
            PairedMcSpotGreekParams, run_paired_mc_spot_greek,
        };

        inst.validate()?;
        let final_date = inst.expiry;
        let model_day_count = inst.day_count;
        if inst.strike_setting_date.is_some_and(|date| date > as_of)
            || (inst.initial_level.is_none() && inst.strike_setting_date != Some(as_of))
        {
            return Err(finstack_quant_core::Error::Validation(
                "Autocallable requires a known initial_level except on the strike-setting date"
                    .into(),
            ));
        }
        let history = observed_history(inst, inst.initial_level, as_of)?;
        let future = &inst.observations[history.observed..];
        for row in future {
            if let (Some(status), Some(due)) = (row.coupon_status, row.payment_date) {
                PaymentDisposition::payable(Some(status), due, as_of)?;
            }
        }
        let redemption = history.redemption_ratio(inst, inst.initial_level)?;
        let known = history.called.is_some() || redemption.is_some();
        if known {
            return Ok(None);
        }
        let factor_on = |date| {
            if date == as_of {
                Ok(1.0)
            } else {
                curves
                    .get_discount(inst.discount_curve_id.as_str())?
                    .df_between_dates(as_of, date)
            }
        };
        let discount_factor = factor_on(final_date)?;
        let mut fixed_coupons = Money::zero(inst.notional.currency());
        for &(row, payment_date, coupon) in &history.coupons {
            let status = inst.observations[row].coupon_status;
            if PaymentDisposition::payable(status, payment_date, as_of)? {
                let payment_df = factor_on(payment_date)?;
                let cash = inst
                    .notional
                    .checked_mul(coupon)?
                    .checked_mul_f64(payment_df / discount_factor)?;
                fixed_coupons = fixed_coupons.checked_add(cash)?;
            }
        }
        let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;
        let initial_spot = finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            curves.get_price(&inst.spot_id)?,
            inst.notional.currency(),
        )?;
        let s0 = inst.initial_level.unwrap_or(initial_spot);
        let future_dates: Vec<_> = future.iter().map(|row| row.date).collect();
        let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            curves,
            inst.div_yield_id.as_ref(),
        )?;
        let observation_times: Vec<f64> = future_dates
            .iter()
            .map(|&date| model_day_count.year_fraction(as_of, date, DayCountContext::default()))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        if observation_times.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "Autocallable needs a future observation".into(),
            ));
        }
        let check_points: Vec<_> = observation_times
            .iter()
            .copied()
            .zip(future_dates.iter().copied())
            .collect();
        let process = bootstrap_forward_gbm(
            disc_curve.as_ref(),
            GbmVolSource {
                curves,
                market_quotes: &inst.instrument_pricing_overrides.market_quotes,
                vol_surface_id: inst.vol_surface_id.as_str(),
            },
            as_of,
            initial_spot,
            q,
            &check_points,
            &format!("Autocallable {}", inst.id),
        )?;
        let payment_df_ratios: Vec<f64> = future
            .iter()
            .map(|row| {
                let factor = row.payment_date.map(factor_on).transpose()?;
                Ok(factor.map_or(1., |df| df / discount_factor))
            })
            .collect::<Result<Vec<_>>>()?;
        let payoff = AutocallablePayoff::new(AutocallableParams {
            trigger_convention: ContractDecimal,
            observation_dates: observation_times.clone(),
            observations: future.iter().map(|row| row.terms()).collect(),
            memory_coupons: inst.memory_coupons,
            final_payoff_type: inst.final_payoff_type,
            notional: inst.notional,
            initial_spot: s0,
            payment_df_ratios,
        })?
        .with_seasoned_state(history.min_spot, history.unpaid_memory, fixed_coupons)?;
        let model_cfg = &inst.instrument_pricing_overrides.model_config;
        let num_paths = model_cfg.mc_paths.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "Autocallable '{}' requires explicit model_config.mc_paths",
                inst.id
            ))
        })?;
        let scenario = model_cfg.mc_seed_scenario.as_deref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "Autocallable '{}' requires explicit model_config.mc_seed_scenario",
                inst.id
            ))
        })?;
        let grid_times = std::iter::once(0.0)
            .chain(observation_times.iter().copied())
            .collect();
        let time_grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(grid_times)?;
        let seed = finstack_quant_models::monte_carlo::seed::derive_seed(&inst.id, scenario);
        let mut merged_cfg = self.config.clone();
        merged_cfg.num_paths = num_paths;
        merged_cfg.seed = seed;
        if let Some(antithetic) = model_cfg.mc_antithetic {
            merged_cfg.antithetic = antithetic;
        }
        merged_cfg.validate()?;
        run_paired_mc_spot_greek(PairedMcSpotGreekParams {
            config: &merged_cfg,
            time_grid,
            process: &process,
            disc: &PiecewiseExactGbm::new(),
            payoff: &payoff,
            initial_spot,
            bump_fraction,
            unit,
            currency: inst.notional.currency(),
            discount_factor,
            position_sign: 1.0,
        })
        .map(Some)
    }
}

impl Default for AutocallableMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for AutocallableMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Autocallable, ModelKey::MonteCarloGBM)
    }

    #[tracing::instrument(
        name = "autocallable.mc.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let autocallable = expect_inst::<Autocallable>(instrument, InstrumentType::Autocallable)?;

        let (pv, estimate) = self
            .price_internal(autocallable, market, as_of)
            .map_err(|e| {
                PricingError::model_failure_with_context(
                    e.to_string(),
                    PricingErrorContext::from_instrument(autocallable)
                        .model(ModelKey::MonteCarloGBM),
                )
            })?;

        let mut result = ValuationResult::stamped(autocallable.id(), as_of, pv);
        if let Some(estimate) = estimate {
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics(&mut result, &estimate)?;
        }
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let autocallable = expect_inst::<Autocallable>(instrument, InstrumentType::Autocallable)?;
        let (pv, _) = self
            .price_internal(autocallable, market, as_of)
            .map_err(|e| {
                PricingError::model_failure_with_context(
                    e.to_string(),
                    PricingErrorContext::from_instrument(autocallable)
                        .model(ModelKey::MonteCarloGBM),
                )
            })?;
        Ok((pv.amount(), pv.currency()))
    }
}

/// Present value using Monte Carlo.
pub(crate) fn compute_pv(
    inst: &Autocallable,
    curves: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let pricer = AutocallableMcPricer::new();
    Ok(pricer.price_internal(inst, curves, as_of)?.0)
}

/// Raw present value and currency using Monte Carlo.
pub(crate) fn compute_pv_raw(
    inst: &Autocallable,
    curves: &MarketContext,
    as_of: Date,
) -> Result<(f64, finstack_quant_core::currency::Currency)> {
    let pv = compute_pv(inst, curves, as_of)?;
    Ok((pv.amount(), pv.currency()))
}
