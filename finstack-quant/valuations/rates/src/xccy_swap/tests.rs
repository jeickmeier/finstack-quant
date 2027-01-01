use super::*;
use crate::FloatLegSpec;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::{
    Instrument, NotionalExchange, PayReceive, ResettingSide,
};
use rust_decimal::Decimal;
use time::Month;

fn no_fallback_swap() -> XccySwap {
    XccySwap::example().expect("example")
}

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid test date")
}

#[test]
fn good_friday_term_xccy_swap_uses_both_fixing_calendars() {
    let mut swap = XccySwap::example().expect("cross-currency swap");
    swap.leg1.leg.start = date(2024, Month::March, 29);
    swap.leg1.leg.end = date(2024, Month::June, 29);
    swap.leg2.leg.start = swap.leg1.leg.start;
    swap.leg2.leg.end = swap.leg1.leg.end;
    swap.leg1.leg.calendar_id = Some("usny".into());
    swap.leg1.leg.fixing_calendar_id = Some("gblo".into());
    swap.leg1.leg.business_day_convention = BusinessDayConvention::Following;
    swap.leg1.leg.day_count = DayCount::Act365F;
    swap.validate_invariants()
        .expect("named term fixing calendar");
    let periods = swap.leg_build_periods(&swap.leg1, "usny").expect("periods");
    // Good Friday is closed for publication; Easter Monday is closed in London.
    assert_eq!(periods[0].get_accrual_start(), date(2024, Month::March, 29));
    assert_eq!(
        periods[0].get_reset_date(),
        Some(date(2024, Month::April, 2))
    );
    let as_of = date(2024, Month::March, 27);
    let curve = ForwardCurve::flat("USD-SOFR-3M", as_of, 0.03, DayCount::Act365F)
        .expect("projection curve");
    // Apr 4 to Jul 5 index quote, ACT/360 on a 3% ACT/365F zero curve.
    let expected = 0.029701194500805057;
    let projection = swap
        .projected_leg_period(
            &swap.leg1,
            &crate::swap_legs::ResolvedProjectionCurve::Forward(std::sync::Arc::new(curve)),
            None,
            &periods[0],
            as_of,
            crate::xccy_swap::types::XccyPeriodProjectionArgs {
                published_today: false,
                end_is_termination_date: true,
                projected_fixings: None,
            },
        )
        .expect("term coupon");
    assert!((projection.rate - expected).abs() < 1e-12);
    assert_eq!(projection.year_fraction, 0.25205479452054796);
}

#[test]
fn xccy_swap_cashflow_provider_emits_multi_currency_flows() {
    let as_of = date(2025, Month::January, 1);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots(vec![(0.0, 1.0), (1.0, 0.95)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("usd curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .knots(vec![(0.0, 1.0), (1.0, 0.97)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("eur curve"),
        )
        .expect("insert market curve")
        .insert(
            ForwardCurve::flat(
                "USD-SOFR-3M",
                as_of,
                0.04,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("usd forward"),
        )
        .expect("insert market curve")
        .insert(
            ForwardCurve::flat(
                "EUR-EURIBOR-3M",
                as_of,
                0.03,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("eur forward"),
        )
        .expect("insert market curve");

    let start = date(2025, Month::January, 2);
    let end = date(2026, Month::January, 2);
    let swap = XccySwap::new(
        "XCCY-CF",
        XccySwapLeg {
            notional: Money::from((1_000_000_i64, Currency::USD)),
            side: PayReceive::Receive,
            leg: FloatLegSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: CurveId::new("USD-SOFR-3M"),
                discount_curve_id: CurveId::new("USD-OIS"),
                start,
                end,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                stub: StubKind::ShortFront,
                spread_bp: Decimal::ZERO,
                payment_lag_days: 0,
                calendar_id: Some("usny".into()),
                reset_lag_days: 0,
                compounding: Default::default(),
                fixing_calendar_id: None,
                end_of_month: false,
            },
        },
        XccySwapLeg {
            notional: Money::from((900_000_i64, Currency::EUR)),
            side: PayReceive::Pay,
            leg: FloatLegSpec {
                index_id: "EUR-EURIBOR-3M".into(),
                forward_curve_id: CurveId::new("EUR-EURIBOR-3M"),
                discount_curve_id: CurveId::new("EUR-OIS"),
                start,
                end,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                stub: StubKind::ShortFront,
                spread_bp: Decimal::ZERO,
                payment_lag_days: 0,
                calendar_id: Some("target2".into()),
                reset_lag_days: 0,
                compounding: Default::default(),
                fixing_calendar_id: None,
                end_of_month: false,
            },
        },
        NotionalExchange::InitialAndFinal,
        Currency::USD,
    );

    let flows = swap
        .get_settlements(&market, as_of, as_of, true)
        .expect("xccy contractual schedule should build");

    assert!(
        flows.len() >= 6,
        "xccy swap should emit principal and coupon flows"
    );
    assert!(
        flows
            .iter()
            .any(|(_, money)| money.currency() == Currency::USD)
    );
    assert!(
        flows
            .iter()
            .any(|(_, money)| money.currency() == Currency::EUR)
    );
}

#[test]
fn base_value_fails_loud_when_fx_matrix_is_missing() {
    // Reproduces the audit scenario: USD/EUR XCCY with EUR reporting,
    // market context has both curves but NO FxMatrix. Pre-flight
    // reachability must reject up front with a message naming the
    // instrument id and both leg currencies, NOT a generic NotFound
    // surfaced from inside the per-cashflow loop.
    let as_of = date(2025, Month::January, 1);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots(vec![(0.0, 1.0), (1.0, 0.95)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("usd curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .knots(vec![(0.0, 1.0), (1.0, 0.97)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("eur curve"),
        )
        .expect("insert market curve")
        .insert(
            ForwardCurve::flat(
                "USD-SOFR-3M",
                as_of,
                0.04,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("usd forward"),
        )
        .expect("insert market curve")
        .insert(
            ForwardCurve::flat(
                "EUR-EURIBOR-3M",
                as_of,
                0.03,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("eur forward"),
        )
        .expect("insert market curve");

    let start = date(2025, Month::January, 2);
    let end = date(2026, Month::January, 2);
    let swap = XccySwap::new(
        "XCCY-NOFX",
        XccySwapLeg {
            notional: Money::from((1_000_000_i64, Currency::USD)),
            side: PayReceive::Receive,
            leg: FloatLegSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: CurveId::new("USD-SOFR-3M"),
                discount_curve_id: CurveId::new("USD-OIS"),
                start,
                end,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                stub: StubKind::ShortFront,
                spread_bp: Decimal::ZERO,
                payment_lag_days: 0,
                calendar_id: Some("usny".into()),
                reset_lag_days: 0,
                compounding: Default::default(),
                fixing_calendar_id: None,
                end_of_month: false,
            },
        },
        XccySwapLeg {
            notional: Money::from((900_000_i64, Currency::EUR)),
            side: PayReceive::Pay,
            leg: FloatLegSpec {
                index_id: "EUR-EURIBOR-3M".into(),
                forward_curve_id: CurveId::new("EUR-EURIBOR-3M"),
                discount_curve_id: CurveId::new("EUR-OIS"),
                start,
                end,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                stub: StubKind::ShortFront,
                spread_bp: Decimal::ZERO,
                payment_lag_days: 0,
                calendar_id: Some("target2".into()),
                reset_lag_days: 0,
                compounding: Default::default(),
                fixing_calendar_id: None,
                end_of_month: false,
            },
        },
        NotionalExchange::InitialAndFinal,
        Currency::EUR, // reporting != either leg directly
    );

    let err = swap
        .base_value(&market, as_of)
        .expect_err("missing FxMatrix must be rejected pre-flight");
    let msg = format!("{err}");
    assert!(
        msg.contains("XCCY-NOFX"),
        "error must name the instrument id, got: {msg}"
    );
    assert!(
        msg.contains("fx_matrix") || msg.contains("FX path"),
        "error must explain that FX is required, got: {msg}"
    );
}

#[test]
// schema-rejection-test: leg-level allow_calendar_fallback moved to XccySwap.
fn xccy_leg_rejects_leg_level_allow_calendar_fallback() {
    let swap = XccySwap::example().expect("example");
    let mut json = serde_json::to_value(&swap.leg1).expect("serialize leg");
    json["allow_calendar_fallback"] = serde_json::Value::Bool(true);
    let err = serde_json::from_value::<XccySwapLeg>(json)
        .expect_err("leg-level allow_calendar_fallback must be rejected");
    assert!(err.to_string().contains("allow_calendar_fallback"), "{err}");
}

#[test]
fn resetting_side_fromstr_display_roundtrip() {
    use std::str::FromStr;
    for side in [ResettingSide::Leg1, ResettingSide::Leg2] {
        let s = side.to_string();
        let parsed = ResettingSide::from_str(&s).expect("roundtrip parse");
        assert_eq!(side, parsed, "roundtrip failed for {s}");
    }
    for noncanonical in ["leg_1", "Leg1", " leg1"] {
        assert!(ResettingSide::from_str(noncanonical).is_err());
    }
    assert!(ResettingSide::from_str("garbage").is_err());
}

#[test]
fn notional_exchange_serde_mtm_resetting_roundtrip() {
    let original = NotionalExchange::MtmResetting {
        resetting_side: ResettingSide::Leg1,
    };
    let json = serde_json::to_string(&original).expect("serialise");
    assert_eq!(json, r#"{"mtm_resetting":{"resetting_side":"leg1"}}"#);
    let parsed: NotionalExchange = serde_json::from_str(&json).expect("deserialise");
    assert_eq!(original, parsed);
}

#[test]
fn partition_legs_returns_constant_then_resetting() {
    let swap = XccySwap::example()
        .expect("example")
        .with_notional_exchange(NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg2, // EUR leg resets
        });
    let (constant, resetting) = swap
        .partition_legs(ResettingSide::Leg2)
        .expect("partition succeeds");
    assert_eq!(constant.notional.currency(), Currency::USD);
    assert_eq!(resetting.notional.currency(), Currency::EUR);

    // Symmetrically, when leg1 resets, leg2 (EUR) is constant.
    let (constant_l1, resetting_l1) = swap
        .partition_legs(ResettingSide::Leg1)
        .expect("partition succeeds");
    assert_eq!(constant_l1.notional.currency(), Currency::EUR);
    assert_eq!(resetting_l1.notional.currency(), Currency::USD);
}

#[test]
fn partition_legs_errors_when_legs_share_currency() {
    // Force both legs to USD to exercise the same-currency guard inside
    // `partition_legs`. `validate()` should also reject this shape, but this test
    // pins the guard at the helper level since `partition_legs` is the primary
    // contract used by Task 7's PV path.
    let mut swap = XccySwap::example().expect("example");
    swap.leg2.notional = finstack_quant_core::money::Money::from((1_i64, Currency::USD));

    let err = swap
        .partition_legs(ResettingSide::Leg2)
        .expect_err("same-currency legs must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("different currencies") && msg.contains("USD"),
        "expected currency-mismatch error mentioning USD; got: {msg}"
    );
}

#[test]
fn validate_rejects_mtm_reset_with_misaligned_leg_schedules() {
    use finstack_quant_core::money::Money;

    let start = Date::from_calendar_date(2025, time::Month::January, 2).expect("valid date");
    let end = Date::from_calendar_date(2030, time::Month::January, 2).expect("valid date");
    let start_off = Date::from_calendar_date(2025, time::Month::February, 3).expect("valid date");

    let leg1 = XccySwapLeg {
        notional: Money::from((9_200_000_i64, Currency::EUR)),
        side: PayReceive::Receive,
        leg: FloatLegSpec {
            index_id: "EUR-EURIBOR-3M".into(),
            forward_curve_id: CurveId::new("EUR-EURIBOR-3M"),
            discount_curve_id: CurveId::new("EUR-OIS"),
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            stub: StubKind::ShortFront,
            spread_bp: Decimal::ZERO,
            payment_lag_days: 0,
            calendar_id: Some("target2".into()),
            reset_lag_days: 0,
            compounding: Default::default(),
            fixing_calendar_id: None,
            end_of_month: false,
        },
    };
    let mut leg2 = leg1.clone();
    leg2.notional = Money::from((10_000_000_i64, Currency::USD));
    leg2.side = PayReceive::Pay;
    leg2.leg.calendar_id = Some("usny".into());
    leg2.leg.index_id = "USD-SOFR-3M".into();
    leg2.leg.forward_curve_id = CurveId::new("USD-SOFR-3M");
    leg2.leg.discount_curve_id = CurveId::new("USD-OIS");
    leg2.leg.start = start_off; // misaligned start

    let mut swap = XccySwap::new(
        "MTM-MISALIGNED",
        leg1,
        leg2,
        NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg1,
        },
        Currency::USD,
    );
    swap.mtm_reset_spec = Some(crate::xccy_swap::MtMFxResetSpec {
        fx_index_id: "FX-EUR-USD".into(),
        fixing_lag_days: 0,
        fx_value_lag_days: 0,
        payment_lag_days: 0,
        spot_value_lag_days: 0,
        fixing_calendar_id: None,
    });

    let err = swap
        .validate()
        .expect_err("misaligned schedules must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("MtmResetting") && msg.contains("schedule"),
        "expected MtM-reset schedule-alignment error, got: {msg}"
    );
}

#[test]
fn validate_accepts_mtm_reset_with_leg_specific_frequencies() {
    use finstack_quant_core::money::Money;

    let start = Date::from_calendar_date(2025, time::Month::January, 2).expect("valid date");
    let end = Date::from_calendar_date(2030, time::Month::January, 2).expect("valid date");

    let leg1 = XccySwapLeg {
        notional: Money::from((9_200_000_i64, Currency::EUR)),
        side: PayReceive::Receive,
        leg: FloatLegSpec {
            index_id: "EUR-EURIBOR-3M".into(),
            forward_curve_id: CurveId::new("EUR-EURIBOR-3M"),
            discount_curve_id: CurveId::new("EUR-OIS"),
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            stub: StubKind::ShortFront,
            spread_bp: Decimal::ZERO,
            payment_lag_days: 0,
            calendar_id: Some("target2".into()),
            reset_lag_days: 0,
            compounding: Default::default(),
            fixing_calendar_id: None,
            end_of_month: false,
        },
    };
    let mut leg2 = leg1.clone();
    leg2.notional = Money::from((10_000_000_i64, Currency::USD));
    leg2.side = PayReceive::Pay;
    leg2.leg.calendar_id = Some("usny".into());
    leg2.leg.index_id = "USD-SOFR-3M".into();
    leg2.leg.forward_curve_id = CurveId::new("USD-SOFR-3M");
    leg2.leg.discount_curve_id = CurveId::new("USD-OIS");
    leg2.leg.frequency = Tenor::semi_annual();

    let mut swap = XccySwap::new(
        "MTM-FREQ",
        leg1,
        leg2,
        NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg1,
        },
        Currency::USD,
    );
    swap.mtm_reset_spec = Some(crate::xccy_swap::MtMFxResetSpec {
        fx_index_id: "FX-EUR-USD".into(),
        fixing_lag_days: 0,
        fx_value_lag_days: 0,
        payment_lag_days: 0,
        spot_value_lag_days: 0,
        fixing_calendar_id: None,
    });

    swap.validate()
        .expect("each MtM leg owns its coupon frequency");
}

#[test]
fn validate_rejects_same_currency_legs_without_mtm_reset() {
    let mut swap = XccySwap::example()
        .expect("example")
        .with_notional_exchange(NotionalExchange::InitialAndFinal);
    swap.leg2.notional = finstack_quant_core::money::Money::from((1_i64, Currency::USD));

    let err = swap
        .validate()
        .expect_err("same-currency legs must be rejected by validate()");
    let msg = err.to_string();
    assert!(
        msg.contains("different currencies") && msg.contains("USD"),
        "expected same-currency error mentioning USD; got: {msg}"
    );
}

#[test]
fn validate_accepts_well_formed_mtm_resetting_swap() {
    // The canonical example swap has aligned schedules, matching frequencies, and
    // different currencies. Wrapping it in MtmResetting without `mtm_reset_spec`
    // must be rejected (Rec 16 Cl. 5); supplying an explicit spec passes.
    let mut swap = XccySwap::example()
        .expect("example")
        .with_notional_exchange(NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg2,
        });
    assert!(
        swap.validate().is_err(),
        "MtmResetting without explicit mtm_reset_spec must fail validation"
    );
    swap.mtm_reset_spec = Some(crate::xccy_swap::MtMFxResetSpec {
        fx_index_id: "FX-EUR-USD".into(),
        fixing_lag_days: 0,
        fx_value_lag_days: 0,
        payment_lag_days: 0,
        spot_value_lag_days: 0,
        fixing_calendar_id: None,
    });
    swap.validate()
        .expect("well-formed MtmResetting swap with explicit spec should pass validate");
}

#[test]
fn scenario_price_shock_applies_through_the_override_channel() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use std::sync::Arc;

    let base = Date::from_calendar_date(2024, Month::January, 3).expect("base date");
    let curve = |id: &str, df_5y: f64| {
        DiscountCurve::builder(CurveId::new(id))
            .base_date(base)
            .knots([(0.0, 1.0), (5.0, df_5y)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve")
    };
    let forward = |id: &str, rate: f64| {
        ForwardCurve::flat(
            CurveId::new(id),
            base,
            rate,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("forward curve")
    };
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("set EUR/USD rate");
    let market = MarketContext::new()
        .insert(curve("USD-OIS", 0.9048374180359595))
        .expect("insert market curve")
        .insert(curve("EUR-OIS", 0.951229424500714))
        .expect("insert market curve")
        .insert(forward("USD-SOFR-3M", 0.02))
        .expect("insert market curve")
        .insert(forward("EUR-EURIBOR-3M", 0.01))
        .expect("insert market curve")
        .insert_fx(FxMatrix::new(provider, None));

    let mut swap = XccySwap::example().expect("example");
    // Preserve the test's weekends_only offline reference calendar.
    swap.leg1.leg.calendar_id = Some("weekends_only".into());
    swap.leg2.leg.calendar_id = Some("weekends_only".into());
    let unshocked = swap.value(&market, base).expect("unshocked value");
    let mut shocked_swap = swap.clone();
    shocked_swap
        .get_scenario_pricing_overrides_mut()
        .expect("XccySwap exposes scenario overrides")
        .scenario_price_shock_decimal = Some(-0.05);
    let shocked = shocked_swap.value(&market, base).expect("shocked value");
    // Independent USD values from the example's quarterly index quotes,
    // EUR 10 bp spread and final notionals, at 1.10 spot. Second quote
    // incorporates the contractual scenario of a 5% price reduction.
    let base_usd: f64 = -170_051.32190895826;
    assert!((unshocked.amount() - base_usd).abs() <= 1e-12 * base_usd.abs());
    let expected: f64 = -161_548.75581351033;
    assert!(
        (shocked.amount() - expected).abs() <= 1.0e-12 * expected.abs(),
        "shocked {} vs expected {expected}",
        shocked.amount()
    );

    let json = serde_json::to_value(&shocked_swap).expect("serialize");
    assert_eq!(
        json["scenario_pricing_overrides"]["scenario_price_shock_decimal"],
        -0.05
    );
    let unshocked_json = serde_json::to_value(&swap).expect("serialize");
    assert!(unshocked_json.get("instrument_pricing_overrides").is_none());
    assert!(unshocked_json.get("metric_pricing_overrides").is_none());
    assert!(unshocked_json.get("scenario_pricing_overrides").is_none());
}

#[test]
fn base_value_dispatches_mtm_resetting_to_pricing_mtm() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use std::sync::Arc;
    use time::Month;

    let base = Date::from_calendar_date(2024, Month::January, 3).expect("base date");

    // Build minimal curves matching the IDs used by XccySwap::example().expect("example").
    let usd_disc = DiscountCurve::builder(CurveId::new("USD-OIS"))
        .base_date(base)
        .knots([(0.0, 1.0), (5.0, 0.9048374180359595)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("usd disc");
    let eur_disc = DiscountCurve::builder(CurveId::new("EUR-OIS"))
        .base_date(base)
        .knots([(0.0, 1.0), (5.0, 0.951229424500714)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("eur disc");
    let usd_fwd = ForwardCurve::flat(
        CurveId::new("USD-SOFR-3M"),
        base,
        0.02,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("usd fwd");
    let eur_fwd = ForwardCurve::flat(
        CurveId::new("EUR-EURIBOR-3M"),
        base,
        0.01,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("eur fwd");

    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("set EUR/USD rate");
    let fx = FxMatrix::new(provider, None);

    let ctx = MarketContext::new()
        .insert(usd_disc)
        .expect("insert market curve")
        .insert(eur_disc)
        .expect("insert market curve")
        .insert(usd_fwd)
        .expect("insert market curve")
        .insert(eur_fwd)
        .expect("insert market curve")
        .insert_fx(fx);

    let mut swap = XccySwap::example()
        .expect("example")
        .with_notional_exchange(NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg2,
        });
    swap.mtm_reset_spec = Some(crate::xccy_swap::MtMFxResetSpec {
        fx_index_id: "FX-EUR-USD".into(),
        fixing_lag_days: 0,
        fx_value_lag_days: 0,
        payment_lag_days: 0,
        spot_value_lag_days: 0,
        fixing_calendar_id: None,
    });

    // The PV should be a finite number; we are not asserting the exact value here.
    // Task 9 will do CIP-invariance.
    let pv = swap
        .base_value(&ctx, base)
        .expect("MtM-reset PV should compute");
    assert!(
        pv.amount().is_finite(),
        "MtM-reset PV must be finite, got {}",
        pv.amount()
    );
    assert_eq!(pv.currency(), Currency::USD);
}

#[test]
fn overnight_estr_leg_uses_the_adjusted_accrual_window() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let start = date(2025, Month::January, 1);
    let end = date(2025, Month::April, 1);
    let fwd = ForwardCurve::flat(
        "EUR-ESTR-OIS",
        start,
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("estr forward");
    let compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    let leg = XccySwapLeg {
        notional: Money::from((1_000_000_i64, Currency::EUR)),
        side: PayReceive::Pay,
        leg: FloatLegSpec {
            index_id: "EUR-ESTR-OIS".into(),
            forward_curve_id: CurveId::new("EUR-ESTR-OIS"),
            discount_curve_id: CurveId::new("EUR-OIS"),
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            stub: StubKind::ShortFront,
            spread_bp: Decimal::ZERO,
            payment_lag_days: 0,
            calendar_id: Some("target2".into()),
            reset_lag_days: 0,
            compounding,
            fixing_calendar_id: None,
            end_of_month: false,
        },
    };
    let swap = no_fallback_swap();
    let periods = swap.leg_build_periods(&leg, "target2").expect("schedule");
    assert_eq!(periods.len(), 1);
    assert_eq!(periods[0].get_accrual_year_fraction(), 0.25);
    let projected = swap
        .projected_leg_period(
            &leg,
            &crate::swap_legs::ResolvedProjectionCurve::Forward(std::sync::Arc::new(fwd)),
            None,
            &periods[0],
            start,
            crate::xccy_swap::types::XccyPeriodProjectionArgs {
                published_today: false,
                end_is_termination_date: true,
                projected_fixings: None,
            },
        )
        .expect("overnight xccy period");
    // TARGET rolls Jan 1 to Jan 2. The independently compounded 89-day
    // coupon uses a 3% ACT/365F zero curve and ACT/360 accrual.
    assert_eq!(projected.year_fraction, 0.24722222222222223);
    assert!((projected.rate - 0.029697528396366232).abs() < 1e-12);
    let amount = projected.unsigned_coupon(leg.notional.amount(), 0.0);
    assert!((amount - 7341.888964657208).abs() < 1e-6);
}

#[test]
fn overnight_unresolvable_calendar_without_fallback_errors() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let start = Date::from_calendar_date(2025, time::Month::January, 2).expect("date");
    let end = Date::from_calendar_date(2025, time::Month::April, 2).expect("date");
    let fwd = ForwardCurve::flat(
        "EUR-ESTR-OIS",
        start,
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("estr forward");
    let period = finstack_quant_cashflows::builder::build_single_period(
        finstack_quant_cashflows::builder::BuildPeriodsParams {
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            calendar_id: None,
            fixing_calendar_id: None,
            business_day_convention: BusinessDayConvention::Unadjusted,
            adjust_accrual_dates: false,
            payment_lag_days: 0,
            reset_lag_days: Some(0),
            end_is_termination_date: Some(false),
        },
    )
    .expect("single quarterly period");
    let mut leg = XccySwapLeg {
        notional: Money::from((1_000_000_i64, Currency::EUR)),
        side: PayReceive::Pay,
        leg: FloatLegSpec {
            index_id: "EUR-ESTR-OIS".into(),
            forward_curve_id: CurveId::new("EUR-ESTR-OIS"),
            discount_curve_id: CurveId::new("EUR-OIS"),
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            stub: StubKind::ShortFront,
            spread_bp: Decimal::ZERO,
            payment_lag_days: 0,
            calendar_id: Some("not-a-calendar".into()),
            reset_lag_days: 0,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            fixing_calendar_id: None,
            end_of_month: false,
        },
    };
    let err = no_fallback_swap()
        .projected_leg_period(
            &leg,
            &crate::swap_legs::ResolvedProjectionCurve::Forward(std::sync::Arc::new(fwd.clone())),
            None,
            &period,
            start,
            crate::xccy_swap::types::XccyPeriodProjectionArgs {
                published_today: false,
                end_is_termination_date: false,
                projected_fixings: None,
            },
        )
        .expect_err("unresolvable calendar must fail");
    assert!(
        err.to_string().contains("calendar"),
        "expected calendar error, got {err}"
    );

    let disc = finstack_quant_core::market_data::term_structures::DiscountCurve::builder("EUR-OIS")
        .base_date(start)
        .knots(vec![(0.0, 1.0), (1.0, 0.97)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");
    let swap = XccySwap::new(
        "EUR-OIS-BAD-CAL",
        leg.clone(),
        {
            leg.notional = Money::from((1_000_000_i64, Currency::USD));
            leg.leg.forward_curve_id = CurveId::new("USD-SOFR-3M");
            leg.leg.discount_curve_id = CurveId::new("USD-OIS");
            leg.leg.compounding = FloatingLegCompounding::Simple;
            leg.leg.calendar_id = Some("usny".into());
            leg
        },
        NotionalExchange::InitialAndFinal,
        Currency::USD,
    );
    let err = swap
        .base_value(&market, start)
        .expect_err("pricing must reject the unresolvable overnight calendar");
    assert!(
        err.to_string().contains("calendar"),
        "expected calendar error from base_value, got {err}"
    );
}

#[test]
fn validate_rejects_simple_compounding_on_overnight_index() {
    let mut swap = XccySwap::example().expect("example");
    swap.leg1.leg.index_id = "USD-SOFR-OIS".into();
    swap.leg1.leg.forward_curve_id = CurveId::new("USD-SOFR-OIS");
    swap.leg1.leg.compounding = finstack_quant_cashflows::builder::FloatingLegCompounding::Simple;
    let err = swap
        .validate()
        .expect_err("Simple on USD-SOFR-OIS must fail");
    assert!(
        format!("{err}").contains("Overnight RFR"),
        "expected overnight/Simple rejection, got {err}"
    );
}

#[test]
fn xccy_swap_expired_mtm_returns_zero_without_fx_and_has_expiry() {
    let start = Date::from_calendar_date(2024, time::Month::January, 2).expect("date");
    let end = Date::from_calendar_date(2025, time::Month::January, 2).expect("date");
    let mut swap = XccySwap::new(
        "XCCY-EXPIRED-MTM",
        XccySwapLeg {
            notional: Money::from((1_000_000_i64, Currency::USD)),
            side: PayReceive::Receive,
            leg: FloatLegSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: CurveId::new("USD-SOFR-3M"),
                discount_curve_id: CurveId::new("USD-OIS"),
                start,
                end,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                end_of_month: false,
                spread_bp: Decimal::ZERO,
                compounding: Default::default(),
                payment_lag_days: 0,
            },
        },
        XccySwapLeg {
            notional: Money::from((900_000_i64, Currency::EUR)),
            side: PayReceive::Pay,
            leg: FloatLegSpec {
                index_id: "EUR-EURIBOR-3M".into(),
                forward_curve_id: CurveId::new("EUR-EURIBOR-3M"),
                discount_curve_id: CurveId::new("EUR-OIS"),
                start,
                end,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("target2".into()),
                stub: StubKind::ShortFront,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                end_of_month: false,
                spread_bp: Decimal::ZERO,
                compounding: Default::default(),
                payment_lag_days: 0,
            },
        },
        NotionalExchange::MtmResetting {
            resetting_side: finstack_quant_valuations_core::instruments::ResettingSide::Leg2,
        },
        Currency::USD,
    );
    swap.mtm_reset_spec = Some(crate::xccy_swap::MtMFxResetSpec {
        fx_index_id: "FX-EUR-USD".into(),
        fixing_lag_days: 0,
        fx_value_lag_days: 0,
        payment_lag_days: 0,
        spot_value_lag_days: 0,
        fixing_calendar_id: None,
    });

    assert_eq!(swap.expiry(), Some(end));
    let pv = swap
        .value(
            &MarketContext::new(),
            Date::from_calendar_date(2026, time::Month::January, 2).expect("after"),
        )
        .expect("expired MtM XccySwap returns 0 without live curves/FX");
    assert_eq!(pv.amount(), 0.0);
}
