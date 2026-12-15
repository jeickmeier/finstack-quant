//! Trimmed two-regime regression and self-exciting threshold autoregression.

use super::lagged;
use finstack_quant_core::{
    Error, Result,
    math::{stats::LeastSquares, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Search a threshold on an observed driver or on lagged outcomes.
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
    /// One known threshold variable per date. If absent, use past outcomes.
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
    /// Regime indicator at each fitted date, zero for driver at or below cutoff.
    pub states: Vec<u8>,
    /// Sum of squared residuals in squared outcome units.
    pub rss: f64,
    /// Full-rank splits evaluated across all delays.
    pub candidates: usize,
}

struct Split {
    coefficients: [Vec<f64>; 2],
    counts: [usize; 2],
    delay: Option<usize>,
    cutoff: f64,
    rss: f64,
}

fn split(y: &[f64], x: &[f64], p: usize, groups: [&[usize]; 2]) -> Result<Option<Split>> {
    let mut coefficients = [vec![], vec![]];
    let mut rss = 0.;
    for (i, rows) in groups.iter().enumerate() {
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
        coefficients[i] = fit.coefficients().to_vec();
    }
    if !rss.is_finite() {
        return Err(Error::Internal("Threshold loss overflowed".into()));
    }
    Ok(Some(Split {
        coefficients,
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
/// * `spec` - Chronological observations, lag order and trimming fraction.
///   Supply either a dated known driver or one or more positive SETAR delays.
///
/// # Errors
///
/// Rejects inconsistent inputs, excessive work, or the absence of any trimmed
/// split with a full-rank design and residual degrees of freedom on both sides.
pub fn threshold(spec: &ThresholdSpec) -> Result<ThresholdFit> {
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
            > 500_000_000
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
            if cutoff == z[order[k]] {
                continue;
            }
            let Some(mut fit) = split(y, &x, p, [&order[..k], &order[k..]])? else {
                continue;
            };
            candidates += 1;
            if best.as_ref().is_none_or(|previous| fit.rss < previous.rss) {
                fit.cutoff = cutoff;
                fit.delay = (d > 0).then_some(d);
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
        coefficients: fit.coefficients,
        counts: fit.counts,
        states,
        rss: fit.rss,
        candidates,
    })
}

pub(crate) fn threshold_example() -> ThresholdSpec {
    ThresholdSpec {
        y: vec![1., 2., 1., 2., 9., 8., 9., 8.],
        names: vec![],
        x: vec![],
        lags: 0,
        driver: Some(vec![1., 1., 2., 2., 3., 3., 4., 4.]),
        delays: vec![],
        trim: 0.2,
    }
}
