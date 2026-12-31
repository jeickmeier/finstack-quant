//! Untimed private-input work records for the frozen CCM-I3 query matrix.
//!
//! Compare full and indexed production visitors against independent dated
//! windows. Counts describe rows passed to the production visitor.

#[path = "support/accrual_reference.rs"]
mod reference;
use finstack_quant_core::math::summation::neumaier_sum;

use super::engine::{AccrualIndex, PeriodInputs, accrued_interest, active_periods};
use crate::builder::{CashFlowSchedule, CouponType, FixedCouponSpec, ScheduleParams};
use finstack_quant_core::canonical::{CANONICAL_VERSION, content_hash};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use rust_decimal_macros::dec;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::Write;
use std::mem::size_of;

const EXPECTED_IDS: [&str; 20] = [
    "scaling_accrued_per_exercise_date/per_call_rebuild/60",
    "scaling_accrued_per_exercise_date/prebuilt_index/60",
    "ccm_accrued_contractual_band/early/60",
    "ccm_accrued_contractual_band/middle/60",
    "ccm_accrued_contractual_band/late/60",
    "scaling_accrued_per_exercise_date/per_call_rebuild/120",
    "scaling_accrued_per_exercise_date/prebuilt_index/120",
    "ccm_accrued_contractual_band/early/120",
    "ccm_accrued_contractual_band/middle/120",
    "ccm_accrued_contractual_band/late/120",
    "scaling_accrued_per_exercise_date/per_call_rebuild/240",
    "scaling_accrued_per_exercise_date/prebuilt_index/240",
    "ccm_accrued_contractual_band/early/240",
    "ccm_accrued_contractual_band/middle/240",
    "ccm_accrued_contractual_band/late/240",
    "scaling_accrued_per_exercise_date/per_call_rebuild/480",
    "scaling_accrued_per_exercise_date/prebuilt_index/480",
    "ccm_accrued_contractual_band/early/480",
    "ccm_accrued_contractual_band/middle/480",
    "ccm_accrued_contractual_band/late/480",
];

#[derive(Clone, Copy)]
enum Shape {
    Synthetic,
    Early,
    Middle,
    Late,
}

impl Shape {
    fn label(self) -> &'static str {
        match self {
            Self::Synthetic => "synthetic",
            Self::Early => "early",
            Self::Middle => "middle",
            Self::Late => "late",
        }
    }
}

fn schedule(issue: Date, maturity: Date) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(
            Money::from((1_000_000_i64, Currency::USD)),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(crate::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(crate::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: ScheduleParams::new(crate::builder::ScheduleParamsInput {
                frequency: Tenor::monthly(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf")
        .build(None, None)
        .unwrap()
}

fn identities(inputs: &[PeriodInputs], active: &[&PeriodInputs]) -> Vec<usize> {
    active
        .iter()
        .map(|&selected| {
            inputs
                .iter()
                .position(|p| std::ptr::eq(p, selected))
                .unwrap()
        })
        .collect()
}

fn private_rows(inputs: &[PeriodInputs]) -> Vec<Value> {
    inputs
        .iter()
        .enumerate()
        .map(|(ordinal, p)| {
            let (start, end) = (
                p.accrual().unwrap().get_start(),
                p.accrual().unwrap().get_end(),
            );
            let context = p.accrual().unwrap().get_context();
            json!({
                "ordinal":ordinal, "payment_date":p.payment_date, "coupon_start":start,
                "start":start, "end":end, "day_count":p.accrual().unwrap().get_day_count(),
                "calendar_id":context.get_calendar_id(),
                "coupon_period":context.get_coupon_period().or(Some((start, end))),
                "end_is_termination_date":context.get_end_is_termination_date(),
                "coupon_total_bits":p.coupon_total.amount().to_bits(), "total_yf":p.total_yf,
            })
        })
        .collect()
}

fn case_record(periods: usize, shape: Shape, rebuild: bool) -> Value {
    let id = match shape {
        Shape::Synthetic => format!(
            "scaling_accrued_per_exercise_date/{}/{periods}",
            if rebuild {
                "per_call_rebuild"
            } else {
                "prebuilt_index"
            },
        ),
        _ => format!("ccm_accrued_contractual_band/{}/{periods}", shape.label()),
    };
    let reference = reference::load(periods, shape.label());
    let issue = reference.coupons.first().expect("issue").0;
    let maturity = reference.coupons.last().expect("maturity").1;
    let schedule = schedule(issue, maturity);
    let config = [];
    let dates: Vec<_> = reference
        .results
        .queries
        .iter()
        .map(|query| query.0)
        .collect();
    schedule.validate().unwrap();
    assert_eq!(schedule.get_flows().len(), periods + 2);
    assert_eq!(schedule.coupons().count(), periods);
    assert!(schedule.get_flows().iter().all(|flow| {
        flow.get_amount().currency() == Currency::USD && flow.get_amount().amount().is_finite()
    }));
    let unique_dates = dates.iter().copied().collect::<BTreeSet<_>>().len();
    assert_eq!(dates.len(), periods);
    assert_eq!(
        unique_dates,
        if matches!(shape, Shape::Synthetic) {
            periods
        } else {
            periods / 4
        }
    );

    let index = AccrualIndex::build(
        &schedule,
        finstack_quant_core::currency::Currency::USD,
        &config,
    )
    .unwrap();
    let inputs = &index.period_inputs;
    assert_eq!(inputs.len(), periods);
    assert!(
        inputs
            .windows(2)
            .all(|pair| pair[0].payment_date <= pair[1].payment_date)
    );
    let wire_input = json!({"schedule":&schedule,"config":&config,"dates":&dates});
    let rows = private_rows(inputs);
    let mut full_visits = 0usize;
    let mut actual_visits = 0usize;
    let mut indexed_quotes = Vec::with_capacity(periods);
    let mut direct_quotes = Vec::with_capacity(periods);
    let mut queries = Vec::with_capacity(dates.len());
    for (ordinal, &(date, first, upper, expected)) in reference.results.queries.iter().enumerate() {
        let range = index.candidate_range(date, date);
        assert_eq!(range, first..upper);
        let candidates = &inputs[range.clone()];
        let full: Vec<_> = active_periods(inputs, date).collect();
        let active: Vec<_> = active_periods(candidates, date).collect();
        let full_ids = identities(inputs, &full);
        assert_eq!(full_ids, identities(inputs, &active));
        assert_eq!(full_ids.len(), 1);
        assert_eq!(full_ids[0], first);
        let public = index.get_accrued(date).unwrap().amount();
        let direct = accrued_interest(
            &schedule,
            date,
            finstack_quant_core::currency::Currency::USD,
            &config,
        )
        .unwrap()
        .amount();
        assert_eq!(direct.to_bits(), public.to_bits());
        // Binary elapsed fractions, monetary conversion and final summation
        // are compared well inside a cent even on the longest schedule.
        assert!((direct - expected).abs() <= 1e-7);
        assert!((public - expected).abs() <= 1e-7);
        indexed_quotes.push(public);
        direct_quotes.push(direct);
        full_visits += inputs.len();
        actual_visits += candidates.len();
        queries.push(json!({
            "ordinal":ordinal,"date":date,"actual_collector_range":(range.start,range.end),
            "independent_range":(first,upper),"visited_rows":candidates.len(),
            "full_ordered_contributors":full_ids,
            "actual_ordered_contributors":identities(inputs,&active),
            "public_index_scalar_bits":public.to_bits(),"direct_scalar_bits":direct.to_bits(),
            "independent_scalar":expected,"scalar_absolute_bound_usd":1e-7,
        }));
    }
    let outer_public = neumaier_sum(indexed_quotes).expect("indexed total");
    let outer_direct = neumaier_sum(direct_quotes).expect("direct total");
    assert_eq!(outer_public.to_bits(), outer_direct.to_bits());
    assert!((outer_public - reference.results.total).abs() <= 1e-6);
    assert_eq!(actual_visits, periods);
    json!({
        "id":id,"package":"finstack-quant-cashflows","target":"cashflow_scaling",
        "periods":periods,"actual_retained_P":inputs.len(),"Q":dates.len(),
        "unique_query_dates":unique_dates,"query_shape":shape.label(),"rebuild_per_query":rebuild,
        "benchmark_index_builds_source_model":if rebuild {dates.len()} else {1},
        "diagnostic_policy":"Production candidate range and full visitor compared per query. Both public paths checked against independent USD controls.",
        "wire_input":wire_input,"wire_input_hash":content_hash(&wire_input).unwrap(),
        "private_rows":rows,"private_rows_hash":content_hash(&rows).unwrap(),"queries":queries,
        "row_visits_source_model":{
            "full_scan_sum_P":full_visits,"observed_range_sum_width":actual_visits,
            "meaning":"Retained-row/range counts, not measured hardware operations or allocations.",
        },
        "suffix_payload_bytes":std::mem::size_of_val(index.suffix_min_coupon_start.as_slice()),
        "date_size_bytes":size_of::<Date>(),"storage_model_excludes":"Vec header, allocator overhead, capacity rounding and any diagnostic allocations.",
        "direct_outer_sum_bits":outer_direct.to_bits(),"public_ordered_outer_sum_bits":outer_public.to_bits(),
        "independent_outer_sum":reference.results.total,
        "ordered_sum_absolute_bound_usd":1e-6,
    })
}

fn panel() -> Value {
    let mut cases = Vec::with_capacity(20);
    for periods in [60, 120, 240, 480] {
        cases.push(case_record(periods, Shape::Synthetic, true));
        cases.push(case_record(periods, Shape::Synthetic, false));
        for shape in [Shape::Early, Shape::Middle, Shape::Late] {
            cases.push(case_record(periods, shape, false));
        }
    }
    assert_eq!(cases.len(), EXPECTED_IDS.len());
    for (case, id) in cases.iter().zip(EXPECTED_IDS) {
        assert_eq!(case["id"].as_str(), Some(id));
    }
    for group in cases.as_chunks::<5>().0 {
        assert_eq!(group[0]["wire_input"], group[1]["wire_input"]);
    }
    let registration_ids: Vec<_> = cases
        .iter()
        .filter(|case| case["query_shape"] == "synthetic")
        .chain(
            cases
                .iter()
                .filter(|case| case["query_shape"] != "synthetic"),
        )
        .map(|case| case["id"].clone())
        .collect();
    json!({
        "schema":"ccm-i3-private-work-v2","canonical_version":CANONICAL_VERSION,
        "source_label":std::env::var("CCM_I3_WORK_SOURCE").ok(),
        "scope":"Untimed private retained-input work model and full-collector parity; no hardware, allocation, RSS or latency measurement.",
        "source_ids":{
            "owner":"finstack-quant/cashflows/src/accrual/engine.rs",
            "frozen_fixture":"finstack-quant/cashflows/tests/performance/support/accrual_fixture.rs",
            "frozen_fixture_canonical_text_hash":content_hash(&include_str!("support/accrual_fixture.rs")).unwrap(),
            "synthetic_registration":"finstack-quant/cashflows/benches/cashflow_scaling.rs",
            "synthetic_registration_canonical_text_hash":content_hash(&include_str!("../../benches/cashflow_scaling.rs")).unwrap(),
            "band_registration":"finstack-quant/cashflows/benches/support/accrual_workloads.rs",
            "band_registration_canonical_text_hash":content_hash(&include_str!("../../benches/support/accrual_workloads.rs")).unwrap(),
            "workload_contract":"execution/B3/predeclared-02/workload-contract.json; SHA256 supplied by the root capture manifest",
        },
        "capture_order":"N-major: rebuild, prepared, early, middle, late",
        "criterion_registration_ids":registration_ids,"cases":cases,
        "public_panel_wire_projection":"Compare each wire_input exactly with the existing public panel's input.schedule.schedule + input.config + input.dates. Existing input_hash has a wider representation.",
        "semantic_gate":"Existing 26 semantic/error numerical records remain unchanged and separately exact; this valid-case work panel does not replace them.",
    })
}

#[test]
fn ccm_i3_work_matches_full_collector() {
    drop(panel());
}

#[test]
#[ignore = "Untimed private-input work export; set CCM_I3_WORK_EXPORT to a new file"]
fn ccm_i3_work_export() {
    let output = panel();
    let path = std::env::var_os("CCM_I3_WORK_EXPORT").expect("explicit new work-export path");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .expect("create a new work-export file without overwriting evidence");
    serde_json::to_writer_pretty(&mut file, &output).unwrap();
    file.write_all(b"\n").unwrap();
}
