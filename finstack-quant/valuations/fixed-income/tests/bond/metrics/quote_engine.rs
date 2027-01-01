//! Bond quote engine round-trip tests for price / yield / spread metrics.
//!
//! These tests verify that using a metric as the *input* to the quote
//! engine (YTM, Z-spread, DM, OAS, ASW Market, I-Spread) produces a
//! price that, when fed back through the standard metrics pipeline,
//! recovers the original metric within tight tolerances.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_fixed_income::BondQuoteInput;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::compute_quotes;
use time::macros::date;

fn build_simple_discount_curve(as_of: finstack_quant_core::dates::Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve builder should succeed in test")
}

#[test]
fn test_quote_engine_roundtrip_ytm_and_zspread_fixed_bond() {
    let as_of = date!(2025 - 01 - 01);
    let bond = {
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
                .id("QE-FIXED".into())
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

    let disc = build_simple_discount_curve(as_of);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // YTM → price → YTM
    let target_ytm = 0.045;
    let quotes_from_ytm = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::Ytm(target_ytm),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .unwrap();
    let clean_pct = quotes_from_ytm.clean_price_pct;

    // Feed the resulting clean price back into the standard metrics pipeline.
    let mut bond_with_price = bond.clone();
    bond_with_price
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(clean_pct);
    let res = bond_with_price
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::ZSpread],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytm_metric = *res.get_measures().get("ytm").unwrap();

    // YTM round-trip tolerance: 1 bp = 1e-4 is reasonable for iterative solvers
    assert!(
        (ytm_metric - target_ytm).abs() < 1e-4,
        "YTM round-trip mismatch: target={}, metric={}",
        target_ytm,
        ytm_metric,
    );

    // Z-spread → price → Z-spread
    let target_z = 0.0123;
    let quotes_from_z = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::ZSpread(target_z),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .unwrap();
    let clean_pct_z = quotes_from_z.clean_price_pct;

    let mut bond_with_price_z = bond;
    bond_with_price_z
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(clean_pct_z);
    let res_z = bond_with_price_z
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ZSpread],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let z_metric = *res_z.get_measures().get("z_spread").unwrap();

    // Z-spread round-trip tolerance: 1 bp = 1e-4 is reasonable for iterative solvers
    assert!(
        (z_metric - target_z).abs() < 1e-4,
        "Z-spread round-trip mismatch: target={}, metric={}",
        target_z,
        z_metric,
    );
}

#[test]
fn test_quote_engine_roundtrip_dm_for_frn() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    // Simple FRN: 3M SOFR + 150bp
    let frn = finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
        finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
            id: "QE-FRN".into(),
            notional,
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 150.into(),
            issue_date: as_of,
            maturity,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
    )
    .unwrap();

    // Flat discount and forward curves.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.6)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let fwd =
        ForwardCurve::flat("USD-SOFR-3M", date!(2024 - 12 - 30), 0.03, DayCount::Act360).unwrap();
    let market = MarketContext::new()
        .insert_series(super::sofr_3m_fixing(date!(2024 - 12 - 30), 0.03))
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let target_dm = 0.01; // 100bp
    let quotes = compute_quotes(
        &frn,
        &market,
        as_of,
        BondQuoteInput::DiscountMargin(target_dm),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .unwrap();
    let clean_pct = quotes.clean_price_pct;

    let mut frn_with_price = frn;
    frn_with_price.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_pct);

    let res = frn_with_price
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let dm_metric = *res.get_measures().get("discount_margin").unwrap();

    assert!(
        (dm_metric - target_dm).abs() < 5e-8,
        "DM round-trip mismatch: target={}, metric={}",
        target_dm,
        dm_metric,
    );
}

#[test]
fn test_quote_engine_roundtrip_oas_and_asw_market_fixed_bond() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

    let as_of = date!(2025 - 01 - 01);
    let bond = {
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
                .id("QE-OAS-ASW".into())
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

    // OAS calculations use short-rate tree which needs a curve with more knots
    // for stable calibration
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.97),
            (2.0, 0.94),
            (3.0, 0.91),
            (5.0, 0.85),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve builder should succeed");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // OAS → price → OAS
    let target_oas = 0.01; // 100bp in decimal
    let quotes_oas = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::Oas(target_oas),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .unwrap();
    let clean_pct_oas = quotes_oas.clean_price_pct;

    let mut bond_with_oas_price = bond.clone();
    bond_with_oas_price.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_pct_oas);
    let res_oas = bond_with_oas_price
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Oas],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let oas_metric = *res_oas.get_measures().get("oas").unwrap();

    // OAS round-trip tolerance: 10 bp = 1e-3 for tree-based pricing
    assert!(
        (oas_metric - target_oas).abs() < 1e-3,
        "OAS round-trip mismatch: target={}, metric={}",
        target_oas,
        oas_metric,
    );

    // ASW Market → price → ASW Market
    let target_asw_mkt = 0.005; // 50bp
    let mut bond_asw = bond;
    bond_asw
        .instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    bond_asw
        .instrument_pricing_overrides
        .model_config
        .asw_index_id = Some("USD-SOFR-3M".into());
    let market_asw = market
        .insert(
            finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
                "USD-SOFR-3M",
                as_of,
                0.04,
                DayCount::Act365F,
            )
            .expect("fwd"),
        )
        .expect("insert fwd");
    let quotes_asw = compute_quotes(
        &bond_asw,
        &market_asw,
        as_of,
        BondQuoteInput::AswMarket(target_asw_mkt),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .unwrap();
    let clean_pct_asw = quotes_asw.clean_price_pct;

    let mut bond_with_asw_price = bond_asw;
    bond_with_asw_price.instrument_pricing_overrides = bond_with_asw_price
        .instrument_pricing_overrides
        .with_quoted_clean_price_pct(clean_pct_asw);
    let res_asw = bond_with_asw_price
        .price_with_metrics(
            &market_asw,
            as_of,
            &[MetricId::ASWMarket],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let asw_metric = *res_asw.get_measures().get("asw_market").unwrap();

    // ASW round-trip tolerance: 1 bp = 1e-4 for iterative solvers
    assert!(
        (asw_metric - target_asw_mkt).abs() < 1e-4,
        "ASW Market round-trip mismatch: target={}, metric={}",
        target_asw_mkt,
        asw_metric,
    );
}

#[test]
fn test_quote_engine_roundtrip_i_spread_fixed_bond() {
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
                .id("QE-ISPR".into())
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
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());

    let disc = build_simple_discount_curve(as_of);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(
            finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
                "USD-SOFR-3M",
                as_of,
                0.04,
                DayCount::Act365F,
            )
            .expect("fwd"),
        )
        .expect("insert fwd");

    let target_ispr = 0.0075; // 75bp
    let quotes = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::ISpread(target_ispr),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .unwrap();
    let clean_pct = quotes.clean_price_pct;

    let mut bond_with_price = bond;
    bond_with_price.instrument_pricing_overrides = bond_with_price
        .instrument_pricing_overrides
        .with_quoted_clean_price_pct(clean_pct);
    let res = bond_with_price
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ISpread],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ispr_metric = *res.get_measures().get("i_spread").unwrap();

    // I-spread round-trip tolerance: 1 bp = 1e-4 is reasonable for iterative solvers
    assert!(
        (ispr_metric - target_ispr).abs() < 1e-4,
        "I-spread round-trip mismatch: target={}, metric={}",
        target_ispr,
        ispr_metric,
    );
}

#[test]
fn test_quote_engine_asw_market_rejects_matured_schedule() {
    let issue = date!(2020 - 01 - 01);
    let maturity = date!(2025 - 01 - 01);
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
                .id("QE-ASW-MATURED".into())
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

    let disc = build_simple_discount_curve(issue);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let err = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::AswMarket(0.005),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .expect_err("ASW market inversion should fail for matured schedule");
    let msg = format!("{err}");
    assert!(
        msg.contains("ASW requires positive face and remaining payments after settlement"),
        "unexpected error: {msg}"
    );
}

#[test]
fn test_quote_engine_spread_and_yield_paths_reprice_to_same_clean_price() {
    let as_of = date!(2025 - 01 - 01);
    let bond = {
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
                .id("QE-SPREAD-INVARIANTS".into())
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

    let mut bond = bond;
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    let disc = build_simple_discount_curve(as_of);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(
            finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
                "USD-SOFR-3M",
                as_of,
                0.04,
                DayCount::Act365F,
            )
            .expect("fwd"),
        )
        .expect("insert fwd");

    // Start from a market clean-price quote and infer all spread/yield views.
    let base_clean_pct = 99.25;
    let base = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::CleanPricePct(base_clean_pct),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .expect("base quote set");

    let ytm = base.ytm.expect("ytm should be available");
    let z = base.z_spread.expect("z-spread should be available");
    let i = base.i_spread.expect("i-spread should be available");

    let from_ytm = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::Ytm(ytm),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .expect("ytm repricing");
    let from_z = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::ZSpread(z),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .expect("z repricing");
    let from_i = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::ISpread(i),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .expect("i repricing");

    // Tight for YTM and Z-spread, looser for I-spread due to proxy par-swap approximation.
    assert!(
        (from_ytm.clean_price_pct - base_clean_pct).abs() < 5e-3,
        "YTM repricing mismatch: base={}, from_ytm={}",
        base_clean_pct,
        from_ytm.clean_price_pct
    );
    assert!(
        (from_z.clean_price_pct - base_clean_pct).abs() < 1e-4,
        "Z-spread repricing mismatch: base={}, from_z={}",
        base_clean_pct,
        from_z.clean_price_pct
    );
    assert!(
        (from_i.clean_price_pct - base_clean_pct).abs() < 2e-2,
        "I-spread repricing mismatch: base={}, from_i={}",
        base_clean_pct,
        from_i.clean_price_pct
    );
}

#[test]
fn test_quote_engine_i_spread_rejects_matured_schedule() {
    let issue = date!(2020 - 01 - 01);
    let maturity = date!(2025 - 01 - 01);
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
                .id("QE-ISPR-MATURED".into())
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

    let disc = build_simple_discount_curve(issue);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let err = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::ISpread(0.005),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .expect_err("I-spread quote inversion should fail for matured schedule");
    let msg = format!("{err}");
    assert!(
        msg.contains("strictly after quote_date") || msg.contains("Invalid date range"),
        "unexpected error: {msg}"
    );
}

// Independent worksheet for the Rust, Python and WASM public quote engines.
// The contract has one remaining principal of 2^50 USD, no coupons and
// settles 15 Jan 2025, exactly two 30/360 years before redemption. Offline
// Decimal (160 digits) gave Street 2*((face/dirty)^(1/4)-1) and Moosmüller
// (face/dirty-1)/2. All listed dirty prices survive per-100 conversion.
// At par both yields vanish. Restate each annual SOFR swap as 2*(sqrt(1+r)-1)
// before linear interpolation at two years, halfway between the pillars.
// The absolute decimal-rate limits allow a few final rounding steps and
// still distinguish lost half-dollar premiums and signed 1e-17 swap rates.
// For independent spread inputs, 100/(1+(restated_par+spread)/2)^4 gave
// identical Decimal targets at 160 and 250 digits. Allow 8e-14 per 100
// for compounding the rounded base four times and converting to percent.
#[test]
fn public_bond_quote_controls() {
    use finstack_quant_core::market_data::context::MarketContextState;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use serde_json::Value;

    let data: Value = serde_json::from_str(include_str!("bond_quote_controls.json")).unwrap();
    let bond: Bond = serde_json::from_value(data["bond"]["instrument"]["spec"].clone()).unwrap();
    let as_of =
        finstack_quant_core::dates::parse_iso_date(data["as_of"].as_str().unwrap()).unwrap();
    let market = |input: &Value| {
        let state: MarketContextState = serde_json::from_value(input.clone()).unwrap();
        MarketContext::try_from(state).unwrap()
    };
    let quote = |market: &MarketContext, input| {
        compute_quotes(&bond, market, as_of, input, PricingOptions::default())
    };
    let base = market(&data["market"]);
    let yields = data["yield_cases"].as_array().unwrap();
    assert_eq!(yields.len(), 5);
    for row in yields {
        let quotes = quote(
            &base,
            BondQuoteInput::DirtyPriceCurrency(row["dirty"].as_f64().unwrap()),
        )
        .unwrap();
        let limit = row["limit"].as_f64().unwrap();
        assert!(
            (quotes.ytm.unwrap() - row["street"].as_f64().unwrap()).abs() < limit,
            "{row}: {quotes:?}"
        );
        assert!(
            (quotes.moosmuller_ytm.unwrap() - row["moosmuller"].as_f64().unwrap()).abs() < limit,
            "{row}: {quotes:?}"
        );
    }

    let par = BondQuoteInput::CleanPricePct(100.);
    let spreads = data["spread_cases"].as_array().unwrap();
    assert_eq!(spreads.len(), 3);
    for row in spreads {
        let mut input = data["market"].clone();
        let curve = &mut input["curves"][0];
        curve["knot_points"] = row["knots"].clone();
        curve["rate_calibration"]["quotes"][0]["swap"]["rate"] = row["one_year"].clone();
        curve["rate_calibration"]["quotes"][1]["swap"]["rate"] = row["three_year"].clone();
        let state = market(&input);
        let quotes = quote(&state, par).unwrap();
        assert_eq!(quotes.ytm.unwrap().to_bits(), 0);
        assert!(
            (quotes.i_spread.unwrap() - row["expected"].as_f64().unwrap()).abs()
                < row["limit"].as_f64().unwrap(),
            "{row}: {quotes:?}"
        );
        let spread = BondQuoteInput::ISpread(row["input_spread"].as_f64().unwrap());
        let price = quote(&state, spread).unwrap().clean_price_pct;
        assert!(
            (price - row["clean_pct"].as_f64().unwrap()).abs() < 8e-14,
            "{row}: {price}"
        );
    }

    let mut invalid = data["market"].clone();
    invalid["curves"][0]["rate_calibration"]["quotes"][0]["swap"]["rate"] = Value::from(-1.1);
    assert!(
        matches!(quote(&market(&invalid), par), Err(finstack_quant_core::Error::Validation(message))
        if message.contains("i_spread") && message.contains("at least -1"))
    );
}
