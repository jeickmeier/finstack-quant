//! Trimmed two-regime regression and self-exciting threshold autoregression.
//!
//! All candidate delays lose the same leading rows. The estimation and
//! inference routes share the split search, including treatment of tied
//! drivers and rank failures.

use super::lagged;
use finstack_quant_core::{
    Error, Result,
    math::{stats::LeastSquares, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Upper bound on candidate-split work for threshold regression searches.
const MAX_THRESHOLD_WORK: usize = 500_000_000;

/// Search a threshold on an observed driver or on lagged outcomes.
///
/// The common sample starts at the larger of the lag order and maximum
/// delay. Each side must meet the trim count rounded up and have at least
/// two more rows than the number of slopes, including outcome lags.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThresholdSpec {
    /// Consecutive finite outcomes in chronological order.
    pub y: Vec<f64>,
    /// Predictor labels in column order without the intercept or lag terms.
    pub names: Vec<String>,
    /// Finite row-major predictors, one row per date including lag history.
    pub x: Vec<f64>,
    /// Number of outcome lags in both regimes, zero for a static regression.
    pub lags: usize,
    /// One known finite threshold variable per date, including lag history.
    /// Omit to search on past outcomes in their original units.
    pub driver: Option<Vec<f64>>,
    /// Distinct positive outcome delays for SETAR. Empty with an external driver.
    pub delays: Vec<usize>,
    /// Minimum fraction of fitted dates in each regime, strictly between zero and one half.
    pub trim: f64,
}

/// Least-squares threshold estimate on the common set of eligible dates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThresholdFit {
    /// Zero-based first fitted date after the common lag and delay history.
    pub first: usize,
    /// Intercept, exogenous variables, then lagged outcomes from newest to oldest.
    pub terms: Vec<String>,
    /// Selected delay in periods for SETAR, absent for an external driver.
    pub delay: Option<usize>,
    /// Largest observed driver value in the lower regime, in driver units.
    pub cutoff: f64,
    /// Estimated coefficients for the lower and upper regimes in original units.
    pub coefficients: [Vec<f64>; 2],
    /// Count in each regime, lower first.
    pub counts: [usize; 2],
    /// Chronological labels from `first`, zero at or below the cutoff and one above.
    pub states: Vec<u8>,
    /// Sum of squared residuals in squared outcome units.
    pub rss: f64,
    /// Full-rank splits evaluated across all delays.
    pub candidates: usize,
}

pub(crate) struct Split {
    pub(crate) equations: [LeastSquares; 2],
    counts: [usize; 2],
    pub(crate) delay: Option<usize>,
    pub(crate) cutoff: f64,
    pub(crate) rss: f64,
}

fn split(y: &[f64], x: &[f64], p: usize, groups: [&[usize]; 2]) -> Result<Option<Split>> {
    let mut equations = Vec::with_capacity(2);
    let mut rss = 0.;
    for rows in groups {
        let values: Vec<_> = rows.iter().map(|&t| y[t]).collect();
        let design: Vec<_> = rows
            .iter()
            .flat_map(|&t| x[t * p..(t + 1) * p].iter().copied())
            .collect();
        let fit = match LeastSquares::fit(&design, p, &values, true, None) {
            Ok(f) => f,
            Err(Error::Validation(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        rss += neumaier_sum(fit.residuals().iter().map(|v| v * v))?;
        equations.push(fit);
    }
    if !rss.is_finite() {
        return Err(Error::Computation("Threshold loss overflowed".into()));
    }
    Ok(Some(Split {
        equations: equations
            .try_into()
            .map_err(|_| Error::Internal("Expected two threshold equations".into()))?,
        counts: groups.map(<[usize]>::len),
        delay: None,
        cutoff: 0.,
        rss,
    }))
}

/// Select two distinct linear equations by minimizing their combined squared error.
///
/// Search every trimmed split between distinct observed values on a common
/// sample. Full-rank ties use the lowest delay then the lowest cutoff. A
/// self-exciting threshold uses the observed outcome at the chosen delay.
/// The [tsDyn reference](https://cran.r-project.org/web/packages/tsDyn/refman/tsDyn.html)
/// describes the related SETAR model. This is an estimation search, without
/// ordinary regression significance tests after threshold selection.
///
/// # Arguments
///
/// * `spec` - [`crate::ThresholdSpec`] supplies finite, consecutive outcomes and
///   predictors flattened by date then column, including the initial lag
///   rows. Use a known trigger per date with no delays, or omit the trigger
///   and list distinct positive delays to search on lagged outcomes.
///   Set `trim` strictly between zero and one half to bound the minimum
///   fraction of the common fitted sample assigned to each equation.
///
/// # Returns
///
/// One selected split and a pair of coefficient rows in lower-then-upper
/// order. State membership starts at the common first eligible date. Use
/// [`crate::threshold_test()`] for inference over the searched grid.
///
/// # Errors
///
/// Rejects inconsistent inputs, excessive work, or the absence of any trimmed
/// split with a full-rank design and residual degrees of freedom on both sides.
///
/// # Examples
///
/// Estimate a split on a supplied trigger, keeping equal values together.
///
/// ```
/// use finstack_quant_econ::{ThresholdSpec, threshold};
///
/// let fit = threshold(&ThresholdSpec {
///     y: vec![1., 2., 1., 2., 9., 8., 9., 8.],
///     names: vec![], x: vec![], lags: 0,
///     driver: Some(vec![1., 1., 2., 2., 3., 3., 4., 4.]),
///     delays: vec![],
///     trim: 0.2,
/// })?;
/// assert_eq!(fit.states.len(), 8);
/// assert_eq!(fit.delay, None);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Hansen (2000), [Sample Splitting and Threshold Estimation](https://doi.org/10.1111/1468-0262.00124).
///   This call selects a split. Inference is available in [`crate::threshold_test()`].
pub fn threshold(spec: &ThresholdSpec) -> Result<ThresholdFit> {
    search(spec, |_, _, _| Ok(()))
}

// Estimation and tests share the exact admissible grid and rank decisions.
pub(crate) fn search(
    spec: &ThresholdSpec,
    mut visit: impl FnMut(&Split, [&[usize]; 2], f64) -> Result<()>,
) -> Result<ThresholdFit> {
    let mut delays = spec.delays.clone();
    delays.sort_unstable();
    if !(spec.trim > 0. && spec.trim < 0.5)
        || spec.driver.is_some() != delays.is_empty()
        || delays.first() == Some(&0)
        || delays.windows(2).any(|w| w[0] == w[1])
        || spec
            .driver
            .as_ref()
            .is_some_and(|v| v.len() != spec.y.len() || v.iter().any(|x| !x.is_finite()))
    {
        return Err(Error::Validation("Threshold requires a trim in (0,0.5) and either a finite driver or distinct positive delays".into()));
    }
    let first = spec.lags.max(delays.last().copied().unwrap_or_default());
    let (terms, x) = lagged(&spec.y, &spec.names, &spec.x, spec.lags, first)?;
    let y = &spec.y[first..];
    let n = y.len();
    let p = terms.len() - 1;
    let minimum = ((spec.trim * n as f64).ceil() as usize).max(p + 2);
    if delays.is_empty() {
        delays.push(0);
    }
    if 2 * minimum > n
        || n.saturating_mul(p + 1)
            .saturating_pow(2)
            .saturating_mul(delays.len())
            > MAX_THRESHOLD_WORK
    {
        return Err(Error::Validation(
            "Threshold needs sufficient rows per split and a bounded search".into(),
        ));
    }
    let driver = |delay: usize| match &spec.driver {
        Some(values) => &values[first..],
        None => &spec.y[first - delay..spec.y.len() - delay],
    };
    let mut candidates = 0;
    let mut best: Option<Split> = None;
    for d in delays {
        let z = driver(d);
        let mut order: Vec<_> = (0..n).collect();
        order.sort_by(|&i, &j| z[i].total_cmp(&z[j]));
        for k in minimum..=n - minimum {
            let cutoff = z[order[k - 1]];
            if cutoff.partial_cmp(&z[order[k]]) == Some(std::cmp::Ordering::Equal) {
                continue;
            }
            let Some(mut fit) = split(y, &x, p, [&order[..k], &order[k..]])? else {
                continue;
            };
            candidates += 1;
            fit.cutoff = cutoff;
            fit.delay = (d > 0).then_some(d);
            visit(&fit, [&order[..k], &order[k..]], z[order[k]])?;
            if best.as_ref().is_none_or(|previous| fit.rss < previous.rss) {
                best = Some(fit);
            }
        }
    }
    let fit = best.ok_or_else(|| {
        Error::Validation("No full-rank threshold split survived trimming".into())
    })?;
    let states = driver(fit.delay.unwrap_or_default())
        .iter()
        .map(|&v| u8::from(v > fit.cutoff))
        .collect();
    Ok(ThresholdFit {
        first,
        terms,
        delay: fit.delay,
        cutoff: fit.cutoff,
        coefficients: fit.equations.map(|f| f.coefficients().to_vec()),
        counts: fit.counts,
        states,
        rss: fit.rss,
        candidates,
    })
}
