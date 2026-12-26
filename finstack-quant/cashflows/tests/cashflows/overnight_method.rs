//! A registered overnight index sets its own terms: it needs an overnight method,
//! because one fixing cannot set the rate of a whole coupon period, and it brings
//! its own day count.
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, FloatingCouponSpec, FloatingRateSpec, RateSpec,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use serde_json::{Value, json};
use time::macros::date;
use time::{Duration, Weekday};

fn rate_spec(index: &str, compounding: &Value) -> Value {
    json!({
        "index_id": index,
        "forward_curve_id": index,
        "spread_bp": "0",
        "reset_frequency": {"count": 3, "unit": "months"},
        "reset_lag_days": 0,
        "compounding": compounding,
    })
}

fn market(index: &str) -> MarketContext {
    MarketContext::new()
        .insert(
            ForwardCurve::flat(index, date!(2025 - 01 - 15), 0.045, DayCount::Act360)
                .expect("curve"),
        )
        .expect("market")
}

fn build(index: &str, compounding: Value) -> finstack_quant_core::Result<CashFlowSchedule> {
    let coupon: FloatingCouponSpec = serde_json::from_value(json!({
        "coupon_type": "cash",
        "rate_spec": rate_spec(index, &compounding),
        "frequency": {"count": 3, "unit": "months"},
        "day_count": "act_360",
        "business_day_convention": "unadjusted",
        "calendar_id": "weekends_only",
    }))
    .expect("coupon spec");
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::from((1_000_000_i64, Currency::USD)),
            date!(2025 - 01 - 15),
            date!(2025 - 04 - 15),
        )
        .floating_cf(coupon);
    builder.build(Some(&market(index)), Some(date!(2025 - 01 - 15)))
}

#[test]
fn the_builder_rejects_an_overnight_index_without_an_overnight_method() {
    for index in ["USD-SOFR", "GBP-SONIA", "EUR-ESTR"] {
        for method in [Value::Null, json!("simple")] {
            let error = build(index, method.clone())
                .expect_err("one fixing cannot set the period rate")
                .to_string();
            assert!(
                error.contains(index) && error.contains("`compounding`"),
                "{index} {method}: {error}"
            );
        }
        build(
            index,
            json!({"compounded_in_arrears": {"lookback_days": 0}}),
        )
        .expect("daily compounding builds");
    }
    // A term index sets the whole period with one fixing.
    build("USD-SOFR-3M", Value::Null).expect("term coupon builds");
    build("USD-SOFR-3M", json!("simple")).expect("term coupon builds");
}

#[test]
fn a_single_period_rate_rejects_an_overnight_index() {
    let (start, end) = (date!(2025 - 01 - 15), date!(2025 - 04 - 15));
    let rate = |index: &str| {
        let spec: FloatingRateSpec =
            serde_json::from_value(rate_spec(index, &Value::Null)).expect("rate spec");
        let coupon = RateSpec::Floating(spec);
        let market = market(index);
        (
            coupon.rate_for_period(start, end, 0.25, start, &market),
            coupon.projected_fixing_for_period(start, end, 0.25, start, &market),
        )
    };
    let (period, fixing) = rate("USD-SOFR");
    for error in [
        period.expect_err("overnight rate").to_string(),
        fixing.expect_err("overnight fixing").to_string(),
    ] {
        assert!(error.contains("USD-SOFR is an overnight index"), "{error}");
    }
    let (period, fixing) = rate("USD-SOFR-3M");
    assert!(period.is_ok(), "{period:?}");
    assert!(fixing.is_ok(), "{fixing:?}");
}

/// SOFR published at 4.30% on every weekday from January through April 2025.
fn flat_sofr_history() -> MarketContext {
    let mut fixings = Vec::new();
    let mut day = date!(2025 - 01 - 02);
    while day <= date!(2025 - 04 - 30) {
        if !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday) {
            fixings.push((day, 0.043));
        }
        day += Duration::days(1);
    }
    MarketContext::new().insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            fixings,
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("fixings"),
    )
}

fn sofr_coupon(day_count: &str, rate: Value) -> FloatingCouponSpec {
    let mut rate_spec = rate_spec(
        "USD-SOFR",
        &json!({"compounded_in_arrears": {"lookback_days": 0}}),
    );
    rate_spec["fixing_calendar_id"] = json!("sofr");
    for (key, value) in rate.as_object().expect("rate terms") {
        rate_spec[key] = value.clone();
    }
    serde_json::from_value(json!({
        "coupon_type": "cash",
        "rate_spec": rate_spec,
        "frequency": {"count": 3, "unit": "months"},
        "day_count": day_count,
        "business_day_convention": "unadjusted",
        "calendar_id": "usny",
        "stub": "none",
    }))
    .expect("coupon spec")
}

fn coupon_total(schedule: &CashFlowSchedule) -> f64 {
    schedule
        .coupons()
        .map(|flow| flow.get_amount().amount())
        .sum()
}

/// SOFR is quoted on ACT/360 whatever day count the coupon accrues on. Ninety
/// days compound with the January 20 and February 17 holidays carried forward.
#[test]
fn a_registered_index_compounds_on_its_own_day_count() {
    let build = |coupon: FloatingCouponSpec| {
        CashFlowSchedule::builder()
            .principal(
                Money::from((1_000_000_i64, Currency::USD)),
                date!(2025 - 01 - 15),
                date!(2025 - 04 - 15),
            )
            .floating_cf(coupon)
            .build(Some(&flat_sofr_history()), Some(date!(2025 - 05 - 09)))
    };
    for basis in [json!({}), json!({"overnight_basis": "act_360"})] {
        let schedule = build(sofr_coupon("act_365f", basis)).expect("coupon");
        assert!((coupon_total(&schedule) - 10_658.654_358_416_18).abs() < 1e-6);
    }
    let error = build(sofr_coupon(
        "act_365f",
        json!({"overnight_basis": "act_365f"}),
    ))
    .expect_err("SOFR is not quoted on ACT/365F")
    .to_string();
    assert!(
        error.contains("USD-SOFR") && error.contains("overnight_basis"),
        "{error}"
    );
}

/// A 30/360 coupon counts no days from the 30th to the 31st, but SOFR accrues on
/// one. A repayment on the 31st must not lose that day's interest.
#[test]
fn a_repayment_on_the_31st_keeps_the_day_before_it() {
    let end = date!(2025 - 04 - 30);
    let build = |repaid: Option<i64>, rate: Value| {
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(
                Money::from((1_000_000_i64, Currency::USD)),
                date!(2025 - 01 - 30),
                end,
            )
            .floating_cf(sofr_coupon("30_360", rate));
        if let Some(repaid) = repaid {
            let _ = builder.add_principal_event(
                serde_json::from_value(json!({
                    "date": "2025-01-31",
                    "payment_date": "2025-01-31",
                    "kind": "amortization",
                    "delta": {"amount": (-repaid).to_string(), "currency": "USD"},
                }))
                .expect("repayment"),
            );
        }
        builder
            .build(Some(&flat_sofr_history()), Some(date!(2025 - 05 - 09)))
            .expect("schedule")
    };
    // January 30 to 31 earns 119.444444 on the full million. The other 89 days
    // earn 0.01068724678... on the balance left. A 100 bp spread follows 30/360.
    for (repaid, rate, expected) in [
        (None, json!({}), 10_806.691_224_505_29),
        (Some(1), json!({}), 10_806.680_537_258_51),
        (Some(250_000), json!({}), 8_134.879_529_490_078),
        (
            Some(250_000),
            json!({"spread_bp": "100"}),
            10_009.879_529_490_078,
        ),
    ] {
        let schedule = build(repaid, rate);
        assert!(
            (coupon_total(&schedule) - expected).abs() < 1e-6,
            "{repaid:?}: {}",
            coupon_total(&schedule)
        );
    }
    let split = build(Some(250_000), json!({}));
    let mut amounts: Vec<_> = split
        .coupons()
        .map(|flow| flow.get_amount().amount())
        .collect();
    amounts.sort_by(f64::total_cmp);
    assert!(
        (amounts[0] - 119.444_444_444_444).abs() < 1e-6,
        "{amounts:?}"
    );
    assert!(
        (amounts[1] - 8_015.435_085_045_634).abs() < 1e-6,
        "{amounts:?}"
    );
}

/// Cash already paid on a fixing the market now holds must use that fixing, at
/// an earlier valuation date too.
#[test]
fn a_period_rate_realizes_fixings_known_through_a_later_date() {
    let index = "USD-SOFR-3M";
    let (start, end, as_of) = (
        date!(2024 - 04 - 01),
        date!(2024 - 07 - 01),
        date!(2024 - 03 - 20),
    );
    // Two SOFR business days before April 1, skipping Good Friday.
    let reset: Date = date!(2024 - 03 - 27);
    let mut spec = rate_spec(index, &Value::Null);
    spec["reset_lag_days"] = json!(2);
    let rate = RateSpec::Floating(serde_json::from_value(spec).expect("rate spec"));
    let market = MarketContext::new()
        .insert(ForwardCurve::flat(index, as_of, 0.05, DayCount::Act360).expect("curve"))
        .expect("market")
        .insert_series(
            ScalarTimeSeries::new(
                format!("FIXING:{index}"),
                vec![(reset, 0.075)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("fixing"),
        );
    let years = 91.0 / 360.0;
    assert!(
        rate.projected_fixing_for_period(start, end, years, as_of, &market)
            .expect("projection")
            .is_some()
    );
    let known = market.with_fixings_known_through(date!(2024 - 07 - 10));
    assert_eq!(
        rate.rate_for_period(start, end, years, as_of, &known)
            .expect("rate"),
        0.075
    );
    assert!(
        rate.projected_fixing_for_period(start, end, years, as_of, &known)
            .expect("observed")
            .is_none()
    );
}
