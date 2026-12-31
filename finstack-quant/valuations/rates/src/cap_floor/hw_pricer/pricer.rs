//! Hull-White 1F cap/floor pricer implementation.

use crate::cap_floor::pricing::CapletFloorletInputs;
use crate::cap_floor::pricing::projection::{
    OptionedCouponProjection, resolve_optioned_caplet_inputs,
};
use crate::cap_floor::types::CapFloor;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::{CapFloorHullWhiteVolatility, MarketContext};
use finstack_quant_core::money::Money;
use finstack_quant_models::rates::hull_white::{
    HullWhiteParams, TermCapletPeriod, hw_b, hw1f_term_caplet_price_from_dfs_with_model,
};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Hull-White 1-factor closed-form pricer for caps and floors.
///
/// Prices term caplets with exact HW1F bond options and compounded-RFR caplets
/// with a date-specific first-order normal moment match; no tree is built.
pub(crate) struct CapFloorHullWhitePricer;

/// (Fixing time, coupon state loading) in chronological order. All
/// supported overnight conventions fix at the benchmark interval start.
/// Lookback changes the interval, and cutoff can repeat a fixing. Neither
/// changes the fixing time to the accrual or publication date. Hence the
/// decay from fixing to benchmark start is exactly one.
pub(super) fn hw1f_observation_loadings(
    as_of: Date,
    params: &HullWhiteParams,
    projection: &OptionedCouponProjection,
) -> finstack_quant_core::Result<Vec<(f64, f64)>> {
    use finstack_quant_core::math::scaled::ScaledFloat;
    let context = DayCountContext::default();
    projection
        .observation_exposures
        .iter()
        .filter(|exposure| exposure.coupon_forward_derivative != 0.0)
        .map(|exposure| {
            let alpha = exposure.rate_accrual_year_fraction;
            let growth = exposure.projected_rate.mul_add(alpha, 1.0);
            if exposure.observation_start < as_of
                || exposure.observation_end <= exposure.observation_start
                || exposure.observation_start > projection.fixing_date
                || !alpha.is_finite()
                || alpha <= 0.0
                || !growth.is_finite()
                || growth <= 0.0
            {
                return Err(finstack_quant_core::Error::Validation(
                    "invalid or unresolved overnight Hull-White observation".into(),
                ));
            }
            let fixing_time =
                DayCount::Act365F.year_fraction(as_of, exposure.observation_start, context)?;
            let interval = DayCount::Act365F.year_fraction(
                exposure.observation_start,
                exposure.observation_end,
                context,
            )?;
            let loading = ScaledFloat::new(exposure.coupon_forward_derivative)
                .mul_scaled(ScaledFloat::new(growth))
                .mul_scaled(ScaledFloat::new(hw_b(params.kappa, 0.0, interval)))
                .div_scaled(ScaledFloat::new(alpha))
                .checked_value()?;
            Ok((fixing_time, loading))
        })
        .collect()
}

/// Date-specific first-order Normal moment match. The loadings already
/// include annualization by the coupon accrual. This approximation omits
/// nonlinear product terms and the payment-measure mean correction.
pub(super) fn hw1f_compounded_rfr_normal_vol(
    as_of: Date,
    params: &HullWhiteParams,
    projection: &OptionedCouponProjection,
) -> finstack_quant_core::Result<f64> {
    let option_time = DayCount::Act365F.year_fraction(
        as_of,
        projection.fixing_date,
        DayCountContext::default(),
    )?;
    if option_time <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "stochastic overnight Hull-White coupon requires a future fixing".into(),
        ));
    }
    let loadings = hw1f_observation_loadings(as_of, params, projection)?;
    let deviation = params.weighted_state_std_dev(&loadings)?;
    let sigma = deviation / option_time.sqrt();
    if !sigma.is_finite() || (sigma == 0.0 && deviation != 0.0) {
        return Err(finstack_quant_core::Error::Internal(
            "overnight Hull-White volatility is outside numerical range".into(),
        ));
    }
    Ok(sigma)
}

impl Pricer for CapFloorHullWhitePricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::CapFloor, ModelKey::HullWhite1F)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let cap_floor = finstack_quant_valuations_core::pricer::expect_inst::<CapFloor>(
            instrument,
            InstrumentType::CapFloor,
        )?;

        self.price_internal(cap_floor, market, as_of)
    }

    fn price_raw_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<f64, PricingError> {
        let cap_floor = finstack_quant_valuations_core::pricer::expect_inst::<CapFloor>(
            instrument,
            InstrumentType::CapFloor,
        )?;

        self.price_internal_raw(cap_floor, market, as_of)
    }
}

impl CapFloorHullWhitePricer {
    /// Core pricing routine.
    pub(super) fn price_internal(
        &self,
        cap_floor: &CapFloor,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let pv_raw = self.price_internal_raw(cap_floor, market, as_of)?;
        let pv =
            Money::from_model_value(pv_raw, cap_floor.notional.currency()).map_err(|error| {
                PricingError::from_core(error, PricingErrorContext::from_instrument(cap_floor))
            })?;
        Ok(ValuationResult::stamped(cap_floor.id.as_str(), as_of, pv))
    }

    fn price_internal_raw(
        &self,
        cap_floor: &CapFloor,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<f64, PricingError> {
        let ctx = DayCountContext::default();
        cap_floor.validate_for_pricing()?;

        let periods = cap_floor.pricing_periods()?;

        let net_result = |option_value: f64| {
            cap_floor
                .net_of_premium_raw(option_value, market, as_of)
                .map_err(|error| {
                    PricingError::from_core(error, PricingErrorContext::from_instrument(cap_floor))
                })
        };

        if periods.is_empty() {
            return net_result(0.0);
        }

        let strike = cap_floor.strike_f64()?;
        let term_strike = strike - cap_floor.spread_rate()?;
        let notional = cap_floor.notional.amount();

        let is_cap = cap_floor.rate_option_type.is_cap();

        // Fixed or settled coupons do not consume a short-rate model.
        let mut live_model = None;

        // Price each caplet/floorlet in closed form (Bachelier with the
        // HW1F-implied normal vol); no tree is built.
        let mut total_pv = 0.0;

        for period in &periods {
            if period.get_payment_date() <= as_of {
                continue;
            }
            let resolved_inputs = resolve_optioned_caplet_inputs(cap_floor, period, market, as_of)?;
            let projection = &resolved_inputs.coupon;
            if projection.payment_date <= as_of {
                continue;
            }
            let fixing_date = projection.fixing_date;
            let tau = projection.accrual_year_fraction;
            if tau <= 0.0 {
                continue;
            }
            let forward = projection.forward;
            let df = resolved_inputs.discount_factor;
            if fixing_date <= as_of {
                if projection.is_compounded_overnight
                    && projection
                        .observation_exposures
                        .iter()
                        .any(|e| e.coupon_forward_derivative != 0.0)
                {
                    return Err(finstack_quant_core::Error::Validation(
                        "unpublished overnight option fixing requires a live model horizon".into(),
                    )
                    .into());
                }
                let intrinsic_rate = if is_cap {
                    (forward - strike).max(0.0)
                } else {
                    (strike - forward).max(0.0)
                };
                total_pv += notional * tau * df * intrinsic_rate;
                continue;
            }
            let hw_model = match &live_model {
                Some(model) => model,
                None => live_model.insert(resolve_capfloor_hw1f_model_params(
                    cap_floor, market, as_of,
                )?),
            };
            let t_fix = resolved_inputs.time_to_fixing;

            let caplet_pv = if projection.is_compounded_overnight {
                let normal_vol = hw1f_compounded_rfr_normal_vol(as_of, hw_model, projection)?;
                crate::cap_floor::pricing::normal::price_caplet_floorlet_raw(
                    CapletFloorletInputs {
                        is_cap,
                        notional,
                        strike,
                        forward,
                        discount_factor: df,
                        sigma: normal_vol,
                        time_to_fixing: t_fix,
                        accrual_year_fraction: tau,
                        currency: cap_floor.notional.currency(),
                    },
                )?
            } else {
                let (index_start, index_end, index_alpha) = crate::swap_legs::term_index_interval(
                    cap_floor.contractual_index(),
                    fixing_date,
                    period,
                    cap_floor.resolved_schedule_calendar_id()?,
                )?;
                let (pf_start, pf_end) =
                    if cap_floor.forward_curve_id == cap_floor.discount_curve_id {
                        let curve = market.get_discounting(&cap_floor.discount_curve_id)?;
                        (
                            curve.df_between_dates(as_of, index_start)?,
                            curve.df_between_dates(as_of, index_end)?,
                        )
                    } else {
                        let curve = market.get_forward(&cap_floor.forward_curve_id)?;
                        (
                            curve.df_between_dates(as_of, index_start)?,
                            curve.df_between_dates(as_of, index_end)?,
                        )
                    };
                let t_end = finstack_quant_core::dates::DayCount::Act365F
                    .year_fraction(as_of, index_end, ctx)?;
                let t_pay = finstack_quant_core::dates::DayCount::Act365F.year_fraction(
                    as_of,
                    period.get_payment_date(),
                    ctx,
                )?;
                let t_start = finstack_quant_core::dates::DayCount::Act365F.year_fraction(
                    as_of,
                    index_start,
                    ctx,
                )?;
                notional
                    * (tau / index_alpha)
                    * hw1f_term_caplet_price_from_dfs_with_model(
                        hw_model,
                        &TermCapletPeriod {
                            pf_start,
                            pf_end,
                            pd_pay: df,
                            t_fix,
                            t_start,
                            t_end,
                            t_pay,
                            accrual: index_alpha,
                        },
                        term_strike,
                        is_cap,
                    )?
            };

            total_pv += caplet_pv;
        }

        net_result(total_pv)
    }
}

/// Price and sigma vega share one complete parameter block. Authored
/// parameters allow deterministic volatility and the zero-reversion limit.
/// Fitted market parameters retain their calibration admission rules.
pub(crate) fn resolve_capfloor_hw1f_model_params(
    cap_floor: &CapFloor,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<HullWhiteParams> {
    let config = &cap_floor.instrument_pricing_overrides.model_config;
    match (
        config.hw1f_mean_reversion,
        config.hw1f_sigma,
        &config.hw1f_sigma_schedule,
    ) {
        (Some(kappa), Some(sigma), None) => {
            if let Ok(model) = market.get_cap_floor_hw1f(&cap_floor.hw1f_key())
                && matches!(model.volatility, CapFloorHullWhiteVolatility::Piecewise(_))
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CapFloor '{}' scalar hw1f_sigma conflicts with the fitted volatility schedule",
                    cap_floor.id
                )));
            }
            return HullWhiteParams::constant(kappa, sigma);
        }
        (Some(kappa), None, Some(schedule)) => {
            return HullWhiteParams::new(kappa, schedule.clone());
        }
        (_, Some(_), Some(_)) => {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' supplies both hw1f_sigma and hw1f_sigma_schedule",
                cap_floor.id
            )));
        }
        (None, None, None) => {}
        _ => {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CapFloor '{}' requires hw1f_mean_reversion with either hw1f_sigma or hw1f_sigma_schedule",
                cap_floor.id
            )));
        }
    }
    let model = market.get_cap_floor_hw1f(&cap_floor.hw1f_key())?;
    if model.base_date > as_of {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CapFloor '{}' HW1F calibration date {} follows valuation {}",
            cap_floor.id, model.base_date, as_of
        )));
    }
    match &model.volatility {
        CapFloorHullWhiteVolatility::Scalar(sigma) => {
            HullWhiteParams::constant(model.kappa, *sigma)
        }
        CapFloorHullWhiteVolatility::Piecewise(schedule) => {
            let elapsed = DayCount::Act365F.signed_year_fraction(
                model.base_date,
                as_of,
                DayCountContext::default(),
            )?;
            let mut times = vec![0.0];
            let mut values = vec![schedule.get_value(elapsed)?];
            for (&knot, &sigma) in schedule.get_times().iter().zip(schedule.get_values()) {
                if knot > elapsed {
                    times.push(knot - elapsed);
                    values.push(sigma);
                }
            }
            HullWhiteParams::piecewise(model.kappa, times, values)
        }
    }
}
