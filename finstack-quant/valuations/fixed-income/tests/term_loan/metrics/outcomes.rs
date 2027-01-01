//! How and when a term loan ends: call, default or maturity.
//!
//! The one-year loan settles on 10 January, 9 days after trade. Expected values
//! come from a standard-library program that follows the loan day by day.

use super::oas::{loan, market, metrics, metrics_on, value_blind};
use finstack_quant_cashflows::builder::AmortizationSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use time::macros::date;

const OUTCOMES: [MetricId; 5] = [
    MetricId::CallProbability,
    MetricId::DefaultProbability,
    MetricId::MaturityProbability,
    MetricId::ExpectedCallTime,
    MetricId::ExpectedLife,
];
/// Trade to settlement: 9 days over 365.
const LAG: f64 = 0.024_657_534_247;

fn assert_close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (a, e) in actual.iter().zip(expected) {
        assert!((a - e).abs() < 1e-9, "{actual:?} vs {expected:?}");
    }
}

/// The chance of a call ignores the loan's value here, so the quote must not
/// matter even though each quote has its own OAS.
fn assert_callable_floater_outcomes(quote: f64) {
    let solved = metrics(&value_blind(loan(quote)), &OUTCOMES).expect("outcomes");
    assert_close(
        &solved,
        &[
            0.916_385_388_727,
            0.007_159_114_755,
            0.076_455_496_518,
            0.304_793_578_691,
            0.357_955_737_732,
        ],
    );
}

#[test]
fn a_callable_floater_below_par_matches_an_independent_calculation() {
    assert_callable_floater_outcomes(99.0);
}

#[test]
fn a_callable_floater_above_par_matches_an_independent_calculation() {
    assert_callable_floater_outcomes(101.0);
}

/// Default is `1 - exp(-0.02 * T)` and the life `(1 - exp(-0.02 * T)) / 0.02`
/// directly from `as_of`, with `T = 365 / 365 = 1.0`. The discount curve's
/// day count must not change a year.
#[test]
fn a_loan_without_calls_defaults_or_matures() {
    let mut never_callable = loan(99.0);
    never_callable.call_schedule = None;
    let without_call_time = [
        MetricId::CallProbability,
        MetricId::DefaultProbability,
        MetricId::MaturityProbability,
        MetricId::ExpectedLife,
    ];
    for day_count in [DayCount::Act365F, DayCount::Act360] {
        let solved = metrics_on(
            &never_callable,
            &without_call_time,
            &market(0.02, 0.0, day_count),
        )
        .expect("outcomes");
        assert_close(
            &solved,
            &[0.0, 0.019_801_326_693, 0.980_198_673_307, 0.990_066_334_661],
        );
    }
    let error = metrics(&never_callable, &[MetricId::ExpectedCallTime])
        .expect_err("there is no call to time")
        .to_string();
    assert!(error.contains("never calls"), "{error}");
}

/// Without a quote the loan is worth more than par, so an optimal borrower
/// calls as soon as the call schedule opens: at `as_of` (`t = 0`) when the
/// call is already live on the trade date, and at `LAG` when the call opens on
/// the settlement date.
#[test]
fn a_loan_called_at_settlement_ends_after_the_settlement_lag() {
    let mut rich = loan(100.0);
    rich.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = None;
    let solved = metrics(&rich, &OUTCOMES).expect("outcomes");
    assert_close(&solved, &[1.0, 0.0, 0.0, 0.0, 0.0]);

    // When the call opens on the settlement date (2025-01-10), optimal exercise
    // occurs at LAG = 9/365 after the 9-day default exposure window.
    if let Some(schedule) = &mut rich.call_schedule {
        schedule.calls[0].date = date!(2025 - 01 - 10);
    }
    let at_settle = metrics(&rich, &OUTCOMES).expect("outcomes at settlement call");
    assert_close(
        &at_settle,
        &[
            0.999_506_970_894,
            0.000_493_029_106,
            0.0,
            LAG,
            0.024_651_455_306,
        ],
    );
}

#[test]
fn unusable_loans_are_rejected_with_the_reason() {
    let rejection = |loan: &_| {
        metrics(loan, &[MetricId::ExpectedLife])
            .expect_err("no outcomes")
            .to_string()
    };

    let mut no_curve = value_blind(loan(99.0));
    no_curve.credit_curve_id = None;
    no_curve
        .instrument_pricing_overrides
        .model_config
        .hazard_sigma = None;
    no_curve
        .instrument_pricing_overrides
        .model_config
        .hazard_mean_reversion = None;
    assert!(rejection(&no_curve).contains("need a credit_curve_id"));

    let mut no_volatility = loan(99.0);
    let model = &mut no_volatility.instrument_pricing_overrides.model_config;
    model.hw1f_sigma = None;
    let error = rejection(&no_volatility);
    assert!(error.contains("hw1f_sigma is required"), "{error}");
    assert!(metrics(&no_volatility, &[MetricId::Oas]).is_err());
    let mut zero = no_volatility;
    zero.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    zero.instrument_pricing_overrides.model_config.hazard_sigma = Some(0.0);
    metrics(&zero, &[MetricId::ExpectedLife]).expect("an explicit zero is a choice");

    let mut repaid_early = loan(99.0);
    repaid_early.amortization = AmortizationSpec::StepRemaining {
        schedule: vec![(date!(2025 - 07 - 01), Money::from((0_i64, Currency::USD)))],
    };
    let error = rejection(&repaid_early);
    assert!(error.contains("before the maturity date"), "{error}");
}

#[test]
fn outcomes_require_the_tree_model() {
    let error = loan(99.0)
        .price_with_metrics(
            &finstack_quant_core::market_data::context::MarketContext::new()
                .insert(
                    finstack_quant_valuations_test_support::discount_forward_curves::flat_discount(
                        "USD-OIS",
                        date!(2025 - 01 - 01),
                        0.05,
                        DayCount::Act360,
                    ),
                )
                .and_then(|m| {
                    m.insert(
                        finstack_quant_valuations_test_support::test_helpers::flat_forward_curve(
                            0.0,
                            date!(2025 - 01 - 01),
                            "USD-SOFR-3M",
                        ),
                    )
                })
                .expect("market"),
            date!(2025 - 01 - 01),
            &[MetricId::CallProbability],
            PricingOptions::default().with_model(ModelKey::Discounting),
        )
        .expect_err("the discounting model has no call decision")
        .to_string();
    assert!(error.contains("require the Tree model"), "{error}");
}
