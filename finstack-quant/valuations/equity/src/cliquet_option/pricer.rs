//! Cliquet option Monte Carlo pricer.

use crate::cliquet_option::types::CliquetOption;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::payoff::cliquet::CliquetCallParams;
use finstack_quant_models::monte_carlo::payoff::cliquet::CliquetCallPayoff;
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;
use finstack_quant_models::monte_carlo::traits::Payoff;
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
            config: PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), true)
            },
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
        if !finstack_quant_valuations_core::instruments::PaymentDisposition::payable(
            inst.payment_status,
            inst.expiry,
            as_of,
        )? {
            return Ok((Money::from((0_i64, inst.notional.currency())), None));
        }
        let n_past = inst.reset_dates.partition_point(|&d| d <= as_of);
        let future_resets = &inst.reset_dates[n_past..];
        let market_spot = || {
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                curves.get_price(&inst.spot_id)?,
                inst.notional.currency(),
            )
        };
        // Only the inception strike-set observation is outside the return
        // schedule. Once a contractual anchor exists, every period, including
        // today's period end, requires its own recorded fixing.
        if inst.strike_setting_date.is_some_and(|date| date > as_of) {
            return Err(finstack_quant_core::Error::Validation(
                "CliquetOption future strike setting requires a forward-start model".into(),
            ));
        }
        let anchor = match inst.initial_level {
            Some(level) => level,
            None if inst.strike_setting_date == Some(as_of) => market_spot()?,
            None => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CliquetOption '{}' requires initial_level after inception",
                    inst.id
                )));
            }
        };
        let history = inst.reset_dates[..n_past]
            .iter()
            .map(|&d| {
                crate::past_fixings::fixing_on(&inst.past_fixings, d)?.ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "CliquetOption '{}': missing reset {} in past_fixings",
                        inst.id, d
                    ))
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let check_points = future_resets
            .iter()
            .map(|&date| {
                let t = inst
                    .day_count
                    .year_fraction(as_of, date, DayCountContext::default())?;
                Ok((t, date))
            })
            .collect::<Result<Vec<_>>>()?;
        let payoff = CliquetCallPayoff::with_history(
            CliquetCallParams {
                reset_dates: check_points.iter().map(|&(t, _)| t).collect(),
                local_cap: inst.local_cap,
                local_floor: inst.local_floor,
                global_cap: inst.global_cap,
                global_floor: inst.global_floor,
                notional: inst.notional,
                initial_spot: anchor,
                payoff_type: inst.payoff_type,
            },
            &history,
        )?;
        if future_resets.is_empty() {
            let coupon = payoff.value(inst.notional.currency())?;
            if as_of == inst.expiry {
                return Ok((coupon, None));
            }
            let df = curves
                .get_discount(inst.discount_curve_id.as_str())?
                .df_between_dates(as_of, inst.expiry)?;
            return Ok((coupon.checked_mul_f64(df)?, None));
        }

        let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;
        let initial_spot = market_spot()?;
        let div_yield = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            curves,
            inst.div_yield_id.as_ref(),
        )?;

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

        let model_cfg = &inst.instrument_pricing_overrides.model_config;
        let num_paths = model_cfg.mc_paths.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CliquetOption '{}' requires explicit model_config.mc_paths",
                inst.id
            ))
        })?;
        let scenario = model_cfg.mc_seed_scenario.as_deref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CliquetOption '{}' requires explicit model_config.mc_seed_scenario",
                inst.id
            ))
        })?;
        let seed = finstack_quant_models::monte_carlo::seed::derive_seed(&inst.id, scenario);
        let mut merged_cfg = self.config.clone();
        merged_cfg.num_paths = num_paths;
        merged_cfg.seed = seed;
        if let Some(antithetic) = model_cfg.mc_antithetic {
            merged_cfg.antithetic = antithetic;
        }
        merged_cfg.validate()?;

        // PiecewiseExactGbm is exact across each constant-parameter checkpoint
        // interval and CliquetCallPayoff observes only at reset_times, so
        // stepping directly across `[0, check_points...]` reproduces the exact
        // joint reset distribution without unobserved daily sub-steps.
        let grid_times = std::iter::once(0.0)
            .chain(payoff.event_times().iter().copied())
            .collect();
        let time_grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(grid_times)?;
        const MAX_TRAJECTORY_STEPS: usize = 50_000_000;
        let trajectory_steps = num_paths
            .checked_mul(time_grid.get_num_steps())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "CliquetOption MC trajectory-step budget overflow".into(),
                )
            })?;
        if trajectory_steps > MAX_TRAJECTORY_STEPS {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CliquetOption '{}' MC trajectory steps ({trajectory_steps}) exceed maximum budget {MAX_TRAJECTORY_STEPS}",
                inst.id
            )));
        }
        let dates =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                &time_grid,
                as_of,
                future_resets[future_resets.len() - 1],
                check_points,
            );

        let payoff = payoff.with_observation_dates(dates);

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

    pub(crate) fn paired_spot_greek(
        &self,
        inst: &CliquetOption,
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
        if !finstack_quant_valuations_core::instruments::PaymentDisposition::payable(
            inst.payment_status,
            inst.expiry,
            as_of,
        )? {
            return Ok(None);
        }
        let n_past = inst.reset_dates.partition_point(|&d| d <= as_of);
        let future_resets = &inst.reset_dates[n_past..];
        if future_resets.is_empty() {
            return Ok(None);
        }
        let market_spot = || {
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                curves.get_price(&inst.spot_id)?,
                inst.notional.currency(),
            )
        };
        if inst.strike_setting_date.is_some_and(|date| date > as_of) {
            return Err(finstack_quant_core::Error::Validation(
                "CliquetOption future strike setting requires a forward-start model".into(),
            ));
        }
        let anchor = match inst.initial_level {
            Some(level) => level,
            None if inst.strike_setting_date == Some(as_of) => market_spot()?,
            None => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CliquetOption '{}' requires initial_level after inception",
                    inst.id
                )));
            }
        };
        let history = inst.reset_dates[..n_past]
            .iter()
            .map(|&d| {
                crate::past_fixings::fixing_on(&inst.past_fixings, d)?.ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "CliquetOption '{}': missing reset {} in past_fixings",
                        inst.id, d
                    ))
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let check_points = future_resets
            .iter()
            .map(|&date| {
                let t = inst
                    .day_count
                    .year_fraction(as_of, date, DayCountContext::default())?;
                Ok((t, date))
            })
            .collect::<Result<Vec<_>>>()?;
        let payoff = CliquetCallPayoff::with_history(
            CliquetCallParams {
                reset_dates: check_points.iter().map(|&(t, _)| t).collect(),
                local_cap: inst.local_cap,
                local_floor: inst.local_floor,
                global_cap: inst.global_cap,
                global_floor: inst.global_floor,
                notional: inst.notional,
                initial_spot: anchor,
                payoff_type: inst.payoff_type,
            },
            &history,
        )?;
        let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;
        let initial_spot = market_spot()?;
        let div_yield = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            curves,
            inst.div_yield_id.as_ref(),
        )?;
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
        let model_cfg = &inst.instrument_pricing_overrides.model_config;
        let num_paths = model_cfg.mc_paths.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CliquetOption '{}' requires explicit model_config.mc_paths",
                inst.id
            ))
        })?;
        let scenario = model_cfg.mc_seed_scenario.as_deref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CliquetOption '{}' requires explicit model_config.mc_seed_scenario",
                inst.id
            ))
        })?;
        let seed = finstack_quant_models::monte_carlo::seed::derive_seed(&inst.id, scenario);
        let mut merged_cfg = self.config.clone();
        merged_cfg.num_paths = num_paths;
        merged_cfg.seed = seed;
        if let Some(antithetic) = model_cfg.mc_antithetic {
            merged_cfg.antithetic = antithetic;
        }
        merged_cfg.validate()?;
        let grid_times = std::iter::once(0.0)
            .chain(payoff.event_times().iter().copied())
            .collect();
        let time_grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(grid_times)?;
        let discount_factor = disc_curve.df_between_dates(as_of, inst.expiry)?;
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

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let cliquet = expect_inst::<CliquetOption>(instrument, InstrumentType::CliquetOption)?;
        let (pv, _) = self.price_internal(cliquet, market, as_of).map_err(|e| {
            PricingError::model_failure_with_context(
                e.to_string(),
                PricingErrorContext::from_instrument(cliquet).model(ModelKey::MonteCarloGBM),
            )
        })?;
        Ok((pv.amount(), pv.currency()))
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

/// Raw present value and currency using Monte Carlo.
pub(crate) fn compute_pv_raw(
    inst: &CliquetOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<(f64, finstack_quant_core::currency::Currency)> {
    let pv = compute_pv(inst, curves, as_of)?;
    Ok((pv.amount(), pv.currency()))
}
