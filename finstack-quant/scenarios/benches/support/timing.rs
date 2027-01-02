//! The timing loop shared by the Criterion benches.

use crate::fixtures::{Inputs, apply};
use criterion::Bencher;
use finstack_quant_scenarios::{ScenarioEngine, ScenarioSpec};
use std::hint::black_box;

/// Time one scenario, copies of its inputs included.
pub fn bench_apply(b: &mut Bencher<'_>, scenario: &ScenarioSpec, inputs: &Inputs) {
    let engine = ScenarioEngine::default()
        .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot());
    // Reject any degraded run before timing it.
    let report = apply(&engine, scenario, inputs);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    b.iter(|| apply(&engine, black_box(scenario), inputs));
}

/// Each spread benchmark makes one additive move from an explicit zero
/// settlement Z center per bond. Inspect the recorded overrides before timing.
pub fn assert_spread(scenario: &ScenarioSpec, inputs: &Inputs, count: usize, bp: f64) {
    use finstack_quant_scenarios::{AppliedShockTarget, InstrumentParameter};
    let report = apply(&ScenarioEngine::default(), scenario, inputs);
    let mut instruments =
        report
            .applied_shocks
            .iter()
            .filter_map(|shock| match &shock.applies_to {
                AppliedShockTarget::Instruments { indices, overrides } => {
                    Some((indices, overrides))
                }
                AppliedShockTarget::Market { .. } => None,
            });
    let (indices, rows) = instruments.next().expect("one spread action");
    assert!(instruments.next().is_none());
    assert_eq!(indices.len(), count);
    assert_eq!(rows.len(), count);
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(indices[index], index);
        assert_eq!(row.root_index, index);
        assert!(row.leg_path.is_empty());
        assert_eq!(row.parameter, InstrumentParameter::SpreadBp);
        assert_eq!(row.before, None);
        assert_eq!(row.after, Some(bp));
    }
}
