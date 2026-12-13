//! Lookback option pricers (Monte Carlo and analytical).

// Common imports for all pricers
use crate::exotics::lookback_option::types::{LookbackOption, LookbackType};
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

// MC-specific imports
use finstack_quant_models::monte_carlo::payoff::barrier::BarrierMonitoring;
use finstack_quant_models::monte_carlo::payoff::lookback::{FloatingStrikeLookback, Lookback};
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};

/// Lookback option Monte Carlo pricer.
pub struct LookbackOptionMcPricer {
    config: PathDependentPricerConfig,
}

impl LookbackOptionMcPricer {
    /// Create a new lookback option MC pricer with default config.
    pub fn new() -> Self {
        Self {
            config: PathDependentPricerConfig::default(),
        }
    }

    /// Price a lookback option using Monte Carlo.
    pub(crate) fn price_internal(
        &self,
        inst: &LookbackOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        require_observed_extremum(inst, as_of)?;
        if as_of >= inst.expiry {
            let payoff =
                expired_lookback_payoff(inst, terminal_lookback_spot(inst, curves, as_of)?)?;
            return finstack_quant_core::money::Money::from_model_value(
                payoff * inst.quantity,
                inst.currency,
            );
        }

        let t = inst
            .day_count
            .year_fraction(as_of, inst.expiry, DayCountContext::default())?;
        if t <= 0.0 {
            let payoff =
                expired_lookback_payoff(inst, terminal_lookback_spot(inst, curves, as_of)?)?;
            return finstack_quant_core::money::Money::from_model_value(
                payoff * inst.quantity,
                inst.currency,
            );
        }

        let LookbackInputs {
            spot,
            r,
            q,
            sigma,
            df: discount_factor,
            ..
        } = collect_lookback_inputs(inst, curves, as_of)?;
        let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;

        let gbm_params = GbmParams::new(r, q, sigma)?;
        let process = GbmProcess::new(gbm_params);

        let config =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
            )?;

        // Continuous monitoring samples bridge extrema between grid points.
        // Discrete monitoring puts each remaining contractual observation date
        // on the grid and observes the extremum only there.
        let (time_grid, monitoring) = match &inst.monitoring {
            finstack_quant_valuations_core::instruments::Monitoring::Continuous => {
                let num_steps =
                    ((t * config.steps_per_year).round() as usize).max(config.min_steps);
                (
                    finstack_quant_core::math::time_grid::TimeGrid::uniform(t, num_steps)?,
                    BarrierMonitoring::Continuous { start_step: 0 },
                )
            }
            discrete @ finstack_quant_valuations_core::instruments::Monitoring::Discrete {
                ..
            } => discrete.time_grid(as_of, inst.day_count, None, t, &config)?,
        };
        let num_steps = time_grid.num_steps();
        let dates =
            inst.monitoring
                .capture_dates(&time_grid, as_of, inst.expiry, None, &monitoring);

        // Time-varying drift: project each MC step with the curve-implied
        // forward drift, so the running extremum is sampled from unbiased
        // per-step spots on a non-flat rate curve. On a flat curve this is
        // bit-equivalent to the constant `(r - q)` drift.
        let process = process.with_drift_schedule(std::sync::Arc::new(
            crate::exotics::bs_gbm::build_gbm_drift_schedule(
                disc_curve.as_ref(),
                as_of,
                r,
                q,
                t,
                num_steps,
            )?,
        ));

        // `maturity_step` must equal `num_steps`: the engine fires `on_event` with
        // `state.step = num_steps` on the last iteration (after the final diffusion step),
        // so both the terminal-spot capture and the running-extremum update must include
        // that final step.  Using `num_steps - 1` would read the spot one step before
        // maturity (at time T·(N-1)/N) and exclude the last spot from the tracked extremum.
        let maturity_step = num_steps;

        let currency = inst.currency;

        let pricer = PathDependentPricer::new(config).with_settlement_date(inst.expiry);
        // Seed the tracked extremum with the observed one if seasoned.
        let initial_extremum = if tracks_max(inst) {
            inst.observed_max.unwrap_or(f64::NEG_INFINITY)
        } else {
            inst.observed_min.unwrap_or(f64::INFINITY)
        };
        let result = match inst.lookback_type {
            LookbackType::FloatingStrike => {
                // Call pays S_T - S_min, put pays S_max - S_T.
                let payoff = FloatingStrikeLookback::with_initial_extremum(
                    inst.option_type,
                    inst.quantity,
                    maturity_step,
                    initial_extremum,
                )
                .with_monitoring(monitoring)
                .with_observation_dates(dates);
                let payoff = if matches!(
                    inst.monitoring,
                    finstack_quant_valuations_core::instruments::Monitoring::Continuous
                ) {
                    payoff.with_continuous_monitoring(sigma)?
                } else {
                    payoff
                };
                pricer.price(
                    &process,
                    spot,
                    time_grid,
                    &payoff,
                    currency,
                    discount_factor,
                )?
            }
            LookbackType::FixedStrike => {
                // Call pays max(S_max - K, 0), put pays max(K - S_min, 0).
                let strike = inst.strike.as_ref().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "FixedStrike lookback requires a strike".into(),
                    )
                })?;
                let payoff = Lookback::with_initial_extremum(
                    inst.option_type,
                    *strike,
                    inst.quantity,
                    maturity_step,
                    initial_extremum,
                )
                .with_monitoring(monitoring)
                .with_observation_dates(dates);
                let payoff = if matches!(
                    inst.monitoring,
                    finstack_quant_valuations_core::instruments::Monitoring::Continuous
                ) {
                    payoff.with_continuous_monitoring(sigma)?
                } else {
                    payoff
                };
                pricer.price(
                    &process,
                    spot,
                    time_grid,
                    &payoff,
                    currency,
                    discount_factor,
                )?
            }
        };

        Ok(result.estimate.mean)
    }
}

impl Default for LookbackOptionMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for LookbackOptionMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::LookbackOption, ModelKey::MonteCarloGBM)
    }

    #[tracing::instrument(
        name = "lookback_option.mc.price_dyn",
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
        let lookback = expect_inst::<LookbackOption>(instrument, InstrumentType::LookbackOption)?;

        let pv = self.price_internal(lookback, market, as_of)?;

        Ok(ValuationResult::stamped(lookback.id(), as_of, pv))
    }
}

use finstack_quant_models::closed_form::{
    fixed_strike_lookback_call, fixed_strike_lookback_put, floating_strike_lookback_call,
    floating_strike_lookback_put,
};

/// Whether the payoff depends on the running maximum (fixed-strike call,
/// floating-strike put) rather than the running minimum.
pub(super) fn tracks_max(inst: &LookbackOption) -> bool {
    use finstack_quant_models::types::OptionType;
    matches!(
        (inst.lookback_type, inst.option_type),
        (LookbackType::FixedStrike, OptionType::Call)
            | (LookbackType::FloatingStrike, OptionType::Put)
    )
}

fn require_observed_extremum(
    inst: &LookbackOption,
    as_of: Date,
) -> finstack_quant_core::Result<()> {
    use finstack_quant_valuations_core::instruments::Monitoring;
    let has_history = match &inst.monitoring {
        Monitoring::Continuous => as_of >= inst.expiry,
        Monitoring::Discrete { observation_dates } => {
            observation_dates.iter().any(|date| *date < as_of)
        }
    };
    let needs_max = tracks_max(inst);
    if has_history
        && if needs_max {
            inst.observed_max.is_none()
        } else {
            inst.observed_min.is_none()
        }
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "LookbackOption '{}' requires {} when settled or for elapsed monitoring dates",
            inst.id,
            if needs_max {
                "observed_max"
            } else {
                "observed_min"
            }
        )));
    }
    Ok(())
}

/// Underlying positive spot from `spot_id`; a price-typed scalar must be quoted
/// in the option currency (a lookback has no quanto leg), else `CurrencyMismatch`.
fn lookback_spot(
    inst: &LookbackOption,
    curves: &MarketContext,
) -> finstack_quant_core::Result<f64> {
    crate::exotics::bs_gbm::resolve_positive_spot(
        curves,
        &inst.spot_id,
        inst.currency,
        "LookbackOption",
    )
}

fn terminal_lookback_spot(
    inst: &LookbackOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    if let Some(fixing) = inst.expiry_fixing {
        return Ok(fixing);
    }
    if as_of == inst.expiry {
        return lookback_spot(inst, curves);
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "LookbackOption '{}' requires expiry_fixing when valued after expiry {}",
        inst.id, inst.expiry
    )))
}

fn expired_lookback_payoff(inst: &LookbackOption, spot: f64) -> finstack_quant_core::Result<f64> {
    let observes_expiry = match &inst.monitoring {
        finstack_quant_valuations_core::instruments::Monitoring::Continuous => true,
        finstack_quant_valuations_core::instruments::Monitoring::Discrete { observation_dates } => {
            observation_dates.contains(&inst.expiry)
        }
    };
    let require_max = || {
        inst.observed_max.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "LookbackOption '{}' requires observed_max for settled payoff",
                inst.id
            ))
        })
    };
    let require_min = || {
        inst.observed_min.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "LookbackOption '{}' requires observed_min for settled payoff",
                inst.id
            ))
        })
    };
    let payoff = match inst.lookback_type {
        LookbackType::FixedStrike => {
            let strike = inst.strike.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "FixedStrike lookback requires a strike".to_string(),
                )
            })?;
            match inst.option_type {
                finstack_quant_models::types::OptionType::Call => {
                    let observed_max = require_max()?;
                    let maximum = if observes_expiry {
                        observed_max.max(spot)
                    } else {
                        observed_max
                    };
                    (maximum - strike).max(0.0)
                }
                finstack_quant_models::types::OptionType::Put => {
                    let observed_min = require_min()?;
                    let minimum = if observes_expiry {
                        observed_min.min(spot)
                    } else {
                        observed_min
                    };
                    (strike - minimum).max(0.0)
                }
            }
        }
        LookbackType::FloatingStrike => match inst.option_type {
            finstack_quant_models::types::OptionType::Call => {
                let observed_min = require_min()?;
                let minimum = if observes_expiry {
                    observed_min.min(spot)
                } else {
                    observed_min
                };
                (spot - minimum).max(0.0)
            }
            finstack_quant_models::types::OptionType::Put => {
                let observed_max = require_max()?;
                let maximum = if observes_expiry {
                    observed_max.max(spot)
                } else {
                    observed_max
                };
                (maximum - spot).max(0.0)
            }
        },
    };
    Ok(payoff)
}

/// Market inputs shared by the Monte Carlo and analytical lookback pricers.
struct LookbackInputs {
    spot: f64,
    /// Zero rate consistent with the dated discount factor `df`.
    r: f64,
    q: f64,
    /// Volatility at the strike (spot for floating-strike lookbacks).
    sigma: f64,
    /// Instrument-day-count time to expiry.
    t: f64,
    /// Dated discount factor to expiry.
    df: f64,
}

/// Collect the lookback pricing inputs in a fixed read order: discount curve,
/// spot, dividend yield, volatility.
fn collect_lookback_inputs(
    inst: &LookbackOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<LookbackInputs> {
    let bs = crate::exotics::bs_gbm::collect_bs_inputs(
        curves,
        as_of,
        crate::exotics::bs_gbm::BsMarketInputSpec {
            context_label: "LookbackOption",
            day_count: inst.day_count,
            expiry: inst.expiry,
            discount_curve_id: &inst.discount_curve_id,
            spot_id: &inst.spot_id,
            vol_surface_id: &inst.vol_surface_id,
            div_yield_id: inst.div_yield_id.as_ref(),
            currency: inst.currency,
            market_quotes: &inst.instrument_pricing_overrides.market_quotes,
            vol_strike: inst.strike,
        },
    )?;
    let r = finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df(
        bs.df,
        bs.t,
        "LookbackOption discount curve",
    )?;
    Ok(LookbackInputs {
        spot: bs.spot,
        r,
        q: bs.q,
        sigma: bs.sigma,
        t: bs.t,
        df: bs.df,
    })
}

/// Lookback option analytical pricer (continuous monitoring).
pub(crate) struct LookbackOptionAnalyticalPricer;

impl Pricer for LookbackOptionAnalyticalPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(
            InstrumentType::LookbackOption,
            ModelKey::LookbackBSContinuous,
        )
    }

    #[tracing::instrument(
        name = "lookback_option.analytical.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let lookback = expect_inst::<LookbackOption>(instrument, InstrumentType::LookbackOption)?;

        if matches!(
            lookback.monitoring,
            finstack_quant_valuations_core::instruments::Monitoring::Discrete { .. }
        ) {
            return Err(PricingError::model_failure_with_context(
                "Analytical lookback pricing requires continuous monitoring; use Monte Carlo for discrete observation dates".to_string(),
                PricingErrorContext::from_instrument(lookback),
            ));
        }
        require_observed_extremum(lookback, as_of)?;

        if as_of >= lookback.expiry {
            let spot = terminal_lookback_spot(lookback, market, as_of)?;
            let payoff = expired_lookback_payoff(lookback, spot)?;
            return Ok(ValuationResult::stamped(
                lookback.id(),
                as_of,
                Money::from_model_value(payoff * lookback.quantity, lookback.currency).map_err(|error| {
                    finstack_quant_valuations_core::pricer::PricingError::from_core(
                        error,
                        finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(lookback),
                    )
                })?,
            ));
        }

        let LookbackInputs {
            spot,
            r,
            q,
            sigma,
            t,
            ..
        } = collect_lookback_inputs(lookback, market, as_of)?;

        if t <= 0.0 {
            let payoff = expired_lookback_payoff(lookback, spot)?;
            return Ok(ValuationResult::stamped(
                lookback.id(),
                as_of,
                Money::from_model_value(payoff * lookback.quantity, lookback.currency).map_err(|error| {
                    finstack_quant_valuations_core::pricer::PricingError::from_core(
                        error,
                        finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(lookback),
                    )
                })?,
            ));
        }

        // Running extremum to date, including the current spot.
        let spot_extremum = if tracks_max(lookback) {
            lookback.observed_max.unwrap_or(spot).max(spot)
        } else {
            lookback.observed_min.unwrap_or(spot).min(spot)
        };

        let price = match lookback.lookback_type {
            LookbackType::FixedStrike => {
                let strike = lookback.strike.as_ref().ok_or_else(|| {
                    PricingError::model_failure_with_context(
                        "FixedStrike lookback requires a strike",
                        PricingErrorContext::default(),
                    )
                })?;
                match lookback.option_type {
                    finstack_quant_models::types::OptionType::Call => {
                        fixed_strike_lookback_call(spot, *strike, t, r, q, sigma, spot_extremum)
                    }
                    finstack_quant_models::types::OptionType::Put => {
                        fixed_strike_lookback_put(spot, *strike, t, r, q, sigma, spot_extremum)
                    }
                }
            }
            LookbackType::FloatingStrike => match lookback.option_type {
                finstack_quant_models::types::OptionType::Call => {
                    floating_strike_lookback_call(spot, t, r, q, sigma, spot_extremum)
                }
                finstack_quant_models::types::OptionType::Put => {
                    floating_strike_lookback_put(spot, t, r, q, sigma, spot_extremum)
                }
            },
        };

        let currency = lookback.currency;
        // Closed-form leaves signal out-of-domain input with a NaN sentinel;
        // convert to an error before `Money::new` panics on non-finite.
        let price = finstack_quant_models::closed_form::checked_closed_form_value(
            price,
            "lookback closed-form price",
        )?;
        let pv = Money::from_model_value(price * lookback.quantity, currency).map_err(|error| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(
                error,
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    lookback,
                ),
            )
        })?;
        Ok(ValuationResult::stamped(lookback.id(), as_of, pv))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn seasoned_discrete_monitoring_requires_payoff_extremum() {
        use finstack_quant_models::types::OptionType;
        use finstack_quant_valuations_core::instruments::Monitoring;
        use time::macros::date;
        let mut option = super::LookbackOption::example().expect("example");
        option.monitoring = Monitoring::Discrete {
            observation_dates: vec![date!(2024 - 06 - 01)],
        };
        for kind in [
            super::LookbackType::FixedStrike,
            super::LookbackType::FloatingStrike,
        ] {
            for side in [OptionType::Call, OptionType::Put] {
                option.lookback_type = kind;
                option.option_type = side;
                option.observed_min = None;
                option.observed_max = None;
                assert!(super::require_observed_extremum(&option, date!(2024 - 05 - 31)).is_ok());
                assert!(super::require_observed_extremum(&option, date!(2024 - 06 - 02)).is_err());
                assert!(super::require_observed_extremum(&option, option.expiry).is_err());
                option.observed_min = Some(90.0);
                option.observed_max = Some(110.0);
                assert!(super::require_observed_extremum(&option, date!(2024 - 06 - 02)).is_ok());
            }
        }
    }

    use super::*;
    use crate::exotics::lookback_option::{LookbackOption, LookbackType};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
    use finstack_quant_models::closed_form::{
        fixed_strike_lookback_call, fixed_strike_lookback_put, floating_strike_lookback_call,
        floating_strike_lookback_put,
    };
    use finstack_quant_models::types::OptionType;
    use time::Month;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
            .expect("valid date")
    }

    fn market(as_of: Date, spot: f64, vol: f64, rate: f64, div_yield: f64) -> MarketContext {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (10.0, (-rate * 10.0).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let surface = VolSurface::builder("SPX-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 100.0, 120.0, 150.0])
            .row(&[vol, vol, vol, vol])
            .row(&[vol, vol, vol, vol])
            .row(&[vol, vol, vol, vol])
            .row(&[vol, vol, vol, vol])
            .build()
            .expect("vol surface");

        MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price(
                "SPX-SPOT",
                MarketScalar::price(Money::new(spot, Currency::USD).expect("valid money fixture")),
            )
            .insert_price(
                "SPX-DIV",
                MarketScalar::unitless(div_yield).expect("valid scalar"),
            )
    }

    fn fixed_strike_call(expiry: Date, strike: f64, observed_max: Option<f64>) -> LookbackOption {
        LookbackOption::builder()
            .id(InstrumentId::new("LOOKBACK-FIXED-CALL"))
            .underlying_ticker("SPX".to_string())
            .strike_opt(Some(strike))
            .option_type(OptionType::Call)
            .lookback_type(LookbackType::FixedStrike)
            .expiry(expiry)
            .quantity(1.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .observed_max_opt(observed_max)
            .attributes(Attributes::new())
            .build()
            .expect("lookback option")
    }

    fn fixed_strike_put(expiry: Date, strike: f64, observed_min: Option<f64>) -> LookbackOption {
        LookbackOption::builder()
            .id(InstrumentId::new("LOOKBACK-FIXED-PUT"))
            .underlying_ticker("SPX".to_string())
            .strike_opt(Some(strike))
            .option_type(OptionType::Put)
            .lookback_type(LookbackType::FixedStrike)
            .expiry(expiry)
            .quantity(1.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .observed_min_opt(observed_min)
            .attributes(Attributes::new())
            .build()
            .expect("lookback option")
    }

    fn floating_strike_call(expiry: Date, observed_min: Option<f64>) -> LookbackOption {
        LookbackOption::builder()
            .id(InstrumentId::new("LOOKBACK-FLOAT-CALL"))
            .underlying_ticker("SPX".to_string())
            .strike_opt(None)
            .option_type(OptionType::Call)
            .lookback_type(LookbackType::FloatingStrike)
            .expiry(expiry)
            .quantity(1.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .observed_min_opt(observed_min)
            .attributes(Attributes::new())
            .build()
            .expect("lookback option")
    }

    fn floating_strike_put(expiry: Date, observed_max: Option<f64>) -> LookbackOption {
        LookbackOption::builder()
            .id(InstrumentId::new("LOOKBACK-FLOAT-PUT"))
            .underlying_ticker("SPX".to_string())
            .strike_opt(None)
            .option_type(OptionType::Put)
            .lookback_type(LookbackType::FloatingStrike)
            .expiry(expiry)
            .quantity(1.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .observed_max_opt(observed_max)
            .attributes(Attributes::new())
            .build()
            .expect("lookback option")
    }

    #[test]
    fn analytical_pricer_matches_fixed_strike_lookback_call_benchmark() {
        let as_of = date(2025, 1, 1);
        let expiry = date(2026, 1, 1);
        let spot = 100.0;
        let strike = 100.0;
        let observed_max = 120.0;
        let rate = 0.05;
        let div_yield = 0.0;
        let vol = 0.20;

        let option = fixed_strike_call(expiry, strike, Some(observed_max));
        let market = market(as_of, spot, vol, rate, div_yield);
        let pv = option.value(&market, as_of).expect("lookback pv").amount();

        let t = option
            .day_count
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("year fraction");
        let expected = fixed_strike_lookback_call(
            spot,
            strike,
            t,
            rate,
            div_yield,
            vol,
            observed_max.max(spot),
        );

        assert!((pv - expected).abs() < 1e-12);
    }

    #[test]
    fn analytical_pricer_matches_floating_strike_lookback_put_benchmark() {
        let as_of = date(2025, 1, 1);
        let expiry = date(2026, 1, 1);
        let spot = 100.0;
        let observed_max = 130.0;
        let rate = 0.03;
        let div_yield = 0.01;
        let vol = 0.25;

        let option = floating_strike_put(expiry, Some(observed_max));
        let market = market(as_of, spot, vol, rate, div_yield);
        let pv = option.value(&market, as_of).expect("lookback pv").amount();

        let t = option
            .day_count
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("year fraction");
        let expected =
            floating_strike_lookback_put(spot, t, rate, div_yield, vol, observed_max.max(spot));

        assert!((pv - expected).abs() < 1e-12);
    }

    #[test]
    fn analytical_pricer_matches_fixed_strike_lookback_put_benchmark() {
        let as_of = date(2025, 1, 1);
        let expiry = date(2026, 1, 1);
        let spot = 100.0;
        let strike = 100.0;
        let observed_min = 82.0;
        let rate = 0.03;
        let div_yield = 0.01;
        let vol = 0.25;

        let option = fixed_strike_put(expiry, strike, Some(observed_min));
        let market = market(as_of, spot, vol, rate, div_yield);
        let pv = option.value(&market, as_of).expect("lookback pv").amount();

        let t = option
            .day_count
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("year fraction");
        let expected = fixed_strike_lookback_put(
            spot,
            strike,
            t,
            rate,
            div_yield,
            vol,
            observed_min.min(spot),
        );

        assert!((pv - expected).abs() < 1e-12);
    }

    #[test]
    fn analytical_pricer_matches_floating_strike_lookback_call_benchmark() {
        let as_of = date(2025, 1, 1);
        let expiry = date(2026, 1, 1);
        let spot = 100.0;
        let observed_min = 85.0;
        let rate = 0.04;
        let div_yield = 0.0;
        let vol = 0.18;

        let option = floating_strike_call(expiry, Some(observed_min));
        let market = market(as_of, spot, vol, rate, div_yield);
        let pv = option.value(&market, as_of).expect("lookback pv").amount();

        let t = option
            .day_count
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("year fraction");
        let expected =
            floating_strike_lookback_call(spot, t, rate, div_yield, vol, observed_min.min(spot));

        assert!((pv - expected).abs() < 1e-12);
    }

    #[test]
    fn expired_lookback_payoff_covers_remaining_option_shapes() {
        let expiry = date(2025, 1, 1);

        let fixed_put = fixed_strike_put(expiry, 100.0, Some(82.0));
        let floating_call = floating_strike_call(expiry, Some(84.0));
        let floating_put = floating_strike_put(expiry, Some(130.0));

        let fixed_put_payoff = expired_lookback_payoff(&fixed_put, 95.0).expect("fixed put payoff");
        let floating_call_payoff =
            expired_lookback_payoff(&floating_call, 96.0).expect("floating call payoff");
        let floating_put_payoff =
            expired_lookback_payoff(&floating_put, 96.0).expect("floating put payoff");

        assert!((fixed_put_payoff - 18.0).abs() < 1e-12);
        assert!((floating_call_payoff - 12.0).abs() < 1e-12);
        assert!((floating_put_payoff - 34.0).abs() < 1e-12);
    }

    #[test]
    fn expired_lookback_payoff_requires_strike_for_fixed_strike_options() {
        let mut option = fixed_strike_put(date(2025, 1, 1), 100.0, Some(90.0));
        option.strike = None;

        let err = expired_lookback_payoff(&option, 100.0).expect_err("missing strike should error");
        assert!(err.to_string().contains("requires a strike"));
    }

    /// Verify that the lookback MC pricer includes the terminal step in the running extremum.
    ///
    /// A fixed-strike lookback call tracks S_max over the whole path; with a 2-step grid
    /// (`steps_per_year=2`, `min_steps=2`, T=1yr) the engine fires `on_event` at steps
    /// {0, 1, 2}.  The payoff struct gates on `step <= maturity_step`:
    ///
    /// - **Pre-fix** (`maturity_step = num_steps - 1 = 1`): extremum tracked only at steps
    ///   {0, 1}; terminal spot S_T (step 2) is excluded from the running maximum.
    ///   Measured pre-fix MC price (200k paths, seed 20240101): ≈ 6.72.
    /// - **Post-fix** (`maturity_step = num_steps = 2`): all three steps {0, 1, 2} included.
    ///   Measured post-fix MC price (200k paths, seed 20240101): ≈ 12.21.
    ///
    /// Gap ≈ 5.5 price units; 5-σ MC noise ≈ 12/sqrt(200_000) * 5 ≈ 0.13.
    /// The sentinel floor at 9.0 (midpoint) is 24 σ above the pre-fix result
    /// and 12 σ below the post-fix result — a clean, noise-immune pass/fail boundary.
    ///
    /// Note: the 2-step MC (discrete monitoring at 3 points) is naturally below the
    /// analytical continuous-monitoring price (≈ 17.24); both the floor and ceiling
    /// are calibrated to the discrete-monitoring regime, not the continuous formula.
    /// `model_config.mc_antithetic` must reach the lookback Monte Carlo
    /// engine through the shared `merged_path_config`; toggling it changes the
    /// simulated streams and therefore the PV.
    #[test]
    fn lookback_honours_mc_antithetic() {
        let as_of = date(2025, 1, 1);
        let expiry = date(2026, 1, 1);
        let market = market(as_of, 100.0, 0.20, 0.05, 0.0);
        let mut option = fixed_strike_call(expiry, 100.0, None);
        option.instrument_pricing_overrides.model_config.mc_paths = Some(2_000);

        let pv_with = |antithetic: bool| {
            let mut inst = option.clone();
            inst.instrument_pricing_overrides.model_config.mc_antithetic = Some(antithetic);
            LookbackOptionMcPricer::new()
                .price_internal(&inst, &market, as_of)
                .expect("mc price")
                .amount()
        };

        assert_ne!(
            pv_with(false).to_bits(),
            pv_with(true).to_bits(),
            "mc_antithetic must change the simulated streams"
        );
    }

    #[test]
    fn lookback_mc_includes_terminal_step_in_extremum() {
        use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;

        let as_of = date(2024, 1, 1);
        let expiry = date(2025, 1, 1); // 1-year
        let spot = 100.0_f64;
        let strike = 100.0_f64;
        let vol = 0.20_f64;
        let rate = 0.05_f64;
        let q = 0.0_f64;

        // Analytical continuous-monitoring reference for context only (Goldman-Sosin-Gatto).
        // The 2-step MC price is below this because discrete monitoring observes fewer highs.
        let t_analytical = DayCount::Act365F
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("year fraction");
        let analytical_ref =
            fixed_strike_lookback_call(spot, strike, t_analytical, rate, q, vol, spot);

        // 2-step grid: num_steps = max(round(t * 2.0), 2) = 2.
        // Pre-fix (maturity_step=1): S_T at step 2 excluded from max. MC price ≈ 6.72.
        // Post-fix (maturity_step=2): S_T included. MC price ≈ 12.21.
        let mc_pricer = LookbackOptionMcPricer {
            config: PathDependentPricerConfig {
                num_paths: 200_000,
                seed: 20240101,
                steps_per_year: 2.0, // forces num_steps = 2
                min_steps: 2,
                ..Default::default()
            },
        };

        let mut option = fixed_strike_call(expiry, strike, None);
        option.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
            observation_dates: vec![as_of + time::Duration::days(183), expiry],
        };
        let mkt = market(as_of, spot, vol, rate, q);

        let mc_pv = mc_pricer
            .price_internal(&option, &mkt, as_of)
            .expect("mc price")
            .amount();

        // Floor at 9.0: midpoint of [6.72, 12.21]; fails on pre-fix, passes on post-fix.
        // Ceiling at 16.0: sanity bound well above post-fix (≈ 12.21).
        let floor = 9.0_f64;
        let ceil = 16.0_f64;

        println!("Analytical (continuous) ref:    {analytical_ref:.6}");
        println!("MC price (2-step, 200k paths):  {mc_pv:.6}");
        println!("Floor (pre-fix ≈ 6.72 fails):   {floor:.6}");
        println!("Ceil  (sanity, pre-fix passes):  {ceil:.6}");

        assert!(
            mc_pv > floor,
            "MC fixed-strike lookback call {mc_pv:.6} is at or below floor {floor:.6}. \
             Likely cause: maturity_step set one step too early (pre-fix ≈ 6.72), \
             so terminal spot S_T is excluded from the running maximum. \
             Analytical continuous-monitoring ref: {analytical_ref:.6}",
        );
        assert!(
            mc_pv < ceil,
            "MC fixed-strike lookback call {mc_pv:.6} exceeds ceiling {ceil:.6}; \
             possible model error. Analytical ref: {analytical_ref:.6}"
        );
    }

    #[test]
    fn expired_discrete_lookback_only_observes_scheduled_expiry() {
        let expiry = date(2025, 1, 31);
        for include_expiry in [false, true] {
            for option_type in [OptionType::Call, OptionType::Put] {
                let mut option = fixed_strike_call(expiry, 110.0, Some(100.0));
                option.option_type = option_type;
                option.observed_min = Some(100.0);
                option.monitoring =
                    finstack_quant_valuations_core::instruments::Monitoring::Discrete {
                        observation_dates: if include_expiry {
                            vec![date(2025, 1, 30), expiry]
                        } else {
                            vec![date(2025, 1, 30)]
                        },
                    };
                for terminal in [50.0, 150.0] {
                    let extremum = if option_type == OptionType::Call {
                        if include_expiry {
                            100.0_f64.max(terminal)
                        } else {
                            100.0
                        }
                    } else if include_expiry {
                        100.0_f64.min(terminal)
                    } else {
                        100.0
                    };
                    let expected = if option_type == OptionType::Call {
                        (extremum - 110.0).max(0.0)
                    } else {
                        (110.0 - extremum).max(0.0)
                    };
                    assert_eq!(
                        expired_lookback_payoff(&option, terminal).expect("payoff"),
                        expected
                    );
                    option.lookback_type = LookbackType::FloatingStrike;
                    let floating = if option_type == OptionType::Call {
                        (terminal - 100.0).max(0.0)
                    } else {
                        (100.0 - terminal).max(0.0)
                    };
                    assert_eq!(
                        expired_lookback_payoff(&option, terminal).expect("floating payoff"),
                        floating
                    );
                    option.lookback_type = LookbackType::FixedStrike;
                }
            }
        }
    }

    #[test]
    fn discrete_lookback_live_to_expiry_preserves_monitoring_payoff() {
        let as_of = date(2025, 1, 30);
        let expiry = date(2025, 1, 31);
        for include_expiry in [false, true] {
            for option_type in [OptionType::Call, OptionType::Put] {
                let (spot, strike) = if option_type == OptionType::Call {
                    (150.0, 110.0)
                } else {
                    (50.0, 90.0)
                };
                let mut option = if option_type == OptionType::Call {
                    fixed_strike_call(expiry, strike, Some(100.0))
                } else {
                    fixed_strike_put(expiry, strike, Some(100.0))
                };
                option.monitoring =
                    finstack_quant_valuations_core::instruments::Monitoring::Discrete {
                        observation_dates: if include_expiry {
                            vec![date(2025, 1, 29), expiry]
                        } else {
                            vec![date(2025, 1, 29)]
                        },
                    };
                option.instrument_pricing_overrides.model_config.mc_paths = Some(16);
                let curves = market(as_of, spot, 0.0, 0.0, 0.0);
                let live = option
                    .value(&curves, as_of)
                    .expect("live discrete payoff")
                    .amount();
                option.expiry_fixing = Some(spot);
                let terminal = option
                    .value(&curves, expiry)
                    .expect("expiry payoff")
                    .amount();
                let expected = if include_expiry { 40.0 } else { 0.0 };
                assert!(
                    (live - expected).abs() < 1e-10,
                    "{option_type:?}: live={live}, expected={expected}"
                );
                assert!(
                    (terminal - expected).abs() < 1e-10,
                    "{option_type:?}: terminal={terminal}, expected={expected}"
                );
            }
        }
    }

    #[test]
    fn missing_discount_curve_surfaces_as_not_found() {
        let as_of = date(2025, 1, 2);
        let curves = market(as_of, 100.0, 0.25, 0.03, 0.0);
        let mut option = fixed_strike_call(date(2026, 1, 2), 100.0, None);
        option.discount_curve_id = CurveId::new("MISSING-OIS");
        let err = option.value(&curves, as_of).expect_err("missing curve");
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound { .. })
            ),
            "missing discount curve must stay NotFound, got {err:?}"
        );
    }

    #[test]
    fn foreign_currency_spot_price_is_rejected_on_every_path() {
        let as_of = date(2025, 1, 2);
        let expiry = date(2026, 1, 2);
        let curves = market(as_of, 100.0, 0.25, 0.03, 0.0).insert_price(
            "SPX-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::EUR).expect("valid money fixture")),
        );

        // Continuous monitoring: analytical pricer.
        let continuous = fixed_strike_call(expiry, 100.0, None);
        let err = continuous.value(&curves, as_of).expect_err("analytical");
        assert!(
            err.to_string().contains("Currency mismatch"),
            "analytical: {err:?}"
        );

        // Expired at expiry without a fixing: terminal spot read.
        let mut expiring = fixed_strike_call(as_of, 100.0, Some(110.0));
        expiring.expiry_fixing = None;
        let err = expiring.value(&curves, as_of).expect_err("terminal spot");
        assert!(
            err.to_string().contains("Currency mismatch"),
            "terminal: {err:?}"
        );

        // Discrete monitoring: Monte Carlo pricer.
        let mut discrete = fixed_strike_call(expiry, 100.0, None);
        discrete.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
            observation_dates: vec![date(2025, 7, 1), expiry],
        };
        discrete.instrument_pricing_overrides.model_config.mc_paths = Some(16);
        let err = discrete.value(&curves, as_of).expect_err("mc");
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::CurrencyMismatch {
                    expected: Currency::USD,
                    actual: Currency::EUR,
                }
            ),
            "mc: {err:?}"
        );
    }

    #[test]
    fn rho_reprices_with_the_requested_model() {
        use finstack_quant_valuations_core::instruments::PricingOptions;
        use finstack_quant_valuations_core::metrics::{MetricId, bump_discount_curve_parallel};

        let as_of = date(2025, 1, 2);
        let curves = market(as_of, 100.0, 0.25, 0.03, 0.0);
        let mut option = fixed_strike_call(date(2026, 1, 2), 100.0, None);
        option.instrument_pricing_overrides.model_config.mc_paths = Some(2_000);
        let mc = || PricingOptions::default().with_model(ModelKey::MonteCarloGBM);

        let rho = option
            .price_with_metrics(&curves, as_of, &[MetricId::Rho], mc())
            .expect("mc rho")
            .metric(MetricId::Rho)
            .expect("rho present");

        let mc_pv = |bp: f64| {
            let bumped = bump_discount_curve_parallel(&curves, &option.discount_curve_id, bp)
                .expect("bumped market");
            option
                .price_with_metrics(&bumped, as_of, &[], mc())
                .expect("mc pv")
                .value
                .amount()
        };
        let expected = (mc_pv(1.0) - mc_pv(-1.0)) / 2.0;
        assert!(
            (rho - expected).abs() <= 1e-9 * expected.abs().max(1e-12),
            "MC rho {rho} must match the same-model central bump {expected}"
        );
    }

    #[test]
    fn expired_continuous_lookback_requires_observed_extremum_and_validates_invariants() {
        let expiry = date(2025, 1, 31);
        let curves = market(expiry, 110.0, 0.25, 0.03, 0.0);
        let unrecorded_call = fixed_strike_call(expiry, 100.0, None);
        assert!(unrecorded_call.value(&curves, expiry).is_err());

        let mut bad = fixed_strike_call(expiry, 100.0, Some(120.0));
        bad.observed_min = Some(130.0);
        assert!(bad.validate_invariants().is_err());

        let mut floating_with_strike = floating_strike_call(expiry, Some(90.0));
        floating_with_strike.strike = Some(100.0);
        assert!(floating_with_strike.validate_invariants().is_err());

        assert_eq!(unrecorded_call.expiry(), Some(expiry));
        let rolled = unrecorded_call
            .theta_observed_state(
                &curves,
                date(2025, 1, 30),
                expiry,
                unrecorded_call.default_model(),
            )
            .expect("theta roll")
            .expect("records observed_max at expiry");
        let rolled_lookback = rolled
            .as_any()
            .downcast_ref::<LookbackOption>()
            .expect("downcast LookbackOption");
        assert_eq!(rolled_lookback.observed_max, Some(110.0));
    }
}
