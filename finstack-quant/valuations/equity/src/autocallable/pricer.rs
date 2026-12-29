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
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::PeriodCash;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Cash fixed by the observations on or before one date, per unit of notional.
struct ObservedHistory {
    /// Number of observation dates passed.
    observed: usize,
    /// Coupons earned, as `(payment date, amount)` in observation order.
    coupons: Vec<(Date, f64)>,
    /// Payment date of an early redemption at par. Observation stops there.
    called: Option<Date>,
    /// Lowest observed level.
    min_spot: f64,
    /// Coupons missed so far that a later observation can still pay.
    unpaid_memory: f64,
}

impl ObservedHistory {
    /// Redemption paid at expiry, once the last observation passed uncalled.
    fn redemption_ratio(&self, inst: &Autocallable, s0: Option<f64>) -> Result<Option<f64>> {
        let Some(&last) = inst
            .observation_dates
            .last()
            .filter(|_| self.called.is_none() && self.observed == inst.observation_dates.len())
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
            observed_level(inst, last, last)?,
            self.min_spot,
            s0,
            inst.final_barrier,
            inst.cap_level,
        )))
    }
}

fn observed_level(inst: &Autocallable, date: Date, through: Date) -> Result<f64> {
    fixing_on(&inst.past_fixings, date).ok_or_else(|| {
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
        .observation_dates
        .iter()
        .take_while(|&&date| date <= through)
        .count();
    let mut history = ObservedHistory {
        observed,
        coupons: Vec::new(),
        called: None,
        min_spot: f64::INFINITY,
        unpaid_memory: 0.0,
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
        let level = observed_level(inst, inst.observation_dates[idx], through)?;
        let payment_date = inst.payment_dates[idx];
        history.min_spot = history.min_spot.min(level);
        if level >= s0 * inst.coupon_barriers[idx] {
            let memory = if inst.memory_coupons {
                history.unpaid_memory
            } else {
                0.0
            };
            history
                .coupons
                .push((payment_date, inst.coupons[idx] + memory));
            history.unpaid_memory = 0.0;
        } else if inst.memory_coupons {
            history.unpaid_memory += inst.coupons[idx];
        }
        if level >= s0 * inst.autocall_barriers[idx] {
            history.called = Some(payment_date);
            break;
        }
    }
    Ok(history)
}

/// Coupons and redemption paid in `(start, end]`.
///
/// A market that knows the window's end uses the recorded levels. Otherwise
/// the observations still to come take the opening spot.
pub(crate) fn paid_cash(
    inst: &Autocallable,
    market: &MarketContext,
    (start, end): (Date, Date),
    base_currency: finstack_quant_core::currency::Currency,
) -> Result<PeriodCash> {
    let known = market
        .get_fixings_known_through()
        .is_some_and(|known| known >= end);
    let held = if known {
        None
    } else {
        inst.held_over(market, start, end)?
    };
    let inst = held.as_ref().unwrap_or(inst);
    let mut cash = PeriodCash::zero(base_currency);
    let mut pay = |date: Date, ratio: f64, is_income: bool| -> Result<()> {
        if date > start && date <= end {
            let paid =
                Money::from_model_value(ratio * inst.notional.amount(), inst.notional.currency())?;
            let paid = PeriodCash::paid_on(paid, is_income, market, date, base_currency)?;
            cash = cash.checked_add(paid)?;
        }
        Ok(())
    };
    let s0 = inst.initial_level;
    let history = observed_history(inst, s0, end)?;
    for &(date, coupon) in &history.coupons {
        pay(date, coupon, true)?;
    }
    if let Some(date) = history.called {
        pay(date, 1.0, false)?;
    } else if let Some(ratio) = history.redemption_ratio(inst, s0)? {
        pay(inst.expiry, ratio, false)?;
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
            config: PathDependentPricerConfig::default().with_antithetic(true),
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
        if as_of >= inst.expiry {
            return Ok((Money::from((0_i64, inst.notional.currency())), None));
        }
        let initial_spot =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                curves.get_price(&inst.spot_id)?,
                inst.notional.currency(),
            )?;

        let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;

        // Use explicit expiry as the contractual settlement/maturity date.
        //
        // Two-clock convention (INVARIANTS.md §4): model/vol time is measured on
        // the instrument's day count (the vol-surface calibration basis,
        // typically Act/365F for equity), while discounting uses exact
        // date-based factors on the curve's own basis.
        let final_date = inst.expiry;
        let model_day_count = inst.day_count;
        let discount_factor = disc_curve.df_between_dates(as_of, final_date)?;

        // Reference (strike-set) level S_0 for barrier and payoff ratios.
        // For a new trade this is the spot at as_of; seasoned trades must
        // carry the observed initial fixing.
        let s0 = inst.initial_level.unwrap_or(initial_spot);

        // Every observation date on or before as_of must have an observed
        // fixing: evaluating past dates against simulated spot would both
        // randomize already-known outcomes and future-value past cashflows
        // (df_ratio > 1).
        let history = observed_history(inst, inst.initial_level, as_of)?;
        let n_past = history.observed;
        let past_min_spot = history.min_spot;
        let prior_memory_coupons = history.unpaid_memory;
        let mut fixed_coupon_expiry_ratio = 0.0;
        let capture_cash =
            finstack_quant_models::capture::path_request().is_some_and(|req| req.cashflows);
        let mut pending_coupons = Vec::new();
        for &(payment_date, coupon) in &history.coupons {
            if payment_date > as_of {
                let payment_df = disc_curve.df_between_dates(as_of, payment_date)?;
                fixed_coupon_expiry_ratio += coupon * payment_df / discount_factor;
                if capture_cash {
                    pending_coupons.push((payment_date, coupon, payment_df));
                }
            }
        }
        if let Some(payment_date) = history.called {
            if payment_date <= as_of {
                return Ok((Money::from((0_i64, inst.notional.currency())), None));
            }
            let payment_df = disc_curve.df_between_dates(as_of, payment_date)?;
            let pv =
                inst.notional.amount() * (payment_df + fixed_coupon_expiry_ratio * discount_factor);
            return Ok((Money::from_model_value(pv, inst.notional.currency())?, None));
        }

        if let Some(redemption_ratio) = history.redemption_ratio(inst, inst.initial_level)? {
            let pv = (redemption_ratio + fixed_coupon_expiry_ratio)
                * inst.notional.amount()
                * discount_factor;
            return Ok((Money::from_model_value(pv, inst.notional.currency())?, None));
        }

        let future_dates = &inst.observation_dates[n_past..];
        let future_payment_dates = &inst.payment_dates[n_past..];
        let future_barriers = inst.autocall_barriers[n_past..].to_vec();
        let future_coupon_barriers = inst.coupon_barriers[n_past..].to_vec();
        let future_coupons = inst.coupons[n_past..].to_vec();

        let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            curves,
            inst.div_yield_id.as_ref(),
        )?;

        // Map remaining (future) observation dates to model times on the
        // instrument clock (matches the vol-surface calibration basis).
        let observation_times: Vec<f64> = future_dates
            .iter()
            .map(|&date| model_day_count.year_fraction(as_of, date, DayCountContext::default()))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;

        // The last fixing closes the stochastic path. A later payment
        // changes the discount factor only.
        let t = *observation_times.last().ok_or_else(|| {
            finstack_quant_core::Error::Validation("Autocallable needs a future observation".into())
        })?;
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
        let payment_df_ratios: Vec<f64> = future_payment_dates
            .iter()
            .map(|&payment_date| {
                let payment_df = disc_curve.df_between_dates(as_of, payment_date)?;
                if capture_cash {
                    future_payments.push((payment_date, payment_df));
                }
                Ok(payment_df / discount_factor)
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;

        let payoff = AutocallablePayoff::new(AutocallableParams {
            observation_dates: observation_times.clone(),
            autocall_barriers: future_barriers,
            coupon_barriers: future_coupon_barriers,
            coupons: future_coupons,
            memory_coupons: inst.memory_coupons,
            final_barrier: inst.final_barrier,
            final_payoff_type: inst.final_payoff_type,
            cap_level: inst.cap_level,
            notional: inst.notional.amount(),
            initial_spot: s0,
            payment_df_ratios,
        })?
        .with_seasoned_state(
            past_min_spot,
            prior_memory_coupons,
            fixed_coupon_expiry_ratio,
        );

        let payoff = if capture_cash {
            payoff.with_payment_schedule(future_payments, final_date, pending_coupons)?
        } else {
            payoff
        };

        let merged_cfg =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
            )?;

        let time_grid = merged_cfg.build_time_grid(t, &observation_times)?;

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
