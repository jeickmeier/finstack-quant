//! Independent CCM-I2 numerical records, separate from clean benchmark timing.

#[path = "../../benches/support/history_workloads.rs"]
mod history_workloads;
use rust_decimal::Decimal;

use finstack_quant_cashflows::builder::{
    CashFlowBuilder, CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingLegCompounding,
    FloatingRateSpec, OvernightObservationSchedule, ScheduleParams,
};
use finstack_quant_cashflows::fixings::roll_fixings;
use finstack_quant_core::canonical::{CANONICAL_VERSION, content_hash};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{ScalarTimeSeries, SeriesInterpolation};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use history_workloads::{Case, Fixture, Leg};
use rust_decimal_macros::dec;
use serde_json::{Value, json};
use time::Month;

fn quarterly_act360() -> ScheduleParams {
    ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::ShortFront,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions")
}

fn sofr_rate(spread_bp: Decimal) -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        forward_curve_id: Some("USD-SOFR".into()),
        spread_bp,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: Some(
            finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily,
        ),
        reset_lag_days: 0,
        fixing_calendar_id: Some("sofr".into()),
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    }
}

fn d(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).unwrap()
}

fn flow_record(schedule: &CashFlowSchedule) -> Value {
    let bits: Vec<_> = schedule.get_flows().iter().map(|flow| {
        json!({
            "date": flow.get_date().to_string(), "kind": flow.get_kind().to_string(),
            "currency": flow.get_amount().currency().to_string(),
            "amount_decimal_bytes": flow.get_amount().amount_decimal().serialize(),
            "amount_bits": flow.get_amount().amount().to_bits(),
            "reset_date": flow.get_reset_date().map(|date| date.to_string()),
            "principal_date": flow.get_balance_date().map(|date| date.to_string()),
            "principal_delta_bytes": flow.get_principal_delta().map(|value| value.amount_decimal().serialize()),
            "accrual_factor_bits": flow.get_accrual_factor().to_bits(),
            "rate_bits": flow.get_rate().map(f64::to_bits),
            "accrual": flow.get_accrual(),
            "projected_index_rate_bits": flow.get_accrual().as_ref().and_then(|a| a.get_projected_index_rate()).map(f64::to_bits),
        })
    }).collect();
    let fixings: Vec<_> = schedule
        .get_meta()
        .projected_fixings
        .iter()
        .map(|fixing| {
            json!({
                "index_id": fixing.index_id(), "date": fixing.date().to_string(),
                "value_bits": fixing.value().to_bits(),
            })
        })
        .collect();
    json!({"schedule": schedule, "flow_bits": bits, "normalized_fixing_bits": fixings})
}

fn history_bits(history: &[(Date, f64)]) -> Value {
    Value::Array(
        history
            .iter()
            .map(|(date, value)| json!({"date":date.to_string(), "value_bits":value.to_bits()}))
            .collect(),
    )
}

fn matrix_record(fixture: &Fixture, schedule: &CashFlowSchedule) -> Value {
    let reference = history_workloads::check(fixture, schedule);
    let coupon_reference: Vec<_> = reference
        .coupons
        .iter()
        .map(|coupon| {
            json!({
                "start":coupon.start.to_string(), "end":coupon.end.to_string(),
                "payment":coupon.payment.to_string(), "reset":coupon.reset.to_string(),
                "accrual_factor":coupon.accrual_factor, "index_rate":coupon.index_rate,
                "all_in_rate":coupon.all_in_rate, "amount":coupon.amount,
            })
        })
        .collect();
    let raw_reference: Vec<_> = reference
        .raw_fixings
        .iter()
        .map(|(date, value)| {
            json!({
                "date":date.to_string(), "raw_rate":value, "raw_rate_bits":value.to_bits(),
            })
        })
        .collect();
    let descriptor = json!({
        "id": format!("{}/{}", fixture.case.leg.group(), fixture.case.suffix()),
        "leg": fixture.case.leg.index(), "issue":"2025-01-15", "maturity":"2041-01-15",
        "curve_base":"2024-12-01", "as_of":fixture.as_of.to_string(),
        "notional_usd":1_000_000, "coupons":64, "pieces":fixture.case.pieces,
        "extra_history":fixture.case.extra_history,
        "required_history_count":fixture.required_history.len(), "total_series_count":fixture.history.len(),
        "frequency_months":3, "day_count":"act_360", "calendar":"weekends_only",
        "payment_convention":"modified_following", "adjust_accrual_dates":false,
        "payment_lag_days":0, "term_reset_lag_business_days":2,
        "overnight_reset_lag":0, "spread_bp":200, "gearing":1,
        "compounding":match fixture.case.leg { Leg::Term => "simple", Leg::Overnight => "in_arrears_lookback0" },
        "fixing_calendar":"weekends_only", "publication_phase":"before_release",
        "curve_knots":[[0.0,0.03],[40.0,0.05]], "curve_interpolation":"log_linear",
        "series_currency":"USD", "series_interpolation":"linear",
    });
    json!({
        "fixture":descriptor,
        "fixture_hash":content_hash(&descriptor).unwrap(), "market":fixture.market,
        "required_history":history_bits(&fixture.required_history),
        "required_history_hash":content_hash(&history_bits(&fixture.required_history)).unwrap(),
        "full_history":history_bits(&fixture.history),
        "full_history_hash":content_hash(&history_bits(&fixture.history)).unwrap(),
        "independent_coupon_reference":coupon_reference, "independent_raw_reference":raw_reference,
        "bounds": {
            "term_amount_usd":history_workloads::TERM_AMOUNT_BOUND,
            "overnight_amount_usd":history_workloads::OVERNIGHT_AMOUNT_BOUND,
            "term_annualized_rate":history_workloads::TERM_RATE_BOUND,
            "overnight_annualized_rate":history_workloads::RATE_BOUND, "raw_fixing_rate":1e-11,
            "accrual_factor":1e-12,
            "same_build_candidate_float_bits_and_decimal_metadata":"exact",
        },
        "output":flow_record(schedule),
        "counts": {"flows":schedule.get_flows().len(), "coupons":schedule.coupons().count(),
            "normalized_fixings":schedule.get_meta().projected_fixings.len()},
        "counter_kind":"structural counts from a separate untimed operation; no production counters",
    })
}

#[test]
fn ccm_history_axes_preserve_complete_economics() {
    for leg in [Leg::Term, Leg::Overnight] {
        let mut anchor: Option<Value> = None;
        let mut required_hash = None;
        for case in history_workloads::cases(leg) {
            let fixture = history_workloads::fixture(case, history_workloads::mixed_cutoff());
            let market_before = content_hash(&fixture.market).unwrap();
            let schedule = fixture
                .builder
                .build(Some(&fixture.market), Some(fixture.as_of))
                .unwrap();
            history_workloads::check(&fixture, &schedule);
            assert_eq!(content_hash(&fixture.market).unwrap(), market_before);
            let output = flow_record(&schedule);
            if let Some(expected) = &anchor {
                assert_eq!(output["flow_bits"], expected["flow_bits"]);
                assert_eq!(
                    output["normalized_fixing_bits"],
                    expected["normalized_fixing_bits"]
                );
                assert_eq!(
                    output["schedule"]["meta"]["overnight_coupons"],
                    expected["schedule"]["meta"]["overnight_coupons"]
                );
                // Grid anchors identify each contractual window. The independent
                // schedule check above verifies each against its window start.
                if case.pieces == 16 {
                    assert_eq!(&output, expected);
                }
            } else {
                anchor = Some(output);
            }
            let required = content_hash(&history_bits(&fixture.required_history)).unwrap();
            if let Some(expected) = &required_hash {
                assert_eq!(&required, expected);
            } else {
                required_hash = Some(required);
            }
        }
    }
}

#[test]
fn ccm_history_cutoffs_and_irrelevant_history_preserve_selection() {
    for leg in [Leg::Term, Leg::Overnight] {
        let fresh = history_workloads::fixture(
            Case {
                leg,
                pieces: 16,
                extra_history: 0,
            },
            history_workloads::curve_base(),
        );
        let populated = history_workloads::fixture(
            Case {
                leg,
                pieces: 16,
                extra_history: 10_000,
            },
            history_workloads::curve_base(),
        );
        let empty_output = fresh
            .builder
            .build(Some(&fresh.market), Some(fresh.as_of))
            .unwrap();
        let populated_output = populated
            .builder
            .build(Some(&populated.market), Some(populated.as_of))
            .unwrap();
        history_workloads::check(&fresh, &empty_output);
        history_workloads::check(&populated, &populated_output);
        assert_eq!(flow_record(&empty_output), flow_record(&populated_output));
        let mixed = history_workloads::fixture(
            Case {
                leg,
                pieces: 16,
                extra_history: 250,
            },
            history_workloads::mixed_cutoff(),
        );
        let implicit = mixed
            .builder
            .build(Some(&mixed.market), Some(history_workloads::curve_base()))
            .unwrap();
        assert_eq!(flow_record(&implicit), flow_record(&empty_output));
        let explicit = mixed
            .builder
            .build(Some(&mixed.market), Some(mixed.as_of))
            .unwrap();
        history_workloads::check(&mixed, &explicit);
        assert_ne!(
            explicit.coupons().next().unwrap().get_amount(),
            implicit.coupons().next().unwrap().get_amount()
        );
        let historical = history_workloads::fixture(
            Case {
                leg,
                pieces: 16,
                extra_history: 250,
            },
            d(2041, Month::January, 16),
        );
        let output = historical
            .builder
            .build(Some(&historical.market), Some(historical.as_of))
            .unwrap();
        history_workloads::check(&historical, &output);
    }
}

fn short_builder(method: FloatingLegCompounding) -> CashFlowBuilder {
    let mut rate_spec = sofr_rate(dec!(0));
    rate_spec.index_id = "CCM-SHORT".into();
    rate_spec.forward_curve_id = Some("CCM-SHORT".into());
    rate_spec.fixing_calendar_id = Some("weekends_only".into());
    if matches!(method, FloatingLegCompounding::Simple) {
        rate_spec.overnight_basis = None;
        rate_spec.overnight_index_constraints = None;
        rate_spec.index_day_count = Some(DayCount::Act360);
    }
    rate_spec.compounding = method;
    if method == FloatingLegCompounding::Simple {
        rate_spec.overnight_basis = None;
        rate_spec.overnight_index_constraints = None;
        rate_spec.index_day_count = Some(DayCount::Act360);
    }
    let mut params = quarterly_act360();
    params.set_stub(StubKind::ShortBack);
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::new(1_000_000.0, Currency::USD).unwrap(),
            d(2025, Month::June, 2),
            d(2025, Month::June, 2),
            d(2025, Month::June, 16),
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(FloatingCouponSpec {
            rate_spec,
            coupon_type: CouponType::Cash,
            schedule: params,
        })
        .expect("valid floating cf");
    builder
}

fn short_market(observations: Vec<(Date, f64)>) -> MarketContext {
    let forward =
        ForwardCurve::flat("CCM-SHORT", d(2025, Month::June, 9), 0.09, DayCount::Act360).unwrap();
    let market = MarketContext::new()
        .insert(forward)
        .expect("insert market curve");
    if observations.is_empty() {
        market
    } else {
        market.insert_series(
            ScalarTimeSeries::new(
                "FIXING:CCM-SHORT",
                observations,
                Some(Currency::USD),
                SeriesInterpolation::Linear,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
    }
}

fn short_past() -> Vec<(Date, f64)> {
    vec![
        (d(2025, Month::June, 2), 0.020),
        (d(2025, Month::June, 3), 0.021),
        (d(2025, Month::June, 4), 0.022),
        (d(2025, Month::June, 5), 0.023),
        (d(2025, Month::June, 6), 0.024),
    ]
}

fn short_record() -> Value {
    let method = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    let builder = short_builder(method);
    let cutoff = d(2025, Month::June, 9);
    let mut history = short_past();
    history.push((cutoff, 0.032));
    let market = short_market(history.clone())
        .with_published_fixings(cutoff, vec!["CCM-SHORT".into()])
        .unwrap();
    let output = builder.build(Some(&market), Some(cutoff)).unwrap();
    let mut future_history = history;
    future_history.push((d(2025, Month::June, 10), 0.99));
    let future_output = builder
        .build(
            Some(
                &short_market(future_history)
                    .with_published_fixings(cutoff, vec!["CCM-SHORT".into()])
                    .unwrap(),
            ),
            Some(cutoff),
        )
        .unwrap();
    assert_eq!(flow_record(&output), flow_record(&future_output));
    // Independent Decimal ACT/360 deposits for one and three days on a
    // 9% continuous curve. The bounds allow accumulated binary rounding
    // in the annualized rate and its million-dollar coupon.
    let proj_1d = 0.0900112509375586;
    let weights = [
        (0.020, 1.0),
        (0.021, 1.0),
        (0.022, 1.0),
        (0.023, 1.0),
        (0.024, 3.0),
        (0.032, 1.0),
        (proj_1d, 1.0),
        (proj_1d, 1.0),
        (proj_1d, 1.0),
        (0.09003375843908226, 3.0),
    ];
    let expected = 2029.8039461684361;
    let expected_rate = 0.05219495861575979;
    for schedule in [&output, &future_output] {
        assert_eq!(schedule.coupons().count(), 1);
        let coupon = schedule.coupons().next().unwrap();
        let meta = schedule.get_meta();
        let observations = &meta.overnight_coupons[0].observations;
        assert_eq!(observations.len(), weights.len());
        for (row, (quote, days)) in observations.iter().zip(weights) {
            assert_eq!(row.published, row.observation_date <= cutoff);
            assert!(row.model.is_none());
            assert_eq!(f64::from(row.weight_days), days);
            assert!((row.raw_rate - quote).abs() <= 1e-11);
        }
        assert_eq!(meta.projected_fixings.len(), 4);
        for (fixing, day) in meta.projected_fixings.iter().zip([10, 11, 12, 13]) {
            assert_eq!(fixing.date(), d(2025, Month::June, day));
            assert_eq!(fixing.as_of(), cutoff);
            assert_eq!(fixing.source(), "CCM-SHORT");
            assert_eq!(fixing.index_id(), "CCM-SHORT");
        }
        assert!((coupon.get_rate().unwrap() - expected_rate).abs() <= 1e-12);
        assert!((coupon.get_amount().amount() - expected).abs() <= 1e-8);
    }

    let mut missing = short_past();
    missing.retain(|(date, _)| *date != d(2025, Month::June, 4));
    let error = short_builder(method)
        .build(Some(&short_market(missing)), Some(cutoff))
        .unwrap_err();
    assert!(error.to_string().contains("2025-06-04"));
    let errors = [
        json!({"kind":error.kind().as_str(), "debug":format!("{error:?}"), "message":error.to_string()}),
    ];
    let missing_error = short_builder(FloatingLegCompounding::Simple)
        .build(Some(&short_market(vec![])), Some(cutoff))
        .unwrap_err();
    assert!(missing_error.to_string().contains("FIXING:CCM-SHORT"));
    json!({"id":"same_day_future_and_missing_history", "market":market,
        "observations_and_weights":weights, "expected_amount":expected, "amount_bound_usd":1e-8,
        "output":flow_record(&output), "future_junk_output":flow_record(&future_output),
        "missing_supplied_history_errors":errors,
        "absent_series_error":{"kind":missing_error.kind().as_str(),"debug":format!("{missing_error:?}"),"message":missing_error.to_string()}})
}

#[test]
fn ccm_history_same_day_future_and_missing_controls() {
    short_record();
}

fn holiday_record() -> Value {
    let start = d(2025, Month::April, 17);
    let end = d(2025, Month::April, 21);
    let forward = ForwardCurve::flat("USD-SOFR", end, 0.07, DayCount::Act360).unwrap();
    let market = MarketContext::new()
        .insert(forward)
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                vec![(start, 0.05)],
                None,
                SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .unwrap(),
        );
    let market = market
        .with_published_fixings(end, vec!["USD-SOFR".into()])
        .unwrap();
    let mut builder = CashFlowSchedule::builder();
    let output = builder
        .principal(
            Money::new(1_000_000.0, Currency::USD).unwrap(),
            start,
            start,
            end,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(FloatingCouponSpec {
            rate_spec: sofr_rate(dec!(0)),
            coupon_type: CouponType::Cash,
            schedule: quarterly_act360(),
        })
        .expect("valid floating cf")
        .build(Some(&market), Some(end))
        .unwrap();
    // Independent ACT/360 four-day carry from Maundy Thursday.
    let expected = 555.5555555555555;
    assert!((output.coupons().next().unwrap().get_rate().unwrap() - 0.05).abs() <= 1e-12);
    assert_eq!(output.coupons().count(), 1);
    assert!(output.get_meta().projected_fixings.is_empty());
    let rows = &output.get_meta().overnight_coupons[0].observations;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].observation_date, start);
    assert_eq!(rows[0].weight_days, 4);
    assert!(rows[0].published);
    assert!(rows[0].model.is_none());
    assert!((output.coupons().next().unwrap().get_amount().amount() - expected).abs() <= 1e-8);
    json!({"id":"sofr_good_friday_four_day_carry", "market":market,"expected_amount":expected,"amount_bound_usd":1e-8,"output":flow_record(&output)})
}

#[test]
fn ccm_history_sofr_holiday_carry() {
    holiday_record();
}

fn convention_records() -> Vec<Value> {
    let may = Month::May;
    let june = Month::June;
    // Dated market inputs and independent 60-digit Decimal ACT/360
    // settlement records. Tolerances cover binary overnight accumulation.
    let fixings = std::collections::BTreeMap::from([
        (d(2025, may, 29), 0.0207),
        (d(2025, may, 30), 0.0208),
        (d(2025, june, 2), 0.0211),
        (d(2025, june, 3), 0.0212),
        (d(2025, june, 4), 0.0213),
        (d(2025, june, 5), 0.0214),
        (d(2025, june, 6), 0.0215),
        (d(2025, june, 9), 0.0201),
        (d(2025, june, 10), 0.0202),
        (d(2025, june, 11), 0.0203),
        (d(2025, june, 12), 0.0204),
        (d(2025, june, 13), 0.0205),
    ]);
    let ordinary = vec![
        (d(2025, june, 2), 1),
        (d(2025, june, 3), 1),
        (d(2025, june, 4), 1),
        (d(2025, june, 5), 1),
        (d(2025, june, 6), 3),
        (d(2025, june, 9), 1),
        (d(2025, june, 10), 1),
        (d(2025, june, 11), 1),
        (d(2025, june, 12), 1),
        (d(2025, june, 13), 3),
    ];
    let lookback = vec![
        (d(2025, may, 29), 1),
        (d(2025, may, 30), 1),
        (d(2025, june, 2), 1),
        (d(2025, june, 3), 1),
        (d(2025, june, 4), 3),
        (d(2025, june, 5), 1),
        (d(2025, june, 6), 1),
        (d(2025, june, 9), 1),
        (d(2025, june, 10), 1),
        (d(2025, june, 11), 3),
    ];
    let shifted = vec![
        (d(2025, may, 29), 1),
        (d(2025, may, 30), 3),
        (d(2025, june, 2), 1),
        (d(2025, june, 3), 1),
        (d(2025, june, 4), 1),
        (d(2025, june, 5), 1),
        (d(2025, june, 6), 3),
        (d(2025, june, 9), 1),
        (d(2025, june, 10), 1),
        (d(2025, june, 11), 1),
    ];
    let cutoff = vec![
        (d(2025, june, 2), 1),
        (d(2025, june, 3), 1),
        (d(2025, june, 4), 1),
        (d(2025, june, 5), 1),
        (d(2025, june, 6), 3),
        (d(2025, june, 9), 1),
        (d(2025, june, 10), 1),
        (d(2025, june, 11), 1),
        (d(2025, june, 11), 1),
        (d(2025, june, 11), 3),
    ];
    [
        ("historical_lookback2",FloatingLegCompounding::CompoundedInArrears { lookback_days:2 },lookback,0.020850186714361455,810.8405944473899),
        ("historical_shift2",FloatingLegCompounding::CompoundedWithObservationShift { shift_days:2 },shifted,0.020950244875366928,814.7317451531584),
        ("historical_cutoff2",FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days:2 },cutoff,0.0208144403654722,809.4504586572523),
        ("historical_simple_average",FloatingLegCompounding::SimpleAverage,ordinary,0.02085714285714286,811.1111111111111),
    ].into_iter().map(|(id,method,expected_slices,expected_rate,expected)| {
        let mut observed = std::collections::BTreeMap::new();
        for (date,_) in &expected_slices { observed.insert(*date,fixings[date]); }
        let market = short_market(observed.iter().map(|(date,rate)| (*date,*rate)).collect());
        let output = short_builder(method)
            .build(Some(&market), Some(d(2025,june,16))).unwrap();
        let compiled = OvernightObservationSchedule::compile(d(2025,june,2),d(2025,june,16),method,
            calendar_by_id_strict("weekends_only").unwrap()).unwrap();
        assert_eq!(compiled.get_observations().len(),expected_slices.len());
        for (actual,(date,days)) in compiled.get_observations().iter().zip(&expected_slices) {
            assert_eq!(actual.observation_date,*date);
            assert_eq!(i64::from(actual.weight_days),*days);
        }
        let coupon=output.coupons().next().unwrap();
        assert!((coupon.get_rate().unwrap() - expected_rate).abs() <= 1e-12);
        assert_eq!(output.coupons().count(),1);
        assert!(output.get_meta().projected_fixings.is_empty());
        let rows=&output.get_meta().overnight_coupons[0].observations;
        assert_eq!(rows.len(),expected_slices.len());
        for (row,(date,days)) in rows.iter().zip(&expected_slices) {
            assert!(row.published);
            assert!(row.model.is_none());
            assert_eq!(row.observation_date,*date);
            assert_eq!(i64::from(row.weight_days),*days);
            assert_eq!(row.raw_rate,observed[date]);
        }
        assert!((coupon.get_amount().amount()-expected).abs() <= 1e-8);
        let reference:Vec<_> = expected_slices.iter().map(|(date,days)| json!({"date":date.to_string(),"weight_days":days,"raw_rate":observed[date]})).collect();
        json!({"id":id,"method":method,"market":market,"explicit_observation_reference":reference,
            "expected_amount":expected,"amount_bound_usd":1e-8,"output":flow_record(&output)})
    }).collect()
}

#[test]
fn ccm_history_lookback_shift_cutoff_and_average() {
    convention_records();
}

fn roll_record(leg: Leg) -> Value {
    let fixture = history_workloads::fixture(
        Case {
            leg,
            pieces: 16,
            extra_history: 250,
        },
        history_workloads::mixed_cutoff(),
    );
    let before = content_hash(&fixture.market).unwrap();
    let initial = fixture
        .builder
        .build(Some(&fixture.market), Some(fixture.as_of))
        .unwrap();
    history_workloads::check(&fixture, &initial);
    let horizon = d(2025, Month::October, 15);
    let realized = roll_fixings(
        &fixture.market,
        &initial.get_meta().projected_fixings,
        fixture.as_of,
        horizon,
    )
    .unwrap();
    assert_eq!(content_hash(&fixture.market).unwrap(), before);
    let curve_base_before = realized.get_forward(leg.index()).unwrap().base_date();
    assert_eq!(curve_base_before, history_workloads::curve_base());
    let rolled = realized.condition(horizon).unwrap();
    let curve_base_after = rolled.get_forward(leg.index()).unwrap().base_date();
    assert_eq!(curve_base_after, horizon);
    let direct = fixture
        .builder
        .build(Some(&realized), Some(horizon))
        .unwrap();
    let advanced = fixture.builder.build(Some(&rolled), Some(horizon)).unwrap();
    // Both markets retain the original contractual economics after materialization.
    history_workloads::check_at(&fixture, &direct, horizon);
    history_workloads::check_at(&fixture, &advanced, horizon);
    assert_eq!(direct.get_flows().len(), advanced.get_flows().len());
    for (left, right) in direct.get_flows().iter().zip(advanced.get_flows()) {
        assert_eq!(
            (left.get_date(), left.get_kind(), left.get_reset_date()),
            (right.get_date(), right.get_kind(), right.get_reset_date())
        );
        assert_eq!(left.get_amount().currency(), right.get_amount().currency());
        assert!(
            (left.get_amount().amount() - right.get_amount().amount()).abs()
                <= history_workloads::OVERNIGHT_AMOUNT_BOUND
        );
    }
    let series_id = format!("FIXING:{}", leg.index());
    let preserved = realized.get_series(&series_id).unwrap();
    for (date, value) in &fixture.history {
        assert_eq!(
            preserved.get_value_exact(*date).unwrap().to_bits(),
            value.to_bits()
        );
    }
    let selected: Vec<_> = initial
        .get_meta()
        .projected_fixings
        .iter()
        .filter(|fixing| (fixture.as_of..horizon).contains(&fixing.date()))
        .collect();
    assert_eq!(
        preserved.model_fixings().iter().collect::<Vec<_>>(),
        selected
    );
    let origin_fixings:Vec<_> = preserved.model_fixings().iter()
        .map(|fixing| json!({"date":fixing.date().to_string(),"value_bits":fixing.value().to_bits()})).collect();
    assert!(!origin_fixings.is_empty());
    json!({"id":format!("{}_materialize_roll_rebuild",leg.index()),"origin":fixture.as_of.to_string(),"horizon":horizon.to_string(),
        "curve_base_before":curve_base_before.to_string(),"curve_base_after":curve_base_after.to_string(),"roll_days":318,
        "crossed_raw_observations":origin_fixings,"input_market_hash":before,
        "realized_market":realized,"rolled_market":rolled,"initial":flow_record(&initial),
        "unrolled_forward_rebuild":flow_record(&direct),"rolled_forward_rebuild":flow_record(&advanced),
        "roll_comparison_amount_bound_usd":history_workloads::OVERNIGHT_AMOUNT_BOUND,
        "candidate_against_C0":"exact per separate output; roll comparison is not general PV invariance"})
}

#[test]
fn ccm_history_materialize_roll_rebuild() {
    roll_record(Leg::Term);
    roll_record(Leg::Overnight);
}

#[test]
#[ignore = "CCM-I2 full numerical/metadata export; set CCM_CASHFLOW_HISTORY_EXPORT"]
fn ccm_history_accuracy_export() {
    let mut records = Vec::new();
    for leg in [Leg::Term, Leg::Overnight] {
        for case in history_workloads::cases(leg) {
            let fixture = history_workloads::fixture(case, history_workloads::mixed_cutoff());
            let before = content_hash(&fixture.market).unwrap();
            let output = fixture
                .builder
                .build(Some(&fixture.market), Some(fixture.as_of))
                .unwrap();
            let mut record = matrix_record(&fixture, &output);
            assert_eq!(content_hash(&fixture.market).unwrap(), before);
            record["input_market_unchanged"] = json!(true);
            records.push(record);
        }
    }
    records.push(short_record());
    records.push(holiday_record());
    records.extend(convention_records());
    records.push(roll_record(Leg::Term));
    records.push(roll_record(Leg::Overnight));
    let document = json!({"schema_version":1,"canonical_version":CANONICAL_VERSION,
        "capture_kind":"untimed deterministic numerical records, no latency/allocation claim",
        "candidate_contract":"all C0 output bits, Decimal representations, ordered metadata and error signatures must remain exact",
        "records":records});
    let path = std::env::var_os("CCM_CASHFLOW_HISTORY_EXPORT")
        .expect("explicit history export destination");
    std::fs::write(path, serde_json::to_vec_pretty(&document).unwrap()).unwrap();
}
