//! Repeated-sample checks for three distinct causal designs.
//!
//! The target is 95% coverage. With 1,000 independent samples, binomial
//! Monte Carlo SE is about 0.0069. Allow four such errors plus 1 percentage
//! point for finite-sample effects. Reject any fit failure, bias exceeding
//! five MC standard errors or a standard-error scale error over 15%.

use finstack_quant_core::{Result, math::random::Pcg64Rng};
use finstack_quant_econ::{Covariance, DidSpec, IvSpec, PanelIndex, RdSpec, did, iv, rd};

const REPS: usize = 1000;

#[derive(Default)]
struct Study {
    covered: usize,
    estimates: Vec<f64>,
    standard_errors: Vec<f64>,
}

impl Study {
    fn record(&mut self, estimate: f64, truth: f64, se: f64, lo: f64, hi: f64) {
        self.estimates.push(estimate);
        self.standard_errors.push(se);
        self.covered += usize::from(lo <= truth && truth <= hi);
    }

    fn check(&self, label: &str, truth: f64) {
        let n = REPS as f64;
        assert_eq!(self.estimates.len(), REPS);
        use finstack_quant_core::math::stats::{mean, std_dev};
        let estimate = mean(&self.estimates).unwrap().unwrap();
        let sd = std_dev(&self.estimates).unwrap().unwrap();
        let reported = mean(&self.standard_errors).unwrap().unwrap();
        let coverage = self.covered as f64 / n;
        eprintln!(
            "{label} n={REPS} estimate={estimate:.6} empirical_sd={sd:.6} mean_se={reported:.6} coverage={coverage:.3}"
        );
        assert!(
            sd > 0.0 && (estimate - truth).abs() <= 5.0 * sd / n.sqrt(),
            "{label} estimate {estimate}"
        );
        assert!(
            (reported / sd - 1.0).abs() < 0.15,
            "{label} se {reported} vs {sd}"
        );
        assert!(
            (coverage - 0.95).abs() < 4.0 * (0.95 * 0.05 / n).sqrt() + 0.01,
            "{label} coverage {coverage}"
        );
    }
}

#[test]
fn causal_intervals_cover_planted_effects() -> Result<()> {
    let panel = PanelIndex {
        entities: (0..300).flat_map(|i| [i; 4]).collect(),
        periods: (0..300).flat_map(|_| 0..4).collect(),
        time_effects: true,
    };
    let adoption = DidSpec {
        entities: panel.entities.clone(),
        periods: panel.periods.clone(),
        level: 0.95,
    };
    let treatment: Vec<_> = panel
        .entities
        .iter()
        .zip(&panel.periods)
        .map(|(i, t)| match i % 3 {
            0 => *t >= 1,
            1 => *t >= 2,
            _ => false,
        })
        .collect();
    let instrument = IvSpec {
        controls: vec![],
        instruments: vec!["z".into()],
        treatment: "d".into(),
        covariance: Covariance::Cr1,
        intercept: false,
        level: 0.95,
        panel: Some(panel),
    };
    let cutoff = RdSpec {
        cutoff: 0.,
        bandwidth: 0.8,
        bias_bandwidth: 1.,
        level: 0.95,
    };
    let scores: Vec<_> = (0..1200).map(|i| (f64::from(i) - 599.5) / 600.).collect();
    let mut policy = Study::default();
    let mut take_up = Study::default();
    let mut unadjusted = Study::default();
    let cr0 = IvSpec {
        covariance: Covariance::Cr0,
        ..instrument.clone()
    };
    let mut threshold = Study::default();
    let mut fuzzy = Study::default();
    for stream in 0..REPS {
        let mut rng = Pcg64Rng::new(20261213, stream as u64);
        let mut outcomes = Vec::with_capacity(scores.len());
        let mut instruments = Vec::with_capacity(scores.len());
        let mut treatments = Vec::with_capacity(scores.len());
        let mut responses = Vec::with_capacity(scores.len());
        let mut local = Vec::with_capacity(scores.len());
        for (i, &x) in scores.iter().enumerate() {
            let additive = (i / 4 % 7 + i % 4) as f64;
            outcomes.push(additive + 2. * f64::from(treatment[i]) + rng.normal(0., 1.)?);
            let z = rng.normal(0., 1.)?;
            let v = rng.normal(0., 1.)?;
            let d = 1.5 * z + v;
            instruments.push(z);
            treatments.push(d);
            responses.push(additive + 3. * d + v + rng.normal(0., 1.)?);
            local.push(1. + x + 0.5 * x * x + 4. * f64::from(x >= 0.) + rng.normal(0., 1.)?);
        }
        let a = did(&outcomes, &treatment, &adoption)?.simple;
        policy.record(
            a.estimate,
            2.,
            a.std_error.expect("replicated adoption groups"),
            a.lower.expect("supported adoption lower bound"),
            a.upper.expect("supported adoption upper bound"),
        );
        let b = iv(&[], &responses, &treatments, &instruments, &instrument)?.fit;
        take_up.record(
            b.coefficients[0],
            3.,
            b.std_errors[0],
            b.lower[0].unwrap(),
            b.upper[0].unwrap(),
        );
        let raw = iv(&[], &responses, &treatments, &instruments, &cr0)?.fit;
        // First PCG64 stream, independent NumPy within-projection and
        // clustered sandwich with 300 issuer and 3 period effects plus slope.
        if stream == 0 {
            assert!((raw.covariance[0][0] - 0.0009416675156334761).abs() < 1e-14);
            assert!((b.covariance[0][0] - 0.0012643253007546037).abs() < 1e-14);
        }
        unadjusted.record(
            raw.coefficients[0],
            3.,
            raw.std_errors[0],
            raw.lower[0].unwrap(),
            raw.upper[0].unwrap(),
        );
        let c = rd(&scores, &local, None, &cutoff)?;
        threshold.record(
            c.bias_corrected,
            4.,
            c.robust_std_error,
            c.robust_lower,
            c.robust_upper,
        );
        let receipts: Vec<f64> = scores
            .iter()
            .map(|&x| f64::from(rng.uniform() < if x >= 0. { 0.85 } else { 0.15 }))
            .collect();
        for ((y, &x), &d) in local.iter_mut().zip(&scores).zip(&receipts) {
            *y += 4. * (d - f64::from(x >= 0.));
        }
        let f = rd(&scores, &local, Some(&receipts), &cutoff)?;
        fuzzy.record(
            f.bias_corrected,
            4.,
            f.robust_std_error,
            f.robust_lower,
            f.robust_upper,
        );
    }
    policy.check("did", 2.0);
    take_up.check("panel_iv_cr1", 3.0);
    unadjusted.check("panel_iv_cr0", 3.0);
    threshold.check("rd", 4.0);
    fuzzy.check("fuzzy_rd", 4.0);
    Ok(())
}
