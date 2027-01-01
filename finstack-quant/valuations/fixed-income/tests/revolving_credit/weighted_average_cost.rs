//! Weighted average cost: floating facilities are projected at the index
//! forward averaged over the remaining reset grid, so the curve's slope moves
//! the metric with the facility's horizon instead of a single curve point.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use time::macros::date;

use crate::support::revolver_draws::floating_spec;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::test_helpers::flat_forward_curve;

const AS_OF: Date = date!(2024 - 01 - 15);

/// Deterministic SOFR + 250bp facility, USD 50M committed and USD 10M drawn.
fn facility(maturity: Date) -> RevolvingCredit {
    RevolvingCredit::builder()
        .id("RCF-WAC".into())
        .commitment(Money::new(50_000_000.0, Currency::USD).expect("money"))
        .drawn(Money::new(10_000_000.0, Currency::USD).expect("money"))
        .issue_date(AS_OF)
        .maturity(maturity)
        .rate(RateSpec::Floating(floating_spec()))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).expect("fees"))
        .draw_repay_spec(DrawRepaySpec::Deterministic(Vec::new()))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .attributes(Attributes::new().with_meta("reporting_horizon_date", maturity.to_string()))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("facility")
}

fn market_with(forward: ForwardCurve) -> MarketContext {
    let fixings: Vec<(Date, f64)> = (0..25)
        .rev()
        .map(|days| (AS_OF - time::Duration::days(days), 0.02))
        .collect();
    MarketContext::new()
        .insert(flat_discount("USD-OIS", AS_OF, 0.03, DayCount::Act360))
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                fixings,
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        )
}

fn weighted_average_cost(facility: &RevolvingCredit, market: &MarketContext) -> f64 {
    facility
        .price_with_metrics(
            market,
            AS_OF,
            &[MetricId::custom("weighted_average_cost")],
            PricingOptions::default(),
        )
        .expect("metrics")
        .get_measures()
        .get("weighted_average_cost")
        .copied()
        .expect("weighted average cost")
}

/// On a curve rising 100bp a year the one-year facility averages ≈2.4% and
/// the five-year one ≈4.4%; the drawn 20% of the commitment carries that
/// ≈200bp gap into a ≈40bp difference in the weighted average cost.
#[test]
fn rising_forward_curve_raises_the_cost_of_a_longer_facility() {
    let rising = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(AS_OF)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.3125, 0.993284370061577),
            (0.625, 0.98565082003172),
            (0.9375, 0.977121249011583),
            (1.25, 0.967719990077532),
            (1.5625, 0.957473694654899),
            (1.875, 0.946411206689668),
            (2.1875, 0.93456342744914),
            (2.5, 0.921963171837898),
            (2.8125, 0.908645017163215),
            (3.125, 0.894645145324014),
            (3.4375, 0.880001179429489),
            (3.75, 0.864752015877161),
            (4.0625, 0.848937652935618),
            (4.375, 0.832599016884203),
            (4.6875, 0.815777786760778),
            (5.0, 0.798516218759377),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve");
    let market = market_with(rising);
    let one_year = weighted_average_cost(&facility(date!(2025 - 01 - 15)), &market);
    let five_years = weighted_average_cost(&facility(date!(2029 - 01 - 15)), &market);
    let gap = five_years - one_year;
    assert!(
        (0.003..0.005).contains(&gap),
        "five-year {five_years} vs one-year {one_year}: gap {gap}"
    );
}

/// A flat index with a matching published fixing leaves the horizon irrelevant
/// (up to sub-bp quarter-length convexity and leap-year ACT/360 vs ACT/365F
/// ratio). When Q1's published fixing (2%) sits below the flat 4% forward curve,
/// Record 12 §4 uses the actual published fixing for Q1 so the 5-year horizon
/// carries a higher average rate than the 1-year horizon.
#[test]
fn flat_forward_curve_makes_the_cost_independent_of_the_horizon() {
    let flat_fixings: Vec<(Date, f64)> = (0..25)
        .rev()
        .map(|days| (AS_OF - time::Duration::days(days), 0.040_202_02))
        .collect();
    let flat_market = MarketContext::new()
        .insert(flat_discount("USD-OIS", AS_OF, 0.03, DayCount::Act360))
        .expect("insert market curve")
        .insert(flat_forward_curve(0.04, AS_OF, "USD-SOFR-3M"))
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                flat_fixings,
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        );
    let one_year = weighted_average_cost(&facility(date!(2025 - 01 - 15)), &flat_market);
    let five_years = weighted_average_cost(&facility(date!(2029 - 01 - 15)), &flat_market);
    assert!(
        (five_years - one_year).abs() < 2e-5,
        "five-year {five_years} vs one-year {one_year}"
    );

    // With an off-curve 2% published Q1 fixing, the 5-year horizon dilutes Q1's
    // lower fixing over 20 quarters instead of 4.
    let low_q1_market = market_with(flat_forward_curve(0.04, AS_OF, "USD-SOFR-3M"));
    let one_y_low = weighted_average_cost(&facility(date!(2025 - 01 - 15)), &low_q1_market);
    let five_y_low = weighted_average_cost(&facility(date!(2029 - 01 - 15)), &low_q1_market);
    assert!(
        five_y_low > one_y_low + 7e-4,
        "published Q1 2% fixing must weigh more on 1y ({one_y_low}) than 5y ({five_y_low})"
    );
}

#[test]
fn missing_reporting_horizon_is_rejected_and_record_12_exact_example_matches() {
    use finstack_quant_valuations_fixed_income::loan_terms::LetterOfCreditSpec;
    use finstack_quant_valuations_fixed_income::revolving_credit::weighted_average_cost_over_horizon;

    // Without reporting_horizon_date / reporting_horizon_days, metric fails closed.
    let mut no_horizon = facility(date!(2025 - 01 - 15));
    no_horizon.attributes = Attributes::new();
    let market = market_with(flat_forward_curve(0.04, AS_OF, "USD-SOFR-3M"));
    let err = no_horizon
        .price_with_metrics(
            &market,
            AS_OF,
            &[MetricId::custom("weighted_average_cost")],
            PricingOptions::default(),
        )
        .expect_err("missing reporting horizon must fail")
        .to_string();
    assert!(
        err.contains("reporting_horizon"),
        "expected reporting_horizon error, got {err}"
    );

    // Record 12 §4 exact example: C=1000, L=100, D=400, 8% coupon, 1% unused,
    // 0.5% usage, 0.25% facility, 1.75% LC over two 73-day ACT/365F periods => 0.04325.
    let start = date!(2025 - 01 - 01);
    let horizon = date!(2025 - 05 - 27); // 146 days = 2 * 73 days
    let rec12 = RevolvingCredit::builder()
        .id("RCF-REC12-WAC".into())
        .commitment(Money::new(1_000.0, Currency::USD).expect("money"))
        .drawn(Money::new(400.0, Currency::USD).expect("money"))
        .issue_date(start)
        .maturity(horizon)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(8, 2),
        })
        .day_count(DayCount::Act365F)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(100.0, 50.0, 25.0).expect("fees"))
        .lc(LetterOfCreditSpec {
            sublimit: Money::new(200.0, Currency::USD).expect("money"),
            outstanding: Money::new(100.0, Currency::USD).expect("money"),
            events: Vec::new(),
            fee_bp: Some(175.0),
            fronting_fee_bp: 0.0,
            leq: 0.0,
        })
        .draw_repay_spec(DrawRepaySpec::Deterministic(Vec::new()))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .attributes(Attributes::new().with_meta("reporting_horizon_date", horizon.to_string()))
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("rec12 facility");
    let rec12_market = MarketContext::new()
        .insert(flat_discount("USD-OIS", start, 0.03, DayCount::Act365F))
        .expect("disc");
    let wac_fn = weighted_average_cost_over_horizon(&rec12, &rec12_market, start, horizon)
        .expect("wac over horizon");
    let wac_metric = rec12
        .price_with_metrics(
            &rec12_market,
            start,
            &[MetricId::custom("weighted_average_cost")],
            PricingOptions::default(),
        )
        .expect("metric")
        .get_measures()
        .get("weighted_average_cost")
        .copied()
        .expect("wac present");
    assert!(
        (wac_fn - 0.043_25).abs() < 1e-12,
        "expected 0.04325, got {wac_fn}"
    );
    assert!(
        (wac_metric - 0.043_25).abs() < 1e-12,
        "expected 0.04325, got {wac_metric}"
    );
}
