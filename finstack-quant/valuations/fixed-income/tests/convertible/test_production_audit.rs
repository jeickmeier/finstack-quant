//! Independent convertible exercise, source-resolution and metric contracts.

use super::fixtures::{create_floating_convertible, create_standard_convertible, with_tree_steps};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve, HazardCurve};
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::ConversionPolicy;
use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};
use finstack_quant_valuations_fixed_income::convertible::price_convertible_bond;
use time::macros::date;

fn market(as_of: Date, rate: f64, spot: f64, vol: f64) -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::from_zero_rates(
                "USD-OIS",
                as_of,
                &[(5.0, rate), (10.0, rate)],
                finstack_quant_core::math::Compounding::Continuous,
                DayCount::Act365F,
                finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            )
            .expect("discount"),
        )
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(spot).expect("valid scalar"))
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(vol).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        )
}

#[test]
fn production_convertible_clean_call_includes_accrued() {
    let as_of = date!(2025 - 04 - 01);
    let mut bond = create_standard_convertible();
    bond.maturity = date!(2026 - 01 - 01);
    bond.conversion.ratio = Some(0.001);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: as_of,
            end: as_of + time::Duration::days(1),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    // USD 1,000 clean plus 90 ACT/365F days at 5%.
    let expected = 1_012.328_767_123_287_7;
    let actual = price_convertible_bond(&bond, &market(as_of, 0.0, 1.0, 0.2), as_of)
        .expect("callable value")
        .amount();
    assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
}

#[test]
fn production_convertible_clean_put_includes_accrued() {
    let as_of = date!(2025 - 04 - 01);
    let mut bond = create_standard_convertible();
    bond.maturity = date!(2026 - 01 - 01);
    bond.conversion.ratio = Some(0.001);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![],
        puts: vec![CallPut {
            start: as_of,
            end: as_of + time::Duration::days(1),
            price_pct_of_par: 120.0,
            make_whole: None,
        }],
    });
    // With zero discount the holder waits until April 2, the final
    // exercise date. USD 1,200 clean plus 91 ACT/365F days at 5%.
    let expected = 1_212.465_753_424_657_6;
    let actual = price_convertible_bond(&bond, &market(as_of, 0.0, 1.0, 0.2), as_of)
        .expect("puttable value")
        .amount();
    assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
}

#[test]
fn production_convertible_discrete_call_on_valuation_date_is_exercisable() {
    let as_of = date!(2025 - 04 - 01);
    let mut bond = create_standard_convertible();
    bond.maturity = date!(2026 - 01 - 01);
    bond.conversion.ratio = Some(0.001);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: as_of,
            end: as_of,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    let actual = bond
        .value(&market(as_of, 0.0, 1.0, 0.2), as_of)
        .expect("discrete exercise")
        .amount();
    assert!((actual - 1_012.328_767_123_287_7).abs() < 1e-8);
}

#[test]
fn production_convertible_coupon_date_call_does_not_duplicate_coupon() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = create_standard_convertible();
    bond.maturity = date!(2026 - 01 - 01);
    bond.conversion.ratio = Some(0.001);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2025 - 07 - 01),
            end: date!(2025 - 07 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    // USD 1,000 and a single coupon for 181 actual or 180 bond-basis days.
    for (day_count, expected) in [
        (DayCount::Act365F, 1_024.794_520_547_945_2),
        (DayCount::Thirty360, 1_025.0),
    ] {
        let finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(coupon) =
            &mut bond.cashflow_spec
        else {
            panic!("fixed coupon");
        };
        coupon
            .schedule
            .update(|input| input.day_count = day_count)
            .expect("valid schedule update");
        let actual = price_convertible_bond(
            &with_tree_steps(&bond, 365),
            &market(as_of, 0.0, 1.0, 0.2),
            as_of,
        )
        .expect("coupon-date exercise")
        .amount();
        assert!((actual - expected).abs() < 1e-8, "{day_count:?}: {actual}");
    }
}

#[test]
fn production_convertible_make_whole_reference_and_floor_pay_accrued_once() {
    use finstack_quant_valuations_fixed_income::bond::MakeWholeSpec;
    let as_of = date!(2025 - 04 - 01);
    let mut bond = create_standard_convertible();
    bond.maturity = date!(2026 - 01 - 01);
    bond.conversion.ratio = Some(0.001);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: as_of,
            end: as_of,
            price_pct_of_par: 100.0,
            make_whole: Some(MakeWholeSpec {
                reference_curve_id: "REFERENCE".into(),
                spread_bp: 0.0,
            }),
        }],
        puts: vec![],
    });
    for (reference_df, expected) in [
        (1.0, 1050.0),
        (0.548_811_636_094_026_4, 1_012.328_767_123_287_7),
    ] {
        let ctx = market(as_of, 0.0, 1.0, 0.2)
            .insert(
                DiscountCurve::builder("REFERENCE")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (2.0, reference_df)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("reference discount"),
            )
            .expect("insert market curve");
        let actual = bond.value(&ctx, as_of).expect("make-whole call").amount();
        assert!(
            (actual - expected).abs() < 1e-8,
            "reference DF {reference_df}: {actual} vs {expected}"
        );
    }
}

#[test]
fn production_convertible_volatility_override_drives_price_and_greeks() {
    let as_of = date!(2025 - 01 - 01);
    let bond = create_standard_convertible();
    let mut overridden = bond.clone();
    overridden
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.4);
    let reference_market = market(as_of, 0.03, 90.0, 0.4);
    let inactive_market = market(as_of, 0.03, 90.0, 0.1);
    let reference = bond
        .greeks(&reference_market, as_of)
        .expect("reference Greeks");
    let actual = overridden
        .greeks(&inactive_market, as_of)
        .expect("override Greeks");
    assert!((actual.price - reference.price).abs() < 1e-9);
    assert!((actual.vega - reference.vega).abs() < 1e-9);
    assert!(actual.vega > 0.0);
}

#[test]
fn production_convertible_cross_gamma_follows_scalar_and_override_volatility() {
    let as_of = date!(2025 - 01 - 01);
    let bond = create_standard_convertible();
    // Independent NumPy CRR calculation, 1,826 daily ACT/365F steps with
    // Euler-Maclaurin correction at exercise crossings. USD per 1% spot
    // and 1 vol point at 90 spot, 40% vol, 3% rate, no dividends.
    let expected = 0.031_757_714_625_769_04;
    for use_override in [false, true] {
        let mut trial = bond.clone();
        if use_override {
            trial
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(0.4);
        }
        let ctx = market(as_of, 0.03, 90.0, if use_override { 0.1 } else { 0.4 });
        let result = trial
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::CrossGammaSpotVol],
                PricingOptions::default(),
            )
            .expect("cross gamma");
        let actual = result.get_measures()["cross_gamma_spot_vol"];
        assert!(
            (actual - expected).abs() < 1e-8,
            "override={use_override}: {actual} vs {expected}"
        );
    }
}

#[test]
fn production_convertible_cross_credit_requires_replayable_issuer_curve() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = create_standard_convertible();
    bond.credit_curve_id = Some("CREDIT".into());
    bond.recovery_rate = Some(0.4);
    let market = market(as_of, 0.03, 90.0, 0.4)
        .insert(
            HazardCurve::flat(
                "CREDIT",
                as_of,
                0.05,
                0.4,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .unwrap(),
        )
        .expect("insert market curve");
    let error = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::CrossGammaCreditVol],
            PricingOptions::default(),
        )
        .unwrap_err();
    assert!(error.to_string().contains("lossless calibration recipe"));
}

#[test]
fn production_convertible_surface_uses_conversion_strike() {
    let as_of = date!(2025 - 01 - 01);
    let bond = create_standard_convertible();
    let reference = market(as_of, 0.03, 80.0, 0.4);
    let surface = MarketContext::new()
        .insert(
            reference
                .get_discount("USD-OIS")
                .expect("discount")
                .as_ref()
                .clone(),
        )
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(80.0).expect("valid scalar"))
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        )
        .insert_surface(
            VolSurface::builder("AAPL-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[1.0, 6.0])
                .secondary_values(&[80.0, 100.0])
                .row(&[0.1, 0.4])
                .row(&[0.1, 0.4])
                .build()
                .expect("smile"),
        );
    let expected = bond
        .value(&reference, as_of)
        .expect("scalar price")
        .amount();
    let actual = bond.value(&surface, as_of).expect("surface price").amount();
    assert!((actual - expected).abs() < 1e-9, "{actual} vs {expected}");
}

fn quarterly_projection(base: Date, knots: &[(f64, f64)]) -> ForwardCurve {
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::quarterly())
        .knots(knots.iter().copied())
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("forward")
}

#[test]
fn production_convertible_floating_coupons_use_the_forward_curve() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = create_floating_convertible();
    let finstack_quant_valuations_fixed_income::bond::CashflowSpec::Floating(floating) =
        &mut bond.cashflow_spec
    else {
        panic!("floating coupon");
    };
    floating.rate_spec.reset_lag_days = 0;
    let ctx = market(as_of, 0.0, 0.001, 0.2)
        // Quarterly simple 4% projections, ACT/360, Jan 1 to Jan 1.
        .insert(quarterly_projection(
            as_of,
            &[
                (0.0, 1.0),
                (0.25, 0.990_099_009_900_990_1),
                (0.502_777_777_777_777_8, 0.980_188_217_919_800_9),
                (0.758_333_333_333_333_3, 0.970_269_903_352_200_8),
                (1.013_888_888_888_888_8, 0.960_451_950_084_668_7),
            ],
        ))
        .expect("insert market curve");
    // Log-linear projection across quarter-length pillars. The Jan 2 and Apr 1
    // fixings cover Jan 6–Apr 7 and Apr 3–Jul 3 respectively. The last deposit
    // runs Oct 3–Jan 5, two days longer than the coupon it sets.
    let expected = 1_040.557_192_511_097_4;
    let actual = bond
        .value(&ctx, as_of)
        .expect("project floating coupons")
        .amount();
    assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
}

#[test]
fn production_convertible_seasoned_floater_uses_fixings_and_current_accrual() {
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    let as_of = date!(2025 - 04 - 02);
    let mut bond = create_floating_convertible();
    let finstack_quant_valuations_fixed_income::bond::CashflowSpec::Floating(floating) =
        &mut bond.cashflow_spec
    else {
        panic!("floating coupon");
    };
    floating.rate_spec.reset_lag_days = 0;
    let ctx = market(as_of, 0.0, 0.001, 0.2)
        // Quarterly simple 7% projections, ACT/360, Apr 2 to Jan 1.
        .insert(quarterly_projection(
            as_of,
            &[
                (0.0, 1.0),
                (0.25, 0.982_800_982_800_982_7),
                (0.505_555_555_555_555_5, 0.965_528_746_338_701_6),
                (0.761_111_111_111_111_1, 0.948_560_060_806_496_5),
            ],
        ))
        .expect("insert market curve");
    assert!(
        bond.value(&ctx, as_of).is_err(),
        "past fixings must be supplied"
    );
    let ctx = ctx.insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![(date!(2025 - 01 - 02), 0.03), (date!(2025 - 04 - 01), 0.05)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixings"),
    );
    let result = bond
        .price_with_metrics(&ctx, as_of, &[MetricId::Accrued], PricingOptions::default())
        .expect("seasoned floater");
    // The July deposit and coupon both cover 92 days. The October fixing quotes
    // a 94-day deposit projected from the 92-day terminal pillar.
    let expected = 1_048.420_124_948_715_7;
    assert!(
        (result.value.amount() - expected).abs() < 1e-8,
        "{} vs {expected}",
        result.value.amount()
    );
    assert!((result.get_measures()["accrued"] - 0.138_888_888_888_888_9).abs() < 1e-10);
}

#[test]
fn production_convertible_bond_floor_uses_fractional_recovery_of_principal() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = create_standard_convertible();
    bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
        0.0,
        finstack_quant_core::dates::Tenor::semi_annual(),
        finstack_quant_core::dates::DayCount::Thirty360,
    )
    .expect("valid zero coupon");
    bond.maturity = as_of + time::Duration::days(198);
    bond.credit_curve_id = Some("CREDIT".into());
    bond.recovery_rate = Some(0.4);
    bond.metric_pricing_overrides = bond.metric_pricing_overrides.with_rate_bump_bp(1.0);
    // 5% hazard over the 3% risk-free curve: the zero-recovery risky rate is 8%.
    let ctx = market(as_of, 0.03, 0.001, 0.2)
        .insert(
            HazardCurve::flat(
                "CREDIT",
                as_of,
                0.05,
                0.0,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("issuer hazard"),
        )
        .expect("insert market curve");
    let result = bond
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::BondFloor, MetricId::Dv01],
            PricingOptions::default(),
        )
        .expect("floor metric");
    // Analytical surviving redemption plus continuous 40% recovery
    // over 198 ACT/365F days. DV01 is USD per symmetric 1 bp rate move.
    let expected = 968.148_194_126_877_5;
    assert!((result.value.amount() - expected).abs() < 1e-8);
    assert!((result.get_measures()["bond_floor"] - expected).abs() < 1e-8);
    let expected_dv01 = -0.052_228_665_925_724_73;
    assert!(
        (result.get_measures()["dv01"] - expected_dv01).abs() < 1e-8,
        "full parallel rate risk {} vs {expected_dv01}",
        result.get_measures()["dv01"]
    );
}

#[test]
fn production_convertible_credit_curve_is_a_hazard_dependency() {
    let mut bond = create_standard_convertible();
    bond.credit_curve_id = Some("CREDIT".into());
    bond.recovery_rate = Some(0.4);
    let deps = bond.market_dependencies().expect("dependencies");
    assert!(
        deps.curves
            .credit_curves
            .iter()
            .any(|id| id.as_str() == "CREDIT")
    );
    assert!(
        !deps
            .curves
            .discount_curves
            .iter()
            .any(|id| id.as_str() == "CREDIT")
    );
}

#[test]
fn production_convertible_mandatory_parity_uses_variable_delivery() {
    let mut bond = create_standard_convertible();
    bond.conversion.policy = ConversionPolicy::MandatoryVariable {
        conversion_date: bond.maturity,
        lower_conversion_price: 80.0,
        upper_conversion_price: 120.0,
    };
    for (spot, expected) in [(40.0, 0.5), (90.0, 1.0), (180.0, 1.5)] {
        let actual = bond
            .parity(&market(date!(2025 - 01 - 01), 0.03, spot, 0.2))
            .expect("parity");
        assert!(
            (actual - expected).abs() < 1e-12,
            "{spot}: {actual} vs {expected}"
        );
    }
}

#[test]
fn production_convertible_implied_vol_uses_a_valid_lattice_bracket() {
    let as_of = date!(2025 - 01 - 01);
    // Independent NumPy CRR quotes per 100 at 5% continuous, 1826 ACT/365F
    // days, 200 steps and Euler-Maclaurin terminal kink correction.
    for (volatility, clean) in [(0.1, 92.903_277_492_194_92), (0.8, 136.872_336_592_820_74)] {
        let mut bond = create_standard_convertible();
        bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Thirty360,
        )
        .expect("valid zero coupon");
        let ctx = market(as_of, 0.05, 90.0, volatility);
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(clean);
        let result = bond
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::ImpliedVol],
                PricingOptions::default(),
            )
            .expect("implied volatility with nonzero drift");
        assert!((result.get_measures()["implied_vol"] - volatility).abs() < 1e-6);
    }
}

#[test]
fn production_convertible_implied_vol_preserves_selected_engine() {
    use finstack_quant_valuations_core::pricer::ModelKey;

    let as_of = date!(2025 - 01 - 01);
    let mut bond = with_tree_steps(&create_standard_convertible(), 17);
    bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
        0.0,
        finstack_quant_core::dates::Tenor::semi_annual(),
        finstack_quant_core::dates::DayCount::Thirty360,
    )
    .expect("valid zero coupon");
    let ctx = market(as_of, 0.0, 90.0, 0.4)
        .insert(
            HazardCurve::flat("CREDIT", as_of, 0.04, 0.4, DayCount::Act365F)
                .expect("issuer hazard"),
        )
        .expect("insert hazard");
    // Independent 17-step CRR quotes per 100 at 40% volatility, 90 spot
    // and zero rates. With credit the TF cash-only spread is 2.4%, making
    // this case discriminate between the two registered production engines.
    for (model, clean) in [
        (ModelKey::Tree, 128.071_025_108_013_66),
        (ModelKey::TsiveriotisFernandes, 120.217_522_124_348_95),
    ] {
        if model == ModelKey::TsiveriotisFernandes {
            bond.credit_curve_id = Some("CREDIT".into());
            bond.recovery_rate = Some(0.4);
        }
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(clean);
        let result = bond
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::ImpliedVol],
                PricingOptions::default().with_model(model),
            )
            .expect("selected engine inversion");
        assert!(
            (result.get_measures()["implied_vol"] - 0.4).abs() < 1e-6,
            "inversion switched engines: {}",
            result.get_measures()["implied_vol"]
        );
    }
}

#[test]
fn production_convertible_implied_vol_is_independent_of_trade_scale() {
    let as_of = date!(2025 - 01 - 01);
    // Same independent 200-step CRR grid, 40% volatility and 100 strike.
    for (notional, ratio) in [
        (1_000.0, 10.0),
        (1_000_000.0, 10_000.0),
        (1_000_000_000.0, 10_000_000.0),
    ] {
        let mut bond = create_standard_convertible();
        bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Thirty360,
        )
        .expect("valid zero coupon");
        bond.notional = finstack_quant_core::money::Money::new(notional, bond.notional.currency())
            .expect("notional");
        bond.conversion.ratio = Some(ratio);
        let ctx = market(as_of, 0.05, 90.0, 0.4);
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(113.280_214_624_818_8);
        let result = bond
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::ImpliedVol],
                PricingOptions::default(),
            )
            .expect("scaled implied volatility");
        assert!((result.get_measures()["implied_vol"] - 0.4).abs() < 1e-6);
    }
}
