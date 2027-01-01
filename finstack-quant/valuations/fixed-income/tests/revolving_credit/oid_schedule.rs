//! Ratable amortization of upfront fees on revolving credit facilities.
//!
//! Reference values are exact calendar-day fractions computed outside this
//! repository: for a 730-day facility (`2025-01-01` to `2027-01-01`) with a
//! USD 100,000 upfront fee, straight-line unamortized balance after `k` days
//! is `100_000 * (730 - k) / 730`.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_fixed_income::loan_terms::{OidEirSpec, UpfrontFee};
use finstack_quant_valuations_fixed_income::revolving_credit::RevolvingCredit;
use time::macros::date;

const ISSUE: Date = date!(2025 - 01 - 01);
const MATURITY: Date = date!(2027 - 01 - 01);

fn usd(amount: i64) -> Money {
    Money::from((amount, Currency::USD))
}

fn facility_with_upfront_fee(
    fee: Option<UpfrontFee>,
    include_fees: Option<bool>,
) -> RevolvingCredit {
    let mut rc = RevolvingCredit::example().expect("revolving credit example");
    rc.issue_date = ISSUE;
    rc.maturity = MATURITY;
    rc.fees.upfront_fee = fee;
    rc.oid_eir = include_fees.map(|flag| {
        if flag {
            OidEirSpec::upfront_only()
        } else {
            OidEirSpec::default()
        }
    });
    rc
}

#[test]
fn upfront_fee_amortizes_ratably_by_calendar_days_when_opted_in() {
    let rc = facility_with_upfront_fee(Some(UpfrontFee::Amount(usd(100_000))), Some(true));
    let schedule = rc.oid_schedule().expect("oid schedule");

    // 730 total calendar days between 2025-01-01 and 2027-01-01.
    for (as_of, expected_unamortized) in [
        (ISSUE, 0.0),
        (date!(2025 - 07 - 02), 75_068.493_150_684_92),
        (date!(2026 - 01 - 01), 50_000.0),
        (date!(2026 - 07 - 02), 25_068.493_150_684_93),
        (MATURITY, 0.0),
    ] {
        let actual = schedule.unamortized_before(as_of).expect("unamortized");
        assert!(
            (actual.amount() - expected_unamortized).abs() < 0.005,
            "{as_of}: actual={actual}, expected={expected_unamortized}"
        );
    }

    let first_half = schedule
        .roll(usd(0), ISSUE, date!(2026 - 01 - 01))
        .expect("first year roll");
    assert_eq!(first_half.paid, usd(100_000));
    assert!((first_half.closing.amount() - 50_000.0).abs() < 0.005);

    let full_life = schedule
        .roll(usd(0), ISSUE, date!(2027 - 01 - 02))
        .expect("full life roll");
    assert_eq!(full_life.paid, usd(100_000));
    assert_eq!(full_life.closing, usd(0));
}

#[test]
fn default_oid_eir_excludes_upfront_fee_from_oid_schedule() {
    let default_rc = facility_with_upfront_fee(Some(UpfrontFee::Amount(usd(100_000))), None);
    let opted_out = facility_with_upfront_fee(Some(UpfrontFee::Amount(usd(100_000))), Some(false));
    let no_fee = facility_with_upfront_fee(None, Some(true));

    for rc in [default_rc, opted_out, no_fee] {
        let schedule = rc.oid_schedule().expect("oid schedule");
        let life = schedule
            .roll(usd(0), ISSUE, date!(2027 - 01 - 02))
            .expect("full life roll");
        assert_eq!((life.paid, life.closing), (usd(0), usd(0)));
    }
}

#[test]
fn overadvance_errors_or_auto_cures_and_zero_commitment_errors() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_fixed_income::revolving_credit::OveradvancePolicy;

    let step_date = date!(2025 - 07 - 01);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(step_date)
                .day_count(DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .knots([(0.0, 1.0), (2.0, 0.923_116_346_386_635_8)])
                .build()
                .expect("disc"),
        )
        .expect("insert disc");

    // Originated within limit (1.25M <= 1.50M), then commitment steps down to 1.00M.
    let mut overdrawn = RevolvingCredit::example().expect("example");
    overdrawn.issue_date = ISSUE;
    overdrawn.maturity = MATURITY;
    overdrawn.rate = finstack_quant_cashflows::builder::RateSpec::Fixed {
        rate: rust_decimal_macros::dec!(0.05),
    };
    overdrawn.draw_repay_spec =
        finstack_quant_valuations_fixed_income::revolving_credit::DrawRepaySpec::Deterministic(
            Vec::new(),
        );
    overdrawn.commitment = usd(1_500_000);
    overdrawn.drawn = usd(1_250_000);
    overdrawn.commitment_steps = vec![
        finstack_quant_valuations_fixed_income::loan_terms::CommitmentStep {
            date: step_date,
            amount: usd(1_000_000),
            reduction_fee_bp: rust_decimal::Decimal::ZERO,
        },
    ];
    // Under OveradvancePolicy::Error, pricing at step_date fails loudly because
    // drawn (1.25M) exceeds the stepped-down effective limit (1.00M).
    let err_over = overdrawn
        .price_with_metrics(
            &market,
            step_date,
            &[MetricId::custom("available_capacity")],
            PricingOptions::default(),
        )
        .expect_err("overadvance must error under OveradvancePolicy::Error");
    assert!(
        err_over.to_string().contains("below the drawn balance"),
        "unexpected overadvance error: {err_over}"
    );

    // At ISSUE (1.25M <= 1.50M), the future step-down to 1.00M auto-cures under AutoPaydown.
    overdrawn.overadvance_policy = OveradvancePolicy::AutoPaydown;
    let issue_market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(ISSUE)
                .day_count(DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .knots([(0.0, 1.0), (2.0, 0.923_116_346_386_635_8)])
                .build()
                .expect("disc"),
        )
        .expect("insert disc");
    let cap = overdrawn
        .price_with_metrics(
            &issue_market,
            ISSUE,
            &[MetricId::custom("available_capacity")],
            PricingOptions::default(),
        )
        .expect("auto-paydown available_capacity at issue")
        .get_measures()["available_capacity"];
    assert!((cap - 250_000.0).abs() < 1e-6, "got {cap}");

    // Valid origination with positive commitment, stepping down to zero on step_date.
    let mut zero_comm = RevolvingCredit::example().expect("example");
    zero_comm.issue_date = ISSUE;
    zero_comm.maturity = MATURITY;
    zero_comm.rate = finstack_quant_cashflows::builder::RateSpec::Fixed {
        rate: rust_decimal_macros::dec!(0.05),
    };
    zero_comm.draw_repay_spec =
        finstack_quant_valuations_fixed_income::revolving_credit::DrawRepaySpec::Deterministic(
            Vec::new(),
        );
    zero_comm.commitment = usd(1_000_000);
    zero_comm.drawn = usd(0);
    zero_comm.commitment_steps = vec![
        finstack_quant_valuations_fixed_income::loan_terms::CommitmentStep {
            date: step_date,
            amount: usd(0),
            reduction_fee_bp: rust_decimal::Decimal::ZERO,
        },
    ];
    let err_util = zero_comm
        .price_with_metrics(
            &market,
            step_date,
            &[MetricId::custom("utilization_rate")],
            PricingOptions::default(),
        )
        .expect_err("utilization_rate must error at zero commitment");
    assert!(
        err_util.to_string().contains("positive commitment"),
        "unexpected utilization_rate error: {err_util}"
    );
    let err_wac = zero_comm
        .price_with_metrics(
            &market,
            step_date,
            &[MetricId::custom("weighted_average_cost")],
            PricingOptions::default(),
        )
        .expect_err("weighted_average_cost must error at zero commitment");
    assert!(
        err_wac.to_string().contains("positive commitment"),
        "unexpected weighted_average_cost error: {err_wac}"
    );
}
