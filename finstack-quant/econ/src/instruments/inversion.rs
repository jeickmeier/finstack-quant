//! Test inversion preserves both analytic infinite tails and finite-grid censoring.
//!
//! Scalar nulls use one retained sample throughout. Grid endpoints mark
//! the limits of the search, whereas analytic inversion can establish
//! unbounded tails even without a finite candidate grid.

use super::k_class::{RANK, partial, svd};
use crate::causal::iv::Sample;
use crate::{Covariance, InstrumentTest, IvSpec, PanelSummary, ensure_finite_computation};
use finstack_quant_core::math::{
    elementary, solver::BrentSolver, special_functions::f_survival, stats::LeastSquares,
    summation::neumaier_sum,
};
use finstack_quant_core::{Error, Result};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Inputs for scalar Anderson–Rubin confidence-set inversion.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AndersonRubinSetSpec {
    /// Flat observation-major exogenous predictors in control-label order.
    pub controls: Vec<f64>,
    /// Finite structural outcomes aligned to treatment and instrument rows before panel pruning.
    pub y: Vec<f64>,
    /// One endogenous regressor in outcome row order.
    pub treatment: Vec<f64>,
    /// Flat observation-major excluded instruments in instrument-label order.
    pub instruments: Vec<f64>,
    /// Reduced-form design, covariance, coverage probability and optional fixed effects.
    pub model: IvSpec,
    /// Strictly increasing finite candidate effects in outcome units per treatment unit.
    /// A supplied grid must be nonempty. Omit only for analytic inversion of the classical F test.
    pub grid: Option<Vec<f64>>,
}

/// Closed interval for classical inversion or a consecutive run on a supplied grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AndersonRubinComponent {
    /// First accepted value, absent for a proven negative infinite tail.
    pub lower: Option<f64>,
    /// Last accepted value, absent for a proven positive infinite tail.
    pub upper: Option<f64>,
    /// Lower value equals the first candidate on a finite grid.
    pub lower_truncated: bool,
    /// Upper value equals the final candidate on a finite grid.
    pub upper_truncated: bool,
}

/// Scalar confidence set with a common reduced-form estimation sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AndersonRubinSetFit {
    /// Nominal two-sided coverage as a fraction strictly between zero and one.
    pub level: f64,
    /// Sampling covariance used for every candidate.
    pub covariance: Covariance,
    /// Accepted components in ascending order. Empty means every candidate was rejected.
    pub components: Vec<AndersonRubinComponent>,
    /// Nonrejection mask in candidate order. Empty for analytic inversion.
    pub accepted: Vec<bool>,
    /// Individual nulls and test results on the grid. Empty for analytic inversion.
    pub tests: Vec<InstrumentTest>,
    /// Zero-based original row indices retained for every tested coefficient.
    pub rows: Vec<usize>,
    /// Fixed-effect absorption and singleton diagnostics, absent for cross sections.
    pub panel: Option<PanelSummary>,
}

pub(crate) fn runs(grid: &[f64], accepted: &[bool]) -> Vec<AndersonRubinComponent> {
    let mut result = Vec::new();
    let mut i = 0;
    while i < grid.len() {
        if !accepted[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i + 1 < grid.len() && accepted[i + 1] {
            i += 1
        }
        result.push(AndersonRubinComponent {
            lower: Some(grid[start]),
            upper: Some(grid[i]),
            lower_truncated: start == 0,
            upper_truncated: i + 1 == grid.len(),
        });
        i += 1;
    }
    result
}

// Solve a b² + 2 h b + c <= 0. The product of roots avoids cancellation
// in the smaller root when the two endpoint magnitudes differ sharply.
pub(crate) fn quadratic(a: f64, h: f64, c: f64, scale: f64) -> Result<Vec<AndersonRubinComponent>> {
    let interval = |lower, upper| AndersonRubinComponent {
        lower,
        upper,
        lower_truncated: false,
        upper_truncated: false,
    };
    let endpoint = |x: f64| {
        ensure_finite_computation(x * scale, "Anderson–Rubin endpoint cannot be represented")
            .map(Some)
    };
    let all_or_empty = |all: bool| {
        if all {
            vec![interval(None, None)]
        } else {
            Vec::new()
        }
    };
    if a == 0. {
        if h == 0. {
            return Ok(all_or_empty(c <= 0.));
        }
        let root = endpoint(-0.5 * c / h)?;
        return Ok(vec![if h > 0. {
            interval(None, root)
        } else {
            interval(root, None)
        }]);
    }
    let disc = h.mul_add(h, -a * c);
    if disc < 0. {
        return Ok(all_or_empty(a < 0.));
    }
    if disc == 0. {
        let root = endpoint(-h / a)?;
        return Ok(if a < 0. {
            all_or_empty(true)
        } else {
            vec![interval(root, root)]
        });
    }
    let q = -h - disc.sqrt().copysign(h);
    let (u, v) = (q / a, c / q);
    let (lo, hi) = (endpoint(u.min(v))?, endpoint(u.max(v))?);
    Ok(if a < 0. {
        vec![interval(None, lo), interval(hi, None)]
    } else {
        vec![interval(lo, hi)]
    })
}

// The classical test accepts when the excluded-instrument fitted sum
// of squares is at most critical * q / df times unrestricted residual SS.
// Both sides are quadratic forms in the same null-adjusted response.
fn analytic(spec: &AndersonRubinSetSpec, sample: &Sample) -> Result<Vec<AndersonRubinComponent>> {
    let q = spec.model.instruments.len();
    let p = spec.model.controls.len();
    let n = sample.y.len();
    let df = n - p - q - usize::from(spec.model.intercept);
    let alpha = 1. - spec.model.level;
    let critical = elementary::exp(BrentSolver::new(1e-13, 160)?.solve_in_bracket(
        |log_f| {
            let tail = f_survival(elementary::exp(log_f), q, df)?;
            Ok(elementary::log(tail.max(f64::MIN_POSITIVE)) - elementary::log(alpha))
        },
        -100.,
        100.,
    )?);
    let weight = critical * (q as f64 / df as f64);
    let mut fitted = DMatrix::zeros(n, 2);
    let mut errors = DMatrix::zeros(n, 2);
    let mut scales = [1.; 2];
    for (j, column) in [&sample.y, &sample.d].into_iter().enumerate() {
        let restricted = partial(&spec.controls, p, spec.model.intercept, column)?;
        let full = LeastSquares::fit(&sample.design, p + q, column, spec.model.intercept, None)?;
        let scale = crate::max_abs(&restricted);
        if scale > 0. {
            scales[j] = scale
        }
        for (i, e) in full.residuals().iter().enumerate() {
            fitted[(i, j)] = (restricted[i] - e) / scales[j];
            errors[(i, j)] = e / scales[j];
        }
    }
    // A singular denominator can leave isolated undefined candidates.
    // A constant positive denominator is valid when D lies in span(Z).
    let rank = svd(errors.clone())?.rank(RANK);
    let tol = 8. * f64::EPSILON * n as f64;
    if rank == 0 || (rank == 1 && errors.column(1).amax() > tol) {
        return Err(Error::Validation(
            "Analytic Anderson–Rubin denominator is singular. Supply a grid avoiding undefined tests".into(),
        ));
    }
    let form =
        |j, k| {
            neumaier_sum((0..n).map(|i| {
                fitted[(i, j)] * fitted[(i, k)] - weight * errors[(i, j)] * errors[(i, k)]
            }))
        };
    let scale =
        ensure_finite_computation(scales[0] / scales[1], "Anderson–Rubin scales overflowed")?;
    if scale <= 0. {
        return Err(Error::Computation(
            "Anderson–Rubin scales underflowed".into(),
        ));
    }
    quadratic(form(1, 1)?, -form(0, 1)?, form(0, 0)?, scale)
}

/// Invert the scalar Anderson–Rubin test without imposing first-stage strength.
///
/// Analytic classical inversion solves a quadratic inequality. Grid inversion
/// reports consecutive nonrejected candidates without interpolating between
/// them or extrapolating beyond the supplied range. A test is accepted when
/// its upper-tail probability is at least one minus the specified coverage.
///
/// # Arguments
///
/// * `spec` - Use [`crate::AndersonRubinSetSpec`] to align finite outcomes and a
///   single observed endogenous series with the control and excluded-instrument
///   matrices. Flatten each matrix by observation in the corresponding
///   [`crate::IvSpec`] label order. Set fractional confidence coverage on the model.
///   Supply a nonempty, strictly increasing grid of finite slopes in outcome units
///   per treatment unit. Only classical covariance permits omitting the grid for
///   analytic inversion.
///
/// # Returns
///
/// A possibly empty or disconnected confidence set. An absent analytic
/// endpoint indicates an infinite tail. On a grid, a truncated endpoint
/// means the search stopped there. `accepted` and `tests` follow grid order
/// and are empty after analytic inversion.
///
/// # Errors
///
/// Rejects invalid reduced forms, malformed grids, unavailable tests and
/// singular analytic denominators. An undefined test never counts as rejection.
///
/// # References
///
/// Anderson and Rubin (1949), [Estimation of the Parameters of a Single
/// Equation in a Complete System of Stochastic Equations](https://www.jstor.org/stable/2236803)
/// gives the classical null test. Robust and clustered variants here use
/// an asymptotic Wald reference instead of the classical F law.
pub fn anderson_rubin_set(spec: &AndersonRubinSetSpec) -> Result<AndersonRubinSetFit> {
    let model = &spec.model;
    if let Some(grid) = &spec.grid {
        crate::check_finite(grid)?;
        if grid.is_empty() || grid.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(Error::Validation(
                "Anderson–Rubin grid must be nonempty and strictly increasing".into(),
            ));
        }
        crate::check_workspace(grid.len().saturating_mul(28))?;
    } else if model.covariance != Covariance::Classical {
        return Err(Error::Validation(
            "Robust or clustered Anderson–Rubin inversion requires a grid".into(),
        ));
    }
    let sample = Sample::prepare(
        &spec.controls,
        &spec.y,
        &spec.treatment,
        &spec.instruments,
        model,
    )?;
    let width = sample.reduced.names.len() + usize::from(model.intercept);
    let count = spec.grid.as_ref().map_or(4, Vec::len);
    crate::check_work(
        count
            .saturating_mul(sample.rows.len())
            .saturating_mul(width)
            .saturating_mul(width),
        "Anderson–Rubin inversion",
    )?;
    let mut accepted = Vec::new();
    let mut tests = Vec::new();
    let components = if let Some(grid) = &spec.grid {
        for null in grid {
            let test = sample.test_null(model, *null)?;
            let probability = test.p_value.ok_or_else(|| {
                Error::Validation(format!(
                    "Anderson–Rubin test unavailable at {null}: {}",
                    test.unavailable
                        .as_deref()
                        .unwrap_or("unresolved covariance")
                ))
            })?;
            accepted.push(probability >= 1. - model.level);
            tests.push(test);
        }
        runs(grid, &accepted)
    } else {
        analytic(spec, &sample)?
    };
    Ok(AndersonRubinSetFit {
        level: model.level,
        covariance: model.covariance,
        components,
        accepted,
        tests,
        rows: sample.rows,
        panel: sample.panel,
    })
}
