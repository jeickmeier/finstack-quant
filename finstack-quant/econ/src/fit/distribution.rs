//! Maximum likelihood and refitted parametric bootstrap tests for a marginal law.
//!
//! The bootstrap operates in canonical units because both distances are
//! invariant to a common location and scale change. Restore the input scale
//! for reported parameters and the log density used for model comparison.

use crate::{
    check_workspace, checks::map_core_numeric, regression::bootstrap::default_replications,
    scale::Standardized,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        random::Pcg64Rng,
        solver::BrentSolver,
        special_functions::{
            log_norm_cdf, student_t_cdf, student_t_inv_cdf, student_t_log_normalizer,
        },
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Continuous location-scale families estimated by maximum likelihood.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DistributionFamily {
    /// Gaussian with unrestricted location and positive standard deviation.
    Normal,
    /// Student t with positive scale and fitted degrees of freedom in [2.01, 200].
    StudentT,
}

/// Distribution to fit and reproducibility settings for goodness-of-fit tests.
///
/// The sample length times `replications` may not exceed 100,000,000 for
/// Normal or 5,000,000 for Student t. Each replication refits the chosen
/// family before evaluating both goodness-of-fit statistics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DistributionSpec {
    /// Null family. Fit each family on the same sample to compare AIC or BIC.
    pub family: DistributionFamily,
    /// PCG seed for independent draws from the estimated null distribution.
    pub seed: u32,
    /// Number of full parametric refits, at least two. Defaults to 999.
    #[serde(default = "default_replications")]
    pub replications: usize,
}

/// Fitted continuous density with omnibus tests against the estimated law.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DistributionFit {
    /// Family and parametric resampling controls used in the fit.
    pub spec: DistributionSpec,
    /// Number of observations in the likelihood and each replicate.
    pub n_obs: usize,
    /// Fitted center in the original observation units.
    pub location: f64,
    /// Scale in original units. Student-t standard deviation is scale times sqrt(df/(df−2)).
    pub scale: f64,
    /// Estimated Student-t degrees of freedom. Absent for a Normal fit.
    pub df: Option<f64>,
    /// True when the degrees of freedom estimate reached a constraint.
    pub df_at_boundary: bool,
    /// Sum of fitted log densities in the units supplied.
    pub log_likelihood: f64,
    /// Akaike information criterion, counting all estimated parameters.
    pub aic: f64,
    /// Bayesian information criterion using the same likelihood and parameter count.
    pub bic: f64,
    /// Two-sided Kolmogorov–Smirnov distance from the fitted CDF.
    pub ks: f64,
    /// Refitted-bootstrap upper-tail probability for the KS distance.
    pub ks_p_value: f64,
    /// Anderson–Darling statistic without a small-sample multiplier.
    pub ad: f64,
    /// Refitted-bootstrap upper-tail probability for the AD statistic.
    pub ad_p_value: f64,
}

const MIN_DF: f64 = 2.01;
const MAX_DF: f64 = 200.0;

// The location and scale are expressed on standardized data until publication.
struct Density {
    location: f64,
    scale: f64,
    df: Option<f64>,
    ll: f64,
}

fn log_constant(df: f64) -> Result<f64> {
    student_t_log_normalizer(df)
}

// For fixed degrees of freedom use the weighted location and dispersion
// score equations. The shape score is the partial derivative of the
// profile likelihood by the envelope theorem.
fn student_profile(y: &[f64], df: f64) -> Result<(Density, f64)> {
    let n = y.len() as f64;
    let mut m = 0.0;
    let mut variance = 1.0;
    let map_sum = |err| map_core_numeric("Student-t profile sum overflowed", err);
    for _ in 0..256 {
        let (mut mass, mut drift) = (NeumaierAccumulator::new(), NeumaierAccumulator::new());
        for &v in y {
            let d = v - m;
            let w = 1.0 / (df * variance + d * d);
            mass.add(w).map_err(map_sum)?;
            drift.add(w * d).map_err(map_sum)?;
        }
        let mass = mass.get_total().map_err(map_sum)?;
        let drift = drift.get_total().map_err(map_sum)?;
        let shift = drift / mass;
        let old_m = m;
        m += shift;
        let next = neumaier_sum(y.iter().map(|&v| {
            let d_old = v - old_m;
            let w = 1.0 / (df * variance + d_old * d_old);
            let d = v - m;
            w * d * d
        }))
        .map_err(map_sum)?
            / mass;
        if !next.is_finite() || next <= f64::MIN_POSITIVE {
            break;
        }
        if shift.abs() <= 1e-10 * next.sqrt() && (next - variance).abs() <= 1e-10 * next {
            let scale = next.sqrt();
            let terms = neumaier_sum(
                y.iter()
                    .map(|v| elementary::log1p(elementary::powi(v - m, 2) / (df * next))),
            )
            .map_err(map_sum)?;
            let ll = n * (log_constant(df)? - elementary::log(scale)) - 0.5 * (df + 1.0) * terms;
            // Differentiate only the normalizing constant. At the scale
            // optimum sum(z²/(df+z²)) = n/(df+1) for z = (y−m)/scale.
            let h = 0.001 * df;
            let diff = |x| Ok::<_, Error>(log_constant(df + x)? - log_constant(df - x)?);
            let slope = (8.0 * diff(h)? - diff(2.0 * h)?) / (12.0 * h);
            let score = slope + 0.5 / df - 0.5 * terms / n;
            return Ok((
                Density {
                    location: m,
                    scale,
                    df: Some(df),
                    ll,
                },
                score,
            ));
        }
        variance = next;
    }
    Err(Error::Computation(
        "Student-t location or scale did not converge".into(),
    ))
}

fn estimate(y: &[f64], family: DistributionFamily) -> Result<Density> {
    if family == DistributionFamily::Normal {
        return Ok(Density {
            location: 0.0,
            scale: 1.0,
            df: None,
            ll: -0.5 * y.len() as f64 * (elementary::log(TAU) + 1.0),
        });
    }
    let (mut best, mut score) = student_profile(y, MIN_DF)?;
    let mut lower = MIN_DF;
    // Profile scores can change sign twice near the finite-variance boundary.
    // Use finer brackets there and approximately geometric spacing in the tail.
    for upper in [
        2.25, 2.5, 2.75, 3.0, 3.5, 4.0, 4.5, 5.0, 6.0, 7.5, 9.0, 11.0, 14.0, 17.0, 20.0, 25.0,
        32.0, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, MAX_DF,
    ] {
        let (endpoint, right) = student_profile(y, upper)?;
        if score > 0.0 && right < 0.0 {
            let root = BrentSolver::new(1e-8, 80)?.solve_in_bracket(
                |df| Ok(student_profile(y, df)?.1),
                lower,
                upper,
            )?;
            let candidate = student_profile(y, root)?.0;
            if candidate.ll > best.ll {
                best = candidate;
            }
        }
        if endpoint.ll > best.ll {
            best = endpoint;
        }
        lower = upper;
        score = right;
    }
    Ok(best)
}

fn statistics(y: &mut [f64], fit: &Density) -> Result<(f64, f64)> {
    let result = crate::diagnostics::edf(y, |x| {
        let z = (x - fit.location) / fit.scale;
        if let Some(df) = fit.df {
            let tail = student_t_cdf(-z.abs(), df)?;
            let other = elementary::log1p(-tail);
            if z < 0.0 {
                Ok((elementary::log(tail), other))
            } else {
                Ok((other, elementary::log(tail)))
            }
        } else {
            Ok((log_norm_cdf(z)?, log_norm_cdf(-z)?))
        }
    })?;
    Ok((result.ks, result.ad))
}

/// Fit a Normal or Student-t density and test both central and tail agreement.
///
/// Supply independent observations or standardized innovations. For the t law,
/// search the profile likelihood over 2.01 to 200 degrees of freedom to retain
/// a finite variance and a finite upper endpoint near the Gaussian limit.
/// The bounded grid search compares the endpoints and all grid nodes with
/// refinements of every positive-to-negative score crossing it brackets.
/// A narrow peak entirely inside one grid interval can still be missed.
/// Both tests [refit all estimated parameters](https://docs.scipy.org/doc/scipy/reference/generated/scipy.stats.goodness_of_fit.html)
/// in each simulated sample. Normal scale uses the likelihood divisor N.
/// The plus-one probability correction includes ties in the upper tail.
///
/// # Arguments
///
/// * `y` - At least four finite, nonconstant measurements in common units.
///   The bootstrap assumes independent observations from a single law.
///   For a conditional return model, supply standardized innovations
///   after removing predictable location and scale variation.
/// * `spec` - [`crate::DistributionSpec`] chooses the Normal or Student-t null,
///   a PCG seed and at least two simulated samples to refit. The serialized
///   replication count defaults to 999. Reuse the same sample and units
///   when comparing information criteria across null families.
///
/// # Returns
///
/// Location, scale, likelihood and information criteria in the supplied
/// measurement convention, plus upper-tail bootstrap probabilities for both
/// distances. For Student t, inspect `df_at_boundary` before interpreting
/// the shape. The fitted scale differs from its standard deviation.
///
/// # Errors
///
/// Rejects nonfinite or constant samples, insufficient replications, excessive
/// work or memory, underflowing tails and failed estimation on any sample.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{DistributionFamily, DistributionSpec, distribution_fit};
///
/// let fit = distribution_fit(&[-1.1, -0.7, 0.3, 1.2, 0.6, -0.1], &DistributionSpec {
///     family: DistributionFamily::Normal,
///     seed: 42,
///     replications: 999,
/// })?;
/// assert!(fit.df.is_none());
/// assert_eq!(fit.n_obs, 6);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Anderson and Darling (1952), [Asymptotic Theory of Certain “Goodness of Fit” Criteria Based on Stochastic Processes](https://doi.org/10.1214/aoms/1177729437).
///   This API calibrates the statistic by parametric refitting under the estimated null.
pub fn distribution_fit(y: &[f64], spec: &DistributionSpec) -> Result<DistributionFit> {
    let n = y.len();
    let limit = match spec.family {
        DistributionFamily::Normal => 100_000_000,
        DistributionFamily::StudentT => 5_000_000,
    };
    if n < 4 || spec.replications < 2 || n.saturating_mul(spec.replications) > limit {
        return Err(Error::Validation("Distribution fit requires at least four observations and two draws within the bootstrap work limit".into()));
    }
    check_workspace(n.saturating_mul(8))?;
    let mut sample = Standardized::new(y)?;
    let fit = estimate(&sample.values, spec.family)?;
    let (ks, ad) = statistics(&mut sample.values, &fit)?;
    let location = fit.location.mul_add(sample.scale, sample.location);
    let scale = fit.scale * sample.scale;
    let log_likelihood = fit.ll - n as f64 * elementary::log(sample.scale);
    if !location.is_finite() || scale <= 0.0 || !scale.is_finite() || !log_likelihood.is_finite() {
        return Err(Error::Computation(
            "Fitted distribution cannot be represented in the supplied units".into(),
        ));
    }
    // Both statistics and the shape estimator are location-scale invariant.
    // Sample in canonical units to avoid rounding away small fitted dispersions.
    let mut rng = Pcg64Rng::new(spec.seed.into(), 0);
    let mut draw = vec![0.0; n];
    let (mut ks_count, mut ad_count) = (1usize, 1usize);
    for _ in 0..spec.replications {
        for x in &mut draw {
            *x = match fit.df {
                Some(df) => student_t_inv_cdf(
                    rng.uniform()
                        .clamp(f64::EPSILON * 0.5, 1.0 - f64::EPSILON * 0.5),
                    df,
                )?,
                None => rng.normal(0.0, 1.0)?,
            };
        }
        let mut trial = Standardized::new(&draw)?;
        let estimate = estimate(&trial.values, spec.family)?;
        let (trial_ks, trial_ad) = statistics(&mut trial.values, &estimate)?;
        ks_count += usize::from(trial_ks >= ks);
        ad_count += usize::from(trial_ad >= ad);
    }
    let total = (spec.replications + 1) as f64;
    let parameters = if fit.df.is_some() { 3.0 } else { 2.0 };
    Ok(DistributionFit {
        spec: *spec,
        n_obs: n,
        location,
        scale,
        df: fit.df,
        df_at_boundary: fit.df.is_some_and(|df| df == MIN_DF || df == MAX_DF),
        log_likelihood,
        aic: 2.0 * (parameters - log_likelihood),
        bic: parameters * elementary::log(n as f64) - 2.0 * log_likelihood,
        ks,
        ad,
        ks_p_value: ks_count as f64 / total,
        ad_p_value: ad_count as f64 / total,
    })
}
