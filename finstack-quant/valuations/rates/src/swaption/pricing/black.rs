//! Vanilla swaption pricer implementation.

use crate::swaption::{GreekInputs, Swaption};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId, MetricSeed};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext,
};
use finstack_quant_valuations_core::results::ValuationResult;
use std::sync::Arc;

impl MetricSeed for GreekInputs {
    fn seed(&self, context: &mut MetricContext) {
        context.set_ext(*self);
    }
}

/// European swaption pricer using the Black-76 formula.
pub struct SimpleSwaptionBlackPricer;

impl Pricer for SimpleSwaptionBlackPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Swaption, ModelKey::Black76)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        self.price_for_metrics_dyn(instrument, market, as_of, &[])
    }

    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metrics: &[MetricId],
    ) -> std::result::Result<ValuationResult, PricingError> {
        let swaption = finstack_quant_valuations_core::pricer::expect_inst::<Swaption>(
            instrument,
            InstrumentType::Swaption,
        )?;

        price_swaption(swaption, market, as_of, ModelKey::Black76, metrics)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let swaption = finstack_quant_valuations_core::pricer::expect_inst::<Swaption>(
            instrument,
            InstrumentType::Swaption,
        )?;

        let (raw, _) = price_swaption_raw(swaption, market, as_of, ModelKey::Black76)?;
        Ok((raw, swaption.notional.currency()))
    }
}

/// European swaption pricer using the Bachelier normal formula.
pub struct SimpleSwaptionNormalPricer;

impl Pricer for SimpleSwaptionNormalPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Swaption, ModelKey::Normal)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        self.price_for_metrics_dyn(instrument, market, as_of, &[])
    }

    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metrics: &[MetricId],
    ) -> std::result::Result<ValuationResult, PricingError> {
        let swaption = finstack_quant_valuations_core::pricer::expect_inst::<Swaption>(
            instrument,
            InstrumentType::Swaption,
        )?;

        price_swaption(swaption, market, as_of, ModelKey::Normal, metrics)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let swaption = finstack_quant_valuations_core::pricer::expect_inst::<Swaption>(
            instrument,
            InstrumentType::Swaption,
        )?;

        let (raw, _) = price_swaption_raw(swaption, market, as_of, ModelKey::Normal)?;
        Ok((raw, swaption.notional.currency()))
    }
}

fn price_swaption(
    swaption: &Swaption,
    market: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
    model: ModelKey,
    metrics: &[MetricId],
) -> std::result::Result<ValuationResult, PricingError> {
    let context = PricingErrorContext::from_instrument(swaption).model(model);
    let (pv_raw, inputs) = price_swaption_raw(swaption, market, as_of, model)?;
    let pv =
        finstack_quant_core::money::Money::from_model_value(pv_raw, swaption.notional.currency())
            .map_err(|error| PricingError::from_core(error, context))?;
    let result = ValuationResult::stamped(swaption.id(), as_of, pv);
    if let Some(inputs) = inputs
        && (metrics.contains(&MetricId::Delta)
            || metrics.contains(&MetricId::Gamma)
            || metrics.contains(&MetricId::Vega))
    {
        return Ok(result.with_metric_seed(Arc::new(inputs)));
    }
    Ok(result)
}

fn price_swaption_raw(
    swaption: &Swaption,
    market: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
    model: ModelKey,
) -> std::result::Result<(f64, Option<GreekInputs>), PricingError> {
    let context = PricingErrorContext::from_instrument(swaption).model(model);
    if swaption.default_model() != model {
        return Err(PricingError::invalid_input_with_context(
            format!(
                "swaption volatility model `{}` is incompatible with requested pricing model `{model}`",
                swaption.vol_model
            ),
            context,
        ));
    }

    if let Some(pv) = swaption
        .terminal_value_raw(market, as_of)
        .map_err(|error| PricingError::from_core(error, context.clone()))?
    {
        return Ok((pv, None));
    }

    let (forward, annuity) = swaption
        .forward_and_annuity(market, as_of)
        .map_err(|error| {
            PricingError::model_failure_with_context(error.to_string(), context.clone())
        })?;
    let inputs = swaption
        .resolve_inputs(market, as_of, forward, annuity)
        .map_err(|error| {
            if swaption.sabr_params.is_some() {
                PricingError::model_failure_with_context(error.to_string(), context.clone())
            } else {
                PricingError::from_core(error, context.clone())
            }
        })?;
    let pv = swaption
        .price_quote_at_raw(inputs)
        .map_err(|error| PricingError::model_failure_with_context(error.to_string(), context))?;
    Ok((pv, Some(inputs)))
}

#[cfg(test)]
mod tests {
    use finstack_quant_valuations_test_support::date as date_support;
    use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;

    use super::*;
    use crate::VolatilityModel;
    use date_support::date;
    use discount_forward_curve_support::flat_discount_with_tenor;
    use finstack_quant_models::volatility::sabr::SabrParameters;
    use finstack_quant_valuations_core::instruments::pricing_overrides::{
        InstrumentPricingOverrides, ScenarioPricingOverrides,
    };
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};

    #[test]
    fn swaption_default_matches_declared_volatility_model_for_pv_and_raw() {
        let as_of = date(2025, 1, 1);
        let mut black = Swaption::example().expect("example");
        black.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_implied_volatility(0.20);
        let mut normal = black.clone();
        normal.vol_model = VolatilityModel::Normal;
        let mut sabr = black.clone();
        sabr.sabr_params =
            Some(SabrParameters::new(0.20, 0.5, 0.4, -0.3, None).expect("valid SABR parameters"));
        let market = MarketContext::new()
            .insert(flat_discount_with_tenor(
                black.get_discount_curve_id().as_str(),
                as_of,
                0.03,
                10.0,
            ))
            .expect("insert market curve");
        let registry = crate::RATES.pricers();

        for (swaption, expected_model) in [
            (&black, ModelKey::Black76),
            (&normal, ModelKey::Normal),
            (&sabr, ModelKey::Black76),
        ] {
            let default = swaption
                .price_with_metrics(&market, as_of, &[], PricingOptions::default())
                .expect("default swaption price");
            let explicit = registry
                .price_with_metrics(
                    swaption,
                    expected_model,
                    &market,
                    as_of,
                    &[],
                    PricingOptions::default(),
                )
                .expect("explicit swaption price");
            let default_raw = swaption
                .value_raw(&market, as_of)
                .expect("default swaption raw price");
            let explicit_raw = registry
                .price_raw(swaption, expected_model, &market, as_of)
                .expect("explicit swaption raw price");

            assert_eq!(swaption.default_model(), expected_model);
            assert_eq!(default.value, explicit.value);
            assert_eq!(default_raw, explicit_raw);
        }
    }

    #[test]
    fn usd_overnight_explicit_quotes_and_registry_rate_bumps() {
        use finstack_quant_cashflows::builder::FloatingLegCompounding;
        use finstack_quant_core::explain::ExplainOpts;

        let as_of = date(2024, 1, 1);
        let mut ticket = Swaption::example().expect("example");
        ticket.underlying_float_leg.compounding =
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
        ticket.underlying_fixed_leg.frequency = ticket.underlying_float_leg.frequency;
        ticket.underlying_fixed_leg.day_count = ticket.underlying_float_leg.day_count;
        let market = MarketContext::new()
            .insert(flat_discount_with_tenor(
                ticket.get_discount_curve_id().as_str(),
                as_of,
                0.03,
                10.0,
            ))
            .expect("discount curve");
        let black = ticket.price_black(&market, 0.20, as_of).expect("Black");
        let normal = ticket.price_normal(&market, 0.01, as_of).expect("normal");
        ticket.vol_model = VolatilityModel::Normal;
        assert_eq!(ticket.price_black(&market, 0.20, as_of).unwrap(), black);
        assert_eq!(ticket.price_normal(&market, 0.01, as_of).unwrap(), normal);
        ticket.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_implied_volatility(0.01);

        let risk = |trade: &Swaption, expected_shift| {
            let result = trade
                .price_with_metrics(
                    &market,
                    as_of,
                    &[MetricId::Dv01],
                    PricingOptions::default().with_explain(ExplainOpts::enabled()),
                )
                .expect("normal risk");
            assert_eq!(result.value, normal);
            let bumps = result
                .provenance
                .as_ref()
                .and_then(|p| p.sensitivity_bumps.as_ref())
                .expect("rate bump provenance");
            assert_eq!(bumps.rate_bump_bp, expected_shift);
            result.get_measures()["dv01"]
        };
        // Decision #6 Option B: hidden per-instrument default_rate_bump_bp (10 bp)
        // is retired; default pricing uses the stamped Standard profile (1 bp).
        let default = risk(&ticket, 1.0);
        ticket.metric_pricing_overrides = ticket.metric_pricing_overrides.with_rate_bump_bp(1.0);
        assert_eq!(risk(&ticket, 1.0), default);
        ticket.metric_pricing_overrides = ticket.metric_pricing_overrides.with_rate_bump_bp(10.0);
        assert_ne!(risk(&ticket, 10.0), default);
    }

    #[test]
    fn dated_normal_surface_retains_opening_clock_for_theta() {
        use finstack_quant_cashflows::builder::FloatingLegCompounding;
        use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };

        let as_of = date(2024, 1, 1);
        let horizon = date(2024, 1, 2);
        let mut trade = Swaption::example().unwrap();
        trade.vol_model = VolatilityModel::Normal;
        trade.underlying_float_leg.compounding =
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
        let clock = VolatilityClock::new(as_of, DayCount::Act365F, DayCountContextState::default())
            .unwrap();
        let surface = VolSurface::builder(trade.vol_surface_id.as_str())
            .expiries(&[1.0, 4.0])
            .secondary_values(&[0.03])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::Normal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiry_clock(clock.clone())
            .row(&[0.01])
            .row(&[0.02])
            .build()
            .unwrap();
        let market = MarketContext::new().insert_surface(surface);
        let (opening, time) = trade
            .resolve_volatility_quote_on_date(&market, 0.03, as_of)
            .unwrap();
        assert_eq!(time, clock.expiry_time(trade.expiry).unwrap());
        assert!(
            trade
                .resolve_volatility_quote_on_date(&market, 0.03, horizon)
                .is_err()
        );
        let held = trade
            .theta_observed_state(&market, as_of, horizon, ModelKey::Normal)
            .unwrap()
            .expect("frozen surface");
        let held = held.as_any().downcast_ref::<Swaption>().unwrap();
        let (rolled, remaining) = held
            .resolve_volatility_quote_on_date(&market, 0.03, horizon)
            .unwrap();
        assert_eq!(rolled.sigma, opening.sigma);
        assert!(remaining < time);
    }

    #[test]
    fn dated_swaption_requires_cube_clock_agreement() {
        use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
        use finstack_quant_core::market_data::surfaces::{SabrParameterData, VolCube};
        use finstack_quant_models::volatility::VolatilityConvention;

        let as_of = date(2025, 1, 1);
        let mut swaption = Swaption::example().expect("swaption");
        let discount =
            flat_discount_with_tenor(swaption.get_discount_curve_id().as_str(), as_of, 0.03, 10.0);
        let market = MarketContext::new()
            .insert(discount)
            .expect("insert discount curve");
        let node = SabrParameterData::new(0.2, 1.0, 0.0, -0.25, Some(0.03)).expect("SABR node");
        let tail = SabrParameterData::new(0.4, 1.0, 0.0, -0.25, Some(0.03)).expect("SABR node");
        let cube = VolCube::from_grid(
            swaption.vol_surface_id.as_str(),
            &[1.0, 4.0],
            &[1.0, 10.0],
            &[node, node, tail, tail],
            &[0.03; 4],
        )
        .expect("cube");
        let missing = market.clone().insert_vol_cube(cube.clone());
        assert!(swaption.resolve_volatility(&missing, 0.03, 2.0).is_err());
        swaption.vol_model = VolatilityModel::ShiftedBlack;
        assert!(
            swaption
                .resolve_volatility(&missing, 0.03, 2.0)
                .expect("unqualified numeric quote")
                > 0.0
        );

        let clock = |reference_date, day_count| {
            VolatilityClock::new(reference_date, day_count, DayCountContextState::default())
                .expect("volatility clock")
        };
        let registry = crate::RATES.pricers();
        let matching = market.clone().insert_vol_cube(
            cube.clone()
                .with_expiry_clock(clock(as_of, DayCount::Act365F)),
        );
        let priced = swaption.value_raw(&matching, as_of).expect("dated price");
        assert!(priced > 0.0);
        assert_eq!(
            priced,
            registry
                .price_raw(&swaption, ModelKey::Black76, &matching, as_of)
                .expect("registry price")
        );
        assert_eq!(
            swaption
                .greek_inputs(&matching, as_of)
                .expect("Greek inputs")
                .expect("pre-expiry inputs")
                .convention,
            VolatilityConvention::ShiftedLognormal { shift: 0.03 }
        );

        let horizon = date(2025, 7, 1);
        let rolled_market = matching.condition(horizon).expect("conditioned rates");
        assert!(
            swaption.value_raw(&rolled_market, horizon).is_err(),
            "an ordinary horizon price must still qualify the source clock"
        );
        let held = swaption
            .theta_observed_state(&matching, as_of, horizon, swaption.default_model())
            .expect("theta state")
            .expect("frozen cube quote");
        let held = held
            .as_any()
            .downcast_ref::<Swaption>()
            .expect("held swaption");
        let (opening_quote, opening_time) = swaption
            .resolve_volatility_quote_on_date(&matching, 0.03, as_of)
            .expect("opening quote");
        let (held_quote, held_time) = held
            .resolve_volatility_quote_on_date(&rolled_market, 0.03, horizon)
            .expect("held quote");
        assert_eq!(held_quote.sigma, opening_quote.sigma);
        assert_eq!(held_quote.convention, opening_quote.convention);
        assert!(held_time < opening_time);

        let serialized = serde_json::to_value(held).expect("serialized held swaption");
        assert!(serialized.get("theta_vol_source_date").is_none());
        let restored: Swaption = serde_json::from_value(serialized).expect("restored swaption");
        assert!(
            restored.value_raw(&rolled_market, horizon).is_err(),
            "restored trades must pass ordinary source-clock admission"
        );

        let stale_clock = clock(date(2024, 12, 31), DayCount::Act365F);
        let wrong_basis = clock(as_of, DayCount::Act360);
        for rejected in [
            missing,
            market
                .clone()
                .insert_vol_cube(cube.clone().with_expiry_clock(stale_clock)),
            market.insert_vol_cube(cube.with_expiry_clock(wrong_basis)),
        ] {
            let error = swaption
                .value_raw(&rejected, as_of)
                .expect_err("incompatible expiry clock");
            assert!(error.to_string().contains("expiry_clock"), "{error}");
            assert!(swaption.greek_inputs(&rejected, as_of).is_err());
            assert!(
                registry
                    .price_raw(&swaption, ModelKey::Black76, &rejected, as_of)
                    .expect_err("registry must reject the expiry clock")
                    .to_string()
                    .contains("expiry_clock")
            );
            let mut scalar = swaption.clone();
            scalar.instrument_pricing_overrides =
                InstrumentPricingOverrides::default().with_implied_volatility(0.2);
            // Scalar quotes may not borrow a displacement from inactive market data.
            assert!(scalar.value_raw(&rejected, as_of).is_err());
            scalar.sabr_params = Some(SabrParameters::from(node));
            assert!(scalar.value_raw(&rejected, as_of).is_ok());
            let after_expiry = swaption.expiry.next_day().expect("next day");
            assert_eq!(
                swaption
                    .value_raw(&rejected, after_expiry)
                    .expect("expired"),
                0.0
            );
        }
    }

    #[test]
    fn black76_registry_applies_swaption_scenario_once_for_pv_and_raw() {
        let as_of = date(2025, 1, 1);
        let mut baseline = Swaption::example().expect("example");
        baseline.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_implied_volatility(0.20);
        let market = MarketContext::new()
            .insert(flat_discount_with_tenor(
                baseline.get_discount_curve_id().as_str(),
                as_of,
                0.03,
                10.0,
            ))
            .expect("insert market curve");
        let registry = crate::RATES.pricers();

        let baseline_result = baseline
            .price_with_metrics(
                &market,
                as_of,
                &[],
                PricingOptions::default().with_model(ModelKey::Black76),
            )
            .expect("baseline swaption registry price");
        let baseline_raw = registry
            .price_raw(&baseline, ModelKey::Black76, &market, as_of)
            .expect("baseline swaption registry raw price");

        let mut shocked = baseline;
        shocked.scenario_pricing_overrides =
            ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(-0.10);
        let shocked_result = shocked
            .price_with_metrics(
                &market,
                as_of,
                &[],
                PricingOptions::default().with_model(ModelKey::Black76),
            )
            .expect("shocked swaption registry price");
        let shocked_raw = registry
            .price_raw(&shocked, ModelKey::Black76, &market, as_of)
            .expect("shocked swaption registry raw price");

        // QuantLib BlackCalculator / 50-digit exact daily compounding, 744 ACT/365F days to expiry,
        // US settlement-calendar overnight fixings compounded daily over
        // weekends-only coupon dates on both legs: the first coupon starts
        // Monday Jan 18, 2027 (MLK Day). Forward 0.030241477969221387 and
        // discounted fixed-leg annuity 4.336104499858436 (replacing the old
        // naive-product rounded forward 0.030241477969225022, Decision #12).
        // USD 10m payer, 20% volatility. The scenario reduces PV by 10%.
        const BASE_USD: f64 = 153_569.817_480_645_1;
        const SHOCKED_USD: f64 = 138_212.835_732_580_6;
        assert!(
            (baseline_result.value.amount() - BASE_USD).abs() < 1e-8,
            "{baseline_raw:?}"
        );
        assert!((baseline_raw - BASE_USD).abs() < 1e-8);
        assert!((shocked_result.value.amount() - SHOCKED_USD).abs() < 1e-8);
        assert!((shocked_raw - SHOCKED_USD).abs() < 1e-8);
    }
}
