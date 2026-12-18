//! Candidate-specific bootstrap quantiles for the nonexplosive AR(1) model.

use super::statistics::centered;
use crate::{
    MeanReversion, check_level, mean_reversion,
    regression::bootstrap::{default_level, default_replications},
    series::reversion::ar1_residuals,
};
use finstack_quant_core::{
    Error, Result,
    math::{random::Pcg64Rng, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Reproducible grid bootstrap settings.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HalfLifeSpec {
    /// PCG seed for the innovation indices shared across candidate coefficients.
    pub seed: u32,
    /// Number B of resampled paths per candidate, default 999.
    #[serde(default = "default_replications")]
    pub replications: usize,
    /// Equal-tail coverage in (0, 1 − 2/(B+1)], default 0.95.
    #[serde(default = "default_level")]
    pub level: f64,
}

impl HalfLifeSpec {
    pub(crate) fn validate(&self) -> Result<()> {
        check_level(self.level)?;
        if self.replications < 2 || self.level > 1.0 - 2.0 / (self.replications as f64 + 1.0) {
            return Err(Error::Validation(
                "Too few grid bootstrap draws for both tails".into(),
            ));
        }
        Ok(())
    }
}

/// Confidence interval for the magnitude decay time under nonexplosive AR(1).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HalfLifeInterval {
    /// Number of observed one-step transitions.
    pub n_obs: usize,
    /// Unrestricted AR(1) persistence point estimate.
    pub phi: f64,
    /// Lower endpoint of the accepted persistence hull on [−1, 1].
    pub phi_lower: f64,
    /// Upper endpoint of the accepted persistence hull on [−1, 1].
    pub phi_upper: f64,
    /// Estimated shock magnitude half-life in periods, absent for |phi| ≥ 1.
    pub half_life: Option<f64>,
    /// Lower endpoint in periods, zero if the hull contains zero and
    /// absent if the only accepted coefficient is a unit root.
    pub lower: Option<f64>,
    /// Upper endpoint in periods, absent when a unit root is accepted.
    pub upper: Option<f64>,
    /// True if no finite upper bound on the half-life can be established.
    pub unbounded: bool,
    /// Inverted coverage probability for the autoregressive coefficient.
    pub level: f64,
    /// Common seed used to reproduce all resampled innovation paths.
    pub seed: u32,
    /// Number of simulated paths at each grid point.
    pub replications: usize,
}

/// Invert a grid of two-sided persistence tests and map the hull through |phi|.
///
/// Follows [Hansen's grid-t approach](https://users.ssc.wisc.edu/~behansen/papers/restat_99.pdf)
/// with an intercept, iid innovations and a fixed demeaned initial condition.
/// At each candidate from −1 through 1, resample the centered unrestricted
/// innovations and compare the observed t statistic with the two bootstrap
/// tails. Use common random indices across candidates and refine both exterior
/// crossings by bisection. The interval is conditional on nonexplosiveness.
/// A unit root in the accepted set gives an unbounded upper half-life.
///
/// # Arguments
///
/// * `y` - At least eight equally spaced finite levels, oldest first, without
///   missing periods. Half-life is measured in those observation periods.
/// * `spec` - Seed, replications per coefficient and two-sided coverage.
///   Each tail must have resolution of at least one draw out of B + 1.
///
/// # Errors
///
/// Rejects malformed observations or settings, degenerate regressions,
/// excessive work, unresolved resamples exceeding 5% of draws and an empty
/// confidence set.
pub fn half_life_interval(y: &[f64], spec: &HalfLifeSpec) -> Result<HalfLifeInterval> {
    spec.validate()?;
    let n = y.len().saturating_sub(1);
    if n < 7 {
        return Err(Error::Validation(
            "Grid bootstrap needs eight or more levels".into(),
        ));
    }
    let fit = mean_reversion(y)?;
    half_life_interval_with_fit(y, &fit, spec)
}

pub(crate) fn half_life_interval_with_fit(
    y: &[f64],
    fit: &MeanReversion,
    spec: &HalfLifeSpec,
) -> Result<HalfLifeInterval> {
    spec.validate()?;
    let n = y.len().saturating_sub(1);
    if n < 7 {
        return Err(Error::Validation(
            "Grid bootstrap needs eight or more levels".into(),
        ));
    }
    // 33 uniform points, up to 17 near the estimate and two 12-step refinements.
    crate::check_work(
        n.saturating_mul(spec.replications).saturating_mul(74),
        "Grid bootstrap",
    )?;
    let x = centered(y)?;
    let errors = ar1_residuals(&x, fit.phi)?;
    let x_bar = neumaier_sum(x[..n].iter().copied())? / n as f64;
    let sxx = neumaier_sum(x[..n].iter().map(|v| (v - x_bar).powi(2)))?;
    let rss = neumaier_sum(errors.iter().map(|e| e * e))?;
    let se = (rss / (n - 2) as f64 / sxx).sqrt();
    if !se.is_finite() || se <= 0.0 {
        return Err(Error::Internal(
            "Unresolved AR(1) sampling variation".into(),
        ));
    }

    let mut grid: Vec<_> = (-16..=16).map(|i| f64::from(i) / 16.).collect();
    grid.extend((-8..=8).map(|j| (fit.phi + f64::from(j) * 0.5 * se).clamp(-1., 1.)));
    grid.sort_unstable_by(f64::total_cmp);
    grid.dedup();

    let max_skipped = spec.replications / 20;
    let accepts = |phi: f64| -> Result<bool> {
        let observed = (fit.phi - phi) / se;
        let mut rng = Pcg64Rng::new(u64::from(spec.seed), 0);
        let mut below = 1;
        let mut above = 1;
        let mut valid = 0usize;
        let mut skipped = 0usize;
        for _ in 0..spec.replications {
            match resampled_t(&errors, x[0], phi, &mut rng)? {
                Some(t) => {
                    below += usize::from(t <= observed);
                    above += usize::from(t >= observed);
                    valid += 1;
                }
                None => {
                    skipped += 1;
                    if skipped > max_skipped {
                        return Err(Error::Validation(
                            "Degenerate AR(1) innovation resample".into(),
                        ));
                    }
                }
            }
        }
        let tail = below.min(above) as f64 / (valid + 1) as f64;
        Ok(2.0 * tail > 1.0 - spec.level + 2.0 * f64::EPSILON)
    };
    let mut first = None;
    let mut last = 0;
    for (i, &phi) in grid.iter().enumerate() {
        if accepts(phi)? {
            first.get_or_insert(i);
            last = i;
        }
    }
    let Some(first) = first else {
        return Err(Error::Validation(
            "No nonexplosive AR(1) coefficient accepted on the grid".into(),
        ));
    };
    let refine = |mut inside: f64, mut outside: f64| -> Result<f64> {
        for _ in 0..12 {
            let midpoint = (inside + outside) * 0.5;
            if accepts(midpoint)? {
                inside = midpoint;
            } else {
                outside = midpoint;
            }
        }
        Ok(inside)
    };
    let phi_lower = if first == 0 {
        -1.
    } else {
        refine(grid[first], grid[first - 1])?
    };
    let phi_upper = if last + 1 == grid.len() {
        1.
    } else {
        refine(grid[last], grid[last + 1])?
    };
    let shortest = 0.0_f64.clamp(phi_lower, phi_upper).abs();
    let longest = phi_lower.abs().max(phi_upper.abs());
    let decay = |v: f64| {
        (v < 1.).then(|| {
            if v == 0. {
                0.
            } else {
                -std::f64::consts::LN_2 / v.ln()
            }
        })
    };
    Ok(HalfLifeInterval {
        n_obs: n,
        phi: fit.phi,
        phi_lower,
        phi_upper,
        half_life: fit.half_life,
        lower: decay(shortest),
        upper: decay(longest),
        unbounded: longest == 1.,
        level: spec.level,
        seed: spec.seed,
        replications: spec.replications,
    })
}

// For x' = phi*x + e the bootstrap t against phi equals the t on x
// in e ~ 1 + x. Update centered cross-products during simulation so the
// full path and a regression matrix are never materialized for each draw.
// Levels are already scaled, innovations bounded and |phi| <= 1.
fn resampled_t(errors: &[f64], mut x: f64, phi: f64, rng: &mut Pcg64Rng) -> Result<Option<f64>> {
    let mut x_bar = 0.;
    let mut e_bar = 0.;
    let mut xx = 0.;
    let mut xe = 0.;
    let mut ee = 0.;
    for i in 1..=errors.len() {
        let e = errors[rng.index(errors.len())];
        let dx = x - x_bar;
        let de = e - e_bar;
        x_bar += dx / i as f64;
        e_bar += de / i as f64;
        xx += dx * (x - x_bar);
        xe += dx * (e - e_bar);
        ee += de * (e - e_bar);
        x = phi.mul_add(x, e);
    }
    let determinant = xx * ee - xe * xe;
    if determinant <= 16. * f64::EPSILON * xx * ee {
        return Ok(None);
    }
    Ok(Some(
        xe * (((errors.len() - 2) as f64) / determinant).sqrt(),
    ))
}
