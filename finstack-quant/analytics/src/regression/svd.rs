use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::validation::validate_f64_slice_finite_input;
use finstack_quant_core::{Error, InputError};
use nalgebra::DMatrix;
use num_rational::BigRational;
use num_traits::Zero;

pub(super) const ACCEPTANCE_TOLERANCE: f64 = 1e-12;

fn calculation(message: &str) -> Error {
    Error::Internal(format!("least-squares calculation failed: {message}"))
}

/// A finite significand and unrestricted binary exponent for intermediate
/// products. This keeps cancellation and unit conversion out of the IEEE
/// overflow/underflow range until the requested result is materialized.
#[derive(Clone, Copy, Debug)]
pub(super) struct Scaled {
    significand: f64,
    exponent: i32,
}

impl Scaled {
    pub(super) fn new(value: f64) -> Self {
        if value.abs() <= 0.0 {
            return Self {
                significand: value,
                exponent: 0,
            };
        }
        let mut value = value;
        let mut adjustment = 0;
        if value.abs() < f64::MIN_POSITIVE {
            value *= 4_503_599_627_370_496.0;
            adjustment = -52;
        }
        let bits = value.to_bits();
        let exponent = ((bits >> 52) & 0x7ff) as i32 - 1022;
        let significand = f64::from_bits((bits & !(0x7ff_u64 << 52)) | (1022_u64 << 52));
        Self {
            significand,
            exponent: exponent + adjustment,
        }
    }

    fn normalize(significand: f64, exponent: i32) -> Self {
        let mut result = Self::new(significand);
        if result.significand.abs() > 0.0 {
            result.exponent += exponent;
        }
        result
    }

    fn mul(self, rhs: Self) -> Self {
        Self::normalize(
            self.significand * rhs.significand,
            self.exponent + rhs.exponent,
        )
    }

    fn div(self, rhs: Self) -> Self {
        Self::normalize(
            self.significand / rhs.significand,
            self.exponent - rhs.exponent,
        )
    }

    fn neg(self) -> Self {
        Self {
            significand: -self.significand,
            ..self
        }
    }

    fn abs(self) -> Self {
        Self {
            significand: self.significand.abs(),
            ..self
        }
    }

    fn at_exponent(self, exponent: i32) -> f64 {
        if self.significand.abs() <= 0.0 {
            return self.significand;
        }
        self.significand * 2.0_f64.powi(self.exponent - exponent)
    }

    pub(super) fn value(self) -> finstack_quant_core::Result<f64> {
        let value = if self.exponent > 1023 {
            (self.significand * 2.0_f64.powi(1023)) * 2.0_f64.powi(self.exponent - 1023)
        } else if self.exponent < -1022 {
            (self.significand * 2.0_f64.powi(self.exponent + 1022)) * f64::MIN_POSITIVE
        } else {
            self.significand * 2.0_f64.powi(self.exponent)
        };
        if !value.is_finite() {
            return Err(calculation(
                "requested finite coefficient is not representable",
            ));
        }
        Ok(value)
    }
}

pub(super) fn scaled_sum(
    values: impl IntoIterator<Item = Scaled>,
) -> finstack_quant_core::Result<Scaled> {
    let values: Vec<Scaled> = values
        .into_iter()
        .filter(|v| v.significand.abs() > 0.0)
        .collect();
    let exponent = values.iter().map(|v| v.exponent).max().unwrap_or(0);
    let mut lower = Vec::new();
    let sum = neumaier_sum(values.iter().filter_map(|v| {
        let normalized = v.at_exponent(exponent);
        if normalized.abs() <= 0.0 {
            lower.push(*v);
            None
        } else {
            Some(normalized)
        }
    }))?;
    let result = Scaled::normalize(sum, exponent);
    // Preserve terms below the current floating-point range when larger
    // terms cancel. Rebase those terms after cancellation, rather than
    // silently discarding the newly representable requested result.
    if !lower.is_empty() && (result.significand.abs() <= 0.0 || result.exponent < exponent) {
        lower.push(result);
        return scaled_sum(lower);
    }
    Ok(result)
}

fn scaled_dot(lhs: &[f64], rhs: &[Scaled]) -> finstack_quant_core::Result<Scaled> {
    scaled_sum(lhs.iter().zip(rhs).map(|(&a, &b)| Scaled::new(a).mul(b)))
}

fn norm(values: &[f64]) -> finstack_quant_core::Result<f64> {
    let scale = values.iter().map(|v| v.abs()).fold(0.0, f64::max);
    if scale <= 0.0 {
        return Ok(0.0);
    }
    Ok(scale * neumaier_sum(values.iter().map(|v| (v / scale).powi(2)))?.sqrt())
}

fn common_values(groups: &[&[Scaled]]) -> Vec<Vec<f64>> {
    let exponent = groups
        .iter()
        .flat_map(|g| g.iter())
        .filter(|v| v.significand.abs() > 0.0)
        .map(|v| v.exponent)
        .max()
        .unwrap_or(0);
    groups
        .iter()
        .map(|g| g.iter().map(|v| v.at_exponent(exponent)).collect())
        .collect()
}

struct ConstraintStep<'a> {
    weights: &'a [f64],
    unit: &'a [f64],
    h_norm: Scaled,
}

/// One column-normalized bounded decomposition, reusable for every target.
struct NormalizedSvd {
    original_design: DMatrix<f64>,
    design: DMatrix<f64>,
    scales: Vec<(f64, f64)>,
    u: DMatrix<f64>,
    vt: DMatrix<f64>,
    singular_values: Vec<f64>,
}

impl NormalizedSvd {
    fn new(mut design: DMatrix<f64>) -> finstack_quant_core::Result<Self> {
        let (n, p) = design.shape();
        if p == 0 || n < p {
            return Err(InputError::DimensionMismatch.into());
        }
        validate_f64_slice_finite_input(design.as_slice())?;
        let original_design = design.clone();
        let mut scales = Vec::with_capacity(p);
        for mut column in design.column_iter_mut() {
            let maximum = column.iter().map(|v| v.abs()).fold(0.0, f64::max);
            if maximum <= 0.0 {
                return Err(Error::Validation(
                    "design matrix has an all-zero column".into(),
                ));
            }
            let binary_scale = f64::from_bits(maximum.to_bits() & (0x7ff_u64 << 52));
            let scale = if binary_scale > 0.0 {
                binary_scale
            } else {
                maximum
            };
            let column_norm = neumaier_sum(column.iter().map(|v| (v / scale).powi(2)))?.sqrt();
            // Retain both factors for subnormal norms too: rounding the
            // combined norm first can substantially change the unit column.
            scales.push((scale, column_norm));
            for value in column.iter_mut() {
                *value = *value / scale / column_norm;
            }
        }
        let svd = design
            .clone()
            .try_svd(true, true, 5.0 * f64::EPSILON, 1000)
            .ok_or_else(|| calculation("bounded SVD did not converge"))?;
        validate_f64_slice_finite_input(svd.singular_values.as_slice())
            .map_err(|_| calculation("nonfinite singular values"))?;
        if svd.singular_values.iter().any(|&value| value < 0.0) {
            return Err(calculation("negative singular value"));
        }
        let maximum = svd.singular_values.iter().copied().fold(0.0, f64::max);
        let tolerance = f64::EPSILON * n.max(p) as f64 * maximum;
        let rank = svd
            .singular_values
            .iter()
            .filter(|&&value| value > tolerance)
            .count();
        if rank != p {
            return Err(Error::Validation(format!(
                "design matrix is rank deficient (rank {rank} < {p})"
            )));
        }
        let u = svd
            .u
            .ok_or_else(|| calculation("missing left singular vectors"))?;
        let vt = svd
            .v_t
            .ok_or_else(|| calculation("missing right singular vectors"))?;
        validate_f64_slice_finite_input(u.as_slice())
            .map_err(|_| calculation("nonfinite left singular vectors"))?;
        validate_f64_slice_finite_input(vt.as_slice())
            .map_err(|_| calculation("nonfinite right singular vectors"))?;
        Ok(Self {
            original_design,
            design,
            scales,
            u,
            vt,
            singular_values: svd.singular_values.iter().copied().collect(),
        })
    }

    fn projection_coordinates(
        &self,
        target: &[Scaled],
    ) -> finstack_quant_core::Result<Vec<Scaled>> {
        self.u
            .column_iter()
            .map(|column| scaled_dot(column.as_slice(), target))
            .collect()
    }

    fn resolved_projection_coordinates(
        &self,
        target: &[Scaled],
    ) -> finstack_quant_core::Result<Vec<Scaled>> {
        // Reconstruct U' target from Z and the same SVD. This retains a
        // small held-row projection that may have only absolute (rather
        // than relative) accuracy in the stored left singular vectors.
        let cross: Vec<Scaled> = self
            .original_design
            .column_iter()
            .enumerate()
            .map(|(j, column)| {
                Ok(scaled_dot(column.as_slice(), target)?
                    .div(Scaled::new(self.scales[j].0))
                    .div(Scaled::new(self.scales[j].1)))
            })
            .collect::<finstack_quant_core::Result<_>>()?;
        (0..self.vt.nrows())
            .map(|i| {
                Ok(scaled_sum(
                    (0..self.vt.ncols()).map(|j| Scaled::new(self.vt[(i, j)]).mul(cross[j])),
                )?
                .div(Scaled::new(self.singular_values[i])))
            })
            .collect()
    }

    fn projected_values(&self, coordinates: &[Scaled]) -> finstack_quant_core::Result<Vec<Scaled>> {
        let normalized: Vec<Scaled> = (0..self.vt.ncols())
            .map(|i| {
                scaled_sum((0..self.vt.nrows()).map(|j| {
                    Scaled::new(self.vt[(j, i)])
                        .mul(coordinates[j])
                        .div(Scaled::new(self.singular_values[j]))
                }))
            })
            .collect::<finstack_quant_core::Result<_>>()?;
        (0..self.design.nrows())
            .map(|i| {
                scaled_sum(
                    (0..self.design.ncols())
                        .map(|j| Scaled::new(self.design[(i, j)]).mul(normalized[j])),
                )
            })
            .collect()
    }

    fn refined_coordinates(&self, target: &[Scaled]) -> finstack_quant_core::Result<Vec<Scaled>> {
        let mut coordinates = self.projection_coordinates(target)?;
        // Rebuild residuals from the design, then refine through the same
        // bounded SVD. This recovers small components obscured by absolute
        // roundoff in stored singular vectors without changing the model.
        for _ in 0..2 {
            let fitted = self.projected_values(&coordinates)?;
            let residual: Vec<Scaled> = target
                .iter()
                .zip(fitted)
                .map(|(&r, y)| scaled_sum([r, y.neg()]))
                .collect::<finstack_quant_core::Result<_>>()?;
            let correction = self.projection_coordinates(&residual)?;
            coordinates = coordinates
                .into_iter()
                .zip(correction)
                .map(|(a, b)| scaled_sum([a, b]))
                .collect::<finstack_quant_core::Result<_>>()?;
        }
        Ok(coordinates)
    }

    fn coefficients(
        &self,
        coordinates: &[Scaled],
    ) -> finstack_quant_core::Result<(Vec<f64>, bool)> {
        let mut underflowed = false;
        let values = (0..self.vt.ncols())
            .map(|i| {
                let value = scaled_sum((0..self.vt.nrows()).map(|j| {
                    Scaled::new(self.vt[(j, i)])
                        .mul(coordinates[j])
                        .div(Scaled::new(self.singular_values[j]))
                }))?;
                let requested = value
                    .div(Scaled::new(self.scales[i].0))
                    .div(Scaled::new(self.scales[i].1));
                let coefficient = requested.value()?;
                underflowed |= coefficient.abs() <= 0.0 && requested.significand.abs() > 0.0;
                Ok(coefficient)
            })
            .collect::<finstack_quant_core::Result<_>>()?;
        Ok((values, underflowed))
    }

    fn refine_rounded_coefficients(
        &self,
        target: &[Scaled],
        mut coefficients: Vec<f64>,
        constraint: Option<&ConstraintStep<'_>>,
    ) -> finstack_quant_core::Result<Vec<f64>> {
        for _ in 0..2 {
            let fitted = self.fitted(&coefficients)?;
            let residual: Vec<Scaled> = target
                .iter()
                .zip(fitted)
                .map(|(&r, y)| scaled_sum([r, y.neg()]))
                .collect::<finstack_quant_core::Result<_>>()?;
            if residual.iter().all(|v| v.significand.abs() <= 0.0) {
                break;
            }
            let mut coordinates = self.refined_coordinates(&residual)?;
            if let Some(step) = constraint {
                let step_y0 = self.projected_values(&coordinates)?;
                let (_, step_delta) = equality(step.weights, &residual, &step_y0)?;
                let step_mag = step_delta.div(step.h_norm);
                coordinates = coordinates
                    .iter()
                    .zip(step.unit)
                    .map(|(&a, &u)| scaled_sum([a, Scaled::new(u).mul(step_mag)]))
                    .collect::<finstack_quant_core::Result<_>>()?;
            }
            let (correction, _) = self.coefficients(&coordinates)?;
            if correction.iter().all(|&c| c.abs() <= 0.0) {
                break;
            }
            for (value, change) in coefficients.iter_mut().zip(correction) {
                *value = scaled_sum([Scaled::new(*value), Scaled::new(change)])?.value()?;
            }
        }
        Ok(coefficients)
    }

    fn check_underflow(
        &self,
        underflowed: bool,
        returns: &[f64],
        coefficients: &[f64],
        fitted: &[Scaled],
        active_weights: Option<&[f64]>,
    ) -> finstack_quant_core::Result<()> {
        // A coefficient that is mathematically zero can acquire a tiny SVD
        // rounding residue even on noisy overdetermined or active equality
        // fits. Full column rank plus per-column KKT stationarity in the
        // original design certifies that no nonzero loading collapsed.
        if !underflowed {
            return Ok(());
        }
        let residual: Vec<Scaled> = returns
            .iter()
            .zip(fitted)
            .map(|(&r, &y)| scaled_sum([Scaled::new(r), y.neg()]))
            .collect::<finstack_quant_core::Result<_>>()?;
        if residual.iter().all(|v| v.significand.abs() <= 0.0) {
            return Ok(());
        }
        let p = self.original_design.ncols();
        let mut grad = Vec::with_capacity(p);
        let mut fit_scale = Vec::with_capacity(p);
        for j in 0..p {
            let column = self.original_design.column(j);
            let s = Scaled::new(self.scales[j].0);
            let v = Scaled::new(self.scales[j].1);
            grad.push(scaled_dot(column.as_slice(), &residual)?.div(s).div(v));
            let gross = scaled_sum(
                column
                    .iter()
                    .zip(fitted)
                    .map(|(&x, &y)| Scaled::new(x.abs()).mul(y.abs())),
            )?;
            fit_scale.push(gross.div(s).div(v));
        }
        let stationarity: Vec<(Scaled, Scaled)> = if let Some(weights) = active_weights {
            let holdings: Vec<Scaled> = weights.iter().copied().map(Scaled::new).collect();
            let b: Vec<Scaled> = (0..p)
                .map(|j| {
                    let column = self.original_design.column(j);
                    Ok(scaled_dot(column.as_slice(), &holdings)?
                        .div(Scaled::new(self.scales[j].0))
                        .div(Scaled::new(self.scales[j].1)))
                })
                .collect::<finstack_quant_core::Result<_>>()?;
            let b_norm_sq = scaled_sum(b.iter().map(|&v| v.mul(v)))?;
            if b_norm_sq.significand.abs() <= 0.0 {
                return Err(calculation("nonzero holdings projection is unresolved"));
            }
            let b_dot_grad = scaled_sum(b.iter().zip(&grad).map(|(&bj, &gj)| bj.mul(gj)))?;
            let lambda = b_dot_grad.div(b_norm_sq);
            grad.into_iter()
                .zip(fit_scale)
                .zip(b)
                .map(|((gj, sj), bj)| {
                    let lagrange = lambda.mul(bj);
                    Ok((
                        scaled_sum([gj, lagrange.neg()])?,
                        scaled_sum([sj, lagrange.abs()])?,
                    ))
                })
                .collect::<finstack_quant_core::Result<_>>()?
        } else {
            grad.into_iter().zip(fit_scale).collect()
        };
        for (j, (k_j, scale_j)) in stationarity.into_iter().enumerate() {
            if scale_j.significand.abs() <= 0.0 {
                if k_j.significand.abs() > 0.0
                    && !self.exact_column_stationary(j, returns, coefficients, active_weights)?
                {
                    return Err(calculation("requested finite coefficient underflowed"));
                }
            } else {
                let pair = common_values(&[&[k_j.abs()], &[scale_j]]);
                if pair[0][0] > ACCEPTANCE_TOLERANCE * pair[1][0] {
                    return Err(calculation("requested finite coefficient underflowed"));
                }
            }
        }
        Ok(())
    }

    fn exact_column_stationary(
        &self,
        column_idx: usize,
        returns: &[f64],
        coefficients: &[f64],
        active_weights: Option<&[f64]>,
    ) -> finstack_quant_core::Result<bool> {
        let nrows = self.original_design.nrows();
        let ncols = self.original_design.ncols();
        let coeff_q: Vec<BigRational> = coefficients
            .iter()
            .map(|&c| finstack_quant_core::math::stats::exact::rational(c))
            .collect::<finstack_quant_core::Result<_>>()?;
        let mut residual_q = Vec::with_capacity(nrows);
        for (i, &ret) in returns.iter().enumerate().take(nrows) {
            let mut err = finstack_quant_core::math::stats::exact::rational(ret)?;
            for (m, cm) in coeff_q.iter().enumerate() {
                let x_q = finstack_quant_core::math::stats::exact::rational(
                    self.original_design[(i, m)],
                )?;
                err -= &x_q * cm;
            }
            residual_q.push(err);
        }
        let col_grad = |col: usize| -> finstack_quant_core::Result<BigRational> {
            let mut sum = BigRational::zero();
            for (i, err) in residual_q.iter().enumerate() {
                let x_q = finstack_quant_core::math::stats::exact::rational(
                    self.original_design[(i, col)],
                )?;
                sum += &x_q * err;
            }
            Ok(sum)
        };
        let grad_j = col_grad(column_idx)?;
        let Some(weights) = active_weights else {
            return Ok(grad_j.is_zero());
        };
        let weights_q: Vec<BigRational> = weights
            .iter()
            .map(|&w| finstack_quant_core::math::stats::exact::rational(w))
            .collect::<finstack_quant_core::Result<_>>()?;
        if ncols == 1 {
            let mut hold_err = BigRational::zero();
            for (w, err) in weights_q.iter().zip(&residual_q) {
                hold_err += w * err;
            }
            return Ok(hold_err.is_zero());
        }
        let col_hold = |col: usize| -> finstack_quant_core::Result<BigRational> {
            let mut sum = BigRational::zero();
            for (i, w) in weights_q.iter().enumerate() {
                let x_q = finstack_quant_core::math::stats::exact::rational(
                    self.original_design[(i, col)],
                )?;
                sum += &x_q * w;
            }
            Ok(sum)
        };
        let hold_j = col_hold(column_idx)?;
        for m in 0..ncols {
            if m == column_idx {
                continue;
            }
            let hold_m = col_hold(m)?;
            let grad_m = col_grad(m)?;
            if &grad_j * &hold_m != &grad_m * &hold_j {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn fitted(&self, coefficients: &[f64]) -> finstack_quant_core::Result<Vec<Scaled>> {
        (0..self.original_design.nrows())
            .map(|i| {
                scaled_sum((0..self.original_design.ncols()).map(|j| {
                    Scaled::new(self.original_design[(i, j)]).mul(Scaled::new(coefficients[j]))
                }))
            })
            .collect()
    }

    fn check_ols(&self, target: &[Scaled], fitted: &[Scaled]) -> finstack_quant_core::Result<()> {
        let values = common_values(&[target, fitted]);
        let residual: Vec<Scaled> = values[0]
            .iter()
            .zip(&values[1])
            .map(|(&r, &y)| Scaled::new(r - y))
            .collect();
        let projected: Vec<f64> = self
            .projection_coordinates(&residual)?
            .into_iter()
            .map(Scaled::value)
            .collect::<finstack_quant_core::Result<_>>()?;
        if norm(&projected)? > ACCEPTANCE_TOLERANCE * (norm(&values[0])? + norm(&values[1])?) {
            return Err(calculation(
                "final OLS coefficients fail projection optimality",
            ));
        }
        Ok(())
    }
}

/// Coefficients and fitted values from the same normalized full-rank solve.
pub(crate) struct LeastSquaresFit {
    /// Coefficients in the original design/target units.
    pub coefficients: DMatrix<f64>,
    /// Fitted responses divided by their corresponding target scale.
    pub fitted: DMatrix<f64>,
    /// Maximum absolute target values, or one for a zero target.
    pub target_scales: Vec<f64>,
}

/// Solve equal-weight full-rank OLS and retain normalized fitted responses.
pub(crate) fn normalized_svd_fit(
    design: DMatrix<f64>,
    targets: &DMatrix<f64>,
) -> finstack_quant_core::Result<LeastSquaresFit> {
    if targets.nrows() != design.nrows() || targets.ncols() == 0 {
        return Err(InputError::DimensionMismatch.into());
    }
    validate_f64_slice_finite_input(targets.as_slice())?;
    if let Some(fast) = super::fast::try_fast_svd_fit(&design, targets) {
        return Ok(fast);
    }
    let model = NormalizedSvd::new(design)?;
    let mut coefficients = DMatrix::zeros(model.design.ncols(), targets.ncols());
    let mut fitted = DMatrix::zeros(targets.nrows(), targets.ncols());
    let mut target_scales = Vec::with_capacity(targets.ncols());
    for j in 0..targets.ncols() {
        let column = targets.column(j);
        let target: Vec<Scaled> = column.iter().copied().map(Scaled::new).collect();
        let coordinates = model.refined_coordinates(&target)?;
        let (solution, underflowed) = model.coefficients(&coordinates)?;
        let solution = if underflowed {
            model.refine_rounded_coefficients(&target, solution, None)?
        } else {
            solution
        };
        let actual_fitted = model.fitted(&solution)?;
        model.check_underflow(
            underflowed,
            column.as_slice(),
            &solution,
            &actual_fitted,
            None,
        )?;
        model.check_ols(&target, &actual_fitted)?;
        let scale = column.iter().map(|v| v.abs()).fold(0.0, f64::max);
        let scale = if scale <= 0.0 { 1.0 } else { scale };
        target_scales.push(scale);
        for (i, value) in solution.into_iter().enumerate() {
            coefficients[(i, j)] = value;
        }
        for (i, value) in actual_fitted.into_iter().enumerate() {
            fitted[(i, j)] = value.div(Scaled::new(scale)).value()?;
        }
    }
    Ok(LeastSquaresFit {
        coefficients,
        fitted,
        target_scales,
    })
}

fn equality(
    weights: &[f64],
    target: &[Scaled],
    fitted: &[Scaled],
) -> finstack_quant_core::Result<(bool, Scaled)> {
    let realized: Vec<Scaled> = weights
        .iter()
        .zip(target)
        .map(|(&w, &r)| Scaled::new(w).mul(r))
        .collect();
    let predicted: Vec<Scaled> = weights
        .iter()
        .zip(fitted)
        .map(|(&w, &y)| Scaled::new(w).mul(y))
        .collect();
    let common = common_values(&[&realized, &predicted]);
    let mismatch = neumaier_sum(common[0].iter().zip(&common[1]).map(|(&r, &y)| r - y))?;
    let gross = neumaier_sum(
        common[0]
            .iter()
            .zip(&common[1])
            .map(|(&r, &y)| r.abs() + y.abs()),
    )?;
    let delta = scaled_sum(
        realized
            .into_iter()
            .chain(predicted.into_iter().map(Scaled::neg)),
    )?;
    Ok((mismatch.abs() <= ACCEPTANCE_TOLERANCE * gross, delta))
}

/// Fit unweighted residual least squares subject to `weights' X f = weights' returns`.
///
/// Signed, unnormalized and zero holdings are supported. No intercept is
/// inserted; zero-holding assets still participate in the unweighted loss.
///
/// # Arguments
///
/// * `exposures` - Finite row-major `returns.len() × n_factors` design matrix;
///   callers supply any intercept explicitly and own exposure units/order.
/// * `n_factors` - Positive independent factor-column count, at most the asset count.
/// * `returns` - Finite aligned observation-period response per asset, in common units.
/// * `weights` - Finite signed holdings per asset, defining the one aggregate identity;
///   these are not residual-loss weights and need not sum to one.
///
/// # Errors
///
/// Invalid dimensions, nonfinite observations, deficient design or a genuinely
/// infeasible equality are input/model errors. Bounded decomposition exhaustion,
/// unresolved arithmetic, unrepresentable coefficients or failed final weighted
/// equality/projection-optimality checks are calculation errors.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_analytics::regression::constrained_least_squares;
/// let fit = constrained_least_squares(
///     &[0.0,1.0,1.0,0.0,0.0,1.0], 2,
///     &[0.05,0.02,0.01], &[0.6,0.3,0.1],
/// )?;
/// // Direct solution of the constrained normal equations.
/// assert_eq!(fit.len(), 2);
/// assert!((fit[0] - 0.028955223880597014).abs() < 1e-12);
/// assert!((fit[1] - 0.04044776119402985).abs() < 1e-12);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn constrained_least_squares(
    exposures: &[f64],
    n_factors: usize,
    returns: &[f64],
    weights: &[f64],
) -> finstack_quant_core::Result<Vec<f64>> {
    let n = returns.len();
    if n == 0 || n_factors == 0 {
        return Err(Error::Validation(
            "constrained least squares needs at least one asset and one factor".into(),
        ));
    }
    if n.checked_mul(n_factors) != Some(exposures.len()) || weights.len() != n {
        return Err(InputError::DimensionMismatch.into());
    }
    validate_f64_slice_finite_input(exposures)?;
    validate_f64_slice_finite_input(returns)?;
    validate_f64_slice_finite_input(weights)?;
    if let Some(fast) =
        super::fast::try_fast_constrained_least_squares_raw(exposures, n_factors, returns, weights)
    {
        return Ok(fast);
    }
    let design = DMatrix::from_row_slice(n, n_factors, exposures);
    if let Some(fast) = super::fast::try_fast_constrained_least_squares(&design, returns, weights) {
        return Ok(fast);
    }
    let model = NormalizedSvd::new(design)?;
    let target: Vec<Scaled> = returns.iter().copied().map(Scaled::new).collect();
    let coordinates = model.refined_coordinates(&target)?;
    let y0 = model.projected_values(&coordinates)?;
    model.check_ols(&target, &y0)?;
    let (satisfied, delta) = equality(weights, &target, &y0)?;
    let holdings: Vec<Scaled> = weights.iter().copied().map(Scaled::new).collect();
    let direction = model.resolved_projection_coordinates(&holdings)?;
    let normalized = common_values(&[&direction]);
    let direction_norm = norm(&normalized[0])?;
    let mut corrected = coordinates.clone();
    let mut active_constraint: Option<(Vec<f64>, Scaled)> = None;
    if !satisfied {
        // Exact compensated X'w detects a genuinely orthogonal holdings
        // vector without turning a merely small projection into infeasibility.
        let mut orthogonal = true;
        for column in model.original_design.column_iter() {
            if scaled_dot(column.as_slice(), &holdings)?.significand.abs() > 0.0 {
                orthogonal = false;
                break;
            }
        }
        if orthogonal {
            return Err(Error::Validation(
                "Equality constraint is unreachable: denominator is degenerate (0.000e0)"
                    .to_string(),
            ));
        }
        if direction_norm <= 0.0 {
            return Err(calculation("nonzero holdings projection is unresolved"));
        }
        let largest_exponent = direction
            .iter()
            .filter(|v| v.significand.abs() > 0.0)
            .map(|v| v.exponent)
            .max()
            .unwrap_or(0);
        let h_norm = Scaled::normalize(direction_norm, largest_exponent);
        let magnitude = delta.div(h_norm);
        let unit: Vec<f64> = normalized[0].iter().map(|v| v / direction_norm).collect();
        corrected = coordinates
            .iter()
            .zip(&unit)
            .map(|(&a, &u)| scaled_sum([a, Scaled::new(u).mul(magnitude)]))
            .collect::<finstack_quant_core::Result<_>>()?;
        active_constraint = Some((unit, h_norm));
    }
    let (coefficients, underflowed) = model.coefficients(&corrected)?;
    let constraint_step = active_constraint
        .as_ref()
        .map(|(unit, h_norm)| ConstraintStep {
            weights,
            unit,
            h_norm: *h_norm,
        });
    let coefficients = if underflowed {
        model.refine_rounded_coefficients(&target, coefficients, constraint_step.as_ref())?
    } else {
        coefficients
    };
    let fitted = model.fitted(&coefficients)?;
    let active_weights = active_constraint.as_ref().map(|_| weights);
    model.check_underflow(underflowed, returns, &coefficients, &fitted, active_weights)?;
    if !equality(weights, &target, &fitted)?.0 {
        return Err(calculation(
            "final coefficients fail weighted-gross equality",
        ));
    }
    let common = common_values(&[&target, &fitted, &y0]);
    let change: Vec<f64> = common[1]
        .iter()
        .zip(&common[2])
        .map(|(&y, &base)| y - base)
        .collect();
    let check = if let Some((unit, _)) = active_constraint {
        let change_scaled: Vec<Scaled> = change.iter().copied().map(Scaled::new).collect();
        let coordinates = model.projection_coordinates(&change_scaled)?;
        let coordinates: Vec<f64> = coordinates
            .into_iter()
            .map(Scaled::value)
            .collect::<finstack_quant_core::Result<_>>()?;
        let along = neumaier_sum(unit.iter().zip(&coordinates).map(|(&a, &b)| a * b))?;
        let projected: Vec<f64> = model
            .projected_values(
                &unit
                    .iter()
                    .map(|&u| Scaled::new(u * along))
                    .collect::<Vec<_>>(),
            )?
            .into_iter()
            .map(Scaled::value)
            .collect::<finstack_quant_core::Result<_>>()?;
        norm(
            &change
                .iter()
                .zip(&projected)
                .map(|(&v, &p)| v - p)
                .collect::<Vec<_>>(),
        )?
    } else {
        model.check_ols(&target, &fitted)?;
        norm(&change)?
    };
    let bound = ACCEPTANCE_TOLERANCE * (norm(&common[0])? + norm(&common[1])? + norm(&common[2])?);
    if check > bound {
        return Err(calculation(
            "final constrained coefficients fail projection optimality",
        ));
    }
    Ok(coefficients)
}
