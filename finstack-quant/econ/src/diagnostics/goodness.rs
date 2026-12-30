//! Empirical distribution tests with fixed or refitted continuous nulls.
//!
//! Fixed parameters permit simulation on the uniform probability scale.
//! When fitted, each simulated sample repeats parameter estimation so the
//! reference discrepancies use the same fitting rule as the observed data.

use crate::{
    check_finite, check_work, check_workspace, ensure_finite_computation, map_core_numeric,
    scale::Standardized,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        distributions::{chi_squared_quantile, gamma_log_tails},
        elementary::{exp, expm1, log, log1p, pow},
        random::Pcg64Rng,
        solver::BrentSolver,
        special_functions::{ln_gamma, log_norm_cdf, softplus, standard_normal_inv_cdf},
        summation::NeumaierAccumulator,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{EULER_GAMMA, LN_2, PI};

/// Continuous reference family with a specified parameter order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GoodnessDistribution {
    /// Location mean and strictly positive standard deviation in sample units.
    Normal,
    /// Positive mean, with lower endpoint zero.
    Exponential,
    /// Location followed by a strictly positive logistic scale in sample units.
    Logistic,
    /// Location and positive scale for maxima.
    Gumbel,
    /// Positive shape and scale, with lower endpoint zero.
    Gamma,
    /// Positive shape and scale, with lower endpoint zero.
    Weibull,
    /// Positive degrees of freedom, with lower endpoint zero.
    ChiSquared,
}

/// Discrepancy between empirical and null distribution functions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GoodnessTest {
    /// Integrated squared distance with reciprocal Bernoulli variance weights.
    AndersonDarling,
    /// Largest absolute vertical discrepancy at either side of each jump.
    KolmogorovSmirnov,
    /// Supremum discrepancy for fitted normal or exponential data.
    Lilliefors,
    /// Integrated squared difference between the empirical and reference CDFs.
    CramerVonMises,
    /// Integrated squared CDF discrepancy after removing its mean deviation.
    Watson,
}

/// Parameters and calibration for independent observations.
///
/// Supply a complete parameter vector or leave it absent. A fixed null
/// uses simulated probability integral transforms. A fitted null repeats
/// the estimation rule on each simulated sample. Use the same seed and
/// replicate count to reproduce a calibration for the same input data.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GoodnessSpec {
    /// At least three finite observations, strictly positive for positive-support nulls.
    pub sample: Vec<f64>,
    /// Upper-tail statistic to calibrate. Lilliefors requires a fitted normal or exponential null.
    pub test: GoodnessTest,
    /// Candidate null family specifying the support and parameter order.
    pub distribution: GoodnessDistribution,
    /// Complete fixed parameters in family order. Omit for refitted moment estimates.
    pub parameters: Option<Vec<f64>>,
    /// Positive number of independent Monte Carlo samples.
    pub simulations: usize,
    /// PCG stream-zero seed for the full sequence of null samples.
    pub seed: u32,
}

/// Empirical distribution discrepancy and reproducible calibration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GoodnessFit {
    /// Number of observations in the sample and each replicate.
    pub n_obs: usize,
    /// Discrepancy used for both observed and simulated samples.
    pub test: GoodnessTest,
    /// Reference distribution determining the order of `parameters`.
    pub distribution: GoodnessDistribution,
    /// True when parameters were estimated on every sample.
    pub fitted: bool,
    /// Observed parameters in family order and original units.
    pub parameters: Vec<f64>,
    /// Dimensionless observed discrepancy, with larger values indicating worse fit.
    pub statistic: f64,
    /// Count of simulated statistics at least as large as observed.
    pub exceedances: usize,
    /// Number of completed null samples in the calibration.
    pub simulations: usize,
    /// PCG seed used for calibration.
    pub seed: u32,
    /// Plus-one Monte Carlo upper-tail probability.
    pub p_value: f64,
}

pub(crate) struct Edf {
    pub(crate) ks: f64,
    pub(crate) ad: f64,
    cvm: f64,
    watson: f64,
}

impl Edf {
    fn statistic(&self, test: GoodnessTest) -> f64 {
        match test {
            GoodnessTest::KolmogorovSmirnov | GoodnessTest::Lilliefors => self.ks,
            GoodnessTest::AndersonDarling => self.ad,
            GoodnessTest::CramerVonMises => self.cvm,
            GoodnessTest::Watson => self.watson,
        }
    }
}

// Reuse the same log-tail arithmetic for fitted Student-t and Gaussian
// likelihood tests. Pairing both tails per rank avoids subtracting a CDF
// rounded to one in the Anderson–Darling statistic.
pub(crate) fn edf(y: &mut [f64], mut tails: impl FnMut(f64) -> Result<(f64, f64)>) -> Result<Edf> {
    let n = y.len() as f64;
    y.sort_unstable_by(f64::total_cmp);
    let mut ks: f64 = 0.;
    let mut ad = NeumaierAccumulator::new();
    let mut squared = NeumaierAccumulator::new();
    let mut centered = NeumaierAccumulator::new();
    let mut mean = 0.;
    for (i, &x) in y.iter().enumerate() {
        let (lo, hi) = tails(x)?;
        let rank = i as f64;
        let f = exp(lo);
        ks = ks.max((rank + 1.) / n - f).max(f - rank / n);
        let term = -((2. * rank + 1.) * lo + (2. * (n - rank) - 1.) * hi);
        ensure_finite_computation(term, "unresolved Anderson-Darling log probability")?;
        ad.add(term)
            .map_err(|err| map_core_numeric("unresolved Anderson-Darling sum", err))?;
        let d = f - (rank + 0.5) / n;
        squared.add(d * d)?;
        let delta = d - mean;
        mean += delta / (rank + 1.);
        centered.add(delta * (d - mean))?;
    }
    Ok(Edf {
        ks,
        ad: ad.get_total()? / n - n,
        cvm: squared.get_total()? + 1. / (12. * n),
        watson: centered.get_total()? + 1. / (12. * n),
    })
}

fn log_one_minus_exp(x: f64) -> f64 {
    if x > -LN_2 {
        log(-expm1(x))
    } else {
        log1p(-exp(x))
    }
}

impl GoodnessDistribution {
    fn positive(self) -> bool {
        matches!(
            self,
            Self::Exponential | Self::Gamma | Self::Weibull | Self::ChiSquared
        )
    }

    fn validate(self, p: &[f64]) -> Result<()> {
        let valid = match (self, p) {
            (Self::Exponential | Self::ChiSquared, [a]) => *a > 0.,
            (Self::Gamma | Self::Weibull, [a, b]) => *a > 0. && *b > 0.,
            (Self::Normal | Self::Logistic | Self::Gumbel, [_, b]) => *b > 0.,
            _ => false,
        };
        if !valid || p.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "null parameters must be finite, complete and positive except for location".into(),
            ));
        }
        Ok(())
    }

    fn estimate(self, sample: &[f64], lilliefors: bool) -> Result<Vec<f64>> {
        let standardized = Standardized::new(sample)?;
        let m = standardized.location;
        let sd = standardized.scale;
        let p = match self {
            Self::Normal => {
                let n = sample.len() as f64;
                vec![
                    m,
                    if lilliefors {
                        sd * (n / (n - 1.)).sqrt()
                    } else {
                        sd
                    },
                ]
            }
            Self::Exponential | Self::ChiSquared => vec![m],
            Self::Logistic => vec![m, sd * (3f64.sqrt() / PI)],
            Self::Gumbel => {
                let scale = sd * (6f64.sqrt() / PI);
                vec![m - EULER_GAMMA * scale, scale]
            }
            Self::Gamma => vec![(m / sd) * (m / sd), sd * (sd / m)],
            Self::Weibull => {
                // Solve log(1 + CV²) in log shape for a relative tolerance.
                let target = log1p((sd / m) * (sd / m));
                let shape = exp(BrentSolver::new(1e-12, 100)?.solve_in_bracket(
                    |t| {
                        let inv = exp(-t);
                        Ok(ln_gamma(1. + 2. * inv)? - 2. * ln_gamma(1. + inv)? - target)
                    },
                    log(0.01),
                    log(100_000.),
                )?);
                vec![shape, m / exp(ln_gamma(1. + 1. / shape)?)]
            }
        };
        self.validate(&p)?;
        Ok(p)
    }

    fn tails(self, p: &[f64], x: f64) -> Result<(f64, f64)> {
        match self {
            Self::Normal => {
                let z = (x - p[0]) / p[1];
                Ok((log_norm_cdf(z)?, log_norm_cdf(-z)?))
            }
            Self::Logistic => {
                let z = (x - p[0]) / p[1];
                Ok((-softplus(-z)?, -softplus(z)?))
            }
            Self::Gumbel => {
                let z = (x - p[0]) / p[1];
                let lo = -exp(-z);
                Ok((lo, if lo == 0. { -z } else { log_one_minus_exp(lo) }))
            }
            Self::Gamma => gamma_log_tails(p[0], x / p[1]),
            Self::ChiSquared => gamma_log_tails(p[0] / 2., x / 2.),
            Self::Exponential | Self::Weibull => {
                let hi = if self == Self::Exponential {
                    -x / p[0]
                } else {
                    -pow(x / p[1], p[0])
                };
                Ok((log_one_minus_exp(hi), hi))
            }
        }
    }

    // Free scale and location are immaterial when re-estimated on each draw.
    // Keep estimated shape (or degrees of freedom) in the simulated null.
    fn canonical_draw(self, p: &[f64], u: f64) -> Result<f64> {
        Ok(match self {
            Self::Normal => standard_normal_inv_cdf(u)?,
            Self::Exponential => -log1p(-u),
            Self::Logistic => log(u) - log1p(-u),
            Self::Gumbel => -log(-log(u)),
            Self::Gamma => chi_squared_quantile(u, 2. * p[0])? / 2.,
            Self::Weibull => pow(-log1p(-u), 1. / p[0]),
            Self::ChiSquared => chi_squared_quantile(u, p[0])?,
        })
    }
}

/// Test agreement with a specified or estimated continuous distribution.
///
/// Specified nulls simulate uniform probability integral transforms directly.
/// Fitted nulls use population moment estimates and repeat estimation on
/// each parametric replicate. Normal Lilliefors uses the sample standard
/// deviation. Weibull moment fitting searches shapes from 0.01 to 100,000.
/// A fitted gamma or chi-squared null must be within the core quantile range.
///
/// # Arguments
///
/// * `spec` - Use [`crate::GoodnessSpec`] to compare at least three independent
///   finite values to a continuous family. Supply strictly positive values for
///   positive-support distributions. Pass the complete parameter vector in family
///   order to fix the null, or omit it to refit each replicate. Lilliefors requires a
///   fitted normal or exponential null. Set a positive replicate count and a PCG seed
///   for the simulated reference distribution.
///
/// # Returns
///
/// The observed discrepancy and parameters, the count of simulated
/// statistics at least as large, and the upper-tail probability
/// `(exceedances + 1) / (simulations + 1)`. Failed refits abort calibration.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{goodness_of_fit, GoodnessSpec, GoodnessTest, GoodnessDistribution};
///
/// let result = goodness_of_fit(&GoodnessSpec {
///     sample: vec![-0.8, 0.1, 0.4, 1.2],
///     test: GoodnessTest::KolmogorovSmirnov, distribution: GoodnessDistribution::Normal,
///     parameters: Some(vec![0., 1.]), simulations: 99, seed: 7,
/// })?;
/// assert!(!result.fitted);
/// assert_eq!(result.simulations, 99);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects incompatible calibrations, observations outside the open support,
/// constant fitted samples, invalid parameters, failed refits, unresolved
/// probabilities and excessive simulation work or storage.
///
/// # References
///
/// Anderson and Darling (1952), [Asymptotic Theory of Certain “Goodness
/// of Fit” Criteria Based on Stochastic Processes](https://doi.org/10.1214/aoms/1177729437)
/// describes the weighted distribution discrepancy. This implementation
/// calibrates its upper tail by simulation.
pub fn goodness_of_fit(spec: &GoodnessSpec) -> Result<GoodnessFit> {
    let n = spec.sample.len();
    let family = spec.distribution;
    let fitted = spec.parameters.is_none();
    let lilliefors = spec.test == GoodnessTest::Lilliefors;
    if lilliefors
        && (!fitted
            || !matches!(
                family,
                GoodnessDistribution::Normal | GoodnessDistribution::Exponential
            ))
    {
        return Err(Error::Validation(
            "Lilliefors requires fitted normal or exponential parameters".into(),
        ));
    }
    if n < 3 || spec.simulations == 0 || (family.positive() && spec.sample.iter().any(|&x| x <= 0.))
    {
        return Err(Error::Validation(
            "need three observations inside the null support and positive simulations".into(),
        ));
    }
    check_workspace(n.saturating_mul(8))?;
    let cost = if fitted
        && matches!(
            family,
            GoodnessDistribution::Gamma | GoodnessDistribution::ChiSquared
        ) {
        256
    } else {
        16
    };
    check_work(
        n.saturating_mul(spec.simulations).saturating_mul(cost),
        "goodness of fit",
    )?;
    check_finite(&spec.sample)?;
    let parameters = if let Some(p) = &spec.parameters {
        family.validate(p)?;
        p.clone()
    } else {
        family.estimate(&spec.sample, lilliefors)?
    };
    let mut sample = spec.sample.clone();
    let statistic = edf(&mut sample, |x| family.tails(&parameters, x))?.statistic(spec.test);
    let mut rng = Pcg64Rng::new(spec.seed.into(), 0);
    let mut exceedances = 0;
    for _ in 0..spec.simulations {
        for x in &mut sample {
            let u = rng
                .uniform()
                .clamp(0.5 * f64::EPSILON, 1. - 0.5 * f64::EPSILON);
            *x = if fitted {
                family.canonical_draw(&parameters, u)?
            } else {
                u
            };
        }
        let trial = if fitted {
            let estimate = family.estimate(&sample, lilliefors)?;
            edf(&mut sample, |x| family.tails(&estimate, x))?
        } else {
            edf(&mut sample, |u| Ok((log(u), log1p(-u))))?
        };
        exceedances += usize::from(trial.statistic(spec.test) >= statistic);
    }
    Ok(GoodnessFit {
        n_obs: n,
        test: spec.test,
        distribution: family,
        fitted,
        parameters,
        statistic,
        exceedances,
        simulations: spec.simulations,
        seed: spec.seed,
        p_value: (exceedances + 1) as f64 / (spec.simulations + 1) as f64,
    })
}
