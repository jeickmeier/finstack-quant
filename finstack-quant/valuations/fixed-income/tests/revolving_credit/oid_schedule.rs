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
    rc.oid_eir = include_fees.map(|flag| OidEirSpec { include_fees: flag });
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
fn overdrawn_capacity_is_negative_and_zero_commitment_errors() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;

    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(ISSUE)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (2.0, 0.923_116_346_386_635_8)])
                .build()
                .expect("disc"),
        )
        .expect("insert disc");

    let mut overdrawn = RevolvingCredit::example().expect("example");
    overdrawn.issue_date = ISSUE;
    overdrawn.maturity = MATURITY;
    overdrawn.commitment = usd(1_000_000);
    overdrawn.drawn = usd(1_250_000);
    let cap = overdrawn
        .price_with_metrics(
            &market,
            ISSUE,
            &[MetricId::custom("available_capacity")],
            PricingOptions::default(),
        )
        .expect("available_capacity")
        .get_measures()["available_capacity"];
    assert!((cap - (-250_000.0)).abs() < 1e-6, "got {cap}");

    let mut zero_comm = RevolvingCredit::example().expect("example");
    zero_comm.issue_date = ISSUE;
    zero_comm.maturity = MATURITY;
    zero_comm.commitment = usd(0);
    zero_comm.drawn = usd(0);
    assert!(
        zero_comm
            .price_with_metrics(
                &market,
                ISSUE,
                &[MetricId::custom("utilization_rate")],
                PricingOptions::default(),
            )
            .is_err(),
        "utilization_rate must error at zero commitment"
    );
    assert!(
        zero_comm
            .price_with_metrics(
                &market,
                ISSUE,
                &[MetricId::custom("weighted_average_cost")],
                PricingOptions::default(),
            )
            .is_err(),
        "weighted_average_cost must error at zero commitment"
    );
}
