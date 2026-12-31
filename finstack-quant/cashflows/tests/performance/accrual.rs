//! Numerical and error contracts for the CCM accrued-interest investigation.
//!
//! The untimed export records scalar and compensated-sum bits. Independent
//! Gregorian and Decimal contractual ledgers provide year fractions, quotes
//! and totals. USD bounds allow floating conversion and accumulated rounding.

#[path = "support/accrual_fixture.rs"]
mod fixture;

use finstack_quant_cashflows::CashflowScheduleBuildSpec;
use finstack_quant_cashflows::accrual::{AccrualIndex, accrued_interest};
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::Error;
use finstack_quant_core::canonical::{CANONICAL_VERSION, content_hash};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, parse_iso_date};
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::money::Money;
use serde_json::{Value, json};

fn date(value: &str) -> Date {
    parse_iso_date(value).expect("fixture date")
}

fn row(
    payment: &str,
    start: &str,
    end: &str,
    amount: f64,
    day_count: DayCount,
    factor: f64,
) -> CashFlow {
    let start = date(start);
    let end = date(end);
    CashFlowParams::new(
        date(payment),
        None,
        Money::new(amount, Currency::USD).expect("row amount"),
        CFKind::Fixed,
        factor,
        None,
    )
    .with_accrual(
        CashFlowAccrual::new(
            start,
            end,
            day_count,
            None,
            finstack_quant_core::dates::DayCountContextState::new(
                None,
                None,
                None,
                Some((start, end)),
                Some(false),
            )
            .expect("valid context"),
        )
        .expect("valid accrual"),
    )
    .build()
    .expect("valid cashflow")
}

fn hand_schedule(flows: Vec<CashFlow>, issue: &str, principal: f64) -> CashFlowSchedule {
    let result = CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: date(issue),
            balance: finstack_quant_core::money::Money::new(principal, Currency::USD)
                .expect("fixture principal"),
            through_date: date("2099-12-31"),
        }),
        CashFlowMeta {
            issue_date: Some(date(issue)),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("valid schedule fixture");
    result.validate().expect("valid hand schedule");
    result
}

fn schedule_record(schedule: &CashFlowSchedule) -> Value {
    let rows: Vec<_> = schedule.get_flows().iter().enumerate().map(|(order,flow)| {
        json!({
            "order":order,"row":flow,
            "amount_bits":flow.get_amount().amount().to_bits(),
            "amount_decimal_bytes":flow.get_amount().amount_decimal().serialize(),
            "accrual_factor_bits":flow.get_accrual_factor().to_bits(),
            "rate_bits":flow.get_rate().map(f64::to_bits),
            "projected_index_rate_bits":flow.get_accrual().as_ref().and_then(|a|a.get_projected_index_rate()).map(f64::to_bits),
            "principal_delta_decimal_bytes":flow.get_principal_delta().map(|m|m.amount_decimal().serialize()),
            "principal_delta_bits":flow.get_principal_delta().map(|m|m.amount().to_bits())
        })
    }).collect();
    json!({
        "schedule":schedule,"ordered_rows":rows,
        "initial_notional_decimal_bytes":schedule.get_opening().expect("tracked principal").balance.amount_decimal().serialize(),
        "initial_notional_bits":schedule.get_opening().expect("tracked principal").balance.amount().to_bits(),
        "flow_count":schedule.get_flows().len(),"cash_coupon_count":schedule.coupons().count()
    })
}

fn success_record(
    id: &str,
    schedule: &CashFlowSchedule,
    config: &[Option<Date>],
    queries: &[(Date, f64)],
    reference_total: f64,
    bound: f64,
) -> Value {
    let index = AccrualIndex::build(
        schedule,
        finstack_quant_core::currency::Currency::USD,
        config,
    )
    .expect("semantic index build");
    let mut values = Vec::with_capacity(queries.len());
    let mut amounts = Vec::with_capacity(queries.len());
    for (order, &(as_of, expected)) in queries.iter().enumerate() {
        let direct = accrued_interest(
            schedule,
            as_of,
            finstack_quant_core::currency::Currency::USD,
            config,
        )
        .expect("direct semantic accrual")
        .amount();
        let indexed = index
            .get_accrued(as_of)
            .expect("indexed semantic accrual")
            .amount();
        assert_eq!(
            direct.to_bits(),
            indexed.to_bits(),
            "direct/index query {id}/{order}"
        );
        fixture::close(indexed, expected, bound);
        fixture::close(direct, expected, bound);
        amounts.push(indexed);
        values.push(json!({
            "order":order,"as_of":as_of,"actual":indexed,"bits":indexed.to_bits(),
            "direct_bits":direct.to_bits(),"expected":expected,"expected_bits":expected.to_bits(),
            "absolute_error":(indexed-expected).abs(),"absolute_bound":bound
        }));
    }
    let total = neumaier_sum(amounts).expect("quote total");
    fixture::close(total, reference_total, bound);
    let input = json!({"schedule":schedule_record(schedule),"config":config,"query_dates":queries.iter().map(|(d,_)|*d).collect::<Vec<_>>()});
    json!({
        "id":id,"input":input,"input_hash":content_hash(&input).expect("semantic input hash"),
        "operation":"public AccrualIndex::build/get_accrued and direct accrued_interest","units":"USD",
        "query_count":queries.len(),"values":values,"ordered_outer_sum":total,"ordered_outer_sum_bits":total.to_bits(),
        "reference_outer_sum":reference_total,"reference_outer_sum_bits":reference_total.to_bits()
    })
}

fn error_kind(error: &Error) -> &'static str {
    match error {
        Error::Validation(_) => "Validation",
        Error::Input(_) => "Input",
        Error::CurrencyMismatch { .. } => "CurrencyMismatch",
        Error::Internal(_) => "Internal",
        _ => "Other",
    }
}

fn error_record(
    id: &str,
    schedule: &CashFlowSchedule,
    config: &[Option<Date>],
    as_of: Date,
    required_message: &str,
) -> Value {
    let direct = accrued_interest(
        schedule,
        as_of,
        finstack_quant_core::currency::Currency::USD,
        config,
    )
    .expect_err("direct required failure");
    let indexed = AccrualIndex::build(
        schedule,
        finstack_quant_core::currency::Currency::USD,
        config,
    )
    .expect_err("invalid entitlement");
    assert_eq!(error_kind(&direct), error_kind(&indexed));
    assert_eq!(direct.to_string(), indexed.to_string());
    assert!(
        indexed.to_string().contains(required_message),
        "{id}: {indexed}"
    );
    let input = json!({"schedule":schedule_record(schedule),"config":config,"as_of":as_of});
    json!({
        "id":id,"input":input,"input_hash":content_hash(&input).expect("error input hash"),
        "operation":"public index/direct admission","required_substring":required_message,"category":error_kind(&indexed),
        "message":indexed.to_string(),"debug":format!("{indexed:?}")
    })
}

fn base_spec(issue: &str, maturity: &str) -> Value {
    json!({
        "notional":{"initial":{"amount":"1000000","currency":"USD"},"amort":"none","opening_date":issue},
        "principal_exchange":"initial_and_final", "issue_date":issue,"maturity":maturity,
        "coupon_program":[{"kind":"fixed","spec":{
            "coupon_type":"cash","rate":"0.1", "schedule": {   "frequency": {"count":3,"unit":"months"},   "day_count": "act_360",   "business_day_convention": "unadjusted",   "calendar_id": "weekends_only",   "stub": "short_back",   "payment_lag_days": 0,   "grid": "natural",   "adjust_accrual_dates": false }
        }}]
    })
}

fn build(value: Value) -> CashFlowSchedule {
    serde_json::from_value::<CashflowScheduleBuildSpec>(value)
        .expect("public build recipe")
        .build(None, None)
        .expect("public semantic schedule")
}

fn overlap_records() -> Vec<Value> {
    let identity = hand_schedule(
        vec![
            row(
                "2025-07-01",
                "2025-01-01",
                "2025-07-01",
                30_000.0,
                DayCount::Thirty360,
                0.5,
            ),
            row(
                "2025-07-01",
                "2025-02-01",
                "2025-07-01",
                20_000.0,
                DayCount::Act365F,
                0.410958904109589,
            ),
        ],
        "2025-01-01",
        1_000_000.0,
    );
    let descending = hand_schedule(
        vec![
            row(
                "2025-06-01",
                "2025-05-01",
                "2025-06-01",
                31_000.0,
                DayCount::Act365F,
                0.08493150684931507,
            ),
            row(
                "2025-07-01",
                "2025-01-01",
                "2025-07-01",
                181_000.0,
                DayCount::Act365F,
                0.4958904109589041,
            ),
        ],
        "2025-01-01",
        1_000_000.0,
    );
    let lagged = hand_schedule(
        vec![
            row(
                "2025-02-05",
                "2025-01-01",
                "2025-02-01",
                31_000.0,
                DayCount::Act365F,
                0.08493150684931507,
            ),
            row(
                "2025-03-05",
                "2025-02-01",
                "2025-03-01",
                28_000.0,
                DayCount::Act365F,
                0.07671232876712329,
            ),
        ],
        "2025-01-01",
        1_000_000.0,
    );
    vec![
        success_record(
            "same_payment_distinct_identity",
            &identity,
            &[],
            &[(date("2025-04-01"), 22866.666666666668)],
            22866.666666666668,
            1e-9,
        ),
        success_record(
            "descending_accrual_starts",
            &descending,
            &[],
            &[(date("2025-05-15"), 148_000.0)],
            148_000.0,
            1e-7,
        ),
        success_record(
            "lag_overlap_and_boundaries",
            &lagged,
            &[],
            &[
                (date("2024-12-31"), 0.0),
                (date("2025-01-01"), 0.0),
                (date("2025-02-01"), 31_000.0),
                (date("2025-02-03"), 33_000.0),
                (date("2025-02-05"), 4_000.0),
                (date("2025-03-01"), 28_000.0),
                (date("2025-03-05"), 0.0),
                (date("2025-03-06"), 0.0),
            ],
            96_000.0,
            1e-7,
        ),
    ]
}

fn pik_records() -> Vec<Value> {
    let cash = row(
        "2025-07-01",
        "2025-01-01",
        "2025-07-01",
        30_000.0,
        DayCount::Act365F,
        0.4958904109589041,
    );
    let start = date("2025-01-01");
    let end = date("2025-07-01");
    let context = finstack_quant_core::dates::DayCountContextState::new(
        None,
        None,
        None,
        Some((start, end)),
        Some(false),
    )
    .expect("PIK context");
    let pik = CashFlowParams::new(
        end,
        None,
        Money::zero(Currency::USD),
        CFKind::Pik,
        0.4958904109589041,
        None,
    )
    .with_principal(Money::from((20000_i64, Currency::USD)), end)
    .with_accrual(
        CashFlowAccrual::new(start, end, DayCount::Act365F, None, context).expect("PIK accrual"),
    )
    .build()
    .expect("PIK component");
    let schedule = hand_schedule(vec![cash, pik], "2025-01-01", 1_000_000.0);
    vec![success_record(
        "pik_excluded",
        &schedule,
        &[],
        &[(date("2025-04-01"), 14917.127071823204)],
        14917.127071823204,
        1e-7,
    )]
}

fn ex_coupon_records() -> Vec<Value> {
    let lagged = hand_schedule(
        vec![row(
            "2025-07-03",
            "2025-01-01",
            "2025-07-01",
            50277.77777777778,
            DayCount::Act360,
            0.5027777777777778,
        )],
        "2025-01-01",
        1_000_000.0,
    );
    let ex = [Some(date("2025-06-26"))];
    let mut records = vec![
        success_record(
            "ex_record_and_lag",
            &lagged,
            &ex,
            &[
                (date("2025-06-25"), 48611.11111111111),
                (date("2025-06-26"), -1388.888888888889),
                (date("2025-06-27"), -1111.111111111111),
                (date("2025-07-02"), 0.0),
                (date("2025-07-03"), 0.0),
            ],
            46111.11111111111,
            1e-8,
        ),
        success_record(
            "earned_pending_payment",
            &lagged,
            &[],
            &[
                (date("2025-07-02"), 50277.77777777778),
                (date("2025-07-03"), 0.0),
            ],
            50277.77777777778,
            1e-8,
        ),
    ];
    for (id, initial, june25, june29, total) in [
        (
            "ex_future_segments_linear",
            100,
            -0.20331491712707184,
            -0.06777163904235728,
            -0.2710865561694291,
        ),
        (
            "ex_zero_balance_prefix",
            0,
            -0.0033149171270718232,
            -0.0011049723756906078,
            -0.004419889502762431,
        ),
    ] {
        let mut value = base_spec("2025-01-01", "2025-07-01");
        value["notional"]["initial"]["amount"] = json!(initial.to_string());
        value["coupon_program"][0]["spec"]["rate"] = json!("0.12");
        value["coupon_program"][0]["spec"]["schedule"]["frequency"]["count"] = json!(6);
        value["principal_events"] = json!([{
            "date":"2025-06-28","payment_date":"2025-06-28","kind":"notional",
            "cash": {"amount": "-100", "currency": "USD"}, "delta":{"amount":"100","currency":"USD"}
        }]);
        let schedule = build(value);
        records.push(success_record(
            id,
            &schedule,
            &[Some(date("2025-06-24"))],
            &[(date("2025-06-25"), june25), (date("2025-06-29"), june29)],
            total,
            1e-8,
        ));
    }
    records
}

fn day_count_records() -> Vec<Value> {
    let mut records = Vec::new();
    let mut value = base_spec("2023-03-01", "2024-03-01");
    value["notional"]["initial"]["amount"] = json!("100");
    value["coupon_program"][0]["spec"]["rate"] = json!("0.12");
    value["coupon_program"][0]["spec"]["schedule"]["day_count"] = json!("act_365l");
    value["coupon_program"][0]["spec"]["schedule"]["frequency"]["count"] = json!(12);
    records.push(success_record(
        "act365l_future_leap_denominator",
        &build(value),
        &[],
        &[(date("2023-04-01"), 1.0163934426229508)],
        1.0163934426229508,
        1e-8,
    ));
    for (stub, query, expected) in [
        ("long_back", "2025-07-15", 50_000.0),
        ("long_front", "2025-04-15", 24725.274725274725),
    ] {
        let mut value = base_spec("2025-01-15", "2025-10-15");
        value["coupon_program"][0]["spec"]["schedule"]["frequency"]["count"] = json!(6);
        value["coupon_program"][0]["spec"]["schedule"]["day_count"] = json!("act_act_isma");
        value["coupon_program"][0]["spec"]["schedule"]["stub"] = json!(stub);
        let schedule = build(value);
        let config = [];
        records.push(success_record(
            &format!("icma_{stub}_reference"),
            &schedule,
            &config,
            &[(date(query), expected)],
            expected,
            1e-8,
        ));
    }
    let mut value = base_spec("2024-08-31", "2025-02-28");
    value["coupon_program"][0]["spec"]["schedule"]["frequency"]["count"] = json!(6);
    value["coupon_program"][0]["spec"]["schedule"]["day_count"] = json!("30e_360_isda");
    value["coupon_program"][0]["spec"]["schedule"]["payment_lag_days"] = json!(2);
    records.push(success_record(
        "february_termination_and_lag",
        &build(value),
        &[],
        &[
            (date("2025-01-31"), 41666.666666666664),
            (date("2025-02-28"), 49444.444444444445),
            (date("2025-03-04"), 0.0),
        ],
        91111.11111111111,
        1e-8,
    ));
    let start = date("2025-01-01");
    let end = date("2025-07-01");
    let context = finstack_quant_core::dates::DayCountContextState::new(
        None,
        None,
        None,
        Some((start, end)),
        Some(false),
    )
    .expect("context without a frequency");
    let error = CashFlowAccrual::new(start, end, DayCount::ActActIsma, None, context)
        .expect_err("ICMA accrual admission requires a frequency");
    assert!(error.to_string().contains("frequency"), "{error}");
    let input = json!({"start":start,"end":end,"day_count":"act_act_isma","frequency":null});
    records.push(json!({
        "id":"icma_missing_frequency","input":input,"input_hash":content_hash(&input).expect("error input hash"),
        "operation":"public CashFlowAccrual::new admission","required_substring":"frequency",
        "category":error_kind(&error),"message":error.to_string(),"debug":format!("{error:?}")
    }));
    records
}

fn admission_records() -> Vec<Value> {
    let active = row(
        "2025-07-01",
        "2025-01-01",
        "2025-07-01",
        18_100.0,
        DayCount::Act365F,
        0.4958904109589041,
    );
    let start = date("2025-09-01");
    let end = date("2025-12-01");
    let context = finstack_quant_core::dates::DayCountContextState::new(
        Some("CCM-NO-SUCH-CALENDAR".into()),
        None,
        None,
        Some((start, end)),
        Some(false),
    )
    .expect("future context");
    let future = CashFlowParams::new(
        end,
        None,
        Money::from((9100_i64, Currency::USD)),
        CFKind::Fixed,
        0.2493150684931507,
        None,
    )
    .with_accrual(
        CashFlowAccrual::new(start, end, DayCount::Act365F, None, context).expect("future accrual"),
    )
    .build()
    .expect("future coupon");
    let valid = hand_schedule(vec![active.clone()], "2025-01-01", 1_000_000.0);
    let schedule = hand_schedule(vec![active, future], "2025-01-01", 1_000_000.0);
    vec![
        error_record(
            "inactive_invalid_calendar",
            &schedule,
            &[],
            date("2025-04-01"),
            "CCM-NO-SUCH-CALENDAR",
        ),
        error_record(
            "future_invalid_ex_date",
            &valid,
            &[Some(date("2025-07-02"))],
            date("2024-12-01"),
            "first ex date",
        ),
    ]
}

fn phase_order_records() -> Vec<Value> {
    let first = row(
        "2025-07-01",
        "2025-01-01",
        "2025-07-01",
        -2_000_000.0,
        DayCount::Act360,
        0.5027777777777778,
    );
    let second = row(
        "2025-07-01",
        "2025-06-28",
        "2025-07-01",
        25_000.0,
        DayCount::Act360,
        0.008333333333333333,
    );
    let schedule = hand_schedule(vec![first, second], "2025-01-01", 1_000_000.0);
    assert_eq!(schedule.get_flows()[0].get_amount().amount(), -2_000_000.0);
    let config = [Some(date("2025-06-24")); 2];
    vec![
        // Ex-date June 24. The negative 181-day coupon rebates 2/181 and the
        // coupon starting June 28 forfeits 2/3 of its 25,000.
        success_record(
            "ex_date_before_coupon_start",
            &schedule,
            &config,
            &[(date("2025-06-29"), 5_432.780847145488)],
            5_432.780847145488,
            1e-8,
        ),
        success_record(
            "negative_cash_coupon",
            &schedule,
            &config,
            &[(date("2025-04-01"), -994475.138121547)],
            -994475.138121547,
            1e-8,
        ),
        success_record(
            "inactive_failure_windows_are_zero",
            &schedule,
            &config,
            &[(date("2024-12-31"), 0.0), (date("2025-07-01"), 0.0)],
            0.0,
            0.0,
        ),
    ]
}

fn semantic_records() -> Vec<Value> {
    overlap_records()
        .into_iter()
        .chain(pik_records())
        .chain(ex_coupon_records())
        .chain(day_count_records())
        .chain(admission_records())
        .chain(phase_order_records())
        .collect()
}

fn scalar_capture(case: fixture::Case) -> Value {
    let fixture = fixture::fixture(case);
    fixture::validate(case, &fixture);
    let index = AccrualIndex::build(
        &fixture.schedule,
        finstack_quant_core::currency::Currency::USD,
        &fixture.config,
    )
    .expect("capture index");
    let mut amounts = Vec::with_capacity(case.periods);
    let mut queries = Vec::with_capacity(case.periods);
    for (order, &(date, active_period, _, expected)) in fixture.expected.queries.iter().enumerate()
    {
        let actual = if case.rebuild {
            accrued_interest(
                &fixture.schedule,
                date,
                finstack_quant_core::currency::Currency::USD,
                &fixture.config,
            )
            .expect("direct capture")
            .amount()
        } else {
            index.get_accrued(date).expect("indexed capture").amount()
        };
        fixture::close(actual, expected, fixture::SCALAR_BOUND);
        amounts.push(actual);
        queries.push(json!({"order":order,"date":date,"expected_active_contractual_period":active_period,"actual":actual,"bits":actual.to_bits(),"expected":expected,"expected_bits":expected.to_bits(),"absolute_error":(actual-expected).abs()}));
    }
    let total = neumaier_sum(amounts).expect("captured total");
    let expected_total = fixture.expected.total;
    fixture::close(total, expected_total, fixture::TOTAL_BOUND);
    let id = match case.shape {
        fixture::QueryShape::Synthetic => format!(
            "scaling_accrued_per_exercise_date/{}/{}",
            if case.rebuild {
                "per_call_rebuild"
            } else {
                "prebuilt_index"
            },
            case.periods
        ),
        _ => format!(
            "ccm_accrued_contractual_band/{}/{}",
            case.shape.label(),
            case.periods
        ),
    };
    let unique_dates = fixture
        .dates
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let input = json!({"schedule":schedule_record(&fixture.schedule),"config":fixture.config,"dates":fixture.dates});
    json!({
        "id":id,"periods":case.periods,"query_count":queries.len(),"unique_query_date_count":unique_dates,"queries":queries,"query_shape":case.shape.label(),"rebuild_per_query":case.rebuild,
        "operation":if case.rebuild {"N direct accrual calls"} else {"one index build plus N indexed queries"},"units":"USD",
        "input":input,"input_hash":content_hash(&input).expect("capture input hash"),
        "ordered_outer_sum":total,"ordered_outer_sum_bits":total.to_bits(),
        "expected_ordered_outer_sum":expected_total,"expected_ordered_outer_sum_bits":expected_total.to_bits(),
        "scalar_absolute_bound":fixture::SCALAR_BOUND,"total_absolute_bound":fixture::TOTAL_BOUND,
        "candidate_contract":"Every query value and compensated sum must match the independent ledger within its declared bound."
    })
}

#[test]
fn ccm_accrual_monthly_matrix_matches_independent_elapsed_days() {
    let cases = fixture::cases();
    assert_eq!(cases.len(), 20);
    for case in cases {
        let fixture = fixture::fixture(case);
        fixture::validate(case, &fixture);
    }
}

#[test]
fn ccm_accrual_overlap_and_payment_boundaries() {
    assert_eq!(overlap_records().len(), 3);
}

#[test]
fn ccm_accrual_pik_selection() {
    assert_eq!(pik_records().len(), 1);
}

#[test]
fn ccm_accrual_ex_coupon_segments_and_record_equality() {
    assert_eq!(ex_coupon_records().len(), 4);
}

#[test]
fn ccm_accrual_day_count_reference_context() {
    assert_eq!(day_count_records().len(), 5);
}

#[test]
fn ccm_accrual_rejects_inactive_invalid_calendar_and_ex_date() {
    assert_eq!(admission_records().len(), 2);
}

#[test]
fn ccm_accrual_validates_active_ex_dates_and_quotes_negative_coupons() {
    assert_eq!(phase_order_records().len(), 3);
}

#[test]
#[ignore = "Untimed CCM I3 numerical capture; set CCM_CASHFLOW_ACCRUAL_EXPORT and run explicitly"]
fn ccm_accrual_performance_accuracy_panel() {
    let path = std::path::PathBuf::from(
        std::env::var_os("CCM_CASHFLOW_ACCRUAL_EXPORT")
            .expect("set CCM_CASHFLOW_ACCRUAL_EXPORT to the output JSON path"),
    );
    let cases: Vec<_> = fixture::cases().into_iter().map(scalar_capture).collect();
    let semantics = semantic_records();
    assert_eq!(cases.len(), 20);
    assert_eq!(semantics.len(), 18);
    let output = json!({
        "panel":"CCM-I3-accrual","canonical_version":CANONICAL_VERSION,
        "scope":"Untimed public build/index/query records. No performance or allocation measurement.",
        "candidate_contract":"Per-query and compensated total controls use independent Decimal references.",
        "matrix_cases":cases,"semantic_cases":semantics,
        "existing_nonfinite_guards":"Private-input formula/aggregate overflow tests remain in src/accrual.rs; public Money rows cannot encode f64::MAX."
    });
    std::fs::write(
        path,
        serde_json::to_vec_pretty(&output).expect("serialize CCM accrual panel"),
    )
    .expect("write CCM accrual panel");
}
