//! Specification tests with explicit restrictions and estimation support.
//!
//! Diagnostics fit their own auxiliary equations. Preserve original indices
//! through differencing so a gap cannot turn two nonadjacent observations into
//! a lagged residual pair.

use super::estimation::{StaticPanelData, Transformed, average, differences, random};
use crate::{
    Covariance, LinearFit, TestLaw, ensure_finite_computation, max_abs,
    regression::inference::quadratic,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        special_functions::{chi_squared_survival, f_survival},
        stats::variance,
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Null hypothesis and reference distribution for a static panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PanelDiagnostic {
    /// Equal unit intercepts, comparing pooled and within residual sums of squares.
    FixedF,
    /// Zero entity variance, two-sided unbalanced Breusch–Pagan score test.
    RandomLm,
    /// Equal within and GLS slopes, with the common within variance.
    Hausman,
    /// No serial correlation in levels, testing a difference residual slope of −1/2.
    WooldridgeAr,
    /// Common variance across entities, using within residual fourth moments.
    /// Each entity needs at least three observations and dispersion in its
    /// squared residuals.
    ModifiedWald,
}

/// Sample and null hypothesis for a static panel specification test.
///
/// Use raw levels. The selected diagnostic constructs its own transformed
/// sample and determines the reference distribution. No fitted model or
/// covariance override is required.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelTestSpec {
    /// Complete observations, without an intercept column.
    pub data: StaticPanelData,
    /// Diagnostic with its specified variance and reference-law convention.
    pub method: PanelDiagnostic,
}

/// Upper-tail reference test and the rows entering its statistic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelTestFit {
    /// Selected restriction and corresponding auxiliary regression.
    pub method: PanelDiagnostic,
    /// Nonnegative statistic on the scale of `law`, before tail conversion.
    pub statistic: f64,
    /// F or chi-square reference under the selected null hypothesis.
    pub law: TestLaw,
    /// Chi-square degrees of freedom or F numerator degrees of freedom.
    pub df: usize,
    /// Denominator degrees of freedom for F tests only.
    pub denominator_df: Option<usize>,
    /// Upper-tail probability in the reported reference distribution.
    pub p_value: f64,
    /// Original zero-based input indices, one per row or a consecutive
    /// triple per observation of the Wooldridge auxiliary regression.
    pub source_rows: Vec<Vec<usize>>,
}

fn pooled(data: &StaticPanelData) -> Result<LinearFit> {
    let sample = Transformed {
        names: data.names.clone(),
        intercept: true,
        source_rows: (0..data.y.len()).map(|i| vec![i]).collect(),
        x: data.x.iter().flatten().copied().collect(),
        y: data.y.clone(),
        ..Default::default()
    };
    let fit = sample.fit(data, 0.95, Covariance::Classical)?;
    require_variance(&fit)?;
    Ok(fit)
}

fn require_variance(fit: &LinearFit) -> Result<()> {
    if fit.negligible_residuals || fit.rss <= 0.0 {
        return Err(Error::Validation(
            "panel diagnostic needs positive residual variance".into(),
        ));
    }
    Ok(())
}

fn random_lm(data: &StaticPanelData, groups: &[Vec<usize>]) -> Result<f64> {
    let fit = pooled(data)?;
    let pairs = neumaier_sum(groups.iter().map(|g| g.len() as f64 * (g.len() - 1) as f64))?;
    if pairs == 0.0 {
        return Err(Error::Validation(
            "random LM requires repeated entity observations".into(),
        ));
    }
    let mut sums = Vec::with_capacity(groups.len());
    for group in groups {
        sums.push(neumaier_sum(group.iter().map(|&i| fit.residuals[i]))?);
    }
    let ratio = neumaier_sum(sums.iter().map(|s| s * s))? / fit.rss;
    Ok(elementary::powi(data.y.len() as f64 * (ratio - 1.0), 2) / (2.0 * pairs))
}

fn hausman(
    data: &StaticPanelData,
    groups: &[Vec<usize>],
    columns: &[usize],
    fe: &LinearFit,
) -> Result<f64> {
    let re = random(data, groups, false)?.fit(data, 0.95, Covariance::Classical)?;
    require_variance(&re)?;
    // Rebase both covariance matrices to the within residual variance.
    let scale = (fe.rss / fe.residual_df as f64) / (re.rss / re.residual_df as f64);
    let delta: Vec<_> = columns
        .iter()
        .enumerate()
        .map(|(j, &k)| fe.coefficients[j] - re.coefficients[k + 1])
        .collect();
    let mut covariance = fe.covariance.clone();
    for (row, &a) in covariance.iter_mut().zip(columns) {
        for (entry, &b) in row.iter_mut().zip(columns) {
            *entry -= scale * re.covariance[a + 1][b + 1];
        }
    }
    quadratic(&delta, &covariance)?.ok_or_else(|| {
        Error::Validation("Hausman covariance difference is singular or indefinite".into())
    })
}

fn modified_wald(groups: &[Vec<usize>], fe: &LinearFit) -> Result<f64> {
    // Normalize before taking fourth moments. The statistic is scale free.
    let scale = max_abs(&fe.residuals);
    let squared: Vec<_> = fe
        .residuals
        .iter()
        .map(|e| elementary::powi(e / scale, 2))
        .collect();
    let common = average(&squared)?;
    let mut terms = Vec::with_capacity(groups.len());
    for group in groups {
        let squares: Vec<_> = group.iter().map(|&i| squared[i]).collect();
        // Within residuals of a two-date entity are opposite in sign and
        // have equal squares, even if their last digits differ numerically.
        let noise = 8.0 * f64::EPSILON * fe.n_obs as f64 * max_abs(&squares);
        let sampling = variance(&squares)?
            .filter(|&v| group.len() > 2 && v.sqrt() > noise)
            .ok_or_else(|| {
                Error::Validation(
                    "modified Wald needs dispersion of squared residuals in each entity".into(),
                )
            })?
            / group.len() as f64;
        terms.push(elementary::powi(average(&squares)? - common, 2) / sampling);
    }
    neumaier_sum(terms)
}

fn wooldridge(data: &StaticPanelData, groups: &[Vec<usize>]) -> Result<PanelTestFit> {
    let fd = differences(data, groups);
    let first = fd.fit(data, 0.95, Covariance::Classical)?;
    require_variance(&first)?;
    let mut aux = Transformed {
        names: vec!["lag".into()],
        ..Default::default()
    };
    for (i, pair) in fd.source_rows.windows(2).enumerate() {
        if pair[0][1] == pair[1][0] {
            aux.source_rows
                .push(vec![pair[0][0], pair[0][1], pair[1][1]]);
            aux.x.push(first.residuals[i]);
            aux.y.push(first.residuals[i + 1]);
        }
    }
    let fit = aux.fit(data, 0.95, Covariance::Cr1)?;
    if fit.std_errors[0] <= 0.0 || fit.negligible_residuals {
        return Err(Error::Validation(
            "Wooldridge AR needs positive clustered slope variance".into(),
        ));
    }
    let statistic = elementary::powi((fit.coefficients[0] + 0.5) / fit.std_errors[0], 2);
    result(
        PanelDiagnostic::WooldridgeAr,
        statistic,
        1,
        Some(fit.reference_df),
        aux.source_rows,
    )
}

fn result(
    method: PanelDiagnostic,
    statistic: f64,
    df: usize,
    denominator_df: Option<usize>,
    source_rows: Vec<Vec<usize>>,
) -> Result<PanelTestFit> {
    ensure_finite_computation(statistic, "panel test statistic overflow")?;
    let (law, p_value) = match denominator_df {
        Some(d) => (TestLaw::F, f_survival(statistic, df, d)?),
        None => (TestLaw::ChiSquared, chi_squared_survival(statistic, df)?),
    };
    Ok(PanelTestFit {
        method,
        statistic,
        law,
        df,
        denominator_df,
        p_value,
        source_rows,
    })
}

/// Test a static panel specification using the stated null distribution.
///
/// The Wooldridge auxiliary regression uses consecutive triples and entity
/// CR1 inference. The modified Wald test compares entity mean squares with
/// the pooled within mean square (RSS divided by the observation count).
/// Hausman compares only time-varying slopes at a common within variance.
///
/// # Arguments
///
/// * `spec` - [`crate::PanelTestSpec`] selects one null hypothesis for complete,
///   untransformed [`crate::StaticPanelData`]. Fixed F and Hausman require
///   repeated observations in every entity. Fixed F and modified Wald require
///   within variation in every predictor, Hausman in at least one. Modified Wald
///   also needs three or more observations per entity. Use consecutive triples
///   for Wooldridge and at least one repeated entity for random LM.
///
/// # Returns
///
/// The upper-tail test with its reference law, degrees of freedom and
/// zero-based row support. Wooldridge support lists a consecutive triple per
/// auxiliary observation. Other tests report one input index per observation.
///
/// # Errors
///
/// Rejects invalid data, unsupported samples, unidentified regressors,
/// singular covariance contrasts and unresolved variance estimates.
///
/// # References
///
/// - Hausman (1978). [Specification Tests in
///   Econometrics](https://doi.org/10.2307/1913827). The Hausman option contrasts
///   within and random-effects slopes.
pub fn panel_test(spec: &PanelTestSpec) -> Result<PanelTestFit> {
    let data = &spec.data;
    let groups = data.groups()?;
    if spec.method == PanelDiagnostic::WooldridgeAr {
        return wooldridge(data, &groups);
    }
    let rows = (0..data.y.len()).map(|i| vec![i]).collect();
    if spec.method == PanelDiagnostic::RandomLm {
        return result(spec.method, random_lm(data, &groups)?, 1, None, rows);
    }
    if groups.iter().any(|g| g.len() < 2) {
        return Err(Error::Validation(
            "within diagnostics require repeated observations in every entity".into(),
        ));
    }
    let columns = data.varying(&groups);
    if columns.is_empty()
        || (columns.len() != data.names.len() && spec.method != PanelDiagnostic::Hausman)
    {
        return Err(Error::Validation(
            "within test cannot identify time-invariant slopes".into(),
        ));
    }
    let fe = data.within(&columns)?;
    require_variance(&fe)?;
    match spec.method {
        PanelDiagnostic::FixedF => {
            let restricted = pooled(data)?;
            let df = groups.len() - 1;
            let gain = restricted.rss - fe.rss;
            if gain < -64.0 * f64::EPSILON * fe.n_obs as f64 * fe.rss {
                return Err(Error::Computation(
                    "pooled regression improves on nested within fit".into(),
                ));
            }
            let statistic = gain.max(0.0) / df as f64 / (fe.rss / fe.residual_df as f64);
            result(spec.method, statistic, df, Some(fe.residual_df), rows)
        }
        PanelDiagnostic::Hausman => result(
            spec.method,
            hausman(data, &groups, &columns, &fe)?,
            columns.len(),
            None,
            rows,
        ),
        PanelDiagnostic::ModifiedWald => result(
            spec.method,
            modified_wald(&groups, &fe)?,
            groups.len(),
            None,
            rows,
        ),
        _ => Err(Error::Internal("unexpected within diagnostic".into())),
    }
}
