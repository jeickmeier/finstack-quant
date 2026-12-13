//! Metrics tests for commodity options.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::bumps::{
    BumpMode, BumpSpec, BumpType, BumpUnits, MarketBump,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::traits::Discounting;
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
    let forward_curve = flat_price_curve("CL-FWD", as_of, 100.0, 2.0);
    let vol_surface = flat_vol_surface("CL-VOL", &[1.0], &[80.0, 100.0, 120.0], 0.20);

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
        Arc::new(option.clone()),
        Arc::new(market.clone()),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let actual = *finstack_quant_valuations::pricer::STANDARD
        .metrics()
        .compute(&[MetricId::Volga], &mut ctx)?
        .get(&MetricId::Volga)
        .expect("volga");

    let bump = 0.01;
    let vol_surface_id = CurveId::new("CL-VOL");
    let make_bump = |value| MarketBump::VolSurface {
        id: vol_surface_id.clone(),
        spec: BumpSpec {
            bump_type: BumpType::Parallel,
            mode: BumpMode::Additive,
            units: BumpUnits::Fraction,
            value,
        },
    };
    let pv_up = option
        .value(&market.bump([make_bump(bump)])?, as_of)?
        .amount();
    let pv_dn = option
        .value(&market.bump([make_bump(-bump)])?, as_of)?
        .amount();
    let expected = pv_up - 2.0 * pv.amount() + pv_dn;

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
    let price_curve = flat_price_curve("CL-FWD", as_of, 100.0, 2.0);
    let vol_surface = flat_vol_surface("CL-VOL", &[1.0], &[80.0, 100.0, 120.0], 0.20);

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
        .build()
        .expect("should build");

    // Compute Greeks via registry
    let pv = option.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(option.clone()),
        Arc::new(market.clone()),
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

    // Now compute reference gamma/vanna by explicitly bumping the PriceCurve
    // This validates that the Greeks implementation bumps PriceCurve, not spot
    let bump_fraction = 0.01; // Default spot_bump_decimal
    let vol_bump = 0.01; // Default vol_bump_decimal
    let forward_price = option.forward_price(&market, as_of)?;
    let bump_size = forward_price * bump_fraction;

    // Reference gamma: bump PriceCurve up/down and use central FD
    let forward_curve_id = CurveId::new("CL-FWD");
    let bump_up = MarketBump::PriceCurve {
        id: forward_curve_id.clone(),
        spec: BumpSpec {
            bump_type: BumpType::Parallel,
            mode: BumpMode::Multiplicative,
            units: BumpUnits::Percent,
            value: bump_fraction * 100.0,
        },
    };
    let bump_down = MarketBump::PriceCurve {
        id: forward_curve_id,
        spec: BumpSpec {
            bump_type: BumpType::Parallel,
            mode: BumpMode::Multiplicative,
            units: BumpUnits::Percent,
            value: -bump_fraction * 100.0,
        },
    };

    let market_up = market.bump([bump_up])?;
    let market_down = market.bump([bump_down])?;

    let pv_base = option.value(&market, as_of)?.amount();
    let pv_up = option.value(&market_up, as_of)?.amount();
    let pv_down = option.value(&market_down, as_of)?.amount();

    let ref_gamma = (pv_up - 2.0 * pv_base + pv_down) / (bump_size * bump_size);

    // Reference vanna: mixed FD bumping PriceCurve and vol
    // Use direct bump API for vol surface (additive absolute bump)
    let vol_surface_id = CurveId::new("CL-VOL");
    let vol_bump_up = MarketBump::VolSurface {
        id: vol_surface_id.clone(),
        spec: BumpSpec {
            bump_type: BumpType::Parallel,
            mode: BumpMode::Additive,
            units: BumpUnits::Fraction, // Absolute vol points
            value: vol_bump,
        },
    };
    let vol_bump_down = MarketBump::VolSurface {
        id: vol_surface_id,
        spec: BumpSpec {
            bump_type: BumpType::Parallel,
            mode: BumpMode::Additive,
            units: BumpUnits::Fraction,
            value: -vol_bump,
        },
    };

    let market_up_vol_up = market_up.bump([vol_bump_up.clone()])?;
    let market_up_vol_down = market_up.bump([vol_bump_down.clone()])?;
    let market_down_vol_up = market_down.bump([vol_bump_up])?;
    let market_down_vol_down = market_down.bump([vol_bump_down])?;

    let pv_up_up = option.value(&market_up_vol_up, as_of)?.amount();
    let pv_up_down = option.value(&market_up_vol_down, as_of)?.amount();
    let pv_down_up = option.value(&market_down_vol_up, as_of)?.amount();
    let pv_down_down = option.value(&market_down_vol_down, as_of)?.amount();

    // Vanna is reported per **vol point** on the σ axis (consistent with
    // Vega), so the vol-axis width is the bump expressed in vol points.
    let ref_vanna =
        (pv_up_up - pv_up_down - pv_down_up + pv_down_down) / (4.0 * bump_size * vol_bump * 100.0);

    // Validate that computed analytical Greeks match central FD within O(bump^2) tolerance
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
    let forward_curve = flat_price_curve("CL-FWD", as_of, 100.0, 2.0);
    let vol_surface = flat_vol_surface("CL-VOL", &[1.0], &[80.0, 100.0, 120.0], 0.20);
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
    for kind in [OptionType::Call, OptionType::Put] {
        for f in [80.0, 100.0, 120.0] {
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
                    .clone()
                    .insert(flat_price_curve("CL-FWD", as_of, f, 2.0))
                    .expect("insert market curve");
                let request = finstack_quant_valuations::instruments::OptionGreeksRequest {
                    greek: finstack_quant_valuations::instruments::OptionGreekKind::Delta,
                    base_pv: None,
                    bumps: GreekBumps::default(),
                };
                let greeks = option.option_greeks(&market, as_of, &request)?;
                assert!(greeks.delta.is_none() && greeks.gamma.is_none() && greeks.vega.is_none());
                let df = market
                    .get_discount("USD-OIS")?
                    .df_between_dates(as_of, option.expiry)?;
                let intrinsic_delta = match kind {
                    OptionType::Call => f64::from(f > option.strike),
                    OptionType::Put => -f64::from(f < option.strike),
                };
                let intrinsic = match kind {
                    OptionType::Call => (f - option.strike).max(0.0),
                    OptionType::Put => (option.strike - f).max(0.0),
                };
                let scale = df * option.quantity * option.multiplier;
                assert!((option.value(&market, as_of)?.amount() - intrinsic * scale).abs() < 1e-8);
                if f != option.strike {
                    let mut up = option.clone();
                    let mut down = option.clone();
                    let (up_market, down_market) = if explicit_quote {
                        up.quoted_forward = Some(f + 0.001);
                        down.quoted_forward = Some(f - 0.001);
                        (market.clone(), market.clone())
                    } else {
                        (
                            base_market
                                .clone()
                                .insert(flat_price_curve("CL-FWD", as_of, f + 0.001, 2.0))
                                .expect("insert market curve"),
                            base_market
                                .clone()
                                .insert(flat_price_curve("CL-FWD", as_of, f - 0.001, 2.0))
                                .expect("insert market curve"),
                        )
                    };
                    let fd = (up.value(&up_market, as_of)?.amount()
                        - down.value(&down_market, as_of)?.amount())
                        / 0.002;
                    assert!((intrinsic_delta * scale - fd).abs() < 1e-5);
                    option
                        .instrument_pricing_overrides
                        .market_quotes
                        .implied_volatility = Some(1e-10);
                    // Unit gamma and vega underflow at this volatility. Check
                    // the limiting delta independently from live price changes.
                    assert!(option.option_greeks(&market, as_of, &request).is_err());
                    for bumped in [&mut up, &mut down] {
                        bumped
                            .instrument_pricing_overrides
                            .market_quotes
                            .implied_volatility = Some(1e-10);
                    }
                    let slope = (up.value(&up_market, as_of)?.amount()
                        - down.value(&down_market, as_of)?.amount())
                        / 0.002;
                    assert!((slope - fd).abs() < 1e-5);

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
                    assert!((limit - fd).abs() < 1e-5);
                }
            }
        }
    }
    Ok(())
}

#[test]
fn resolved_delivery_greeks_are_independent_of_selected_optional_model() {
    use finstack_quant_valuations::instruments::PricingOptions;
    use finstack_quant_valuations::instruments::commodity::commodity_spot_option::CommoditySpotOptionExercise;
    use finstack_quant_valuations::pricer::ModelKey;
    let (mut option, market, as_of) = atm_commodity_spot_option(OptionType::Call);
    let delivery = as_of + time::Duration::days(10);
    option.exercise_style = ExerciseStyle::American;
    option.exercise = Some(CommoditySpotOptionExercise {
        date: as_of,
        spot: 110.0,
        settlement_date: delivery,
        exercised: true,
    });
    for settlement in [SettlementType::Cash, SettlementType::Physical] {
        option.settlement = settlement;
        let expected_delta = if settlement == SettlementType::Physical {
            market
                .get_discount("USD-OIS")
                .unwrap()
                .df_between_dates(as_of, delivery)
                .unwrap()
                * option.quantity
                * option.multiplier
        } else {
            0.0
        };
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
            assert!((result.measures[&MetricId::Delta] - expected_delta).abs() < 1e-10);
            assert_eq!(result.measures[&MetricId::Gamma], 0.0);
            assert_eq!(result.measures[&MetricId::Vega], 0.0);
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
        .insert(flat_price_curve("CL-FWD", as_of, 90.0, 2.0))
        .expect("insert market curve");
    let df = market
        .get_discount("USD-OIS")
        .unwrap()
        .df_between_dates(as_of, delivery)
        .unwrap();
    let expected_pv = 25.0 * cash.quantity * cash.multiplier * df;
    let expected_delta = -0.5 * cash.quantity * cash.multiplier * df;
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
            .insert(flat_price_curve("CL-FWD", as_of, 91.0, 2.0))
            .expect("insert market curve");
        let bumped_value = instrument.value(&bumped, as_of).unwrap().amount();
        assert!(
            (bumped_value - value - expected_delta).abs() < 1e-10 * expected_delta.abs().max(1.0)
        );
        assert_eq!(
            instrument
                .value(market, delivery + time::Duration::days(1))
                .unwrap()
                .amount(),
            0.0
        );
    }
}
