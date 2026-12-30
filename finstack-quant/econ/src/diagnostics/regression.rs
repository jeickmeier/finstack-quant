//! Select a diagnostic before constructing its sample. Mean-model tests
//! fit a restricted OLS regression. Innovation tests can instead consume
//! ordered residuals directly or standardize returns through GARCH. Only
//! tests with a reference law report a tail probability.

use crate::{
    check_finite, check_work, check_workspace, ensure_finite_computation,
    scale::{Standardized, scaled_levels},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{log, powi},
        special_functions::{chi_squared_survival, f_survival, norm_cdf},
        stats::LeastSquares,
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Null hypotheses and auxiliary regressions for consecutive innovations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticTest {
    /// Ramsey F test adding fitted powers two through order.
    Reset,
    /// Brock–Dechert–Scheinkman independence test at one embedding dimension.
    Bds,
    /// Gaussian likelihood ratio for excluded mean regressors.
    LikelihoodRatio,
    /// Gaussian score test for excluded mean regressors.
    Score,
    /// Squared residual LM test on the design and all quadratic products.
    White,
    /// Studentized Breusch–Pagan test on squared residuals.
    BreuschPagan,
    /// LM test regressing absolute residuals on the mean predictors.
    Glejser,
    /// LM test regressing log squared residuals on the mean predictors.
    Harvey,
    /// Engle LM test for dependence on lagged squared residuals.
    Arch,
    /// First difference energy divided by residual energy, reported without a p-value.
    DurbinWatson,
    /// Residual lag LM test with zero initial conditions.
    BreuschGodfrey,
    /// Sum of squared sample autocorrelations times sample size.
    BoxPierce,
    /// Finite sample weighted portmanteau statistic.
    LjungBox,
    /// Joint Engle–Ng sign and size test on standardized innovations.
    SignBias,
}

/// Series or model to diagnose, with options specific to the selected test.
///
/// Supply at least three observations. Omit settings that do not apply,
/// including optional adjustments set to zero for tests that forbid them.
///
/// | Field | Selection rule |
/// | --- | --- |
/// | `x` | Required for Reset, LikelihoodRatio, Score, White, BreuschPagan, Glejser, Harvey and BreuschGodfrey. Forbidden for SignBias or alongside `volatility`. Optional otherwise. |
/// | `volatility` | Optional GARCH fit in place of a supplied innovation series when `x` is absent and the test permits that omission. |
/// | `order` | Required exactly for Reset, Bds, Arch, BreuschGodfrey, BoxPierce and LjungBox. Always require `1 <= order < y.len()`. |
/// | `additions` | Required exactly for LikelihoodRatio and Score. |
/// | `epsilon` | Required exactly for Bds. |
/// | `fit_df` | Allowed only for BoxPierce, LjungBox and Arch. Defaults to zero. |
///
/// These are necessary conditions. Regressions also require sufficient
/// variation, rank and residual degrees of freedom. See [`crate::regression_diagnostic()`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticSpec {
    /// One test, with an automatic intercept for every regression.
    pub test: DiagnosticTest,
    /// Consecutive finite innovations, or responses when x or volatility is present.
    pub y: Vec<f64>,
    /// Optional aligned OLS design excluding the intercept, one row per response.
    pub x: Option<Vec<Vec<f64>>>,
    /// Additional predictors by observation, required only for LikelihoodRatio
    /// and Score. Omit for other tests. Do not repeat the restricted design.
    pub additions: Option<Vec<Vec<f64>>>,
    /// Optional GARCH settings for converting returns into standardized innovations.
    pub volatility: Option<crate::GarchSpec>,
    /// Positive lag count for Arch, BreuschGodfrey, BoxPierce or LjungBox.
    /// For Reset supply the maximum power (at least two), for Bds the
    /// embedding dimension (at least two, leaving at least three embedded
    /// rows). Omit for every other test.
    pub order: Option<usize>,
    /// Optional fitted parameter adjustment for ARCH or portmanteau tests, default zero.
    pub fit_df: Option<usize>,
    /// Finite positive proximity threshold in innovation units for Bds.
    /// Required for Bds and absent for every other test.
    pub epsilon: Option<f64>,
}

/// Reference distribution for the reported statistic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticLaw {
    /// Upper-tail chi-squared test with the reported degrees of freedom.
    ChiSquared,
    /// Upper-tail F test with numerator and denominator degrees of freedom.
    F,
    /// Two-sided standard normal comparison for the signed BDS statistic.
    Normal,
    /// No model-free reference probability supplied.
    Descriptive,
}

/// One regression or innovation test with its effective row and parameter counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticFit {
    /// Test applied to the original or fitted innovations.
    pub test: DiagnosticTest,
    /// Effective rows after dropping any incomplete lag or embedding prefix.
    pub n_obs: usize,
    /// Dimensionless statistic interpreted using `law` and the applicable degrees of freedom.
    pub statistic: f64,
    /// Reference distribution and tail convention used for `p_value`.
    pub law: DiagnosticLaw,
    /// Chi-squared or numerator F degrees of freedom when applicable.
    pub df: Option<usize>,
    /// Residual degrees of freedom for RESET, absent for all other tests.
    pub denominator_df: Option<usize>,
    /// Nominal probability, omitted for descriptive statistics.
    pub p_value: Option<f64>,
}

fn chi(test: DiagnosticTest, n_obs: usize, statistic: f64, df: usize) -> Result<DiagnosticFit> {
    Ok(DiagnosticFit {
        test,
        n_obs,
        statistic,
        df: Some(df),
        denominator_df: None,
        law: DiagnosticLaw::ChiSquared,
        p_value: Some(chi_squared_survival(statistic, df)?),
    })
}

fn bound(n: usize, p: usize) -> Result<()> {
    if n <= p.saturating_add(1) {
        return Err(Error::Validation(
            "diagnostic needs positive residual degrees of freedom".into(),
        ));
    }
    check_work(
        n.saturating_mul(p).saturating_mul(p),
        "diagnostic regression",
    )?;
    check_workspace(n.saturating_mul(p + 2).saturating_mul(12))
}

fn design(data: &[Vec<f64>], n: usize) -> Result<Vec<f64>> {
    let p = data.first().map_or(0, Vec::len);
    if data.len() != n || data.iter().any(|row| row.len() != p) {
        return Err(Error::Validation(
            "regressors must be rectangular and aligned with every response".into(),
        ));
    }
    bound(n, p)?;
    let mut x = vec![0.; p * n];
    for j in 0..p {
        let column: Vec<_> = data.iter().map(|r| r[j]).collect();
        for (i, v) in Standardized::new(&column)?.values.into_iter().enumerate() {
            x[i * p + j] = v;
        }
    }
    Ok(x)
}

fn fit(x: &[f64], y: &[f64]) -> Result<LeastSquares> {
    LeastSquares::fit(x, x.len() / y.len(), y, true, None)
        .map_err(|err| crate::map_core_numeric("diagnostic regression", err))
}

fn nested(
    spec: &DiagnosticSpec,
    x: &[f64],
    restricted: &LeastSquares,
    order: usize,
) -> Result<DiagnosticFit> {
    let n = spec.y.len();
    let p = x.len() / n;
    let extra = if let Some(rows) = &spec.additions {
        design(rows, n)?
    } else {
        if order < 2 {
            return Err(Error::Validation(
                "RESET needs a maximum power of at least two".into(),
            ));
        }
        bound(n, p + order - 1)?;
        let fitted: Vec<_> = spec
            .y
            .iter()
            .zip(restricted.residuals())
            .map(|(y, e)| y - e)
            .collect();
        let mut powers = Vec::with_capacity(n * (order - 1));
        for v in Standardized::new(&fitted)?.values {
            let mut power = v;
            for _ in 2..=order {
                power *= v;
                powers.push(power);
            }
        }
        powers
    };
    let q = extra.len() / n;
    if q == 0 {
        return Err(Error::Validation(
            "nested regressions need additional columns".into(),
        ));
    }
    bound(n, p + q)?;
    let mut full = Vec::with_capacity(n * (p + q));
    for i in 0..n {
        full.extend_from_slice(&x[i * p..(i + 1) * p]);
        full.extend_from_slice(&extra[i * q..(i + 1) * q]);
    }
    // Project the restricted residuals on the full design. Their unexplained
    // part is the unrestricted residual vector by nesting. This avoids
    // subtracting nearly equal RSS values when new terms explain very little.
    let (residuals, _) = scaled_levels(restricted.residuals())?;
    let projection = fit(&full, &residuals)?;
    let partial = projection
        .r_squared()
        .ok_or_else(|| Error::Validation("restricted innovations must vary".into()))?;
    let remaining = projection.rss()? / neumaier_sum(residuals.iter().map(|x| x * x))?;
    if remaining <= powi(64. * f64::EPSILON, 2) {
        return Err(Error::Validation(
            "nested residual variance is unresolved".into(),
        ));
    }
    if spec.test == DiagnosticTest::Reset {
        let d = projection.residual_dof();
        let statistic = partial / remaining * d as f64 / q as f64;
        return Ok(DiagnosticFit {
            test: spec.test,
            n_obs: n,
            statistic,
            law: DiagnosticLaw::F,
            df: Some(q),
            denominator_df: Some(d),
            p_value: Some(f_survival(statistic, q, d)?),
        });
    }
    let per_row = if spec.test == DiagnosticTest::Score {
        partial
    } else {
        finstack_quant_core::math::elementary::log1p(partial / remaining)
    };
    chi(spec.test, n, n as f64 * per_row, q)
}

fn auxiliary(test: DiagnosticTest, x: &[f64], e: &[f64], order: usize) -> Result<DiagnosticFit> {
    use DiagnosticTest::*;
    let p = x.len() / e.len();
    let n = e.len() - usize::from(test == SignBias);
    let width = match test {
        White => p + p.saturating_mul(p + 1) / 2,
        BreuschGodfrey => p + order,
        SignBias => 3,
        _ => p,
    };
    bound(n, width)?;
    let mut design = Vec::with_capacity(n * width);
    let mut y = Vec::with_capacity(n);
    for i in e.len() - n..e.len() {
        let row = &x[i * p..(i + 1) * p];
        if test != SignBias {
            design.extend_from_slice(row);
        }
        match test {
            White => {
                for (j, a) in row.iter().enumerate() {
                    design.extend(row[j..].iter().map(|b| a * b));
                }
            }
            BreuschGodfrey => {
                for lag in 1..=order {
                    design.push(if lag > i { 0. } else { e[i - lag] });
                }
            }
            SignBias => {
                let z = e[i - 1];
                design.extend([f64::from(z < 0.), z.min(0.), z.max(0.)]);
            }
            _ => {}
        }
        y.push(match test {
            BreuschGodfrey => e[i],
            Glejser => e[i].abs(),
            Harvey if e[i].abs() <= 64. * f64::EPSILON => {
                return Err(Error::Validation(
                    "Harvey requires resolved nonzero residuals".into(),
                ));
            }
            Harvey => 2. * log(e[i].abs()),
            _ => e[i] * e[i],
        });
    }
    let r2 = fit(&design, &y)?
        .r_squared()
        .ok_or_else(|| Error::Validation("auxiliary response must vary".into()))?;
    chi(
        test,
        n,
        n as f64 * r2,
        if test == BreuschGodfrey { order } else { width },
    )
}

// Full-sample first-order correlation integral and shared-neighbour probability
// estimate the asymptotic variance. Both contrast terms use the shorter window.
fn bds(e: &[f64], m: usize, eps: f64) -> Result<DiagnosticFit> {
    let n = e.len();
    if m < 2 || n <= m + 1 || !eps.is_finite() || eps <= 0. {
        return Err(Error::Validation(
            "BDS requires dimension >= 2, three embedded rows and positive finite epsilon".into(),
        ));
    }
    check_work(n.saturating_mul(n).saturating_mul(m), "BDS")?;
    let mut counts = vec![0usize; n];
    let (mut pairs, mut embedded) = (0usize, 0usize);
    for i in 0..n {
        for j in 0..i {
            if (e[i] - e[j]).abs() < eps {
                counts[i] += 1;
                counts[j] += 1;
                if j >= m - 1 {
                    pairs += 1;
                    embedded +=
                        usize::from((1..m).all(|lag| (e[i - lag] - e[j - lag]).abs() < eps));
                }
            }
        }
    }
    let denom = n as f64 * (n - 1) as f64;
    let c = counts.iter().sum::<usize>() as f64 / denom;
    let k =
        neumaier_sum(counts.iter().map(|&d| d as f64 * (d as f64 - 1.)))? / denom / (n - 2) as f64;
    let dim = m as i32;
    // Factor the double root at K = C² out of the BDS variance polynomial.
    // The remaining coefficients are 1, 4, 9, ..., (m - 1)². Summing
    // nonnegative terms avoids cancellation for nearly uniform counts.
    let gap = (-c).mul_add(c, k);
    let polynomial = neumaier_sum(
        (0..dim - 1).map(|j| powi(f64::from(j + 1), 2) * powi(k, dim - 2 - j) * powi(c, 2 * j)),
    )?;
    let sigma = 2. * gap.abs() * polynomial.sqrt();
    if sigma <= 0. || gap.abs() <= 8. * f64::EPSILON * k.max(c * c) {
        return Err(Error::Validation(
            "BDS proximity counts give unresolved variance".into(),
        ));
    }
    let t = n - m + 1;
    let scale = 2. / (t as f64 * (t - 1) as f64);
    let statistic = ensure_finite_computation(
        (t as f64).sqrt() * (embedded as f64 * scale - powi(pairs as f64 * scale, dim)) / sigma,
        "unresolved BDS statistic",
    )?;
    Ok(DiagnosticFit {
        test: DiagnosticTest::Bds,
        n_obs: t,
        statistic,
        law: DiagnosticLaw::Normal,
        df: None,
        denominator_df: None,
        p_value: Some(2. * norm_cdf(-statistic.abs())?),
    })
}

/// Diagnose innovations directly or fit an aligned OLS or GARCH model first.
///
/// Both nested Gaussian regressions use the same response and restricted
/// design. Adding independent columns enforces strict nesting. The variance
/// tests use auxiliary N R², including the studentized Breusch–Pagan variant.
/// Serial tests assume consecutive observations in the supplied order.
///
/// # Arguments
///
/// * `spec` - Use the test-specific options in [`crate::DiagnosticSpec`]. Supply at
///   least three consecutive finite observations, oldest first. Give innovations
///   directly, align one predictor row per response without a constant for OLS, or
///   supply GARCH settings for returns. Sign bias requires standardized innovations.
///   Omit unused fields, including `order` on tests without a lag, power or embedding
///   parameter.
///
/// # Returns
///
/// One test statistic and effective observation count. The reference law
/// determines which degrees of freedom and tail probability are present.
/// Durbin–Watson is descriptive. Use [`crate::DiagnosticSpec`] to select
/// compatible settings for each test.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{regression_diagnostic, DiagnosticSpec, DiagnosticTest};
///
/// let result = regression_diagnostic(&DiagnosticSpec {
///     test: DiagnosticTest::DurbinWatson,
///     y: vec![0.1, -0.2, 0.4, -0.1, 0.2],
///     x: None, volatility: None, additions: None,
///     order: None, epsilon: None, fit_df: None,
/// })?;
/// assert_eq!(result.n_obs, 5);
/// assert!(result.p_value.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects incompatible options, rank deficiency, insufficient variation,
/// invalid orders, numerical failures and excessive work or workspace.
///
/// # References
///
/// Ljung and Box (1978), [On a measure of lack of fit in time series
/// models](https://doi.org/10.1093/biomet/65.2.297) describes the weighted
/// portmanteau statistic. The `BoxPierce` alternative uses a common sample-size
/// multiplier for all squared autocorrelations.
pub fn regression_diagnostic(spec: &DiagnosticSpec) -> Result<DiagnosticFit> {
    use DiagnosticTest::*;
    let test = spec.test;
    let n = spec.y.len();
    let needs_design = matches!(
        test,
        Reset | LikelihoodRatio | Score | White | BreuschPagan | Glejser | Harvey | BreuschGodfrey
    );
    let needs_order = matches!(
        test,
        Reset | Bds | Arch | BreuschGodfrey | BoxPierce | LjungBox
    );
    let order = spec.order.unwrap_or(0);
    let fit_df = spec.fit_df.unwrap_or(0);
    if n < 3
        || (needs_design && spec.x.is_none())
        || (spec.volatility.is_some() && spec.x.is_some())
        || (test == SignBias && spec.x.is_some())
        || (needs_order != spec.order.is_some())
        || (needs_order && !(1..n).contains(&order))
        || (matches!(test, LikelihoodRatio | Score) != spec.additions.is_some())
        || (spec.fit_df.is_some() && !matches!(test, BoxPierce | LjungBox | Arch))
        || (spec.epsilon.is_some() != (test == Bds))
    {
        return Err(Error::Validation(
            "insufficient rows or incompatible diagnostic settings".into(),
        ));
    }
    check_workspace(n.saturating_mul(16))?;
    check_finite(&spec.y)?;
    let x = spec
        .x
        .as_deref()
        .map(|rows| design(rows, n))
        .transpose()?
        .unwrap_or_default();
    let residuals = if spec.x.is_some() {
        if x.is_empty() && matches!(test, Reset | White | BreuschPagan | Glejser | Harvey) {
            return Err(Error::Validation(
                "this test needs a nonconstant predictor".into(),
            ));
        }
        let restricted = fit(&x, &spec.y)?;
        if crate::max_abs(restricted.residuals()) <= 64. * f64::EPSILON * crate::max_abs(&spec.y) {
            return Err(Error::Validation(
                "mean regression has no resolved innovations".into(),
            ));
        }
        if matches!(test, Reset | LikelihoodRatio | Score) {
            return nested(spec, &x, &restricted, order);
        }
        restricted.residuals().to_vec()
    } else if let Some(model) = &spec.volatility {
        crate::garch(&spec.y, model)?.standardized_residuals
    } else {
        spec.y.clone()
    };
    if let Some(epsilon) = spec.epsilon {
        return bds(&residuals, order, epsilon);
    }
    let (e, _) = scaled_levels(&residuals)?;
    match test {
        DurbinWatson => {
            let rss = neumaier_sum(e.iter().map(|v| v * v))?;
            if rss <= 0. {
                return Err(Error::Validation(
                    "Durbin-Watson needs nonzero residual energy".into(),
                ));
            }
            let statistic = neumaier_sum(e.windows(2).map(|w| powi(w[1] - w[0], 2)))? / rss;
            Ok(DiagnosticFit {
                test,
                n_obs: n,
                statistic,
                law: DiagnosticLaw::Descriptive,
                df: None,
                denominator_df: None,
                p_value: None,
            })
        }
        Arch => {
            let result = crate::arch_lm(
                &e,
                &crate::ArchLmSpec {
                    lags: order,
                    fit_df,
                },
            )?;
            chi(test, result.n_obs, result.statistic, result.lags)
        }
        BoxPierce | LjungBox => {
            let result = crate::correlogram(
                &e,
                &crate::CorrelogramSpec {
                    periods: None,
                    other: None,
                    max_lag: order,
                    fit_df,
                    bandwidth: 0,
                    kernel: crate::HacKernel::Bartlett,
                    demean: true,
                },
            )?;
            let statistic = if test == BoxPierce {
                n as f64 * neumaier_sum(result.acf[1..].iter().map(|v| v * v))?
            } else {
                result
                    .ljung_box
                    .ok_or_else(|| Error::Computation("missing consecutive lag pairs".into()))?
            };
            chi(test, n, statistic, result.df)
        }
        _ => auxiliary(test, &x, &e, order),
    }
}
