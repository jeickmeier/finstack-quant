//! Economic regression cases from the cashflow pipeline audit.
use cf::builder::{
    CashFlowSchedule, FloatingLegCompounding, OvernightObservationSchedule,
    OvernightRateConstraints,
};
use finstack_quant_cashflows as cf;
use finstack_quant_cashflows::builder::{RollRule, ScheduleParams};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use serde_json::{Value, json};

fn semiannual_30360() -> ScheduleParams {
    ScheduleParams {
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Thirty360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: "weekends_only".into(),
        stub: StubKind::ShortFront,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::None,
    }
}

fn quarterly_act360() -> ScheduleParams {
    ScheduleParams {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: "weekends_only".into(),
        stub: StubKind::ShortFront,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::None,
    }
}

fn spec(issue: &str, maturity: &str) -> Value {
    json!({"notional":{"initial":{"amount":"1000000","currency":"USD"},"amort":"none"},
    "issue_date":issue,"maturity":maturity,"coupon_program":[{"kind":"fixed","spec":{
        "coupon_type":"cash","rate":"0.1","frequency":{"count":3,"unit":"months"},
        "day_count":"act_360","business_day_convention":"unadjusted",
        "calendar_id":"weekends_only","stub":"short_back","payment_lag_days":0}}]})
}
fn build(v: Value) -> CashFlowSchedule {
    serde_json::from_value::<cf::CashflowScheduleBuildSpec>(v)
        .expect("valid spec")
        .build(None, None)
        .expect("valid economics")
}
fn date(s: &str) -> finstack_quant_core::dates::Date {
    finstack_quant_core::dates::parse_iso_date(s).expect("date")
}
fn accrued_json(raw: &str, as_of: &str, config: Option<&str>) -> finstack_quant_core::Result<f64> {
    let schedule: CashFlowSchedule = serde_json::from_str(raw).expect("schedule JSON");
    let config = config.map_or_else(cf::accrual::AccrualConfig::default, |json| {
        serde_json::from_str(json).expect("accrual config JSON")
    });
    cf::accrual::accrued_interest_amount(&schedule, date(as_of), &config)
        .map(|money| money.amount())
}
// Offline date counts and Decimal coupon ledgers are stated in raw
// units. The 1e-8 USD budget allows f64 conversion at million-dollar scale.
fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-8,
        "actual {actual}, expected {expected}"
    );
}

#[test]
fn act365l_balance_segments_preserve_the_full_coupon_denominator() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::{context::MarketContext, term_structures::ForwardCurve};
    for (issue, maturity, balance_change, frequency, mat_factor, ledger) in [
        (
            "2023-03-01",
            "2024-03-01",
            "2023-06-01",
            json!({"count":1,"unit":"years"}),
            0.9090909090909091,
            [
                (0.25136612021857924, 25136.612021857924),
                (0.7486338797814208, 37431.69398907104),
            ],
        ),
        (
            "2023-12-01",
            "2024-03-01",
            "2023-12-15",
            json!({"count":3,"unit":"months"}),
            0.9757398027192749,
            [
                (0.03825136612021858, 3825.136612021858),
                (0.2103825136612022, 10519.125683060109),
            ],
        ),
    ] {
        for floating in [false, true] {
            let mut value = spec(issue, maturity);
            value["coupon_program"][0]["spec"]["frequency"] = frequency.clone();
            value["coupon_program"][0]["spec"]["day_count"] = json!("act_365l");
            value["principal_events"] = json!([{
                "date":balance_change, "payment_date":balance_change, "kind":"amortization",
                "delta":{"amount":"-500000","currency":"USD"}
            }]);
            // The independent deposit factors are quoted at 10% on
            // ACT/365L. Both coupons use a 366-day denominator.
            let curve = ForwardCurve::from_dates(
                "TERM",
                date(issue),
                &[(date(issue), 1.0), (date(maturity), mat_factor)],
                DayCount::Act365F,
                finstack_quant_core::math::interp::InterpStyle::LogLinear,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                None,
            )
            .expect("flat term curve");
            let market = MarketContext::new()
                .insert(curve)
                .expect("insert market curve");
            if floating {
                value["coupon_program"][0]["kind"] = json!("floating");
                value["coupon_program"][0]["spec"]
                    .as_object_mut()
                    .expect("coupon")
                    .remove("rate");
                value["coupon_program"][0]["spec"]["rate_spec"] = json!({
                    "index_id":"TERM", "forward_curve_id":"TERM", "spread_bp":"0", "reset_frequency":frequency,
                    "reset_lag_days":0
                });
            }
            let schedule = serde_json::from_value::<cf::CashflowScheduleBuildSpec>(value)
                .expect("spec")
                .build(Some(&market), Some(date(issue)))
                .expect("coupon schedule");
            let coupons: Vec<_> = schedule.coupons().collect();
            assert_eq!(coupons.len(), ledger.len());
            for (coupon, (fraction, amount)) in coupons.iter().zip(ledger) {
                assert_eq!(coupon.get_date(), date(maturity));
                assert!((coupon.get_accrual_factor() - fraction).abs() < 1e-12);
                close(coupon.get_amount().amount(), amount);
            }
        }
    }
}

#[test]
fn act365l_periodic_fees_use_actual_stub_boundaries_for_every_balance_segment() {
    use finstack_quant_core::dates::{DayCount, DayCountContext, Tenor};
    for (issue, maturity, change, stub, frequency, point, weighted) in [
        // The ICMA reference includes Feb 29, but this short coupon does not.
        (
            "2024-03-01",
            "2025-01-01",
            "2024-06-01",
            "short_front",
            Tenor::annual(),
            // 92 + 214 actual days, 365-day basis. The fee is 100 bp
            // on USD 1m at opening and USD 500k after the repayment.
            [(0.8383561643835616, 8383.561643835616)],
            [
                (0.25205479452054796, 2520.5479452054797),
                (0.5863013698630137, 2931.5068493150684),
            ],
        ),
        // A long first coupon begins before its adjacent ICMA reference.
        (
            "2023-12-01",
            "2025-01-01",
            "2024-01-15",
            "long_front",
            Tenor::annual(),
            // 45 + 352 actual days, 365-day basis. The fee is 100 bp
            // on USD 1m at opening and USD 500k after the repayment.
            [(1.0876712328767124, 10876.712328767124)],
            [
                (0.1232876712328767, 1232.876712328767),
                (0.9643835616438357, 4821.917808219178),
            ],
        ),
        // The first balance segment ends before the full coupon's leap day.
        (
            "2023-03-01",
            "2024-03-01",
            "2023-06-01",
            "short_front",
            Tenor::annual(),
            // 92 + 274 actual days, 366-day basis. The fee is 100 bp
            // on USD 1m at opening and USD 500k after the repayment.
            [(1.0, 10000.0)],
            [
                (0.25136612021857924, 2513.6612021857923),
                (0.7486338797814208, 3743.1693989071036),
            ],
        ),
        // A non-annual coupon crosses into a leap year after the first segment.
        (
            "2023-12-01",
            "2024-03-01",
            "2023-12-15",
            "short_front",
            Tenor::quarterly(),
            // 14 + 77 actual days, 366-day basis. The fee is 100 bp
            // on USD 1m at opening and USD 500k after the repayment.
            [(0.24863387978142076, 2486.3387978142077)],
            [
                (0.03825136612021858, 382.5136612021858),
                (0.2103825136612022, 1051.9125683060108),
            ],
        ),
    ] {
        for (basis, expected) in [
            ("point_in_time", point.as_slice()),
            ("time_weighted_average", weighted.as_slice()),
        ] {
            let mut value = spec(issue, maturity);
            value["coupon_program"] = json!([]);
            value["fees"] = json!([{"periodic_bp":{
                "base":"drawn", "bp":"100", "frequency":frequency,
                "day_count":"act_365l", "business_day_convention":"unadjusted",
                "calendar_id":"weekends_only", "stub":stub, "accrual_basis":basis
            }}]);
            value["principal_events"] = json!([{
                "date":change, "payment_date":change, "kind":"amortization",
                "delta":{"amount":"-500000","currency":"USD"}
            }]);
            let schedule = build(value);
            let fees: Vec<_> = schedule
                .get_flows()
                .iter()
                .filter(|flow| flow.get_kind() == CFKind::Fee)
                .collect();
            assert_eq!(fees.len(), expected.len());
            for (flow, (fraction, cash)) in fees.iter().zip(expected) {
                assert_eq!(flow.get_date(), date(maturity));
                assert!((flow.get_accrual_factor() - fraction).abs() < 1e-12);
                close(flow.get_amount().amount(), *cash);
                let accrual = flow.get_accrual().as_ref().expect("fee accrual metadata");
                assert_eq!(
                    accrual.get_context().get_coupon_period(),
                    Some((date(issue), date(maturity)))
                );
                let context = DayCountContext {
                    frequency: Some(frequency),
                    coupon_period: accrual.get_context().get_coupon_period(),
                    ..Default::default()
                };
                close(
                    flow.get_accrual_factor(),
                    DayCount::Act365L
                        .year_fraction(accrual.get_start(), accrual.get_end(), context)
                        .expect("segment retains its actual enclosing coupon"),
                );
            }
        }
    }
}

#[test]
fn b13_adjusted_payment_does_not_delay_amortization_interest_base() {
    let mut v = spec("2025-02-15", "2026-02-15");
    v["notional"]["amort"] =
        json!({"linear_to":{"final_notional":{"amount":"0","currency":"USD"}}});
    v["coupon_program"][0]["spec"]["rate"] = json!("0.05");
    v["coupon_program"][0]["spec"]["day_count"] = json!("act_365f");
    v["coupon_program"][0]["spec"]["business_day_convention"] = json!("following");
    let schedule = build(v);
    let last_coupon = schedule.coupons().last().expect("last quarterly coupon");
    close(last_coupon.get_amount().amount(), 3150.6849315068494);
    let replay: CashFlowSchedule =
        serde_json::from_str(&serde_json::to_string(&schedule).expect("serialize schedule"))
            .expect("restore schedule");
    let balances = replay.outstanding_by_date().expect("economic balances");
    close(
        balances
            .iter()
            .find(|(day, _)| *day == date("2025-11-15"))
            .expect("Saturday amortization boundary")
            .1
            .amount(),
        250_000.0,
    );
    assert!(
        replay
            .get_flows()
            .iter()
            .any(|flow| flow.get_kind() == CFKind::Amortization
                && flow.get_date() == date("2025-11-17")
                && flow.get_balance_date() == Some(date("2025-11-15")))
    );
}

#[test]
fn b14_midperiod_draw_accrues_from_its_event_date() {
    let mut v = spec("2025-01-01", "2025-04-01");
    v["notional"]["initial"]["amount"] = json!("0");
    v["principal_events"] = json!([{
        "date":"2025-02-01", "payment_date": "2025-02-03", "delta":{"amount":"1000000","currency":"USD"},
        "settlement_cash":{"amount":"-1000000","currency":"USD"}, "kind":"notional"
    }]);
    let schedule = build(v);
    // No interest before the draw and 59 ACT/360 days from the event date.
    let coupons: Vec<_> = schedule.coupons().collect();
    assert_eq!(coupons.len(), 2);
    close(coupons[0].get_amount().amount(), 0.0);
    close(coupons[1].get_amount().amount(), 16388.88888888889);
    let draw = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_amount().amount() < 0.0)
        .expect("draw cashflow");
    assert_eq!(draw.get_date(), date("2025-02-03"));
    assert_eq!(
        draw.get_balance_date().expect("principal row balance date"),
        date("2025-02-01")
    );
}

#[test]
fn b13_preceding_final_payment_includes_contractual_pik() {
    let mut v = spec("2024-01-01", "2024-03-31");
    v["coupon_program"][0]["spec"]["coupon_type"] = json!("pik");
    v["coupon_program"][0]["spec"]["business_day_convention"] = json!("preceding");
    let schedule = build(v);
    let redemption = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Notional && flow.get_amount().amount() > 0.0)
        .expect("final redemption");
    assert!(redemption.get_date() < date("2024-03-31"));
    close(redemption.get_amount().amount(), 1_025_000.0);
}

#[test]
fn b14_overnight_principal_events_preserve_cumulative_rate_clock() {
    use finstack_quant_core::market_data::{context::MarketContext, term_structures::ForwardCurve};
    let mut v = spec("2025-01-06", "2025-01-08");
    v["coupon_program"][0]["kind"] = json!("floating");
    v["coupon_program"][0]["spec"]
        .as_object_mut()
        .expect("spec")
        .remove("rate");
    v["coupon_program"][0]["spec"]["rate_spec"] = json!({
        "index_id":"RFR", "forward_curve_id":"RFR", "spread_bp":"0", "reset_frequency":{"count":3,"unit":"months"},
        "reset_lag_days":0, "compounding":{"compounded_in_arrears":{"lookback_days":0}},
        "overnight_basis":"act_360"
    });
    v["principal_events"] = json!([{
        "date":"2025-01-07", "payment_date":"2025-01-07", "kind":"amortization",
        "delta":{"amount":"-500000","currency":"USD"}
    }]);
    let cont_rate = 0.09998611368259186;
    let curve = ForwardCurve::flat(
        "RFR",
        date("2025-01-06"),
        cont_rate,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("constant overnight rate");
    let schedule = serde_json::from_value::<cf::CashflowScheduleBuildSpec>(v)
        .expect("spec")
        .build(
            Some(
                &MarketContext::new()
                    .insert(curve)
                    .expect("insert market curve"),
            ),
            Some(date("2025-01-06")),
        )
        .expect("coupon");
    // Sterling RFR working-group NCCR convention: weight each increment of
    // the original period's cumulative compounded rate by that day's balance.
    // At 10% per ACT/360 day the second segment earns on USD 500k
    // with one day's prior growth. Smaller same-date cash sorts first.
    let coupons: Vec<_> = schedule.coupons().collect();
    assert_eq!(coupons.len(), 2);
    close(coupons[0].get_amount().amount(), 138.92746913580248);
    close(coupons[1].get_amount().amount(), 277.77777777777777);
}

#[test]
fn amortization_spans_all_step_up_segments() {
    for amort in [
        json!({"linear_to":{"final_notional":{"amount":"0","currency":"USD"}}}),
        json!({"percent_of_original_per_period":{"fraction":"0.25"}}),
    ] {
        let mut v = spec("2025-01-01", "2026-01-01");
        v["notional"]["initial"]["amount"] = json!("1000");
        v["notional"]["amort"] = amort;
        v["coupon_program"][0]["kind"] = json!("step_up");
        let coupon = v["coupon_program"][0]["spec"]
            .as_object_mut()
            .expect("coupon");
        coupon.remove("rate");
        coupon.insert("initial_rate".into(), json!("0.1"));
        coupon.insert("step_schedule".into(), json!([["2025-07-01", "0.2"]]));
        let s = build(v);
        let repayments: Vec<_> = s
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Amortization)
            .collect();
        assert_eq!(repayments.len(), 4);
        for f in repayments {
            close(f.get_amount().amount(), 250.0);
        }
        assert!(s.coupons().all(|f| f.get_amount().amount() > 0.0));
    }
}
#[test]
fn discounted_draw_roundtrips_principal_independently_of_cash() {
    let mut v = spec("2025-01-01", "2026-01-01");
    v["notional"]["initial"]["amount"] = json!("1000");
    v["coupon_program"] = json!([]);
    v["principal_events"] = json!([{"date":"2025-07-01", "payment_date": "2025-07-01","delta":{"amount":"100","currency":"USD"},"settlement_cash":{"amount":"-98","currency":"USD"},"kind":"notional"}]);
    let s = build(v);
    let s: CashFlowSchedule =
        serde_json::from_str(&serde_json::to_string(&s).expect("encode")).expect("decode");
    let path = s.outstanding_by_date().expect("balances");
    close(path[1].1.amount(), 1100.0);
    close(path.last().expect("maturity").1.amount(), 0.0);
    s.validate().expect("valid balance conservation");
}
#[test]
fn initialization_rejects_over_repayment() {
    for day in ["2024-12-31", "2025-01-01", "2025-01-02"] {
        let mut v = spec("2025-01-01", "2026-01-01");
        v["notional"]["initial"]["amount"] = json!("100");
        v["principal_events"] = json!([{"date":day,"payment_date":day,"delta":{"amount":"-150","currency":"USD"},"kind":"amortization"}]);
        let spec: cf::CashflowScheduleBuildSpec = serde_json::from_value(v).expect("spec");
        assert!(spec.build(None, None).is_err(), "over-repayment on {day}");
    }
}
#[test]
fn short_back_icma_uses_forward_quasi_coupon() {
    let mut v = spec("2025-01-31", "2025-04-15");
    v["coupon_program"][0]["spec"]["day_count"] = json!("act_act_isma");
    let s = build(v);
    let coupon = s.coupons().next().expect("stub");
    close(coupon.get_accrual_factor(), 0.20786516853932585);
    close(coupon.get_amount().amount(), 20786.516853932586);
}
#[test]
fn accrued_and_ex_coupon_follow_payment_date() {
    let mut v = spec("2025-01-01", "2025-07-01");
    v["coupon_program"][0]["spec"]["frequency"]["count"] = json!(6);
    v["coupon_program"][0]["spec"]["payment_lag_days"] = json!(2);
    let raw = serde_json::to_string(&build(v)).expect("serialize");
    close(
        accrued_json(&raw, "2025-07-02", None).expect("AI"),
        50277.77777777778,
    );
    close(accrued_json(&raw, "2025-07-03", None).expect("AI"), 0.0);
    let ex = json!({"ex_coupon":{"days_before_coupon":7,"calendar_id":null}}).to_string();
    close(
        accrued_json(&raw, "2025-06-25", Some(&ex)).expect("cum"),
        48611.11111111111,
    );
    assert!(accrued_json(&raw, "2025-06-26", Some(&ex)).expect("ex-date") < 0.0);
    assert!(accrued_json(&raw, "2025-06-27", Some(&ex)).expect("ex") < 0.0);
}
#[test]
fn accrued_after_payments_drops_the_coupon_booked_ahead_of_its_payment_date() {
    // 1,000 at 5% semiannual ACT/365F from Thursday 2027-07-01 to 2028-07-01.
    // The first period ends on Saturday 2028-01-01 and its coupon is paid on
    // Monday 2028-01-03 (Following, weekends only).
    let mut v = spec("2027-07-01", "2028-07-01");
    v["notional"]["initial"]["amount"] = json!("1000");
    let coupon = &mut v["coupon_program"][0]["spec"];
    coupon["rate"] = json!("0.05");
    coupon["frequency"]["count"] = json!(6);
    coupon["day_count"] = json!("act_365f");
    coupon["business_day_convention"] = json!("following");
    let schedule = build(v);
    let first = schedule.coupons().next().expect("first coupon");
    let accrual = first.get_accrual().as_ref().expect("accrual metadata");
    assert_eq!(accrual.get_start(), date("2027-07-01"));
    assert_eq!(accrual.get_end(), date("2028-01-01"));
    assert_eq!(first.get_date(), date("2028-01-03"));

    let index = cf::accrual::AccrualIndex::build(&schedule, &cf::accrual::AccrualConfig::default())
        .expect("accrual index");
    let as_of = date("2028-01-02");
    // Hand arithmetic, 1e-12 USD for f64 roundoff on a 25 USD amount.
    // Unpaid first coupon: 2027-07-01 to 2028-01-01 is 184 days.
    // Second period: 2028-01-01 to 2028-01-02 is 1 day.
    // 1000 x 0.05 x (184 + 1) / 365 = 25.34246575342466.
    let unpaid = index.accrued_at(as_of).expect("accrued").amount();
    assert!(
        (unpaid - 25.342_465_753_424_66).abs() < 1e-12,
        "unpaid={unpaid}"
    );
    // The first coupon is booked through its 2028-01-03 payment date, which
    // leaves the one day of the second period:
    // 1000 x 0.05 x 1 / 365 = 0.136986301369863.
    let booked = index
        .accrued_after_payments(as_of, date("2028-01-03"))
        .expect("accrued after booked coupon")
        .amount();
    assert!(
        (booked - 0.136_986_301_369_863).abs() < 1e-12,
        "booked={booked}"
    );
}
#[test]
fn bus252_accrual_retains_calendar() {
    let mut v = spec("2025-01-01", "2025-04-01");
    v["coupon_program"][0]["spec"]["day_count"] = json!("bus_252");
    let raw = serde_json::to_string(&build(v)).expect("serialize");
    // January 2025 has 23 weekdays under the explicitly weekends-only calendar.
    close(
        accrued_json(&raw, "2025-02-01", None).expect("calendar retained"),
        9126.984126984127,
    );
}
#[test]
fn pik_funded_repayment_validates() {
    let mut v = spec("2025-01-01", "2026-01-01");
    v["notional"]["initial"]["amount"] = json!("100");
    v["coupon_program"][0]["spec"]["coupon_type"] = json!("pik");
    v["principal_events"] = json!([{"date":"2025-04-01", "payment_date": "2025-04-01","delta":{"amount":"-102.5","currency":"USD"},"kind":"amortization"}]);
    let s = build(v);
    s.validate().expect("PIK is repayable principal");
    close(
        s.outstanding_by_date()
            .expect("balances")
            .last()
            .expect("last")
            .1
            .amount(),
        0.0,
    );
}
#[test]
fn issue_amortization_updates_fee_history() {
    for basis in ["point_in_time", "time_weighted_average"] {
        let mut v = spec("2025-01-01", "2025-04-01");
        v["notional"]["initial"]["amount"] = json!("1000");
        v["notional"]["amort"] = json!({"custom_principal":{"items":[["2025-01-01",{"amount":"200","currency":"USD"}]]}});
        v["fees"] = json!([{"periodic_bp":{"base":"drawn","bp":"100","frequency":{"count":3,"unit":"months"},"day_count":"act_360","business_day_convention":"unadjusted","calendar_id":"weekends_only","stub":"short_back","accrual_basis":basis}}]);
        let s = build(v);
        close(
            s.get_flows()
                .iter()
                .find(|f| f.get_kind() == CFKind::Fee)
                .expect("fee")
                .get_amount()
                .amount(),
            2.0,
        );
    }
}
#[test]
fn overnight_replay_is_independent_of_weekend_checkpoints() {
    let cal = finstack_quant_core::dates::calendar_by_id_strict("weekends_only").expect("calendar");
    let on = OvernightObservationSchedule::compile(
        date("2025-01-03"),
        date("2025-01-07"),
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        cal,
    )
    .expect("schedule");
    let direct = on
        .accumulator(360.0, OvernightRateConstraints::default())
        .and_then(|mut acc| on.advance(&mut acc, date("2025-01-07"), |_| Ok(0.05)))
        .expect("direct");
    let mut a = on
        .accumulator(360.0, OvernightRateConstraints::default())
        .expect("accumulator");
    for checkpoint in ["2025-01-04", "2025-01-05", "2025-01-06"] {
        on.advance(&mut a, date(checkpoint), |_| Ok(0.05))
            .expect("checkpoint");
    }
    let replay = on
        .advance(&mut a, date("2025-01-07"), |_| Ok(0.05))
        .expect("final");
    // A Friday three-day deposit followed by Monday at 5% ACT/360.
    assert!((direct.projected_rate - 0.050005208333333336).abs() < 1e-13);
    assert!((direct.projected_rate - replay.projected_rate).abs() < 1e-13);
}

#[test]
fn lockout_requires_a_preceding_fixing() {
    let cal = finstack_quant_core::dates::calendar_by_id_strict("weekends_only").expect("calendar");
    for lockout_days in [5, 6, u32::MAX] {
        assert!(
            OvernightObservationSchedule::compile(
                date("2025-01-06"),
                date("2025-01-13"),
                FloatingLegCompounding::CompoundedWithRateCutoff {
                    cutoff_days: lockout_days
                },
                cal
            )
            .is_err()
        );
    }
    let schedule = OvernightObservationSchedule::compile(
        date("2025-01-06"),
        date("2025-01-13"),
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
        cal,
    )
    .expect("one-day lockout");
    assert_eq!(
        schedule
            .observations()
            .iter()
            .map(|o| o.observation_date.day())
            .collect::<Vec<_>>(),
        vec![6, 7, 8, 9, 9]
    );
}

#[test]
fn terminal_window_payment_lag_redeems_final_pik() {
    let mut v = spec("2025-01-01", "2025-07-01");
    let mut first = v["coupon_program"][0].clone();
    first["kind"] = json!("fixed_window");
    first["start"] = json!("2025-01-01");
    first["end"] = json!("2025-04-01");
    let mut last = first.clone();
    last["start"] = json!("2025-04-01");
    last["end"] = json!("2025-07-01");
    last["spec"]["coupon_type"] = json!("pik");
    last["spec"]["payment_lag_days"] = json!(2);
    v["coupon_program"] = json!([first, last]);
    for floating in [false, true] {
        let mut v = v.clone();
        if floating {
            let leg = &mut v["coupon_program"][1];
            leg["kind"] = json!("floating_window");
            let coupon = leg["spec"].as_object_mut().expect("coupon");
            coupon.remove("rate");
            coupon.insert(
                "rate_spec".into(),
                json!({
                    "index_id":"TEST-3M", "forward_curve_id":"TEST-3M", "spread_bp":"0", "gearing":"1",
                    "reset_frequency":{"count":3,"unit":"months"},
                    "reset_lag_days":0, "index_day_count":"act_360"
                }),
            );
        }
        let s = if floating {
            use finstack_quant_core::market_data::scalars::{
                ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
            };
            let series = ScalarTimeSeries::new(
                "FIXING:TEST-3M",
                vec![(date("2025-04-01"), 0.1)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap();
            let market = finstack_quant_core::market_data::context::MarketContext::new()
                .insert_series(series);
            serde_json::from_value::<cf::CashflowScheduleBuildSpec>(v)
                .unwrap()
                .build(Some(&market), Some(date("2025-04-02")))
                .unwrap()
        } else {
            build(v)
        };
        let redemption = s
            .get_flows()
            .iter()
            .find(|f| f.get_kind() == CFKind::Notional && f.get_amount().amount() > 0.0)
            .expect("redemption");
        assert_eq!(redemption.get_date(), date("2025-07-03"));
        close(redemption.get_amount().amount(), 1025277.7777777778);
        close(
            s.outstanding_by_date()
                .expect("balances")
                .last()
                .expect("final")
                .1
                .amount(),
            0.0,
        );
    }
}

#[test]
fn february_rate_and_payment_boundaries_are_not_termination() {
    for (payment_window, kind, cash, delta) in [
        (false, CFKind::Fixed, 50_000.0, None),
        (true, CFKind::Pik, 0.0, Some(50_000.0)),
    ] {
        let mut v = spec("2024-08-31", "2025-08-31");
        v["coupon_program"][0]["spec"]["frequency"]["count"] = json!(6);
        v["coupon_program"][0]["spec"]["day_count"] = json!("30e_360_isda");
        v["coupon_program"][0]["spec"]["end_of_month"] = json!(true);
        if payment_window {
            v["payment_program"] =
                json!([{"kind":"window", "start":"2024-08-31", "end":"2025-02-28", "split":"pik"}]);
        } else {
            v["coupon_program"][0]["kind"] = json!("step_up");
            let coupon = v["coupon_program"][0]["spec"]
                .as_object_mut()
                .expect("coupon");
            coupon.remove("rate");
            coupon.insert("initial_rate".into(), json!("0.1"));
            coupon.insert("step_schedule".into(), json!([["2025-02-28", "0.2"]]));
        }
        let s = build(v);
        let coupon = s
            .get_flows()
            .iter()
            .find(|f| f.get_date() == date("2025-02-28"))
            .expect("February coupon");
        assert_eq!(coupon.get_kind(), kind);
        close(coupon.get_amount().amount(), cash);
        assert_eq!(
            coupon.get_principal_delta().map(|amount| amount.amount()),
            delta
        );
        assert_eq!(
            coupon
                .get_accrual()
                .as_ref()
                .expect("metadata")
                .get_context()
                .get_end_is_termination_date(),
            Some(false)
        );
    }
}

#[test]
fn floating_coupon_and_periodic_fee_emit_their_icma_long_stub_grid() {
    let mut value = spec("2025-01-15", "2025-10-15");
    let frequency = json!({"count": 6, "unit": "months"});
    value["coupon_program"][0]["kind"] = json!("floating");
    let coupon = &mut value["coupon_program"][0]["spec"];
    coupon.as_object_mut().expect("coupon spec").remove("rate");
    coupon["frequency"] = frequency.clone();
    coupon["day_count"] = json!("act_act_isma");
    coupon["stub"] = json!("long_back");
    coupon["rate_spec"] = json!({
        "index_id":"TERM", "forward_curve_id":"TERM", "spread_bp":"100",
        "reset_frequency":frequency, "reset_lag_days":0
    });
    value["fees"] = json!([{"periodic_bp":{
        "base":"drawn", "bp":"100", "frequency":frequency, "day_count":"act_act_isma",
        "business_day_convention":"unadjusted", "calendar_id":"weekends_only",
        "stub":"long_back", "accrual_basis":"point_in_time"
    }}]);
    let curve = finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
        "TERM",
        date("2025-01-15"),
        0.,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .unwrap();
    let schedule = serde_json::from_value::<cf::CashflowScheduleBuildSpec>(value)
        .unwrap()
        .build(Some(&market), Some(date("2025-01-15")))
        .unwrap();
    for kind in [CFKind::Floating, CFKind::Fee] {
        let flow = schedule
            .get_flows()
            .iter()
            .find(|row| row.get_kind() == kind)
            .expect("cashflow");
        let accrual = flow.get_accrual().as_ref().expect("accrual");
        assert_eq!(
            accrual.get_nominal_dates(),
            &[date("2025-01-15"), date("2025-07-15"), date("2026-01-15")]
        );
        assert_eq!(accrual.year_fraction().expect("long stub fraction"), 0.75);
        assert_eq!(flow.get_accrual_factor(), 0.75);
        close(flow.get_amount().amount(), 7_500.0);
    }
}

#[test]
fn accrued_interest_preserves_icma_long_stub_reference_on_roundtrip() {
    for (stub, issue, maturity, as_of, expected) in [
        (
            "long_back",
            "2025-01-15",
            "2025-10-15",
            "2025-07-15",
            50_000.0,
        ),
        (
            "long_front",
            "2025-01-15",
            "2025-10-15",
            "2025-04-15",
            24725.274725274724,
        ),
    ] {
        let mut v = spec(issue, maturity);
        v["coupon_program"][0]["spec"]["frequency"]["count"] = json!(6);
        v["coupon_program"][0]["spec"]["day_count"] = json!("act_act_isma");
        v["coupon_program"][0]["spec"]["stub"] = json!(stub);
        let raw = serde_json::to_string(&build(v)).expect("serialize");
        close(accrued_json(&raw, as_of, None).expect("accrued"), expected);
    }
}

#[test]
fn accrued_interest_preserves_february_termination_on_roundtrip() {
    let mut v = spec("2024-08-31", "2025-02-28");
    v["coupon_program"][0]["spec"]["frequency"]["count"] = json!(6);
    v["coupon_program"][0]["spec"]["day_count"] = json!("30e_360_isda");
    v["coupon_program"][0]["spec"]["payment_lag_days"] = json!(2);
    let raw = serde_json::to_string(&build(v)).expect("serialize");
    close(
        accrued_json(&raw, "2025-01-31", None).expect("accrued"),
        41666.666666666664,
    );
    close(
        accrued_json(&raw, "2025-02-28", None).expect("unpaid coupon"),
        49444.444444444445,
    );
    close(
        accrued_json(&raw, "2025-03-04", None).expect("paid coupon"),
        0.0,
    );
}

#[test]
fn abs_to_smm_follows_the_absolute_prepayment_ramp() {
    close(cf::builder::abs_to_smm(0.015, 1).expect("month 1"), 0.015);
    close(
        cf::builder::abs_to_smm(0.015, 11).expect("month 11"),
        0.01764705882352941,
    );
}

mod slice1_regressions {
    use super::semiannual_30360;
    use finstack_quant_cashflows::builder::{
        CashFlowSchedule, CouponType, FeeSpec, FixedCouponSpec, PrincipalEventSpec, ScheduleParams,
    };
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    use finstack_quant_core::money::Money;
    use rust_decimal::Decimal;
    use rust_decimal_macros::dec;
    use time::Month;

    fn schedule_params(day_count: DayCount, frequency: Tenor) -> ScheduleParams {
        let mut params = semiannual_30360();
        params.frequency = frequency;
        params.day_count = day_count;
        params.business_day_convention = BusinessDayConvention::Unadjusted;
        params.calendar_id = "weekends_only".into();
        params.stub = StubKind::None;
        params
    }

    #[test]
    fn mid_period_balance_split_preserves_contractual_accrual_sum_across_day_counts() {
        let cases = [
            (
                DayCount::OneOne,
                Date::from_calendar_date(2025, Month::January, 1).unwrap(),
                Date::from_calendar_date(2025, Month::February, 15).unwrap(),
                Date::from_calendar_date(2025, Month::July, 1).unwrap(),
                Tenor::semi_annual(),
                StubKind::None,
                1.0,
                [0.24861878453038674, 0.7513812154696132],
            ),
            (
                DayCount::Thirty360,
                Date::from_calendar_date(2025, Month::January, 31).unwrap(),
                Date::from_calendar_date(2025, Month::February, 15).unwrap(),
                Date::from_calendar_date(2025, Month::February, 28).unwrap(),
                Tenor::monthly(),
                StubKind::ShortFront,
                0.07777777777777778,
                [0.041666666666666664, 0.03611111111111111],
            ),
            (
                DayCount::ThirtyE360Isda,
                Date::from_calendar_date(2025, Month::January, 31).unwrap(),
                Date::from_calendar_date(2025, Month::February, 15).unwrap(),
                Date::from_calendar_date(2025, Month::February, 28).unwrap(),
                Tenor::monthly(),
                StubKind::ShortFront,
                0.07777777777777778,
                [0.041666666666666664, 0.03611111111111111],
            ),
            (
                DayCount::Act365L,
                Date::from_calendar_date(2024, Month::January, 15).unwrap(),
                Date::from_calendar_date(2024, Month::February, 10).unwrap(),
                Date::from_calendar_date(2024, Month::April, 15).unwrap(),
                Tenor::quarterly(),
                StubKind::None,
                0.24863387978142076,
                [0.07103825136612021, 0.17759562841530055],
            ),
            (
                DayCount::ActActIsma,
                Date::from_calendar_date(2025, Month::January, 15).unwrap(),
                Date::from_calendar_date(2025, Month::March, 1).unwrap(),
                Date::from_calendar_date(2025, Month::July, 15).unwrap(),
                Tenor::semi_annual(),
                StubKind::None,
                0.5,
                [0.12430939226519337, 0.3756906077348066],
            ),
            (
                DayCount::Bus252,
                Date::from_calendar_date(2025, Month::January, 2).unwrap(),
                Date::from_calendar_date(2025, Month::February, 12).unwrap(),
                Date::from_calendar_date(2025, Month::April, 2).unwrap(),
                Tenor::quarterly(),
                StubKind::None,
                0.25396825396825395,
                [0.11507936507936507, 0.1388888888888889],
            ),
        ];

        for (
            day_count,
            issue,
            mid_draw,
            maturity,
            frequency,
            stub,
            expected_full_yf,
            expected_segments,
        ) in cases
        {
            let mut params = schedule_params(day_count, frequency);
            params.stub = stub;
            let bullet = CashFlowSchedule::builder()
                .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
                .fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: dec!(0.06),
                    schedule: params.clone(),
                })
                .build(None, None)
                .unwrap();
            let coupons: Vec<_> = bullet.coupons().collect();
            assert_eq!(coupons.len(), 1);
            let full_yf = coupons[0].get_accrual_factor();
            assert!(
                (full_yf - expected_full_yf).abs() < 1e-12,
                "{day_count:?} bullet yf {full_yf} vs {expected_full_yf}"
            );

            let split = CashFlowSchedule::builder()
                .principal(Money::from((500_000_i64, Currency::USD)), issue, maturity)
                .add_principal_event(PrincipalEventSpec::new(
                    mid_draw,
                    mid_draw,
                    Money::from((500_000_i64, Currency::USD)),
                    CFKind::Notional,
                ))
                .fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: dec!(0.06),
                    schedule: params,
                })
                .build(None, None)
                .unwrap();

            let segments: Vec<_> = split.coupons().collect();
            assert_eq!(segments.len(), expected_segments.len());
            for (row, expected) in segments.iter().zip(expected_segments) {
                assert!(
                    (row.get_accrual_factor() - expected).abs() < 1e-12,
                    "{day_count:?} {row:?}"
                );
            }
        }
    }

    #[test]
    fn split_coupon_conserves_exact_decimal_total_and_rejects_inexact_weights() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2025, Month::July, 15).unwrap();
        let schedule_base = schedule_params(DayCount::Act360, Tenor::semi_annual());

        let near_one = CouponType::Split {
            cash_fraction: dec!(0.5),
            pik_fraction: dec!(0.4999999995),
        };
        assert!(
            CashFlowSchedule::builder()
                .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
                .fixed_cf(FixedCouponSpec {
                    coupon_type: near_one,
                    rate: dec!(0.05),
                    schedule: schedule_base.clone(),
                })
                .build(None, None)
                .is_err()
        );

        let notional = Money::from_decimal(dec!(123456.789), Currency::USD);
        let rate = dec!(0.07375);

        let all_cash = CashFlowSchedule::builder()
            .principal(notional, issue, maturity)
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate,
                schedule: schedule_base.clone(),
            })
            .build(None, None)
            .unwrap();
        let split_sched = CashFlowSchedule::builder()
            .principal(notional, issue, maturity)
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Split {
                    cash_fraction: dec!(0.333),
                    pik_fraction: dec!(0.667),
                },
                rate,
                schedule: schedule_base,
            })
            .build(None, None)
            .unwrap();

        let total_cash_only = all_cash
            .get_flows()
            .iter()
            .find(|f| f.get_kind() == CFKind::Fixed)
            .unwrap()
            .get_amount()
            .amount_decimal();
        let cash_part = split_sched
            .get_flows()
            .iter()
            .find(|f| f.get_kind() == CFKind::Fixed)
            .unwrap()
            .get_amount()
            .amount_decimal();
        let pik_part = split_sched
            .get_flows()
            .iter()
            .find(|f| f.get_kind() == CFKind::Pik)
            .unwrap()
            .get_principal_delta()
            .unwrap()
            .amount_decimal();
        // The 181-day ACT/360 fraction has shortest decimal spelling
        // 0.5027777777777778. Offline Decimal allocation at 33.3% cash,
        // capitalized interest rounded half-even to 12 places, cash the rest.
        assert_eq!(total_cash_only, dec!(4577.76058934375020233195975));
        assert_eq!(cash_part, dec!(1524.39427625146920233195975));
        assert_eq!(pik_part, dec!(3053.366313092281));
        assert_ne!(cash_part, Decimal::ZERO);
        assert_ne!(pik_part, Decimal::ZERO);
    }

    #[test]
    fn payment_split_program_inherits_base_pik_duplicate_windows_error_and_fees_preserve_post_maturity_and_zero()
     {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let step1 = Date::from_calendar_date(2025, Month::July, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        let exit_fee_date = Date::from_calendar_date(2026, Month::January, 30).unwrap();

        let sched = CashFlowSchedule::builder()
            .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Pik,
                rate: dec!(0.08),
                schedule: semiannual_30360(),
            })
            .payment_split_program(&[(step1, CouponType::Cash)])
            .fee(FeeSpec::Fixed {
                date: step1,
                amount: Money::zero(Currency::USD),
            })
            .fee(FeeSpec::Fixed {
                date: exit_fee_date,
                amount: Money::from((2_500_i64, Currency::USD)),
            })
            .build(None, None)
            .unwrap();

        assert!(
            sched
                .get_flows()
                .iter()
                .any(|f| f.get_date() == step1 && f.get_kind() == CFKind::Fixed),
            "first period should use program Cash split"
        );
        assert!(
            sched
                .get_flows()
                .iter()
                .any(|f| f.get_date() == maturity && f.get_kind() == CFKind::Pik),
            "trailing uncovered period should inherit base CouponType::Pik"
        );
        assert!(
            sched.get_flows().iter().any(|f| {
                f.get_date() == step1
                    && f.get_kind() == CFKind::Fee
                    && f.get_amount().amount() == 0.0
            }),
            "zero-amount fixed fee should be preserved"
        );
        assert!(
            sched.get_flows().iter().any(|f| {
                f.get_date() == exit_fee_date
                    && f.get_kind() == CFKind::Fee
                    && f.get_amount().amount() == 2_500.0
            }),
            "post-maturity fixed fee should be permitted"
        );

        let dup = CashFlowSchedule::builder()
            .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: dec!(0.08),
                schedule: semiannual_30360(),
            })
            .add_payment_window(issue, step1, CouponType::Cash)
            .add_payment_window(issue, step1, CouponType::Pik)
            .build(None, None);
        assert!(
            dup.is_err(),
            "duplicate identical payment windows must fail"
        );
    }
}

mod slice2_regressions {
    use super::semiannual_30360;
    use finstack_quant_cashflows::builder::{
        AmortizationSpec, CashFlowSchedule, CouponType, FixedCouponSpec, Notional,
        PrincipalEventSpec,
    };
    use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    use finstack_quant_core::money::Money;
    use rust_decimal_macros::dec;
    use time::Month;

    #[test]
    fn daily_unadjusted_coupons_across_weekend_preserve_all_periods() {
        let friday = Date::from_calendar_date(2025, Month::January, 3).unwrap();
        let monday = Date::from_calendar_date(2025, Month::January, 6).unwrap();
        let mut sched_params = semiannual_30360();
        sched_params.frequency = Tenor::daily();
        sched_params.day_count = DayCount::Act360;
        sched_params.business_day_convention = BusinessDayConvention::Following;
        sched_params.calendar_id = "weekends_only".into();
        sched_params.stub = StubKind::None;

        let sched = CashFlowSchedule::builder()
            .principal(Money::from((1_000_000_i64, Currency::USD)), friday, monday)
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: dec!(0.036),
                schedule: sched_params,
            })
            .build(None, None)
            .unwrap();

        let coupon_rows: Vec<_> = sched
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Fixed)
            .collect();
        assert_eq!(coupon_rows.len(), 3);
        assert!(coupon_rows.iter().all(|f| f.get_date() == monday));
    }

    #[test]
    fn linear_to_protects_final_notional_floor_and_rejects_excess_or_breach() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let q1 = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let prepay = Date::from_calendar_date(2025, Month::June, 1).unwrap();
        let q2 = Date::from_calendar_date(2025, Month::July, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

        let mut sched_params = semiannual_30360();
        sched_params.frequency = Tenor::quarterly();

        let invalid = CashFlowSchedule::builder()
            .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
            .amortization(AmortizationSpec::LinearTo {
                final_notional: Money::from((1_200_000_i64, Currency::USD)),
            })
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: dec!(0.05),
                schedule: sched_params.clone(),
            })
            .build(None, None);
        assert!(invalid.is_err());

        // Mid-life prepayment leaves 450k before Q2 vs target 400k: Q2 amort is capped at 50k.
        let floored = CashFlowSchedule::builder()
            .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
            .amortization(AmortizationSpec::LinearTo {
                final_notional: Money::from((400_000_i64, Currency::USD)),
            })
            .add_principal_event(PrincipalEventSpec::new(
                prepay,
                prepay,
                Money::from((-400_000_i64, Currency::USD)),
                CFKind::Amortization,
            ))
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: dec!(0.05),
                schedule: sched_params.clone(),
            })
            .build(None, None)
            .unwrap();

        let mut repayments = floored
            .get_flows()
            .iter()
            .filter(|f| f.get_date() == q2 && f.get_kind() == CFKind::Amortization);
        assert_eq!(
            repayments
                .next()
                .expect("trimmed payment")
                .get_amount()
                .amount(),
            50_000.0
        );
        assert!(repayments.next().is_none());
        assert!(floored.get_flows().iter().any(|f| f.get_date() == maturity
            && f.get_kind() == CFKind::Notional
            && (f.get_amount().amount() - 400_000.0).abs() < 1e-9));

        let breached = CashFlowSchedule::builder()
            .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
            .amortization(AmortizationSpec::LinearTo {
                final_notional: Money::from((400_000_i64, Currency::USD)),
            })
            .add_principal_event(PrincipalEventSpec::new(
                q1,
                q1,
                Money::from((-700_000_i64, Currency::USD)),
                CFKind::Amortization,
            ))
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: dec!(0.05),
                schedule: sched_params,
            })
            .build(None, None);
        assert!(breached.is_err());
    }

    #[test]
    fn linear_between_recalibrates_after_prepayment_and_pik() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let q1 = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let mid_prepay = Date::from_calendar_date(2025, Month::June, 1).unwrap();
        let q2 = Date::from_calendar_date(2025, Month::July, 15).unwrap();
        let q3 = Date::from_calendar_date(2025, Month::October, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

        let mut sched_params = semiannual_30360();
        sched_params.frequency = Tenor::quarterly();

        let sched = CashFlowSchedule::builder()
            .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
            .amortization(AmortizationSpec::LinearBetween {
                start: issue,
                end: maturity,
            })
            .add_principal_event(PrincipalEventSpec::new(
                mid_prepay,
                mid_prepay,
                Money::from((-300_000_i64, Currency::USD)),
                CFKind::Amortization,
            ))
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: dec!(0.04),
                schedule: sched_params,
            })
            .build(None, None)
            .unwrap();

        let rows: Vec<_> = sched
            .get_flows()
            .iter()
            .filter(|row| row.get_kind() == CFKind::Amortization)
            .map(|row| (row.get_date(), row.get_amount().amount()))
            .collect();
        assert_eq!(
            rows,
            [
                (q1, 250_000.0),
                (mid_prepay, 300_000.0),
                (q2, 150_000.0),
                (q3, 150_000.0),
                (maturity, 150_000.0)
            ]
        );
    }

    #[test]
    fn same_day_repay_and_draw_rollover_nets_atomically_regardless_of_order() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let roll_date = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let maturity = Date::from_calendar_date(2025, Month::July, 15).unwrap();

        let sched = CashFlowSchedule::builder()
            .principal(Money::from((100_000_i64, Currency::USD)), issue, maturity)
            // Repay 150k first on roll_date, draw 200k second on same roll_date -> net +50k.
            .add_principal_event(PrincipalEventSpec::new(
                roll_date,
                roll_date,
                Money::from((-150_000_i64, Currency::USD)),
                CFKind::Amortization,
            ))
            .add_principal_event(PrincipalEventSpec::new(
                roll_date,
                roll_date,
                Money::from((200_000_i64, Currency::USD)),
                CFKind::Notional,
            ))
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: dec!(0.05),
                schedule: semiannual_30360(),
            })
            .build(None, None)
            .unwrap();

        let balances = sched.outstanding_by_date().unwrap();
        let after_roll = balances
            .iter()
            .find(|(d, _)| *d == roll_date)
            .unwrap()
            .1
            .amount();
        assert!((after_roll - 150_000.0).abs() < 1e-9);
    }

    #[test]
    fn construction_rejects_negative_end_of_day_principal() {
        let overpay_date = Date::from_calendar_date(2025, Month::April, 15).unwrap();

        let flow = CashFlowParams::new(
            overpay_date,
            None,
            Money::from((150_000_i64, Currency::USD)),
            CFKind::Amortization,
            0.0,
            None,
        )
        .with_principal(Money::from((-150_000_i64, Currency::USD)), overpay_date)
        .build()
        .unwrap();

        let error = CashFlowSchedule::from_flows(
            vec![flow],
            Notional::par(100_000.0, Currency::USD).unwrap(),
            DayCount::Act360,
            Default::default(),
        )
        .expect_err("reject overpayment before the schedule can be used");
        assert!(
            error
                .to_string()
                .contains("principal repayments exceed outstanding")
        );
    }
}

mod slice3_regressions {
    use super::{cf, quarterly_act360};
    use cf::builder::{
        CashFlowMeta, CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingLegCompounding,
        FloatingRateSpec, Notional, RateSpec,
    };
    use cf::fixings::{ProjectedFixing, materialize_fixings};
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::CurveId;
    use rust_decimal_macros::dec;
    use serde_json::json;
    use time::Month;

    fn d(y: i32, m: Month, day: u8) -> Date {
        Date::from_calendar_date(y, m, day).expect("valid test date")
    }

    fn base_term_spec(
        index_tenor: Option<Tenor>,
        compounding: Option<FloatingLegCompounding>,
    ) -> FloatingRateSpec {
        FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            spread_bp: dec!(100),
            gearing: dec!(1),
            gearing_includes_spread: true,
            index_floor_bp: None,
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: Default::default(),
            reset_frequency: Tenor::quarterly(),
            index_tenor,
            reset_lag_days: 2,
            fixing_calendar_id: Some("weekends_only".into()),
            compounding,
            overnight_basis: None,
            index_day_count: None,
        }
    }

    #[test]
    fn non_overnight_index_tenor_mismatch_fails_instead_of_warning() {
        let issue = d(2025, Month::January, 15);
        let maturity = d(2025, Month::July, 15);
        let fwd = ForwardCurve::builder("USD-SOFR-3M")
            .base_date(d(2025, Month::January, 10))
            .day_count(DayCount::Act360)
            .index_tenor(Tenor::quarterly())
            .knots([(0.0, 1.0), (2.0, 0.9231163463866358)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let market = MarketContext::new()
            .insert(fwd)
            .expect("insert market curve");

        let mut mismatch = base_term_spec(
            Some(Tenor::semi_annual()),
            Some(FloatingLegCompounding::Simple),
        );
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
            .floating_cf(FloatingCouponSpec {
                rate_spec: mismatch.clone(),
                coupon_type: CouponType::Cash,
                schedule: quarterly_act360(),
            });
        let err = b
            .build(Some(&market), Some(d(2025, Month::January, 10)))
            .expect_err("inconsistent contracted index tenor must fail");
        assert!(err.to_string().contains("USD-SOFR-3M"));
        assert!(err.to_string().contains("tenor"), "{err}");

        mismatch.index_tenor = Some(Tenor::quarterly());
        let mut ok_builder = CashFlowSchedule::builder();
        let _ = ok_builder
            .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
            .floating_cf(FloatingCouponSpec {
                rate_spec: mismatch,
                coupon_type: CouponType::Cash,
                schedule: quarterly_act360(),
            });
        assert!(
            ok_builder
                .build(Some(&market), Some(d(2025, Month::January, 10)))
                .is_ok()
        );
    }

    #[test]
    fn floating_projection_propagates_curve_and_fixing_errors() {
        // Case 1: Curve is present and covers observations from `base_date`,
        // but fails projection mid-window under `ExtrapolationPolicy::Error`.
        // Fallback must NOT mask that curve-projection failure.
        let base = d(2025, Month::March, 28);
        let end = d(2025, Month::April, 2);
        let fwd_err = ForwardCurve::builder("USD-SOFR-3M")
            .base_date(base)
            .day_count(DayCount::Act360)
            .knots([(0.0, 1.0), (0.002777777777777778, 0.9998888950614998)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .build()
            .unwrap();
        let market = MarketContext::new()
            .insert(fwd_err)
            .expect("insert market curve");
        let mut schedule_params = quarterly_act360();
        schedule_params.stub = finstack_quant_core::dates::StubKind::ShortBack;
        let on_spec = base_term_spec(
            None,
            Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
        );
        let mut b1 = CashFlowSchedule::builder();
        let _ = b1
            .principal(Money::from((1_000_000_i64, Currency::USD)), base, end)
            .floating_cf(FloatingCouponSpec {
                rate_spec: on_spec,
                coupon_type: CouponType::Cash,
                schedule: schedule_params,
            });
        assert!(
            b1.build(Some(&market), Some(base)).is_err(),
            "the curve must report its projection error"
        );

        // Case 2: Curve omitted (`None`), fixing series supplied with a gap before `as_of`:
        // An incomplete history must name the missing observation.
        let issue = d(2025, Month::January, 15);
        let maturity = d(2025, Month::July, 15);
        let as_of = d(2025, Month::June, 1);
        let gap_fixings = ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![(d(2025, Month::January, 13), 0.04)],
            Some(Currency::USD),
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .unwrap();
        let fixings_only = MarketContext::new().insert_series(gap_fixings);
        let spec_json = json!({
            "notional": {"initial": {"amount": "1000000", "currency": "USD"}, "amort": "none"},
            "issue_date": "2025-01-15",
            "maturity": "2025-07-15",
            "as_of": "2025-06-01",
            "coupon_program": [{
                "kind": "floating",
                "spec": FloatingCouponSpec {
                    rate_spec: base_term_spec(None, None),
                    coupon_type: CouponType::Cash,
                    schedule: quarterly_act360(),
                }
            }]
        });
        let spec: cf::CashflowScheduleBuildSpec = serde_json::from_value(spec_json).unwrap();
        let err = spec
            .build(Some(&fixings_only), Some(as_of))
            .expect_err("incomplete fixing series must fail");
        assert!(err.to_string().contains("2025-04-11"));
        assert!(issue < maturity);
    }

    #[test]
    fn rate_spec_validates_simple_tenor_and_requires_market_data() {
        let base = d(2025, Month::January, 2);
        let start = d(2025, Month::April, 4);
        let end = d(2025, Month::July, 4);
        let fwd = ForwardCurve::builder("USD-SOFR-3M")
            .base_date(base)
            .day_count(DayCount::Act360)
            .index_tenor(Tenor::quarterly())
            .knots([(0.0, 1.0), (1.0, 0.951229424500714)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let market = MarketContext::new()
            .insert(fwd)
            .expect("insert market curve");

        // `Simple` compounding matches `None`.
        let r_none = RateSpec::Floating(base_term_spec(Some(Tenor::quarterly()), None))
            .rate_for_period(start, end, 0.25277777777777777, base, &market)
            .unwrap();
        let r_simple = RateSpec::Floating(base_term_spec(
            Some(Tenor::quarterly()),
            Some(FloatingLegCompounding::Simple),
        ))
        .rate_for_period(start, end, 0.25277777777777777, base, &market)
        .unwrap();
        // Apr 4 to Jul 7 (Jul 4 holiday) is 94 ACT/360 days on a
        // 5% continuous deposit plus the contractual 100 bp.
        assert!((r_none - 0.06032781393312599).abs() < 1e-12);
        assert!((r_none - r_simple).abs() < 1e-12);

        // Mismatched `index_tenor` fails.
        assert!(
            RateSpec::Floating(base_term_spec(
                Some(Tenor::semi_annual()),
                Some(FloatingLegCompounding::Simple),
            ))
            .rate_for_period(start, end, 0.25277777777777777, base, &market)
            .is_err()
        );

        let empty = MarketContext::new();
        assert!(
            RateSpec::Floating(base_term_spec(None, Some(FloatingLegCompounding::Simple)))
                .rate_for_period(start, end, 0.25277777777777777, base, &empty)
                .is_err()
        );
        assert!(
            RateSpec::Floating(base_term_spec(None, None))
                .rate_for_period(start, end, 0.25277777777777777, end, &market)
                .is_err()
        );
    }

    #[test]
    fn materialize_fixings_rejects_tiny_projection_conflicts() {
        let s = |v: f64| {
            CashFlowSchedule::from_flows(
                vec![],
                Notional::par(1.0, Currency::USD).unwrap(),
                DayCount::Act360,
                CashFlowMeta {
                    projected_fixings: vec![ProjectedFixing {
                        series_id: "FIXING:USD-SOFR".into(),
                        date: d(2025, Month::January, 3),
                        value: Some(v),
                    }],
                    ..Default::default()
                },
            )
            .expect("valid schedule fixture")
        };
        let s1 = s(0.03);
        let s2 = s(0.0300000000001);
        let err = materialize_fixings(
            &MarketContext::new(),
            [&s1, &s2]
                .into_iter()
                .flat_map(|s| &s.get_meta().projected_fixings),
            d(2025, Month::January, 2),
            d(2025, Month::January, 7),
        )
        .expect_err("1e-13 disagreement must fail without epsilon tolerance");
        assert!(err.to_string().contains("conflicting pre-roll projections"));
    }

    #[test]
    fn json_schedule_honors_spec_and_override_as_of_cutoff() {
        let curve_base = d(2025, Month::April, 15);
        let fwd = ForwardCurve::flat("USD-SOFR-3M", curve_base, 0.05, DayCount::Act360).unwrap();
        let fixings = ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![(d(2025, Month::April, 11), 0.032)],
            Some(Currency::USD),
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .unwrap();
        let market_json = serde_json::to_string(
            &MarketContext::new()
                .insert(fwd)
                .expect("insert market curve")
                .insert_series(fixings),
        )
        .unwrap();

        let float_spec = |as_of_date: &str, issue_str: &str, mat_str: &str| {
            json!({
                "notional": {"initial": {"amount": "1000000", "currency": "USD"}, "amort": "none"},
                "issue_date": issue_str,
                "maturity": mat_str,
                "as_of": as_of_date,
                "coupon_program": [{
                    "kind": "floating",
                    "spec": {
                        "coupon_type": "cash",
                        "rate_spec": {
                            "index_id": "USD-SOFR-3M", "forward_curve_id": "USD-SOFR-3M",
                            "spread_bp": "0",
                            "reset_frequency": {"count": 3, "unit": "months"},
                            "fixing_calendar_id": "weekends_only"
                        },
                        "frequency": {"count": 3, "unit": "months"},
                        "day_count": "act_360",
                        "business_day_convention": "unadjusted",
                        "calendar_id": "weekends_only",
                        "stub": "none",
                        "end_of_month": false,
                        "payment_lag_days": 0
                    }
                }]
            })
        };

        let market: MarketContext = serde_json::from_str(&market_json).unwrap();
        // Jan-15..Apr-15 reset is 2025-01-13 (< as_of 2025-04-15), missing from fixings -> fails.
        let spec: cf::CashflowScheduleBuildSpec =
            serde_json::from_value(float_spec("2025-04-15", "2025-01-15", "2025-07-15")).unwrap();
        let err = spec
            .build(Some(&market), None)
            .expect_err("spec.as_of requires Jan-13 historical fixing");
        assert!(err.to_string().contains("2025-01-13"));

        // Overriding `as_of` on a schedule whose only past reset IS supplied (Apr-15..Jul-15):
        let apr_spec: cf::CashflowScheduleBuildSpec =
            serde_json::from_value(float_spec("2025-01-01", "2025-04-15", "2025-10-15")).unwrap();
        // Explicit `as_of = 2025-05-01` overrides `spec.as_of = 2025-01-01` and selects the 0.032 fixing!
        let sched = apr_spec
            .build(Some(&market), Some(d(2025, Month::May, 1)))
            .unwrap();
        let first_float = sched
            .get_flows()
            .iter()
            .find(|cf_row| cf_row.get_kind() == CFKind::Floating)
            .unwrap();
        assert!((first_float.get_rate().unwrap() - 0.032).abs() < 1e-12);

        // `as_of` with `market = None` on floating schedule fails; on fixed schedule succeeds.
        assert!(apr_spec.build(None, Some(d(2025, Month::May, 1))).is_err());
        let fixed_spec: cf::CashflowScheduleBuildSpec =
            serde_json::from_value(super::spec("2025-01-15", "2025-07-15")).unwrap();
        assert!(fixed_spec.build(None, Some(d(2025, Month::May, 1))).is_ok());
    }

    #[test]
    fn cashflow_schedule_normalization_rejects_pre_as_of_overpay_but_allows_fx_and_inflation() {
        use cf::{CashflowProvider, CashflowScheduleSource};
        use finstack_quant_core::cashflow::CashFlowParams;
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::{Date, DayCount};
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::money::Money;

        struct StaticSource(CashFlowSchedule);
        impl CashflowScheduleSource for StaticSource {
            fn raw_cashflow_schedule(
                &self,
                _curves: &MarketContext,
                _as_of: Date,
            ) -> finstack_quant_core::Result<CashFlowSchedule> {
                Ok(self.0.clone())
            }
        }

        let d1 = d(2025, Month::February, 1);
        let d2 = d(2025, Month::April, 1);
        let as_of = d(2025, Month::May, 1);
        let d3 = d(2026, Month::January, 15);
        let ctx = MarketContext::default();

        // 1. Pre-as_of intermediate over-repayment in initial currency (even if followed by a draw) rejects.
        let overpay = CashFlowParams::new(
            d1,
            None,
            Money::from((150_i64, Currency::USD)),
            CFKind::Amortization,
            0.0,
            None,
        )
        .with_principal(Money::from((-150_i64, Currency::USD)), d1)
        .build()
        .unwrap();
        let subsequent_draw = CashFlowParams::new(
            d2,
            None,
            Money::from((-100_i64, Currency::USD)),
            CFKind::Notional,
            0.0,
            None,
        )
        .with_principal(Money::from((100_i64, Currency::USD)), d2)
        .build()
        .unwrap();
        let error = CashFlowSchedule::from_flows(
            vec![overpay, subsequent_draw],
            Notional::par(100.0, Currency::USD).unwrap(),
            DayCount::Act360,
            CashFlowMeta::default(),
        )
        .expect_err("a later draw cannot repair a negative prior closing stock");
        assert!(
            error
                .to_string()
                .contains("principal repayments exceed outstanding")
        );

        // 2. Multi-currency FX schedule (EUR initial notional + USD CFKind::Notional principal_delta) succeeds.
        let fx_eur = CashFlowParams::new(
            d3,
            None,
            Money::from((100_i64, Currency::EUR)),
            CFKind::Notional,
            0.0,
            None,
        )
        .with_principal(Money::from((-100_i64, Currency::EUR)), d3)
        .build()
        .unwrap();
        let fx_usd = CashFlowParams::new(
            d3,
            None,
            Money::from((-110_i64, Currency::USD)),
            CFKind::Notional,
            0.0,
            None,
        )
        .with_principal(Money::from((-110_i64, Currency::USD)), d3)
        .build()
        .unwrap();
        let fx_src = StaticSource(
            CashFlowSchedule::from_flows(
                vec![fx_eur, fx_usd],
                Notional::par(100.0, Currency::EUR).unwrap(),
                DayCount::Act360,
                CashFlowMeta {
                    untracked_principal: true,
                    ..CashFlowMeta::default()
                },
            )
            .expect("valid schedule fixture"),
        );
        assert_eq!(
            fx_src
                .cashflow_schedule(&ctx, as_of)
                .unwrap()
                .get_flows()
                .len(),
            2
        );

        // 3. Inflation-indexed redemption exceeding real initial par succeeds on CashflowProvider.
        let tips_redemption = CashFlowParams::new(
            d3,
            None,
            Money::from((125_i64, Currency::USD)),
            CFKind::Notional,
            0.0,
            None,
        )
        .with_principal(Money::from((-100_i64, Currency::USD)), d3)
        .build()
        .unwrap();
        let tips_src = StaticSource(
            CashFlowSchedule::from_flows(
                vec![tips_redemption],
                Notional::par(100.0, Currency::USD).unwrap(),
                DayCount::Act360,
                CashFlowMeta::default(),
            )
            .expect("valid schedule fixture"),
        );
        assert_eq!(
            tips_src.cashflow_schedule(&ctx, as_of).unwrap().get_flows()[0]
                .get_amount()
                .amount(),
            125.0
        );
    }
}

mod slice4_regressions {
    use super::close;

    #[test]
    fn month_zero_rejected_across_credit_rate_specs() {
        use finstack_quant_cashflows::builder::{
            DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec, abs_to_smm, psa_cpr,
        };

        assert!(psa_cpr(1.0, 0).is_err());
        assert!(abs_to_smm(0.015, 0).is_err());
        assert!(
            PrepaymentModelSpec::constant_cpr(0.1)
                .expect("valid model")
                .smm(0)
                .is_err()
        );
        assert!(
            DefaultModelSpec::constant_cdr(0.1)
                .expect("valid model")
                .mdr(0)
                .is_err()
        );
        assert!(
            DefaultModelSpec::constant_cdr(0.1)
                .expect("valid model")
                .mdr_with_survival(0, 1.0)
                .is_err()
        );
        assert!(
            RecoveryModelSpec::with_lag(0.4, 12)
                .expect("valid model")
                .recovery_rate(0)
                .is_err()
        );
    }

    #[test]
    fn psa_high_multiplier_caps_at_unit_cpr() {
        use finstack_quant_cashflows::builder::{PrepaymentModelSpec, psa_cpr};

        assert_eq!(psa_cpr(20.0, 30).unwrap(), 1.0);
        let spec = PrepaymentModelSpec::psa(20.0).expect("valid model");
        spec.validate().unwrap();
        assert_eq!(spec.smm(30).unwrap(), 1.0);
    }

    #[test]
    fn mdr_with_survival_rejects_exhausted_pool_and_handles_zero_default() {
        use finstack_quant_cashflows::builder::DefaultModelSpec;

        let spec = DefaultModelSpec::cumulative_loss(vec![1.0, 2.0], 0.5).expect("valid model");
        // Month 1 has cumulative loss 1% / severity 0.5 = 0.02 defaulted fraction.
        assert!(spec.mdr_with_survival(1, 0.0).is_err());
        assert!(spec.mdr_with_survival(1, 0.01).is_err());
        // Beyond the curve plateau (month 3), incremental default is 0.0 -> Ok(0.0) even at zero survival.
        assert_eq!(spec.mdr_with_survival(3, 0.0).unwrap(), 0.0);
        // Intrinsic survival at month 2: cum_def(1) = 0.02, cum_def(2) = 0.04 => 0.02 / (1.0 - 0.02).
        close(spec.mdr(2).unwrap(), 0.02040816326530612);
    }

    #[test]
    fn recovery_rate_validates_spec_and_evaluates_severity_vector() {
        use finstack_quant_cashflows::builder::RecoveryModelSpec;

        let invalid = RecoveryModelSpec {
            rate: -0.1,
            recovery_lag: 12,
            severity_vector: None,
        };
        assert!(invalid.recovery_rate(1).is_err());

        let vectored = RecoveryModelSpec::with_lag(0.40, 12)
            .expect("valid model")
            .with_severity_vector(vec![0.7, 0.6])
            .expect("valid model");
        close(vectored.recovery_rate(1).unwrap(), 0.3);
        close(vectored.recovery_rate(2).unwrap(), 0.4);
    }
}

mod slice5_regressions {
    use super::close;
    use finstack_quant_cashflows::accrual::{
        AccrualConfig, AccrualIndex, ExCouponRule, accrued_interest_amount,
    };
    use finstack_quant_cashflows::builder::{
        CashFlowMeta, CashFlowSchedule, Notional, merge_cashflow_schedules,
    };
    use finstack_quant_core::Error;
    use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount, DayCountContextState};
    use finstack_quant_core::money::Money;
    use time::Month;

    fn d(y: i32, m: Month, day: u8) -> Date {
        Date::from_calendar_date(y, m, day).expect("valid date")
    }

    #[test]
    fn accrual_config_defaults_to_excluding_pik_flows() {
        let cfg = AccrualConfig::default();
        assert!(serde_json::from_str::<AccrualConfig>(r#"{"include_pik":true}"#).is_err());

        let issue = d(2025, Month::January, 1);
        let maturity = d(2026, Month::January, 1);
        let pik = CashFlowParams::new(
            maturity,
            None,
            Money::from((0_i64, Currency::USD)),
            CFKind::Pik,
            1.0,
            Some(0.06),
        )
        .with_principal(Money::from((60_i64, Currency::USD)), maturity)
        .with_accrual(
            CashFlowAccrual::new(
                issue,
                maturity,
                DayCount::Act365F,
                None,
                DayCountContextState::default(),
            )
            .expect("accrual"),
        )
        .build()
        .expect("pik flow");

        let schedule = CashFlowSchedule::from_flows(
            vec![pik],
            Notional::par(1_000.0, Currency::USD).expect("notional"),
            DayCount::Act365F,
            CashFlowMeta {
                issue_date: Some(issue),
                ..Default::default()
            },
        )
        .expect("valid schedule fixture");
        let mid = d(2025, Month::July, 2);
        let default_ai = accrued_interest_amount(&schedule, mid, &cfg).expect("default AI");
        assert_eq!(default_ai.currency(), Currency::USD);
        assert_eq!(default_ai.amount(), 0.0);
    }

    #[test]
    fn ex_coupon_rule_treats_ex_date_as_inclusive() {
        let payment = d(2025, Month::July, 15);
        let rule = ExCouponRule {
            days_before_coupon: 7,
            calendar_id: None,
        };
        let ex_date = rule.ex_date(payment).expect("ex_date");
        assert_eq!(ex_date, d(2025, Month::July, 8));
        assert!(!rule.is_ex_coupon(payment, d(2025, Month::July, 7)).unwrap());
        assert!(rule.is_ex_coupon(payment, ex_date).unwrap());
        assert!(!rule.is_ex_coupon(payment, payment).unwrap());
    }

    #[test]
    fn accrual_index_derives_coupon_currency_and_rejects_mixed_selected_coupons() {
        let issue = d(2025, Month::January, 1);
        let payment = d(2025, Month::July, 1);
        let eur_coupon = CashFlowParams::new(
            payment,
            None,
            Money::from((180_i64, Currency::EUR)),
            CFKind::Fixed,
            0.5,
            Some(0.04),
        )
        .with_accrual(
            CashFlowAccrual::new(
                issue,
                payment,
                DayCount::Thirty360,
                None,
                DayCountContextState::default(),
            )
            .expect("accrual"),
        )
        .build()
        .expect("eur flow");

        let eur_sched = CashFlowSchedule::from_flows(
            vec![eur_coupon],
            Notional::par(10_000.0, Currency::EUR).expect("eur notional"),
            DayCount::Thirty360,
            CashFlowMeta {
                issue_date: Some(issue),
                ..Default::default()
            },
        )
        .expect("valid schedule fixture");
        // Merged schedule with USD notional header but single-currency EUR coupons.
        let merged = merge_cashflow_schedules(
            [eur_sched],
            Notional::par(10_000.0, Currency::USD).expect("usd notional header"),
            DayCount::Thirty360,
        )
        .expect("valid schedule fixture");
        let cfg = AccrualConfig::default();
        let idx = AccrualIndex::build(&merged, &cfg).expect("EUR coupon schedule builds");
        assert_eq!(idx.get_currency(), Currency::EUR);
        let mid_ai = idx.accrued_at(d(2025, Month::April, 1)).expect("EUR AI");
        assert_eq!(mid_ai.currency(), Currency::EUR);
        close(mid_ai.amount(), 90.0);

        // Adding a mixed-currency selected coupon fails closed with CurrencyMismatch.
        let usd_coupon = CashFlowParams::new(
            payment,
            None,
            Money::from((50_i64, Currency::USD)),
            CFKind::Fixed,
            0.5,
            Some(0.02),
        )
        .build()
        .expect("usd flow");
        let mixed = CashFlowSchedule::from_flows(
            vec![merged.get_flows()[0].clone(), usd_coupon],
            Notional::par(10_000.0, Currency::EUR).expect("notional"),
            DayCount::Thirty360,
            CashFlowMeta {
                issue_date: Some(issue),
                ..Default::default()
            },
        )
        .expect("valid schedule fixture");
        assert!(matches!(
            AccrualIndex::build(&mixed, &cfg),
            Err(Error::CurrencyMismatch { .. })
        ));
    }

    #[test]
    fn one_one_day_count_prorates_mid_period_accrued_interest() {
        let start = d(2024, Month::January, 1);
        let end = d(2024, Month::July, 1); // 182 days (leap year Feb=29)
        let mid = d(2024, Month::April, 1); // 91 days elapsed
        let coupon = CashFlowParams::new(
            end,
            None,
            Money::from((100_i64, Currency::USD)),
            CFKind::Fixed,
            1.0,
            Some(0.10),
        )
        .with_accrual(
            CashFlowAccrual::new(
                start,
                end,
                DayCount::OneOne,
                None,
                DayCountContextState::default(),
            )
            .expect("one/one accrual"),
        )
        .build()
        .expect("flow");
        let schedule = CashFlowSchedule::from_flows(
            vec![coupon],
            Notional::par(1_000.0, Currency::USD).expect("notional"),
            DayCount::OneOne,
            CashFlowMeta {
                issue_date: Some(start),
                ..Default::default()
            },
        )
        .expect("valid schedule fixture");
        let ai = accrued_interest_amount(&schedule, mid, &AccrualConfig::default())
            .expect("OneOne mid-period AI");
        close(ai.amount(), 50.0);
    }
}

mod slice6_regressions {
    use super::date;
    use finstack_quant_cashflows as cf;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Period, PeriodId};
    use finstack_quant_core::money::Money;
    use rust_decimal_macros::dec;

    #[test]
    fn nominal_aggregation_preserves_exact_decimal_cents() {
        let mut flows = Vec::with_capacity(2_000);
        for _ in 0..1_000 {
            flows.push((
                date("2025-03-15"),
                Money::from_decimal(dec!(0.10), Currency::USD),
            ));
            flows.push((
                date("2025-06-15"),
                Money::from_decimal(dec!(0.20), Currency::USD),
            ));
        }

        let checked_total =
            cf::aggregation::cash_total(&flows, Currency::USD).expect("checked total");
        assert_eq!(checked_total.amount_decimal(), dec!(300.00));

        let periods = vec![
            Period::new(
                PeriodId::annual(2025).expect("valid period"),
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                true,
            )
            .expect("canonical period"),
        ];
        let by_period =
            cf::aggregation::aggregate_by_period(&flows, &periods).expect("period rollup");
        assert_eq!(
            by_period[&periods[0].get_id()][&Currency::USD].amount_decimal(),
            dec!(300.00)
        );
    }
}

#[test]
fn annual_icma_coupon_retains_contractual_february_roll() {
    // 243 days of USD 5m annual coupon in nominal years of 366 and 365 days.
    for (end_of_month, accrued, coupon_cash) in [
        (false, 3319672.131147541, 8319672.131147541),
        (true, 3328767.1232876712, 8328767.123287671),
    ] {
        let mut value = spec("2024-06-30", "2027-02-28");
        value["notional"]["initial"]["amount"] = json!("100000000");
        let coupon = &mut value["coupon_program"][0]["spec"];
        coupon["rate"] = json!("0.05");
        coupon["frequency"] = json!({"count": 1, "unit": "years"});
        coupon["day_count"] = json!("act_act_isma");
        coupon["stub"] = json!("long_front");
        coupon["end_of_month"] = json!(end_of_month);
        let schedule = build(value);
        let first = schedule
            .get_flows()
            .iter()
            .find(|flow| flow.get_kind() == CFKind::Stub)
            .expect("long first coupon");
        let accrual = first.get_accrual().as_ref().expect("stub metadata");
        assert_eq!(accrual.get_context().get_coupon_period(), None);
        assert_eq!(accrual.get_nominal_dates().len(), 3);
        let wire = serde_json::to_string(&schedule).expect("serialize schedule");
        close(
            accrued_json(&wire, "2025-02-28", None).expect("accrued after partial nominal year"),
            accrued,
        );
        close(first.get_amount().amount(), coupon_cash);
    }
}
