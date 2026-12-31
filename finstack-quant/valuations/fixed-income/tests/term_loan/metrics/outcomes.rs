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
            0.911_420_294_130,
            0.007_120_325_745,
            0.081_459_380_126,
            0.325_739_200_965,
            0.380_673_821_479,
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
/// plus the settlement lag, with `T` 356 days over 365. The discount curve's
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
            &[0.0, 0.019_317_821_836, 0.980_682_178_164, 0.990_548_626_024],
        );
    }
    let error = metrics(&never_callable, &[MetricId::ExpectedCallTime])
        .expect_err("there is no call to time")
        .to_string();
    assert!(error.contains("never calls"), "{error}");
}

/// Without a quote the loan is worth more than par at settlement, so an optimal
/// borrower calls then. The settlement lag must count once in both times.
#[test]
fn a_loan_called_at_settlement_ends_after_the_settlement_lag() {
    let mut rich = loan(100.0);
    rich.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = None;
    let solved = metrics(&rich, &OUTCOMES).expect("outcomes");
    assert_close(&solved, &[1.0, 0.0, 0.0, LAG, LAG]);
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
    model.tree_steps = Some(28);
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
