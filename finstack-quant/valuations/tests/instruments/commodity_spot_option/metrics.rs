//! Metrics tests for commodity options.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::SettlementType;
use finstack_quant_valuations::instruments::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations::instruments::commodity::commodity_spot_option::CommoditySpotOption;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations::metrics::{MetricContext, MetricId};
use finstack_quant_valuations::pricer::STANDARD;
use finstack_quant_valuations_test_support::commodity_curves::flat_price_curve;
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;
use std::sync::Arc;

#[test]
fn test_commodity_spot_option_core_greeks_registered() -> finstack_quant_core::Result<()> {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);

    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.03, 2.0);
    let forward_curve = flat_price_curve(
        "CL-FWD",
        as_of,
        100.0,
        finstack_quant_core::dates::DayCount::Act365F,
    );
    let vol_surface = flat_vol_surface("CL-VOL", &[1.0], &[80.0, 100.0, 120.0], 0.20, None);

    let market = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(forward_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            "CL-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        );

    let option = CommoditySpotOption::builder()
        .id(InstrumentId::new("CL-CALL-GREeks"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .strike(100.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .quantity(1.0)
        .multiplier(1.0)
        .settlement(SettlementType::Cash)
        .forward_curve_id(CurveId::new("CL-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .spot_id_opt(Some("CL-SPOT".into()))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .position(finstack_quant_valuations::instruments::Position::Long)
        .build()
        .expect("should build");

    let pv = option.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(option),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let registry = STANDARD.metrics();
    let res = registry.compute(
        &[MetricId::Gamma, MetricId::Vanna, MetricId::Volga],
        &mut ctx,
    )?;

    let gamma = *res.get(&MetricId::Gamma).expect("gamma");
    let vanna = *res.get(&MetricId::Vanna).expect("vanna");
    let volga = *res.get(&MetricId::Volga).expect("volga");

    assert!(gamma.is_finite(), "gamma should be finite");
    assert!(vanna.is_finite(), "vanna should be finite");
    assert!(volga.is_finite(), "volga should be finite");
    assert!(gamma >= -1e-8, "gamma should be non-negative");

    Ok(())
}

#[test]
fn commodity_spot_option_volga_is_per_vol_point_squared() -> finstack_quant_core::Result<()> {
    let (option, market, as_of) = atm_commodity_spot_option(OptionType::Call);
    let pv = option.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(option),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let actual = *finstack_quant_valuations::pricer::STANDARD
        .metrics()
        .compute(&[MetricId::Volga], &mut ctx)?
        .get(&MetricId::Volga)
        .expect("volga");

    // QuantLib 1.43 blackFormula. One-year USD call on a 100 forward,
    // strike 100, 3% continuous discount, centered 19/20/21% volga in USD.
    let expected = -0.000_192_609_213_577_554_78;

    assert!(
        (actual - expected).abs() < 1e-8,
        "volga per one-vol-point squared: actual={actual}, expected={expected}"
    );
    Ok(())
}

/// Test that forward-based Greeks (gamma/vanna) bump the PriceCurve (not spot)
/// when both are present in the market.
///
/// This validates that Greeks are consistent with the Black-76 forward-based model.
#[test]
fn test_forward_based_greeks_with_both_spot_and_price_curve() -> finstack_quant_core::Result<()> {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);

    // Forward price from PriceCurve: 100
    // Spot price (different): 95 (backwardation scenario)
    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.03, 2.0);
    let price_curve = flat_price_curve(
        "CL-FWD",
        as_of,
        100.0,
        finstack_quant_core::dates::DayCount::Act365F,
    );
    let vol_surface = flat_vol_surface("CL-VOL", &[1.0], &[80.0, 100.0, 120.0], 0.20, None);

    let market = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            "CL-SPOT",
            MarketScalar::unitless(95.0).expect("valid scalar"),
        ); // Spot different from forward

    let option = CommoditySpotOption::builder()
        .id(InstrumentId::new("CL-CALL-FWD-GREEKS"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .strike(100.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .quantity(1.0)
        .multiplier(1.0)
        .settlement(SettlementType::Cash)
        .forward_curve_id(CurveId::new("CL-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .spot_id_opt(Some("CL-SPOT".into()))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .position(finstack_quant_valuations::instruments::Position::Long)
        .build()
        .expect("should build");

    // Compute Greeks via registry
    let pv = option.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(option),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let registry = STANDARD.metrics();
    let res = registry.compute(&[MetricId::Gamma, MetricId::Vanna], &mut ctx)?;

    let gamma = *res.get(&MetricId::Gamma).expect("gamma");
    let vanna = *res.get(&MetricId::Vanna).expect("vanna");

    // Validate Greeks are finite and reasonable
    assert!(gamma.is_finite(), "gamma should be finite");
    assert!(vanna.is_finite(), "vanna should be finite");
    assert!(
        gamma >= -1e-8,
        "gamma should be non-negative for vanilla option"
    );

    // QuantLib 1.43 blackFormula, evaluated offline on the 99/100/101
    // forward and 19/20/21% vol grid. Gamma is USD per forward unit squared,
    // vanna is forward delta per vol point. Both targets exclude the 95 spot.
    let ref_gamma = 0.019_257_630_873_116_938;
    let ref_vanna = 0.001_928_529_501_267_650_7;
    let gamma_tol = 1e-5;
    let vanna_tol = 1e-5;

    assert!(
        (gamma - ref_gamma).abs() < gamma_tol,
        "gamma {} should match reference {} (diff={})",
        gamma,
        ref_gamma,
        (gamma - ref_gamma).abs()
    );
    assert!(
        (vanna - ref_vanna).abs() < vanna_tol,
        "vanna {} should match reference {} (diff={})",
        vanna,
        ref_vanna,
        (vanna - ref_vanna).abs()
    );

    Ok(())
}

/// Build a 1Y ATM commodity option (spot = forward = strike = 100, 20% flat
/// vol) and its market, for exercising registered Greeks/risk metrics.
fn atm_commodity_spot_option(
    option_type: OptionType,
) -> (
    CommoditySpotOption,
    MarketContext,
    finstack_quant_core::dates::Date,
) {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);

    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.03, 2.0);
    let forward_curve = flat_price_curve(
        "CL-FWD",
        as_of,
        100.0,
        finstack_quant_core::dates::DayCount::Act365F,
    );
    let vol_surface = flat_vol_surface("CL-VOL", &[1.0], &[80.0, 100.0, 120.0], 0.20, None);
    let market = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(forward_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            "CL-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        );

    let option = CommoditySpotOption::builder()
        .id(InstrumentId::new("CL-OPT-METRICS"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .strike(100.0)
        .option_type(option_type)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .quantity(1.0)
        .multiplier(1.0)
        .settlement(SettlementType::Cash)
        .forward_curve_id(CurveId::new("CL-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .spot_id_opt(Some("CL-SPOT".into()))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .position(finstack_quant_valuations::instruments::Position::Long)
        .build()
        .expect("should build");
    (option, market, as_of)
}

/// `Delta` and `Vega` are registered but were previously unexercised. A long
/// call must have positive delta, a long put negative delta, and any long
/// option positive vega.
#[test]
fn test_commodity_spot_option_delta_and_vega_signs() -> finstack_quant_core::Result<()> {
    let registry = STANDARD.metrics();

    // Call: positive delta, positive vega.
    let (call, market, as_of) = atm_commodity_spot_option(OptionType::Call);
    let pv = call.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(call),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let res = registry.compute(&[MetricId::Delta, MetricId::Vega], &mut ctx)?;
    let call_delta = *res.get(&MetricId::Delta).expect("delta");
    let vega = *res.get(&MetricId::Vega).expect("vega");
    assert!(
        call_delta.is_finite() && call_delta > 0.0,
        "long call delta should be positive, got {call_delta}"
    );
    assert!(
        vega.is_finite() && vega > 0.0,
        "long option vega should be positive, got {vega}"
    );

    // Put: negative delta.
    let (put, market_p, as_of_p) = atm_commodity_spot_option(OptionType::Put);
    let pv_p = put.value(&market_p, as_of_p)?;
    let mut ctx_p = MetricContext::new(
        Arc::new(put),
        Arc::new(market_p),
        as_of_p,
        pv_p,
        MetricContext::default_config(),
    );
    let put_delta = *registry
        .compute(&[MetricId::Delta], &mut ctx_p)?
        .get(&MetricId::Delta)
        .expect("delta");
    assert!(
        put_delta.is_finite() && put_delta < 0.0,
        "long put delta should be negative, got {put_delta}"
    );

    Ok(())
}

/// `Dv01` and `BucketedDv01` are registered but were previously unexercised.
/// Both must compute to finite values and the bucketed aggregate must reconcile
/// with the parallel DV01.
#[test]
fn test_commodity_spot_option_dv01_and_bucketed_dv01() -> finstack_quant_core::Result<()> {
    let registry = STANDARD.metrics();
    let (call, market, as_of) = atm_commodity_spot_option(OptionType::Call);
    let pv = call.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(call),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let res = registry.compute(&[MetricId::Dv01, MetricId::BucketedDv01], &mut ctx)?;
    let dv01 = *res.get(&MetricId::Dv01).expect("dv01");
    let bucketed = *res.get(&MetricId::BucketedDv01).expect("bucketed_dv01");

    assert!(dv01.is_finite(), "DV01 should be finite, got {dv01}");
    assert!(
        bucketed.is_finite(),
        "BucketedDv01 aggregate should be finite, got {bucketed}"
    );
    // The bucketed key-rate DV01s sum to the parallel DV01 (within a small
    // numerical tolerance, plus an absolute floor for near-zero rate exposure).
    assert!(
        (bucketed - dv01).abs() <= 1.0 + 0.05 * dv01.abs(),
        "BucketedDv01 ({bucketed}) should reconcile with parallel DV01 ({dv01})"
    );

    Ok(())
}

#[test]
fn commodity_spot_option_zero_vol_payoff_and_smooth_delta_limit() -> finstack_quant_core::Result<()>
{
    use finstack_quant_valuations::instruments::{GreekBumps, OptionGreeksProvider};
    // Discounted USD intrinsic amounts and limiting forward deltas,
    // prepared offline for a 2,000-unit claim, ACT/365F, one year at 3%.
    // The delta has no smooth limit at the strike.
    // Analytic-02 §§12–13. For 1e-10 volatility the two OTM tails
    // exceed 1e9 standard deviations. The positive unit premium is
    // below the smallest binary64 subnormal, unlike zero-vol intrinsic.
    let unrepresentable = "Black-76 premium is outside the representable range";
    for (kind, f, expected_pv, wing) in [
        (
            OptionType::Call,
            80.0,
            0.0,
            Some((0.0, Some(unrepresentable))),
        ),
        (OptionType::Call, 100.0, 0.0, None),
        (
            OptionType::Call,
            120.0,
            38_817.821_341_940_326,
            Some((1_940.891_067_097_016_3, None)),
        ),
        (
            OptionType::Put,
            80.0,
            38_817.821_341_940_326,
            Some((-1_940.891_067_097_016_3, None)),
        ),
        (OptionType::Put, 100.0, 0.0, None),
        (
            OptionType::Put,
            120.0,
            0.0,
            Some((0.0, Some(unrepresentable))),
        ),
    ] {
        for explicit_quote in [false, true] {
            let (mut option, base_market, as_of) = atm_commodity_spot_option(kind);
            option.quantity = 1000.0;
            option.multiplier = 2.0;
            option
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(0.0);
            option.quoted_forward = explicit_quote.then_some(f);
            let market = base_market
                .insert(flat_price_curve(
                    "CL-FWD",
                    as_of,
                    f,
                    finstack_quant_core::dates::DayCount::Act365F,
                ))
                .expect("insert market curve");
            let request = finstack_quant_valuations::instruments::OptionGreeksRequest {
                greek: finstack_quant_valuations::instruments::OptionGreekKind::Delta,
                base_pv: None,
                bumps: GreekBumps::default(),
            };
            let greeks = option.option_greeks(&market, as_of, &request)?;
            assert!(greeks.delta.is_none() && greeks.gamma.is_none() && greeks.vega.is_none());
            assert!((option.value(&market, as_of)?.amount() - expected_pv).abs() < 1e-8);
            if let Some((expected_delta, tiny_vol_error)) = wing {
                option
                    .instrument_pricing_overrides
                    .market_quotes
                    .implied_volatility = Some(1e-10);
                assert!(option.option_greeks(&market, as_of, &request).is_err());
                let price = option.value(&market, as_of);
                if let Some(expected) = tiny_vol_error {
                    assert!(
                        matches!(price, Err(finstack_quant_core::Error::Internal(message)) if message == expected)
                    );
                } else {
                    assert!((price?.amount() - expected_pv).abs() < 1e-8);
                }

                // Both wings are over nine standard deviations from ATM at
                // 2% volatility and the regular Greek bundle is representable.
                option
                    .instrument_pricing_overrides
                    .market_quotes
                    .implied_volatility = Some(0.02);
                let limit = option
                    .option_greeks(&market, as_of, &request)?
                    .delta
                    .expect("limit");
                assert!((limit - expected_delta).abs() < 1e-5);
            }
        }
    }
    Ok(())
}

#[test]
fn resolved_delivery_greeks_are_independent_of_selected_optional_model() {
    use finstack_quant_models::monte_carlo::process::schwartz_smith::SchwartzSmithParams;
    use finstack_quant_valuations::instruments::PricingOptions;
    use finstack_quant_valuations::instruments::commodity::commodity_spot_option::{
        CommodityMcParams, CommoditySpotOptionExercise,
    };
    use finstack_quant_valuations::pricer::ModelKey;
    let (mut option, market, as_of) = atm_commodity_spot_option(OptionType::Call);
    let delivery = as_of + time::Duration::days(10);
    option.exercise_style = ExerciseStyle::American;
    option.mc_params = Some(CommodityMcParams {
        params: SchwartzSmithParams::new(1.5, 0.25, 0.15, 0.3, 0.0, 0.0)
            .expect("valid Schwartz-Smith params"),
        initial_short_deviation: 0.0,
        num_paths: 1_000,
        seed: 42,
    });
    option.exercise = Some(CommoditySpotOptionExercise {
        date: as_of,
        spot: 110.0,
        settlement_date: delivery,
        exercised: true,
    });
    // Cash settlement locks the amount. Physical settlement retains one
    // discounted unit for ten ACT/365F days at 3%.
    for (settlement, expected_delta) in [
        (SettlementType::Cash, 0.0),
        (SettlementType::Physical, 0.999_178_419_873_700_6),
    ] {
        option.settlement = settlement;
        for model in [ModelKey::Black76, ModelKey::MonteCarloSchwartzSmith] {
            let result = finstack_quant_valuations::pricer::STANDARD
                .pricers()
                .price_with_metrics(
                    &option,
                    model,
                    &market,
                    as_of,
                    &[MetricId::Delta, MetricId::Gamma, MetricId::Vega],
                    PricingOptions::default(),
                )
                .unwrap();
            assert!((result.get_measures()[&MetricId::Delta] - expected_delta).abs() < 1e-10);
            assert_eq!(result.get_measures()[&MetricId::Gamma], 0.0);
            assert_eq!(result.get_measures()[&MetricId::Vega], 0.0);
        }
    }
}

#[test]
fn composite_resolved_claims_preserve_value_and_risk_through_snapshot_replay() {
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::commodity::commodity_spot_option::CommoditySpotOptionExercise;
    use finstack_quant_valuations::instruments::composite::{
        CompositeInstrument, CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod,
    };
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
    let (mut cash, market, as_of) = atm_commodity_spot_option(OptionType::Call);
    let delivery = as_of + time::Duration::days(10);
    cash.id = "CASH-CLAIM".into();
    cash.exercise_style = ExerciseStyle::American;
    cash.exercise = Some(CommoditySpotOptionExercise {
        date: as_of,
        spot: 110.0,
        settlement_date: delivery,
        exercised: true,
    });
    cash.settlement = SettlementType::Cash;
    let mut physical = cash.clone();
    physical.id = "PHYSICAL-CLAIM".into();
    physical.settlement = SettlementType::Physical;
    let market = market
        .insert(flat_price_curve(
            "CL-FWD",
            as_of,
            90.0,
            finstack_quant_core::dates::DayCount::Act365F,
        ))
        .expect("insert market curve");
    // The signed cash and physical claims settle USD 25.00 and USD 24.50
    // at forwards 90 and 91 respectively. Offline PVs use 10 ACT/365F days
    // at 3% and retain the original USD precision for the two scenarios.
    let expected_pv = 24.979_460_496_842_513;
    let expected_at_91 = 24.479_871_286_905_663;
    let composite = CompositeSpec::new(
        "SETTLEMENT-CLAIMS",
        Currency::USD,
        Money::new(100_000.0, Currency::USD).unwrap(),
        vec![
            CompositeLegSpec::new(
                cash.id.clone(),
                InstrumentJson::CommoditySpotOption(cash),
                2.0,
            ),
            CompositeLegSpec::new(
                physical.id.clone(),
                InstrumentJson::CommoditySpotOption(physical),
                -0.5,
            ),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(as_of)
    .unwrap()
    .instrument;
    let replay: CompositeInstrument =
        serde_json::from_str(&serde_json::to_string(&composite).unwrap()).unwrap();
    let market_replay: MarketContext =
        serde_json::from_str(&serde_json::to_string(&market).unwrap()).unwrap();
    for (instrument, market) in [(&composite, &market), (&replay, &market_replay)] {
        let value = instrument.value(market, as_of).unwrap().amount();
        assert!((value - expected_pv).abs() < 1e-10 * expected_pv.abs().max(1.0));
        // Composite delta is deliberately not an additive scalar across arbitrary
        // underlyings. Reprice this shared forward coordinate explicitly.
        let bumped = market
            .clone()
            .insert(flat_price_curve(
                "CL-FWD",
                as_of,
                91.0,
                finstack_quant_core::dates::DayCount::Act365F,
            ))
            .expect("insert market curve");
        let bumped_value = instrument.value(&bumped, as_of).unwrap().amount();
        assert!((bumped_value - expected_at_91).abs() < 1e-10);
        assert_eq!(
            instrument
                .value(market, delivery + time::Duration::days(1))
                .unwrap()
                .amount(),
            0.0
        );
    }
}
