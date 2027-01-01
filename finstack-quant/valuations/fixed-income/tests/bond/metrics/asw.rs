//! Tests for asset swap (ASW) metrics.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
use finstack_quant_valuations_fixed_income::FIXED_INCOME;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
use std::sync::Arc;
use time::macros::date;

fn simple_discount_curve(id: &str, as_of: finstack_quant_core::dates::Date) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.9)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

fn simple_fixed_bond(as_of: finstack_quant_core::dates::Date) -> Bond {
    {
        let __issue = as_of;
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
                .id("ASW-TEST".into())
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
    .expect("Test bond creation should succeed")
}

fn simple_forward_curve(id: &str, as_of: finstack_quant_core::dates::Date) -> ForwardCurve {
    ForwardCurve::builder(id)
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.5, 0.980198673306755),
            (0.78125, 0.969190642154843),
            (1.0625, 0.958222013252738),
            (1.34375, 0.947294257757767),
            (1.625, 0.936408819398875),
            (1.90625, 0.925567114284795),
            (2.1875, 0.914770530726466),
            (2.46875, 0.904020429073654),
            (2.75, 0.893318141565682),
            (3.03125, 0.882664972196188),
            (3.3125, 0.872062196591816),
            (3.59375, 0.861511061904742),
            (3.875, 0.85101278671892),
            (4.15625, 0.840568560969936),
            (4.4375, 0.830179545878352),
            (4.71875, 0.819846873896397),
            (5.0, 0.809571648667887),
            (5.3125, 0.798227744511339),
            (5.625, 0.786965937854089),
            (5.9375, 0.775787254371116),
            (6.25, 0.764692681039293),
            (6.5625, 0.753683166304304),
            (6.875, 0.742759620263856),
            (7.1875, 0.731922914866853),
            (7.5, 0.721173884128187),
            (7.8125, 0.710513324358785),
            (8.125, 0.699941994410566),
            (8.4375, 0.689460615935943),
            (8.75, 0.679069873661504),
            (9.0625, 0.668770415675498),
            (9.375, 0.658562853728759),
            (9.6875, 0.648447763548691),
            (10.0, 0.63842568516592),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

#[test]
fn test_asw_par_tracks_coupon_minus_par_rate() {
    let as_of = date!(2025 - 01 - 15);
    let mut bond = simple_fixed_bond(as_of);
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());

    let disc = simple_discount_curve("USD-OIS", as_of);
    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, 0.90)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("fwd");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert fwd");

    let registry = FIXED_INCOME.metrics();
    let mut ctx = MetricContext::new(
        Arc::new(bond),
        Arc::new(market),
        as_of,
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        MetricContext::default_config(),
    );

    let asw_par = *registry
        .compute(&[MetricId::ASWPar], &mut ctx)
        .expect("ASW par")
        .get(&MetricId::ASWPar)
        .expect("ASW par result");

    // Buyer-side price-aware par ASW at synthetic par base_value = 100.0
    // on the 0.90 five-year curve with explicit matching USD-SOFR-3M projection.
    assert!(
        asw_par.is_finite() && asw_par > 0.025 && asw_par < 0.035,
        "ASW par {asw_par}"
    );
}

#[test]
fn test_asw_market_tightens_when_price_rises() {
    let as_of = date!(2025 - 01 - 15);
    let mut rich_bond = simple_fixed_bond(as_of);
    rich_bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(101.0);
    rich_bond
        .instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    rich_bond
        .instrument_pricing_overrides
        .model_config
        .asw_index_id = Some("USD-SOFR-3M".into());

    let mut cheap_bond = simple_fixed_bond(as_of);
    cheap_bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.0);
    cheap_bond
        .instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    cheap_bond
        .instrument_pricing_overrides
        .model_config
        .asw_index_id = Some("USD-SOFR-3M".into());

    let disc = simple_discount_curve("USD-OIS", as_of);
    let fwd = simple_forward_curve("USD-SOFR-3M", as_of);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert fwd");

    let registry = FIXED_INCOME.metrics();

    let mut ctx_rich = MetricContext::new(
        Arc::new(rich_bond),
        Arc::new(market.clone()),
        as_of,
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        MetricContext::default_config(),
    );
    let asw_rich = *registry
        .compute(&[MetricId::ASWMarket], &mut ctx_rich)
        .expect("ASW rich")
        .get(&MetricId::ASWMarket)
        .expect("ASW rich result");

    let mut ctx_cheap = MetricContext::new(
        Arc::new(cheap_bond),
        Arc::new(market),
        as_of,
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        MetricContext::default_config(),
    );
    let asw_cheap = *registry
        .compute(&[MetricId::ASWMarket], &mut ctx_cheap)
        .expect("ASW cheap")
        .get(&MetricId::ASWMarket)
        .expect("ASW cheap result");

    // ASW should respond to price changes (non-degenerate sensitivity).
    assert_ne!(asw_rich, asw_cheap, "ASW should move with price changes");
    assert!(
        (asw_rich - asw_cheap).abs() > 1e-4,
        "ASW difference should be economically meaningful: rich={asw_rich}, cheap={asw_cheap}"
    );
}

/// The upfront payment is amortized over the quarterly ACT/360 floating
/// annuity. The bond pays semiannually on 30/360 and the discount curve uses
/// ACT/365F, so substituting either other annuity changes the spread.
#[test]
fn test_asw_market_fallback_amortizes_upfront_over_float_annuity() {
    let as_of = date!(2025 - 01 - 15);
    let clean_px = 97.0;
    let mut bond = simple_fixed_bond(as_of);
    // Quote on the valuation date (no settlement lag) so the test schedule
    // anchors at `as_of` exactly like the calculator's quote date, and
    // accrued is zero (valuation on the issue date).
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
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_px);

    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, 0.9)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build");
    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, 0.9)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve should build");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert forward curve");

    // VALUATIONS-BONDS-13 §4: single-curve DF telescoping is disabled without explicit forward curve.
    let registry = FIXED_INCOME.metrics();
    let mut ctx_err = MetricContext::new(
        Arc::new(bond.clone()),
        Arc::new(market.clone()),
        as_of,
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        MetricContext::default_config(),
    );
    assert!(
        registry
            .compute(&[MetricId::ASWMarket], &mut ctx_err)
            .is_err(),
        "missing asw_forward_curve_id must be rejected"
    );

    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    let mut ctx = MetricContext::new(
        Arc::new(bond),
        Arc::new(market),
        as_of,
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        MetricContext::default_config(),
    );
    let asw_mkt = *registry
        .compute(&[MetricId::ASWMarket], &mut ctx)
        .expect("ASW market with explicit matching forward curve should succeed")
        .get(&MetricId::ASWMarket)
        .expect("ASW market result");

    // Buyer-side market (proceeds) ASW (Decision #2 B1):
    // (P/N_0)(F_amort + s*Ann_amort) = C_pv + (1 - P/N_0)*A_pv.
    assert!(
        asw_mkt.is_finite() && (asw_mkt - 0.03563786850764772).abs() < 1e-12,
        "proceeds ASW must match exact market formula, got {asw_mkt}"
    );
}

#[test]
fn test_asw_par_metric_rejects_matured_schedule() {
    let issue = date!(2020 - 01 - 15);
    let maturity = date!(2025 - 01 - 15);
    let as_of = maturity;

    let bond = {
        let __issue = issue;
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
                .id("ASW-PAR-METRIC-MATURED".into())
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

    let disc = simple_discount_curve("USD-OIS", issue);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let registry = FIXED_INCOME.metrics();

    let mut ctx = MetricContext::new(
        Arc::new(bond),
        Arc::new(market),
        as_of,
        Money::new(0.0, Currency::USD).expect("valid money fixture"),
        MetricContext::default_config(),
    );
    let err = registry
        .compute(&[MetricId::ASWPar], &mut ctx)
        .expect_err("matured schedule should fail");
    let msg = format!("{err}");
    assert!(
        msg.contains("positive principal outstanding at settlement"),
        "unexpected error: {msg}"
    );
}

#[test]
fn test_asw_market_metric_rejects_matured_schedule() {
    let issue = date!(2020 - 01 - 15);
    let maturity = date!(2025 - 01 - 15);
    let as_of = maturity;

    let mut bond = {
        let __issue = issue;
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
                .id("ASW-MKT-METRIC-MATURED".into())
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
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);

    let disc = simple_discount_curve("USD-OIS", issue);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let registry = FIXED_INCOME.metrics();

    let mut ctx = MetricContext::new(
        Arc::new(bond),
        Arc::new(market),
        as_of,
        Money::new(0.0, Currency::USD).expect("valid money fixture"),
        MetricContext::default_config(),
    );
    let err = registry
        .compute(&[MetricId::ASWMarket], &mut ctx)
        .expect_err("matured schedule should fail");
    let msg = format!("{err}");
    assert!(
        msg.contains("positive principal outstanding at settlement"),
        "unexpected error: {msg}"
    );
}

#[test]
fn test_asw_par_with_forward_day_count_override_changes_result() {
    let as_of = date!(2025 - 01 - 15);
    let mut bond = simple_fixed_bond(as_of);
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    let disc = simple_discount_curve("USD-OIS", as_of);
    let fwd = simple_forward_curve("USD-SOFR-3M", as_of);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let par_default = finstack_quant_valuations_fixed_income::bond::asw_par_with_forward(
        &bond,
        &market,
        as_of,
        "USD-SOFR-3M",
        0.0,
        bond.notional.amount(),
        None,
    )
    .expect("par asw default");

    let par_act365f = finstack_quant_valuations_fixed_income::bond::asw_par_with_forward(
        &bond,
        &market,
        as_of,
        "USD-SOFR-3M",
        0.0,
        bond.notional.amount(),
        Some(DayCount::Act365F),
    )
    .expect("par asw override");

    // Under VALUATIONS-BONDS-13, the fixed leg mirrors actual contractual
    // entitled coupon cash PV rather than re-accruing via `fixed_leg_day_count`.
    assert!(
        par_default.is_finite() && par_act365f.is_finite(),
        "ASW par with forward should be finite"
    );
    assert!(
        (par_default - par_act365f).abs() < 1e-12,
        "fixed_leg_day_count must not alter contractual bond coupon cash PV"
    );
}

#[test]
fn test_asw_market_with_forward_requires_dirty_price() {
    let as_of = date!(2025 - 01 - 15);
    let mut bond = simple_fixed_bond(as_of);
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    let disc = simple_discount_curve("USD-OIS", as_of);
    let fwd = simple_forward_curve("USD-SOFR-3M", as_of);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let err = finstack_quant_valuations_fixed_income::bond::asw_market_with_forward(
        &bond,
        &market,
        as_of,
        "USD-SOFR-3M",
        0.0,
        None,
        None,
    )
    .expect_err("should require dirty price");

    let msg = format!("{err}");
    assert!(
        msg.contains("dirty_price_currency"),
        "expected missing dirty price error, got {msg}"
    );
}

#[test]
fn test_asw_market_with_forward_moves_with_dirty_price() {
    let as_of = date!(2025 - 01 - 15);
    let mut bond = simple_fixed_bond(as_of);
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    let disc = simple_discount_curve("USD-OIS", as_of);
    let fwd = simple_forward_curve("USD-SOFR-3M", as_of);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let par_asw = finstack_quant_valuations_fixed_income::bond::asw_par_with_forward(
        &bond,
        &market,
        as_of,
        "USD-SOFR-3M",
        0.0,
        bond.notional.amount(),
        None,
    )
    .expect("par asw");

    let ann_asw_par_px = finstack_quant_valuations_fixed_income::bond::asw_market_with_forward(
        &bond,
        &market,
        as_of,
        "USD-SOFR-3M",
        0.0,
        Some(bond.notional.amount()),
        None,
    )
    .expect("asw mkt at par");

    let rich_asw = finstack_quant_valuations_fixed_income::bond::asw_market_with_forward(
        &bond,
        &market,
        as_of,
        "USD-SOFR-3M",
        0.0,
        Some(101.0),
        None,
    )
    .expect("asw rich");

    assert!(
        (ann_asw_par_px - par_asw).abs() < 1e-10,
        "Market ASW at par price should match par ASW"
    );
    assert!(
        rich_asw < ann_asw_par_px,
        "Higher dirty price should tighten ASW per forward formula"
    );
}

#[test]
fn test_asw_par_forward_rejects_zero_notional() {
    let as_of = date!(2025 - 01 - 15);
    let mut bond = simple_fixed_bond(as_of);
    bond.notional = Money::new(0.0, Currency::USD).expect("valid money fixture");

    let disc = simple_discount_curve("USD-OIS", as_of);
    let fwd = simple_forward_curve("USD-SOFR-3M", as_of);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let err = finstack_quant_valuations_fixed_income::bond::asw_par_with_forward(
        &bond,
        &market,
        as_of,
        "USD-SOFR-3M",
        0.0,
        100.0,
        None,
    )
    .expect_err("zero notional must be rejected under VALUATIONS-BONDS-13");

    assert!(
        err.to_string()
            .contains("positive principal outstanding at settlement"),
        "unexpected error: {err}"
    );
}

#[test]
fn test_asw_par_forward_rejects_matured_schedule() {
    let issue = date!(2020 - 01 - 15);
    let maturity = date!(2025 - 01 - 15);
    let as_of = maturity;

    let bond = {
        let __issue = issue;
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
                .id("ASW-PAR-MATURED".into())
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

    let disc = simple_discount_curve("USD-OIS", issue);
    let fwd = simple_forward_curve("USD-SOFR-3M", issue);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let err = finstack_quant_valuations_fixed_income::bond::asw_par_with_forward(
        &bond,
        &market,
        as_of,
        "USD-SOFR-3M",
        0.0,
        100.0,
        None,
    )
    .expect_err("matured schedule should fail");
    let msg = format!("{err}");
    assert!(
        msg.contains("positive principal outstanding at settlement"),
        "unexpected error: {msg}"
    );
}

#[test]
fn test_asw_market_forward_rejects_matured_schedule() {
    let issue = date!(2020 - 01 - 15);
    let maturity = date!(2025 - 01 - 15);
    let as_of = maturity;

    let bond = {
        let __issue = issue;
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
                .id("ASW-MKT-MATURED".into())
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

    let disc = simple_discount_curve("USD-OIS", issue);
    let fwd = simple_forward_curve("USD-SOFR-3M", issue);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let err = finstack_quant_valuations_fixed_income::bond::asw_market_with_forward(
        &bond,
        &market,
        as_of,
        "USD-SOFR-3M",
        0.0,
        Some(bond.notional.amount()),
        None,
    )
    .expect_err("matured schedule should fail");
    let msg = format!("{err}");
    assert!(
        msg.contains("positive principal outstanding at settlement"),
        "unexpected error: {msg}"
    );
}

#[test]
fn seasoned_asw_keeps_full_next_coupon_and_inverts_on_same_basis() {
    use finstack_quant_core::dates::{BusinessDayConvention, StubKind, Tenor};
    use finstack_quant_core::types::Rate;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_fixed_income::BondQuoteInput;
    use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::compute_quotes;
    let as_of = date!(2025 - 07 - 01);
    let mut bond = {
        let __issue = date!(2025 - 01 - 01);
        let __maturity = date!(2026 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.06).unwrap();
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::ShortBack,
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
                .id("ASW-SEASONED".into())
                .notional(Money::new(100.0, Currency::USD).unwrap())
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
                .discount_curve_id("D".into())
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
    let CashflowSpec::Fixed(spec) = &mut bond.cashflow_spec else {
        panic!("fixed bond")
    };
    spec.schedule
        .update(|input| input.frequency = Tenor::annual())
        .expect("valid schedule update");
    spec.schedule
        .update(|input| input.day_count = DayCount::Thirty360)
        .expect("valid schedule update");
    spec.schedule
        .update(|input| input.business_day_convention = BusinessDayConvention::Unadjusted)
        .expect("valid schedule update");
    bond.quote_compounding =
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("D")
                .base_date(as_of)
                .knots([(0.0, 1.0), (5.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve")
        .insert(
            ForwardCurve::builder("USD-SOFR-3M")
                .base_date(as_of)
                .knots([(0.0, 1.0), (5.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert fwd");
    let quotes = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::DirtyPriceCurrency(106.0),
        PricingOptions::default(),
    )
    .unwrap();
    assert!(
        quotes.asw_market.unwrap().abs() < 1e-12,
        "all six coupon dollars remain entitled"
    );
    let inverse = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::AswMarket(0.0),
        PricingOptions::default(),
    )
    .unwrap();
    assert!((inverse.dirty_price_currency - 106.0).abs() < 1e-10);
}

/// Amortizing bonds use the amortizing swap structure (Decision #2 A1/B1),
/// while PIK bonds remain refused (Decision #2 C1).
#[test]
fn forward_asw_helpers_admit_amortizing_and_refuse_pik() {
    use finstack_quant_cashflows::builder::{AmortizationSpec, CouponType};
    use finstack_quant_valuations_fixed_income::bond::{
        asw_market_with_forward, asw_par_with_forward,
    };
    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(simple_discount_curve("USD-OIS", as_of))
        .expect("insert market curve")
        .insert(simple_forward_curve("USD-SOFR-3M", as_of))
        .expect("insert market curve");

    let mut amort = simple_fixed_bond(as_of);
    amort.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    amort.cashflow_spec = CashflowSpec::amortizing(
        amort.cashflow_spec.clone(),
        AmortizationSpec::LinearTo {
            final_notional: Money::new(40.0, Currency::USD).expect("money"),
        },
    );
    let par = asw_par_with_forward(&amort, &market, as_of, "USD-SOFR-3M", 0.0, 100.0, None)
        .expect("amortizing par ASW");
    let mkt = asw_market_with_forward(
        &amort,
        &market,
        as_of,
        "USD-SOFR-3M",
        0.0,
        Some(100.0),
        None,
    )
    .expect("amortizing market ASW at par");
    assert!(
        (par - mkt).abs() < 1e-12,
        "par {par} == market {mkt} at P=N0"
    );

    let mut pik = simple_fixed_bond(as_of);
    pik.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    if let CashflowSpec::Fixed(spec) = &mut pik.cashflow_spec {
        spec.coupon_type = CouponType::Pik;
    }
    for result in [
        asw_par_with_forward(&pik, &market, as_of, "USD-SOFR-3M", 0.0, 100.0, None),
        asw_market_with_forward(&pik, &market, as_of, "USD-SOFR-3M", 0.0, Some(100.0), None),
    ] {
        let message = result.expect_err("PIK refused").to_string();
        assert!(message.contains("PIK"), "{message}");
    }
}

/// Independent rational arithmetic verification of Decision #2 A1 & B1
/// amortizing asset-swap formulas (`N_0 = 100`, `C_1 = 6, A_1 = 50`,
/// `C_2 = 3, A_2 = 50`, `D_1 = 0.96, D_2 = 0.92`, `L_1 = 4%, L_2 = 5%`).
#[test]
fn decision_2_amortizing_asw_exact_rational_values_and_single_curve_identity() {
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_core::dates::{BusinessDayConvention, StubKind, Tenor};
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_fixed_income::BondQuoteInput;
    use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::compute_quotes;

    // 2025-01-01 -> 2026-01-01 (365d) -> 2027-01-01 (365d), 1Y = 365/365 with Act365F.
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let mut fixed = CashflowSpec::fixed(0.06, Tenor::annual(), DayCount::Act365F).expect("spec");
    if let CashflowSpec::Fixed(spec) = &mut fixed {
        spec.schedule
            .update(|input| {
                input.business_day_convention = BusinessDayConvention::Unadjusted;
                input.stub = StubKind::None;
                input.calendar_id = Some("weekends_only".into());
            })
            .expect("schedule");
    }
    let mut bond = Bond::builder()
        .id("DECISION-2-AMORT".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(CashflowSpec::amortizing(
            fixed,
            AmortizationSpec::LinearTo {
                final_notional: Money::new(0.0, Currency::USD).expect("zero"),
            },
        ))
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id("DISC".into())
        .build()
        .expect("amortizing bond");
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-1Y".into());

    let disc = DiscountCurve::builder("DISC")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96), (2.0, 0.92)])
        .interp(InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    // Explicit matching forward curve on identical knots: L_1 = 1/24, L_2 = 1/23 -> F_amort_par = 6.00, Ann = 142.00.
    let matching_fwd = ForwardCurve::builder("FWD-MATCH")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96), (2.0, 0.92)])
        .interp(InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("matching fwd");
    let single_market = MarketContext::new()
        .insert(disc)
        .expect("insert disc")
        .insert(matching_fwd)
        .expect("insert matching fwd");
    let mut single_bond = bond;
    single_bond
        .instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("FWD-MATCH".into());
    single_bond
        .instrument_pricing_overrides
        .model_config
        .asw_index_id = None;
    let spec_match = finstack_quant_valuations_fixed_income::bond::AswSwapLegSpec {
        float_forward_curve_id: Some("FWD-MATCH".into()),
        float_frequency: Some(Tenor::annual()),
        float_day_count: Some(DayCount::Act365F),
        float_stub: Some(StubKind::ShortBack),
        float_business_day_convention: Some(BusinessDayConvention::Unadjusted),
        float_calendar_id: Some("weekends_only".into()),
        ..Default::default()
    };
    let par_96 = finstack_quant_valuations_fixed_income::bond::asw_par_with_spec(
        &single_bond,
        &single_market,
        as_of,
        96.0,
        &spec_match,
    )
    .expect("par 96");
    let mkt_96 = finstack_quant_valuations_fixed_income::bond::asw_market_with_spec(
        &single_bond,
        &single_market,
        as_of,
        96.0,
        &spec_match,
    )
    .expect("mkt 96");
    // Independent exact rational values: par = 6.52/142, mkt = (100/96) * par.
    assert!(
        (par_96 * 10_000.0 - 459.154_929_577_464_8).abs() < 1e-6,
        "par={par_96}"
    );
    assert!(
        (mkt_96 * 10_000.0 - 478.286_384_976_525_8).abs() < 1e-6,
        "mkt={mkt_96}"
    );
    assert!((mkt_96 - (100.0 / 96.0) * par_96).abs() < 1e-12);

    // Exact inverse recovery on P=96 and P=104 via USD-SOFR-3M index.
    single_bond
        .instrument_pricing_overrides
        .model_config
        .asw_index_id = Some("USD-SOFR-3M".into());
    let q_single_96 = compute_quotes(
        &single_bond,
        &single_market,
        as_of,
        BondQuoteInput::DirtyPriceCurrency(96.0),
        PricingOptions::default(),
    )
    .expect("single curve 96");
    let inv_96 = compute_quotes(
        &single_bond,
        &single_market,
        as_of,
        BondQuoteInput::AswMarket(q_single_96.asw_market.expect("asw_market 96")),
        PricingOptions::default(),
    )
    .expect("inverse 96");
    assert!((inv_96.dirty_price_currency - 96.0).abs() < 1e-9);

    let q_single_104 = compute_quotes(
        &single_bond,
        &single_market,
        as_of,
        BondQuoteInput::DirtyPriceCurrency(104.0),
        PricingOptions::default(),
    )
    .expect("single curve 104");
    let mkt_104 = q_single_104.asw_market.expect("market 104");
    let inv_104 = compute_quotes(
        &single_bond,
        &single_market,
        as_of,
        BondQuoteInput::AswMarket(mkt_104),
        PricingOptions::default(),
    )
    .expect("inverse 104");
    assert!((inv_104.dirty_price_currency - 104.0).abs() < 1e-9);

    // Dual-curve check: L_1 = 4%, L_2 = 5% (independent overnight forward curve).
    // Exact rational values (N_0=100, C_1=6, A_1=50, C_2=3, A_2=50, D_1=0.96, D_2=0.92):
    //   C_pv = 8.52, A_pv = 94.0, F_amort = 6.14, Ann_amort = 142.0
    //   P = 96  -> s_par = 6.38/142 = 449.295775 bp, s_mkt = 468.427230 bp
    //   P = 104 -> s_par = -1.62/142 = -114.084507 bp, s_mkt = -110.075840 bp
    // GBP-SONIA-OIS uses Act365F/1Y so pseudo-DF knots [1, 1/1.04, 1/(1.04*1.05)]
    // telescope via u_i = prod(1 + r*w) - 1 to exact 4% and 5% period rates.
    // Use Mon/Tue/Wed Jan 6 dates so period boundaries do not fall on UK holidays.
    let dual_as_of = date!(2025 - 01 - 06);
    let dual_maturity = date!(2027 - 01 - 06);
    let mut dual_fixed =
        CashflowSpec::fixed(0.06, Tenor::annual(), DayCount::Act365F).expect("spec");
    if let CashflowSpec::Fixed(spec) = &mut dual_fixed {
        spec.schedule
            .update(|input| {
                input.business_day_convention = BusinessDayConvention::Unadjusted;
                input.stub = StubKind::None;
                input.calendar_id = Some("weekends_only".into());
            })
            .expect("schedule");
    }
    let mut dual_bond = Bond::builder()
        .id("DECISION-2-AMORT-DUAL".into())
        .notional(Money::from((100_i64, Currency::GBP)))
        .issue_date(dual_as_of)
        .maturity(dual_maturity)
        .cashflow_spec(CashflowSpec::amortizing(
            dual_fixed,
            AmortizationSpec::LinearTo {
                final_notional: Money::new(0.0, Currency::GBP).expect("zero"),
            },
        ))
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id("DISC".into())
        .build()
        .expect("dual amortizing bond");
    dual_bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    dual_bond
        .instrument_pricing_overrides
        .model_config
        .asw_index_id = Some("GBP-SONIA-OIS".into());
    dual_bond
        .instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("GBP-SONIA-OIS".into());
    let dual_disc = DiscountCurve::builder("DISC")
        .base_date(dual_as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96), (2.0, 0.92)])
        .interp(InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("dual disc");
    let fwd =
        finstack_quant_core::market_data::term_structures::ForwardCurve::builder("GBP-SONIA-OIS")
            .base_date(dual_as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 1.0 / 1.04), (2.0, 1.0 / (1.04 * 1.05))])
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("fwd");
    let dual_market = MarketContext::new()
        .insert(dual_disc)
        .expect("insert dual disc")
        .insert(fwd)
        .expect("insert fwd");

    for (price, exp_par_bp, exp_mkt_bp) in [
        (96.0, 449.295_774_647_887_36, 468.427_230_046_948_35),
        (104.0, -114.084_507_042_253_52, -110.075_839_653_304_44),
    ] {
        let q = compute_quotes(
            &dual_bond,
            &dual_market,
            dual_as_of,
            BondQuoteInput::DirtyPriceCurrency(price),
            PricingOptions::default(),
        )
        .expect("dual curve quotes");
        let s_par = q.asw_par.expect("dual par");
        let s_mkt = q.asw_market.expect("dual mkt");
        assert!(
            (s_par * 10_000.0 - exp_par_bp).abs() < 1e-6,
            "P={price} par={} bp, expected {exp_par_bp} bp",
            s_par * 10_000.0
        );
        assert!(
            (s_mkt * 10_000.0 - exp_mkt_bp).abs() < 1e-6,
            "P={price} mkt={} bp, expected {exp_mkt_bp} bp",
            s_mkt * 10_000.0
        );
        let inv = compute_quotes(
            &dual_bond,
            &dual_market,
            dual_as_of,
            BondQuoteInput::AswMarket(s_mkt),
            PricingOptions::default(),
        )
        .expect("dual curve inverse");
        assert!(
            (inv.dirty_price_currency - price).abs() < 1e-9,
            "P={price} inverse={}",
            inv.dirty_price_currency
        );
    }
}
