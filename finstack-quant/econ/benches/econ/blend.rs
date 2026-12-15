//! Dated forecast histories with sparse reporting across many issuers.
use criterion::Criterion;
use finstack_quant_econ::{Decision, Guidance, QuarterlyForecastSpec, Release, forecast};
use serde_json::json;
use std::hint::black_box;

pub(super) fn sparse(c: &mut Criterion) {
    let mut spec: QuarterlyForecastSpec = serde_json::from_value(json!({
        "issuers": [], "targets": [], "decisions": [], "releases": [],
        "models": ["seasonal", "management"],
        "combinations": [{"name":"equal", "spec": {
            "models": ["seasonal","management"], "method": "equal"
        }}]
    }))
    .expect("sparse forecast");
    for n in 0..6 {
        spec.targets.push(
            serde_json::from_value(json!({
                "name":format!("t{n}"), "unit":"USD", "higher_better":true
            }))
            .expect("forecast target"),
        );
    }
    for period in 1..=50 {
        let end = period * 90;
        spec.decisions.push(Decision {
            id: format!("q{period}"),
            origin: period,
            period_end: end,
            decision: end,
            cutoff: end - 1,
            slot: "close".into(),
            previous_cutoff: None,
            horizons: vec![0],
        });
        // Keep one mature series with complete forecasts. The remaining
        // series must account for every missing update without sharing data.
        spec.releases.push(Release {
            id: format!("r{period}"),
            entity: "A0".into(),
            name: "t0".into(),
            period,
            period_end: end,
            available: end + 1,
            value: f64::from(period),
        });
        spec.guidance.push(Guidance {
            id: format!("g{period}"),
            entity: "A0".into(),
            name: "t0".into(),
            period,
            available: end - 1,
            value: f64::from(period + 2),
            model: "management".into(),
        });
    }
    for count in [16, 160] {
        spec.issuers = (0..count).map(|i| format!("A{i}")).collect();
        c.bench_function(&format!("quarterly/blend_{count}_issuers"), |b| {
            let run = forecast(&spec).expect("sparse forecast");
            let fits = run.rows.iter().filter_map(|r| r.combination.as_ref());
            let visits: usize = fits.map(|f| f.decisions.len() + f.excluded.len()).sum();
            assert_eq!(visits, count * 6 * 50 * 49 / 2);
            assert!(run.rows.iter().any(|r| r.period == 50
                && r.point.model == "equal"
                && r.point.value == Some(49.0)));
            drop(run);
            b.iter(|| forecast(black_box(&spec)).expect("sparse forecast"));
        });
    }
}
