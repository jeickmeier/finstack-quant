//! Verify fresh-value agreement and exact repricing counts outside timed samples.
#[path = "../../tests/common/linked.rs"]
mod linked;

use criterion::Criterion;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_portfolio::valuation::{revalue_affected, value_portfolio};
use finstack_quant_valuations::metrics::MetricId;

pub(crate) fn bench_selective_evidence(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_selective_evidence");
    let linked::LinkedBook {
        portfolio,
        opening,
        bumped,
        source,
        options,
        custom,
    } = linked::fixture();
    let default = FinstackConfig::default();
    let prior = value_portfolio(&portfolio, &opening, &default, &options).expect("opening");
    let source_only = [source];
    for (name, market, config, keys, dirty) in [
        (
            "linked_source",
            &bumped,
            &default,
            &source_only[..],
            &["P"][..],
        ),
        ("changed_grid", &opening, &custom, &[], &["P", "CASH"]),
        ("unchanged", &opening, &default, &[], &[]),
    ] {
        group.bench_function(name, |b| {
            crate::validity::bench(
                b,
                || {
                    revalue_affected(&portfolio, market, config, &options, &prior, keys)
                        .expect("selective")
                },
                |actual| {
                    let fresh =
                        value_portfolio(&portfolio, market, config, &options).expect("fresh");
                    crate::validity::valuation(
                        &portfolio,
                        actual,
                        &[MetricId::Dv01, MetricId::BucketedDv01],
                    );
                    assert_eq!(linked::repriced(&prior, actual), dirty);
                    assert_eq!(actual.total_base_currency, fresh.total_base_currency);
                    assert_eq!(actual.by_entity, fresh.by_entity);
                    assert_eq!(linked::buckets(actual), linked::buckets(&fresh));
                    let mark = actual.position_values["P"].value_native.amount();
                    let expected = if name == "linked_source" {
                        -162_015.752_774
                    } else {
                        -207_489.240_504
                    };
                    assert!((mark - expected).abs() < 1e-6, "{name}: {mark}");
                    if name == "changed_grid" {
                        assert_eq!(linked::buckets(actual), ["4y", "6y"]);
                    } else {
                        assert_eq!(linked::buckets(actual), linked::buckets(&prior));
                        assert!(!linked::buckets(actual).is_empty());
                    }
                    for (id, row) in &actual.position_values {
                        let control = &fresh.position_values[id];
                        assert_eq!(row.value_native, control.value_native);
                        assert_eq!(row.value_base, control.value_base);
                        assert_eq!(
                            row.valuation_result
                                .as_ref()
                                .expect("selective")
                                .get_measures(),
                            control
                                .valuation_result
                                .as_ref()
                                .expect("fresh")
                                .get_measures()
                        );
                    }
                },
            );
        });
    }
    group.finish();
}
