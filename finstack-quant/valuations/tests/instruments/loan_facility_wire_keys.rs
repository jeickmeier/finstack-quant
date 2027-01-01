//! Loan and facility terms share one wire vocabulary:
//!
//! - a facility's size is `commitment` and its drawn balance `drawn`
//!   (RevolvingCredit, DDTL, AssetBackedFacility; the cashflow envelope's
//!   `CashFlowMeta.commitment` and `FeeBase::Undrawn.commitment`);
//! - the coupon is one `RateSpec { fixed { rate }, floating }` with a decimal
//!   fixed rate (TermLoan `rate`, RevolvingCredit `rate`, AssetBackedFacility
//!   `rate`, structured-credit tranche `coupon`);
//! - term-loan amortization is the shared cashflows `AmortizationSpec`;
//! - a make-whole call carries the shared `MakeWholeSpec`;
//! - contractual margin and fee bp are `Decimal`s (no `i32` bp);
//! - commitment steps carry `reduction_fee_bp`, the undrawn fee is
//!   `commitment_fee_bp`, the upfront fee is `Option<UpfrontFee>`, and
//!   scheduled draws are `draws: Vec<DrawEvent>`;
//! - the utilization OU uses `kappa` / `theta` / `sigma`;
//! - a convertible's coupon is `cashflow_spec`, and both of its share-price
//!   triggers are one `PriceTrigger`.
//!
//! Each retired spelling is rejected by `deny_unknown_fields`. Prices are checked
//! against fixed USD regression pins alongside an
//! exact canonical wire replay. `tl_makewhole` is evaluated separately on the
//! tree path (where make-whole call optionality bites). Convertible references
//! distinguish voluntary conversion from the node-spot trigger approximation.

use super::pricing_cases::{
    FACILITY, PvReference, SENIOR_NOTE, price_case, pricing_case_inputs, pricing_cases,
};
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use serde_json::Value;

/// Case name, UI pricing-case type, instrument patches (new wire form) and
/// a USD reference (basis stated per entry).
type Check = (&'static str, &'static str, Vec<(Value, Value)>, PvReference);

fn revolving_steps() -> Vec<(Value, Value)> {
    use serde_json::json;
    let s = |k: &str| json!(["instrument", "spec", k]);
    let usd = |a: &str| json!({"amount": a, "currency": "USD"});
    vec![
        (
            s("commitment_steps"),
            json!([{"date": "2025-01-01", "amount": usd("40000000"), "reduction_fee_bp": "25"}]),
        ),
        (
            s("margin_steps"),
            json!([{"date": "2025-03-01", "delta_bp": "-25"}]),
        ),
    ]
}

fn convertible_trigger(threshold_pct: f64) -> Vec<(Value, Value)> {
    use serde_json::json;
    vec![
        (json!(["instrument", "spec", "call_put"]), Value::Null),
        (
            json!(["instrument", "spec", "conversion"]),
            json!({"anti_dilution": "none", "dilution_events": [], "dividend_adjustment": "none", "policy": {"upon_event": {"price_trigger": {"threshold_pct": threshold_pct, "observation_days": 20, "required_days_above": 20}}}, "price": 1.0, "ratio": null}),
        ),
    ]
}

// 48-digit Decimal DCF with QuantLib 1.43 dates (`loan_reference.py`). ACT/360 quarters,
// weekends-only modified following, USD-OIS log-linear payment factors. Initial
// funding or June 3 draw, stepped margins at reset, drawn/undrawn fee periods
// split at draws and steps.
// Voluntary conversion uses Black-Scholes at zero rates and dividends, with the
// lattice discretization tolerance stated for each case.
// The office has five annual USD 100k rents and a 5.5% exit cap, discounted at 8%.
fn checks() -> Vec<Check> {
    use serde_json::json;
    let s = |k: &str| json!(["instrument", "spec", k]);
    let usd = |a: &str| json!({"amount": a, "currency": "USD"});
    vec![
        (
            "tl_base",
            "term_loan",
            vec![],
            PvReference::Usd(1_129_270.412_017_841_3),
        ),
        (
            "tl_fixed_333",
            "term_loan",
            vec![(s("rate"), json!({"fixed": {"rate": "0.0333"}}))],
            PvReference::Usd(128_039.185_672_075_56),
        ),
        (
            "tl_amort_orig",
            "term_loan",
            vec![(
                s("amortization"),
                json!({"percent_of_original_per_period": {"fraction": "0.01"}}),
            )],
            PvReference::Usd(1_282_141.293_427_805),
        ),
        (
            "tl_amort_linear",
            "term_loan",
            vec![(
                s("amortization"),
                json!({"linear_between": {"start": "2025-01-01", "end": "2029-01-01"}}),
            )],
            PvReference::Usd(900_310.269_035_338_2),
        ),
        (
            "tl_amort_custom",
            "term_loan",
            vec![(
                s("amortization"),
                json!({"custom_principal": {"items": [["2025-01-01", usd("1000000")], ["2026-01-01", usd("2000000")]]}}),
            )],
            PvReference::Usd(1_136_890.884_855_132),
        ),
        (
            "tl_upfront",
            "term_loan",
            vec![(s("upfront_fee"), json!({"amount": usd("150000")}))],
            PvReference::Usd(1_279_220.350_443_459_3),
        ),
        (
            "tl_margin_steps",
            "term_loan",
            vec![(
                s("covenants"),
                json!({"margin_steps": [{"date": "2025-07-01", "delta_bp": "125"}], "pik_toggles": [], "cash_sweeps": [], "draw_stop_dates": []}),
            )],
            PvReference::Usd(1_424_178.973_550_818_6),
        ),
        (
            "tl_ddtl",
            "term_loan",
            vec![(
                s("ddtl"),
                json!({
                    "commitment": usd("12000000"),
                    "availability_start": "2024-01-01",
                    "availability_end": "2025-01-01",
                    "draws": [{"date": "2024-06-03", "amount": usd("2000000")}],
                    "commitment_steps": [{"date": "2024-09-03", "amount": usd("11000000"), "reduction_fee_bp": "0"}],
                    "usage_fee_bp": "12.5",
                    "commitment_fee_bp": "37.5",
                    "fee_base": "undrawn",
                    "oid_policy": {"withheld_bp": "150"}
                }),
            )],
            PvReference::Usd(283_521.106_987_402_5),
        ),
        (
            "tl_ddtl_sep",
            "term_loan",
            vec![(
                s("ddtl"),
                json!({
                    "commitment": usd("12000000"),
                    "availability_start": "2024-01-01",
                    "availability_end": "2025-01-01",
                    "draws": [{"date": "2024-06-03", "amount": usd("2000000")}],
                    "commitment_steps": [],
                    "usage_fee_bp": "25",
                    "commitment_fee_bp": "50",
                    "fee_base": "commitment_minus_outstanding",
                    "oid_policy": {"separate_bp": "200"}
                }),
            )],
            PvReference::Usd(316_852.549_016_685_1),
        ),
        // RCF schedule on unadjusted ACT/360 quarters. Each reset fixes the
        // three-month term SOFR deposit (QuantLib SOFR calendar: fixing two business
        // days before the reset, value date two later) from ACT/365F forward factors. Split accruals
        // and 25/10/5 bp fees at draw, repayment and step dates. Modified
        // following USD settlement, log-linear USD-OIS payment discounting.
        (
            "rc_base",
            "revolving_credit",
            vec![],
            PvReference::Usd(1_691_981.716_573_054),
        ),
        (
            "rc_fixed",
            "revolving_credit",
            vec![(s("rate"), json!({"fixed": {"rate": "0.0575"}}))],
            PvReference::Usd(1_426_733.859_893_98),
        ),
        (
            "rc_steps",
            "revolving_credit",
            revolving_steps(),
            PvReference::Usd(1_605_064.389_693_867_4),
        ),
        ("abf_base", "asset_backed_facility", vec![], FACILITY),
        (
            "abf_draws",
            "asset_backed_facility",
            vec![(
                s("draws"),
                json!([{"date": "2024-06-15", "amount": usd("5000000")}]),
            )],
            // 60-digit Decimal: abf_base + Q2 interest on 5M draw (91/360) minus
            // 30/360 commitment-fee reduction on 2024-07-15 (74,612,533.9260800116).
            PvReference::Usd(74_612_533.926_08),
        ),
        (
            "cb_base",
            "convertible_bond",
            vec![],
            PvReference::Usd(1_012.328_767_123_287_7),
        ),
        (
            "cb_zero",
            "convertible_bond",
            vec![(
                json!(["instrument", "spec", "cashflow_spec", "fixed", "rate"]),
                json!("0"),
            )],
            PvReference::Usd(1_000.0),
        ),
        (
            "cb_trigger",
            "convertible_bond",
            convertible_trigger(130.0),
            // Independent 275-step daily CRR rollback with B2 within eligible
            // nodes, zero rates, and exact July 1 and January 1 coupon dates.
            PvReference::Usd(1_079.189_832_069_951),
        ),
        (
            "cb_trigger_lo",
            "convertible_bond",
            convertible_trigger(110.0),
            // Same independent dated rollback with a 110% spot trigger.
            PvReference::Usd(1_109.643_366_489_766),
        ),
        (
            "cb_cp100",
            "convertible_bond",
            vec![
                (s("call_put"), Value::Null),
                (
                    s("conversion"),
                    json!({"anti_dilution": "none", "dilution_events": [], "dividend_adjustment": "none", "policy": "voluntary", "price": 1.0, "ratio": null}),
                ),
            ],
            // Black-Scholes plus the two scheduled coupons, with
            // USD 0.05 discretization tolerance for the 275-step CRR grid.
            PvReference::UsdTol(1_119.169_542_482_098, 0.05),
        ),
        (
            "cb_zero_cp",
            "convertible_bond",
            vec![
                (s("call_put"), Value::Null),
                (
                    json!(["instrument", "spec", "cashflow_spec", "fixed", "rate"]),
                    json!("0"),
                ),
                (
                    s("conversion"),
                    json!({"anti_dilution": "none", "dilution_events": [], "dividend_adjustment": "none", "policy": "voluntary", "price": 1.0, "ratio": null}),
                ),
            ],
            // Black-Scholes with USD 0.05 discretization tolerance for the
            // 200-step CRR grid; no cash coupons require extra nodes.
            PvReference::UsdTol(1_069.169_542_482_098, 0.05),
        ),
        ("sc_base", "structured_credit", vec![], SENIOR_NOTE),
        (
            "lre_base",
            "levered_real_estate_equity",
            vec![],
            PvReference::Usd(1_636_404.266_927_017_3),
        ),
    ]
}

/// Exercise every migrated case, including the facility draw and senior note.
#[test]
fn migrated_inputs_reprice_to_reference() {
    let cases = pricing_cases();
    for (name, ty, extra, expected) in checks() {
        expected.check(name, price_case(&cases, ty, &extra));
    }
}

#[test]
fn refined_convertible_spot_triggers_match_continuous_barrier_budgets() {
    use serde_json::json;

    // Keep the independent 800x800 Crank-Nicolson references and USD error
    // budgets. Resolve the 275-day horizon at one tenth of a day per step.
    let cases = pricing_cases();
    for (threshold_pct, name, expected) in [
        (
            130.0,
            "cb_trigger_continuous",
            PvReference::UsdTol(1_080.980_926_061_582, 1.50),
        ),
        (
            110.0,
            "cb_trigger_lo_continuous",
            PvReference::UsdTol(1_110.766_089_110_395, 1.00),
        ),
    ] {
        let mut extra = convertible_trigger(threshold_pct);
        extra.push((
            json!(["instrument", "spec", "instrument_pricing_overrides"]),
            json!({"model_config": {"tree_steps": 2750}}),
        ));
        expected.check(name, price_case(&cases, "convertible_bond", &extra));
    }
}

/// A make-whole call at USD-OIS + 50 bp on a 6% term loan is in the money on
/// the tree path (`hw1f_sigma = 0`) and reduces lender NPV by ~$100k relative to
/// `tl_base` (`loan_reference.py::loan("makewhole")`).
#[test]
fn term_loan_makewhole_prices_in_the_money_on_tree() {
    use serde_json::json;
    let mut tree_cases = pricing_cases();
    for case in tree_cases["cases"].as_array_mut().expect("cases array") {
        if case["type"] == "term_loan" {
            case["request"]["model"] = json!("tree");
        }
    }
    let s = |k: &str| json!(["instrument", "spec", k]);
    let base_pv = price_case(&pricing_cases(), "term_loan", &[]);
    let mw_pv = price_case(
        &tree_cases,
        "term_loan",
        &[
            (
                s("call_schedule"),
                json!({"calls": [{"date": "2026-01-01", "price_pct_of_par": 101.0, "call_type": {"make_whole": {"reference_curve_id": "USD-OIS", "spread_bp": 50.0}}}]}),
            ),
            (
                s("instrument_pricing_overrides"),
                json!({"model_config": {"hw1f_sigma": 0.0, "substeps_per_day": 1}}),
            ),
        ],
    );
    // Exact 2026-01-01 deterministic make-whole NPV is 1,028,563.91 USD;
    // 100-step tree call-boundary alignment adds ~2,015 USD.
    PvReference::UsdTol(1_028_563.905_256_067_9, 2_500.0).check("tl_makewhole", mw_pv);
    assert!(
        mw_pv.amount() < base_pv.amount() - 90_000.0,
        "in-the-money make-whole call ({mw_pv}) must sit well below tl_base ({base_pv})"
    );
}

/// DDTL `WithheldBp` emits a net `CFKind::Notional` draw (`-(1 - bp) * draw`)
/// with no separate OID fee, whereas `SeparateBp` emits a gross
/// `CFKind::Notional` draw (`-draw`) plus a separate `CFKind::Fee` (`+bp * draw`).
#[test]
fn term_loan_ddtl_oid_policies_distinguish_net_draw_from_gross_draw_plus_fee() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::dates::Date;
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
    use serde_json::json;
    use time::macros::date;

    let cases = pricing_cases();
    let case = cases["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|c| c["type"] == "term_loan")
        .expect("term_loan case");
    let (base_inst, market) = pricing_case_inputs(case);
    let as_of = Date::parse(
        case["request"]["asOf"].as_str().expect("asOf"),
        &time::format_description::well_known::Iso8601::DEFAULT,
    )
    .expect("asOf");
    let draw_date = date!(2024 - 06 - 03);
    let usd = |a: &str| json!({"amount": a, "currency": "USD"});

    let parse_with_ddtl = |ddtl: Value| -> TermLoan {
        let mut inst = base_inst.clone();
        inst["instrument"]["spec"]["ddtl"] = ddtl;
        serde_json::from_value(inst["instrument"]["spec"].clone()).expect("TermLoan spec")
    };

    let withheld = parse_with_ddtl(json!({
        "commitment": usd("12000000"),
        "availability_start": "2024-01-01",
        "availability_end": "2025-01-01",
        "draws": [{"date": "2024-06-03", "amount": usd("2000000")}],
        "commitment_steps": [{"date": "2024-09-03", "amount": usd("11000000"), "reduction_fee_bp": "0"}],
        "usage_fee_bp": "12.5",
        "commitment_fee_bp": "37.5",
        "fee_base": "undrawn",
        "oid_policy": {"withheld_bp": "150"}
    }));
    let separate = parse_with_ddtl(json!({
        "commitment": usd("12000000"),
        "availability_start": "2024-01-01",
        "availability_end": "2025-01-01",
        "draws": [{"date": "2024-06-03", "amount": usd("2000000")}],
        "commitment_steps": [],
        "usage_fee_bp": "25",
        "commitment_fee_bp": "50",
        "fee_base": "commitment_minus_outstanding",
        "oid_policy": {"separate_bp": "200"}
    }));

    let withheld_sched = withheld
        .cashflow_schedule(&market, as_of)
        .expect("withheld sched");
    let withheld_draws: Vec<f64> = withheld_sched
        .get_flows()
        .iter()
        .filter(|cf| cf.get_date() == draw_date && cf.get_kind() == CFKind::Notional)
        .map(|cf| cf.get_amount().amount())
        .collect();
    let withheld_fees: Vec<f64> = withheld_sched
        .get_flows()
        .iter()
        .filter(|cf| cf.get_date() == draw_date && cf.get_kind() == CFKind::Fee)
        .map(|cf| cf.get_amount().amount())
        .collect();
    assert_eq!(withheld_draws.len(), 1);
    assert!(
        (withheld_draws[0] + 1_970_000.0).abs() < 1e-6,
        "got {withheld_draws:?}"
    );
    assert!(
        withheld_fees.is_empty(),
        "WithheldBp must not emit separate Fee: {withheld_fees:?}"
    );

    let separate_sched = separate
        .cashflow_schedule(&market, as_of)
        .expect("separate sched");
    let separate_draws: Vec<f64> = separate_sched
        .get_flows()
        .iter()
        .filter(|cf| cf.get_date() == draw_date && cf.get_kind() == CFKind::Notional)
        .map(|cf| cf.get_amount().amount())
        .collect();
    let separate_fees: Vec<f64> = separate_sched
        .get_flows()
        .iter()
        .filter(|cf| cf.get_date() == draw_date && cf.get_kind() == CFKind::Fee)
        .map(|cf| cf.get_amount().amount())
        .collect();
    assert_eq!(separate_draws.len(), 1);
    assert!(
        (separate_draws[0] + 2_000_000.0).abs() < 1e-6,
        "got {separate_draws:?}"
    );
    assert_eq!(separate_fees.len(), 1);
    assert!(
        (separate_fees[0] - 40_000.0).abs() < 1e-6,
        "got {separate_fees:?}"
    );
}

/// The original contract used an ACT/360 projection clock. Declare its
/// independent market explicitly so the catalogue always stays on ACT/365F.
#[test]
fn revolver_with_act_360_projection_clock() {
    let cases = serde_json::json!({"cases": [{
        "type": "revolving_credit",
        "instrumentSource": {
            "path": "finstack-quant/valuations/tests/instruments/json_examples/revolving_credit.json",
            "pointer": []
        },
        "instrumentPatches": [],
        "marketSource": {
            "path": "finstack-quant/valuations/tests/fixtures/revolver_act360.json",
            "pointer": []
        },
        "marketPatches": [],
        "request": {"asOf":"2023-12-28", "model":"discounting"}
    }]});
    // Same facility schedule as above on a 4% ACT/360 forward curve.
    PvReference::Usd(1_712_991.612_191_917_4)
        .check("rc_base", price_case(&cases, "revolving_credit", &[]));
    PvReference::Usd(1_626_074.285_312_730_8).check(
        "rc_steps",
        price_case(&cases, "revolving_credit", &revolving_steps()),
    );
}

/// A 275 bp contractual margin has exactly the same price through the wire
/// vocabulary and the canonical Rust rate spec. Historical decimal PV strings
/// cannot certify a wire migration after projection arithmetic is corrected.
#[test]
fn floating_facility_wire_rate_matches_canonical_rate_spec() {
    use finstack_quant_cashflows::builder::FloatingRateSpec;
    use finstack_quant_cashflows::builder::RateSpec;
    use rust_decimal::Decimal;
    use serde_json::json;

    let canonical = RateSpec::Floating(FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: Some("USD-SOFR-3M".into()),
        spread_bp: Decimal::from(275),
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    });
    let wire = json!({
        "floating": {
            "index_id": "USD-SOFR-3M",
            "forward_curve_id": "USD-SOFR-3M",
            "spread_bp": "275",
            "gearing": "1",
            "gearing_includes_spread": true,
            "compounding": "simple",
            "reset_lag_days": 0
        }
    });
    let cases = pricing_cases();
    let path = json!(["instrument", "spec", "rate"]);
    let wire_pv = price_case(&cases, "asset_backed_facility", &[(path.clone(), wire)]);
    let canonical_pv = price_case(
        &cases,
        "asset_backed_facility",
        &[(
            path,
            serde_json::to_value(canonical).expect("canonical rate"),
        )],
    );
    assert_eq!(wire_pv, canonical_pv, "275 bp facility wire economics");
    // 60-digit Decimal facility schedule with T+2 SOFR value dates (75,554,080.1947023352).
    // The T+2 three-month index window is distinct from the note's ACT/360 period.
    PvReference::Usd(75_554_080.194_702_34).check("275 bp facility", wire_pv);
}

/// Serialize `instrument`, insert `retired` with `value` into the object at
/// `pointer` (JSON pointer, `""` for the root), and require a rejection that
/// names the retired key.
fn assert_rejects_at<T: serde::Serialize + serde::de::DeserializeOwned>(
    instrument: &T,
    pointer: &str,
    retired: &str,
    value: Value,
) {
    let mut json = serde_json::to_value(instrument).expect("serialize");
    json.pointer_mut(pointer)
        .and_then(Value::as_object_mut)
        .unwrap_or_else(|| panic!("{pointer} must be an object"))
        .insert(retired.to_string(), value);
    let err = serde_json::from_value::<T>(json)
        .err()
        .unwrap_or_else(|| panic!("retired key {retired} must be rejected"));
    assert!(err.to_string().contains(retired), "{retired}: {err}");
}

#[test]
// schema-rejection-test: RevolvingCredit `commitment_amount`, `drawn_amount`, `base_rate_spec`
fn retired_revolver_keys_are_rejected() {
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;
    use serde_json::json;
    let rc = RevolvingCredit::example().expect("revolver");
    let usd = json!({"amount": "1", "currency": "USD"});
    assert_rejects_at(&rc, "", "commitment_amount", usd.clone());
    assert_rejects_at(&rc, "", "drawn_amount", usd);
    assert_rejects_at(
        &rc,
        "",
        "base_rate_spec",
        json!({"fixed": {"rate": "0.05"}}),
    );
}

#[test]
// schema-rejection-test: CommitmentStep `fee_bp`, DdtlSpec `commitment_limit`
fn retired_commitment_keys_are_rejected() {
    use finstack_quant_valuations::instruments::fixed_income::loan_terms::CommitmentStep;
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
    use serde_json::json;
    let step =
        json!({"date": "2025-01-01", "amount": {"amount": "1", "currency": "USD"}, "fee_bp": 25.0});
    let err = serde_json::from_value::<CommitmentStep>(step).expect_err("fee_bp is retired");
    assert!(err.to_string().contains("fee_bp"), "{err}");
    let loan = TermLoan::example_floating_with_ddtl().expect("ddtl loan");
    assert_rejects_at(
        &loan,
        "/ddtl",
        "commitment_limit",
        json!({"amount": "1", "currency": "USD"}),
    );
}

#[test]
// schema-rejection-test: CashFlowMeta `facility_limit`, FeeBase::Undrawn `facility_limit`
fn retired_facility_limit_keys_are_rejected() {
    use finstack_quant_cashflows::builder::{CashFlowMeta, FeeBase};
    use serde_json::json;
    assert_rejects_at(
        &CashFlowMeta::new(finstack_quant_cashflows::builder::CashflowRepresentation::Contractual),
        "",
        "facility_limit",
        json!({"amount": "1", "currency": "USD"}),
    );
    let err = serde_json::from_value::<FeeBase>(
        json!({"undrawn": {"facility_limit": {"amount": "1", "currency": "USD"}}}),
    )
    .expect_err("facility_limit is retired");
    assert!(err.to_string().contains("facility_limit"), "{err}");
}

#[test]
// schema-rejection-test: RateSpec fixed `rate_bp`, TermLoan amortization `bp`, LoanCallType make_whole `treasury_spread_bp`
fn retired_term_loan_keys_are_rejected() {
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_valuations::instruments::fixed_income::term_loan::LoanCallType;
    use serde_json::json;
    let err = serde_json::from_value::<RateSpec>(json!({"fixed": {"rate_bp": 600}}))
        .expect_err("rate_bp is retired");
    assert!(err.to_string().contains("rate_bp"), "{err}");
    for (retired, old) in [
        (
            "percent_per_period",
            json!({"percent_per_period": {"bp": 250}}),
        ),
        (
            "percent_of_original_notional",
            json!({"percent_of_original_notional": {"bp": 100}}),
        ),
        (
            "linear",
            json!({"linear": {"start": "2025-01-01", "end": "2026-01-01"}}),
        ),
        ("custom", json!({"custom": []})),
        (
            "pct",
            json!({"percent_of_original_per_period": {"pct": 0.01}}),
        ),
        (
            "pct",
            json!({"percent_of_remaining_per_period": {"pct": 0.01}}),
        ),
        ("bp", json!({"percent_of_original_per_period": {"bp": 100}})),
    ] {
        let err = serde_json::from_value::<AmortizationSpec>(old)
            .expect_err("retired amortization spelling");
        assert!(err.to_string().contains(retired), "{retired}: {err}");
    }
    let err =
        serde_json::from_value::<LoanCallType>(json!({"make_whole": {"treasury_spread_bp": 50}}))
            .expect_err("treasury_spread_bp is retired");
    assert!(err.to_string().contains("treasury_spread_bp"), "{err}");
}

#[test]
// schema-rejection-test: AssetBackedFacility `unused_fee_bp`, `spread_bp`, `forward_curve_id`, `draw_schedule`; FacilityProjection `unused_fees`
fn retired_facility_keys_are_rejected() {
    use finstack_quant_valuations::instruments::fixed_income::asset_backed_facility::AssetBackedFacility;
    use serde_json::json;
    let abf = AssetBackedFacility::example().expect("abf");
    assert_rejects_at(&abf, "", "unused_fee_bp", json!(50.0));
    assert_rejects_at(&abf, "", "spread_bp", json!(600.0));
    assert_rejects_at(&abf, "", "forward_curve_id", json!("USD-SOFR-3M"));
    assert_rejects_at(&abf, "", "draw_schedule", json!([]));
    let err = serde_json::from_value::<
        finstack_quant_valuations::instruments::fixed_income::asset_backed_facility::FacilityProjection,
    >(json!({"unused_fees": []}))
    .expect_err("unused_fees is retired");
    assert!(err.to_string().contains("unused_fees"), "{err}");
}

#[test]
// schema-rejection-test: UtilizationProcess mean_reverting `target_rate`, `speed`, `volatility`
fn retired_utilization_keys_are_rejected() {
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::UtilizationProcess;
    use serde_json::json;
    for retired in ["target_rate", "speed", "volatility"] {
        let mut process = json!({"mean_reverting": {"theta": 0.5, "kappa": 1.0, "sigma": 0.1}});
        process["mean_reverting"][retired] = json!(0.5);
        let err = serde_json::from_value::<UtilizationProcess>(process)
            .expect_err("retired utilization key");
        assert!(err.to_string().contains(retired), "{retired}: {err}");
    }
}

#[test]
// schema-rejection-test: ConvertibleBond `fixed_coupon`, `floating_coupon`; ConversionEvent price_trigger `threshold`, `lookback_days`
fn retired_convertible_keys_are_rejected() {
    use finstack_quant_valuations::instruments::fixed_income::ConversionEvent;
    use finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleBond;
    use serde_json::json;
    let cb = ConvertibleBond::example().expect("convertible");
    assert_rejects_at(&cb, "", "fixed_coupon", Value::Null);
    assert_rejects_at(&cb, "", "floating_coupon", Value::Null);
    for retired in ["threshold", "lookback_days"] {
        let mut event = json!({"price_trigger": {"threshold_pct": 130.0, "observation_days": 30, "required_days_above": 20}});
        event["price_trigger"][retired] = json!(20);
        let err =
            serde_json::from_value::<ConversionEvent>(event).expect_err("retired trigger key");
        assert!(err.to_string().contains(retired), "{retired}: {err}");
    }
}

/// `reduction_fee_bp` and the facility `commitment_fee_bp` default to zero
/// when omitted, as the retired `fee_bp` / `unused_fee_bp` did.
#[test]
fn omitted_contractual_fees_default_to_zero() {
    use finstack_quant_valuations::instruments::fixed_income::asset_backed_facility::AssetBackedFacility;
    use finstack_quant_valuations::instruments::fixed_income::loan_terms::CommitmentStep;
    use serde_json::json;
    let step: CommitmentStep = serde_json::from_value(
        json!({"date": "2025-01-01", "amount": {"amount": "1", "currency": "USD"}}),
    )
    .expect("reduction_fee_bp is optional");
    assert!(step.reduction_fee_bp.is_zero());
    let mut abf =
        serde_json::to_value(AssetBackedFacility::example().expect("abf")).expect("serialize");
    abf.as_object_mut()
        .expect("object")
        .remove("commitment_fee_bp");
    let abf: AssetBackedFacility =
        serde_json::from_value(abf).expect("commitment_fee_bp is optional");
    assert!(abf.commitment_fee_bp.is_zero());
}

/// The reference cases' hazard curves are calibrated from par CDS quotes, so
/// quote-space credit risk replays them. A curve rebuilt directly from hazard
/// rates would turn every one of these into an error.
#[test]
fn shared_market_hazard_curves_replay_their_quotes() {
    let cases = pricing_cases();
    for ty in [
        "credit_default_swap",
        "cds_index",
        "cds_option",
        "cds_tranche",
    ] {
        let case = cases["cases"]
            .as_array()
            .expect("cases")
            .iter()
            .find(|c| c["type"] == ty)
            .unwrap_or_else(|| panic!("no pricing case for {ty}"));
        let (instrument, market) = pricing_case_inputs(case);
        let parsed = parse_boxed_instrument_from_json(&instrument.to_string(), None, None)
            .unwrap_or_else(|e| panic!("{ty}: {e}"));
        let request = &case["request"];
        for metric in ["cs01", "bucketed_cs01", "recovery01"] {
            let result = price_instrument(
                &parsed,
                &market,
                request["asOf"].as_str().expect("asOf"),
                request["model"].as_str().expect("model"),
                &[metric.to_string()],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .unwrap_or_else(|e| panic!("{ty} {metric}: {e}"));
            let values: Vec<f64> = result
                .get_measures()
                .iter()
                .filter(|(id, _)| id.as_str().starts_with(metric))
                .map(|(_, value)| *value)
                .collect();
            // A pillar past the trade's maturity carries no risk, so a
            // bucket may be zero; the measure as a whole may not.
            assert!(
                values.iter().all(|v| v.is_finite()) && values.iter().any(|v| *v != 0.0),
                "{ty} {metric}: {values:?}"
            );
        }
    }
}
