//! First and repeated reads of a calibrated model, and reads after an edit.
//!
//! A model checks its recorded calibration once and keeps the outcome. First
//! reads therefore get a new model, built or restored in untimed setup.

use std::hint::black_box;

use criterion::{BatchSize, Criterion};
use finstack_quant_core::Result;
use finstack_quant_factor::credit::calibration::CreditCalibrationInputs;
use finstack_quant_factor::credit::decomposition::{LevelsAtDate, decompose_levels};
use finstack_quant_factor::credit::hierarchy::CreditFactorModel;

use crate::calibrate;
use crate::credit_book::{ISSUER_COUNTS, MONTHS, credit_inputs};

fn read(inputs: &CreditCalibrationInputs, model: &CreditFactorModel) -> LevelsAtDate {
    decompose_levels(
        model,
        &inputs.as_of_spreads,
        *inputs.generic_factor.values.last().expect("generic values"),
        inputs.as_of,
        None,
    )
    .expect("decompose levels")
}

fn change_anchor(model: &mut CreditFactorModel) -> Result<()> {
    model.anchor_state.pc = 97.;
    model.validate()
}

pub(crate) fn benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_lifecycle");
    for n in ISSUER_COUNTS {
        let size = format!("{n}x{MONTHS}x3");
        let inputs = credit_inputs(n, MONTHS, 3);
        let fresh = calibrate(&inputs);
        let json = fresh.to_json().expect("serialize model");
        let restore = || CreditFactorModel::from_json(black_box(&json)).expect("restore model");
        let restored = restore();
        group.bench_function(format!("serialize/{size}"), |b| {
            b.iter(|| fresh.to_json().expect("serialize model"))
        });

        for (origin, model) in [("fresh", &fresh), ("restored", &restored)] {
            let prepare = || {
                if origin == "fresh" {
                    calibrate(&inputs)
                } else {
                    restore()
                }
            };
            group.bench_function(format!("first_{origin}/{size}"), |b| {
                b.iter_batched_ref(prepare, |new| read(&inputs, new), BatchSize::SmallInput)
            });
            // Do the one-time check outside the timer.
            read(&inputs, model);
            group.bench_function(format!("warm_{origin}/{size}"), |b| {
                b.iter(|| read(&inputs, model))
            });
        }

        // Without its derived histories a model is still valid but is checked again.
        group.bench_function(format!("remove_histories/{size}"), |b| {
            b.iter_batched_ref(
                || fresh.clone(),
                |model| {
                    model.factor_histories = None;
                    read(&inputs, model)
                },
                BatchSize::SmallInput,
            )
        });
        change_anchor(&mut fresh.clone()).expect_err("an edited anchor is rejected");
        group.bench_function(format!("change_anchor/{size}"), |b| {
            b.iter_batched_ref(|| fresh.clone(), change_anchor, BatchSize::SmallInput)
        });
    }

    let mut failed = calibrate(&credit_inputs(100, MONTHS, 3));
    change_anchor(&mut failed).expect_err("an edited anchor is rejected");
    group.bench_function("cached_failure/100x36x3", |b| b.iter(|| failed.validate()));
    group.finish();
}

/// Four threads read one model. The time includes starting and joining them.
fn simultaneous(inputs: &CreditCalibrationInputs, model: &CreditFactorModel) -> Vec<LevelsAtDate> {
    const READERS: usize = 4;
    let barrier = std::sync::Barrier::new(READERS);
    std::thread::scope(|scope| {
        let readers = (0..READERS)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    read(inputs, model)
                })
            })
            .collect::<Vec<_>>();
        readers
            .into_iter()
            .map(|reader| reader.join().expect("reader thread"))
            .collect()
    })
}

pub(crate) fn readers(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_readers");
    for n in ISSUER_COUNTS {
        let size = format!("{n}x{MONTHS}x3");
        let inputs = credit_inputs(n, MONTHS, 3);
        let warm = calibrate(&inputs);
        read(&inputs, &warm);
        group.bench_function(format!("warm_4/{size}"), |b| {
            b.iter(|| simultaneous(&inputs, &warm))
        });
        group.bench_function(format!("changed_4/{size}"), |b| {
            b.iter_batched_ref(
                || {
                    let mut changed = warm.clone();
                    changed.factor_histories = None;
                    changed
                },
                |model| simultaneous(&inputs, model),
                BatchSize::SmallInput,
            )
        });
    }
    group.finish();
}
