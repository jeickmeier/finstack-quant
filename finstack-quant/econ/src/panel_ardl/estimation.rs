//! Estimate error-correction models on each entity’s complete calendar
//! windows.
//!
//! Mean group averages unit long-run ratios. Pooled mean group fits one
//! equilibrium vector with unit-specific adjustment and short-run responses.
//! Dynamic fixed effects also pools adjustment, short-run slopes and
//! innovation variance. The unit records preserve residual order under all
//! three restrictions.

use super::profile;
use crate::{
    ArdlOrder, Covariance, FeSpec, LinearSpec, PanelIndex, check_finite, check_names, check_work,
    check_workspace, ensure_finite_computation, fixed_effects, linear, map_core_numeric,
    regression::inference::quadratic,
    series::var::{ROOT_LIMIT, ar_radius},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        special_functions::chi_squared_survival,
        stats::LeastSquares,
        summation::{neumaier_sum, scaled_dot, scaled_mean_square},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Restrictions determining which relationships are shared across entities.
///
/// Use MG for unrestricted heterogeneity, PMG for a common equilibrium
/// with distinct transitions, or DFE for common dynamics as well. Unit
/// intercepts remain separate whenever included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PanelArdlMethod {
    /// Mean group. Average the unrestricted unit long-run vectors with equal weights.
    Mg,
    /// Pooled mean group. Only long-run slopes are common.
    Pmg,
    /// Dynamic fixed effects. All slopes and the innovation variance are common.
    Dfe,
}

/// Deterministic terms in the first-difference equation, outside the long-run relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PanelArdlTrend {
    /// No deterministic terms, including no unit effects.
    None,
    /// An entity-specific intercept outside the long-run relation.
    Constant,
    /// Unit constants and elapsed periods since the first input date for each entity.
    Linear,
}

/// A level observation, before any lags or differences.
///
/// Supply one row per observed entity–period pair. Omit missing dates so that
/// windows spanning a gap can be excluded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelArdlRow {
    /// Unit identifier, jointly unique with period.
    pub entity: i32,
    /// Integer calendar ordinal, with unit spacing between consecutive observations.
    pub period: i32,
    /// Finite outcome level before differencing, in common units across entities.
    pub y: f64,
    /// Contemporaneous drivers in level units and specification order.
    pub x: Vec<f64>,
}

/// Common unit equation and pooling assumptions.
///
/// Each entity needs more complete windows than coefficients in its
/// unrestricted equation, even for DFE. A window includes the current date
/// and `max(p, q)` consecutive preceding dates. All methods validate the
/// PMG iteration limit and tolerance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelArdlSpec {
    /// Distinct nonempty driver labels in column order. At least one driver is required.
    pub names: Vec<String>,
    /// Finite observations for at least two entities in any order. Unbalanced samples are allowed.
    pub rows: Vec<PanelArdlRow>,
    /// Positive autoregressive order p and common nonnegative last driver lag
    /// q. At q = 0 the equation uses current driver levels without driver
    /// differences.
    pub order: ArdlOrder,
    /// Restrictions on equilibrium slopes, short-run dynamics and unit variances.
    pub method: PanelArdlMethod,
    /// Deterministic terms included in the differenced equation outside equilibrium.
    pub trend: PanelArdlTrend,
    /// Positive cap on accepted PMG updates, default 200 when omitted in
    /// serialized input. Validated for all methods.
    #[serde(default = "iterations")]
    pub max_iter: usize,
    /// Relative PMG slope-step tolerance in (0, 1), default 1e-8 when omitted
    /// in serialized input. Every long-run slope step must meet this
    /// threshold.
    #[serde(default = "tolerance")]
    pub tolerance: f64,
}

fn iterations() -> usize {
    200
}
fn tolerance() -> f64 {
    1e-8
}

/// Fitted equation for one entity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelArdlUnit {
    /// Original entity code for these retained equation dates.
    pub entity: i32,
    /// Retained zero-based source row numbers in calendar order.
    pub rows: Vec<usize>,
    /// Constant in outcome units per period, absent under the no-trend specification.
    pub intercept: Option<f64>,
    /// Loading on the lagged disequilibrium, in inverse periods.
    pub adjustment: f64,
    /// Absolute adjustment at most the square root of machine epsilon.
    pub weak_adjustment: bool,
    /// Outcome per driver unit, common under PMG and DFE. Weak unrestricted ratios are absent.
    pub long_run: Option<Vec<f64>>,
    /// Slopes on differences and any linear trend, in short_run_names order.
    pub short_run: Vec<f64>,
    /// Largest autoregressive companion eigenvalue modulus. Values at least one imply instability.
    pub radius: f64,
    /// Outcome innovations in retained row order.
    pub residuals: Vec<f64>,
    /// Gaussian maximum likelihood variance in squared outcome units, pooled for DFE.
    pub variance: f64,
}

/// Joint test of equality to the unrestricted mean group long-run slopes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelArdlHausman {
    /// Unrestricted mean group estimate on the same sample.
    pub mean_group: Vec<f64>,
    /// Quadratic form using mean group covariance less restricted covariance.
    pub statistic: f64,
    /// Chi-square degrees of freedom, one per long-run driver slope.
    pub df: usize,
    /// Asymptotic upper-tail chi-squared probability under the pooling restrictions.
    pub p_value: f64,
}

/// Dynamic panel estimates, sorted by entity.
///
/// `adjustment` and `short_run` weight each unit equally even in an
/// unbalanced panel. `long_run` is a mean of unit ratios only for MG.
/// Check `converged` and `warnings` before interpreting a pooled estimate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelArdlFit {
    /// Pooling restrictions used in the fit.
    pub method: PanelArdlMethod,
    /// Fitted lag orders in calendar periods.
    pub order: ArdlOrder,
    /// Deterministic specification applied to each differenced equation.
    pub trend: PanelArdlTrend,
    /// Labels for long-run slopes and both covariance axes.
    pub names: Vec<String>,
    /// Labels for differenced outcome lags, differenced drivers by lag, and optional time slope.
    pub short_run_names: Vec<String>,
    /// Equal-weight mean of the unit short-run slopes in short_run_names order.
    pub short_run: Vec<f64>,
    /// Equal-weight mean adjustment in inverse periods.
    pub adjustment: f64,
    /// One conditional equation per input entity in ascending code order.
    pub units: Vec<PanelArdlUnit>,
    /// Equal-weight average under MG, common vector otherwise. Absent for weak MG or DFE ratios.
    pub long_run: Option<Vec<f64>>,
    /// MG between-unit covariance of the mean, PMG inverse efficient information or
    /// DFE delta-method entity-clustered CR1. Absent for undefined ratios or failed convergence.
    pub covariance: Option<Vec<Vec<f64>>>,
    /// Long-run standard errors in driver order, absent when covariance is unavailable.
    pub std_errors: Option<Vec<f64>>,
    /// Gaussian conditional log likelihood, including the normalizing constant.
    pub log_likelihood: f64,
    /// Number of accepted PMG updates, zero for direct fits.
    pub iterations: usize,
    /// Whether a direct fit completed or the PMG scoring step met tolerance.
    pub converged: bool,
    /// Restricted versus MG comparison, absent for MG or an unidentified comparison.
    pub hausman: Option<PanelArdlHausman>,
    /// Weak adjustment, unstable dynamics, failed convergence or unavailable test diagnostics.
    pub warnings: Vec<String>,
}

pub(super) struct Sample {
    pub(super) entity: i32,
    pub(super) rows: Vec<usize>,
    // [lagged y, driver levels, short-run terms], excluding intercept.
    pub(super) design: Vec<f64>,
    pub(super) dy: Vec<f64>,
}

pub(super) struct Equation {
    pub(super) intercept: Option<f64>,
    pub(super) adjustment: f64,
    pub(super) long_run: Option<Vec<f64>>,
    pub(super) short_run: Vec<f64>,
    pub(super) residuals: Vec<f64>,
    pub(super) variance: f64,
}

pub(super) struct Slopes {
    pub(super) values: Vec<f64>,
    pub(super) covariance: Option<Vec<Vec<f64>>>,
}

pub(super) struct Estimate {
    pub(super) equations: Vec<Equation>,
    pub(super) slopes: Option<Slopes>,
    pub(super) iterations: usize,
    pub(super) converged: bool,
}

impl PanelArdlSpec {
    pub(super) fn intercept(&self) -> bool {
        self.trend != PanelArdlTrend::None
    }

    pub(super) fn width(&self) -> usize {
        self.names
            .len()
            .saturating_mul(self.order.q.saturating_add(1))
            .saturating_add(self.order.p)
            .saturating_add(usize::from(self.trend == PanelArdlTrend::Linear))
    }

    pub(super) fn short_names(&self) -> Vec<String> {
        let mut names: Vec<_> = (1..self.order.p).map(|lag| format!("dy[{lag}]")).collect();
        for lag in 0..self.order.q {
            names.extend(self.names.iter().map(|name| format!("d({name})[{lag}]")));
        }
        if self.trend == PanelArdlTrend::Linear {
            names.push("trend".into());
        }
        names
    }

    pub(super) fn samples(&self) -> Result<Vec<Sample>> {
        check_names(&self.names, true)?;
        let ArdlOrder { p, q } = self.order;
        let window = p.max(q);
        if self.names.is_empty() || p == 0 || window >= self.rows.len() {
            return Err(Error::Validation(
                "panel ARDL requires drivers, p >= 1 and supported calendar lags".into(),
            ));
        }
        if self.max_iter == 0 || !(self.tolerance > 0. && self.tolerance < 1.) {
            return Err(Error::Validation(
                "panel ARDL requires positive max_iter and tolerance in (0,1)".into(),
            ));
        }
        let width = self.width();
        let size = self.rows.len().saturating_mul(width);
        check_workspace(size.saturating_mul(12))?;
        check_work(size.saturating_mul(width), "panel ARDL design")?;
        let mut groups = BTreeMap::<i32, BTreeMap<i32, usize>>::new();
        for (i, row) in self.rows.iter().enumerate() {
            check_finite(row.x.iter().chain([&row.y]))?;
            if row.x.len() != self.names.len()
                || groups
                    .entry(row.entity)
                    .or_default()
                    .insert(row.period, i)
                    .is_some()
            {
                return Err(Error::Validation(
                    "panel ARDL requires unique entity-period keys and one value per driver".into(),
                ));
            }
        }
        if groups.len() < 2 {
            return Err(Error::Validation(
                "panel ARDL needs at least two entities".into(),
            ));
        }
        groups
            .into_iter()
            .map(|(entity, group)| self.unit_sample(entity, group.into_values().collect()))
            .collect()
    }

    pub(super) fn unit_sample(&self, entity: i32, indices: Vec<usize>) -> Result<Sample> {
        let ArdlOrder { p, q } = self.order;
        let window = p.max(q);
        let lags = vec![q; self.names.len()];
        let at = |t: usize| &self.rows[indices[t]];
        let mut sample = Sample {
            entity,
            rows: Vec::new(),
            design: Vec::new(),
            dy: Vec::new(),
        };
        for (t, &index) in indices.iter().enumerate().skip(window) {
            // Sorted, distinct integer dates span exactly the window only if
            // every intervening observation is present.
            if i64::from(at(t).period) - i64::from(at(t - window).period) != window as i64 {
                continue;
            }
            sample.rows.push(index);
            sample.dy.push(at(t).y - at(t - 1).y);
            let x = &mut sample.design;
            crate::distributed::lags::ecm_row(
                x,
                p,
                &lags,
                |lag| at(t - lag).y,
                |lag| &at(t - lag).x,
            );
            if self.trend == PanelArdlTrend::Linear {
                x.push(f64::from(at(t).period) - f64::from(at(0).period));
            }
        }
        if sample.rows.len() <= self.width() + usize::from(self.intercept()) {
            return Err(Error::Validation(format!(
                "entity {entity} has too few complete lag windows for unrestricted panel ARDL"
            )));
        }
        Ok(sample)
    }
}

pub(super) fn variance(residuals: &[f64]) -> Result<f64> {
    let v = scaled_mean_square(residuals)?;
    if v <= 0. {
        return Err(Error::Validation(
            "panel ARDL needs positive innovation variance".into(),
        ));
    }
    Ok(v)
}

pub(super) fn likelihood(equations: &[Equation]) -> Result<f64> {
    let normalizer = 1.0 + elementary::log(std::f64::consts::TAU);
    neumaier_sum(equations.iter().map(|unit| {
        -0.5 * unit.residuals.len() as f64 * (normalizer + elementary::log(unit.variance))
    }))
}

pub(super) fn weak(phi: f64) -> bool {
    phi.abs() <= f64::EPSILON.sqrt()
}

fn ratios(beta: &[f64], k: usize) -> Result<Option<Vec<f64>>> {
    if weak(beta[0]) {
        return Ok(None);
    }
    beta[1..=k]
        .iter()
        .map(|b| ensure_finite_computation(-b / beta[0], "panel ARDL long-run ratio overflow"))
        .collect::<Result<_>>()
        .map(Some)
}

pub(super) fn matrix(
    k: usize,
    mut entry: impl FnMut(usize, usize) -> Result<f64>,
) -> Result<Vec<Vec<f64>>> {
    let mut result = vec![vec![0.; k]; k];
    for i in 0..k {
        for j in 0..=i {
            let value = ensure_finite_computation(entry(i, j)?, "panel ARDL covariance overflow")?;
            result[i][j] = value;
            result[j][i] = value;
        }
    }
    Ok(result)
}

fn mean_group(spec: &PanelArdlSpec, samples: &[Sample]) -> Result<Estimate> {
    let k = spec.names.len();
    let mut equations = Vec::new();
    for sample in samples {
        let fit = LeastSquares::fit(
            &sample.design,
            spec.width(),
            &sample.dy,
            spec.intercept(),
            None,
        )?;
        let beta = &fit.coefficients()[usize::from(spec.intercept())..];
        if crate::regression::linear::negligible_residual(
            fit.residuals(),
            &sample.dy,
            spec.intercept(),
        ) {
            return Err(Error::Validation(format!(
                "entity {} has a degenerate panel ARDL innovation variance",
                sample.entity
            )));
        }
        equations.push(Equation {
            intercept: spec.intercept().then(|| fit.coefficients()[0]),
            adjustment: beta[0],
            long_run: ratios(beta, k)?,
            short_run: beta[1 + k..].to_vec(),
            residuals: fit.residuals().to_vec(),
            variance: variance(fit.residuals())?,
        });
    }
    let vectors: Option<Vec<_>> = equations.iter().map(|u| u.long_run.as_ref()).collect();
    let slopes = if let Some(vectors) = vectors {
        let n = vectors.len() as f64;
        let values = (0..k)
            .map(|j| neumaier_sum(vectors.iter().map(|v| v[j] / n)))
            .collect::<Result<Vec<_>>>()?;
        let covariance = matrix(k, |i, j| {
            neumaier_sum(
                vectors
                    .iter()
                    .map(|v| (v[i] - values[i]) * (v[j] - values[j]) / (n * (n - 1.))),
            )
        })?;
        Some(Slopes {
            values,
            covariance: Some(covariance),
        })
    } else {
        None
    };
    Ok(Estimate {
        equations,
        slopes,
        iterations: 0,
        converged: true,
    })
}

fn dfe(spec: &PanelArdlSpec, samples: &[Sample]) -> Result<Estimate> {
    let x: Vec<_> = samples
        .iter()
        .flat_map(|s| s.design.iter().copied())
        .collect();
    let y: Vec<_> = samples.iter().flat_map(|s| s.dy.iter().copied()).collect();
    let entities = samples
        .iter()
        .flat_map(|s| std::iter::repeat_n(s.entity, s.rows.len()))
        .collect();
    let names = (0..spec.width()).map(|j| format!("ecm[{j}]")).collect();
    let fit = if spec.intercept() {
        let periods = samples
            .iter()
            .flat_map(|s| s.rows.iter().map(|&i| spec.rows[i].period))
            .collect();
        fixed_effects(
            &x,
            &y,
            &FeSpec {
                names,
                panel: PanelIndex {
                    entities,
                    periods,
                    time_effects: false,
                },
                covariance: Covariance::Cr1,
                level: 0.95,
            },
        )?
        .fit
    } else {
        linear(
            &x,
            &y,
            &LinearSpec {
                names,
                intercept: false,
                covariance: Covariance::Cr1,
                level: 0.95,
                clusters: Some(entities),
                other_clusters: None,
                weights: None,
                periods: None,
            },
        )?
    };
    let beta = &fit.coefficients;
    let k = spec.names.len();
    let ratios = ratios(beta, k)?;
    let slopes = if let Some(values) = ratios.as_ref() {
        // Jacobian of -b_j/phi has entries -theta_j/phi and -1/phi.
        let v = &fit.covariance;
        let covariance = matrix(k, |i, j| {
            Ok((values[i] * values[j] * v[0][0]
                + values[i] * v[0][j + 1]
                + values[j] * v[i + 1][0]
                + v[i + 1][j + 1])
                / beta[0]
                / beta[0])
        })?;
        Some(Slopes {
            values: values.clone(),
            covariance: Some(covariance),
        })
    } else {
        None
    };
    let variance = variance(&fit.residuals)?;
    let mut offset = 0;
    let mut equations = Vec::new();
    for s in samples {
        let intercept = if spec.intercept() {
            let mut errors = Vec::with_capacity(s.dy.len());
            for (row, y) in s.design.chunks_exact(spec.width()).zip(&s.dy) {
                errors.push(y - scaled_dot(row, beta)?);
            }
            Some(neumaier_sum(errors)? / s.dy.len() as f64)
        } else {
            None
        };
        let end = offset + s.rows.len();
        equations.push(Equation {
            intercept,
            adjustment: beta[0],
            long_run: ratios.clone(),
            short_run: beta[1 + k..].to_vec(),
            residuals: fit.residuals[offset..end].to_vec(),
            variance,
        });
        offset = end;
    }
    Ok(Estimate {
        equations,
        slopes,
        iterations: 0,
        converged: true,
    })
}

fn comparison(
    mg: Option<&Slopes>,
    restricted: Option<&Slopes>,
) -> Result<Option<PanelArdlHausman>> {
    let (Some(mg), Some(restricted)) = (mg, restricted) else {
        return Ok(None);
    };
    let (Some(v), Some(w)) = (&mg.covariance, &restricted.covariance) else {
        return Ok(None);
    };
    let delta: Vec<_> = mg
        .values
        .iter()
        .zip(&restricted.values)
        .map(|(a, b)| a - b)
        .collect();
    let df = delta.len();
    let covariance = matrix(df, |i, j| Ok(v[i][j] - w[i][j]))?;
    let Some(statistic) = quadratic(&delta, &covariance)? else {
        return Ok(None);
    };
    Ok(Some(PanelArdlHausman {
        mean_group: mg.values.clone(),
        statistic,
        df,
        p_value: chi_squared_survival(statistic, df)?,
    }))
}

fn fit(spec: &PanelArdlSpec) -> Result<PanelArdlFit> {
    let samples = spec.samples()?;
    let mg = mean_group(spec, &samples)?;
    let mut warnings = Vec::new();
    if mg.slopes.is_none() && spec.method != PanelArdlMethod::Mg {
        warnings.push("At least one unrestricted unit adjustment is near zero. The mean group comparison is unidentified.".into());
    }
    let (estimate, hausman) = if spec.method == PanelArdlMethod::Mg {
        (mg, None)
    } else {
        let estimate = match spec.method {
            PanelArdlMethod::Pmg => profile::pooled(spec, &samples, &mg)?,
            _ => dfe(spec, &samples)?,
        };
        let test = comparison(mg.slopes.as_ref(), estimate.slopes.as_ref())?;
        (estimate, test)
    };
    if !estimate.converged {
        warnings.push("PMG did not converge. Treat the last iterate as provisional.".into());
    }
    if hausman.is_none() && spec.method != PanelArdlMethod::Mg {
        warnings.push("Hausman comparison requires identified estimates and a positive definite covariance difference.".into());
    }
    let log_likelihood = likelihood(&estimate.equations)?;
    let mut units = Vec::new();
    for (sample, eq) in samples.into_iter().zip(estimate.equations) {
        let entity = sample.entity;
        let weak_adjustment = weak(eq.adjustment);
        if weak_adjustment {
            warnings.push(format!("Entity {entity} has near-zero adjustment. Its own dynamics weakly identify a long-run relationship."));
        }
        let mut ar = vec![0.; spec.order.p];
        ar[0] = 1. + eq.adjustment;
        for j in 1..spec.order.p {
            ar[j - 1] += eq.short_run[j - 1];
            ar[j] -= eq.short_run[j - 1];
        }
        let radius = ar_radius(&ar)?;
        if radius >= ROOT_LIMIT {
            warnings.push(format!(
                "Entity {entity} has unstable or boundary dynamics."
            ));
        }
        units.push(PanelArdlUnit {
            entity,
            rows: sample.rows,
            intercept: eq.intercept,
            adjustment: eq.adjustment,
            weak_adjustment,
            long_run: eq.long_run,
            short_run: eq.short_run,
            radius,
            residuals: eq.residuals,
            variance: eq.variance,
        });
    }
    let (long_run, covariance) = estimate
        .slopes
        .map_or((None, None), |s| (Some(s.values), s.covariance));
    let std_errors = covariance
        .as_ref()
        .map(|v| {
            v.iter()
                .enumerate()
                .map(|(i, row)| {
                    ensure_finite_computation(row[i].sqrt(), "invalid panel ARDL long-run variance")
                })
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?;
    let n = units.len() as f64;
    let adjustment = neumaier_sum(units.iter().map(|u| u.adjustment / n))?;
    let short_run_names = spec.short_names();
    let short_run = (0..short_run_names.len())
        .map(|j| neumaier_sum(units.iter().map(|u| u.short_run[j] / n)))
        .collect::<Result<_>>()?;
    Ok(PanelArdlFit {
        method: spec.method,
        order: spec.order,
        trend: spec.trend,
        names: spec.names.clone(),
        short_run_names,
        short_run,
        adjustment,
        units,
        long_run,
        covariance,
        std_errors,
        log_likelihood,
        iterations: estimate.iterations,
        converged: estimate.converged,
        hausman,
        warnings,
    })
}

/// Estimate a panel ARDL and compare pooled long-run slopes to the mean group.
///
/// The response is Δy. Each equation uses `φ(y[t−1] − θ′x[t−1])`, p−1 lags of
/// Δy and q terms of Δx starting at t. For q=0 the level term uses `x[t]`
/// and there are no Δx terms. A gap excludes all windows crossing it.
/// MG averages unit ratios. PMG profiles the conditional Gaussian likelihood
/// over unit slopes and variances with Fisher scoring for the common θ.
/// Its convergence is local. DFE absorbs entity constants when requested.
/// The asymptotic Hausman reference assumes efficiency of the restricted
/// estimator under the null. No stationarity or cointegration test is implied.
///
/// # Arguments
///
/// * `spec` - [`crate::PanelArdlSpec`] specifies at least two entities with
///   unique integer dates and one finite level per named driver in each row. Set
///   a positive outcome lag count and a common nonnegative last driver lag.
///   Choose deterministic terms outside the long-run relation and which slopes
///   to pool. Every unit needs enough uninterrupted windows to fit the
///   unrestricted equation, even for common slopes.
///
/// # Returns
///
/// Unit equations with retained input indices and panel summaries. Weak MG or
/// DFE adjustment can leave long-run slopes absent. A stalled PMG search
/// retains provisional slopes with `converged = false` and no covariance. A
/// Hausman comparison also requires an identified MG fit and a positive
/// definite covariance difference.
///
/// # Errors
///
/// Returns a validation error for unsupported lags, duplicate observations,
/// insufficient residual degrees of freedom, rank-deficient unit equations
/// or degenerate innovation variance. Uniformly weak adjustment prevents
/// PMG identification. Numerical failures return a computation error.
///
/// # References
///
/// - Pesaran, Shin and Smith (1999). [Pooled Mean Group Estimation of Dynamic
///   Heterogeneous Panels](https://doi.org/10.1080/01621459.1999.10474156). PMG
///   shares long-run slopes while allowing heterogeneous short-run responses.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     ArdlOrder, PanelArdlMethod, PanelArdlRow, PanelArdlSpec, PanelArdlTrend, panel_ardl,
/// };
///
/// let rows = [
///     (1, 1, 2., 4.), (1, 2, 4., 3.), (1, 3, 1., 2.),
///     (1, 4, 3., 5.), (1, 5, 2., 1.), (1, 6, 5., 3.),
///     (2, 1, 3., 1.), (2, 2, 5., 4.), (2, 3, 2., 3.),
///     (2, 4, 4., 2.), (2, 5, 1., 5.), (2, 6, 3., 4.),
/// ].into_iter().map(|(entity, period, y, x)| PanelArdlRow {
///     entity, period, y, x: vec![x],
/// }).collect();
/// let fit = panel_ardl(&PanelArdlSpec {
///     names: vec!["volume".into()], rows, order: ArdlOrder { p: 1, q: 0 },
///     method: PanelArdlMethod::Mg, trend: PanelArdlTrend::Constant,
///     max_iter: 200, tolerance: 1e-8,
/// })?;
/// assert_eq!(fit.units[1].rows, [7, 8, 9, 10, 11]);
/// assert!(fit.hausman.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn panel_ardl(spec: &PanelArdlSpec) -> Result<PanelArdlFit> {
    fit(spec).map_err(|error| map_core_numeric("panel ARDL", error))
}
