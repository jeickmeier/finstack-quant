//! Japanese simple yield (単利) metric and quote-engine tests.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::compute_quotes;
use finstack_quant_valuations_fixed_income::bond::{Bond, CashflowSpec};
use finstack_quant_valuations_fixed_income::{BondConvention, BondQuoteInput};
use time::macros::date;

fn flat_jpy_market(as_of: finstack_quant_core::dates::Date) -> MarketContext {
    let curve = DiscountCurve::builder("JPY-JGB")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("JPY discount curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// ACT/365F remaining life is exactly two years on this date pair (non-leap).
fn two_year_jgb_style_bond() -> Bond {
    Bond::builder()
        .id("JGB-SIMPLE".into())
        .notional(Money::new(100.0, Currency::JPY).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2027 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.02, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("JPY-JGB".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
        .build()
        .expect("JGB-style bullet")
}

fn japanese_simple_yield(
    bond: &Bond,
    market: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> f64 {
    *bond
        .price_with_metrics(
            market,
            as_of,
            &[MetricId::JapaneseSimpleYield],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("japanese_simple_yield")
        .get_measures()
        .get("japanese_simple_yield")
        .expect("metric present")
}

#[test]
fn japanese_simple_yield_at_par_equals_coupon() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = two_year_jgb_style_bond();
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);
    let market = flat_jpy_market(as_of);

    let y = japanese_simple_yield(&bond, &market, as_of);
    assert!(
        (y - 0.02).abs() < 1e-12,
        "par 2y 2% simple yield should be 2%, got {y}"
    );
}

#[test]
fn japanese_simple_yield_matches_closed_form_discount() {
    let as_of = date!(2025 - 01 - 01);
    // JSDA two-year 2% coupon discount quote, per JPY 100 at 3%.
    let y = 0.03;
    let dirty_pct = 98.11320754716981;

    let mut bond = two_year_jgb_style_bond();
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(dirty_pct);
    let market = flat_jpy_market(as_of);

    let solved = japanese_simple_yield(&bond, &market, as_of);
    assert!(
        (solved - y).abs() < 1e-12,
        "closed-form discount invert: expected {y}, got {solved}"
    );
}

#[test]
fn japanese_simple_yield_matches_closed_form_premium() {
    let as_of = date!(2025 - 01 - 01);
    // JSDA two-year 2% coupon premium quote, per JPY 100 at 1%.
    let y = 0.01;
    let dirty_pct = 101.96078431372548;

    let mut bond = two_year_jgb_style_bond();
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(dirty_pct);
    let market = flat_jpy_market(as_of);

    let solved = japanese_simple_yield(&bond, &market, as_of);
    assert!(
        (solved - y).abs() < 1e-12,
        "closed-form premium invert: expected {y}, got {solved}"
    );
}

#[test]
fn quote_engine_seeds_from_japanese_simple_yield_without_street_ytm() {
    let as_of = date!(2025 - 01 - 01);
    let bond = two_year_jgb_style_bond();
    let market = flat_jpy_market(as_of);
    let target = 0.03;

    let quotes = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::JapaneseSimpleYield(target),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .expect("quote engine");

    let expected_dirty_pct = 98.11320754716981;
    assert!(
        (quotes.dirty_price_currency - expected_dirty_pct).abs() < 1e-10,
        "dirty {} should match closed form {expected_dirty_pct}",
        quotes.dirty_price_currency
    );
    assert!(
        (quotes.japanese_simple_yield.expect("simple yield") - target).abs() < 1e-12,
        "quote set should echo the Tokyo simple yield"
    );

    let mut priced = bond;
    priced.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(quotes.clean_price_pct);
    let recovered = japanese_simple_yield(&priced, &market, as_of);
    assert!(
        (recovered - target).abs() < 1e-12,
        "price → simple-yield round-trip: expected {target}, got {recovered}"
    );
}

#[test]
fn jgb_street_ytm_is_unchanged_and_distinct_from_simple_yield() {
    let as_of = date!(2025 - 01 - 15);
    let mut bond = {
        let __issue = date!(2025 - 01 - 01);
        let __maturity = date!(2030 - 01 - 01);
        let __conv: finstack_quant_valuations_fixed_income::BondConvention = BondConvention::Jgb;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.02).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: __conv.frequency(),
                    day_count: __conv.day_count(),
                    business_day_convention: __conv.business_day_convention(),
                    calendar_id: Some(
                        __conv
                            .calendar_id()
                            .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
                            .into(),
                    ),
                    stub: __conv.stub_convention(),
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
                .id("JGB-STREET".into())
                .notional(Money::new(100_000_000.0, Currency::JPY).expect("valid money fixture"))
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
                .quote_compounding(__conv.quote_compounding())
                .discount_curve_id("JPY-JGB".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: __conv.settlement_days(),
                        settlement_calendar_id: match __conv {
                            finstack_quant_valuations_fixed_income::BondConvention::UsTreasury
                            | finstack_quant_valuations_fixed_income::BondConvention::UsAgency => {
                                Some("ficc_gsd".into())
                            }
                            _ => __conv
                                .calendar_id()
                                .map(Into::into)
                                .or_else(|| Some("weekends_only".into())),
                        },
                        ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                        ex_coupon_after_record: __conv
                            == finstack_quant_valuations_fixed_income::BondConvention::UkGilt,
                        ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                    },
                )
                .build()
        })
    }
    .expect("JGB");
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.5);
    let market = flat_jpy_market(as_of);

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::JapaneseSimpleYield],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("metrics");
    let street = *result.get_measures().get("ytm").expect("street ytm");
    let simple = *result
        .get_measures()
        .get("japanese_simple_yield")
        .expect("simple yield");

    assert!(street.is_finite(), "Street JGB ytm must remain solvable");
    assert!(simple.is_finite());
    assert!(
        (street - simple).abs() > 1e-6,
        "mid-life JGB Street ytm ({street}) must stay distinct from 単利 ({simple})"
    );
}

#[test]
fn japanese_simple_yield_rejects_non_positive_remaining_life() {
    let as_of = date!(2027 - 01 - 01);
    let mut bond = two_year_jgb_style_bond();
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);
    let market = flat_jpy_market(date!(2025 - 01 - 01));

    let err = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::JapaneseSimpleYield],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("matured bond must reject n <= 0");
    assert!(
        err.to_string().to_lowercase().contains("invalid")
            || err.to_string().to_lowercase().contains("life")
            || err.to_string().to_lowercase().contains("maturity"),
        "unexpected error: {err}"
    );
}

#[test]
fn quote_engine_japanese_simple_yield_rejects_frn() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::math::interp::InterpStyle;

    let as_of = date!(2025 - 01 - 01);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (2.0, 0.95)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(date!(2024 - 12 - 30))
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.996237564514221),
            (0.25, 0.992450516593732),
            (0.375, 0.988639245094031),
            (0.5, 0.984804140218095),
            (0.625, 0.980945593450363),
            (0.75, 0.977063997490706),
            (0.875, 0.973159746188438),
            (1.0, 0.969233234476344),
            (1.125, 0.965284858304774),
            (1.25, 0.961315014575791),
            (1.375, 0.957324101077411),
            (1.5, 0.953312516417934),
            (1.625, 0.949280659960383),
            (1.75, 0.945228931757081),
            (1.875, 0.941157732484354),
            (2.0, 0.937067463377403),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert_series(super::sofr_3m_fixing(date!(2024 - 12 - 30), 0.03))
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");
    let bond = finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
        finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
            id: "FRN-SIMPLE".into(),
            notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 150.into(),
            issue_date: as_of,
            maturity: date!(2027 - 01 - 01),
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
    )
    .unwrap();

    let err = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::JapaneseSimpleYield(0.02),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .expect_err("FRN is not a bullet fixed-rate quote");
    assert!(
        err.to_string().to_lowercase().contains("invalid")
            || err.to_string().to_lowercase().contains("fixed"),
        "unexpected error: {err}"
    );
}

/// W2.1: JSDA simple yield uses the CLEAN price, `y = [C + (100 − P)/N] / P`,
/// in both the metric and its inverse, so a mid-period quote round-trips.
///
/// Hand calculation: 2% coupon, clean 98.0, settlement 2025-04-01,
/// maturity 2027-01-01 → N = 640/365 years (ACT/365F).
#[test]
fn japanese_simple_yield_mid_period_uses_clean_price_and_round_trips() {
    let as_of = date!(2025 - 04 - 01);
    let market = flat_jpy_market(as_of);
    let clean = 98.0;
    // JSDA simple yield using 640 ACT/365F days to maturity.
    let expected = 0.03204719387755102;

    let mut quoted = two_year_jgb_style_bond();
    quoted.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean);
    let y = japanese_simple_yield(&quoted, &market, as_of);
    assert!(
        (y - expected).abs() < 1e-12,
        "JSDA simple yield on clean {clean}: expected {expected}, got {y}"
    );
    // The old metric divided by the DIRTY price (clean + ~0.49 accrued).
    let dirty_denominator = 0.03188673504867872;
    assert!((y - dirty_denominator).abs() > 1e-5);

    let target = 0.025;
    let quotes = compute_quotes(
        &two_year_jgb_style_bond(),
        &market,
        as_of,
        BondQuoteInput::JapaneseSimpleYield(target),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::Discounting),
    )
    .expect("quote engine");
    let expected_clean = 99.16010498687662;
    assert!(
        (quotes.clean_price_pct - expected_clean).abs() < 1e-10,
        "clean {} should match JSDA inverse {expected_clean}",
        quotes.clean_price_pct
    );
    let mut priced = two_year_jgb_style_bond();
    priced.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(quotes.clean_price_pct);
    let recovered = japanese_simple_yield(&priced, &market, as_of);
    assert!(
        (recovered - target).abs() < 1e-12,
        "mid-period round-trip: expected {target}, got {recovered}"
    );
}
