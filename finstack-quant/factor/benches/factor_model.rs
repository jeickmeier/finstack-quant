//! Lookups, matchers and the calibrated credit model of `finstack-quant-factor`.
//!
//! Single lookups and matches run at one size. Whole-model operations run on
//! books of 25, 100 and 500 issuers. Construction, calibration and batch sweeps
//! live in `factor_model_scale.rs`.

#[path = "support/bench_utils.rs"]
mod bench_utils;
#[path = "support/covariance.rs"]
mod covariance;
#[path = "support/credit_book.rs"]
mod credit_book;
#[path = "support/credit_lifecycle.rs"]
mod credit_lifecycle;
#[path = "support/fixtures.rs"]
mod fixtures;

use std::collections::BTreeMap;
use std::hint::black_box;

use bench_utils::bench_iter;
use covariance::{factor_ids, psd_matrix};
use credit_book::{ISSUER_COUNTS, MONTHS, credit_config, credit_inputs, issuer_tags};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::random::Pcg64Rng;
use finstack_quant_core::types::{Attributes, IssuerId};
use finstack_quant_factor::credit::calibration::{CreditCalibrationInputs, CreditCalibrator};
use finstack_quant_factor::credit::decomposition::{decompose_levels, decompose_period};
use finstack_quant_factor::credit::hierarchy::{CreditFactorModel, IssuerBetas, IssuerProxy};
use finstack_quant_factor::{
    CurveType, DependencyFilter, FactorCovarianceMatrix, FactorId, FactorNode, HierarchicalConfig,
    ISSUER_ID_META_KEY, MarketDependency, MatchingConfig,
};
use fixtures::{credit_dependency, credit_hierarchical_config, known_issuer_attrs, mapping_rules};

/// Three-level model with the shared configuration.
fn calibrate(inputs: &CreditCalibrationInputs) -> CreditFactorModel {
    CreditCalibrator::new(credit_config(3))
        .calibrate(inputs.clone())
        .expect("calibrate book")
}

fn bench_covariance_lookups(c: &mut Criterion) {
    let mut group = c.benchmark_group("covariance_lookups");

    {
        let n = 50;
        let ids = factor_ids(n);
        let data = psd_matrix(n);
        let matrix = FactorCovarianceMatrix::new(ids.clone(), data).unwrap();
        let id_a = &ids[0];
        let id_b = &ids[n / 2];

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

fn bench_mapping_table_matcher(c: &mut Criterion) {
    let mut group = c.benchmark_group("mapping_table_matcher");

    {
        let n = 50;
        let rules = mapping_rules(n);
        let axis: Vec<_> = rules.iter().map(|rule| rule.factor_id.clone()).collect();
        let matcher = MatchingConfig::MappingTable(rules)
            .build_matcher(&axis)
            .expect("table");
        let attrs = Attributes::default();

        let first_dep = MarketDependency::Curve {
            id: finstack_quant_core::types::CurveId::new("CURVE-0"),
            curve_type: CurveType::Discount,
        };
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

    let build_tree = |depth: usize, branching: usize, axis: &mut Vec<FactorId>| -> FactorNode {
        fn build_level(
            depth: usize,
            branching: usize,
            prefix: &str,
            axis: &mut Vec<FactorId>,
        ) -> FactorNode {
            if depth == 0 {
                let leaf = FactorId::new(format!("{prefix}-leaf"));
                axis.push(leaf.clone());
                return FactorNode {
                    factor_id: Some(leaf),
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
                    let mut node = build_level(depth - 1, branching, &child_prefix, axis);
                    node.filter = filter;
                    node
                })
                .collect();
            let id = FactorId::new(format!("{prefix}-node"));
            axis.push(id.clone());
            FactorNode {
                factor_id: Some(id),
                filter: finstack_quant_factor::AttributeFilter::default(),
                children,
            }
        }
        build_level(depth, branching, "root", axis)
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
        let mut axis = Vec::new();
        let root = build_tree(depth, branching, &mut axis);
        let matcher = MatchingConfig::Hierarchical(HierarchicalConfig {
            dependency_filter: DependencyFilter::default(),
            root,
        })
        .build_matcher(&axis)
        .expect("tree");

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
    .build_matcher(&[
        FactorId::new("ACME-Specific"),
        FactorId::new("Generic-Credit"),
    ])
    .expect("cascade");
    let attrs = Attributes::default();

    let exact_dep = MarketDependency::CreditCurve {
        id: finstack_quant_core::types::CurveId::new("ACME-HAZARD"),
    };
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

/// Spreads one day later: a small common widening plus issuer noise.
fn next_day_spreads(inputs: &CreditCalibrationInputs) -> BTreeMap<IssuerId, f64> {
    let mut rng = Pcg64Rng::new(2023, 0);
    inputs
        .as_of_spreads
        .iter()
        .map(|(issuer, spread)| {
            let step = rng.normal(0.005, 0.01).expect("normal draw");
            (issuer.clone(), spread * step.exp())
        })
        .collect()
}

fn bench_credit_decomposition(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_decomposition");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(20);
    }

    for n in ISSUER_COUNTS {
        let inputs = credit_inputs(n, MONTHS, 3);
        let model = calibrate(&inputs);
        let as_of = inputs.as_of;
        let generic = *inputs.generic_factor.values.last().expect("generic values");
        let t0 = decompose_levels(&model, &inputs.as_of_spreads, generic, as_of, None)
            .expect("levels at the anchor");
        let t1 = decompose_levels(
            &model,
            &next_day_spreads(&inputs),
            generic * 1.005,
            as_of.next_day().expect("next day"),
            None,
        )
        .expect("levels one day later");
        let period = decompose_period(&t0, &t1).expect("one-day change");
        assert_eq!(period.by_level.len(), 3);
        assert_eq!(period.d_adder.len(), n);
        group.bench_function(format!("decompose_period/{n}x{MONTHS}x3"), |b| {
            b.iter(|| {
                black_box(decompose_period(black_box(&t0), black_box(&t1)).expect("one-day change"))
            })
        });
    }

    group.finish();
}

fn bench_credit_hierarchical_matcher(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_hierarchical_matcher");

    let matcher = MatchingConfig::CreditHierarchical(credit_hierarchical_config(200))
        .build_matcher(&fixtures::credit_factor_ids())
        .expect("credit");
    let known_dep = credit_dependency("ISSUER-0000-HAZARD");
    let known_attrs = known_issuer_attrs(0);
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
    let unknown_attrs = Attributes::default()
        .with_meta(ISSUER_ID_META_KEY, "NEWCO")
        .with_meta("credit::rating", "HY")
        .with_meta("credit::region", "NA")
        .with_meta("credit::sector", "UTIL");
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
            tags: issuer_tags(0, 3),
            betas: IssuerBetas {
                pc: 1.,
                levels: vec![1.; 3],
            },
            source: "credit committee".into(),
            spread_duration: Some(5.),
        },
    );
    let matcher = MatchingConfig::CreditHierarchical(authorized)
        .build_matcher(&fixtures::credit_factor_ids())
        .expect("credit");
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

    group.finish();
}

fn bench_credit_validate(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_validate");
    for n in ISSUER_COUNTS {
        let json = calibrate(&credit_inputs(n, MONTHS, 3))
            .to_json()
            .expect("serialize model");
        group.bench_function(format!("restore_replay/{n}x{MONTHS}x3"), |b| {
            b.iter(|| {
                black_box(CreditFactorModel::from_json(black_box(&json)).expect("restore model"))
            })
        });
    }
    // A calibrated model is already checked, so this reads the kept outcome.
    let model = calibrate(&credit_inputs(100, MONTHS, 3));
    group.bench_function("model_validate/100x36x3", |b| {
        b.iter(|| {
            model.validate().expect("valid model");
            black_box(());
        })
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_covariance_lookups,
    bench_mapping_table_matcher,
    bench_hierarchical_matcher,
    bench_cascade_matcher,
    bench_credit_decomposition,
    bench_credit_hierarchical_matcher,
    bench_credit_validate,
    credit_lifecycle::benchmark,
    credit_lifecycle::readers,
);
criterion_main!(benches);
