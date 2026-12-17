//! Compare fresh bond schema compilation and validation with a warmed lookup.

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_core::schema::{ValidatorCache, find_schema_artifact};
use finstack_quant_valuations::schema::{artifacts_slice, validate};
use std::hint::black_box;

mod support;

fn bench_validator_cache(c: &mut Criterion) {
    let selector = "bond.schema.json";
    let artifact = find_schema_artifact(artifacts_slice(), selector).expect("bond schema");
    let schema = artifact.generate().expect("render bond schema");
    let bond = schema["examples"].get(0).expect("published bond example");
    let cache = ValidatorCache::new(
        artifacts_slice()
            .iter()
            .chain(finstack_quant_cashflows::schema::ARTIFACTS.iter())
            .chain(finstack_quant_core::schema::ARTIFACTS.iter()),
    );

    c.bench_function("validator_cache/compile_and_validate", |b| {
        support::bench(
            b,
            || {
                let validator = cache
                    .build_validator(black_box(&schema))
                    .expect("compile bond");
                cache.collect_failures(&validator, &schema, black_box(bond))
            },
            |failures| assert!(failures.is_empty(), "{failures:?}"),
        );
    });
    c.bench_function("validator_cache/warm_lookup_and_validate", |b| {
        // The untimed preflight in support::bench warms the production cache.
        support::bench(
            b,
            || validate(black_box(selector), black_box(bond)).expect("validate bond"),
            |failures| assert!(failures.is_empty(), "{failures:?}"),
        );
    });
}

criterion_group!(benches, bench_validator_cache);
criterion_main!(benches);
