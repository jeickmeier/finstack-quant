//! Balanced realization of causal response sequences and Gaussian inference.
//!
//! [`crate::realize()`] separates the immediate response from lagged dynamics. State
//! order comes from the singular values of a block Hankel matrix or an explicit
//! truncation request.

use super::dynamics::flat;
use crate::{
    HouseholdInput, HouseholdJacobian, KalmanSpec, LinearStateFit, LinearStateSpec,
    StateInitialization, check_finite, check_names, check_work, check_workspace, linear_states,
};
use finstack_quant_core::{Error, Result};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Causal responses to a single innovation at date zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum RealizationSource {
    /// General multiple-input multiple-output impulse sequence in levels.
    Responses {
        /// Nonempty unique shock names in column order.
        inputs: Vec<String>,
        /// Nonempty unique measured quantities in row order.
        outputs: Vec<String>,
        /// Each date from impact has one flat row-major outputs-by-inputs matrix.
        responses: Vec<Vec<f64>>,
    },
    /// Partial-equilibrium consumption and end-of-period assets from a household solution.
    Household {
        /// One square pair of date-by-news Jacobians per input, with a common horizon.
        /// Only column zero is causal for an unanticipated innovation at date zero.
        jacobians: Vec<HouseholdJacobian>,
    },
}

/// Measurements on the realization, in deviations from steady state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RealizationData {
    /// Nonempty sequence of complete date blocks in output order, flattened
    /// chronologically. Supply finite placeholders even for masked measurements.
    pub y: Vec<f64>,
    /// One flag per entry of `y`, true to condition on the measurement and false to
    /// skip it. Keep the same date-major layout.
    pub observed: Vec<bool>,
    /// Nonnegative independent innovation variances in squared input units, one per input.
    pub shock_variances: Vec<f64>,
    /// Nonnegative independent measurement variances in squared output units, one per output.
    pub measurement_variances: Vec<f64>,
    /// Use stationary moments if true, a known zero initial state otherwise.
    pub stationary: bool,
    /// Number of future dates for observation forecasts, zero for in-sample analysis.
    pub horizon: usize,
}

/// Ho–Kalman identification from impact and subsequent Markov parameters.
///
/// [`crate::realize()`] sets aside the impact block for direct transmission. Choose
/// the two block counts using the remaining lag sequence. The reconstructed responses
/// include the direct block and any tail beyond the fitted Hankel blocks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RealizationSpec {
    /// Impact-first responses or full household sequence derivatives.
    pub source: RealizationSource,
    /// Positive number of lag blocks stacked vertically in both Hankel matrices.
    pub block_rows: usize,
    /// Positive number of lag blocks stacked horizontally. At least rows + columns + 1 dates required.
    pub block_columns: usize,
    /// Relative singular-value threshold in (0,1), subject to a roundoff floor.
    pub tolerance: f64,
    /// Optional positive target order no larger than the numerical rank.
    /// Truncation must separate distinct singular values. Omit to keep the full rank.
    pub order: Option<usize>,
    /// Optional data, noise variances, initial law and forecast horizon for Gaussian inference.
    pub inference: Option<RealizationData>,
}

/// Balanced system x(t+1) = A x(t) + B e(t), y(t) = C x(t) + D e(t).
///
/// State coordinates are defined up to orthogonal rotations in tied singular
/// subspaces and signs. Impulse responses do not depend on those choices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RealizationFit {
    /// Shock labels in B and D column order.
    pub inputs: Vec<String>,
    /// Observable labels in C and D row order.
    pub outputs: Vec<String>,
    /// Number of singular values above the effective threshold.
    pub rank: usize,
    /// State dimension after any requested truncation, at most the numerical rank.
    pub order: usize,
    /// Singular values of the unshifted block Hankel matrix in descending order.
    pub singular_values: Vec<f64>,
    /// Absolute rank threshold after enforcing the dimension-scaled roundoff floor.
    pub cutoff: f64,
    /// Row-major square transition A on the retained state coordinates.
    pub transition: Vec<f64>,
    /// Row-major impact B mapping current inputs into the retained state.
    pub impact: Vec<f64>,
    /// Row-major observation C mapping the preceding state to current outputs.
    pub observation: Vec<f64>,
    /// Row-major outputs-by-inputs D acting on the current shock.
    pub direct: Vec<f64>,
    /// Reconstructed impact-first response matrices in the same layout as the input.
    pub reconstructed: Vec<Vec<f64>>,
    /// Largest absolute response discrepancy over all dates, including any held-out tail.
    pub max_error: f64,
    /// Optional likelihood and conditional inference from the shared linear-state engine.
    pub inference: Option<LinearStateFit>,
}

fn invalid(msg: &str) -> Error {
    Error::Validation(format!("Ho-Kalman realization: {msg}"))
}

fn input_name(input: HouseholdInput) -> &'static str {
    match input {
        HouseholdInput::Rate => "rate",
        HouseholdInput::Transfer => "transfer",
        HouseholdInput::Wage => "wage",
        HouseholdInput::Finding => "finding",
        HouseholdInput::Separation => "separation",
        HouseholdInput::Productivity => "productivity",
    }
}

struct Responses {
    inputs: Vec<String>,
    outputs: Vec<String>,
    blocks: Vec<Vec<f64>>,
}

fn responses(source: &RealizationSource) -> Result<Responses> {
    match source {
        RealizationSource::Responses {
            inputs,
            outputs,
            responses,
        } => {
            check_names(inputs, false)?;
            check_names(outputs, false)?;
            for block in responses {
                if inputs.len().checked_mul(outputs.len()) != Some(block.len()) {
                    return Err(invalid("expected one output-by-input block per date"));
                }
                check_finite(block)?;
            }
            Ok(Responses {
                inputs: inputs.clone(),
                outputs: outputs.clone(),
                blocks: responses.clone(),
            })
        }
        RealizationSource::Household { jacobians } => {
            let dates = jacobians[0].consumption.len();
            let inputs = jacobians
                .iter()
                .map(|j| input_name(j.input).to_owned())
                .collect::<Vec<_>>();
            check_names(&inputs, false)?;
            for jac in jacobians {
                for matrix in [&jac.consumption, &jac.assets] {
                    if matrix.len() != dates || matrix.iter().any(|row| row.len() != dates) {
                        return Err(invalid(
                            "expected square household Jacobians with a common horizon",
                        ));
                    }
                    for row in matrix {
                        check_finite(row)?;
                    }
                }
            }
            let blocks = (0..dates)
                .map(|t| {
                    jacobians
                        .iter()
                        .map(|j| j.consumption[t][0])
                        .chain(jacobians.iter().map(|j| j.assets[t][0]))
                        .collect()
                })
                .collect();
            Ok(Responses {
                inputs,
                outputs: vec!["consumption".into(), "assets".into()],
                blocks,
            })
        }
    }
}

fn validate(s: &RealizationSpec) -> Result<()> {
    let (m, p, t, extra) = match &s.source {
        RealizationSource::Responses {
            inputs,
            outputs,
            responses,
        } => (
            inputs.len(),
            outputs.len(),
            responses.len(),
            inputs
                .iter()
                .chain(outputs)
                .map(String::len)
                .fold(0usize, usize::saturating_add)
                .div_ceil(8),
        ),
        RealizationSource::Household { jacobians } => {
            let t = jacobians.first().map_or(0, |j| j.consumption.len());
            (
                jacobians.len(),
                2,
                t,
                t.saturating_pow(2)
                    .saturating_mul(jacobians.len())
                    .saturating_mul(2),
            )
        }
    };
    if m == 0
        || p == 0
        || s.block_rows == 0
        || s.block_columns == 0
        || s.block_rows.saturating_add(s.block_columns) >= t
        || !(s.tolerance > 0.0 && s.tolerance < 1.0)
        || s.order == Some(0)
    {
        return Err(invalid(
            "invalid labels, lag span, order or relative rank threshold",
        ));
    }
    let a = s.block_rows.saturating_mul(p);
    let b = s.block_columns.saturating_mul(m);
    let k = a.min(b);
    let r = k.min(s.order.unwrap_or(k));
    let hankel = a.saturating_mul(b);
    let blocks = t.saturating_mul(m).saturating_mul(p);
    let mut space = hankel
        .saturating_mul(16)
        .saturating_add(blocks.saturating_mul(5))
        .saturating_add(extra.saturating_mul(2))
        .saturating_add(t.saturating_add(a).saturating_add(b).saturating_mul(32));
    let mut work = hankel.saturating_mul(k).saturating_mul(8).saturating_add(
        t.saturating_mul(r)
            .saturating_mul(m)
            .saturating_mul(p.saturating_add(r)),
    );
    if let Some(data) = &s.inference {
        if data.shock_variances.len() != m
            || data.measurement_variances.len() != p
            || data.y.is_empty()
            || !data.y.len().is_multiple_of(p)
            || data.observed.len() != data.y.len()
            || data
                .shock_variances
                .iter()
                .chain(&data.measurement_variances)
                .any(|v| !v.is_finite() || *v < 0.)
        {
            return Err(invalid(
                "inconsistent measurement blocks or variance vectors",
            ));
        }
        let width = r.saturating_mul(2).saturating_add(p);
        let dates = (data.y.len() / p).saturating_add(data.horizon);
        space = space.saturating_add(
            width
                .saturating_pow(2)
                .saturating_mul(dates.saturating_mul(20).saturating_add(64)),
        );
        work = work
            .saturating_add(width.saturating_pow(3).saturating_mul(dates))
            .saturating_add(m.saturating_mul(width.saturating_pow(2)));
    }
    check_workspace(space)?;
    check_work(work, "Ho-Kalman factorization and state inference")
}

fn infer(
    data: &RealizationData,
    a: &DMatrix<f64>,
    b: &DMatrix<f64>,
    c: &DMatrix<f64>,
    d: &DMatrix<f64>,
) -> Result<LinearStateFit> {
    let n = a.nrows();
    let scaled = |matrix: &DMatrix<f64>| {
        DMatrix::from_fn(matrix.nrows(), matrix.ncols(), |i, j| {
            matrix[(i, j)] * data.shock_variances[j]
        })
    };
    let weighted_b = scaled(b);
    let mut noise = scaled(d) * d.transpose();
    for (i, &variance) in data.measurement_variances.iter().enumerate() {
        noise[(i, i)] += variance;
    }
    let system = KalmanSpec {
        initial_mean: vec![0.; n],
        initial_covariance: vec![0.; n * n],
        transition: flat(a),
        state_offset: vec![0.; n],
        process_covariance: flat(&(&weighted_b * b.transpose())),
        observation: flat(c),
        observation_offset: vec![0.; c.nrows()],
        measurement_covariance: flat(&noise),
        horizon: data.horizon,
    };
    linear_states(&LinearStateSpec {
        system,
        y: data.y.clone(),
        observed: data.observed.clone(),
        initialization: if data.stationary {
            StateInitialization::Stationary
        } else {
            StateInitialization::Explicit
        },
        cross: Some(flat(&(weighted_b * d.transpose()))),
        observation_path: None,
        regularization: 0.,
    })
}

/// Recover a balanced linear state system from an impact-first response sequence.
///
/// The first block is the direct response D. The two block Hankel matrices
/// start at lags one and two. Singular-vector factors split singular values
/// evenly between reachability and observability.
/// Optional inference keeps the covariance between the output shock today
/// and the innovation in tomorrow's state.
///
/// # Arguments
///
/// * `spec` - [`crate::RealizationSpec`]. Provide equally spaced response blocks
///   starting at impact. Flatten each block row by row with outputs on rows and inputs
///   on columns. Alternatively, supply square household Jacobians of a common horizon to
///   use their date-zero news columns. The positive Hankel block counts must sum to less
///   than the available date count. A relative tolerance in (0, 1) sets numerical rank.
///   Omit the order to keep that rank. Add [`crate::RealizationData`] to condition on
///   measurements.
///
/// # Returns
///
/// A [`crate::RealizationFit`] with retained state order, row-major system matrices
/// and reconstructed responses starting at impact. Optional inference uses the
/// retained system. Check the reconstruction error when truncating.
///
/// # Errors
///
/// Rejects incomplete blocks, rank-zero or over-specified dynamics,
/// nonfinite results, excessive resource requirements, failed singular
/// value decompositions and unsupported observation or initial laws.
///
/// # References
///
/// - Ho and Kalman (1966), [Effective construction of linear state-variable models
///   from input/output functions](https://doi.org/10.1524/auto.1966.14.112.545). The
///   reconstruction uses shifted response blocks, with singular values determining
///   the numerical state dimension.
///
/// # Examples
///
/// Separate an immediate effect from a geometric lag response. The delayed part has a
/// single state.
///
/// ```
/// use finstack_quant_econ::{RealizationSource, RealizationSpec, realize};
///
/// let fit = realize(&RealizationSpec {
///     source: RealizationSource::Responses {
///         inputs: vec!["shock".into()], outputs: vec!["output".into()],
///         responses: vec![vec![1.0], vec![1.0], vec![0.5], vec![0.25], vec![0.125]],
///     },
///     block_rows: 2, block_columns: 2, tolerance: 1e-10, order: None, inference: None,
/// })?;
/// assert_eq!(fit.order, 1);
/// assert_eq!(fit.reconstructed.len(), 5);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn realize(spec: &RealizationSpec) -> Result<RealizationFit> {
    validate(spec)?;
    let Responses {
        inputs,
        outputs,
        blocks,
    } = responses(&spec.source)?;
    let (p, m) = (outputs.len(), inputs.len());
    let (rows, columns) = (p * spec.block_rows, m * spec.block_columns);
    let hankel = |offset: usize| {
        DMatrix::from_fn(rows, columns, |i, j| {
            blocks[offset + i / p + j / m][(i % p) * m + j % m]
        })
    };
    let failed =
        || Error::Computation("Ho-Kalman decomposition or response reconstruction failed".into());
    let first = hankel(1);
    if first.amax() == 0.0 {
        return Err(invalid("the supplied lag blocks identify no dynamic state"));
    }
    let svd = first
        .try_svd(true, true, f64::EPSILON, 10_000)
        .ok_or_else(failed)?;
    let singular_values = svd.singular_values.as_slice().to_vec();
    if !singular_values.iter().all(|v| v.is_finite()) {
        return Err(failed());
    }
    let resolution = f64::EPSILON * rows.max(columns) as f64;
    let cutoff = singular_values[0] * spec.tolerance.max(resolution);
    let rank = svd.rank(cutoff);
    let order = spec.order.unwrap_or(rank);
    if order == 0 || order > rank {
        return Err(invalid(
            "requested state order exceeds identifiable dynamic rank",
        ));
    }
    if order < rank
        && singular_values[order - 1] - singular_values[order] <= singular_values[0] * resolution
    {
        return Err(invalid("requested order splits a tied singular subspace"));
    }
    let u = svd.u.ok_or_else(failed)?;
    let vt = svd.v_t.ok_or_else(failed)?;
    let roots = singular_values[..order]
        .iter()
        .map(|v| v.sqrt())
        .collect::<Vec<_>>();
    let b = DMatrix::from_fn(order, m, |i, j| roots[i] * vt[(i, j)]);
    let c = DMatrix::from_fn(p, order, |i, j| u[(i, j)] * roots[j]);
    let d = DMatrix::from_row_slice(p, m, &blocks[0]);
    let left = DMatrix::from_fn(order, rows, |i, j| u[(j, i)] / roots[i]);
    let right = DMatrix::from_fn(columns, order, |i, j| vt[(j, i)] / roots[j]);
    let a = left * hankel(2) * right;
    if !a
        .iter()
        .chain(b.iter())
        .chain(c.iter())
        .all(|v| v.is_finite())
    {
        return Err(failed());
    }
    let mut reconstructed = vec![blocks[0].clone()];
    let mut loading = b.clone();
    let mut max_error = 0.0_f64;
    for (lag, target) in blocks.iter().enumerate().skip(1) {
        let response = flat(&(&c * &loading));
        for (value, expected) in response.iter().zip(target) {
            let error = (value - expected).abs();
            if !error.is_finite() {
                return Err(failed());
            }
            max_error = max_error.max(error);
        }
        reconstructed.push(response);
        if lag + 1 < blocks.len() {
            loading = &a * loading;
        }
    }
    let inference = spec
        .inference
        .as_ref()
        .map(|data| infer(data, &a, &b, &c, &d))
        .transpose()?;
    Ok(RealizationFit {
        inputs,
        outputs,
        rank,
        order,
        singular_values,
        cutoff,
        transition: flat(&a),
        impact: flat(&b),
        observation: flat(&c),
        direct: flat(&d),
        reconstructed,
        max_error,
        inference,
    })
}
