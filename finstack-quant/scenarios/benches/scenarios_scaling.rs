//! Scaling guards for `finstack-quant-scenarios`.
//!
//! Complements `scenarios.rs` (absolute cost at one size) by measuring how cost
//! grows with operation count, curve count, and book size. Read ns-per-element
//! across sizes: flat is linear; rising means a super-linear term is back.
//! The credit replay case also measures exact historical quote recalibration.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

#[path = "support/fixtures.rs"]
mod fixtures;

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
use finstack_quant_scenarios::{
    CurveKind, OperationSpec, ScenarioEngine, TimeRollMode, compose_scenarios,
};
use finstack_quant_valuations::pricer::InstrumentType;
use fixtures::{
    USD_SOFR, apply, boxed_bonds, check_discount, check_quotes, compose_specs,
    hierarchy_hazard_market, hierarchy_market, lean_market, sample_bonds, spec,
};

fn scaling_same_curve_ops(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_same_curve_ops");
    let market = lean_market();
    let engine = ScenarioEngine::default();

    // Consecutive shocks in bp total 1, 36, 300 and 1176. Apply the
    // cumulative continuous shift to the original one-year DF of 0.96.
    for (n, df) in [
        (1_usize, 0.95990400479984),
        (8, 0.9565502133417536),
        (24, 0.9316277122065678),
        (48, 0.8534895380551947),
    ] {
        let operations = (0..n)
            .map(|i| OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: USD_SOFR.into(),
                discount_curve_id: None,
                bp: 1.0 + i as f64,
            })
            .collect();
        let scenario = spec(&format!("same_curve_{n}"), operations);
        let run = || apply(&engine, &scenario, market.clone(), None, None);
        let result = run();
        result.check_report(n, n, n);
        check_discount(&result.market, USD_SOFR, 1.0, df);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| b.iter(&run));
    }
    group.finish();
}

fn scaling_hierarchy_curves(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_hierarchy_curves");
    let engine = ScenarioEngine::default();
    let target = HierarchyTarget {
        path: vec!["Rates".into(), "USD".into()],
        tag_filter: None,
    };
    let scenario = spec(
        "hier_all",
        vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::Discount,
            target,
            bp: 10.0,
            discount_curve_id: None,
        }],
    );

    for n in [16_usize, 64, 128] {
        let market = hierarchy_market(n);
        let run = || apply(&engine, &scenario, market.clone(), None, None);
        let result = run();
        result.check_report(1, n, n);
        check_discount(&result.market, "USD_DISC_0", 1.0, 0.95904047984004);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| b.iter(&run));
    }
    group.finish();
}

fn scaling_hierarchy_par_cds(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_hierarchy_par_cds");
    group.sample_size(10);
    let engine = ScenarioEngine::default();
    let target = HierarchyTarget {
        path: vec!["Credit".into(), "USD".into()],
        tag_filter: None,
    };
    let scenario = spec(
        "hier_par_cds",
        vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            target,
            bp: 10.0,
            discount_curve_id: Some(USD_SOFR.into()),
        }],
    );

    for n in [2_usize, 4, 8] {
        let market = hierarchy_hazard_market(n);
        let run = || apply(&engine, &scenario, market.clone(), None, None);
        let result = run();
        result.check_report(1, n, n);
        check_quotes(&result.market, "USD_HAZARD_0", &[70., 130.]);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| b.iter(&run));
    }
    group.finish();
}

fn historical_credit_quote_replay(c: &mut Criterion) {
    use finstack_quant_calibration::{
        api::{engine, schema::CalibrationEnvelope},
        recalibration::CachedRecalibrationProvider,
    };
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_valuations::metrics::risk::{
        MarketScenario, RiskFactorShift, RiskFactorType, apply_market_scenario,
    };

    let envelope: CalibrationEnvelope = serde_json::from_str(include_str!(
        "../../calibration/examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .expect("calibration inputs");
    let calibrated = engine::calibrate(&envelope).expect("source calibration");
    let market = MarketContext::try_from(calibrated.result.final_market).expect("market");
    let hazard = market.get_hazard("ISSUER-A-CDS").expect("hazard");
    // Example 03 first IMM expiry June 20 2027, 408 ACT/360 days.
    check_quotes(&market, "ISSUER-A-CDS", &[80., 110., 130., 145., 155.]);
    let scenario = MarketScenario::new(
        hazard.base_date(),
        vec![RiskFactorShift {
            factor: RiskFactorType::CreditSpread {
                curve_id: "ISSUER-A-CDS".into(),
                tenor_years: 1.1333333333333333,
            },
            shift: 0.001,
        }],
    );
    let provider = CachedRecalibrationProvider::default();
    // Prime the persistent provider, verify a cache hit and a fresh provider.
    for source in [
        &provider,
        &provider,
        &CachedRecalibrationProvider::default(),
    ] {
        let shocked =
            apply_market_scenario(&scenario, &market, Some(source)).expect("exact quote replay");
        check_quotes(&shocked, "ISSUER-A-CDS", &[90., 110., 130., 145., 155.]);
    }
    c.bench_function("historical_credit_quote_replay_10bp/cached_result", |b| {
        b.iter(|| {
            black_box(
                apply_market_scenario(black_box(&scenario), black_box(&market), Some(&provider))
                    .expect("exact quote replay"),
            )
        });
    });
    c.bench_function("historical_credit_quote_replay_10bp/fresh_provider", |b| {
        b.iter(|| {
            let provider = CachedRecalibrationProvider::default();
            black_box(
                apply_market_scenario(black_box(&scenario), black_box(&market), Some(&provider))
                    .expect("uncached exact quote replay"),
            )
        });
    });
}

fn scaling_instrument_spread(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_instrument_spread");
    let market = lean_market();
    let engine = ScenarioEngine::default();
    let scenario = spec(
        "spread",
        vec![OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![InstrumentType::Bond],
            bp: 25.0,
        }],
    );

    for n in [50_usize, 200, 500] {
        let bonds = sample_bonds(n);
        let run = || {
            apply(
                &engine,
                &scenario,
                market.clone(),
                None,
                Some(boxed_bonds(&bonds)),
            )
        };
        let result = run();
        result.check_report(1, 1, n);
        result.check_spread(n, 25.);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| b.iter(&run));
    }
    group.finish();
}

fn scaling_time_roll_instruments(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_time_roll_instruments");
    group.sample_size(10);
    let market = lean_market();
    let engine = ScenarioEngine::default();
    let scenario = spec(
        "roll",
        vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
        }],
    );

    for n in [10_usize, 40, 80] {
        let bonds = sample_bonds(n);
        let run = || {
            apply(
                &engine,
                &scenario,
                market.clone(),
                None,
                Some(boxed_bonds(&bonds)),
            )
        };
        let result = run();
        result.check_report(1, 1, 1);
        let roll = result.report.time_roll.expect("time roll");
        assert!(roll.failed_instruments.is_empty());
        assert_eq!(roll.days, 31);
        assert_eq!(roll.instrument_carry.len(), n);
        let (id, carry) = &roll.instrument_carry[0];
        assert_eq!(id, "BENCH-BOND-0");
        assert_eq!(
            carry.currency(),
            finstack_quant_core::currency::Currency::USD
        );
        // US corporate semiannual 30/360. Discount USD 25,000 on July 1
        // and USD 1,025,000 on January 2 with Hagan-West DFs 0.98016439459998
        // and 0.95989036700779. No period cash, condition on day 31 at
        // 0.99659910138542. Microdollar tolerance for discount roundoff.
        assert!(
            (carry.amount() - 3441.14102983916).abs() < 1e-6,
            "{carry:?}"
        );
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| b.iter(&run));
    }
    group.finish();
}

fn scaling_compose(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_compose");

    for (n, count) in [(10_usize, 20), (50, 100), (200, 400)] {
        let scenarios = compose_specs(n);
        let composed = compose_scenarios(scenarios.clone()).expect("compose");
        assert_eq!(composed.operations.len(), count);
        assert_eq!(composed.priority, 0);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(compose_scenarios(black_box(scenarios.clone())).expect("compose")));
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    scaling_same_curve_ops,
    scaling_hierarchy_curves,
    scaling_hierarchy_par_cds,
    historical_credit_quote_replay,
    scaling_instrument_spread,
    scaling_time_roll_instruments,
    scaling_compose,
);

criterion_main!(benches);
