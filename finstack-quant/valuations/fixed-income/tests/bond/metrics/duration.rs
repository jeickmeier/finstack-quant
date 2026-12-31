//! Duration calculator tests (Macaulay and Modified).

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::{
    Bond, CallPut, CallPutSchedule, ProtectionWindow, ReturnFloorSpec,
};
use time::macros::date;

#[test]
fn test_duration_zero_coupon() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let mut bond = Bond::fixed(
        "DUR1",
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.0).expect("valid rate fixture"),
        as_of,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(70.0);

    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.70)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DurationMac],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let mac_dur = *result.get_measures().get("duration_mac").unwrap();
    assert!((mac_dur - 5.0).abs() < 0.01); // Zero coupon duration ≈ maturity (day count convention may give ~5.003)
}

#[test]
fn test_yield_duration_convexity_act_act_isma() {
    // ACT/ACT (ICMA) bonds (UK gilts, TIPS convention) must support the full
    // yield/duration/convexity path. Regression: these calculators used a
    // default DayCountContext and errored with MissingFrequencyForActActIsma.
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;

    let as_of = date!(2025 - 01 - 15);
    let maturity = date!(2030 - 01 - 15);
    let mut bond = Bond::fixed(
        "DUR-ISMA",
        Money::new(100.0, Currency::GBP).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture"),
        as_of,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "GBP-OIS",
    )
    .unwrap();
    if let CashflowSpec::Fixed(spec) = &mut bond.cashflow_spec {
        spec.schedule
            .update(|input| input.day_count = DayCount::ActActIsma)
            .expect("valid schedule update");
        spec.schedule
            .update(|input| {
                input.business_day_convention =
                    finstack_quant_core::dates::BusinessDayConvention::Unadjusted
            })
            .expect("valid adjustment");
        spec.schedule
            .update(|input| input.calendar_id = Some("weekends_only".into()))
            .expect("valid schedule update");
    }
    bond.settlement_convention = None;
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.0);

    let curve = DiscountCurve::builder("GBP-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.6376281516217733)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::DurationMac, MetricId::Convexity],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("ActActIsma yield/duration/convexity metrics must succeed");

    let ytm = *res.get_measures().get("ytm").unwrap();
    let d_mac = *res.get_measures().get("duration_mac").unwrap();
    let convexity = *res.get_measures().get("convexity").unwrap();
    assert!(ytm > 0.0 && ytm < 0.15, "unreasonable YTM {ytm}");
    assert!(d_mac > 1.0 && d_mac < 5.5, "unreasonable duration {d_mac}");
    assert!(convexity > 0.0, "convexity should be positive: {convexity}");
}

#[test]
fn test_modified_duration_matches_macaulay_over_yield() {
    // For a simple fixed bond, Duration_mod ≈ Duration_mac / (1 + y/m)
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let bond = Bond::fixed(
        "DUR2",
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture"),
        as_of,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();

    // Flat 5% curve
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (10.0, 0.6065306597126334)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::DurationMac, MetricId::DurationMod],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytm = *res.get_measures().get("ytm").unwrap();
    let d_mac = *res.get_measures().get("duration_mac").unwrap();
    let d_mod = *res.get_measures().get("duration_mod").unwrap();

    // QuantLib ACT/360 discounting to Jan 2 settlement with US settlement
    // holidays and modified following payments gives USD 103.76582988765261.
    // Street yield and duration use the unadjusted semiannual 30/360 dates.
    assert!((ytm - 0.051396876275692886).abs() < 1e-4, "{ytm}");
    assert!((d_mac - 4.403502950296898).abs() < 1e-4, "{d_mac}");
    assert!((d_mod - 4.293175056687664).abs() < 1e-4, "{d_mod}");
}

#[test]
fn test_convexity_matches_semiannual_reference() {
    // Independent 30/360 cashflow moments for the USNY payment schedule.
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let bond = Bond::fixed(
        "CONV1",
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.6)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::Convexity],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytm = *res.get_measures().get("ytm").unwrap();
    let conv_closed = *res.get_measures().get("convexity").unwrap();

    assert!((ytm - 0.05176516368445106).abs() < 1e-4, "{ytm}");
    assert!(
        (conv_closed - 0.22532816603873498).abs() < 1e-4,
        "{conv_closed}"
    );
}

fn callable_risk_bond(as_of: finstack_quant_core::dates::Date) -> Bond {
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    let mut bond = Bond::fixed(
        "CALLABLE-RISK",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        date!(2032 - 01 - 01),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 01),
            end: date!(2028 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_quoted_clean_price_pct(105.0)
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03);
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond
}

fn callable_risk_market(
    as_of: finstack_quant_core::dates::Date,
) -> finstack_quant_core::market_data::context::MarketContext {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (7.0, 0.78)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

fn floor_only_risk_bond(as_of: finstack_quant_core::dates::Date) -> Bond {
    let mut bond = callable_risk_bond(as_of);
    bond.id = "FLOOR-ONLY-RISK".into();
    bond.call_put = None;
    bond.return_floor = Some(
        ReturnFloorSpec::moic(1.0).window(ProtectionWindow::Between {
            start: date!(2028 - 01 - 01),
            end: date!(2028 - 01 - 02),
        }),
    );
    bond
}

#[test]
fn test_callable_quoted_bond_defaults_to_workout_risk_basis() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::BondRiskBasis;

    let as_of = date!(2025 - 01 - 01);
    let market = callable_risk_market(as_of);
    let price = |bond: &Bond| {
        bond.price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::DurationMod,
                MetricId::Convexity,
                MetricId::Dv01,
                MetricId::YieldDv01,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
    };

    let mut callable = callable_risk_bond(as_of);
    let mut bullet = callable.clone();
    bullet.call_put = None;

    let workout = price(&callable).expect("default callable risk metrics");
    let bullet_result = price(&bullet).expect("bullet risk metrics");
    for key in ["duration_mod", "convexity", "dv01", "yield_dv01"] {
        assert!(
            workout.get_measures()[key].is_finite(),
            "Non-finite workout {key}"
        );
        assert!(
            bullet_result.get_measures()[key].is_finite(),
            "Non-finite bullet {key}"
        );
    }
    assert!(
        workout.get_measures()["duration_mod"] < bullet_result.get_measures()["duration_mod"],
        "Workout duration {} should be shorter than bullet duration {}",
        workout.get_measures()["duration_mod"],
        bullet_result.get_measures()["duration_mod"]
    );

    callable.metric_pricing_overrides = callable
        .metric_pricing_overrides
        .with_bond_risk_basis(BondRiskBasis::CallableOas);
    let oas = price(&callable).expect("callable OAS risk metrics");
    assert!(
        (oas.get_measures()["duration_mod"] - workout.get_measures()["duration_mod"]).abs() > 1e-4,
        "Callable OAS duration should differ from workout duration"
    );
    assert!(
        (oas.get_measures()["dv01"] - workout.get_measures()["dv01"]).abs() > 1e-2,
        "Callable OAS DV01 should differ from workout DV01"
    );
}

#[test]
fn test_floor_only_bond_uses_workout_schedule_and_option_aware_risk() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::BondRiskBasis;

    let as_of = date!(2025 - 01 - 01);
    let floor = floor_only_risk_bond(as_of);
    let market = callable_risk_market(as_of);
    let workout = floor
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::Ytm,
                MetricId::Ytw,
                MetricId::DurationMac,
                MetricId::DurationMod,
                MetricId::Convexity,
                MetricId::Dv01,
                MetricId::YieldDv01,
                MetricId::EmbeddedOptionValue,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("floor-only workout risk metrics should compute");

    // Jan 2, 2025 quote to Jan 1, 2028 workout at par plus accrued.
    let expected_workout_mod = 2.7804625309673003;
    assert!(
        (workout.get_measures()["duration_mac"] - 2.8254476543625056).abs() < 1e-10,
        "{:?}",
        workout.get_measures()
    );
    assert!(
        (workout.get_measures()["ytm"] - workout.get_measures()["ytw"]).abs() > 1.0e-3,
        "floor-generated workout must differ from maturity for this premium bond"
    );
    assert!(
        (workout.get_measures()["duration_mod"] - expected_workout_mod).abs() < 1.0e-10,
        "floor-only duration must use the floor-generated workout yield"
    );
    assert!(
        (workout.get_measures()["dv01"] - workout.get_measures()["yield_dv01"]).abs() < 1.0e-8,
        "floor-only Workout DV01 must use the option-aware yield basis"
    );
    assert!(
        workout.get_measures()["embedded_option_value"].abs() > 1.0e-6,
        "floor-only EOV must not collapse to zero"
    );

    let mut callable_oas = floor;
    callable_oas.metric_pricing_overrides = callable_oas
        .metric_pricing_overrides
        .with_bond_risk_basis(BondRiskBasis::CallableOas);
    let option_aware = callable_oas
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DurationMod, MetricId::Convexity, MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("floor-only callable-OAS risk metrics should compute");
    assert!(
        (option_aware.get_measures()["dv01"] - workout.get_measures()["dv01"]).abs() > 1.0e-6,
        "CallableOas DV01 must differ from Workout yield DV01"
    );
    assert!(
        (option_aware.get_measures()["duration_mod"] - workout.get_measures()["duration_mod"])
            .abs()
            > 1.0e-4,
        "CallableOas duration must use floor optionality"
    );
    assert!(
        (option_aware.get_measures()["convexity"] - workout.get_measures()["convexity"]).abs()
            > 1.0e-4,
        "CallableOas convexity must use floor optionality"
    );
}

/// On the default Workout basis, a callable bond without a market quote uses
/// yield-basis DV01 matching `YieldDv01`; switching to `CallableOas` uses the
/// selected option-aware model curve bump.
#[test]
fn test_callable_no_quote_dv01_respects_risk_basis() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::BondRiskBasis;

    let as_of = date!(2025 - 01 - 01);

    let mut callable = Bond::fixed(
        "CALLABLE-NOQUOTE",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        date!(2032 - 01 - 01),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    callable
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.01);
    callable
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 01),
            end: date!(2028 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    // Deliberately NO price quote: exercise the no-price-driver branch.

    let market = callable_risk_market(as_of);

    let workout = callable
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::YieldDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("callable no-quote default-basis risk metrics should compute");
    assert!(
        (workout.get_measures()["dv01"] - workout.get_measures()["yield_dv01"]).abs() < 1e-8,
        "default Workout callable DV01 must match yield_dv01: {} vs {}",
        workout.get_measures()["dv01"],
        workout.get_measures()["yield_dv01"]
    );
    assert!(workout.get_measures()["dv01"] < 0.0);

    let mut oas_callable = callable.clone();
    oas_callable.metric_pricing_overrides = oas_callable
        .metric_pricing_overrides
        .with_bond_risk_basis(BondRiskBasis::CallableOas);
    let result = oas_callable
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("callable direct risk");

    let dv01 = result.get_measures()["dv01"];
    // The two bases are different calculations: the option-aware curve risk
    // must not collapse onto the workout yield risk reported above.
    assert_ne!(
        dv01,
        workout.get_measures()["dv01"],
        "CallableOas DV01 must differ from the default Workout DV01"
    );
    // The unquoted callable must route to the general parallel curve risk
    // calculation and preserve optionality.
    use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
        Dv01CalculatorConfig, UnifiedDv01Calculator,
    };
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;
    let mut context = MetricContext::new(
        Arc::new(callable),
        Arc::new(market),
        as_of,
        result.value,
        MetricContext::default_config(),
    );
    let expected = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined())
        .calculate(&mut context)
        .unwrap();
    assert!(expected < 0.0);
    assert!((dv01 - expected).abs() < 1e-8, "{dv01} vs {expected}");
}

#[test]
fn test_callable_workout_duration_uses_workout_yield_denominator() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

    let as_of = date!(2025 - 01 - 01);
    let mut callable = callable_risk_bond(as_of);
    callable.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_quoted_clean_price_pct(115.0)
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03);
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    let market = callable_risk_market(as_of);

    let result = callable
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::Ytm,
                MetricId::Ytw,
                MetricId::DurationMac,
                MetricId::DurationMod,
                MetricId::YieldDv01,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("callable quoted bond workout metrics should compute");

    let ytm = result.get_measures()["ytm"];
    let ytw = result.get_measures()["ytw"];
    let duration_mac = result.get_measures()["duration_mac"];
    let duration_mod = result.get_measures()["duration_mod"];
    let yield_dv01 = result.get_measures()["yield_dv01"];
    // T+1 dirty price of 115.01388889 per 100 and the 2028 call.
    let expected_workout_mod = 2.8344922538034076;
    assert!(
        (duration_mac - 2.8344318702096767).abs() < 1e-10,
        "{:?}",
        result.get_measures()
    );
    assert!((ytw - (-0.000042606285940493246)).abs() < 1e-10);

    assert!(
        (ytm - ytw).abs() > 1e-3,
        "premium callable test must distinguish YTM from YTW: ytm={ytm}, ytw={ytw}"
    );
    assert!(
        (duration_mod - expected_workout_mod).abs() < 1e-10,
        "Workout duration_mod must use YTW denominator: got {duration_mod}, expected {expected_workout_mod}"
    );
    let expected_yield_dv01 = -326.0059771353614;
    assert!(
        (yield_dv01 - expected_yield_dv01).abs() < 0.10,
        "YieldDv01 must use workout dirty quote and workout duration: got {yield_dv01}, expected {expected_yield_dv01}"
    );
}
