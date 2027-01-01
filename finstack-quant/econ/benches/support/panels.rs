//! A panel of issuers and a wide set of factor series.
//!
//! `finstack-quant-wasm/benchmarks/econ.mjs` builds the same designs. Change both
//! together.

use finstack_quant_econ::{Covariance, FeSpec, PanelIndex, PcaSpec};

/// 5,000 issuers over 20 periods with ten predictors: row-major predictors, the
/// outcome, and the regression. An unbalanced panel drops one row in eleven.
pub(crate) fn issuer_periods(
    balanced: bool,
    covariance: Covariance,
) -> (Vec<f64>, Vec<f64>, FeSpec) {
    let mut index = PanelIndex {
        entities: vec![],
        periods: vec![],
        time_effects: true,
    };
    let mut x = Vec::new();
    let mut y = Vec::new();
    for i in 0..5000 {
        for t in 0..20 {
            if !balanced && (i + 3 * t) % 11 == 0 {
                continue;
            }
            index.entities.push(i);
            index.periods.push(t);
            let phase = f64::from(i * 20 + t + 1);
            let mut value = f64::from(i % 9 + t) + (phase * 0.25).cos();
            for j in 1..=10 {
                let loading = (phase * f64::from(j)).sin();
                x.push(loading);
                if covariance == Covariance::Cr1TwoWay {
                    // Exposure shocks shared within each issuer and each period.
                    value +=
                        loading * (f64::from((i + 1) * j).sin() + f64::from((t + 1) * j).cos());
                }
            }
            y.push(value);
        }
    }
    let spec = FeSpec {
        names: (0..10).map(|j| format!("x{j}")).collect(),
        covariance,
        level: 0.95,
        panel: index,
    };
    (x, y, spec)
}

/// 120 months of 512 series, and an extraction of three components.
pub(crate) fn wide_factors() -> (Vec<f64>, PcaSpec) {
    let mut x = Vec::with_capacity(120 * 512);
    for month in 1..=120 {
        let t = f64::from(month);
        for series in 1..=512 {
            let j = f64::from(series);
            x.push(
                (t * 0.11).sin() * (j * 0.37).sin()
                    + (t * 0.22).cos() * (j * 0.13).cos()
                    + 0.5 * (t * 0.05).sin() * (j * 0.21).cos()
                    + 0.2 * (t * j * 0.52).sin(),
            );
        }
    }
    let spec = PcaSpec {
        names: (0..512).map(|j| format!("series{j}")).collect(),
        standardize: true,
        components: Some(3),
        threshold: None,
    };
    (x, spec)
}
