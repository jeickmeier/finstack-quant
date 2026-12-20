//! Cold and warm checks use separate model instances. Calibration/restore
//! and clones in batched setup are outside the first-read intervals.

use crate::{Control, CreditBook};
use criterion::{BatchSize, Criterion};
use finstack_quant_core::{Error, Result};
use finstack_quant_factor::credit::decomposition::{LevelsAtDate, decompose_levels};
use finstack_quant_factor::credit::hierarchy::CreditFactorModel;
use std::hint::black_box;

fn read(book: &CreditBook, model: &CreditFactorModel) -> LevelsAtDate {
    decompose_levels(
        model,
        &book.inputs.as_of_spreads,
        *book.inputs.generic_factor.values.last().unwrap(),
        book.inputs.as_of,
        None,
    )
    .unwrap()
}

fn reject(model: &mut CreditFactorModel) -> Result<()> {
    model.anchor_state.pc = 97.;
    model.validate()
}

fn require_failure(result: Result<()>) {
    assert!(
        matches!(result,Err(Error::Validation(ref message)) if message.contains("disagrees with its recorded calibration")),
        "{result:?}"
    );
}

pub(crate) fn benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_lifecycle");
    let book = CreditBook::representative();
    let expected = Control::load("off50");
    let fresh = book.calibrate();
    let json = fresh.to_json().unwrap();
    let restore = || CreditFactorModel::from_json(black_box(&json)).unwrap();
    let restored = restore();
    group.bench_function("serialize/50", |b| b.iter(|| fresh.to_json().unwrap()));

    for (origin, model) in [("fresh", &fresh), ("restored", &restored)] {
        let cold = format!("first_{origin}");
        let warm = format!("warm_{origin}");
        let prepare = || {
            if origin == "fresh" {
                book.calibrate()
            } else {
                restore()
            }
        };
        let first = |new: &mut CreditFactorModel| read(&book, new);
        let request = || read(&book, model);
        expected.snapshot(&request());
        expected.snapshot(&request());
        group.bench_function(format!("{cold}/50"), |b| {
            b.iter_batched_ref(prepare, first, BatchSize::SmallInput)
        });
        group.bench_function(format!("{warm}/50"), |b| b.iter(request));
    }

    // Optional derived histories can be dropped. A changed anchor must
    // fail even if a successful validation and a basis are already cached.
    let remove = |model: &mut CreditFactorModel| {
        model.factor_histories = None;
        read(&book, model)
    };
    let mut edited = fresh.clone();
    expected.snapshot(&remove(&mut edited));
    expected.snapshot(&read(&book, &edited));
    group.bench_function("remove_histories/50", |b| {
        b.iter_batched_ref(|| fresh.clone(), remove, BatchSize::SmallInput)
    });
    let mut failed = fresh.clone();
    require_failure(reject(&mut failed));
    require_failure(failed.validate());
    group.bench_function("change_anchor/50", |b| {
        b.iter_batched_ref(|| fresh.clone(), reject, BatchSize::SmallInput)
    });
    group.bench_function("cached_failure/50", |b| b.iter(|| failed.validate()));
    group.finish();
}

// These wall times include the scoped threads, start barrier and joins.
// Every reader sees the same model. A changed artifact requires just one
// replay and one new basis across all readers.
fn simultaneous(book: &CreditBook, model: &CreditFactorModel) -> Vec<LevelsAtDate> {
    const READERS: usize = 4;
    let barrier = std::sync::Barrier::new(READERS);
    std::thread::scope(|scope| {
        let readers = (0..READERS)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    read(book, model)
                })
            })
            .collect::<Vec<_>>();
        readers
            .into_iter()
            .map(|reader| reader.join().unwrap())
            .collect()
    })
}

pub(crate) fn readers(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_readers");
    let book = CreditBook::representative();
    let expected = Control::load("off50");
    let warm = book.calibrate();
    expected.snapshot(&read(&book, &warm));
    let prepare = || {
        let mut changed = warm.clone();
        changed.factor_histories = None;
        changed
    };
    for model in [&warm, &prepare()] {
        for snapshot in simultaneous(&book, model) {
            expected.snapshot(&snapshot);
        }
    }
    group.bench_function("warm_4/50", |b| b.iter(|| simultaneous(&book, &warm)));
    group.bench_function("changed_4/50", |b| {
        b.iter_batched_ref(
            prepare,
            |model| simultaneous(&book, model),
            BatchSize::SmallInput,
        )
    });
    group.finish();
}
