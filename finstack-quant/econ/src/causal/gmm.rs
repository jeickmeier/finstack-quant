//! Linear GMM with independent observations and uncentered moment products.
//!
//! Uses the [linear IV moment and sandwich formulas](https://bashtage.github.io/linearmodels/iv/mathematical-formula.html).
//! Weighted least squares in moment space needs only thin singular value
//! decompositions. No instrument projection matrix or normal inverse is formed.

use crate::{
    check_finite, check_names, check_workspace, checks::map_core_numeric, with_intercept_name,
};
use finstack_quant_core::{
    Error, ErrorKind, Result,
    math::{
        linalg::{BoundedSvd, RankCutoff, SvdOptions, rows_of, whitened_derivative_solve},
        special_functions::chi_squared_survival,
        summation::neumaier_sum,
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Weight on the vector of sample mean moments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum GmmWeighting {
    /// Identity in original instrument units. Rescaling an instrument can change the fit.
    Identity,
    /// Inverse mean instrument cross-product, yielding two-stage least squares.
    TwoStage,
    /// Inverse mean outer product of the moment contributions at the two-stage fit.
    TwoStep,
}

/// Predictor and instrument layout for linear generalized method of moments.
///
/// For [`crate::gmm()`] the instrument labels cover the full design,
/// including exogenous controls that instrument themselves. This differs
/// from [`crate::IvSpec`], which names only excluded instruments in that
/// field. In either case omit any implicit constant from the input labels.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GmmSpec {
    /// Unique regressor labels in column order, including any exogenous controls.
    pub names: Vec<String>,
    /// Unique instrument labels in column order. Include exogenous controls used as instruments.
    pub instruments: Vec<String>,
    /// Add a leading constant to both designs. Omit it from the supplied columns.
    pub intercept: bool,
    /// Choice of moment weight. All three fits use a heteroskedasticity-robust sandwich.
    pub weighting: GmmWeighting,
}

/// Linear moment estimates, heteroskedasticity-robust uncertainty and overidentification test.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GmmFit {
    /// Structural coefficient order and covariance axes, with any intercept first.
    pub names: Vec<String>,
    /// Moment order, including the leading constant when requested.
    pub instruments: Vec<String>,
    /// Structural coefficients in `names` order, expressed per original regressor unit.
    pub coefficients: Vec<f64>,
    /// Observed minus structural fitted outcomes in input row order.
    pub residuals: Vec<f64>,
    /// HC0 sandwich covariance using final residuals, indexed by `names` on both axes.
    pub covariance: Vec<Vec<f64>>,
    /// Nonnegative coefficient standard errors in the same order as `names`.
    pub std_errors: Vec<f64>,
    /// Common sample size used by every moment.
    pub n_obs: usize,
    /// Numerical rank of the weighted moment Jacobian, including any intercept.
    pub rank: usize,
    /// Weight used for the reported estimates and objective.
    pub weighting: GmmWeighting,
    /// Minimized weighted quadratic form in the mean moments, before multiplication by N.
    pub objective: f64,
    /// N times the objective, absent unless the two-step robust fit is overidentified.
    pub hansen_j: Option<f64>,
    /// Instrument count less parameter count, including any added constants on both sides.
    pub df: usize,
    /// Asymptotic chi-square upper-tail probability with `df` degrees of freedom, absent without Hansen's test.
    pub p_value: Option<f64>,
    /// Reason Hansen's test is unavailable, absent when the test is reported.
    pub unavailable: Option<String>,
}

/// Fit a linear model with moments `mean(z_i (y_i − x_i′β))`.
///
/// Two-step weighting uses the uncentered second moment of the instrument
/// times the first-stage structural error, with divisor N. The final
/// sandwich allows heteroskedasticity and assumes independent observations.
/// Only two-step weighting supports the robust Hansen overidentification test.
///
/// # Arguments
///
/// * `x` - Flattened finite structural design in observation-major order, one row per
///   outcome and one column per `spec.names` entry. Include all exogenous controls.
///   Supply an empty slice for an intercept-only equation.
/// * `y` - Finite structural outcomes in common units from independent observations.
///   Supply more rows than instruments, counting an added constant as an instrument.
/// * `instruments` - Complete finite instrument design flattened by observation, with
///   columns in `spec.instruments` order. Include every exogenous control used as an
///   instrument. Provide at least as many instrument columns as regressor columns.
///   Omit the automatic constant from both designs.
/// * `spec` - Use [`crate::GmmSpec`] to name the columns and choose whether to
///   prepend a constant to both matrices. Each label list must be unique, but a
///   control can have the same name in both. Choose identity weighting in instrument
///   units, two-stage least squares or two-step robust weighting for Hansen
///   inference.
///
/// # Returns
///
/// Structural estimates and robust covariance in regressor order, plus
/// the minimized objective in mean-moment units. Only overidentified
/// two-step fits report Hansen's J and its probability. Unlike [`crate::iv()`],
/// this function expects the full set of nonconstant instrument columns.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{gmm, GmmSpec, GmmWeighting};
///
/// let design = GmmSpec {
///     names: vec!["dose".into()], instruments: vec!["offer".into(), "distance".into()],
///     intercept: true, weighting: GmmWeighting::TwoStep,
/// };
/// let fit = gmm(
///     &[2., 3., 5., 7., -2., 1., 4., 3.], &[5., 9., 17., 19., -6., 6., 11., 7.],
///     &[1., 4., 1., 0., 3., -2., 5., 3., -3., 2., 0., 2., 4., 3., 2., 2.],
///     &design,
/// )?;
/// assert_eq!(fit.df, 1);
/// assert!(fit.hansen_j.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects malformed inputs, underidentification, singular weighting or
/// rank loss. A computation error reports nonconvergence or unrepresentable
/// arithmetic. Exactly identified models have no overidentification test.
///
/// # References
///
/// Hansen (1982), [Large Sample Properties of Generalized Method of
/// Moments Estimators](https://larspeterhansen.org/wp-content/uploads/2016/11/Hansen-econometrica-GMM.pdf)
/// covers weighting and overidentification. The covariance here specializes
/// the moment framework to independent observations.
pub fn gmm(x: &[f64], y: &[f64], instruments: &[f64], spec: &GmmSpec) -> Result<GmmFit> {
    let n = y.len();
    let intercept = usize::from(spec.intercept);
    let k = spec.names.len() + intercept;
    let q = spec.instruments.len() + intercept;
    if k == 0
        || q < k
        || n <= q
        || n.checked_mul(spec.names.len()) != Some(x.len())
        || n.checked_mul(spec.instruments.len()) != Some(instruments.len())
    {
        return Err(Error::Validation(format!(
            "Linear GMM requires aligned observations and 0 < parameters ({k}) <= instruments ({q}) < rows ({n})"
        )));
    }
    check_workspace(n.saturating_mul(q.saturating_mul(16).saturating_add(24)))?;
    check_names(&spec.names, spec.intercept)?;
    check_names(&spec.instruments, spec.intercept)?;
    check_finite(x.iter().chain(y).chain(instruments))?;

    let matrix = |values: &[f64], width: usize| {
        DMatrix::from_fn(n, width, |i, j| {
            if j < intercept {
                1.0
            } else {
                values[i * (width - intercept) + j - intercept]
            }
        })
    };
    let mut inputs = matrix(x, k);
    let scales = normalize(&mut inputs, "regressor")?;
    // With a constant, a change in level affects only the reported intercept.
    // Center once so the same small residuals enter both stages after a shift.
    let origin = if spec.intercept {
        let lo = y.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = y.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        lo.midpoint(hi)
    } else {
        0.0
    };
    let y = DVector::from_iterator(n, y.iter().map(|v| v - origin));
    let mut z = matrix(instruments, q);
    let identity = (spec.weighting == GmmWeighting::Identity).then(|| z.transpose() / n as f64);
    normalize(&mut z, "instrument")?;
    let initial = moment_map(&z, None, identity)?;
    let mut fit = solve(&inputs, &y, initial)?;
    if spec.weighting == GmmWeighting::TwoStep {
        // Input columns are already scaled to unit maxima. Account for
        // cancellation among large fitted terms as well as the response.
        let beta_l1 = neumaier_sum(fit.beta.iter().map(|b| b.abs()))
            .map_err(|err| map_core_numeric("GMM coefficient norm overflowed", err))?;
        let scale = y.amax().max(beta_l1);
        if fit.errors.amax() <= 8.0 * f64::EPSILON * n as f64 * scale {
            return Err(Error::Validation(
                "Two-step GMM needs residual variation in the initial 2SLS fit".into(),
            ));
        }
        let updated = moment_map(&z, Some((&fit.errors, scale)), None)?;
        fit = solve(&inputs, &y, updated)?;
    }
    let mut influence = fit.derivative;
    for (j, &scale) in scales.iter().enumerate() {
        let scaled = fit.beta[j];
        fit.beta[j] /= scale;
        if scaled != 0.0 && fit.beta[j] == 0.0 {
            return Err(Error::Computation(format!(
                "GMM coefficient {j} underflowed in original regressor units"
            )));
        }
        influence.row_mut(j).unscale_mut(scale);
    }
    if spec.intercept {
        fit.beta[0] += origin;
    }
    for (mut column, &error) in influence.column_iter_mut().zip(fit.errors.iter()) {
        column.scale_mut(error);
    }
    let covariance = &influence * influence.transpose();
    for &value in covariance.iter().chain(fit.beta.iter()) {
        crate::ensure_finite_computation(value, FINITE_ERROR)?;
    }
    let mut std_errors = Vec::with_capacity(k);
    for j in 0..k {
        let variance = covariance[(j, j)];
        if variance == 0.0 && influence.row(j).iter().any(|x| *x != 0.0) {
            return Err(Error::Computation("GMM covariance underflowed".into()));
        }
        std_errors.push(variance.sqrt());
    }
    let mut cov_rows = rows_of(&covariance);
    for i in 0..k {
        let (previous, rest) = cov_rows.split_at_mut(i);
        let row = &mut rest[0];
        for (earlier, cell) in previous.iter_mut().zip(row.iter_mut()) {
            let sym = 0.5 * (*cell + earlier[i]);
            *cell = sym;
            earlier[i] = sym;
        }
    }
    let df = q - k;
    let (hansen_j, p_value, unavailable) = if df == 0 {
        (None, None, Some("Exactly identified model".into()))
    } else if spec.weighting != GmmWeighting::TwoStep {
        (
            None,
            None,
            Some("Hansen J requires two-step heteroskedastic weighting".into()),
        )
    } else {
        let j = n as f64 * fit.objective;
        crate::ensure_finite_computation(j, FINITE_ERROR)?;
        (Some(j), Some(chi_squared_survival(j, df)?), None)
    };
    Ok(GmmFit {
        names: with_intercept_name(&spec.names, spec.intercept),
        instruments: with_intercept_name(&spec.instruments, spec.intercept),
        coefficients: fit.beta.as_slice().to_vec(),
        residuals: fit.errors.as_slice().to_vec(),
        covariance: cov_rows,
        std_errors,
        n_obs: n,
        rank: k,
        weighting: spec.weighting,
        objective: fit.objective,
        hansen_j,
        df,
        p_value,
        unavailable,
    })
}

const FINITE_ERROR: &str = "Linear GMM arithmetic exceeded finite precision";

fn normalize(matrix: &mut DMatrix<f64>, label: &str) -> Result<Vec<f64>> {
    let mut scales = Vec::with_capacity(matrix.ncols());
    for (j, mut column) in matrix.column_iter_mut().enumerate() {
        let scale = column.amax();
        if scale == 0.0 {
            return Err(Error::Validation(format!("GMM {label} column {j} is zero")));
        }
        column.unscale_mut(scale);
        scales.push(scale);
    }
    Ok(scales)
}

// Z has been scaled once, in the original instrument basis. If
// diag(e / scale) Z = U Σ V′, return Σ⁻¹ V′ Z′ / (scale sqrt(N)).
// Its product with the residual vector has squared norm g′ W g, where g
// is the mean moment and W the inverse sample second moment of e_i z_i.
// Use e_i = 1 for the initial 2SLS step. The identity choice still checks
// the rank of Z but preserves the original instrument units.
fn moment_map(
    z: &DMatrix<f64>,
    residuals: Option<(&DVector<f64>, f64)>,
    identity: Option<DMatrix<f64>>,
) -> Result<DMatrix<f64>> {
    let n = z.nrows();
    let mut weighted = z.clone();
    let mut scale = 1.0;
    if let Some((errors, bound)) = residuals {
        scale = bound;
        for (mut row, &error) in weighted.row_iter_mut().zip(errors.iter()) {
            row.scale_mut(error / scale);
        }
        for &value in weighted.iter() {
            crate::ensure_finite_computation(value, FINITE_ERROR)?;
        }
    }
    // Never rescale individual weighted columns here. In particular, an
    // indicator supported entirely on exactly fitted observations can have
    // only roundoff left. Normalizing it would manufacture a moment.
    let svd = BoundedSvd::compute(
        weighted,
        SvdOptions {
            compute_u: false,
            compute_v_t: identity.is_none(),
            eps: f64::EPSILON,
            max_iters: 1000,
            common_scale: false,
        },
    )?;
    if svd
        .check_full_column_rank(RankCutoff::RowsEps {
            factor: 8.0,
            floor: 1.0,
        })
        .is_err()
    {
        return Err(Error::Validation(
            "GMM instrument weighting matrix is rank deficient".into(),
        ));
    }
    if let Some(map) = identity {
        return Ok(map);
    }
    let mut transform = svd
        .v_t()
        .cloned()
        .ok_or_else(|| Error::Internal("GMM weighting SVD omitted its factors".into()))?;
    let root_n = (n as f64).sqrt();
    for (i, &sigma) in svd.singular_values().iter().enumerate() {
        let mut row = transform.row_mut(i);
        row.unscale_mut(sigma);
        row.unscale_mut(root_n);
    }
    let map = (transform * z.transpose()) / scale;
    for &value in map.iter() {
        crate::ensure_finite_computation(value, FINITE_ERROR)?;
    }
    Ok(map)
}

struct LinearMoments {
    beta: DVector<f64>,
    errors: DVector<f64>,
    derivative: DMatrix<f64>,
    objective: f64,
}

fn solve(x: &DMatrix<f64>, y: &DVector<f64>, map: DMatrix<f64>) -> Result<LinearMoments> {
    let jacobian = &map * x;
    for &value in jacobian.iter() {
        crate::ensure_finite_computation(value, FINITE_ERROR)?;
    }
    // Include the scale of Z even when all cross-products vanish together.
    let derivative = whitened_derivative_solve(jacobian, &map, 8.0, x.nrows(), map.amax())
        .map_err(|err| {
            if err.kind() == ErrorKind::Validation {
                Error::Validation(
                    "GMM instruments do not identify all structural coefficients".into(),
                )
            } else {
                err
            }
        })?;
    let beta = &derivative * y;
    let errors = y - x * &beta;
    let objective = (map * &errors).norm_squared();
    for &value in beta.iter().chain(errors.iter()).chain([&objective]) {
        crate::ensure_finite_computation(value, FINITE_ERROR)?;
    }
    Ok(LinearMoments {
        beta,
        errors,
        derivative,
        objective,
    })
}
