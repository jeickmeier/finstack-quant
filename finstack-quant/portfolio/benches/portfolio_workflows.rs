//! Cross-feature portfolio workflow benchmarks.
//!
//! These cases measure request-level reuse that is not visible in a single
//! instrument or single-state valuation benchmark.

#[path = "bench_common.rs"]
mod bench_common;

use bench_common::{
    base_date, build_market_context, create_attribution_portfolio, create_institutional_portfolio,
    create_market_context,
};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_attribution::AttributionMethod;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_portfolio::replay::{
    ReplayConfig, ReplayErrorPolicy, ReplayMode, ReplayTimeline, replay_portfolio,
};
use finstack_quant_portfolio::scenarios::{apply_scenario_and_revalue, scenario_pnl};
use finstack_quant_portfolio::valuation::{PortfolioValuationOptions, RequestedMetrics};
use finstack_quant_scenarios::{CurveKind, OperationSpec, ScenarioSpec};
use std::hint::black_box;

fn full_workflow_matrix_enabled() -> bool {
    std::env::var("FINSTACK_PORTFOLIO_BENCH_FULL").is_ok_and(|value| value == "1")
}

// Fixed (USD shock bp, USD deposit P&L) from high-precision decimal
// discounting. ACT/360 at 4% on USD 1mm over 730 days, D(2) = .915.
// The independent two-position control also holds EUR 2mm, unaffected
// by the USD shift. Currency comparisons allow half a cent.
const USD_SCENARIOS: &[(f64, f64)] = &[
    (2.5, -494.4847018561),
    (5.0, -988.7222231616),
    (7.5, -1482.7126874758),
    (10.0, -1976.4562182963),
    (12.5, -2469.9529390592),
    (15.0, -2963.2029731384),
    (17.5, -3456.2064438466),
    (20.0, -3948.9634744346),
    (22.5, -4441.4741880916),
    (25.0, -4933.7387079454),
    (27.5, -5425.7571570621),
    (30.0, -5917.5296584463),
    (32.5, -6409.0563350412),
    (35.0, -6900.3373097283),
    (37.5, -7391.3727053279),
    (40.0, -7882.1626445990),
    (42.5, -8372.7072502390),
    (45.0, -8863.0066448839),
    (47.5, -9353.0609511088),
    (50.0, -9842.8702914271),
    (52.5, -10332.4347882913),
    (55.0, -10821.7545640924),
    (57.5, -11310.8297411603),
    (60.0, -11799.6604417639),
    (62.5, -12288.2467881109),
    (65.0, -12776.5889023479),
    (67.5, -13264.6869065602),
    (70.0, -13752.5409227726),
    (72.5, -14240.1510729485),
    (75.0, -14727.5174789904),
    (77.5, -15214.6402627399),
    (80.0, -15701.5195459777),
    (82.5, -16188.1554504237),
    (85.0, -16674.5480977368),
    (87.5, -17160.6976095152),
    (90.0, -17646.6041072963),
    (92.5, -18132.2677125567),
    (95.0, -18617.6885467123),
    (97.5, -19102.8667311182),
    (100.0, -19587.8023870692),
    (102.5, -20072.4956357990),
    (105.0, -20556.9465984811),
    (107.5, -21041.1553962281),
    (110.0, -21525.1221500922),
    (112.5, -22008.8469810651),
    (115.0, -22492.3300100781),
    (117.5, -22975.5713580019),
    (120.0, -23458.5711456468),
    (122.5, -23941.3294937628),
    (125.0, -24423.8465230395),
    (127.5, -24906.1223541062),
    (130.0, -25388.1571075317),
    (132.5, -25869.9509038248),
    (135.0, -26351.5038634340),
    (137.5, -26832.8161067474),
    (140.0, -27313.8877540932),
    (142.5, -27794.7189257393),
    (145.0, -28275.3097418934),
    (147.5, -28755.6603227033),
    (150.0, -29235.7707882566),
    (152.5, -29715.6412585809),
    (155.0, -30195.2718536439),
    (157.5, -30674.6626933531),
    (160.0, -31153.8138975564),
    (162.5, -31632.7255860415),
    (165.0, -32111.3978785364),
    (167.5, -32589.8308947091),
    (170.0, -33068.0247541678),
    (172.5, -33545.9795764611),
    (175.0, -34023.6954810776),
    (177.5, -34501.1725874464),
    (180.0, -34978.4110149366),
    (182.5, -35455.4108828580),
    (185.0, -35932.1723104605),
    (187.5, -36408.6954169344),
    (190.0, -36884.9803214106),
    (192.5, -37361.0271429602),
    (195.0, -37836.8360005949),
    (197.5, -38312.4070132671),
    (200.0, -38787.7402998693),
    (202.5, -39262.8359792351),
    (205.0, -39737.6941701382),
    (207.5, -40212.3149912932),
    (210.0, -40686.6985613554),
    (212.5, -41160.8449989206),
    (215.0, -41634.7544225255),
    (217.5, -42108.4269506473),
    (220.0, -42581.8627017043),
    (222.5, -43055.0617940554),
    (225.0, -43528.0243460004),
    (227.5, -44000.7504757798),
    (230.0, -44473.2403015752),
    (232.5, -44945.4939415092),
    (235.0, -45417.5115136450),
    (237.5, -45889.2931359872),
    (240.0, -46360.8389264810),
    (242.5, -46832.1490030130),
    (245.0, -47303.2234834107),
    (247.5, -47774.0624854427),
    (250.0, -48244.6661268187),
];

fn market_scenarios(count: usize) -> Vec<ScenarioSpec> {
    USD_SCENARIOS[..count]
        .iter()
        .enumerate()
        .map(|(index, &(bp, _))| ScenarioSpec {
            id: format!("rates_{index}"),
            name: None,
            description: None,
            operations: vec![OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        })
        .collect()
}

fn bench_scenario_pnl_workflows(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("portfolio_scenario_pnl_workflows");
    group.sample_size(10);
    let portfolio = create_attribution_portfolio(120);
    let market = create_market_context();
    let config = FinstackConfig::default();

    // The attribution fixture removes unsupported credit rows from the source book.
    assert_eq!(portfolio.positions().len(), 110);
    let mut pair = portfolio.clone();
    pair.set_positions(portfolio.positions()[..2].to_vec())
        .expect("two deposits");
    let check = |scenarios: &[ScenarioSpec], references: &[(f64, f64)]| {
        let opts = PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(vec![]),
        };
        let items = scenario_pnl(&portfolio, scenarios, &market, &config).expect("scenario batch");
        let totals = scenario_pnl(&pair, scenarios, &market, &config).expect("deposit batch");
        assert_eq!(items.len(), scenarios.len());
        assert_eq!(totals.len(), scenarios.len());
        assert_eq!(references.len(), scenarios.len());
        for (((item, control), scenario), &(_, usd)) in
            items.iter().zip(totals).zip(scenarios).zip(references)
        {
            assert_eq!(item.scenario_id, scenario.id);
            assert_eq!(control.scenario_id, scenario.id);
            assert!(
                (control.pnl.total.amount() - usd).abs() < 0.005,
                "{}: {:?}",
                scenario.id,
                control.pnl.total
            );
            assert!((item.pnl.by_position["POS_0"].amount() - usd).abs() < 0.005);
            assert_eq!(item.pnl.by_position["POS_1"].amount(), 0.);
            assert_eq!(item.pnl.by_position.len(), 110);
            let fresh =
                apply_scenario_and_revalue(&portfolio, scenario, &market, &config, Some(&opts))
                    .expect("full reprice")
                    .valuation;
            assert!(fresh.degraded_positions.is_empty());
            assert!(item.pnl.by_position.keys().eq(fresh.position_values.keys()));
            assert!(
                (fresh.position_values["POS_1"].value_base.amount() - 2_217_899.444_444_444).abs()
                    < 0.005
            );
        }
    };

    let single = market_scenarios(1);
    group.bench_function(
        format!("single/{}pos", portfolio.positions().len()),
        |bencher| {
            check(&single, &USD_SCENARIOS[..1]);
            bencher.iter(|| {
                scenario_pnl(
                    black_box(&portfolio),
                    black_box(&single),
                    black_box(&market),
                    black_box(&config),
                )
                .expect("single scenario P&L benchmark")
            });
        },
    );

    for scenario_count in [10usize, 100] {
        let scenarios = market_scenarios(scenario_count);

        group.bench_with_input(
            BenchmarkId::new("repeated_single", scenario_count),
            &scenario_count,
            |bencher, _| {
                for (scenario, reference) in scenarios.iter().zip(USD_SCENARIOS) {
                    check(
                        std::slice::from_ref(scenario),
                        std::slice::from_ref(reference),
                    );
                }
                bencher.iter(|| {
                    scenarios
                        .iter()
                        .map(|scenario| {
                            scenario_pnl(
                                black_box(&portfolio),
                                black_box(std::slice::from_ref(scenario)),
                                black_box(&market),
                                black_box(&config),
                            )
                        })
                        .collect::<Result<Vec<_>, _>>()
                        .expect("scenario P&L benchmark")
                });
            },
        );

        group.bench_with_input(
            BenchmarkId::new("bounded_batch", scenario_count),
            &scenario_count,
            |bencher, _| {
                check(&scenarios, &USD_SCENARIOS[..scenario_count]);
                bencher.iter(|| {
                    scenario_pnl(
                        black_box(&portfolio),
                        black_box(&scenarios),
                        black_box(&market),
                        black_box(&config),
                    )
                    .expect("scenario batch benchmark")
                });
            },
        );
    }

    group.finish();
}

fn bench_scenario_pnl_scale(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("portfolio_scenario_pnl_scale");
    group.sample_size(10);
    let market = create_market_context();
    let config = FinstackConfig::default();
    let scenario = market_scenarios(1)
        .pop()
        .expect("one scale benchmark scenario");
    let mut position_counts = vec![120usize];
    if full_workflow_matrix_enabled() {
        position_counts.push(3_000);
    }

    for position_count in position_counts {
        let portfolio = create_institutional_portfolio(position_count);
        let report = scenario_pnl(
            &portfolio,
            std::slice::from_ref(&scenario),
            &market,
            &config,
        )
        .expect("scale preflight");
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].pnl.by_position.len(), position_count);
        assert!((report[0].pnl.by_position["POS_0"].amount() + 494.484701856).abs() < 0.005);
        assert_eq!(report[0].pnl.by_position["POS_1"].amount(), 0.);
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{position_count}pos")),
            &position_count,
            |bencher, _| {
                bencher.iter(|| {
                    scenario_pnl(
                        black_box(&portfolio),
                        black_box(std::slice::from_ref(&scenario)),
                        black_box(&market),
                        black_box(&config),
                    )
                    .expect("scenario P&L scale benchmark")
                });
            },
        );
    }
    group.finish();
}

fn replay_timeline(snapshot_count: usize) -> ReplayTimeline {
    let snapshots = (0..snapshot_count)
        .map(|index| {
            let date = base_date() + time::Duration::days(index as i64);
            let shift = if index % 2 == 0 { 0. } else { 0.001 };
            (date, build_market_context(date, shift))
        })
        .collect();
    ReplayTimeline::new(snapshots).expect("ordered benchmark timeline")
}

fn bench_replay_workflows(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("portfolio_replay_workflows");
    group.sample_size(10);
    let config = FinstackConfig::default();
    let pv_only = ReplayConfig {
        mode: ReplayMode::PvOnly,
        attribution_method: AttributionMethod::MetricsBased,
        valuation_options: PortfolioValuationOptions {
            strict_risk: false,
            metrics: RequestedMetrics::Only(Vec::new()),
        },
        on_error: ReplayErrorPolicy::Strict,
    };
    let metrics_attribution = ReplayConfig {
        mode: ReplayMode::FullAttribution,
        attribution_method: AttributionMethod::MetricsBased,
        valuation_options: PortfolioValuationOptions::default(),
        on_error: ReplayErrorPolicy::Strict,
    };

    let mut book_sizes = vec![40usize];
    if full_workflow_matrix_enabled() {
        book_sizes.push(300);
    }

    for position_count in book_sizes {
        let portfolio = bench_common::create_replay_portfolio(position_count);
        for snapshot_count in [20usize, 250] {
            let timeline = replay_timeline(snapshot_count);
            let shape = format!("{position_count}pos_{snapshot_count}snap");
            // USD 1mm deposit, 4% ACT/360. Closing curve is based
            // Jan 1 with D(2)=.914 and D(1)=.959. Rebase by the
            // calendar-day discount to day 19 or 249, respectively.
            for options in [&pv_only, &metrics_attribution] {
                let report = replay_portfolio(&portfolio, &timeline, options, &config)
                    .expect("replay preflight");
                assert_eq!(report.steps.len(), snapshot_count);
                assert!(report.skipped_dates.is_empty());
                let opening = &report.steps[0].valuation;
                let closing = &report.steps.last().expect("closing").valuation;
                let positions = match position_count {
                    40 => 34,
                    300 => 281,
                    _ => unreachable!(),
                };
                assert_eq!(opening.position_values.len(), positions);
                assert_eq!(closing.position_values.len(), positions);
                assert!(
                    (opening.position_values["POS_0"].value_native.amount() - 989_216.666_666_667)
                        .abs()
                        < 0.005
                );
                let expected = match snapshot_count {
                    20 => 990_248.991_073_491,
                    250 => 1_016_568.846_948_705,
                    _ => unreachable!(),
                };
                let mark = closing.position_values["POS_0"].value_native.amount();
                assert!((mark - expected).abs() < 0.005, "{shape}: {mark}");
                if matches!(options.mode, ReplayMode::FullAttribution) {
                    let attribution = report.steps[1]
                        .attribution
                        .as_ref()
                        .expect("daily attribution");
                    assert_eq!(attribution.by_position.len(), positions);
                    assert!(
                        (attribution.by_position["POS_0"].total_pnl.amount() + 970.102592955).abs()
                            < 0.005
                    );
                }
            }
            group.bench_with_input(
                BenchmarkId::new("pv_only", &shape),
                &snapshot_count,
                |bencher, _| {
                    bencher.iter(|| {
                        replay_portfolio(
                            black_box(&portfolio),
                            black_box(&timeline),
                            black_box(&pv_only),
                            black_box(&config),
                        )
                        .expect("PV-only replay benchmark")
                    });
                },
            );
            group.bench_with_input(
                BenchmarkId::new("metrics_attribution", &shape),
                &snapshot_count,
                |bencher, _| {
                    bencher.iter(|| {
                        replay_portfolio(
                            black_box(&portfolio),
                            black_box(&timeline),
                            black_box(&metrics_attribution),
                            black_box(&config),
                        )
                        .expect("metrics-attribution replay benchmark")
                    });
                },
            );
        }
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_scenario_pnl_workflows,
    bench_scenario_pnl_scale,
    bench_replay_workflows
);
criterion_main!(benches);
