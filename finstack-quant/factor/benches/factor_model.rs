//! Hot-path benchmarks for `finstack-quant-factor`.
//!
//! Fixed-size cost of every public inner loop at one representative size.
//! Size sweeps live in `factor_model_scale.rs`.
//!
//! Legacy groups (`covariance_*`, `mapping_table_matcher`,
//! `hierarchical_matcher`, `cascade_matcher`) keep their Criterion ids so
//! `--baseline` compares stay valid.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

#[path = "support/credit_controls.rs"]
mod credit_controls;
#[path = "support/credit_lifecycle.rs"]
mod credit_lifecycle;
use credit_controls::Control;

#[path = "support/bench_utils.rs"]
mod bench_utils;
#[path = "support/fixtures.rs"]
mod fixtures;

use std::hint::black_box;

use bench_utils::bench_iter;
use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::types::{Attributes, IssuerId};
use finstack_quant_factor::credit::calibration::{
    CovarianceStrategy, CreditCalibrationConfig, CreditCalibrationInputs, CreditCalibrator,
};
use finstack_quant_factor::credit::decomposition::{decompose_levels, decompose_period};
use finstack_quant_factor::credit::hierarchy::{CreditFactorModel, IssuerBetas, IssuerProxy};
use finstack_quant_factor::{
    CurveType, FactorCovarianceMatrix, FactorId, MarketDependency, SensitivityMatrix,
};
use finstack_quant_factor::{DependencyFilter, FactorNode, HierarchicalConfig, MatchingConfig};
use fixtures::{
    CreditBook, credit_dependency, credit_hierarchical_config, factor_ids, known_issuer_attrs,
    mapping_rules, psd_matrix, unknown_issuer_attrs, zero_sensitivity_matrix,
};

fn bench_covariance_construction(c: &mut Criterion) {
    let mut group = c.benchmark_group("covariance_construction");

    {
        let n = 50;
        let ids = factor_ids(n);
        let data = psd_matrix(n);
        group.bench_with_input(BenchmarkId::new("validated", n), &n, |b, _| {
            b.iter(|| {
                let m =
                    FactorCovarianceMatrix::new(black_box(ids.clone()), black_box(data.clone()))
                        .unwrap();
                black_box(m);
            })
        });
    }

    group.finish();
}

fn bench_covariance_lookups(c: &mut Criterion) {
    let mut group = c.benchmark_group("covariance_lookups");

    {
        let n = 50;
        let ids = factor_ids(n);
        let data = psd_matrix(n);
        let matrix = FactorCovarianceMatrix::new(ids.clone(), data).unwrap();
        assert!((matrix.covariance_at(0, 1) - 0.15).abs() < 1e-12);
        assert!((matrix.correlation(&ids[0], &ids[1]).unwrap() - 0.15).abs() < 1e-12);
        let id_a = &ids[0];
        let id_b = &ids[n / 2];
        assert!((matrix.correlation(id_a, id_b).unwrap() - 0.011538461538461539).abs() < 1e-12);

        group.bench_with_input(BenchmarkId::new("variance", n), &n, |b, _| {
            b.iter(|| black_box(matrix.variance(black_box(id_a))))
        });

        group.bench_with_input(BenchmarkId::new("covariance", n), &n, |b, _| {
            b.iter(|| black_box(matrix.covariance(black_box(id_a), black_box(id_b))))
        });

        group.bench_with_input(BenchmarkId::new("correlation", n), &n, |b, _| {
            b.iter(|| black_box(matrix.correlation(black_box(id_a), black_box(id_b))))
        });
    }

    group.finish();
}

fn bench_covariance_batch_lookups(c: &mut Criterion) {
    let mut group = c.benchmark_group("covariance_batch_lookups");

    {
        let n = 50;
        let ids = factor_ids(n);
        let data = psd_matrix(n);
        let matrix = FactorCovarianceMatrix::new(ids.clone(), data).unwrap();
        assert!((matrix.covariance_at(0, 1) - 0.15).abs() < 1e-12);
        assert!((matrix.correlation(&ids[0], &ids[1]).unwrap() - 0.15).abs() < 1e-12);

        group.bench_with_input(BenchmarkId::new("all_variances", n), &n, |b, _| {
            b.iter(|| {
                let vars: Vec<f64> = ids.iter().map(|id| matrix.variance(id).unwrap()).collect();
                black_box(vars);
            })
        });

        group.bench_with_input(BenchmarkId::new("all_correlations", n), &n, |b, _| {
            b.iter(|| {
                let mut corrs = Vec::with_capacity(n * (n - 1) / 2);
                for i in 0..n {
                    for j in (i + 1)..n {
                        corrs.push(matrix.correlation(&ids[i], &ids[j]).unwrap());
                    }
                }
                black_box(corrs);
            })
        });
    }

    group.finish();
}

fn bench_mapping_table_matcher(c: &mut Criterion) {
    let mut group = c.benchmark_group("mapping_table_matcher");

    {
        let n = 50;
        let rules = mapping_rules(n);
        let matcher = MatchingConfig::MappingTable(rules).build_matcher();
        let attrs = Attributes::default();

        let first_dep = MarketDependency::Curve {
            id: finstack_quant_core::types::CurveId::new("CURVE-0"),
            curve_type: CurveType::Discount,
        };
        assert_eq!(
            matcher.match_factor(&first_dep, &attrs).unwrap().unwrap()[0]
                .factor_id
                .as_str(),
            "Factor-0"
        );
        group.bench_with_input(BenchmarkId::new("hit_first", n), &n, |b, _| {
            b.iter(|| {
                black_box(
                    matcher
                        .match_factor(black_box(&first_dep), &attrs)
                        .expect("matching"),
                )
            })
        });

        let last_dep = MarketDependency::Curve {
            id: finstack_quant_core::types::CurveId::new(format!("CURVE-{}", n - 1)),
            curve_type: CurveType::Discount,
        };
        assert_eq!(
            matcher.match_factor(&last_dep, &attrs).unwrap().unwrap()[0]
                .factor_id
                .as_str(),
            "Factor-49"
        );
        group.bench_with_input(BenchmarkId::new("hit_last", n), &n, |b, _| {
            b.iter(|| {
                black_box(
                    matcher
                        .match_factor(black_box(&last_dep), &attrs)
                        .expect("matching"),
                )
            })
        });

        let miss_dep = MarketDependency::Curve {
            id: finstack_quant_core::types::CurveId::new("CURVE-MISSING"),
            curve_type: CurveType::Discount,
        };
        group.bench_with_input(BenchmarkId::new("miss", n), &n, |b, _| {
            b.iter(|| {
                black_box(
                    matcher
                        .match_factor(black_box(&miss_dep), &attrs)
                        .expect("matching"),
                )
            })
        });
    }

    group.finish();
}

fn bench_hierarchical_matcher(c: &mut Criterion) {
    let mut group = c.benchmark_group("hierarchical_matcher");

    let build_tree = |depth: usize, branching: usize| -> FactorNode {
        fn build_level(depth: usize, branching: usize, prefix: &str) -> FactorNode {
            if depth == 0 {
                return FactorNode {
                    factor_id: Some(FactorId::new(format!("{prefix}-leaf"))),
                    filter: finstack_quant_factor::AttributeFilter::default(),
                    children: vec![],
                };
            }
            let children = (0..branching)
                .map(|i| {
                    let child_prefix = format!("{prefix}-{i}");
                    let filter = finstack_quant_factor::AttributeFilter {
                        tags: vec![format!("sector-{i}")],
                        meta: vec![],
                    };
                    let mut node = build_level(depth - 1, branching, &child_prefix);
                    node.filter = filter;
                    node
                })
                .collect();
            FactorNode {
                factor_id: Some(FactorId::new(format!("{prefix}-node"))),
                filter: finstack_quant_factor::AttributeFilter::default(),
                children,
            }
        }
        build_level(depth, branching, "root")
    };

    let configs = [
        ("shallow_2x3", 2, 3),
        ("medium_3x3", 3, 3),
        ("deep_4x2", 4, 2),
    ];

    let dep = MarketDependency::Curve {
        id: finstack_quant_core::types::CurveId::new("USD-OIS"),
        curve_type: CurveType::Discount,
    };

    for (name, depth, branching) in configs {
        let root = build_tree(depth, branching);
        let matcher = MatchingConfig::Hierarchical(HierarchicalConfig {
            dependency_filter: DependencyFilter::default(),
            root,
        })
        .build_matcher();

        let attrs_hit = Attributes::default().with_tag("sector-0");

        bench_iter(&mut group, format!("{name}_hit"), || {
            let _ = black_box(
                matcher
                    .match_factor(black_box(&dep), &attrs_hit)
                    .expect("matching"),
            );
        });

        let attrs_miss = Attributes::default().with_tag("nonexistent");

        bench_iter(&mut group, format!("{name}_fallback"), || {
            let _ = black_box(
                matcher
                    .match_factor(black_box(&dep), &attrs_miss)
                    .expect("matching"),
            );
        });
    }

    group.finish();
}

fn bench_cascade_matcher(c: &mut Criterion) {
    let mut group = c.benchmark_group("cascade_matcher");

    let exact_rules = vec![finstack_quant_factor::MappingRule {
        dependency_filter: finstack_quant_factor::DependencyFilter {
            dependency_type: Some(finstack_quant_factor::DependencyType::Credit),
            curve_type: None,
            id: Some("ACME-HAZARD".into()),
        },
        attribute_filter: finstack_quant_factor::AttributeFilter::default(),
        factor_id: FactorId::new("ACME-Specific"),
    }];

    let fallback_rules = vec![finstack_quant_factor::MappingRule {
        dependency_filter: finstack_quant_factor::DependencyFilter {
            dependency_type: Some(finstack_quant_factor::DependencyType::Credit),
            curve_type: None,
            id: None,
        },
        attribute_filter: finstack_quant_factor::AttributeFilter::default(),
        factor_id: FactorId::new("Generic-Credit"),
    }];

    let cascade = MatchingConfig::Cascade(vec![
        MatchingConfig::MappingTable(exact_rules),
        MatchingConfig::MappingTable(fallback_rules),
    ])
    .build_matcher();
    let attrs = Attributes::default();

    let exact_dep = MarketDependency::CreditCurve {
        id: finstack_quant_core::types::CurveId::new("ACME-HAZARD"),
    };
    assert_eq!(
        cascade.match_factor(&exact_dep, &attrs).unwrap().unwrap()[0]
            .factor_id
            .as_str(),
        "ACME-Specific"
    );
    bench_iter(&mut group, "hit_first_stage", || {
        let _ = black_box(
            cascade
                .match_factor(black_box(&exact_dep), &attrs)
                .expect("matching"),
        );
    });

    let fallback_dep = MarketDependency::CreditCurve {
        id: finstack_quant_core::types::CurveId::new("OTHER-HAZARD"),
    };
    assert_eq!(
        cascade
            .match_factor(&fallback_dep, &attrs)
            .unwrap()
            .unwrap()[0]
            .factor_id
            .as_str(),
        "Generic-Credit"
    );
    bench_iter(&mut group, "hit_second_stage", || {
        let _ = black_box(
            cascade
                .match_factor(black_box(&fallback_dep), &attrs)
                .expect("matching"),
        );
    });

    let miss_dep = MarketDependency::Spot {
        id: "EQUITY".into(),
    };
    bench_iter(&mut group, "miss_all_stages", || {
        let _ = black_box(
            cascade
                .match_factor(black_box(&miss_dep), &attrs)
                .expect("matching"),
        );
    });

    group.finish();
}

fn bench_credit_calibration(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_calibration");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(10);
    }

    let book = CreditBook::representative();
    for (case, fixture, book) in [
        ("globally_off_full_sample/50x36x3", "off50", book.clone()),
        (
            "globally_off_diagonal/50x36x3",
            "off50",
            book.clone().with_strategy(CovarianceStrategy::Diagonal),
        ),
        (
            "globally_off_ledoit_wolf/50x36x3",
            "off50",
            book.clone().with_strategy(CovarianceStrategy::LedoitWolf),
        ),
        ("globally_off_dts/50x36x3", "dts50", book.clone().with_dts()),
        (
            "issuer_beta_full_sample/50x36x3",
            "on50",
            book.clone().with_issuer_beta(),
        ),
    ] {
        book.preflight(fixture);
        let prepare = || book.inputs.clone();
        let request = |inputs| black_box(book.request(inputs));
        group.bench_function(case, |b| {
            b.iter_batched(prepare, request, BatchSize::SmallInput)
        });
    }
    // Time deserialization of the entire decimal request through construction
    // of the validated model. The wire bytes are fixed outside the timer.
    let wire = serde_json::to_string(&(&book.config, &book.inputs)).unwrap();
    let request = || {
        let (config, inputs): (CreditCalibrationConfig, CreditCalibrationInputs) =
            serde_json::from_str(black_box(&wire)).unwrap();
        CreditCalibrator::new(config).calibrate(inputs).unwrap()
    };
    let expected = Control::load("off50");
    let check = |model: &CreditFactorModel| expected.check(model, &book.config, &book.inputs);
    check(&request());
    group.bench_function("request_json/50x36x3", |b| b.iter(request));

    group.finish();
}

fn bench_credit_decomposition(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_decomposition");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(20);
    }

    let book = CreditBook::representative();
    let expected = Control::load("off50");
    let model = book.calibrate();
    let as_of = book.inputs.as_of;
    let generic = *book.inputs.generic_factor.values.last().unwrap();
    let spreads = &book.inputs.as_of_spreads;

    let t0 = decompose_levels(&model, spreads, generic, as_of, None).unwrap();
    expected.snapshot(&t0);
    group.bench_function("decompose_levels/50", |b| {
        b.iter(|| {
            black_box(decompose_levels(&model, black_box(spreads), generic, as_of, None).unwrap())
        })
    });

    assert!((t0.generic - 95.60152120014166).abs() < 1e-10);
    assert!((t0.by_level[0].values["IG"] - 68.45140744818073).abs() < 1e-10);
    let spreads_t1 = serde_json::from_str(include_str!("support/credit_t1.json")).unwrap();
    let t1_date = as_of.next_day().expect("next day");
    let t1 = decompose_levels(&model, &spreads_t1, 0.009760152120014166, t1_date, None).unwrap();
    let check = decompose_period(&t0, &t1).unwrap();
    #[derive(serde::Deserialize)]
    struct Period {
        levels: Vec<std::collections::BTreeMap<String, f64>>,
        adder: Vec<f64>,
        delta: Vec<std::collections::BTreeMap<String, f64>>,
        change: Vec<f64>,
    }
    let reference: Period =
        serde_json::from_str(include_str!("support/credit_controls/period.json")).unwrap();
    assert_eq!(check.from, as_of);
    assert_eq!(check.to, t1_date);
    assert!(check.entered_issuers.is_empty() && check.exited_issuers.is_empty());
    assert_eq!(check.by_level.len(), reference.delta.len());
    assert_eq!(t1.by_level.len(), reference.levels.len());
    for (idx, level) in check.by_level.iter().enumerate() {
        assert!(
            level.entered_buckets.is_empty()
                && level.exited_buckets.is_empty()
                && level.changed_membership.is_empty()
        );
        credit_controls::bucket(&t1.by_level[idx].values, &reference.levels[idx]);
        credit_controls::bucket(&level.deltas, &reference.delta[idx]);
    }
    assert_eq!(check.d_adder.len(), reference.change.len());
    assert_eq!(t1.adder.len(), reference.adder.len());
    for (idx, id) in spreads.keys().enumerate() {
        assert!((t1.adder[id] - reference.adder[idx]).abs() < 1e-10);
        assert!((check.d_adder[id] - reference.change[idx]).abs() < 1e-10);
    }
    assert!((check.d_generic - 2.).abs() < 1e-10);
    assert!((check.by_level[0].deltas["IG"] - 3.).abs() < 1e-10);
    group.bench_function("decompose_period/50", |b| {
        b.iter(|| black_box(decompose_period(black_box(&t0), black_box(&t1)).unwrap()))
    });

    group.finish();
}

fn bench_credit_hierarchical_matcher(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_hierarchical_matcher");

    let matcher =
        MatchingConfig::CreditHierarchical(credit_hierarchical_config(200)).build_matcher();
    let known_dep = credit_dependency("ISSUER-0000-HAZARD");
    let known_attrs = known_issuer_attrs(0);
    let hits = matcher
        .match_factor(&known_dep, &known_attrs)
        .unwrap()
        .expect("credit hit");
    assert_eq!(hits[0].factor_id.as_str(), "credit::generic");
    assert_eq!(hits[0].beta, 0.9);
    group.bench_function("known_issuer/200", |b| {
        b.iter(|| {
            black_box(
                matcher
                    .match_factor(black_box(&known_dep), black_box(&known_attrs))
                    .unwrap(),
            )
        })
    });

    let last_dep = credit_dependency("ISSUER-0199-HAZARD");
    let last_attrs = known_issuer_attrs(199);
    let hits = matcher
        .match_factor(&last_dep, &last_attrs)
        .unwrap()
        .expect("credit hit");
    assert_eq!(hits[0].factor_id.as_str(), "credit::generic");
    assert_eq!(hits[0].beta, 0.9);
    group.bench_function("known_issuer_last/200", |b| {
        b.iter(|| {
            black_box(
                matcher
                    .match_factor(black_box(&last_dep), black_box(&last_attrs))
                    .unwrap(),
            )
        })
    });

    let unknown_dep = credit_dependency("NEWCO-HAZARD");
    let unknown_attrs = unknown_issuer_attrs();
    assert!(matches!(
        matcher.match_factor(&unknown_dep, &unknown_attrs),
        Err(finstack_quant_factor::FactorMatchError::UnmatchedCreditIssuer { .. })
    ));
    group.bench_function("unauthorized_name/200", |b| {
        b.iter(|| {
            black_box(
                matcher
                    .match_factor(black_box(&unknown_dep), black_box(&unknown_attrs))
                    .unwrap_err(),
            )
        })
    });
    let mut authorized = credit_hierarchical_config(200);
    authorized.proxies.insert(
        IssuerId::new("NEWCO"),
        IssuerProxy {
            tags: authorized.issuer_betas[0].tags.clone(),
            betas: IssuerBetas {
                pc: 1.,
                levels: vec![1.; 3],
            },
            source: "credit committee".into(),
            spread_duration: Some(5.),
        },
    );
    let matcher = MatchingConfig::CreditHierarchical(authorized).build_matcher();
    let hits = matcher
        .match_factor(&unknown_dep, &unknown_attrs)
        .unwrap()
        .expect("credit hit");
    assert_eq!(hits[0].factor_id.as_str(), "credit::generic");
    assert_eq!(hits[0].beta, 1.0);
    assert_eq!(hits.len(), 4);
    assert_eq!(
        hits[3].factor_id.as_str(),
        "credit::level2::Rating.Region.Sector::IG.NA.FIN"
    );
    group.bench_function("explicit_proxy/200", |b| {
        b.iter(|| {
            black_box(
                matcher
                    .match_factor(black_box(&unknown_dep), black_box(&unknown_attrs))
                    .unwrap(),
            )
        })
    });

    let miss_dep = MarketDependency::Spot {
        id: "EQUITY".into(),
    };
    group.bench_function("non_credit_miss/200", |b| {
        b.iter(|| {
            black_box(
                matcher
                    .match_factor(black_box(&miss_dep), black_box(&known_attrs))
                    .unwrap(),
            )
        })
    });

    let config = credit_hierarchical_config(200);
    group.bench_function("enumerate_factor_ids/200", |b| {
        b.iter(|| black_box(config.enumerate_factor_ids()))
    });

    group.finish();
}

fn bench_sensitivity_matrix(c: &mut Criterion) {
    let mut group = c.benchmark_group("sensitivity_matrix");

    let n_pos = 1_000;
    let n_fac = 50;
    let position_ids: Vec<String> = (0..n_pos).map(|i| format!("P{i}")).collect();
    let ids = factor_ids(n_fac);

    group.bench_function("zeros/1000x50", |b| {
        b.iter(|| black_box(SensitivityMatrix::zeros(position_ids.clone(), ids.clone())))
    });

    let mut matrix = zero_sensitivity_matrix(n_pos, n_fac);
    matrix.set_delta(999, 49, 10.48);
    assert_eq!(matrix.position_deltas(999).unwrap()[49], 10.48);
    assert_eq!(matrix.factor_deltas(49).unwrap()[999], 10.48);
    group.bench_function("fill_set_delta/1000x50", |b| {
        b.iter(|| {
            for p in 0..n_pos {
                for f in 0..n_fac {
                    matrix.set_delta(p, f, (p + f) as f64 * 0.01);
                }
            }
            black_box(matrix.as_slice()[0]);
        })
    });

    group.bench_function("all_position_deltas/1000x50", |b| {
        b.iter(|| {
            for p in 0..n_pos {
                black_box(matrix.position_deltas(p).unwrap());
            }
        })
    });

    group.bench_function("all_factor_deltas/1000x50", |b| {
        b.iter(|| {
            let cols: Vec<Vec<f64>> = (0..n_fac)
                .map(|f| matrix.factor_deltas(f).unwrap())
                .collect();
            black_box(cols);
        })
    });

    group.finish();
}

fn bench_credit_validate(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_validate");
    let book = CreditBook::representative();
    let expected = Control::load("off50");
    let model = book.calibrate();
    let json = model.to_json().unwrap();
    let restored = CreditFactorModel::from_json(&json).unwrap();
    expected.check(&restored, &book.config, &book.inputs);
    assert!((restored.anchor_state.by_level[0].values["IG"] - 68.45140744818073).abs() < 1e-10);
    group.bench_function("restore_replay/50", |b| {
        b.iter(|| black_box(CreditFactorModel::from_json(black_box(&json)).unwrap()))
    });
    group.bench_function("model_validate/50", |b| {
        b.iter(|| {
            model.validate().unwrap();
            black_box(());
        })
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_covariance_construction,
    bench_covariance_lookups,
    bench_covariance_batch_lookups,
    bench_mapping_table_matcher,
    bench_hierarchical_matcher,
    bench_cascade_matcher,
    bench_credit_calibration,
    bench_credit_decomposition,
    bench_credit_hierarchical_matcher,
    bench_sensitivity_matrix,
    bench_credit_validate,
    credit_lifecycle::benchmark,
    credit_lifecycle::readers,
);
criterion_main!(benches);
