//! A wider conditional VAR using the same Juniper borrower and stress.

use criterion::Criterion;
use finstack_quant_core::math::random::Pcg64Rng;
use finstack_quant_econ::{Driver, QuarterlyForecastSpec, Release, forecast};
use std::hint::black_box;

pub(super) fn wide(c: &mut Criterion) {
    let mut spec: QuarterlyForecastSpec =
        serde_json::from_str(include_str!("../../examples/quarterly_borrower.json"))
            .expect("Juniper borrower example");
    spec.targets.retain(|t| t.name == "fcf");
    spec.models = vec!["dynamic".into()];
    spec.combinations.clear();
    spec.simulation = None;
    spec.nowcast = None;
    spec.guidance.clear();
    spec.membership.clear();
    spec.releases
        .retain(|r| r.entity == "macro" || r.entity == spec.issuers[0]);
    // October 27 falls after all Q3 macro releases and before the Q3 filing.
    spec.decisions.retain(|d| d.id == "2025-09-30");
    let day = &mut spec.decisions[0];
    day.id = "2025-10-27".into();
    day.decision = 20388;
    day.cutoff = 20387;
    day.slot = "post_close".into();
    day.horizons = vec![0];
    let mut rng = Pcg64Rng::new(27, 0);
    for index in spec.drivers.len()..12 {
        let name = format!("signal{index}");
        for t in spec.calendar.iter().filter(|t| t.period <= day.origin) {
            spec.releases.push(Release {
                id: format!("{name}-{}", t.period),
                entity: "macro".into(),
                name: name.clone(),
                period: t.period,
                period_end: t.period_end,
                available: t.period_end + 1,
                value: rng.normal(0., 0.01).expect("positive standard deviation"),
            });
        }
        spec.drivers.push(Driver {
            name,
            unit: "decimal".into(),
        });
    }
    let run = forecast(&spec).expect("wide Juniper forecast");
    let paths = &run.decisions[0].paths;
    assert_eq!(paths.len(), 2);
    assert_eq!(paths[0].names.len(), 12);
    assert_eq!(
        paths[1].restrictions.len(),
        spec.scenarios[0].restrictions.len()
    );
    c.bench_function("quarterly/wide_macro_path", |b| {
        b.iter(|| forecast(black_box(&spec)).expect("wide Juniper forecast"))
    });
}
