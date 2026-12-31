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
        "gearing": "1", "gearing_includes_spread": true, "overnight_index_constraints": if compounding.is_object() {Some("daily")} else {None},
        "reset_lag_days": 0,
        "compounding": compounding})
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
        "schedule": {
          "frequency": {"count": 3, "unit": "months"},
          "day_count": "act_360",
          "business_day_convention": "unadjusted",
          "calendar_id": "weekends_only",
          "stub": "short_front",
          "grid": "natural",
          "adjust_accrual_dates": false
        },
    }))
    .expect("coupon spec");
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::from((
                1_000_000_i64,
                match index {
                    "GBP-SONIA" => Currency::GBP,
                    "EUR-ESTR" => Currency::EUR,
                    _ => Currency::USD,
                },
            )),
            date!(2025 - 01 - 15),
            date!(2025 - 01 - 15),
            date!(2025 - 04 - 15),
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(coupon)
        .expect("valid floating cf");
    builder.build(Some(&market(index)), Some(date!(2025 - 01 - 15)))
}

#[test]
fn the_builder_rejects_an_overnight_index_without_an_overnight_method() {
    for index in ["USD-SOFR", "GBP-SONIA", "EUR-ESTR"] {
        for method in [Value::Null, json!("simple")] {
            assert!(serde_json::from_value::<FloatingRateSpec>(rate_spec(index, &method)).is_err());
        }
        build(
            index,
            json!({"compounded_in_arrears": {"lookback_days": 0}}),
        )
        .expect("daily compounding builds");
    }
    // A term index sets the whole period with one fixing.
    assert!(
        serde_json::from_value::<FloatingRateSpec>(rate_spec("USD-SOFR-3M", &Value::Null)).is_err()
    );
    build("USD-SOFR-3M", json!("simple")).expect("term coupon builds");
}

#[test]
fn a_single_period_rate_rejects_an_overnight_index() {
    let (start, end) = (date!(2025 - 01 - 15), date!(2025 - 04 - 15));
    let rate = |index: &str, method: Value| {
        let spec: FloatingRateSpec =
            serde_json::from_value(rate_spec(index, &method)).expect("rate spec");
        let coupon = RateSpec::Floating(spec);
        let market = market(index);
        (
            coupon.get_rate(Some(finstack_quant_cashflows::builder::TermRequest {
                fixing_convention: None,
                currency: finstack_quant_core::currency::Currency::USD,
                start,
                end,
                as_of: start,
                market: &market,
            })),
            coupon.projected_fixing(finstack_quant_cashflows::builder::TermRequest {
                fixing_convention: None,
                currency: finstack_quant_core::currency::Currency::USD,
                start,
                end,
                as_of: start,
                market: &market,
            }),
        )
    };
    let (period, fixing) = rate(
        "USD-SOFR",
        json!({"compounded_in_arrears":{"lookback_days":0}}),
    );
    for error in [
        period.expect_err("overnight rate").to_string(),
        fixing.expect_err("overnight fixing").to_string(),
    ] {
        assert!(error.contains("term observation"), "{error}");
    }
    let (period, fixing) = rate("USD-SOFR-3M", json!("simple"));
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
        "schedule": {
          "frequency": {"count": 3, "unit": "months"},
          "day_count": day_count,
          "business_day_convention": "unadjusted",
          "calendar_id": "usny",
          "stub": "none",
          "grid": "natural",
          "adjust_accrual_dates": false
        },
    }))
    .expect("coupon spec")
}

fn coupon_total(schedule: &CashFlowSchedule) -> f64 {
    let mut rows = schedule.coupons();
    let cash = rows.next().expect("one parent").get_amount().amount();
    assert!(rows.next().is_none());
    cash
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
                date!(2025 - 01 - 15),
                date!(2025 - 04 - 15),
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(coupon)
            .expect("valid floating cf")
            .build(Some(&flat_sofr_history()), Some(date!(2025 - 05 - 09)))
    };
    for basis in [json!({}), json!({"overnight_basis": "act_360"})] {
        let schedule = build(sofr_coupon("act_365f", basis)).expect("coupon");
        assert!((coupon_total(&schedule) - 10_658.654_358_416_18).abs() < 1e-6);
    }
    let mut invalid = rate_spec(
        "USD-SOFR",
        &json!({"compounded_in_arrears":{"lookback_days":0}}),
    );
    invalid["overnight_basis"] = json!("act_365f");
    let error = serde_json::from_value::<FloatingRateSpec>(invalid)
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
                date!(2025 - 01 - 30),
                end,
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(sofr_coupon("30_360", rate))
            .expect("valid floating cf");
        if let Some(repaid) = repaid {
            let _ = builder
                .add_principal_event(
                    serde_json::from_value(json!({
                        "date": "2025-01-31",
                        "payment_date": "2025-01-31",
                        "kind": "amortization",
                        "cash": {"amount": repaid.to_string(),"currency":"USD"},
                        "delta": {"amount": (-repaid).to_string(), "currency": "USD"},
                    }))
                    .expect("repayment"),
                )
                .expect("add principal event");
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
    use rust_decimal::prelude::ToPrimitive;
    let parts = &split.get_meta().coupon_calculations[0].contributions;
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].prefix, rust_decimal::Decimal::ZERO);
    assert_eq!(parts[0].end, date!(2025 - 01 - 31));
    // The two signed unit contributions are retained despite only one posting.
    assert!(
        (parts[0].unit_growth.to_f64().expect("first day") - 0.00011944444444444444).abs() < 1e-15
    );
    assert!(
        (parts[1].unit_growth.to_f64().expect("remaining days") - 0.010687246780060846).abs()
            < 1e-15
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
    let mut spec = rate_spec(index, &json!("simple"));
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
    assert!(
        rate.projected_fixing(finstack_quant_cashflows::builder::TermRequest {
            fixing_convention: None,
            currency: finstack_quant_core::currency::Currency::USD,
            start,
            end,
            as_of,
            market: &market
        })
        .expect("projection")
        .is_some()
    );
    let known = market.with_fixings_known_through(date!(2024 - 07 - 10));
    assert_eq!(
        rate.get_rate(Some(finstack_quant_cashflows::builder::TermRequest {
            fixing_convention: None,
            currency: finstack_quant_core::currency::Currency::USD,
            start,
            end,
            as_of,
            market: &known
        }))
        .expect("rate"),
        rust_decimal::Decimal::new(75, 3)
    );
    assert!(
        rate.projected_fixing(finstack_quant_cashflows::builder::TermRequest {
            fixing_convention: None,
            currency: finstack_quant_core::currency::Currency::USD,
            start,
            end,
            as_of,
            market: &known
        })
        .expect("observed")
        .is_none()
    );
}
