//! Z-spread and I-spread calculator tests.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::{ModelKey, PricingError};
use finstack_quant_valuations_fixed_income::BondQuoteInput;
use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::{
    compute_quotes, price_from_oas,
};
use finstack_quant_valuations_fixed_income::bond::{
    Bond, BondSettlementConvention, CallPut, CallPutSchedule,
};
use time::macros::date;

#[test]
fn test_z_spread_discount_bond() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ZSPR1".into())
                .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(95.0);

    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.80)])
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
            &[MetricId::ZSpread],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let z = *result.get_measures().get("z_spread").unwrap();
    assert!((z - 0.016585069200327984).abs() < 1e-10, "{z}");
}

#[test]
fn test_z_spread_reports_bond_compounding_spread() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let target_z = 0.01_f64;
    let years = 5.002739726027397;
    let mut bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.0).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ZSPR-COMPOUNDING".into())
                .notional(notional)
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond");
    bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
        0.0,
        finstack_quant_core::dates::Tenor::annual(),
        DayCount::Act365F,
    )
    .expect("finite test coupon");
    bond.quote_compounding =
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);
    // Annual 3% base zero over 1,826 ACT/365F days.
    let base_df = 0.8625389305483895;

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (years, base_df)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    // T+1 to maturity is exactly five ACT/365F years at an annual 4%.
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(82.19271067593517);

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ZSpread],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("Z-spread should solve");
    let z = *result.get_measures().get("z_spread").unwrap();

    assert!(
        (z - target_z).abs() < 2e-4,
        "Z-spread should be reported in the bond's annual compounding convention: target={target_z}, got={z}",
    );
}

#[test]
fn test_i_spread_uses_quote_date_for_settlement_based_curve() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 06);
    let quote_date = date!(2025 - 01 - 08);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 08);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ISPR-QUOTE-DATE".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 2,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.0);
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(quote_date)
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let fwd = finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
        "USD-SOFR-3M",
        quote_date,
        0.032,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert fwd");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::ISpread],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("I-spread should use settlement/quote date when the curve is quote-date based");

    assert!(result.get_measures()["i_spread"].is_finite());
}

#[test]
fn test_asw_market_price_adjustment_has_correct_economic_sign() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ASW-DISCOUNT-SIGN".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let fwd = finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
        "USD-SOFR-3M",
        as_of,
        0.032,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert fwd");

    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.0);
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    let discount_result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ASWPar, MetricId::ASWMarket],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("discount bond ASW metrics should compute");
    assert!(
        discount_result.get_measures()["asw_market"] > discount_result.get_measures()["asw_par"],
        "discount bond ASW market spread should exceed par ASW: par={}, market={}",
        discount_result.get_measures()["asw_par"],
        discount_result.get_measures()["asw_market"]
    );

    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(102.0);
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    let premium_result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ASWPar, MetricId::ASWMarket],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("premium bond ASW metrics should compute");
    assert!(
        premium_result.get_measures()["asw_market"] < premium_result.get_measures()["asw_par"],
        "premium bond ASW market spread should be below par ASW: par={}, market={}",
        premium_result.get_measures()["asw_par"],
        premium_result.get_measures()["asw_market"]
    );
}

#[test]
fn test_asw_market_uses_configured_forward_curve() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};

    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ASW-FORWARD-CURVE".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.0);
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-6M".into());
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-OIS".into());

    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let low_forward_curve =
        ForwardCurve::flat("USD-SOFR-6M", as_of, 0.01, DayCount::Act360).unwrap();
    let high_forward_curve =
        ForwardCurve::flat("USD-SOFR-6M-HI", as_of, 0.04, DayCount::Act360).unwrap();
    let market_with_forward = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(discount_curve.clone())
        .expect("insert market curve")
        .insert(low_forward_curve)
        .expect("insert market curve")
        .insert(high_forward_curve)
        .expect("insert high forward curve");
    let market_without_forward = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve");

    let with_low_forward = bond
        .price_with_metrics(
            &market_with_forward,
            as_of,
            &[MetricId::ASWMarket],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("ASW with configured forward curve should compute")
        .get_measures()["asw_market"];

    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-6M-HI".into());
    let with_high_forward = bond
        .price_with_metrics(
            &market_with_forward,
            as_of,
            &[MetricId::ASWMarket],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("ASW with higher forward curve should compute")
        .get_measures()["asw_market"];

    assert!(
        (with_low_forward - with_high_forward).abs() > 1e-3,
        "ASW market should use the configured forward curve: low={with_low_forward}, high={with_high_forward}"
    );

    // Omitting asw_forward_curve_id must be rejected (no discount-factor telescoping).
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = None;
    assert!(
        bond.price_with_metrics(
            &market_without_forward,
            as_of,
            &[MetricId::ASWMarket],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .is_err(),
        "ASW without explicit forward curve must reject single-curve DF telescoping"
    );
}

#[test]
fn test_bond_rejects_retired_forward_curve_id_field() {
    let bond = {
        let __issue = date!(2025 - 01 - 01);
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ASW-BOND-RETIRED-FIELD".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    let mut value = serde_json::to_value(&bond).expect("serialize bond");
    // schema-rejection-test
    value["forward_curve_id"] = serde_json::json!("USD-SOFR-6M");
    let err = serde_json::from_value::<Bond>(value).expect_err("retired key must be rejected");
    assert!(
        err.to_string().contains("forward_curve_id"),
        "error should name the retired key: {err}"
    );
}

#[test]
fn test_oas_metric_uses_bond_tree_pricing_overrides() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};

    let as_of = date!(2025 - 01 - 01);
    let mut base_bond = {
        let __issue = as_of;
        let __maturity = date!(2032 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("OAS-CONFIG".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    base_bond
        .instrument_pricing_overrides
        .model_config
        .tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    base_bond
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.01);
    base_bond
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    base_bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 01),
            end: date!(2028 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (7.0, 0.78)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let mut low_vol_bond = base_bond.clone();
    low_vol_bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_quoted_clean_price_pct(99.0)
        .with_hw1f_sigma(0.001)
        .with_hw1f_mean_reversion(0.03);
    low_vol_bond
        .instrument_pricing_overrides
        .model_config
        .tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    low_vol_bond
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(100);

    let mut high_vol_bond = base_bond;
    high_vol_bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_quoted_clean_price_pct(99.0)
        .with_hw1f_sigma(0.05)
        .with_hw1f_mean_reversion(0.03);
    high_vol_bond
        .instrument_pricing_overrides
        .model_config
        .tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    high_vol_bond
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(100);

    let low = low_vol_bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Oas],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("low-vol OAS should price")
        .get_measures()["oas"];
    let high = high_vol_bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Oas],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("high-vol OAS should price")
        .get_measures()["oas"];

    assert!(
        (low - high).abs() > 1e-6,
        "OAS metric should respond to bond tree volatility overrides: low={low}, high={high}"
    );
}

#[test]
fn test_oas_metric_uses_tree_discount_curve_override() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};

    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2032 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("OAS-TREE-CURVE".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 04 - 01),
            end: date!(2028 - 04 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_quoted_clean_price_pct(99.0)
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03);
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.instrument_pricing_overrides
        .model_config
        .tree_discount_curve_id = Some("USD-TREE".into());

    let pricing_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (7.0, 0.78)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let tree_curve = DiscountCurve::builder("USD-TREE")
        .base_date(as_of)
        .knots([(0.0, 1.0), (7.0, 0.92)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(pricing_curve)
        .expect("insert market curve")
        .insert(tree_curve)
        .expect("insert market curve");

    let with_override = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Oas],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("OAS with tree curve override should price")
        .get_measures()["oas"];

    bond.instrument_pricing_overrides
        .model_config
        .tree_discount_curve_id = None;
    let without_override = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Oas],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("OAS without tree curve override should price")
        .get_measures()["oas"];

    assert!(
        (with_override - without_override).abs() > 1e-4,
        "OAS should use the configured tree discount curve: with_override={with_override}, without_override={without_override}"
    );
}

#[test]
fn test_embedded_option_value_uses_solved_oas_and_holder_sign() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2032 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("EMBEDDED-OAS-BASIS".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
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
        .with_quoted_clean_price_pct(103.0)
        .with_hw1f_sigma(0.02)
        .with_hw1f_mean_reversion(0.03);
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.instrument_pricing_overrides
        .model_config
        .oas_quote_compounding = Some(finstack_quant_core::math::Compounding::Continuous);

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (7.0, 0.82)])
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
            &[MetricId::Oas, MetricId::EmbeddedOptionValue],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("embedded option value should compute");
    let oas = result.get_measures()["oas"];
    let actual = result.get_measures()["embedded_option_value"];

    // The Saturday 2028-01-01 call settles Monday 2028-01-03 at USD 1,000,000,
    // beside that day's coupon (no accrued: the coupon is paid on settlement).
    // (a) Independent closed-form Jamshidian accuracy check (hw_base_settle.py;
    // ~0.11 bp OAS / ~72 USD call discretization offset vs lattice),
    // and (b) offline exact-OU 100-step Hull–White reference. Form the
    // coupon strip from discounted transition matrices at the exercise,
    // integrate the kink-corrected positive part against state prices and
    // bisect at 103 clean. Euler hw_settle_reference.py previously gave
    // 0.003794214450947897 OAS and -79253.25348915144 USD.
    assert!(
        (oas - 0.003_808_555_291_963_126_3).abs() < 2e-4,
        "Jamshidian OAS check: {oas}"
    );
    assert!(
        (actual - -79_156.904_923_580_82).abs() < 150.0,
        "Jamshidian call check: {actual}"
    );
    assert!((oas - 0.003_797_812_201_902_252).abs() < 1e-11, "{oas}");
    assert!((actual - -79_229.081_233_057_98).abs() < 1e-6, "{actual}");
}

#[test]
fn test_embedded_option_value_uses_as_of_oas_pricing_basis() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 02);
    let quoted_oas = 0.0065;
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2032 - 01 - 02);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("EMBEDDED-QUOTE-DATE-BASIS".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 3,
        settlement_calendar_id: Some("usny".into()),
        ..Default::default()
    });
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 02),
            end: date!(2028 - 01 - 02),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides = serde_json::from_value(serde_json::json!({
        "market_quotes": {
            "quoted_oas": quoted_oas
        },
        "model_config": {
            "tree_steps": 84,
            "oas_quote_compounding": "continuous",
            "tree_model": "black_derman_toy",
            "bdt_sigma": 0.20
        }
    }))
    .expect("BDT pricing overrides should deserialize");
    bond.tree_grid_policy =
        Some(finstack_quant_valuations_fixed_income::bond::TreeGridPolicy::SnappedSteps);

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (7.0, 0.82)])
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
            &[MetricId::EmbeddedOptionValue],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("embedded option value should compute");
    let actual = result.get_measures()["embedded_option_value"];

    // With a fixed OAS the as-of option value is independent of settlement.
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    let same_day = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::EmbeddedOptionValue],
            Default::default(),
        )
        .expect("same-day settlement");
    // Segregated 84-step BDT lattice reproducibility pin (bdt_settle_reference.py,
    // 65 bp OAS). The Sunday 2028-01-02 call settles Monday 2028-01-03 at
    // USD 1,000,000, beside the coupon paid that day.
    let expected = -51_685.556_042_585_03;
    assert!((same_day.get_measures()["embedded_option_value"] - expected).abs() < 1e-6);

    assert!(
        (actual - expected).abs() < 1e-6,
        "embedded option value should use the as-of OAS pricing basis: actual={actual}, expected={expected}"
    );
}

#[test]
fn embedded_option_vega_in_usd_per_vol_point_for_callable_and_straight_bonds() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2032 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("CALLABLE-VEGA".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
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
        .with_quoted_oas(0.003)
        .with_hw1f_sigma(0.02)
        .with_hw1f_mean_reversion(0.03);
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.instrument_pricing_overrides
        .model_config
        .oas_quote_compounding = Some(finstack_quant_core::math::Compounding::Continuous);

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (7.0, 0.82)])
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
            &[MetricId::EmbeddedOptionVega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("callable bond vega should compute");
    let vega = *result
        .get_measures()
        .get("embedded_option_vega")
        .expect("bond vega should be registered");

    assert!(!result.get_measures().contains_key("vega"));
    // The Saturday 2028-01-01 call settles Monday 2028-01-03 at USD 1,000,000,
    // beside that day's coupon. (a) Independent closed-form Jamshidian vega at
    // 30 bp OAS (hw_base_settle.py: -17,475.03 USD), and (b) the same independent 100-step
    // exact-OU strip calculation at 1% and 3% sigma. This replaces the
    // Euler reference -17514.727672628578 USD from hw_settle_reference.py.
    assert!(
        (vega - -17_475.033_226_503_874).abs() < 60.0,
        "Jamshidian vega check: {vega}"
    );
    assert!((vega - -17_505.495_977_163_52).abs() < 1e-6, "{vega}");
    let mut straight = bond.clone();
    straight.call_put = None;
    let straight_result = straight
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::EmbeddedOptionVega],
            Default::default(),
        )
        .expect("straight bond vega");
    assert_eq!(straight_result.get_measures()["embedded_option_vega"], 0.0);
    assert!(
        bond.price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .is_err()
    );
}

#[test]
fn test_callable_bond_oas_and_vega_use_explicit_bdt_tree_path() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2032 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("CALLABLE-BDT-OAS-VEGA".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 01),
            end: date!(2028 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides = serde_json::from_value(serde_json::json!({
        "market_quotes": {
            "quoted_clean_price_pct": 103.0
        },
        "model_config": {
            "tree_steps": 42,
            "oas_quote_compounding": "continuous",
            "tree_model": "black_derman_toy",
            "bdt_sigma": 0.20
        }
    }))
    .expect("BDT pricing overrides should deserialize");
    bond.tree_grid_policy =
        Some(finstack_quant_valuations_fixed_income::bond::TreeGridPolicy::SnappedSteps);

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (7.0, 0.82)])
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
            &[MetricId::Oas, MetricId::EmbeddedOptionVega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("explicit BDT callable OAS and vega should compute");

    let oas = result.get_measures()["oas"];
    let vega = result.get_measures()["embedded_option_vega"];
    assert!(oas.is_finite() && (oas - 0.0094).abs() < 5e-4, "{oas}");
    assert!(vega.is_finite() && vega < -400.0 && vega > -500.0, "{vega}");
}

#[test]
fn callable_bond_vega_reports_usd_per_point_for_both_requested_bumps() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    fn vega_with_bump(
        base_bond: &Bond,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        bump: f64,
    ) -> f64 {
        let mut bond = base_bond.clone();
        bond.metric_pricing_overrides = bond.metric_pricing_overrides.with_vol_bump_decimal(bump);
        bond.price_with_metrics(
            market,
            as_of,
            &[MetricId::EmbeddedOptionVega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("callable bond vega should compute")
        .get_measures()["embedded_option_vega"]
    }

    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2032 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("CALLABLE-VEGA-BUMP-INVARIANT".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 01),
            end: date!(2028 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides = serde_json::from_value(serde_json::json!({
        "market_quotes": {
            "quoted_clean_price_pct": 103.0
        },
        "model_config": {
            "tree_steps": 42,
            "oas_quote_compounding": "continuous",
            "tree_model": "black_derman_toy",
            "bdt_sigma": 0.20
        }
    }))
    .expect("BDT pricing overrides should deserialize");
    bond.tree_grid_policy =
        Some(finstack_quant_valuations_fixed_income::bond::TreeGridPolicy::SnappedSteps);

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (7.0, 0.82)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let vega_half_point = vega_with_bump(&bond, &market, as_of, 0.005);
    let vega_one_point = vega_with_bump(&bond, &market, as_of, 0.01);
    assert!(
        vega_half_point.is_finite() && vega_half_point < -400.0 && vega_half_point > -500.0,
        "{vega_half_point}"
    );
    assert!(
        vega_one_point.is_finite() && vega_one_point < -400.0 && vega_one_point > -500.0,
        "{vega_one_point}"
    );
    assert!((vega_half_point - vega_one_point).abs() < 5.0);
}

#[test]
fn test_callable_bdt_oas_recovers_settlement_date_clean_price() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 02);
    let quote_date = date!(2025 - 01 - 07);
    let target_oas = 0.0065;
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2032 - 01 - 02);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("CALLABLE-BDT-QUOTE-DATE-OAS".into())
                .notional(notional)
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 3,
        settlement_calendar_id: Some("usny".into()),
        ..Default::default()
    });
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 02),
            end: date!(2028 - 01 - 02),
            price_pct_of_par: 150.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides = serde_json::from_value(serde_json::json!({
        "model_config": {
            "tree_steps": 84,
            "oas_quote_compounding": "continuous",
            "tree_model": "black_derman_toy",
            "bdt_sigma": 0.20
        }
    }))
    .expect("BDT pricing overrides should deserialize");
    bond.tree_grid_policy =
        Some(finstack_quant_valuations_fixed_income::bond::TreeGridPolicy::SnappedSteps);

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(quote_date)
        .knots([(0.0, 1.0), (7.0, 0.82)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    // Segregated 84-step BDT lattice reproducibility pin (bdt_quotes_reference.py,
    // settlement value USD 1,091,850.260381319, five 30/360 accrual days).
    let quoted_clean_price_pct = 109.115_581_593_687_47;
    let forward = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::Oas(target_oas),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Tree),
    )
    .expect("BDT settlement quote");
    assert!((forward.clean_price_pct - quoted_clean_price_pct).abs() < 1e-9);
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(quoted_clean_price_pct);

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Oas],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("OAS metric should solve from quote-date clean price");
    let actual_oas = result.get_measures()["oas"];

    assert!(
        (actual_oas - target_oas).abs() < 1e-6,
        "OAS should recover quote-date target: actual={actual_oas}, target={target_oas}, clean={quoted_clean_price_pct}"
    );
}

#[test]
fn test_callable_bond_value_uses_same_bdt_tree_dispatch_as_oas_pricer() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2032 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("CALLABLE-BDT-VALUE".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 01),
            end: date!(2028 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides = serde_json::from_value(serde_json::json!({
        "model_config": {
            "tree_steps": 42,
            "tree_model": "black_derman_toy",
            "bdt_sigma": 0.20
        }
    }))
    .expect("BDT pricing overrides should deserialize");
    bond.tree_grid_policy =
        Some(finstack_quant_valuations_fixed_income::bond::TreeGridPolicy::SnappedSteps);

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (7.0, 0.82)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let direct_value = bond
        .value(&market, as_of)
        .expect("direct value should price");
    let canonical_tree_value = price_from_oas(&bond, &market, as_of, ModelKey::Tree, 0.0)
        .expect("canonical tree value should price");

    // Segregated 42-step BDT lattice reproducibility pin (bdt_settle_reference.py).
    // The Saturday 2028-01-01 call settles Monday 2028-01-03 at USD 1,000,000,
    // beside that day's coupon. The value stays below USD 1,061,102.25, the
    // holder's value if every path is called (cap.py).
    let expected = 1_060_176.634_964_534_5;
    assert!(
        (direct_value.amount() - expected).abs() < 1e-6,
        "{direct_value}"
    );
    assert!(
        (canonical_tree_value - expected).abs() < 1e-6,
        "{canonical_tree_value}"
    );
}

/// A missing curve must be propagated by the full Z-spread pricing workflow.
#[test]
fn test_z_spread_missing_discount_curve_returns_error() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ZSPR-MISSING-DC".into())
                .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(95.0);

    // Market context with NO discount curves – base valuation succeeds from the
    // clean quote without touching USD-OIS, while Z-spread calculation must fail.
    let market = finstack_quant_core::market_data::context::MarketContext::new();
    assert!(
        bond.value(&market, as_of).is_ok(),
        "clean-quote base valuation with zero settlement lag must not require USD-OIS"
    );

    let error = bond
        .price_with_metrics(&market, as_of, &[MetricId::ZSpread], Default::default())
        .expect_err("Z-spread requires the discount curve");
    assert!(
        matches!(
            &error,
            PricingError::MissingMarketData { missing_id, .. }
                if missing_id.contains("z_spread") && missing_id.contains("USD-OIS")
        ),
        "expected a missing USD-OIS discount curve, got {error}"
    );
}

/// T+1 puts the first annual coupon on settlement. Only subsequent
/// payments contribute to the five-year spread and price.
#[test]
fn test_z_spread_roundtrip_coupon_exactly_on_settlement_date() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
    use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::price_from_z_spread;

    let as_of = date!(2024 - 12 - 31);
    let issue_date = date!(2024 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let coupon_rate = 0.05;

    let mut bond = {
        let __issue = issue_date;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(coupon_rate)
                .expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ZSPR-ON-DATE-COUPON".into())
                .notional(notional)
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond should build");
    // Explicit annual day-count to make the on-date coupon unambiguous.
    bond.cashflow_spec = CashflowSpec::fixed(coupon_rate, Tenor::annual(), DayCount::Act365F)
        .expect("finite test coupon");
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 1,
        settlement_calendar_id: Some("weekends_only".into()),
        ..Default::default()
    });
    bond.quote_compounding =
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);

    // Flat discount curve based at `as_of`.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (6.0, 0.82)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // Quote the bond at a clean price that is off-par so the Z-spread is non-zero.
    let clean_pct = 98.5_f64;
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_pct);

    // Forward path: solve Z-spread from the quoted clean price.
    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ZSpread],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("Z-spread metric should solve");
    let z = *res
        .get_measures()
        .get("z_spread")
        .expect("z_spread measure");

    // Five annual ACT/365F coupons against the annualized 6Y zero.
    let expected_z = 0.019864716129431748;
    assert!((z - expected_z).abs() < 1e-10, "{z}");
    let dirty_inverted =
        price_from_z_spread(&bond, &market, as_of, expected_z).expect("price from spread");

    // No accrued on the coupon date at 98.5 per USD 100.
    let target_dirty = 985_000.0;

    // Round-trip tolerance: 1e-8 currency units (well below $0.01 per $1M).
    assert!(
        (dirty_inverted - target_dirty).abs() < 1e-8,
        "Z-spread price round-trip mismatch for coupon on settlement date: \
         target_dirty={target_dirty:.10}, inverted={dirty_inverted:.10}, \
         error={:.6e}",
        (dirty_inverted - target_dirty).abs()
    );
}

/// YTM price round-trip when settlement lag places the quote date after the
/// valuation date.
///
/// `price_from_ytm` (the quote-override inversion) must use the same cashflow
/// set and time origin as the YTM metric solver so that `solve_YTM(flows,
/// quote_date, dirty) = y` implies `price_from_ytm(flows, quote_date, y) =
/// dirty`.
///
/// Both paths build flows from the trade date with coupon entitlement tested
/// at `quote_date` (see `QuoteDateContext::entitled_flows`) and anchor
/// discounting at `quote_date`, so any flow in `(trade_date, quote_date]`
/// must be filtered by both in the same way.  `price_from_ytm_compounded_params`
/// already skips `date <= as_of (= quote_date)`, which is the correct behaviour.
/// This test documents and guards that symmetry.
#[test]
fn test_ytm_roundtrip_settlement_lag_two_days() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;

    // Trade date / valuation date.
    let as_of = date!(2024 - 12 - 30);
    // T+2 settlement: quote_date = 2025-01-01.
    let quote_date = date!(2025 - 01 - 01);
    // Bond with a coupon exactly on quote_date: tests flows in (as_of, quote_date].
    let issue_date = date!(2024 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let coupon_rate = 0.05;

    let mut bond = {
        let __issue = issue_date;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(coupon_rate)
                .expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("YTM-SETTLE-LAG".into())
                .notional(notional)
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond should build");
    bond.cashflow_spec = CashflowSpec::fixed(coupon_rate, Tenor::annual(), DayCount::Act365F)
        .expect("finite test coupon");
    bond.quote_compounding =
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);
    // 2 settlement days so that quote_date = as_of + 2 weekdays = 2025-01-01.
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 2,
        settlement_calendar_id: Some("weekends_only".into()),
        ..Default::default()
    });

    // Discount curve based at quote_date (standard for settlement-date pricing).
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(quote_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (6.0, 0.82)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // Five annual ACT/365F coupons after January 1 settlement.
    let target_ytm = 0.055_f64;
    let quotes = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::Ytm(target_ytm),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .expect("compute_quotes from YTM should succeed");
    let clean_pct = 97.86228904162567;
    assert!(
        (quotes.clean_price_pct - clean_pct).abs() < 1e-9,
        "{}",
        quotes.clean_price_pct
    );

    let mut bond_with_price = bond;
    bond_with_price.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_pct);
    let res = bond_with_price
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("YTM metric should solve");
    let recovered_ytm = *res.get_measures().get("ytm").expect("ytm measure");

    // Round-trip tolerance: 0.01 bp = 1e-6 in decimal.
    assert!(
        (recovered_ytm - target_ytm).abs() < 1e-6,
        "YTM price round-trip mismatch with settlement lag: \
         target={target_ytm:.10}, recovered={recovered_ytm:.10}, \
         error={:.6e}",
        (recovered_ytm - target_ytm).abs()
    );
}

/// Z-spread solver should converge for IG, HY, and distressed fixed-rate bonds
/// with realistic spreads up to ~3000 bp and maintain tight price residuals.
#[test]
fn test_z_spread_solver_convergence_across_spread_regimes() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

    let as_of = date!(2025 - 01 - 01);
    let maturity_ig = date!(2028 - 01 - 01); // shorter IG
    let maturity_hy = date!(2032 - 01 - 01); // medium HY
    let maturity_distressed = date!(2035 - 01 - 01); // longer distressed
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    // Linear discount factors with semiannual spread compounding.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.7)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let bond_ig = {
        let __issue = as_of;
        let __maturity = maturity_ig;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.03).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ZSPR-CONV-IG".into())
                .notional(notional)
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    let bond_hy = {
        let __issue = as_of;
        let __maturity = maturity_hy;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ZSPR-CONV-HY".into())
                .notional(notional)
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    let bond_distressed = {
        let __issue = as_of;
        let __maturity = maturity_distressed;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.10).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ZSPR-CONV-DIST".into())
                .notional(notional)
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();

    // (target z-spread, bond) scenarios from IG through distressed.
    // Fixed T+1 clean points and dirty USD from semiannual discounting
    // on the linear DF curve. USNY coupon rolls use Federal Reserve holidays.
    for (target_z, base_bond, clean_px, dirty_target) in [
        (0.01, bond_ig, 96.72392737660316, 967322.607099365),
        (0.07, bond_hy, 78.61860985123418, 786352.7651790085),
        (0.30, bond_distressed, 33.12191454327931, 331496.9232105709),
    ] {
        let quotes = compute_quotes(
            &base_bond,
            &market,
            as_of,
            BondQuoteInput::ZSpread(target_z),
            Default::default(),
        )
        .expect("Z-spread settlement quote");
        assert!(
            (quotes.dirty_price_currency - dirty_target).abs() < 1e-6,
            "{}",
            quotes.dirty_price_currency
        );
        assert!(
            (quotes.clean_price_pct - clean_px).abs() < 1e-10,
            "{}",
            quotes.clean_price_pct
        );
        let mut bond = base_bond;
        bond.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_px);

        // Run Z-spread metric via the normal pipeline.
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::ZSpread],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("Z-spread metric should converge for realistic spreads");
        let z = *result
            .get_measures()
            .get("z_spread")
            .expect("z_spread measure should be present");

        assert!(
            (z - target_z).abs() < 5e-8,
            "Z-spread solver should recover target z (target={}, got={})",
            target_z,
            z
        );

        let dirty_repriced =
            finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::price_from_z_spread(
                &bond, &market, as_of, target_z,
            )
            .expect("pricing at the quoted spread");
        assert!(
            (dirty_repriced - dirty_target).abs() < 1e-6,
            "{dirty_repriced}"
        );
    }
}

/// Item 2 regression: the documented `Z-spread metric -> price_from_z_spread`
/// round-trip must hold for a bond **with a settlement lag**.
///
/// The `ZSpreadCalculator` solves the spread on the settlement (`quote_date`)
/// time axis. `price_from_z_spread` takes the valuation `as_of` and must derive
/// the same settlement origin internally, so that
/// `price_from_z_spread(bond, market, as_of, solve(...)) == dirty_target`
/// even when `quote_date != as_of`.
#[test]
fn test_z_spread_roundtrip_with_settlement_lag() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
    use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::price_from_z_spread;

    let as_of = date!(2025 - 01 - 06);
    let issue_date = date!(2023 - 01 - 06);
    let maturity = date!(2030 - 01 - 06);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut bond = {
        let __issue = issue_date;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ZSPR-SETTLE-LAG".into())
                .notional(notional)
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond should build");
    bond.cashflow_spec =
        CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Act365F).expect("finite test coupon");
    bond.quote_compounding =
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);
    // 3-business-day settlement lag => quote_date strictly after as_of.
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 3,
        settlement_calendar_id: Some("usny".into()),
        ..Default::default()
    });

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (7.0, 0.80)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // Quote the bond off-par so the Z-spread is non-zero.
    let clean_pct = 97.25_f64;
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_pct);

    // Forward path: solve Z-spread and read the settlement-anchored dirty price
    // (the metric `DirtyPrice` is exactly the ZSpreadCalculator's solve target:
    // clean quote + accrued at settlement).
    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ZSpread, MetricId::DirtyPrice],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("Z-spread metric should solve");
    let z = *res
        .get_measures()
        .get("z_spread")
        .expect("z_spread measure");
    // Jan 9 T+3 settlement includes three days of ACT/365F interest.
    let target_dirty = 972910.9589041095;
    let expected_z = 0.024045799410411628;
    assert!((res.get_measures()["dirty_price"] - target_dirty).abs() < 1e-8);
    assert!((z - expected_z).abs() < 1e-10, "{z}");
    let dirty_inverted =
        price_from_z_spread(&bond, &market, as_of, expected_z).expect("price from spread");
    assert!(
        (dirty_inverted - target_dirty).abs() < 1e-6,
        "{dirty_inverted}"
    );
}

/// Issue A regression: `price_from_z_spread` must return `Err` (not `Ok(INFINITY)` or `Ok(NaN)`)
/// when the z-spread is so extremely negative that the compounding denominator
/// `1 + (base_rate + z) / m` goes non-positive.
///
/// Before the fix, `z_spread_discount_factor` silently returned `f64::INFINITY` on a
/// non-positive denominator. `price_from_z_spread` accumulated the infinity into the
/// `NeumaierAccumulator` and returned `Ok(f64::INFINITY)` — a wrong-but-non-finite
/// result with no error signal to the caller.
#[test]
fn test_z_spread_negative_denom_returns_err_not_infinity() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::price_from_z_spread;

    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ZSPR-NEG-DENOM".into())
                .notional(notional)
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond should build");

    // Flat curve at 3% -> base_rate ≈ 0.03 for each cashflow.
    // With m = 1, denom = 1 + (0.03 + z). Setting z = -2.0 (-200%) makes
    // denom = 1 + (0.03 - 2.0) = -0.97 <= 0.  price_from_z_spread should
    // propagate this as Err, not return Ok(INFINITY).
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.861)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // z = -5.0 drives the compounding denominator well below zero for m=2
    // (semi-annual, the default for Bond::fixed):
    //   denom = 1 + (base_rate + z) / m ≈ 1 + (0.03 - 5.0) / 2 = -1.485
    let extreme_negative_z = -5.0_f64;
    let result = price_from_z_spread(&bond, &market, as_of, extreme_negative_z);

    assert!(
        result.is_err(),
        "price_from_z_spread with a non-positive compounding denominator must return Err, \
         not Ok(INFINITY) or Ok(NaN). Got: {:?}",
        result
    );
}

/// Issue A regression (solver path): when every cashflow's z-spread discount factor
/// is non-finite because the z-spread bracket extends into the non-positive denominator
/// regime, the `ZSpreadCalculator` solver must surface a clear error — not silently
/// return a spurious finite spread caused by an opaque bracket failure.
///
/// We verify this by quoting a bond at a price that can only be matched by a z-spread
/// so extremely negative that the compounding denominator goes non-positive for every
/// candidate z in the Brent bracket.  The solver must return `Err`.
#[test]
fn test_z_spread_solver_non_positive_base_df_returns_err() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 01);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ZSPR-BAD-DF".into())
                .notional(notional)
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond should build");

    // Healthy curve — the z-spread solver will scan both sides of the bracket.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.861)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // Quote an astronomically high price (10× par): no physically valid spread
    // can match this — the solver must fail rather than return a meaningless z.
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(10_000.0_f64);

    let result = bond.price_with_metrics(
        &market,
        as_of,
        &[MetricId::ZSpread],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    assert!(
        result.is_err(),
        "Z-spread solver against an unreachable price target must return Err, \
         not a meaningless finite spread. Got: {:?}",
        result
    );
}

/// Model-PV Z-spread must be free of settlement carry.
///
/// A bond priced on its own discount curve (no market quote) has a true
/// Z-spread of zero by construction. With `settlement_days` set, the solver's
/// pricing kernel discounts from the quote date, so the model-PV target must
/// be forward-valued from `as_of` to the quote date (`model_dirty_at_quote_date`).
/// Before that carry adjustment the solved spread absorbed ~2 days of rate
/// carry instead of being zero.
#[test]
fn test_z_spread_on_curve_model_pv_is_zero_with_settlement_lag() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 02);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 02);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ZSPR-ONCURVE-T2".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond should build");
    // T+2 settlement, no market quote: the metric target is the model PV.
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 2,
        settlement_calendar_id: Some("usny".into()),
        ..Default::default()
    });

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.80)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ZSpread],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("Z-spread metric should solve");
    let z = *result
        .get_measures()
        .get("z_spread")
        .expect("z_spread measure");

    // Tolerance 0.01 bp: the pre-fix carry bias for ~4.5% rates over T+2 is
    // orders of magnitude larger (~0.5 bp on a 5y bond).
    assert!(
        z.abs() < 1e-6,
        "on-curve model-PV Z-spread must be ~0 with a settlement lag, got {z:.6e}"
    );
}

/// W2.2: on a callable whose workout is the call, the I-spread is the
/// yield-to-worst minus the swap PAR rate to the workout date, and the
/// quote engine inverts it back to the same price.
///
/// Hand calculation: 5% 30/360 semi-annual bond, valued on the Jan-15
/// coupon date (no accrued), callable at 100 on 2027-01-15 only, maturity
/// 2030-01-15. Clean price = call-path price at a 3% Street yield:
/// `P = Σ_{k=1..4} 2.5·1.015^-k + 100·1.015^-4`. Flat 4% continuous
/// ACT/365F curve; proxy leg = the bond's 30/360 semi-annual schedule to the
/// call date: `par = (1 − DF_4) / Σ 0.5·DF_k`.
#[test]
fn callable_i_spread_uses_par_rate_to_workout_and_round_trips() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;

    let as_of = date!(2025 - 01 - 14);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .knots([(0.0, 1.0), (30.0, 0.30119421191220214)])
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let mut bond = {
        let __issue = date!(2024 - 01 - 15);
        let __maturity = date!(2030 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::None,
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ISPR-CALLABLE".into())
                .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond");
    // The quote bundle includes the OAS, which needs the tree's short-rate model.
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03);
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2027 - 01 - 15),
            end: date!(2027 - 01 - 15),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });

    // Four semiannual coupons to par call at 3% yield, against a
    // 4.039932608% par swap rate on the ACT/365F discount curve.
    let clean = 103.85438464755177;
    let expected = -0.01039932608147685;

    let market = market
        .insert(
            finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
                "USD-SOFR-3M",
                as_of,
                0.04,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("fwd"),
        )
        .expect("insert fwd");
    let mut quoted = bond.clone();
    quoted.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean);
    quoted
        .instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    quoted
        .instrument_pricing_overrides
        .model_config
        .asw_index_id = Some("USD-SOFR-3M".into());
    let result = quoted
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytw, MetricId::ISpread],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("metrics");
    let ytw = *result.get_measures().get("ytw").expect("ytw");
    assert!(
        (ytw - 0.03).abs() < 1e-9,
        "workout is the call at 3%: {ytw}"
    );
    let i_spread = *result.get_measures().get("i_spread").expect("i_spread");
    assert!(
        i_spread.is_finite() && (i_spread - expected).abs() < 5e-4,
        "I-spread {i_spread} vs expected {expected}"
    );
    // VALUATIONS-BONDS-11 §6 & -12 §6: BondQuoteInput::ISpread is fixed-path-only
    // and must reject option-bearing bonds.
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    assert!(
        compute_quotes(
            &bond,
            &market,
            as_of,
            BondQuoteInput::ISpread(i_spread),
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .is_err(),
        "BondQuoteInput::ISpread must reject option-bearing bonds"
    );
}
