use finstack_quant_core::math::elementary::powi;
use finstack_quant_core::math::linalg::{BoundedSvd, RankCutoff, SvdOptions};
use finstack_quant_core::math::scaled::{
    ScaledFloat as Scaled, common_exponent_values, scaled_float_dot as scaled_dot,
    scaled_float_sum as scaled_sum,
};
use finstack_quant_core::math::stats::CenterScale;
use finstack_quant_core::math::summation::{neumaier_sum, scaled_norm};
use finstack_quant_core::validation::validate_f64_slice_finite_input;
use finstack_quant_core::{Error, InputError};
use nalgebra::DMatrix;
use num_rational::BigRational;
use num_traits::Zero;

pub(super) const ACCEPTANCE_TOLERANCE: f64 = 1e-12;

/// Refinement passes over rounded coefficients. Each pass shrinks the error by
/// about the design's condition number times `f64::EPSILON`, so well-conditioned
/// fits stop after one; the limit serves designs close to the rank cutoff.
const REFINEMENT_PASSES: usize = 8;

fn calculation(message: &str) -> Error {
    Error::Internal(format!("least-squares calculation failed: {message}"))
}

fn norm(values: &[f64]) -> finstack_quant_core::Result<f64> {
    scaled_norm(values)
}

fn common_values(groups: &[&[Scaled]]) -> finstack_quant_core::Result<Vec<Vec<f64>>> {
    Ok(common_exponent_values(groups)?.1)
}

pub(super) struct ConstraintStep<'a> {
    weights: &'a [f64],
    unit: &'a [f64],
    h_norm: Scaled,
}

struct ShiftedColumn {
    col: usize,
    origin: f64,
    exp: i32,
    mean_scaled: f64,
}

struct ShiftedDesign {
    const_col: usize,
    const_val: f64,
    shifts: Vec<ShiftedColumn>,
    model: Box<NormalizedSvd>,
}

/// How rounded coefficients meet a final check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Acceptance {
    /// Within the acceptance budget.
    Met,
    /// Within it only after allowing for rounded coefficients. Refine before
    /// accepting: a small singular value hides coefficient error from the fit.
    RoundingOnly,
    /// Outside both, for the named reason.
    Failed(&'static str),
}

impl Acceptance {
    fn of(error: f64, budget: f64, rounding: f64, failure: &'static str) -> Self {
        if error <= budget {
            Self::Met
        } else if error <= budget + rounding {
            Self::RoundingOnly
        } else {
            Self::Failed(failure)
        }
    }

    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Met, _) | (_, Self::Failed(_)) => other,
            _ => self,
        }
    }
}

/// One column-normalized bounded decomposition, reusable for every target.
pub(super) struct NormalizedSvd {
    original_design: DMatrix<f64>,
    design: DMatrix<f64>,
    scales: Vec<(f64, f64)>,
    u: DMatrix<f64>,
    vt: DMatrix<f64>,
    singular_values: Vec<f64>,
}

impl NormalizedSvd {
    pub(super) fn new(mut design: DMatrix<f64>) -> finstack_quant_core::Result<Self> {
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
            let column_norm = neumaier_sum(column.iter().map(|v| powi(v / scale, 2)))?.sqrt();
            // Retain both factors for subnormal norms too: rounding the
            // combined norm first can substantially change the unit column.
            scales.push((scale, column_norm));
            for value in column.iter_mut() {
                *value = *value / scale / column_norm;
            }
        }
        let svd =
            BoundedSvd::compute(design.clone(), SvdOptions::thin_analytics()).map_err(|err| {
                match err.kind() {
                    finstack_quant_core::ErrorKind::Validation => {
                        Error::Validation(err.to_string())
                    }
                    _ => calculation("bounded SVD did not converge"),
                }
            })?;
        svd.check_full_column_rank(RankCutoff::MaxDimEps { factor: 1.0 })?;
        let u = svd
            .u()
            .cloned()
            .ok_or_else(|| calculation("missing left singular vectors"))?;
        let vt = svd
            .v_t()
            .cloned()
            .ok_or_else(|| calculation("missing right singular vectors"))?;
        Ok(Self {
            original_design,
            design,
            scales,
            u,
            vt,
            singular_values: svd.singular_values().to_vec(),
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
                    .div_scaled(Scaled::new(self.scales[j].0))
                    .div_scaled(Scaled::new(self.scales[j].1)))
            })
            .collect::<finstack_quant_core::Result<_>>()?;
        (0..self.vt.nrows())
            .map(|i| {
                Ok(scaled_sum(
                    (0..self.vt.ncols()).map(|j| Scaled::new(self.vt[(i, j)]).mul_scaled(cross[j])),
                )?
                .div_scaled(Scaled::new(self.singular_values[i])))
            })
            .collect()
    }

    fn projected_values(&self, coordinates: &[Scaled]) -> finstack_quant_core::Result<Vec<Scaled>> {
        let normalized: Vec<Scaled> = (0..self.vt.ncols())
            .map(|i| {
                scaled_sum((0..self.vt.nrows()).map(|j| {
                    Scaled::new(self.vt[(j, i)])
                        .mul_scaled(coordinates[j])
                        .div_scaled(Scaled::new(self.singular_values[j]))
                }))
            })
            .collect::<finstack_quant_core::Result<_>>()?;
        (0..self.design.nrows())
            .map(|i| {
                scaled_sum(
                    (0..self.design.ncols())
                        .map(|j| Scaled::new(self.design[(i, j)]).mul_scaled(normalized[j])),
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
                .map(|(&r, y)| scaled_sum([r, y.neg_scaled()]))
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
                        .mul_scaled(coordinates[j])
                        .div_scaled(Scaled::new(self.singular_values[j]))
                }))?;
                let requested = value
                    .div_scaled(Scaled::new(self.scales[i].0))
                    .div_scaled(Scaled::new(self.scales[i].1));
                let coefficient = requested.to_f64()?;
                underflowed |= coefficient.abs() <= 0.0 && requested.significand().abs() > 0.0;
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
        for _ in 0..REFINEMENT_PASSES {
            let (residual, mut coordinates) =
                self.residual_coordinates(target, &coefficients, constraint)?;
            if residual.iter().all(|v| v.significand().abs() <= 0.0) {
                break;
            }
            if let Some(step) = constraint {
                let step_y0 = self.projected_values(&coordinates)?;
                let (_, step_delta) = equality(step.weights, &residual, &step_y0)?;
                let step_mag = step_delta.div_scaled(step.h_norm);
                coordinates = coordinates
                    .iter()
                    .zip(step.unit)
                    .map(|(&a, &u)| scaled_sum([a, Scaled::new(u).mul_scaled(step_mag)]))
                    .collect::<finstack_quant_core::Result<_>>()?;
            }
            let (correction, _) = self.coefficients(&coordinates)?;
            let mut changed = false;
            for (value, change) in coefficients.iter_mut().zip(correction) {
                let refined = scaled_sum([Scaled::new(*value), Scaled::new(change)])?.to_f64()?;
                changed |= refined.to_bits() != value.to_bits();
                *value = refined;
            }
            if !changed {
                break;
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
            .map(|(&r, &y)| scaled_sum([Scaled::new(r), y.neg_scaled()]))
            .collect::<finstack_quant_core::Result<_>>()?;
        if residual.iter().all(|v| v.significand().abs() <= 0.0) {
            return Ok(());
        }
        let p = self.original_design.ncols();
        let mut grad = Vec::with_capacity(p);
        let mut fit_scale = Vec::with_capacity(p);
        for j in 0..p {
            let column = self.original_design.column(j);
            let s = Scaled::new(self.scales[j].0);
            let v = Scaled::new(self.scales[j].1);
            grad.push(
                scaled_dot(column.as_slice(), &residual)?
                    .div_scaled(s)
                    .div_scaled(v),
            );
            let gross = scaled_sum(
                column
                    .iter()
                    .zip(fitted)
                    .map(|(&x, &y)| Scaled::new(x.abs()).mul_scaled(y.abs())),
            )?;
            fit_scale.push(gross.div_scaled(s).div_scaled(v));
        }
        let stationarity: Vec<(Scaled, Scaled)> = if let Some(weights) = active_weights {
            let holdings: Vec<Scaled> = weights.iter().copied().map(Scaled::new).collect();
            let b: Vec<Scaled> = (0..p)
                .map(|j| {
                    let column = self.original_design.column(j);
                    Ok(scaled_dot(column.as_slice(), &holdings)?
                        .div_scaled(Scaled::new(self.scales[j].0))
                        .div_scaled(Scaled::new(self.scales[j].1)))
                })
                .collect::<finstack_quant_core::Result<_>>()?;
            let b_norm_sq = scaled_sum(b.iter().map(|&v| v.mul_scaled(v)))?;
            if b_norm_sq.significand().abs() <= 0.0 {
                return Err(calculation("nonzero holdings projection is unresolved"));
            }
            let b_dot_grad = scaled_sum(b.iter().zip(&grad).map(|(&bj, &gj)| bj.mul_scaled(gj)))?;
            let lambda = b_dot_grad.div_scaled(b_norm_sq);
            grad.into_iter()
                .zip(fit_scale)
                .zip(b)
                .map(|((gj, sj), bj)| {
                    let lagrange = lambda.mul_scaled(bj);
                    Ok((
                        scaled_sum([gj, lagrange.neg_scaled()])?,
                        scaled_sum([sj, lagrange.abs()])?,
                    ))
                })
                .collect::<finstack_quant_core::Result<_>>()?
        } else {
            grad.into_iter().zip(fit_scale).collect()
        };
        for (j, (k_j, scale_j)) in stationarity.into_iter().enumerate() {
            if scale_j.significand().abs() <= 0.0 {
                if k_j.significand().abs() > 0.0
                    && !self.exact_column_stationary(j, returns, coefficients, active_weights)?
                {
                    return Err(calculation("requested finite coefficient underflowed"));
                }
            } else {
                let pair = common_values(&[&[k_j.abs()], &[scale_j]])?;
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

    pub(super) fn fitted(&self, coefficients: &[f64]) -> finstack_quant_core::Result<Vec<Scaled>> {
        (0..self.original_design.nrows())
            .map(|i| {
                scaled_sum(coefficients.iter().enumerate().flat_map(|(j, &f)| {
                    Scaled::new(self.original_design[(i, j)]).mul_exact(Scaled::new(f))
                }))
            })
            .collect()
    }

    /// Residual `target - X f - multiplier * weights` as a rounded part and the
    /// remainder that rounding dropped.
    ///
    /// Large offsetting coefficients cancel here. The remainder keeps what a
    /// single rounding would lose, which a small singular value would amplify.
    fn residual(
        &self,
        target: &[Scaled],
        coefficients: &[f64],
        constraint: Option<(Scaled, &[f64])>,
    ) -> finstack_quant_core::Result<[Vec<Scaled>; 2]> {
        let mut rounded = Vec::with_capacity(target.len());
        let mut remainder = Vec::with_capacity(target.len());
        let mut terms = Vec::new();
        for (i, &value) in target.iter().enumerate() {
            terms.clear();
            terms.push(value);
            for (j, &f) in coefficients.iter().enumerate() {
                terms.extend(Scaled::new(-f).mul_exact(Scaled::new(self.original_design[(i, j)])));
            }
            if let Some((multiplier, weights)) = constraint {
                terms.extend(multiplier.neg_scaled().mul_exact(Scaled::new(weights[i])));
            }
            let leading = scaled_sum(terms.iter().copied())?;
            terms.push(leading.neg_scaled());
            remainder.push(scaled_sum(terms.iter().copied())?);
            rounded.push(leading);
        }
        Ok([rounded, remainder])
    }

    /// The rounded residual, and its coordinates in the design span.
    ///
    /// Under an active equality the optimal residual keeps a component along
    /// the holdings. Subtracting that component first leaves coordinates that
    /// vanish at the optimum, so no large values have to cancel in them.
    fn residual_coordinates(
        &self,
        target: &[Scaled],
        coefficients: &[f64],
        constraint: Option<&ConstraintStep<'_>>,
    ) -> finstack_quant_core::Result<(Vec<Scaled>, Vec<Scaled>)> {
        let coordinates = |[rounded, remainder]: &[Vec<Scaled>; 2]| {
            self.resolved_projection_coordinates(rounded)?
                .into_iter()
                .zip(self.resolved_projection_coordinates(remainder)?)
                .map(|(a, b)| scaled_sum([a, b]))
                .collect::<finstack_quant_core::Result<Vec<_>>>()
        };
        let residual = self.residual(target, coefficients, None)?;
        let mut projected = coordinates(&residual)?;
        if let Some(step) = constraint {
            let multiplier = scaled_dot(step.unit, &projected)?.div_scaled(step.h_norm);
            projected = coordinates(&self.residual(
                target,
                coefficients,
                Some((multiplier, step.weights)),
            )?)?;
        }
        let [rounded, _] = residual;
        Ok((rounded, projected))
    }

    /// Check that rounded coefficients are a stationary point of the objective.
    ///
    /// The residual's projection onto the design span must vanish, except along
    /// the direction that an active `constraint` fixes.
    /// The projection is rebuilt from the design, because stored left singular
    /// vectors lose the direction that separates nearly collinear columns.
    ///
    /// Beyond the acceptance budget, each coefficient may sit one unit in its
    /// last place from the solution. That moves the fit by at most
    /// `EPSILON * sum(|f_j| * ||x_j||)`, which only exceeds the budget when
    /// near-collinear columns carry large offsetting coefficients.
    pub(super) fn stationarity(
        &self,
        target: &[Scaled],
        coefficients: &[f64],
        fitted: &[Scaled],
        constraint: Option<&ConstraintStep<'_>>,
    ) -> finstack_quant_core::Result<Acceptance> {
        let (_, projected) = self.residual_coordinates(target, coefficients, constraint)?;
        let contributions: Vec<Scaled> = coefficients
            .iter()
            .zip(&self.scales)
            .map(|(&f, &(scale, column_norm))| {
                Scaled::new(f.abs())
                    .mul_scaled(Scaled::new(scale))
                    .mul_scaled(Scaled::new(column_norm))
            })
            .collect();
        let values = common_values(&[&projected, target, fitted, &contributions])?;
        let mut projected = values[0].clone();
        if let Some(step) = constraint {
            let along = neumaier_sum(step.unit.iter().zip(&projected).map(|(&u, &z)| u * z))?;
            for (z, &u) in projected.iter_mut().zip(step.unit) {
                *z -= u * along;
            }
        }
        let rounding = f64::EPSILON * neumaier_sum(values[3].iter().copied())?;
        Ok(Acceptance::of(
            norm(&projected)?,
            ACCEPTANCE_TOLERANCE * (norm(&values[1])? + norm(&values[2])?),
            rounding,
            if constraint.is_some() {
                "final constrained coefficients fail projection optimality"
            } else {
                "final OLS coefficients fail projection optimality"
            },
        ))
    }

    /// Check the weighted equality and stationarity of rounded coefficients.
    ///
    /// The equality has the same last-place allowance as stationarity: moving
    /// each coefficient by one unit in its last place moves the weighted fit by
    /// at most `EPSILON * sum(|f_j| * |w' x_j|)`. Only held assets enter it.
    fn constrained_acceptance(
        &self,
        target: &[Scaled],
        coefficients: &[f64],
        fitted: &[Scaled],
        weights: &[f64],
        constraint: Option<&ConstraintStep<'_>>,
    ) -> finstack_quant_core::Result<Acceptance> {
        let (satisfied, mismatch) = equality(weights, target, fitted)?;
        let feasibility = if satisfied {
            Acceptance::Met
        } else {
            let holdings: Vec<Scaled> = weights.iter().copied().map(Scaled::new).collect();
            let terms: Vec<Scaled> = coefficients
                .iter()
                .zip(self.original_design.column_iter())
                .map(|(&f, column)| {
                    Ok(scaled_dot(column.as_slice(), &holdings)?
                        .abs()
                        .mul_scaled(Scaled::new(f.abs())))
                })
                .collect::<finstack_quant_core::Result<_>>()?;
            let values = common_values(&[&[mismatch.abs()], &terms])?;
            Acceptance::of(
                values[0][0],
                0.0,
                f64::EPSILON * neumaier_sum(values[1].iter().copied())?,
                "final coefficients fail weighted-gross equality",
            )
        };
        Ok(feasibility.and(self.stationarity(target, coefficients, fitted, constraint)?))
    }

    /// Report a persistent failure with the conditioning that explains it.
    fn unresolved(&self, message: &str) -> Error {
        let largest = self.singular_values.iter().copied().fold(0.0, f64::max);
        let smallest = self
            .singular_values
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min);
        calculation(&format!(
            "{message}; the scaled design has condition number {:.1e}, so check for nearly collinear columns",
            largest / smallest
        ))
    }
}

impl ShiftedDesign {
    /// Detect an explicit nonzero constant column paired with offset-dominated predictors
    /// (`|min| > 4 * half_span` and `|max| > 4 * half_span`) and build a shifted,
    /// centered coordinate solve after full-design rank admission.
    fn try_build(original_design: &DMatrix<f64>) -> finstack_quant_core::Result<Option<Self>> {
        let (n, p) = original_design.shape();
        if n < 2 || p < 2 {
            return Ok(None);
        }
        let mut const_info = None;
        for j in 0..p {
            let col = original_design.column(j);
            let c0 = col[0];
            if c0 != 0.0 && col.iter().all(|&v| v.to_bits() == c0.to_bits()) {
                const_info = Some((j, c0));
                break;
            }
        }
        let Some((const_col, const_val)) = const_info else {
            return Ok(None);
        };

        let mut shifted_design = original_design.clone();
        let mut shifts = Vec::new();
        for j in 0..p {
            if j == const_col {
                continue;
            }
            let col = original_design.column(j);
            let lo = col.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = col.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let spread = (hi - lo) * 0.5;
            if spread > 0.0 && lo.abs() > 4.0 * spread && hi.abs() > 4.0 * spread {
                let cs = CenterScale::fit(col.as_slice())?;
                for i in 0..n {
                    shifted_design[(i, j)] = cs.centered(col[i])?;
                }
                shifts.push(ShiftedColumn {
                    col: j,
                    origin: cs.origin(),
                    exp: cs.exponent(),
                    mean_scaled: cs.mean_scaled(),
                });
            }
        }
        if shifts.is_empty() {
            return Ok(None);
        }
        shifted_design.column_mut(const_col).fill(1.0);
        let model = NormalizedSvd::new(shifted_design)?;
        Ok(Some(Self {
            const_col,
            const_val,
            shifts,
            model: Box::new(model),
        }))
    }

    fn restore_coefficients(
        &self,
        shifted_coeffs: &[f64],
    ) -> finstack_quant_core::Result<(Vec<f64>, bool)> {
        let mut orig = shifted_coeffs.to_vec();
        let mut terms = vec![Scaled::new(shifted_coeffs[self.const_col])];
        for s in &self.shifts {
            let beta = Scaled::new(shifted_coeffs[s.col]);
            terms.push(beta.mul_scaled(Scaled::new(s.origin)).neg_scaled());
            terms.push(
                beta.mul_scaled(Scaled::normalize(s.mean_scaled, s.exp))
                    .neg_scaled(),
            );
        }
        let numer = scaled_sum(terms)?;
        let requested = numer.div_scaled(Scaled::new(self.const_val));
        let restored = requested.to_f64()?;
        let underflowed = restored == 0.0 && !requested.is_zero();
        orig[self.const_col] = restored;
        Ok((orig, underflowed))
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
    let orig_model = NormalizedSvd::new(design)?;
    let shifted = ShiftedDesign::try_build(&orig_model.original_design)?;
    let active_model = shifted.as_ref().map_or(&orig_model, |s| s.model.as_ref());

    let mut coefficients = DMatrix::zeros(orig_model.design.ncols(), targets.ncols());
    let mut fitted = DMatrix::zeros(targets.nrows(), targets.ncols());
    let mut target_scales = Vec::with_capacity(targets.ncols());
    for j in 0..targets.ncols() {
        let column = targets.column(j);
        let target: Vec<Scaled> = column.iter().copied().map(Scaled::new).collect();
        let coordinates = active_model.refined_coordinates(&target)?;
        let (solution_shifted, underflowed) = active_model.coefficients(&coordinates)?;
        let mut solution_shifted = if underflowed {
            active_model.refine_rounded_coefficients(&target, solution_shifted, None)?
        } else {
            solution_shifted
        };
        let mut actual_fitted = active_model.fitted(&solution_shifted)?;
        active_model.check_underflow(
            underflowed,
            column.as_slice(),
            &solution_shifted,
            &actual_fitted,
            None,
        )?;
        if active_model.stationarity(&target, &solution_shifted, &actual_fitted, None)?
            != Acceptance::Met
        {
            solution_shifted =
                active_model.refine_rounded_coefficients(&target, solution_shifted, None)?;
            actual_fitted = active_model.fitted(&solution_shifted)?;
            if let Acceptance::Failed(message) =
                active_model.stationarity(&target, &solution_shifted, &actual_fitted, None)?
            {
                return Err(active_model.unresolved(message));
            }
        }

        let solution = if let Some(s) = &shifted {
            let (orig_coeffs, const_underflow) = s.restore_coefficients(&solution_shifted)?;
            if const_underflow {
                orig_model.check_underflow(
                    true,
                    column.as_slice(),
                    &orig_coeffs,
                    &actual_fitted,
                    None,
                )?;
            }
            orig_coeffs
        } else {
            solution_shifted
        };

        let scale = column.iter().map(|v| v.abs()).fold(0.0, f64::max);
        let scale = if scale <= 0.0 { 1.0 } else { scale };
        target_scales.push(scale);
        for (i, value) in solution.into_iter().enumerate() {
            coefficients[(i, j)] = value;
        }
        for (i, value) in actual_fitted.into_iter().enumerate() {
            fitted[(i, j)] = value.div_scaled(Scaled::new(scale)).to_f64()?;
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
        .map(|(&w, &r)| Scaled::new(w).mul_scaled(r))
        .collect();
    let predicted: Vec<Scaled> = weights
        .iter()
        .zip(fitted)
        .map(|(&w, &y)| Scaled::new(w).mul_scaled(y))
        .collect();
    let common = common_values(&[&realized, &predicted])?;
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
            .chain(predicted.into_iter().map(Scaled::neg_scaled)),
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

    let design = DMatrix::from_row_slice(n, n_factors, exposures);
    let orig_model = NormalizedSvd::new(design)?;
    let shifted = ShiftedDesign::try_build(&orig_model.original_design)?;
    let model = shifted.as_ref().map_or(&orig_model, |s| s.model.as_ref());

    let target: Vec<Scaled> = returns.iter().copied().map(Scaled::new).collect();
    let coordinates = model.refined_coordinates(&target)?;
    let y0 = model.projected_values(&coordinates)?;
    let (satisfied, delta) = equality(weights, &target, &y0)?;
    let holdings: Vec<Scaled> = weights.iter().copied().map(Scaled::new).collect();
    let direction = model.resolved_projection_coordinates(&holdings)?;
    let normalized = common_values(&[&direction])?;
    let direction_norm = norm(&normalized[0])?;
    let mut corrected = coordinates.clone();
    let mut active_constraint: Option<(Vec<f64>, Scaled)> = None;
    if !satisfied {
        // Exact compensated X'w detects a genuinely orthogonal holdings
        // vector without turning a merely small projection into infeasibility.
        let mut orthogonal = true;
        for column in model.original_design.column_iter() {
            if scaled_dot(column.as_slice(), &holdings)?
                .significand()
                .abs()
                > 0.0
            {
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
            .filter(|v| v.significand().abs() > 0.0)
            .map(|v| v.exponent())
            .max()
            .unwrap_or(0);
        let h_norm = Scaled::normalize(direction_norm, largest_exponent);
        let magnitude = delta.div_scaled(h_norm);
        let unit: Vec<f64> = normalized[0].iter().map(|v| v / direction_norm).collect();
        corrected = coordinates
            .iter()
            .zip(&unit)
            .map(|(&a, &u)| scaled_sum([a, Scaled::new(u).mul_scaled(magnitude)]))
            .collect::<finstack_quant_core::Result<_>>()?;
        active_constraint = Some((unit, h_norm));
    }
    let (coefficients_shifted, mut underflowed) = model.coefficients(&corrected)?;
    let constraint_step = active_constraint
        .as_ref()
        .map(|(unit, h_norm)| ConstraintStep {
            weights,
            unit,
            h_norm: *h_norm,
        });
    let mut coefficients_shifted = if underflowed {
        model.refine_rounded_coefficients(
            &target,
            coefficients_shifted,
            constraint_step.as_ref(),
        )?
    } else {
        coefficients_shifted
    };
    let mut fitted = model.fitted(&coefficients_shifted)?;
    let active_weights = active_constraint.as_ref().map(|_| weights);
    model.check_underflow(
        underflowed,
        returns,
        &coefficients_shifted,
        &fitted,
        active_weights,
    )?;
    let step = constraint_step.as_ref();
    if model.constrained_acceptance(&target, &coefficients_shifted, &fitted, weights, step)?
        != Acceptance::Met
    {
        coefficients_shifted =
            model.refine_rounded_coefficients(&target, coefficients_shifted, step)?;
        fitted = model.fitted(&coefficients_shifted)?;
        if let Acceptance::Failed(message) =
            model.constrained_acceptance(&target, &coefficients_shifted, &fitted, weights, step)?
        {
            return Err(model.unresolved(message));
        }
    }
    if let Some(s) = &shifted {
        let (orig_coeffs, const_underflow) = s.restore_coefficients(&coefficients_shifted)?;
        underflowed |= const_underflow;
        if underflowed {
            orig_model.check_underflow(true, returns, &orig_coeffs, &fitted, active_weights)?;
        }
        Ok(orig_coeffs)
    } else {
        Ok(coefficients_shifted)
    }
}
