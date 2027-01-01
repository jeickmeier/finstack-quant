//! End-to-end demand and price studies. Dense accounts include both inverse
//! matrices and linkage statistics. Sparse cases return only the named outputs.

use crate::io_accounts::{accounts, sparse};
use criterion::Criterion;
use finstack_quant_econ::{leontief, sparse_io};
use std::hint::black_box;

pub(super) fn systems(c: &mut Criterion) {
    let mut group = c.benchmark_group("sparse_io");
    let dense = accounts();
    group.bench_function("dense_accounts_128", |b| {
        b.iter(|| leontief(black_box(&dense)).expect("balanced sector pairs"));
    });

    for (name, spec) in [
        ("blocked_all_128", sparse(128, None, false, false)),
        (
            "selected_128",
            sparse(128, Some(vec![0, 1, 126, 127]), false, false),
        ),
        ("grouped_128", sparse(128, None, true, false)),
        (
            "selected_8002",
            sparse(8002, Some(vec![0, 1, 8000, 8001]), false, false),
        ),
        ("grouped_price_8002", sparse(8002, None, true, true)),
    ] {
        group.bench_function(name, |b| {
            b.iter(|| sparse_io(black_box(&spec)).expect("productive sparse pairs"));
        });
    }
    group.finish();
}
