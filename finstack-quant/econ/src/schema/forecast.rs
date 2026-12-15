//! Example quarterly borrower forecast specification for the schema registry.

use crate::{
    QuarterlyForecastSpec, ReleasePolicy,
    forecast::{Decision, Release, Target},
};

pub(super) fn quarterly_forecast_spec() -> QuarterlyForecastSpec {
    QuarterlyForecastSpec {
        archive: vec![],
        issuers: vec!["A".into()],
        decisions: vec![Decision {
            id: "q1".into(),
            origin: 4,
            period_end: 50,
            decision: 49,
            cutoff: 48,
            previous_cutoff: None,
            slot: "close".into(),
            horizons: vec![0],
        }],
        calendar: vec![],
        targets: vec![Target {
            name: "fcf".into(),
            unit: "USD".into(),
            higher_better: true,
            dynamics: None,
            interactions: vec![],
            growth_of: None,
        }],
        releases: vec![Release {
            id: "r".into(),
            entity: "A".into(),
            name: "fcf".into(),
            period: 0,
            period_end: 1,
            available: 2,
            value: 12.0,
        }],
        models: vec!["seasonal".into()],
        guidance: vec![],
        membership: vec![],
        drivers: vec![],
        combinations: vec![],
        nowcast: None,
        scenarios: vec![],
        max_lags: 1,
        window: None,
        two_way: false,
        simulation: None,
        bootstrap: None,
        policy: ReleasePolicy::Latest,
    }
}
