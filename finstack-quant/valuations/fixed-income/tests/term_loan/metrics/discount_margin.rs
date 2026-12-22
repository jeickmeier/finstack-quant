//! Discount margin tests for callable / non-callable term loans.
//!
//! DM convention under test (Fabozzi; Bloomberg YAS): cashflows are projected
//! at the contractual margin and the DM is a spread added to the discount
//! rate, so PV is strictly decreasing in DM. The solved DM is the full spread
//! over the loan's discount curve, directly comparable to the contractual
//! margin.

use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::FloatingRateSpec;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::{
    InstrumentPricingOverrides, MarketQuoteOverrides,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::term_loan::{LoanCall, LoanCallSchedule, TermLoan};
use rust_decimal::Decimal;
use time::macros::date;

use finstack_quant_valuations_test_support::test_helpers::flat_discount_curve;

fn build_floating_loan(
    call_schedule: Option<LoanCallSchedule>,
    overrides: InstrumentPricingOverrides,
) -> TermLoan {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2028 - 01 - 01);
    TermLoan::builder()
        .id("TL-DM-TEST".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .rate(RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR".into(),
            forward_curve_id: CurveId::from("USD-SOFR"),
            spread_bp: Decimal::from(250),
            gearing: Decimal::from(1),
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Default::default(),
            reset_frequency: Tenor::quarterly(),
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: Some("weekends_only".into()),
            compounding: Some(
                finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
                    lookback_days: 0,
                },
            ),
            overnight_basis: None,
            index_day_count: None,
        }))
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .instrument_pricing_overrides(overrides)
        .call_schedule_opt(call_schedule)
        .attributes(Default::default())
        .build()
        .expect("floating loan construction should succeed")
}

fn build_market() -> MarketContext {
    let as_of = date!(2025 - 01 - 01);
    let disc_curve = flat_discount_curve(0.05, as_of, "USD-OIS");
    let fwd_curve = ForwardCurve::flat(
        "USD-SOFR",
        as_of,
        0.045,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("forward curve");
    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
}

/// DM should work on non-callable floating-rate loans without a quoted price.
#[test]
fn test_dm_non_callable_succeeds() {
    let loan = build_floating_loan(None, InstrumentPricingOverrides::default());
    let market = build_market();
    let as_of = date!(2025 - 01 - 01);

    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("DM should succeed for non-callable loan");

    let dm = *result.measures.get("discount_margin").unwrap();
    // Without a quoted price the target is the model PV, so the curve DM
    // (spread over the loan's own discount curve) must solve to ~zero.
    assert!(
        dm.abs() < 1e-6,
        "curve DM vs the model PV must be ~0, got {dm}"
    );
}

/// DM should reject callable floating loans without quoted_clean_price_pct.
#[test]
fn test_dm_callable_without_price_rejects() {
    let call_schedule = LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2026 - 07 - 01),
            price_pct_of_par: 101.0,
            call_type: Default::default(),
        }],
    };
    let overrides = InstrumentPricingOverrides::default();
    let loan = build_floating_loan(Some(call_schedule), overrides);
    let market = build_market();
    let as_of = date!(2025 - 01 - 01);

    let result = loan.price_with_metrics(
        &market,
        as_of,
        &[MetricId::DiscountMargin],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    let error = result.expect_err("callable DM requires a clean quote");
    assert!(
        error
            .to_string()
            .contains("DiscountMargin requires quoted_clean_price_pct"),
        "{error}"
    );
}

/// DM should work on callable floating loans when quoted_clean_price_pct is set.
#[test]
fn test_dm_callable_with_quoted_price_succeeds() {
    let call_schedule = LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2026 - 07 - 01),
            price_pct_of_par: 101.0,
            call_type: Default::default(),
        }],
    };
    let overrides = InstrumentPricingOverrides {
        market_quotes: MarketQuoteOverrides {
            quoted_clean_price_pct: Some(99.0),
            ..Default::default()
        },
        ..Default::default()
    };
    let loan = build_floating_loan(Some(call_schedule), overrides);
    let market = build_market();
    let as_of = date!(2025 - 01 - 01);

    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("DM should succeed when quoted_clean_price_pct is set");

    let dm = *result.measures.get("discount_margin").unwrap();
    // Independent quarterly ACT/360 DCF, 5% continuous discount curve, 4.5%
    // ACT/365F index curve compounded daily on weekdays, 250 bp margin and T+2
    // settlement.
    assert!((dm - 0.022_891_658_734).abs() < 1e-9, "{dm}");
}

// 4.5% quoted quarterly on USD-OIS, 4.5% continuous on the index.
// The 10-year discount factor uses 40 quarterly compounding periods.
fn flat_market(as_of: finstack_quant_core::dates::Date) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .interp(InterpStyle::LogLinear)
        .knots([(0.0, 1.0), (10.0, 0.639_232_158_262_589)])
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat discount curve should build");
    let fwd = ForwardCurve::flat("USD-SOFR", as_of, 0.045, DayCount::Act360)
        .expect("flat forward curve should build");
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
}

/// Non-callable floating loan with a clean price and standard T+2 settlement.
fn solve_dm_at_clean_price(spread_bp: i64, clean_px: f64) -> f64 {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2028 - 01 - 01);
    let overrides = InstrumentPricingOverrides {
        market_quotes: MarketQuoteOverrides {
            quoted_clean_price_pct: Some(clean_px),
            ..Default::default()
        },
        ..Default::default()
    };
    let loan = TermLoan::builder()
        .id("TL-DM-PAR-PIN".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .rate(RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR".into(),
            forward_curve_id: CurveId::from("USD-SOFR"),
            spread_bp: Decimal::from(spread_bp),
            gearing: Decimal::from(1),
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Default::default(),
            reset_frequency: Tenor::quarterly(),
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: Some("weekends_only".into()),
            compounding: Some(
                finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
                    lookback_days: 0,
                },
            ),
            overnight_basis: None,
            index_day_count: None,
        }))
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .instrument_pricing_overrides(overrides)
        .attributes(Default::default())
        .build()
        .expect("floating loan construction should succeed");

    let market = flat_market(as_of);
    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("DM metric should converge on the flat market");
    result.measures["discount_margin"]
}

/// Independent quarterly spread inversion on the dated ACT/360 cashflows,
/// including T+2 accrued interest and modified-following payment dates.
/// The small premium over 250 bp at par reflects the differing discount
/// and forward compounding conventions. The index compounds daily on weekdays;
/// the last period ends on Saturday 2028-01-01, so it takes one day of the
/// Friday fixing's three-day term.
#[test]
fn discount_margin_matches_independent_clean_quotes() {
    for (quote, reference) in [
        (98.0, 0.032_575_556_642),
        (100.0, 0.025_130_615_739),
        (102.0, 0.017_855_229_711),
    ] {
        let dm = solve_dm_at_clean_price(250, quote);
        assert!((dm - reference).abs() < 1e-9, "quote={quote}, dm={dm}");
    }
}
