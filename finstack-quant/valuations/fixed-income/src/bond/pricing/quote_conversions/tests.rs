use super::*;
use crate::BondQuoteInput;
use crate::bond::{Bond, BondSettlementConvention, CallPut, CallPutSchedule};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricerRegistry};
use std::sync::{Arc, Mutex};
use time::macros::date;

#[test]
fn b11_quote_set_propagates_applicable_metric_failure() {
    struct FailedYield;
    impl MetricCalculator for FailedYield {
        fn calculate(&self, _: &mut MetricContext) -> finstack_quant_core::Result<f64> {
            Err(finstack_quant_core::Error::Validation(
                "deliberate yield failure".into(),
            ))
        }
    }
    let bond = Bond::example().expect("bond");
    let as_of = bond.issue_date;
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder(bond.discount_curve_id.as_str())
                .base_date(as_of)
                .knots([(0.0, 1.0), (20.0, 0.5)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert market curve");
    let mut metrics = crate::FIXED_INCOME.metrics().clone();
    metrics.replace_metric(
        MetricId::Ytm,
        Arc::new(FailedYield),
        &[InstrumentType::Bond],
    );
    let err = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::CleanPricePct(100.0),
        PricingOptions::default().with_metric_registry(Arc::new(metrics)),
    )
    .expect_err("applicable metric failure must propagate");
    let message = err.to_string();
    assert!(
        message.contains("ytm")
            && message.contains(bond.id.as_str())
            && message.contains("deliberate yield failure"),
        "{message}"
    );
}

#[test]
fn quote_set_rejects_a_non_finite_metric_with_its_name() {
    struct Fixed(f64);
    impl MetricCalculator for Fixed {
        fn calculate(&self, _: &mut MetricContext) -> finstack_quant_core::Result<f64> {
            Ok(self.0)
        }
    }
    let bond = Bond::example().expect("bond");
    let as_of = bond.issue_date;
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder(bond.discount_curve_id.as_str())
                .base_date(as_of)
                .knots([(0.0, 1.0), (20.0, 0.5)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert market curve");
    for (id, value) in [
        (MetricId::Ytw, f64::NEG_INFINITY),
        (MetricId::JapaneseSimpleYield, f64::INFINITY),
        (MetricId::MoosmullerYtm, f64::NAN),
    ] {
        let mut metrics = crate::FIXED_INCOME.metrics().clone();
        metrics.replace_metric(id.clone(), Arc::new(Fixed(value)), &[InstrumentType::Bond]);
        let message = compute_quotes(
            &bond,
            &market,
            as_of,
            BondQuoteInput::CleanPricePct(100.0),
            PricingOptions::default().with_metric_registry(Arc::new(metrics)),
        )
        .expect_err("non-finite result")
        .to_string();
        assert!(message.contains(id.as_str()), "{message}");
        assert!(
            message.contains("metric output must be finite"),
            "{message}"
        );
    }
}

struct RecordingYtmCalculator(Arc<Mutex<Vec<f64>>>);
impl MetricCalculator for RecordingYtmCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let ytm = crate::bond::metrics::YtmCalculator::Bond(YieldCompounding::Street)
            .calculate(context)?;
        self.0.lock().unwrap().push(ytm);
        Ok(ytm)
    }
}

#[test]
fn asset_swap_forward_paths_use_discount_factor_implied_rates() {
    let base = date!(2025 - 01 - 01);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build");
    let fwd = ForwardCurve::builder("USD-3M")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.997191451372845),
            (0.25, 0.99128816984017),
            (0.375, 0.982345204817496),
            (0.5, 0.970445533548508),
            (0.625, 0.95569877929473),
            (0.75, 0.938239530095711),
            (0.875, 0.918225294157143),
            (1.0, 0.895834135296528),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve should build");
    let schedule = [base, date!(2025 - 07 - 01), date!(2026 - 01 - 01)];
    // Independent per-unit forward PV from log-linear projection
    // at days 181 and 365 discounted on the ACT/360 clock.
    let expected_float_pv = 0.10875539344946074;

    let (float_pv, _, float_annuity) = asset_swap_forward_components(
        &disc,
        &fwd,
        finstack_quant_core::dates::DayCount::Act360,
        finstack_quant_core::dates::DayCount::Act360,
        None,
        &schedule,
        0.0,
    )
    .expect("asset-swap components should succeed");
    // ACT/360 annuity for 181 and 184 days at a 0.95 one-year DF.
    assert!((float_annuity - 0.9751871081255221).abs() < 1e-14);

    assert!((float_pv - expected_float_pv).abs() < 1e-14);
}

#[test]
fn overnight_asset_swap_forward_paths_use_observation_average() {
    let base = date!(2025 - 01 - 01);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build");
    let fwd = ForwardCurve::builder("USD-SOFR")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.997191451372845),
            (0.25, 0.99128816984017),
            (0.375, 0.982345204817496),
            (0.5, 0.970445533548508),
            (0.625, 0.95569877929473),
            (0.75, 0.938239530095711),
            (0.875, 0.918225294157143),
            (1.0, 0.895834135296528),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve should build");
    let schedule = [base, date!(2026 - 01 - 01)];
    // One ACT/360 year plus five days, extrapolated on the final
    // log-linear projection and discount segments, per unit notional.
    let expected_float_pv = 0.11329633052382167;

    let (float_pv, _, _) = asset_swap_forward_components(
        &disc,
        &fwd,
        finstack_quant_core::dates::DayCount::Act360,
        finstack_quant_core::dates::DayCount::Act360,
        None,
        &schedule,
        0.0,
    )
    .expect("asset-swap components should succeed");

    assert!((float_pv - expected_float_pv).abs() < 1e-14);
}

#[test]
fn compute_quotes_requires_positive_face_for_its_per_100_view() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid test rate");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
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
                .id("QE-ZERO-NOTIONAL".into())
                .notional(Money::new(80.0, Currency::USD).expect("valid test amount"))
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
    .expect("bond");
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.8)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");

    bond.notional = Money::from((0_i64, Currency::USD));
    let error = compute_quotes(
        &bond,
        &MarketContext::new()
            .insert(curve)
            .expect("insert market curve"),
        as_of,
        BondQuoteInput::CleanPricePct(99.0),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(finstack_quant_valuations_core::pricer::ModelKey::Discounting),
    )
    .expect_err("a per-100 quote has no denominator");
    assert!(error.to_string().contains("positive quote face"));
}

#[test]
fn z_spread_input_rejects_option_bond_without_quoted_workout_price() {
    use crate::bond::{CallPut, CallPutSchedule};

    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid test rate");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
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
                .id("QE-ZSPREAD-CALLABLE".into())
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
    .expect("bond");
    bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
        settlement_days: 0,
        settlement_calendar_id: Some("weekends_only".into()),
        ex_coupon_days: 0,
        ex_coupon_after_record: false,
        ex_coupon_calendar_id: None,
    });
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2027 - 01 - 01),
            end: date!(2027 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (5.0, 0.80)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert market curve");

    let direct_error = price_from_z_spread(&bond, &market, as_of, 0.01)
        .expect_err("direct Z-spread pricing must not ignore callability");
    assert!(
        direct_error
            .to_string()
            .contains("requires an explicit quoted clean price")
    );

    let quote_error = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::ZSpread(0.01),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(finstack_quant_valuations_core::pricer::ModelKey::Tree),
    )
    .expect_err("Z-spread quote normalization must not ignore callability");
    assert!(
        quote_error
            .to_string()
            .contains("requires an explicit quoted clean price")
    );
}

#[test]
fn quote_engine_ytw_input_uses_callable_workout_inverse() {
    let as_of = date!(2025 - 01 - 15);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid test rate");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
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
                .id("QE-YTW-CALLABLE".into())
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
    .expect("bond");
    bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
        settlement_days: 0,
        settlement_calendar_id: Some("weekends_only".into()),
        ex_coupon_days: 0,
        ex_coupon_after_record: false,
        ex_coupon_calendar_id: None,
    });
    bond.instrument_pricing_overrides =
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
            .with_hw1f_sigma(0.01)
            .with_hw1f_mean_reversion(0.03);
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2027 - 01 - 15),
            end: date!(2027 - 01 - 15),
            price_pct_of_par: 70.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (5.0, 0.80)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert market curve");
    let target_ytw = 0.05;
    let expected =
        price_from_ytw(&bond, &market, as_of, target_ytw).expect("direct callable YTW inversion");
    let maturity_price = price_from_ytm(
        &bond,
        &bond
            .pricing_dated_cashflows(&market, as_of)
            .expect("maturity flows"),
        as_of,
        target_ytw,
    )
    .expect("maturity price");
    assert!(expected + 20.0 < maturity_price);

    let quotes = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::Ytw(target_ytw),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(finstack_quant_valuations_core::pricer::ModelKey::Tree),
    )
    .expect("callable YTW quote conversion");

    assert!((quotes.dirty_price_currency - expected).abs() < 1e-10);
}

#[test]
fn compute_quotes_preserves_custom_tree_and_metric_registries_for_oas_roundtrip() {
    let as_of = date!(2025 - 01 - 15);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.0).expect("valid test rate");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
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
                .id("QE-CUSTOM-TREE-OAS".into())
                .notional(Money::from((1000_i64, Currency::USD)))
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
    .expect("valid bond");
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 2,
        settlement_calendar_id: Some("usny".into()),
        ..Default::default()
    });
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 15),
            end: date!(2028 - 01 - 15),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    assert_eq!(bond.default_model(), ModelKey::Tree);

    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (5.0, 0.80)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve");
    let quote_date =
        crate::bond::pricing::settlement::settlement_date(&bond, as_of).expect("settlement date");
    assert_ne!(quote_date, as_of);

    let call_dates = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut pricers = PricerRegistry::new();
    pricers
        .register(
            crate::bond::pricing::BondPricer::new(ModelKey::Tree)
                .record_dates(Arc::clone(&call_dates)),
        )
        .unwrap();

    let mut metrics = crate::FIXED_INCOME.metrics().clone();
    let yields = Arc::new(Mutex::new(Vec::new()));
    metrics.replace_metric(
        MetricId::Ytm,
        Arc::new(RecordingYtmCalculator(Arc::clone(&yields))),
        &[InstrumentType::Bond],
    );

    let target_oas = 0.002;
    let quotes = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::Oas(target_oas),
        PricingOptions::default()
            .with_registry(Arc::new(pricers))
            .with_metric_registry(Arc::new(metrics)),
    )
    .expect("custom Tree OAS quote roundtrip");

    // Under VALUATIONS-BONDS-02 §4 & -12 §7, valuation-origin OAS solves
    // `J(s) - F * Q = 0` at `as_of`: positive deterministic rates leave the
    // par call unexercised, so USD 1,000 due 1,826 ACT/365F days after `as_of`
    // on a 0.80 five-year curve with semiannual 20 bp OAS, carried forward by
    // `1 / DF(as_of, quote_date)`, gives 792.3110805359011 (offline 60-digit
    // Python Decimal).
    assert!(
        (quotes.dirty_price_currency - 792.311_080_535_901).abs() < 1.0e-11,
        "{}",
        quotes.dirty_price_currency
    );
    assert!((quotes.oas.expect("OAS metric") - target_oas).abs() < 1.0e-10);
    assert_eq!(quotes.ytm.unwrap(), yields.lock().unwrap()[0]);

    let recorded = call_dates
        .lock()
        .expect("call-date recorder should not be poisoned");
    assert_eq!(
        recorded.first(),
        Some(&as_of),
        "OAS input normalization must use the selected pricer at valuation date as_of"
    );
    assert!(
        recorded.iter().filter(|date| **date == as_of).count() > 1,
        "OAS solver trials must retain the selected pricer at valuation date as_of"
    );
}
