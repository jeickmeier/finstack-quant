//! Offline numerical regression evidence for frozen tranche cases.
//!
//! The ignored regression reads sealed independent references and validates the
//! selected pricing implementation. Current diagnostics are separate from the
//! immutable historical benchmark evidence.

use super::CdsTranchePricer;
use super::pool::{PoolKind, PoolPayoff};
use super::pricer::PoolExposure;
use crate::cds_tranche::CdsTranche;
use finstack_quant_core::canonical::content_hash;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_models::correlation::{ConditionalDefault, CopulaSpec};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const INPUT_FIXTURE: &str = "valuation_b4_tranches.json";
const REFERENCE_FIXTURE: &str = "valuation_b4_tranche_reference.json";
const DAILY_REFERENCE: &str = include_str!("../fixtures/tranche_daily_reference.json");
const GAUSSIAN_CAP_BUDGET: f64 = 2e-10;
const SENIOR_EQUAL: &str = "cds_tranche_p5_controls/gaussian_equal_exposure_125_40_80";
const SENIOR_FULL_VISITS: u64 = 200_000_000_000;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FrozenInputs {
    schema_version: u32,
    source_revision: String,
    markets: BTreeMap<String, MarketContext>,
    cases: Vec<FrozenCase>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FrozenCase {
    id: String,
    aliases: Vec<String>,
    market_id: String,
    instrument: CdsTranche,
    as_of: Date,
    copula: CopulaSpec,
    correlation_bumps: bool,
    expect_loss: bool,
    expect_writedown: bool,
}

// Gaussian diagnostic probes, independent of the production quadrature.
// The two historical Student-t portfolios fail qualification before projection.
const GAUSSIAN_PROBES: [[f64; 1]; 9] = [
    [-9.0],
    [-6.0],
    [-3.0],
    [-1.0],
    [0.0],
    [1.0],
    [3.0],
    [6.0],
    [9.0],
];

struct Cap {
    label: &'static str,
    strike: f64,
    correlation: f64,
    exposure: PoolExposure,
}

fn caps(
    [loss_a, recovery_a, loss_d, recovery_d]: [f64; 4],
    [attach, detach]: [f64; 2],
) -> [Cap; 4] {
    // The frozen B4 matrices use flat base correlation, including parallel
    // risk bumps. Do not silently treat a future skew as one shared node PMF.
    assert_eq!(attach.to_bits(), detach.to_bits());
    [
        Cap {
            label: "loss_attach",
            strike: loss_a,
            correlation: attach,
            exposure: PoolExposure::Loss,
        },
        Cap {
            label: "recovery_attach",
            strike: recovery_a,
            correlation: attach,
            exposure: PoolExposure::Recovery,
        },
        Cap {
            label: "loss_detach",
            strike: loss_d,
            correlation: detach,
            exposure: PoolExposure::Loss,
        },
        Cap {
            label: "recovery_detach",
            strike: recovery_d,
            correlation: detach,
            exposure: PoolExposure::Recovery,
        },
    ]
}

/// Exercise the production conditional distribution at the frozen factor
/// node without selecting or integrating any unconditional copula.
fn conditional_cap_values(
    pricer: &CdsTranchePricer,
    pool: &PoolKind,
    node: &ConditionalDefault,
    caps: &[Cap; 4],
) -> [f64; 4] {
    std::array::from_fn(|i| {
        let cap = &caps[i];
        let strike = cap.strike;
        match pool {
            PoolKind::Homogeneous(pool) => pricer.conditional_pool_expectation(
                pool.count,
                PoolPayoff::Cap(strike),
                pricer
                    .conditional_pd(node, pool.marginal)
                    .expect("conditional PD"),
                pool.amount(cap.exposure),
            ),
            PoolKind::Heterogeneous(pool) => pool.with_conditional_payoff(
                pricer,
                PoolPayoff::Cap(strike),
                cap.exposure,
                |payoff| payoff(node),
            ),
        }
        .expect("conditional cap at a frozen node")
    })
}

fn scenario_market(case: &FrozenCase, market: &MarketContext, bump: f64) -> MarketContext {
    if bump == 0.0 {
        return market.clone();
    }
    let original = market
        .get_credit_index(&case.instrument.credit_index_id)
        .expect("index");
    let curve = original
        .base_correlation_curve()
        .apply_bucket_bump(None, bump)
        .expect("parallel correlation bump");
    market.clone().insert(curve).expect("bumped market")
}

fn scenario_record(case: &FrozenCase, market: &MarketContext, name: &str, bump: f64) -> Value {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut pricer = CdsTranchePricer::with_copula(case.copula.clone()).expect("frozen copula");
    pricer.conditional_pd_calls = Some(Arc::clone(&calls));
    let market = scenario_market(case, market, bump);
    // The 125 distinct issuer transitions exceed the historical aggregate
    // visit budget. Keep its original rejection as a separate regression
    // and identify the full-price resource envelope in the evidence.
    let mut priced = case.instrument.clone();
    if case.id == SENIOR_EQUAL {
        assert_eq!(priced.settlement.limits.max_state_visits, 20_000_000_000);
        priced.settlement.limits.max_state_visits = SENIOR_FULL_VISITS;
    }
    let tranche = &priced;
    if matches!(case.copula, CopulaSpec::StudentT { .. }) {
        // These two frozen df=6 portfolios used the original fixed 20x20
        // product rule. Its sealed prices fail the independent marginal test.
        let error = pricer
            .price_tranche(tranche, &market, case.as_of)
            .expect_err("the historical Student-t fixture must fail financial qualification");
        assert!(
            error.to_string().contains("marginal quadrature unresolved"),
            "{}: {error}",
            case.id
        );
        return json!({"name": name, "qualification_error": error.to_string()});
    }
    assert!(
        tranche.upfront.is_none(),
        "frozen B4 tranche inputs have no upfront"
    );
    assert!(
        tranche.credit_events.is_empty(),
        "frozen B4 tranche inputs are unseasoned"
    );
    let projection = pricer
        .prepare_projection_inputs(tranche, &market, case.as_of)
        .expect("actual projected periods");
    assert_eq!(projection.days.len(), 1_825);
    let mut observed = Vec::new();
    let mut previous = calls.load(Ordering::Relaxed);
    let el_wd = projection
        .losses
        .evaluate_with_caps(
            &pricer,
            projection.index.base_correlation_curve(),
            |strikes, inputs, effective, values| {
                let total = calls.load(Ordering::Relaxed);
                observed.push((strikes, inputs, effective, values, total - previous));
                previous = total;
            },
        )
        .unwrap_or_else(|error| panic!("{} {name} projected EL/WD curve: {error}", case.id));
    assert_eq!(observed.len(), projection.days.len());
    let projection_conditional_pd_calls = calls.swap(0, Ordering::Relaxed);
    let periods = projection.periods;
    assert_eq!(projection.days.len(), el_wd.len());
    assert!(!periods.is_empty());
    assert!(
        periods
            .windows(2)
            .all(|pair| pair[0].get_accrual_end() <= pair[1].get_accrual_end())
    );
    if case.expect_loss {
        assert!(
            el_wd.iter().any(|point| point.el_fraction > 0.0),
            "{} has no expected loss",
            case.id
        );
    }
    if case.expect_writedown {
        assert!(
            el_wd.iter().any(|point| point.wd_fraction > 0.0),
            "{} has no recovery writedown",
            case.id
        );
    }
    for point in &el_wd {
        assert!(point.el_fraction >= 0.0 && point.wd_fraction >= 0.0);
        assert!(point.el_fraction <= 1.0 && point.wd_fraction <= 1.0);
        // Loss and recovery writedown consume the same tranche notional, so
        // their fractions cannot jointly exceed it.
        assert!(
            point.el_fraction + point.wd_fraction <= 1.0 + 1e-12,
            "{}: el {} + wd {} exceeds the tranche notional",
            case.id,
            point.el_fraction,
            point.wd_fraction
        );
    }
    assert!(
        el_wd
            .windows(2)
            .all(|pair| pair[1].el_fraction >= pair[0].el_fraction - 1e-12
                && pair[1].wd_fraction >= pair[0].wd_fraction - 1e-12)
    );
    assert!(matches!(case.copula, CopulaSpec::Gaussian));
    let discount = market
        .get_discount(&tranche.discount_curve_id)
        .expect("discount curve");
    // The independent cap and conditional panels name civil closes.
    // Keep these observations even when a coupon rolls over a weekend.
    let daily: Value = serde_json::from_str(DAILY_REFERENCE).expect("daily reference");
    let probes = array(&daily["periods"]);
    assert_eq!(periods.len(), probes.len());
    let records: Vec<_> = periods.iter().zip(probes).map(|(period, probe)| {
        let close: Date = serde_json::from_value(probe["credit_close"].clone()).expect("credit close");
        let i = projection.days.binary_search_by_key(&close, |day| day.date).expect("historical credit close");
        let point=&el_wd[i];
        let payment_index=projection.days.binary_search_by_key(&period.get_payment_date(), |day|day.date).expect("coupon payment close");
        let paid=&el_wd[payment_index];
        let default_date = projection.days[i].payment;
        assert_eq!(default_date,close);
        assert_eq!(json!(period.get_accrual_start()), probe["accrual_start"]);
        assert_eq!(json!(period.get_accrual_end()), probe["accrual_end"]);
        assert_eq!(json!(period.get_payment_date()), probe["payment_date"]);
        let dpay = discount.df_between_dates(case.as_of, period.get_payment_date()).expect("payment DF");
        let ddef = discount.df_between_dates(case.as_of, default_date).expect("default DF");
        let prepared = &projection.losses.pools[i];
        let marginals = match &prepared.kind {
            PoolKind::Homogeneous(pool) => vec![pool.marginal;pool.count],
            PoolKind::Heterogeneous(pool) => pool.marginals.clone(),
        };
        let definitions = caps(observed[i].0, observed[i].1);
        let (_, _, [attach, detach], paired_caps, paired_conditional_pd_calls) = observed[i];
        assert_eq!(attach.to_bits(), detach.to_bits());
        let raw_caps: Vec<_> = definitions.iter().enumerate().map(|(i, cap)| {
            calls.store(0, Ordering::Relaxed);
            let scalar_actual = prepared.expectation(&pricer, PoolPayoff::Cap(cap.strike), attach, cap.exposure)
                .expect("scalar raw capped expectation");
            let pd_calls = calls.swap(0, Ordering::Relaxed);
            json!({
                "label": cap.label, "cap": cap.strike,
                "correlation_input": cap.correlation,
                "correlation_effective": attach,
                "exposure": if cap.exposure == PoolExposure::Loss { "loss" } else { "recovery" },
                "actual": paired_caps[i], "scalar_actual": scalar_actual,
                "counted_operation": "scalar_cap", "conditional_pd_calls": pd_calls,
            })
        }).collect();
        let law = pricer.copula_spec.prepare(attach).expect("conditioning law");
        let node_records: Vec<_> = GAUSSIAN_PROBES.iter().map(|factors| {
            let node=law.condition(factors).expect("fixed conditional factor");
            let probabilities:Vec<_> = marginals.iter().map(|m|pricer.conditional_pd(&node,*m).expect("conditional PD")).collect();
            let actual_caps=conditional_cap_values(&pricer,&prepared.kind,&node,&definitions);
            let conditioning_hash = content_hash(&json!({
                "probability_bits": probabilities.iter().map(|p| p.to_bits()).collect::<Vec<_>>(),
                "factor_bits": factors.iter().map(|f| f.to_bits()).collect::<Vec<_>>(),
                "weight_bits": null,
            })).expect("conditioning hash");
            json!({"factors": factors, "weight": null, "conditioning_hash": conditioning_hash, "conditional_probabilities": probabilities, "actual_caps": actual_caps})
        }).collect();
        json!({
            "accrual_start": period.get_accrual_start(), "accrual_end": period.get_accrual_end(),
            "payment_date": period.get_payment_date(), "known": false,
            "credit_close": close, "default_date": default_date,
            "accrual": period.get_accrual_year_fraction(),
            "discount_payment": dpay, "discount_default": ddef,
            "el": point.el_fraction, "wd": point.wd_fraction,
            "payment_close": [paid.el_fraction, paid.wd_fraction],

            "paired_conditional_pd_calls": paired_conditional_pd_calls,
            "raw_caps": raw_caps, "nodes": node_records,
        })
    }).collect();
    let actual_pv = pricer
        .price_tranche(tranche, &market, case.as_of)
        .unwrap_or_else(|error| panic!("{} {name} diagnostic PV: {error}", case.id))
        .amount();
    json!({
        "name": name, "correlation_bump": bump, "upfront_settlement": tranche.upfront.map(|(date, _)| date),
        "actual_pv": actual_pv,
        "projection_limits": tranche.settlement.limits,
        "projection_conditional_pd_calls": projection_conditional_pd_calls,
        "periods": records,
    })
}

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn expected_aliases() -> BTreeSet<String> {
    let mut expected: BTreeSet<_> = [
        "cds_tranche_npv/equity_0_3",
        "cds_tranche_npv/junior_mezz_3_7",
        "cds_tranche_npv/senior_mezz_7_10",
        "cds_tranche_npv/senior_10_15",
        "cds_tranche_cs01/cs01",
        "cds_tranche_correlation_delta/correlation_delta",
        "cds_tranche_jump_to_default/jump_to_default",
        "cds_tranche_par_spread/par_spread",
        "cds_tranche_all_metrics/all_metrics",
        "cds_tranche_student_t_npv/junior_mezz_3_7_df6",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    for names in [10, 16, 17, 18, 50, 125] {
        expected.insert(format!("cds_tranche_heterogeneous/npv_hetero/{names}"));
    }
    for names in [18, 125] {
        expected.insert(format!(
            "cds_tranche_heterogeneous/correlation_delta/{names}"
        ));
    }
    for name in [
        "gaussian_heterogeneous_four_3_7",
        "gaussian_concentrated_50_3_7",
        "gaussian_recovery_dispersion_50_3_7",
        "gaussian_equal_exposure_125_40_80",
        "gaussian_homogeneous_125_40_80",
        "gaussian_homogeneous_125_60_100",
        "student_t_equal_exposure_50_3_7_df6",
    ] {
        expected.insert(format!("cds_tranche_p5_controls/{name}"));
    }
    expected
}

fn read_inputs() -> FrozenInputs {
    let bytes = std::fs::read(fixture_path(INPUT_FIXTURE))
        .expect("root must first freeze the B4 captured input fixture");
    let inputs: FrozenInputs = serde_json::from_slice(&bytes).expect("frozen B4 inputs");
    assert_eq!(inputs.schema_version, 1);
    let aliases: BTreeSet<_> = inputs
        .cases
        .iter()
        .flat_map(|case| case.aliases.iter().cloned())
        .collect();
    assert_eq!(
        aliases,
        expected_aliases(),
        "all 25 frozen case IDs are required"
    );
    assert_eq!(
        inputs
            .cases
            .iter()
            .map(|case| case.aliases.len())
            .sum::<usize>(),
        25,
        "case aliases must not overlap"
    );
    let ids: BTreeSet<_> = inputs.cases.iter().map(|case| &case.id).collect();
    assert_eq!(ids.len(), inputs.cases.len());
    assert!(inputs.cases.iter().all(|case| !case.aliases.is_empty()));
    for case in &inputs.cases {
        let needs_bumps = case.aliases.iter().any(|id| {
            id.contains("/correlation_delta") || id == "cds_tranche_all_metrics/all_metrics"
        });
        assert_eq!(
            case.correlation_bumps, needs_bumps,
            "risk scenario coverage changed"
        );
    }
    inputs
}

fn diagnostics(inputs: &FrozenInputs) -> Value {
    let records: Vec<_> = inputs.cases.iter().map(|case| {
        let market = inputs.markets.get(&case.market_id).expect("frozen market ID");
        let mut scenarios = vec![scenario_record(case, market, "base", 0.0)];
        if case.correlation_bumps {
            scenarios.push(scenario_record(case, market, "correlation_up", 0.01));
            scenarios.push(scenario_record(case, market, "correlation_down", -0.01));
        }
        json!({
            "id": case.id, "aliases": case.aliases, "copula": case.copula,
            "fixture_hash": content_hash(&json!({"instrument": case.instrument, "market": market, "as_of": case.as_of, "copula": case.copula})).expect("fixture hash"),
            "scenarios": scenarios,
        })
    }).collect();
    json!({
        "schema_version": 1,
        "target": format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
        "input_hash": content_hash(inputs).expect("input hash"),
        "cases": records
    })
}

fn array(value: &Value) -> &[Value] {
    value.as_array().expect("reference array")
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .filter(|number| number.is_finite())
        .expect("finite reference number")
}

// Pools whose names fall into a few exact exposure increments take the exact
// grouped-count distribution added 2026-12-17 instead of the 0.001 grid, so
// their `baseline_*_bits` in the sealed archive no longer describe production.
// Those archive bits await a reseal. Until then these cases are held only to
// the independent reference gates, never to a tolerance against the archive.
const ARCHIVE_BITS_AWAIT_RESEAL: [&str; 2] = [
    "cds_tranche_p5_controls/gaussian_concentrated_50_3_7",
    "cds_tranche_p5_controls/gaussian_recovery_dispersion_50_3_7",
];

fn write_checked_evidence(diagnostics: Value) {
    let mut evidence = json!({
        "evidence_schema_version": 2,
        "numerical_checks_passed": true,
        "field_conventions": {
            "conditional_pd_calls": "Measured wrapper calls for the separately named scalar-cap, paired-cap or projection diagnostic invocation; not total pricing work.",
        },
    });
    evidence["diagnostics"] = diagnostics;
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../target/valuation-benchmarks")
        .join("current");
    std::fs::create_dir_all(&directory).expect("current evidence directory");
    let path = directory.join("tranche-checked-diagnostics.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&evidence).expect("checked evidence JSON"),
    )
    .expect("checked current evidence export");
    eprintln!("P5 checked tranche diagnostics: {}", path.display());
}

fn frozen_case(id: &str) -> (FrozenCase, MarketContext) {
    let mut inputs = read_inputs();
    let case = inputs
        .cases
        .into_iter()
        .find(|case| case.id == id)
        .expect("sealed tranche market");
    let market = inputs
        .markets
        .remove(&case.market_id)
        .expect("frozen market");
    assert_eq!(
        case.instrument.settlement.limits.max_state_visits,
        20_000_000_000
    );
    (case, market)
}

fn check_daily_projection(case: &FrozenCase, market: &MarketContext, pv_error_bound: f64) {
    let projection = CdsTranchePricer::for_tranche(&case.instrument, market)
        .expect("qualified pricing law")
        .project(&case.instrument, market, case.as_of)
        .expect("all civil closes within the stated work limits");
    assert_eq!(projection.work.closes, 1_825);
    assert_eq!(projection.limits, case.instrument.settlement.limits);
    assert!((1..=projection.limits.max_state_visits).contains(&projection.work.state_visits));
    eprintln!("{}: work {:?}", case.id, projection.work);

    // Independent daily generating-polynomial reference, using the same
    // sealed PV error bound as the complete offline regression below.
    let daily: Value = serde_json::from_str(DAILY_REFERENCE).expect("daily reference");
    let expected = number(&daily["cases"][case.id.as_str()]["base"]["pv"]);
    let error =
        (projection.pv.amount() - expected).abs() + number(&daily["reference_pv_uncertainty"]);
    assert!(error <= pv_error_bound, "{} PV error {error:e}", case.id);
}

#[test]
fn grouped_counts_recovery_dispersion_prices_within_original_budget() {
    let (case, market) = frozen_case("cds_tranche_p5_controls/gaussian_recovery_dispersion_50_3_7");
    check_daily_projection(&case, &market, 3.805_387_582_152_677_3);
}

#[test]
fn paired_caps_equal_exposure_prices_within_original_budget() {
    let (case, market) = frozen_case("cds_tranche_heterogeneous/correlation_delta/125");
    check_daily_projection(&case, &market, 3.805_387_582_152_677_3);
}

#[test]
fn equal_exposure_senior_band_rejects_exhausted_original_budget() {
    let (case, market) = frozen_case(SENIOR_EQUAL);
    let error = CdsTranchePricer::for_tranche(&case.instrument, &market)
        .expect("qualified pricing law")
        .project(&case.instrument, &market, case.as_of)
        .expect_err("distinct issuer transitions exceed the aggregate visit limit");
    assert!(
        matches!(error, finstack_quant_core::Error::Validation(ref message) if message == "aggregate tranche state budget exhausted"),
        "{error}"
    );
}

#[test]
#[ignore = "full 125-name daily projection with a separately budgeted 200 billion state visits"]
fn equal_exposure_senior_band_full_daily_projection() {
    let (mut case, market) = frozen_case(SENIOR_EQUAL);
    case.instrument.settlement.limits.max_state_visits = SENIOR_FULL_VISITS;
    check_daily_projection(&case, &market, 0.380_647_087_448_275_36);
}

#[test]
#[ignore = "offline numerical regression against sealed independent tranche references"]
fn tranche_check_exact_reference() {
    let replay: Value = serde_json::from_str(include_str!("../fixtures/tranche_replay_c2.json"))
        .expect("platform replay panel");
    let archive =
        std::fs::read_to_string(fixture_path(REFERENCE_FIXTURE)).expect("sealed B4 archive");
    assert_eq!(
        content_hash(&archive).expect("archive digest"),
        replay["archive_text_hash"]
    );
    let reference: Value = serde_json::from_str(&archive).expect("reference fixture");
    assert_eq!(reference["provenance"]["exact_target"], replay["target"]);
    let scenarios = replay["scenarios"].as_object().expect("scenario digests");
    assert_eq!(scenarios.len(), 22);
    let mut node_count = 0;
    let mut cap_bits_count = 0;
    let inputs = read_inputs();
    let supplement: Value = serde_json::from_str(include_str!(
        "../fixtures/tranche_recovery_dispersion_reference.json"
    ))
    .expect("independent recovery-dispersion oracle");
    let actual = diagnostics(&inputs);
    let reference_target = reference["provenance"]["exact_target"]
        .as_str()
        .expect("reference target");
    let exact_target_matches = actual["target"].as_str() == Some(reference_target);
    if !exact_target_matches {
        eprintln!(
            "Skipping target-specific bitwise tranche pins: reference target {reference_target}, current target {}",
            actual["target"].as_str().expect("diagnostic target")
        );
    }
    assert_eq!(reference["schema_version"], json!(1));
    let daily: Value = serde_json::from_str(DAILY_REFERENCE).expect("daily reference");
    // The new settlement and accrual inputs supersede the historical
    // schema. Seal the complete input file including all market data.
    let source = std::fs::read_to_string(fixture_path(INPUT_FIXTURE)).expect("frozen inputs");
    assert_eq!(
        content_hash(&source).expect("input digest"),
        daily["input_text_hash"]
    );
    assert_eq!(
        array(&actual["cases"]).len(),
        array(&reference["cases"]).len()
    );
    for (case, pin) in array(&actual["cases"])
        .iter()
        .zip(array(&reference["cases"]))
    {
        assert_eq!(case["id"], pin["id"]);
        assert_eq!(case["aliases"], pin["aliases"]);
        let student = case["copula"]["type"] == json!("student_t");
        assert_eq!(
            array(&case["scenarios"]).len(),
            array(&pin["scenarios"]).len()
        );
        for (scenario, expected) in array(&case["scenarios"])
            .iter()
            .zip(array(&pin["scenarios"]))
        {
            assert_eq!(scenario["name"], expected["name"]);
            if student {
                assert!(
                    scenario["qualification_error"]
                        .as_str()
                        .is_some_and(|error| error.contains("marginal quadrature unresolved"))
                );
                assert!(expected["expected_pv"].is_number(), "sealed historical PV");
                continue;
            }
            // Only one archived pool lacks a numerical reference. Its
            // independently integrated values are stored separately, retaining
            // the original dates, hashes and bounds in the sealed file.
            let reference = if case["id"] == supplement["id"] {
                assert_eq!(scenario["name"], supplement["name"]);
                assert_eq!(expected["exact_reference_available"], false);
                &supplement
            } else {
                assert_eq!(expected["exact_reference_available"], true);
                expected
            };
            assert_eq!(
                array(&reference["periods"]).len(),
                array(&expected["periods"]).len()
            );
            assert_eq!(
                array(&scenario["periods"]).len(),
                array(&expected["periods"]).len()
            );
            // Keep the original policy for each period. The approved c2
            // panel seals the current conditioning and exact count bits
            // separately from the historical financial references.
            let mut probes = Vec::new();
            for ((period, archived), reference_period) in array(&scenario["periods"])
                .iter()
                .zip(array(&expected["periods"]))
                .zip(array(&reference["periods"]))
            {
                assert_eq!(period["credit_close"], archived["accrual_end"]);
                assert_eq!(period["credit_close"], reference_period["accrual_end"]);
                assert_eq!(period["payment_date"], reference_period["payment_date"]);
                // The archive marks the two grid pools that now use grouped
                // counts with its own policy; every other archived kernel
                // either changed before the seal or is pinned bit for bit.
                let awaits_reseal = ARCHIVE_BITS_AWAIT_RESEAL
                    .contains(&case["id"].as_str().expect("frozen case ID"));
                assert_eq!(
                    awaits_reseal,
                    archived["candidate_policy"] == "same_build_baseline_bits"
                );
                let unchanged_count_kernel =
                    archived["candidate_policy"] == "same_build_bits_and_exact_reference";
                assert_eq!(
                    GAUSSIAN_CAP_BUDGET,
                    number(&archived["candidate_raw_cap_tolerance"])
                );
                assert_eq!(array(&period["raw_caps"]).len(), 4);
                assert_eq!(array(&reference_period["raw_caps"]).len(), 4);
                for (cap, cap_pin) in array(&period["raw_caps"])
                    .iter()
                    .zip(array(&reference_period["raw_caps"]))
                {
                    let value = number(&cap["actual"]);
                    {
                        let uncertainty = number(&cap_pin["uncertainty"]);
                        for (operation, amount) in [
                            ("projection pair", value),
                            ("scalar", number(&cap["scalar_actual"])),
                        ] {
                            let error = (amount - number(&cap_pin["expected"])).abs() + uncertainty;
                            assert!(
                                error < GAUSSIAN_CAP_BUDGET,
                                "{} {} {} {operation} raw-cap error {error:e}",
                                case["id"],
                                scenario["name"],
                                cap["label"]
                            );
                        }
                    }
                }
                assert_eq!(
                    array(&period["nodes"]).len(),
                    array(&reference_period["conditional"]).len()
                );
                assert_eq!(
                    archived["conditional_node_policy"],
                    json!("gaussian_diagnostic_probes")
                );
                assert_eq!(
                    array(&archived["conditional"]).len(),
                    array(&period["nodes"]).len()
                );
                for (node, node_pin) in array(&period["nodes"])
                    .iter()
                    .zip(array(&reference_period["conditional"]))
                {
                    assert_eq!(array(&node["actual_caps"]).len(), 4);
                    {
                        assert!(node_pin.get("candidate_node_tolerance").is_none());
                        for i in 0..4 {
                            let uncertainty = number(&node_pin["uncertainties"][i]);
                            assert!(uncertainty <= 1e-13);
                            // Conditional caps use the same absolute pool-fraction
                            // budget as their sealed Gaussian raw caps. Charge
                            // the independent reference uncertainty against it.
                            let observed = number(&node["actual_caps"][i]);
                            let target = number(&node_pin["expected_caps"][i]);
                            let limit = GAUSSIAN_CAP_BUDGET;
                            assert!(
                                (observed - target).abs() + uncertainty <= limit,
                                "{} {} {:?} cap {i}: {observed} vs {target}, tolerance {limit}",
                                case["id"],
                                period["accrual_end"],
                                node["factors"]
                            );
                        }
                    }
                    let cap_bits: Vec<_> = if unchanged_count_kernel {
                        array(&node["actual_caps"])
                            .iter()
                            .map(|v| number(v).to_bits())
                            .collect()
                    } else {
                        Vec::new()
                    };
                    cap_bits_count += cap_bits.len();
                    probes.push((
                        node["conditioning_hash"].as_str().expect("probe hash"),
                        cap_bits,
                    ));
                }
                {
                    for (actual_key, expected_key) in [("el", "expected_el"), ("wd", "expected_wd")]
                    {
                        assert!(
                            (number(&period[actual_key]) - number(&reference_period[expected_key]))
                                .abs()
                                + number(&reference_period["component_reference_uncertainty"])
                                <= number(&expected["period_error_bound"])
                        );
                    }
                }
            }
            assert_eq!(probes.len(), 189);
            node_count += probes.len();
            let key = format!(
                "{}/{}",
                case["id"].as_str().expect("case ID"),
                scenario["name"].as_str().expect("scenario")
            );
            let digest = scenarios.get(&key).expect("missing Gaussian scenario");
            if exact_target_matches {
                assert_eq!(
                    content_hash(&probes).expect("probe digest"),
                    *digest,
                    "{key} conditional replay"
                );
            }
            let daily_mark = &daily["cases"][case["id"].as_str().expect("case ID")]
                [scenario["name"].as_str().expect("scenario name")];
            // The open Legendre integrator supersedes the old
            // Lobatto/Simpson bits. In addition to all historical cap
            // probes, compare erosion at the actual payment closes.
            let paid = array(&daily_mark["payment_closes"]);
            assert_eq!(paid.len(), array(&scenario["periods"]).len());
            for (period, target) in array(&scenario["periods"]).iter().zip(paid) {
                for axis in [0, 1] {
                    let value = number(&period["payment_close"][axis]);
                    let reference = number(&target[axis]);
                    assert!(
                        (value - reference).abs() + number(&daily["close_uncertainty"])
                            <= number(&expected["period_error_bound"]),
                        "{} {} payment {} axis {axis}: {value} vs {reference}",
                        case["id"],
                        scenario["name"],
                        period["payment_date"]
                    );
                }
            }
            let error = (number(&scenario["actual_pv"]) - number(&daily_mark["pv"])).abs()
                + number(&daily["reference_pv_uncertainty"]);
            assert!(
                error <= number(&expected["pv_error_bound"]),
                "{} {} daily PV error {error:e}",
                case["id"],
                scenario["name"]
            );
        }
    }

    assert_eq!(node_count, 4_158);
    assert_eq!(cap_bits_count, 6_804);

    // USD per 1% correlation change from the independent daily PV
    // pairs. Retain the original bounds after reference uncertainty.
    let references = [
        (
            "cds_tranche_all_metrics/all_metrics",
            3.804_928_352_561_575_4,
        ),
        (
            "cds_tranche_heterogeneous/correlation_delta/125",
            3.804_936_438_077_907_4,
        ),
        (
            "cds_tranche_heterogeneous/correlation_delta/18",
            3.805_362_599_892_897_7,
        ),
    ];
    assert_eq!(
        inputs
            .cases
            .iter()
            .filter(|case| case.correlation_bumps)
            .count(),
        references.len()
    );
    for (id, bound) in references {
        let expected = number(&daily["cases"][id]["correlation01"]);
        let case = inputs
            .cases
            .iter()
            .find(|case| case.id == id)
            .expect("correlation case");
        assert!(case.correlation_bumps);
        let market = &inputs.markets[&case.market_id];
        let pricer = CdsTranchePricer::with_copula(case.copula.clone()).expect("frozen copula");
        let delta = pricer
            .calculate_correlation_delta(&case.instrument, market, case.as_of)
            .expect("production correlation sensitivity");
        assert!(
            (delta - expected).abs() <= bound,
            "{id}: {delta} vs {expected}"
        );
    }
    write_checked_evidence(actual);
}
