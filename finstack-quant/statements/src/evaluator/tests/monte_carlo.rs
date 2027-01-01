use super::{
    MAX_MONTE_CARLO_SAMPLES, MonteCarloAccumulator, MonteCarloConfig, MonteCarloResults,
    normalize_percentiles, percentile_label,
};
use crate::builder::ModelBuilder;
use crate::error::Result;
use crate::evaluator::{CellStatus, ResultCell, StatementResult, UnavailableReason};
use crate::types::{AmountOrScalar, FinancialModelSpec, NodeId, NodeValueType};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::money::Money;
use indexmap::IndexMap;

fn q(quarter: u8) -> PeriodId {
    PeriodId::quarter(2025, quarter).expect("quarter")
}

/// An actual first quarter and forecast second and third quarters, with a
/// scalar `ratio` and a dollar `cash`.
fn model() -> FinancialModelSpec {
    let mut builder = ModelBuilder::new("mc");
    builder
        .periods("2025Q1..Q3", Some("2025Q1"))
        .expect("periods");
    let scalar: Vec<_> = (1..=3)
        .map(|n| (q(n), AmountOrScalar::scalar(1.0)))
        .collect();
    builder.value("ratio", &scalar);
    let money: Vec<_> = (1..=3)
        .map(|n| (q(n), Money::from((100_i64, Currency::USD))))
        .collect();
    builder.value_money("cash", &money);
    builder.build().expect("model")
}

fn value_types() -> IndexMap<NodeId, NodeValueType> {
    IndexMap::from([
        (NodeId::new("ratio"), NodeValueType::Scalar),
        (
            NodeId::new("cash"),
            NodeValueType::Monetary {
                currency: Currency::USD,
            },
        ),
    ])
}

fn provenance() -> crate::evaluator::RunProvenance {
    crate::evaluator::RunProvenance::for_run(
        &model(),
        crate::evaluator::ObservationCutoff::FullSnapshot,
        None,
        None,
    )
    .expect("fixture provenance")
}

fn accumulator(config: &MonteCarloConfig) -> Result<MonteCarloAccumulator> {
    MonteCarloAccumulator::new(&model(), config, &value_types())
}

/// One path's result holding `ratio` cells for the second and third
/// quarters.
fn ratio_cells(second: ResultCell, third: ResultCell) -> StatementResult {
    let mut result = StatementResult::new();
    result.set_cell("ratio", q(2), second);
    result.set_cell("ratio", q(3), third);
    result
}

/// A value cell, without the finiteness check a result setter applies.
fn raw(value: f64) -> ResultCell {
    ResultCell {
        status: CellStatus::Value,
        value: Some(AmountOrScalar::Scalar(value)),
        reason: None,
        source: None,
    }
}

/// One path's samples of `ratio`: its second- and third-quarter values.
fn ratio_path(second: f64, third: f64) -> StatementResult {
    ratio_cells(raw(second), raw(third))
}

fn aggregate(config: &MonteCarloConfig, paths: &[(f64, f64)]) -> MonteCarloResults {
    let mut accumulator = accumulator(config).expect("valid run");
    for (path, (second, third)) in paths.iter().enumerate() {
        accumulator
            .push_path(path, &ratio_path(*second, *third), Vec::new())
            .expect("valid sample");
    }
    accumulator.finish(provenance()).expect("aggregation")
}

#[test]
fn percentile_labels_are_percent_labels() {
    assert_eq!(percentile_label(0.05), "p5");
    assert_eq!(percentile_label(0.5), "p50");
    assert_eq!(percentile_label(0.975), "p97.5");
}

#[test]
fn percentiles_are_sorted_distinct_and_in_range() {
    assert_eq!(
        normalize_percentiles(&[0.95, 0.05, 0.5]).expect("valid"),
        vec![0.05, 0.5, 0.95]
    );
    assert_eq!(
        normalize_percentiles(&[]).expect("default"),
        vec![0.05, 0.5, 0.95]
    );
    let error = normalize_percentiles(&[0.5, 0.05, 0.5])
        .expect_err("duplicate level")
        .to_string();
    assert!(error.contains("more than once"), "{error}");
    // `5` for the 5th percentile is an error, not a clamp to the maximum.
    for level in [5.0, -0.1, f64::NAN, f64::INFINITY] {
        assert!(normalize_percentiles(&[level]).is_err(), "{level}");
    }
}

/// Path count, metrics and the run's size are checked before a path runs.
#[test]
fn the_run_is_validated_before_any_path() {
    let rejected = |config: MonteCarloConfig| {
        accumulator(&config)
            .err()
            .expect("rejected configuration")
            .to_string()
    };
    assert!(rejected(MonteCarloConfig::new(0, 7, ["ratio"])).contains("n_paths > 0"));
    if let Ok(beyond) = usize::try_from(u64::from(u32::MAX) + 1) {
        assert!(rejected(MonteCarloConfig::new(beyond, 7, ["ratio"])).contains("path-identifier"));
    }
    assert!(rejected(MonteCarloConfig::new(4, 7, [""; 0])).contains("metrics"));
    assert!(rejected(MonteCarloConfig::new(4, 7, ["ghost"])).contains("'ghost'"));
    assert!(rejected(MonteCarloConfig::new(4, 7, ["ratio", "ratio"])).contains("more than once"));
    // Two forecast periods and two metrics: four samples a path.
    let within = MAX_MONTE_CARLO_SAMPLES / 4;
    accumulator(&MonteCarloConfig::new(within, 7, ["ratio", "cash"])).expect("at the limit");
    assert!(
        rejected(MonteCarloConfig::new(within + 1, 7, ["ratio", "cash"]))
            .contains("exceeds the limit")
    );

    let mut actuals_only = ModelBuilder::new("no-forecast");
    actuals_only
        .periods("2025Q1..Q2", Some("2025Q2"))
        .expect("periods");
    actuals_only.value(
        "ratio",
        &[
            (q(1), AmountOrScalar::scalar(1.0)),
            (q(2), AmountOrScalar::scalar(1.0)),
        ],
    );
    let error = MonteCarloAccumulator::new(
        &actuals_only.build().expect("model"),
        &MonteCarloConfig::new(4, 7, ["ratio"]),
        &value_types(),
    )
    .err()
    .expect("no forecast period")
    .to_string();
    assert!(error.contains("forecast period"), "{error}");
}

/// R-7 against the definition worked by hand: `h = (n - 1) q`, linear
/// between the order statistics around `h`.
#[test]
fn quantiles_are_r7_with_units_and_sample_count() {
    let config = MonteCarloConfig::new(5, 7, ["ratio"])
        .with_percentiles(vec![0.0, 0.1, 0.25, 0.5, 0.9, 1.0]);
    // Second-quarter samples 3, 1, 4, 1, 5 sort to 1, 1, 3, 4, 5.
    let results = aggregate(
        &config,
        &[(3.0, 0.0), (1.0, 0.0), (4.0, 0.0), (1.0, 0.0), (5.0, 0.0)],
    );
    let series = &results.percentile_results["ratio"];
    assert_eq!(series.value_type, NodeValueType::Scalar);
    assert_eq!(series.sample_count, 5);
    let by_hand = [
        (0.0, 1.0),
        (0.1, 1.0),  // h = 0.4: between 1 and 1
        (0.25, 1.0), // h = 1
        (0.5, 3.0),  // h = 2
        (0.9, 4.6),  // h = 3.6: 60% of the way from 4 to 5
        (1.0, 5.0),
    ];
    assert_eq!(series.values[&q(2)].len(), by_hand.len());
    for ((level, expected), (stored_level, value)) in by_hand.iter().zip(&series.values[&q(2)]) {
        assert_eq!(level, stored_level);
        assert!((value - expected).abs() < 1e-12, "q={level}: {value}");
    }
    // Retrieval is by the exact probability key.
    assert_eq!(
        results.percentile_by_period("ratio", 0.9).expect("level")[&q(2)],
        4.6
    );
    assert!(results.percentile_by_period("ratio", 0.9000001).is_none());
    // The run replays from the result alone.
    assert_eq!(results.seed, 7);
    assert_eq!(
        results.stream_version,
        crate::forecast::stream::STREAM_VERSION
    );
    assert_eq!(results.metrics, vec!["ratio".to_string()]);
}

/// A sample without a value makes the run incomplete: no statistics, and
/// the first gap in metric, period and path order is named.
#[test]
fn a_missing_sample_makes_the_run_incomplete() {
    let config = MonteCarloConfig::new(3, 7, ["ratio"]).with_path_data(true);
    let mut accumulator = accumulator(&config).expect("valid run");
    let gap = |cell: ResultCell| ratio_cells(raw(1.0), cell);
    // The later path arrives first.
    accumulator
        .push_path(
            2,
            &gap(ResultCell::without_value(CellStatus::Masked)),
            Vec::new(),
        )
        .expect("a gap is not an error");
    accumulator
        .push_path(
            1,
            &gap(ResultCell::unavailable(UnavailableReason::MissingPeerShock)),
            Vec::new(),
        )
        .expect("a gap is not an error");
    accumulator
        .push_path(0, &ratio_path(1.0, 1.0), Vec::new())
        .expect("valid sample");
    let results = accumulator
        .finish(provenance())
        .expect("an incomplete run still returns");
    assert!(results.percentile_results.is_empty());
    assert!(results.path_data.is_none());
    let incomplete = results.incomplete.as_ref().expect("incomplete");
    assert_eq!(
        (
            incomplete.metric.as_str(),
            incomplete.period,
            incomplete.path
        ),
        ("ratio", q(3), 1)
    );
    assert_eq!(incomplete.reason, "missing_peer_shock");
    assert_eq!(incomplete.missing_samples, 2);
    assert_eq!(
        results
            .breach_probability("ratio", AmountOrScalar::scalar(0.0))
            .expect("typed threshold"),
        None
    );

    // A value that is not finite is an execution error.
    let mut accumulator =
        super::MonteCarloAccumulator::new(&model(), &config, &value_types()).expect("valid run");
    let error = accumulator
        .push_path(0, &ratio_path(f64::NAN, 1.0), Vec::new())
        .expect_err("invalid sample")
        .to_string();
    assert!(error.contains("invalid sample"), "{error}");
}

/// The same paths give the same result whatever order they arrive in or
/// however they are partitioned and merged.
#[test]
fn results_do_not_depend_on_path_order_or_partitioning() {
    let config = MonteCarloConfig::new(4, 7, ["ratio"]).with_path_data(true);
    let paths = [(1.0, 9.0), (2.0, 8.0), (3.0, 7.0), (4.0, 6.0)];
    let serial = aggregate(&config, &paths);

    let seed = accumulator(&config).expect("valid run");
    let mut left = seed.empty_like();
    let mut right = seed.empty_like();
    for path in [3, 1] {
        let (second, third) = paths[path];
        left.push_path(path, &ratio_path(second, third), Vec::new())
            .expect("sample");
    }
    for path in [2, 0] {
        let (second, third) = paths[path];
        right
            .push_path(path, &ratio_path(second, third), Vec::new())
            .expect("sample");
    }
    let merged = right
        .merge(left)
        .expect("merge")
        .finish(provenance())
        .expect("finish");
    assert_eq!(
        serde_json::to_value(&serial).expect("serialize"),
        serde_json::to_value(&merged).expect("serialize")
    );
}

/// Breach probability counts a path once when any forecast value is
/// strictly above a typed, finite threshold, and needs path samples.
#[test]
fn breach_probability_is_strict_typed_and_needs_path_samples() {
    let config = MonteCarloConfig::new(4, 7, ["ratio"]).with_path_data(true);
    // Path 0 breaches in both quarters and counts once; path 1 equals
    // the threshold, which is not a breach.
    let results = aggregate(&config, &[(6.0, 7.0), (5.0, 5.0), (1.0, 5.5), (1.0, 1.0)]);
    let breach =
        |results: &MonteCarloResults, threshold| results.breach_probability("ratio", threshold);
    assert_eq!(
        breach(&results, AmountOrScalar::scalar(5.0)).expect("typed"),
        Some(0.5)
    );
    // A threshold in other units, or not finite, is an error.
    assert!(
        breach(
            &results,
            AmountOrScalar::Amount(Money::from((5_i64, Currency::USD)))
        )
        .is_err()
    );
    assert!(breach(&results, AmountOrScalar::scalar(f64::NAN)).is_err());
    assert_eq!(
        results
            .breach_probability("cash", AmountOrScalar::scalar(5.0))
            .expect("unrequested metric"),
        None
    );

    // Restored from JSON: the path table gives the same answer.
    let wire = serde_json::to_value(&results).expect("serialize");
    let restored: MonteCarloResults = serde_json::from_value(wire.clone()).expect("restore");
    assert_eq!(
        breach(&restored, AmountOrScalar::scalar(5.0)).expect("typed"),
        Some(0.5)
    );
    // A restored path count outside a run's domain is refused before it
    // sizes anything.
    for n_paths in [0_u64, 1 << 63] {
        let mut forged = wire.clone();
        forged["n_paths"] = serde_json::json!(n_paths);
        let forged: MonteCarloResults = serde_json::from_value(forged).expect("restore");
        assert!(breach(&forged, AmountOrScalar::scalar(5.0)).is_err());
    }
    // Without path samples it is unavailable.
    let mut without = wire;
    without.as_object_mut().expect("object").remove("path_data");
    let restored: MonteCarloResults = serde_json::from_value(without).expect("restore");
    assert_eq!(
        breach(&restored, AmountOrScalar::scalar(5.0)).expect("typed"),
        None
    );
    // An incomplete or repeated key set cannot be restored.
    let truncated = aggregate(
        &MonteCarloConfig::new(3, 7, ["ratio"]).with_path_data(true),
        &[(6.0, 7.0), (5.0, 5.0), (1.0, 5.5)],
    );
    let mut short: MonteCarloResults =
        serde_json::from_value(serde_json::to_value(&truncated).expect("serialize"))
            .expect("restore");
    short.n_paths = 4;
    let error = breach(&short, AmountOrScalar::scalar(5.0))
        .expect_err("incomplete key set")
        .to_string();
    assert!(error.contains("complete run"), "{error}");
}

#[test]
fn config_wire_form_is_exact_and_closed() {
    let config: MonteCarloConfig = serde_json::from_value(serde_json::json!({
        "n_paths": 16,
        "seed": "18446744073709551615",
        "metrics": ["ratio"]
    }))
    .expect("config");
    assert_eq!(config.seed, u64::MAX);
    assert_eq!(config.percentiles, vec![0.05, 0.5, 0.95]);
    assert!(!config.include_path_data);
    assert_eq!(
        serde_json::to_value(&config).expect("serialize")["seed"],
        serde_json::json!("18446744073709551615")
    );
    for invalid in [
        serde_json::json!({"n_paths": 16, "seed": "7"}),
        serde_json::json!({"n_paths": 16, "seed": 7, "metrics": ["ratio"]}),
        serde_json::json!({"n_paths": 16, "seed": "-7", "metrics": ["ratio"]}),
        serde_json::json!({"n_paths": 16, "seed": "7", "metrics": ["ratio"], "extra": 1}),
    ] {
        assert!(serde_json::from_value::<MonteCarloConfig>(invalid).is_err());
    }
}

#[test]
fn parallel_monte_carlo_reports_the_lowest_failing_path() {
    // y = sqrt(x) with x ~ N(0.5, 1): many paths fail. The error must
    // name the lowest failing path's on every run, the same error the
    // serial (wasm32) loop returns.
    use crate::evaluator::Evaluator;
    use crate::types::ForecastSpec;

    let model = {
        let mut model_builder = ModelBuilder::new("mc-first-error");
        model_builder
            .periods("2025Q1..2026Q4", Some("2025Q1"))
            .expect("valid periods");
        let mut model_builder = model_builder.mixed("x");
        model_builder.values(&[(q(1), AmountOrScalar::scalar(1.0))]);
        model_builder.forecast(ForecastSpec::normal(0.5, 1.0, 7));
        let mut model_builder = model_builder.build().expect("valid mixed node");
        model_builder
            .compute("y", "sqrt(x)")
            .expect("valid formula");
        model_builder.build().expect("valid model")
    };

    // Stream v1 independent PCG64/Box-Muller worksheet, method seed 7,
    // node x and run seed 42. Paths 0..8 stay positive. Path 9 has
    // x=-0.62485396939455 in 2025Q2. The evaluator reports the failing
    // argument, node and period. The prefix fixes its zero-based index.
    Evaluator::new()
        .evaluate_monte_carlo(&model, &MonteCarloConfig::new(9, 42, ["y"]), None)
        .expect("first nine paths");
    for n in std::iter::once(10).chain(std::iter::repeat_n(2_000, 20)) {
        let err = Evaluator::new()
            .evaluate_monte_carlo(&model, &MonteCarloConfig::new(n, 42, ["y"]), None)
            .expect_err("path 9 fails");
        assert!(
            matches!(&err, crate::error::Error::Eval(msg)
            if msg.contains("[node y]") && msg.contains("sqrt() is undefined for -0.62485396939455") && msg.contains("2025Q2")),
            "wrong first error: {err}"
        );
    }
}

#[test]
fn restored_monte_carlo_paths_require_plain_columns_for_both_readers() {
    let run = crate::evaluator::Evaluator::new()
        .evaluate_monte_carlo(
            &model(),
            &MonteCarloConfig::new(2, 7, ["ratio", "cash"]).with_path_data(true),
            None,
        )
        .expect("retained paths");
    let wire = serde_json::to_value(&run).expect("serialized results");
    let restored: MonteCarloResults = serde_json::from_value(wire.clone()).expect("restore");
    // The model declares USD 100 and a ratio of exactly 1 in both forecast
    // quarters. Neither path exceeds a strict upper threshold of 1.
    let paths = restored
        .monetary_paths("cash", Currency::USD)
        .expect("cash paths");
    assert_eq!(paths.len(), 2);
    for path in paths {
        assert_eq!(path[&q(2)], Money::from((100_i64, Currency::USD)));
        assert_eq!(path[&q(3)], Money::from((100_i64, Currency::USD)));
    }
    assert_eq!(
        restored
            .breach_probability("ratio", AmountOrScalar::scalar(1.0))
            .expect("breach"),
        Some(0.0)
    );
    // Nullable storage is valid in a generic envelope but violates the
    // retained-path contract even when every cell happens to be present.
    for (index, kind) in [
        (0, "nullable_u_int32"),
        (1, "nullable_string"),
        (2, "nullable_string"),
        (3, "nullable_float64"),
    ] {
        let mut nullable = wire.clone();
        nullable["path_data"]["columns"][index]["data"]["type"] = kind.into();
        let restored: MonteCarloResults = serde_json::from_value(nullable).expect("valid envelope");
        let cash = restored
            .monetary_paths("cash", Currency::USD)
            .expect_err("nullable path column");
        assert!(
            cash.to_string()
                .contains("the retained path table has invalid columns"),
            "{cash}"
        );
        let breach = restored
            .breach_probability("ratio", AmountOrScalar::scalar(1.0))
            .expect_err("nullable path column");
        assert!(
            breach
                .to_string()
                .contains("expected the columns path_id, period, metric and value"),
            "{breach}"
        );
    }
}

#[test]
fn paths_table_empty_schema_matches_populated_schema() {
    use crate::evaluator::Evaluator;

    let spec = model();
    let populated = Evaluator::new()
        .evaluate_monte_carlo(
            &spec,
            &MonteCarloConfig::new(4, 7, ["ratio"]).with_path_data(true),
            None,
        )
        .expect("populated evaluation");
    let omitted = Evaluator::new()
        .evaluate_monte_carlo(
            &spec,
            &MonteCarloConfig::new(4, 7, ["ratio"]).with_path_data(false),
            None,
        )
        .expect("omitted evaluation");

    let full = populated.paths_table().expect("populated paths table");
    let empty = omitted.paths_table().expect("empty paths table");

    assert!(full.get_row_count() > 0);
    assert_eq!(empty.get_row_count(), 0);
    assert_eq!(empty.get_metadata(), full.get_metadata());
    assert_eq!(empty.get_columns().len(), full.get_columns().len());
    for (e_col, f_col) in empty.get_columns().iter().zip(full.get_columns()) {
        assert_eq!(e_col.name, f_col.name);
        assert_eq!(e_col.role, f_col.role);
        assert_eq!(
            std::mem::discriminant(&e_col.data),
            std::mem::discriminant(&f_col.data)
        );
    }
}

#[test]
fn undefined_base_as_tail_preserves_run_and_counts_distressed_breaches() {
    use super::{BreachDirection, MonteCarloBreachSpec};

    // 4 paths:
    //   path 0: Q2 = 3.0, Q3 = 4.0  (healthy)
    //   path 1: Q2 = 5.5, Q3 = 3.5  (breaches Q2 > 5.0)
    //   path 2: Q2 = 4.2, Q3 = 4.6  (breaches Q3 step-down > 4.5)
    //   path 3: Q2 = 2.0, Q3 = UndefinedBase (distressed EBITDA <= 0)
    let config = MonteCarloConfig::new(4, 7, ["ratio"])
        .with_path_data(true)
        .with_undefined_base_as_tail(true);
    let mut acc = accumulator(&config).expect("valid run");
    acc.push_path(0, &ratio_path(3.0, 4.0), Vec::new())
        .expect("path 0");
    acc.push_path(1, &ratio_path(5.5, 3.5), Vec::new())
        .expect("path 1");
    acc.push_path(2, &ratio_path(4.2, 4.6), Vec::new())
        .expect("path 2");
    acc.push_path(
        3,
        &ratio_cells(
            raw(2.0),
            ResultCell::unavailable(UnavailableReason::UndefinedBase),
        ),
        Vec::new(),
    )
    .expect("path 3 tail");
    let results = acc.finish(provenance()).expect("complete with tail");

    assert!(results.incomplete.is_none());
    let series = &results.percentile_results["ratio"];
    assert_eq!(series.undefined_base_counts.get(&q(2)), None);
    assert_eq!(series.undefined_base_counts.get(&q(3)), Some(&1));

    // Step-down leverage covenant: 5.0x in Q2, stepping down to 4.5x in Q3.
    let spec_with_tail = MonteCarloBreachSpec::above("ratio", AmountOrScalar::scalar(5.0))
        .with_period_thresholds(IndexMap::from([(q(3), AmountOrScalar::scalar(4.5))]))
        .with_undefined_base_as_breach(true);
    let breach = results
        .evaluate_breach(&spec_with_tail)
        .expect("breach eval")
        .expect("samples present");
    // Paths 1 (Q2=5.5), 2 (Q3=4.6), and 3 (Q3=UndefinedBase) breach => 3/4.
    assert_eq!(breach.breached_paths, 3);
    assert_eq!(breach.undefined_base_paths, 1);
    assert_eq!(breach.n_paths, 4);
    assert!((breach.overall_probability - 0.75).abs() < 1e-12);
    assert!((breach.by_period[&q(2)] - 0.25).abs() < 1e-12);
    assert!((breach.by_period[&q(3)] - 0.50).abs() < 1e-12);

    // Excluding UndefinedBase tails leaves paths 1 and 2 => 2/4.
    let spec_no_tail = spec_with_tail.clone().with_undefined_base_as_breach(false);
    let finite_only = results
        .evaluate_breach(&spec_no_tail)
        .expect("breach eval")
        .expect("samples present");
    assert_eq!(finite_only.breached_paths, 2);
    assert_eq!(finite_only.undefined_base_paths, 1);
    assert!((finite_only.overall_probability - 0.50).abs() < 1e-12);

    // Round-trip through JSON (`path_data` + `undefined_base_counts`) must
    // reproduce exact breach counts and per-period probabilities.
    let restored: MonteCarloResults =
        serde_json::from_value(serde_json::to_value(&results).expect("serialize"))
            .expect("restore");
    let restored_breach = restored
        .evaluate_breach(&spec_with_tail)
        .expect("restored breach eval")
        .expect("restored samples");
    assert_eq!(restored_breach, breach);

    // Lower-bound breach (e.g., minimum coverage < 3.5x):
    //   Q2: path 0 (3.0) and path 3 (2.0) => 2/4
    //   Q3: path 3 (UndefinedBase, counted as breach) => 1/4
    //   Overall unique paths: 0 and 3 => 2/4
    let below_spec = MonteCarloBreachSpec::below("ratio", AmountOrScalar::scalar(3.5))
        .with_undefined_base_as_breach(true);
    assert_eq!(below_spec.direction, BreachDirection::Below);
    let below = restored
        .evaluate_breach(&below_spec)
        .expect("below breach eval")
        .expect("samples");
    assert_eq!(below.breached_paths, 2);
    assert!((below.overall_probability - 0.50).abs() < 1e-12);
    assert!((below.by_period[&q(2)] - 0.50).abs() < 1e-12);
    assert!((below.by_period[&q(3)] - 0.25).abs() < 1e-12);

    // Parallel merge with UndefinedBase tails is order-independent.
    let seed = accumulator(&config).expect("seed");
    let mut left = seed.empty_like();
    let mut right = seed.empty_like();
    left.push_path(
        3,
        &ratio_cells(
            raw(2.0),
            ResultCell::unavailable(UnavailableReason::UndefinedBase),
        ),
        Vec::new(),
    )
    .expect("p3");
    left.push_path(1, &ratio_path(5.5, 3.5), Vec::new())
        .expect("p1");
    right
        .push_path(2, &ratio_path(4.2, 4.6), Vec::new())
        .expect("p2");
    right
        .push_path(0, &ratio_path(3.0, 4.0), Vec::new())
        .expect("p0");
    let merged = right
        .merge(left)
        .expect("merge")
        .finish(provenance())
        .expect("finish");
    assert_eq!(
        serde_json::to_value(&results).expect("serial"),
        serde_json::to_value(&merged).expect("merged")
    );

    // A non-forecast period in `period_thresholds` is rejected.
    let invalid_period = MonteCarloBreachSpec::above("ratio", AmountOrScalar::scalar(5.0))
        .with_period_thresholds(IndexMap::from([(q(1), AmountOrScalar::scalar(4.0))]));
    assert!(results.evaluate_breach(&invalid_period).is_err());
}
