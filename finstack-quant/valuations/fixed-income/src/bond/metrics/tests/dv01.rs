//! Production risk routing and schedule work budgets for built-in bond models.

use super::{Dv01CalculatorConfig, UnifiedDv01Calculator};
use crate::bond::types::construction::{SCHEDULE_COMPILES, SCHEDULE_PROJECTIONS};
use crate::bond::{Bond, CallPut, CashflowSpec};
use finstack_quant_cashflows::builder::{
    FloatingLegCompounding, FloatingRateSpec, OvernightIndexConstraintApplication,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind};
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, STANDARD_BUCKET_LABELS,
};
use rust_decimal::Decimal;
use std::sync::Arc;
use time::macros::date;

const AS_OF: Date = date!(2024 - 01 - 15);

fn market_without_fixings() -> MarketContext {
    MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", AS_OF, 0.04, DayCount::Act365F).unwrap())
        .unwrap()
        .insert(ForwardCurve::flat("USD-SOFR-3M", AS_OF, 0.045, DayCount::Act365F).unwrap())
        .unwrap()
}

fn take_work() -> (usize, usize) {
    (SCHEDULE_COMPILES.take(), SCHEDULE_PROJECTIONS.take())
}

fn fixed_bond() -> Bond {
    {
        let __issue = date!(2023 - 11 - 20);
        let __maturity = date!(2029 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).unwrap();
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            crate::bond::Bond::builder()
                .id("FIXED".into())
                .notional(Money::from((1_000_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .unwrap()
}

fn market() -> MarketContext {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    // The contractual reset predates Jan 15 by two business days.
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(date!(2024 - 01 - 11), 0.045)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap();
    let mut market = market_without_fixings();
    market.insert_fixing("USD-SOFR-3M", fixings).unwrap();
    market
}

/// Compare schedule reuse to the general production key-rate engine, which
/// rebuilds from the original contract. This is a routing and cache check.
fn check_buckets(bond: &Bond, market: &MarketContext, work: (usize, usize)) {
    take_work();
    let result = bond
        .price_with_metrics(market, AS_OF, &[MetricId::BucketedDv01], Default::default())
        .unwrap();
    let actual_work = take_work();
    assert_eq!(result.value, bond.value(market, AS_OF).unwrap());
    let mut context = MetricContext::new(
        Arc::new(bond.clone()),
        Arc::new(market.clone()),
        AS_OF,
        result.value,
        MetricContext::default_config(),
    );
    let base = UnifiedDv01Calculator::new(Dv01CalculatorConfig::triangular_key_rate())
        .calculate(&mut context)
        .unwrap();
    assert!((base - result.get_measures()["bucketed_dv01"]).abs() < 1e-8);
    let mut curves = vec!["USD-OIS"];
    if let Some(rate) = bond.cashflow_spec.floating_rate_spec()
        && let Some(id) = &rate.forward_curve_id
        && market.get_overnight_projection_source(id).is_none()
    {
        curves.push(id.as_str());
    }
    for curve in curves {
        let mut has_exposure = false;
        for label in STANDARD_BUCKET_LABELS {
            let id = MetricId::composite(&MetricId::BucketedDv01, &[curve, label]);
            let reported = result.get_measures()[id.as_str()];
            let reference = context.computed[&id];
            assert!(
                (reported - reference).abs() < 1e-8,
                "{id}: {reported} vs {reference}"
            );
            has_exposure |= reported.abs() > 1e-8;
        }
        assert!(has_exposure, "{curve} risk is missing");
    }
    assert_eq!(
        actual_work, work,
        "contractual compiles and market projections"
    );
}

#[test]
fn one_year_zero_concentrates_discount_risk_in_the_one_year_bucket() {
    let bond = {
        let __issue = AS_OF;
        let __maturity = date!(2025 - 01 - 14);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.0).unwrap();
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            crate::bond::Bond::builder()
                .id("ZERO".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .unwrap();
    let result = bond
        .price_with_metrics(
            &market(),
            AS_OF,
            &[MetricId::BucketedDv01],
            Default::default(),
        )
        .unwrap();
    // USD per bp from independently discounting USD 100 for exactly 365 days
    // at 3.99% and 4.01% continuous. No other key-rate weight is active.
    assert!(
        (result.get_measures()["bucketed_dv01::USD-OIS::1y"] + 0.009607894407536389).abs() < 1e-8
    );
    assert_eq!(result.get_measures()["bucketed_dv01::USD-OIS::2y"], 0.0);
}

#[test]
fn fixed_schedule_reuse_keeps_all_discount_endpoints() {
    let mut bond = fixed_bond();
    bond.scenario_pricing_overrides = bond
        .scenario_pricing_overrides
        .with_scenario_price_shock_decimal(-0.05);
    check_buckets(&bond, &market(), (1, 1));
}

#[test]
fn floating_schedule_reuse_reprojects_only_forward_shocks() {
    check_buckets(&Bond::example_floating().unwrap(), &market(), (1, 23));
}

#[test]
fn schedule_reuse_conditions_a_stale_projection_once_for_all_discount_shocks() {
    let market = market()
        .insert(
            ForwardCurve::flat(
                "USD-SOFR-3M",
                date!(2024 - 01 - 11),
                0.04,
                DayCount::Act365F,
            )
            .unwrap(),
        )
        .unwrap();
    check_buckets(&Bond::example_floating().unwrap(), &market, (1, 24));
}

#[test]
fn schedule_reuse_observes_each_requests_fixing_history() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    let bond = Bond::example_floating().unwrap();
    let mut market = market_without_fixings();
    let missing = bond
        .price_with_metrics(
            &market,
            AS_OF,
            &[MetricId::BucketedDv01],
            Default::default(),
        )
        .unwrap_err();
    assert!(missing.to_string().contains("USD-SOFR-3M"), "{missing}");
    let mut prices = Vec::new();
    for fixing in [0.02, 0.065] {
        let series = ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![(date!(2024 - 01 - 11), fixing)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .unwrap();
        market.insert_fixing("USD-SOFR-3M", series).unwrap();
        check_buckets(&bond, &market, (1, 23));
        prices.push(bond.value_raw(&market, AS_OF).unwrap());
    }
    assert!(prices[1] > prices[0]);
}

#[test]
fn schedule_reuse_compounds_in_arrears_at_each_forward_endpoint() {
    use finstack_quant_core::market_data::term_structures::OvernightProjection;
    let mut bond = Bond::example_floating().unwrap();
    bond.maturity = date!(2024 - 07 - 15);
    let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
        panic!("expected floating coupons")
    };
    spec.rate_spec = FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        forward_curve_id: Some("USD-SOFR".into()),
        spread_bp: spec.rate_spec.spread_bp,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
        reset_lag_days: 0,
        fixing_calendar_id: Some("sofr".into()),
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    };
    let mut linked = market();
    linked
        .insert_discount_with_projection(
            linked.get_discount("USD-OIS").unwrap(),
            Some(OvernightProjection {
                index_id: spec.rate_spec.index_id.clone(),
                projection_curve_id: spec
                    .rate_spec
                    .forward_curve_id
                    .clone()
                    .expect("projection source"),
            }),
        )
        .unwrap();
    // The discount source also controls the coupon projection in this market.
    check_buckets(&bond, &linked, (1, 23));
    let market = market()
        .insert(ForwardCurve::flat("USD-SOFR", AS_OF, 0.045, DayCount::Act360).unwrap())
        .unwrap();
    check_buckets(&bond, &market, (1, 23));
}

#[test]
fn schedule_reuse_preserves_ex_coupon_entitlement_on_a_short_stub() {
    let mut bond = fixed_bond();
    bond.maturity = date!(2029 - 01 - 17);
    let market = market();
    let cum = bond.value_raw(&market, AS_OF).unwrap();
    bond.settlement_convention
        .get_or_insert_default()
        .ex_coupon_days = 3;
    assert!(bond.value_raw(&market, AS_OF).unwrap() < cum);
    check_buckets(&bond, &market, (1, 1));
}

#[test]
fn schedule_reuse_is_independent_of_direct_risk_menu_order() {
    let market = market();
    let mut fixed = fixed_bond();
    fixed
        .instrument_pricing_overrides
        .model_config
        .government_curve_id = Some("GOVT".into());
    for (bond, expected) in [
        (fixed, (1, 1)),
        (Bond::example_floating().unwrap(), (1, 25)),
    ] {
        let mut menu = [MetricId::Dv01, MetricId::BucketedDv01];
        let mut price = || {
            take_work();
            let result = bond
                .price_with_metrics(&market, AS_OF, &menu, Default::default())
                .unwrap();
            assert_eq!(take_work(), expected);
            menu.reverse();
            result
        };
        let first = price();
        let second = price();
        assert_eq!(first.value, second.value);
        assert_eq!(first.get_measures(), second.get_measures());
    }
}

#[test]
fn custom_schedule_reuse_never_replaces_contractual_overrides() {
    let bond = fixed_bond();
    let market = market();
    let schedule = bond.full_cashflow_schedule(&market, AS_OF).unwrap();
    check_buckets(&bond.with_cached_schedule(schedule), &market, (0, 0));
}

#[test]
fn callable_schedule_reuse_preserves_the_tree_and_rebuilds_for_new_markets() {
    let mut bond = Bond::example_callable().unwrap();
    bond.call_put.as_mut().unwrap().puts.push(CallPut {
        start: date!(2026 - 04 - 15),
        end: date!(2026 - 04 - 15),
        price_pct_of_par: 99.0,
        make_whole: None,
    });
    bond.instrument_pricing_overrides = bond
        .instrument_pricing_overrides
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03);
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    let market = market();
    let shifted = market
        .bump([MarketDataTarget::DiscountCurve("USD-OIS".into())
            .into_bump(BumpSpec::parallel_bp(10.0))])
        .unwrap();
    for sigma in [0.0, 0.01] {
        bond.instrument_pricing_overrides =
            bond.instrument_pricing_overrides.with_hw1f_sigma(sigma);
        take_work();
        let price = bond.value_raw(&market, AS_OF).unwrap();
        let shocked = bond.value_raw(&shifted, AS_OF).unwrap();
        assert!(price > shocked && shocked > 0.0);
        assert_eq!(take_work(), (2, 2), "one schedule per scenario");
    }
}
