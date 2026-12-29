//! Cliquet option Monte Carlo pricer.

use crate::cliquet_option::types::{CliquetOption, CliquetPayoffType};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::payoff::cliquet::CliquetCallParams;
use finstack_quant_models::monte_carlo::payoff::cliquet::CliquetCallPayoff;
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Cliquet option Monte Carlo pricer.
pub struct CliquetOptionMcPricer {
    config: PathDependentPricerConfig,
}

impl CliquetOptionMcPricer {
    /// Create a cliquet MC pricer with antithetic variance reduction.
    pub fn new() -> Self {
        Self {
            config: PathDependentPricerConfig::default().with_antithetic(true),
        }
    }

    /// Price a cliquet option using Monte Carlo.
    fn price_internal(
        &self,
        inst: &CliquetOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<(
        finstack_quant_core::money::Money,
        Option<finstack_quant_models::monte_carlo::results::MoneyEstimate>,
    )> {
        inst.validate()?;
        if as_of > inst.expiry {
            return Ok((Money::from((0_i64, inst.notional.currency())), None));
        }
        let initial_spot =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                curves.get_price(&inst.spot_id)?,
                inst.notional.currency(),
            )?;

        let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;

        // Deterministic evaluation of past reset periods (seasoned trade).
        //
        // Reset dates on or before as_of are fully observed: their period
        // returns are locked in and must come from recorded fixings, never
        // from simulated spot (the old `t > 0` filter silently repriced a
        // mid-life cliquet as a shorter new contract).
        let n_past = inst.reset_dates.iter().take_while(|&&d| d <= as_of).count();
        let has_strictly_past = inst.reset_dates.iter().take(n_past).any(|&d| d < as_of);
        if has_strictly_past && inst.initial_level.is_none() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CliquetOption '{}' has reset dates before as_of {} but no initial_level; \
                 the strike-set level is required to compute locked-in period returns",
                inst.id, as_of
            )));
        }

        // Walk the observed anchor chain: strike-set level, then each past
        // reset fixing. A reset date equal to as_of may fall back to the
        // current spot (today's level is observable). When no initial_level
        // is given (fresh trade), a reset at as_of is a strike-set event,
        // not a period observation (W-36).
        let mut anchor: Option<f64> = inst.initial_level;
        let mut locked_sum = 0.0;
        let mut locked_growth = 1.0;
        for &d in &inst.reset_dates[..n_past] {
            let level = match crate::past_fixings::fixing_on(&inst.past_fixings, d) {
                Some(v) => v,
                None if d == as_of => initial_spot,
                None => {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CliquetOption '{}': reset date {} is before as_of {} but has no \
                         entry in past_fixings; provide the observed fixing to price this \
                         seasoned trade",
                        inst.id, d, as_of
                    )));
                }
            };
            if let Some(prev) = anchor {
                let period_return = (level / prev - 1.0)
                    .max(inst.local_floor)
                    .min(inst.local_cap);
                locked_sum += period_return;
                locked_growth *= 1.0 + period_return;
            }
            anchor = Some(level);
        }
        // Anchor for the first simulated period: last observed reset level,
        // else the strike-set level, else (fresh trade) the current spot.
        let sim_anchor = anchor.or(inst.initial_level).unwrap_or(initial_spot);

        let future_resets = &inst.reset_dates[n_past..];

        // All periods observed: the payoff is fully determined; discount the
        // known cashflow from the contract expiry.
        if future_resets.is_empty() {
            let total_return = match inst.payoff_type {
                CliquetPayoffType::Additive => locked_sum,
                CliquetPayoffType::Multiplicative => locked_growth - 1.0,
            };
            let clamped = total_return
                .max(inst.global_floor)
                .min(inst.global_cap)
                .max(0.0);
            let df = if as_of == inst.expiry {
                1.0
            } else {
                disc_curve.df_between_dates(as_of, inst.expiry)?
            };
            return Ok((
                Money::from_model_value(
                    clamped * inst.notional.amount() * df,
                    inst.notional.currency(),
                )?,
                None,
            ));
        }

        let div_yield = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            curves,
            inst.div_yield_id.as_ref(),
        )?;

        // Bootstrap, simulation and payoff use the same ordered reset knots.
        // A future date mapped onto zero or an earlier knot fails admission.
        let check_points = future_resets
            .iter()
            .map(|&date| {
                let t = inst
                    .day_count
                    .year_fraction(as_of, date, DayCountContext::default())?;
                Ok((t, date))
            })
            .collect::<Result<Vec<_>>>()?;
        let reset_times: Vec<_> = check_points.iter().map(|&(t, _)| t).collect();

        let process = crate::piecewise_gbm::bootstrap_forward_gbm(
            disc_curve.as_ref(),
            crate::piecewise_gbm::GbmVolSource {
                curves,
                market_quotes: &inst.instrument_pricing_overrides.market_quotes,
                vol_surface_id: inst.vol_surface_id.as_str(),
            },
            as_of,
            initial_spot,
            div_yield,
            &check_points,
            &format!("CliquetOption {}", inst.id),
        )?;

        let merged_cfg =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
            )?;

        // PiecewiseExactGbm is exact across each constant-parameter checkpoint
        // interval and CliquetCallPayoff observes only at reset_times, so
        // stepping directly across `[0, check_points...]` reproduces the exact
        // joint reset distribution without unobserved daily sub-steps.
        let grid_times = std::iter::once(0.0)
            .chain(reset_times.iter().copied())
            .collect();
        let time_grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(grid_times)?;
        let dates =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                &time_grid,
                as_of,
                future_resets[future_resets.len() - 1],
                check_points,
            );

        // Build payoff (consumes reset_times via move). The first simulated
        // period anchors to the last observed level (`sim_anchor`), and the
        // locked-in past returns seed the global cap/floor aggregation.
        let payoff = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates: reset_times,
            local_cap: inst.local_cap,
            local_floor: inst.local_floor,
            global_cap: inst.global_cap,
            global_floor: inst.global_floor,
            notional: inst.notional.amount(),
            initial_spot: sim_anchor,
            payoff_type: inst.payoff_type,
        })?
        .with_prior_locked_returns(locked_sum, locked_growth)
        .with_observation_dates(dates);

        // The payoff is FIXED on the last reset date but PAID at the contract
        // expiry (settlement), so the terminal cashflow is discounted from
        // `expiry` — matching the fully-observed branch above. Validation
        // guarantees `last_reset <= expiry`, so this never shortens the
        // discount window.
        let discount_factor = disc_curve.df_between_dates(as_of, inst.expiry)?;

        let result = crate::piecewise_gbm::PiecewiseGbmMc {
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

impl Default for CliquetOptionMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for CliquetOptionMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::CliquetOption, ModelKey::MonteCarloGBM)
    }

    #[tracing::instrument(
        name = "cliquet_option.mc.price_dyn",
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
        let cliquet = expect_inst::<CliquetOption>(instrument, InstrumentType::CliquetOption)?;

        let (pv, estimate) = self.price_internal(cliquet, market, as_of).map_err(|e| {
            PricingError::model_failure_with_context(
                e.to_string(),
                PricingErrorContext::from_instrument(cliquet).model(ModelKey::MonteCarloGBM),
            )
        })?;

        let mut result = ValuationResult::stamped(cliquet.id(), as_of, pv);
        if let Some(estimate) = estimate {
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics(&mut result, &estimate)?;
        }
        Ok(result)
    }
}

/// Present value using Monte Carlo.
pub(crate) fn compute_pv(
    inst: &CliquetOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let pricer = CliquetOptionMcPricer::new();
    Ok(pricer.price_internal(inst, curves, as_of)?.0)
}
