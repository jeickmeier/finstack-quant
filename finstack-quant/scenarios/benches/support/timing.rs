//! The timing loop shared by the Criterion benches.

use crate::fixtures::{Inputs, apply};
use criterion::Bencher;
use finstack_quant_scenarios::{ScenarioEngine, ScenarioSpec};
use std::hint::black_box;

/// Time one scenario, copies of its inputs included.
pub fn bench_apply(b: &mut Bencher<'_>, scenario: &ScenarioSpec, inputs: &Inputs) {
    let engine = ScenarioEngine::default();
    // The engine warns when it skips an operation or an instrument.
    let report = apply(&engine, scenario, inputs);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    b.iter(|| apply(&engine, black_box(scenario), inputs));
}
