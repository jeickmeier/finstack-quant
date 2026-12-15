//! Isolate the two simulation-backed models in the Juniper replay.

use criterion::Criterion;
use finstack_quant_econ::{FiscalPeriod, QuarterlyForecastSpec, forecast};
use std::hint::black_box;

pub(super) fn replay(c: &mut Criterion) {
    let mut spec: QuarterlyForecastSpec =
        serde_json::from_str(include_str!("../../examples/quarterly_borrower.json"))
            .expect("quarterly borrower example");
    spec.models = vec!["dynamic".into(), "pooled".into()];
    spec.combinations.clear();
    // Supply end dates for the eight additional synthetic forecast quarters.
    let last = spec.calendar.last().expect("Juniper calendar").clone();
    spec.calendar.extend((1..=8).map(|i| FiscalPeriod {
        period: last.period + i,
        period_end: last.period_end + 91 * i,
    }));
    let mut group = c.benchmark_group("simulated_paths");
    for horizon in [1, 12] {
        for day in &mut spec.decisions {
            // The three post-close updates only predict the pending quarter.
            if day.decision <= day.period_end {
                day.horizons = vec![horizon];
            }
        }
        for (label, retain) in [("summary", false), ("retained", true)] {
            spec.simulation.as_mut().expect("simulation").retain_draws = retain;
            group.bench_function(format!("{horizon}q/{label}"), |b| {
                let result = forecast(&spec).expect("Juniper simulation");
                assert_eq!(result.decisions.len(), 35);
                assert_eq!(result.rows.len(), 35 * 2 * 6 * 2);
                for decision in &result.decisions {
                    assert_eq!(decision.paths.len(), 2, "{:?}", decision.warnings);
                }
                for row in &result.rows {
                    let dist = row.distribution.as_ref().expect("simulated model");
                    assert_eq!(dist.successful, 199);
                    assert_eq!(dist.draws.as_ref().map(Vec::len), retain.then_some(199));
                }
                drop(result);
                b.iter(|| forecast(black_box(&spec)).expect("valid simulation"));
            });
        }
    }
    group.finish();
}
