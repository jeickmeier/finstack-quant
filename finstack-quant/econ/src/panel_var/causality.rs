//! Dumitrescu–Hurlin averages of individual bivariate lag exclusion Wald statistics.
//!
//! Keep the heterogeneous test distinct from the exclusion tests on pooled GMM
//! slopes. Unequal run lengths change the null moments by issuer and preclude
//! the equal-length standardization.

use super::{
    design::order,
    types::{PanelVarData, PanelVarWald},
};
use crate::{
    Covariance, DynamicPanelFit, LinearSpec, check_work, check_workspace, dynamic_panel::invalid,
    linear,
};
use finstack_quant_core::{
    Result,
    math::special_functions::{chi_squared_survival, norm_cdf},
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Heterogeneous bivariate panel Granger test with a common lag order.
///
/// Select two columns of a complete panel by label. Other series are validated
/// but excluded from each issuer’s lag design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelCausalitySpec {
    /// Consecutive periods within each issuer, with possibly different run lengths.
    pub panel: PanelVarData,
    /// Positive lag count used for both the predictor and the response.
    pub lags: usize,
    /// Predictor label whose coefficients are jointly tested against zero.
    pub cause: String,
    /// Distinct label of the dependent variable.
    pub response: String,
}

/// Predictive exclusion statistics under cross-sectional independence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelCausalityFit {
    /// Entity identifiers indexing individual Wald statistics in ascending order.
    pub entities: Vec<i32>,
    /// Issuer Wald statistics with classical covariance in entity order.
    pub wald: Vec<f64>,
    /// Arithmetic mean of the individual statistics.
    pub w_bar: f64,
    /// Large-time standardization, only reported for equal sample lengths.
    pub z_bar: Option<f64>,
    /// Two-sided normal probability for `z_bar`, absent for unequal run lengths.
    pub z_bar_p: Option<f64>,
    /// Standardized average using issuer-specific finite-time null moments.
    pub z_tilde: f64,
    /// Two-sided normal probability for the finite-time adjustment `z_tilde`.
    pub p_value: f64,
}

fn wald(beta: &[f64], covariance: &[Vec<f64>], indices: &[usize]) -> Option<f64> {
    let n = indices.len();
    let b = DVector::from_iterator(n, indices.iter().map(|&j| beta[j]));
    let v = DMatrix::from_fn(n, n, |i, j| covariance[indices[i]][indices[j]]);
    let lower = v.cholesky()?.l();
    let statistic = lower.solve_lower_triangular(&b)?.norm_squared();
    statistic.is_finite().then_some(statistic)
}

pub(super) fn exclusions(
    equations: &[DynamicPanelFit],
    names: &[String],
    lags: usize,
) -> Result<Vec<PanelVarWald>> {
    let mut tests = Vec::new();
    for (i, eq) in equations.iter().enumerate() {
        for (j, name) in names.iter().enumerate() {
            if i == j {
                continue;
            }
            let indices: Vec<_> = (0..lags).map(|lag| lag * names.len() + j).collect();
            let statistic = if indices.iter().all(|&c| eq.std_errors[c].is_some()) {
                wald(&eq.coefficients, &eq.covariance, &indices)
            } else {
                None
            };
            tests.push(PanelVarWald {
                cause: name.clone(),
                response: names[i].clone(),
                df: lags,
                statistic,
                p_value: statistic
                    .map(|v| chi_squared_survival(v, lags))
                    .transpose()?,
            });
        }
    }
    Ok(tests)
}

/// Test the joint null of no Granger predictive content across issuers.
///
/// Each bivariate level regression has a separate constant and slopes.
/// The finite-time standardization uses null moments of the individual
/// Wald statistics under independent Gaussian innovations. Neither result
/// establishes structural causation.
///
/// # Arguments
///
/// * `spec` - [`crate::PanelCausalitySpec`] identifies a distinct predictor and
///   response by exact label in [`crate::PanelVarData`]. The bivariate
///   regressions use those two columns only. Choose a common positive lag order
///   p. Each of at least two issuers needs more than `5 + 3p` consecutive dates
///   for the finite-time variance to exist. Run lengths may differ.
///
/// # Returns
///
/// One Wald statistic per entity, their unweighted mean and a finite-time
/// standardized statistic with a two-sided normal probability. The large-time
/// `z_bar` and `z_bar_p` are present only for equal run lengths.
///
/// # Errors
///
/// Rejects duplicate keys, gaps, fewer than two issuers, unresolved Wald
/// variances, invalid names, insufficient observations and rank loss.
///
/// # References
///
/// - Dumitrescu and Hurlin (2012). [Testing for Granger non-causality in
///   heterogeneous panels](https://doi.org/10.1016/j.econmod.2012.02.014). The
///   finite-time correction uses the actual sample length of each issuer.
pub fn panel_causality(spec: &PanelCausalitySpec) -> Result<PanelCausalityFit> {
    let p = &spec.panel;
    let sorted = order(p)?;
    let lag = spec.lags;
    let n = sorted.len();
    if lag == 0 || lag >= n || spec.cause == spec.response {
        return Err(invalid(
            "choose positive supported lags and distinct series",
        ));
    }
    let index = |name: &String| {
        p.names
            .iter()
            .position(|v| v == name)
            .ok_or_else(|| invalid("unknown causality series"))
    };
    let cause = index(&spec.cause)?;
    let response = index(&spec.response)?;
    check_workspace(n.saturating_mul(lag).saturating_mul(20))?;
    check_work(
        n.saturating_mul(lag).saturating_mul(lag).saturating_mul(8),
        "panel causality",
    )?;
    let linear_spec = LinearSpec {
        names: (0..2 * lag).map(|j| format!("lag_{j}")).collect(),
        intercept: true,
        covariance: Covariance::Classical,
        level: 0.95,
        weights: None,
        periods: None,
        clusters: None,
        other_clusters: None,
    };
    let indices: Vec<_> = (lag + 1..=2 * lag).collect();
    let mut entities = Vec::new();
    let mut statistics = Vec::new();
    let mut mean = 0.;
    let mut variance = 0.;
    let mut balanced = true;
    let mut size = 0;
    let k = lag as f64;
    for g in sorted.chunk_by(|&a, &b| p.entities[a] == p.entities[b]) {
        if g.len() <= 5 + 3 * lag
            || g.windows(2)
                .any(|r| p.periods[r[1]].checked_sub(p.periods[r[0]]) != Some(1))
        {
            return Err(invalid(
                "Dumitrescu–Hurlin requires consecutive T > 5 + 3p for every issuer",
            ));
        }
        if size != 0 && size != g.len() {
            balanced = false;
        }
        size = g.len();
        let mut x = Vec::new();
        let mut y = Vec::new();
        for i in lag..g.len() {
            y.push(p.values[g[i]][response]);
            for col in [response, cause] {
                x.extend((1..=lag).map(|l| p.values[g[i - l]][col]));
            }
        }
        let fit = linear(&x, &y, &linear_spec)?;
        if fit.negligible_residuals {
            return Err(invalid("causality test requires residual variation"));
        }
        let wi = wald(&fit.coefficients, &fit.covariance, &indices)
            .ok_or_else(|| invalid("singular causality covariance"))?;
        entities.push(p.entities[g[0]]);
        statistics.push(wi);
        let df = fit.residual_df as f64;
        mean += k * df / (df - 2.);
        variance += 2. * k * df * df * (df + k - 2.) / ((df - 2.) * (df - 2.) * (df - 4.));
    }
    if entities.len() < 2 {
        return Err(invalid("at least two issuers are required"));
    }
    let count = entities.len() as f64;
    let sum = finstack_quant_core::math::summation::neumaier_sum(statistics.iter().copied())?;
    let w_bar = sum / count;
    let z_tilde = (sum - mean) / variance.sqrt();
    let z_bar = balanced.then(|| (w_bar - k) * (count / (2. * k)).sqrt());
    Ok(PanelCausalityFit {
        entities,
        wald: statistics,
        w_bar,
        z_bar,
        z_bar_p: z_bar
            .map(|z| norm_cdf(-z.abs()).map(|p| 2. * p))
            .transpose()?,
        z_tilde,
        p_value: 2. * norm_cdf(-z_tilde.abs())?,
    })
}
