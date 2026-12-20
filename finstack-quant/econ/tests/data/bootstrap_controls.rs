//! Frozen PCG64 designs, NumPy SVD and HiGHS coefficients, errors and intervals.
//! See bootstrap.md for generation conventions and independent controls.

use finstack_quant_econ::{
    BootstrapFit, BootstrapSpec, QuantileSpec, RobustSpec, quantile, robust,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Case {
    pub name: String,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    clusters: Option<Vec<i32>>,
    draws: Vec<Draw>,
    se: Vec<f64>,
    lo: Vec<f64>,
    hi: Vec<f64>,
}

#[derive(Deserialize)]
struct Draw {
    indices: Vec<usize>,
    updates: usize,
    beta: Option<Vec<f64>>,
}

pub fn cases() -> Vec<Case> {
    [
        include_str!("bootstrap.json"),
        include_str!("bootstrap_variants.json"),
    ]
    .into_iter()
    .flat_map(|source| serde_json::from_str::<Vec<Case>>(source).unwrap())
    .collect()
}

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &e) in actual.iter().zip(expected) {
        assert!((a - e).abs() < 1e-6, "{a} vs {e}");
    }
}

impl Case {
    fn options(&self) -> BootstrapSpec {
        BootstrapSpec {
            seed: 42,
            replications: self.draws.len() - 1,
            level: 0.95,
            clusters: self.clusters.clone(),
        }
    }

    pub fn huber(&self) -> RobustSpec {
        RobustSpec {
            names: vec!["growth".into(), "margin".into()],
            intercept: true,
            tuning: 1.345,
            tolerance: 1e-8,
            max_iterations: 100,
            bootstrap: Some(self.options()),
        }
    }

    pub fn tail(&self) -> QuantileSpec {
        QuantileSpec {
            names: vec!["growth".into(), "margin".into()],
            intercept: true,
            quantiles: vec![0.1],
            bootstrap: Some(self.options()),
        }
    }

    fn check(&self, beta: &[f64], summary: BootstrapFit) {
        close(beta, self.draws[0].beta.as_ref().unwrap());
        assert_eq!(summary.seed, 42);
        assert_eq!(summary.replications, self.draws.len() - 1);
        assert_eq!(summary.failed, 0);
        assert_eq!(
            summary.cluster_count,
            self.clusters
                .as_ref()
                .map(|g| g.iter().collect::<std::collections::BTreeSet<_>>().len())
        );
        close(&summary.std_errors.unwrap(), &self.se);
        close(&summary.lower.unwrap(), &self.lo);
        close(&summary.upper.unwrap(), &self.hi);
        assert!(self.draws[0].indices.is_empty());
    }

    pub fn verify(&self) {
        let tail = self.tail();
        let huber = self.huber();
        let run = || {
            if self.name == "quantile_bootstrap" {
                quantile(&self.x, &self.y, &tail)
                    .map(|mut fit| (fit.coefficients.remove(0), fit.uncertainty, 0))
            } else {
                robust(&self.x, &self.y, &huber)
                    .map(|fit| (fit.coefficients, fit.uncertainty, fit.iterations))
            }
        };
        let (beta, summary, updates) = run().unwrap();
        assert_eq!(updates, self.draws[0].updates);
        self.check(&beta, summary.unwrap());
    }
}
