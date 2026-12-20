//! Shared principal component centering, contrast, orientation, and reconstruction helpers.
//!
//! Used by [`econ`](crate) static PCA and [`models`](crate) yield-change PCA so
//! both share shifted two-part centers, Householder contrast reduction,
//! deterministic axis/subspace orientation, and overflow-safe reconstruction.

use super::exact::{rational, rational_to_f64};
use super::ldexp;
use super::moments::CenterScale;
use crate::math::summation::neumaier_sum;
use crate::{Error, InputError, Result};
use nalgebra::DMatrix;
use serde::{Deserialize, Serialize};

/// Two-part center representation `(origin, offset)` whose true center is `origin + offset`.
///
/// Storing the base anchor `origin` separately from the mean offset preserves tiny
/// between-row variations (such as adjacent `f64` values or small spreads on large levels)
/// that would otherwise be lost if rounded into a single `f64` center.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TwoPartCenter {
    /// Anchor value in original variable units.
    pub origin: f64,
    /// Offset from `origin` to the arithmetic mean in original variable units.
    pub offset: f64,
}

impl TwoPartCenter {
    /// Build a two-part center from a fitted [`CenterScale`] transform.
    ///
    /// # Arguments
    ///
    /// * `cs` - Fitted shifted/scaled column summary.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if the unscaled mean offset overflows binary64.
    pub fn from_center_scale(cs: &CenterScale) -> Result<Self> {
        let offset = if cs.is_constant() {
            0.0
        } else {
            ldexp(cs.mean_scaled(), cs.exponent())
        };
        if !cs.origin().is_finite() || !offset.is_finite() {
            return Err(Error::Internal(
                "two-part center exceeds finite binary64 range".into(),
            ));
        }
        Ok(Self {
            origin: cs.origin(),
            offset,
        })
    }

    /// Reconstruct a single rounded scalar mean `origin + offset` for diagnostic reporting.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on nonfinite stored fields or [`Error::Internal`] if
    /// `origin + offset` overflows binary64.
    pub fn mean(self) -> Result<f64> {
        if !self.origin.is_finite() || !self.offset.is_finite() {
            return Err(Error::Validation(
                "two-part center fields must be finite".into(),
            ));
        }
        let m = self.origin + self.offset;
        if !m.is_finite() {
            return Err(Error::Internal(
                "physical mean overflows finite binary64 precision".into(),
            ));
        }
        Ok(m)
    }

    /// Compute `(x - origin) - offset` without collapsing `(origin + offset)` first.
    ///
    /// Falls back to exact binary-rational subtraction when `x - origin` overflows.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite observation in original series units.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Input`] if `x` is nonfinite, or [`Error::Internal`] if the
    /// centered value overflows binary64.
    pub fn center_value(self, x: f64) -> Result<f64> {
        if !x.is_finite() {
            return Err(InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(x),
            }
            .into());
        }
        let diff = x - self.origin;
        if diff.is_finite() {
            let centered = diff - self.offset;
            if centered.is_finite() {
                return Ok(centered);
            }
        }
        let exact = rational(x)? - rational(self.origin)? - rational(self.offset)?;
        let out = rational_to_f64(&exact).map_err(|_| {
            Error::Internal("centered observation exceeds finite binary64 range".into())
        })?;
        Ok(out)
    }

    /// Reconstruct `origin + (centered_delta + offset)` without prematurely rounding the center.
    ///
    /// Falls back to exact binary-rational addition if intermediate shifted sums overflow.
    ///
    /// # Arguments
    ///
    /// * `centered_delta` - Reconstructed centered deviation `x_hat - mean` in input units.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if `centered_delta` or the reconstructed output is not representable.
    pub fn reconstruct_value(self, centered_delta: f64) -> Result<f64> {
        if !centered_delta.is_finite() {
            return Err(Error::Internal(
                "reconstructed centered deviation is nonfinite".into(),
            ));
        }
        let shift = centered_delta + self.offset;
        if shift.is_finite() {
            let reconstructed = self.origin + shift;
            if reconstructed.is_finite() {
                return Ok(reconstructed);
            }
        }
        let exact = rational(self.origin)? + rational(centered_delta)? + rational(self.offset)?;
        rational_to_f64(&exact)
            .map_err(|_| Error::Internal("reconstructed observation overflows binary64".into()))
    }
}

/// Apply the Householder reflection orthogonalizing centered observations onto `m - 1` contrasts.
///
/// Maps an `m × p` centered matrix (whose column sums are zero) onto a matrix with
/// `max(m - 1, min_rows)` rows and `p` columns, preserving singular values and right
/// singular vectors identically while eliminating the zero constant direction.
///
/// # Arguments
///
/// * `centered` - Column-centered `m × p` observation matrix (`m >= 2`).
/// * `min_rows` - Minimum output row count (e.g., `p` to retain a full `p`-column right basis, or `0`).
#[must_use]
pub fn centered_contrasts(centered: &DMatrix<f64>, min_rows: usize) -> DMatrix<f64> {
    let (m, p) = centered.shape();
    let out_rows = m.saturating_sub(1).max(min_rows);
    let mut contrasts = DMatrix::zeros(out_rows, p);
    if m < 2 || p == 0 {
        return contrasts;
    }
    let root_m = (m as f64).sqrt();
    for j in 0..p {
        let shift = centered[(0, j)] / (1.0 + root_m);
        for i in 1..m {
            contrasts[(i - 1, j)] = centered[(i, j)] - shift;
        }
    }
    contrasts
}

/// Invert the constant-direction Householder reflection on an `(m - 1)`-row contrast vector.
///
/// # Arguments
///
/// * `u_contrast` - Contrast-space left singular vector slice of length at least `m - 1`.
/// * `m` - Original observation count (`m >= 2`).
///
/// # Errors
///
/// Returns [`Error::Validation`] if `m < 2` or `u_contrast.len() < m - 1`, and
/// [`Error::Internal`] if compensated summation fails.
pub fn unreflect_left_vector(u_contrast: &[f64], m: usize) -> Result<Vec<f64>> {
    if m < 2 || u_contrast.len() < m - 1 {
        return Err(Error::Validation(
            "contrast vector length does not match observation count".into(),
        ));
    }
    let root_m = (m as f64).sqrt();
    let first = -neumaier_sum(u_contrast[..m - 1].iter().copied())? / root_m;
    let mut out = Vec::with_capacity(m);
    out.push(first);
    let shift = first / (1.0 + root_m);
    for &entry in &u_contrast[..m - 1] {
        out.push(entry + shift);
    }
    Ok(out)
}

/// Compute normalized variance shares `σ_j^2 / Σ_i σ_i^2` across a descending singular spectrum.
///
/// Scales by the leading singular value before squaring so very small or very large
/// spectra retain positive shares without overflowing or underflowing.
///
/// # Arguments
///
/// * `singular_values` - Nonempty singular values sorted descending with `singular_values[0] > 0`.
///
/// # Errors
///
/// Returns [`Error::Validation`] if `singular_values` is empty, nonpositive at index 0, or
/// contains nonfinite entries, and [`Error::Internal`] if summation fails.
pub fn full_spectrum_variance_shares(singular_values: &[f64]) -> Result<Vec<f64>> {
    let Some(&largest) = singular_values.first() else {
        return Err(Error::Validation(
            "variance shares require a nonempty singular spectrum".into(),
        ));
    };
    if !largest.is_finite()
        || largest <= 0.0
        || singular_values.iter().any(|v| !v.is_finite() || *v < 0.0)
    {
        return Err(Error::Validation(
            "singular spectrum must be finite, nonnegative, and strictly positive at index 0"
                .into(),
        ));
    }
    let mut shares: Vec<f64> = singular_values
        .iter()
        .map(|&s| {
            let ratio = s / largest;
            ratio * ratio
        })
        .collect();
    let total = neumaier_sum(shares.iter().copied())?;
    if !total.is_finite() || total <= 0.0 {
        return Err(Error::Internal(
            "PCA spectral energy sum failed finite normalization".into(),
        ));
    }
    for share in &mut shares {
        *share /= total;
    }
    Ok(shares)
}

fn pivot_index(magnitudes: &[f64], relative_tie_band: f64) -> usize {
    let mut best = 0;
    for (i, &value) in magnitudes.iter().enumerate().skip(1) {
        if value > magnitudes[best] * (1.0 + relative_tie_band) {
            best = i;
        }
    }
    best
}

/// Orient each loading column so its largest-magnitude entry (earliest on ties) is positive.
///
/// Returns a multiplier (`1.0` or `-1.0`) per column so callers can apply matching signs
/// to left singular vectors or scores.
///
/// # Arguments
///
/// * `axes` - Column-major loading matrix modified in place.
/// * `relative_tie_band` - Nonnegative relative tolerance inside which an earlier index wins ties (`0.0` for exact tie breaking, or e.g. `64.0 * f64::EPSILON`).
#[must_use]
pub fn orient_loadings(axes: &mut DMatrix<f64>, relative_tie_band: f64) -> Vec<f64> {
    let mut signs = Vec::with_capacity(axes.ncols());
    if axes.nrows() == 0 {
        signs.resize(axes.ncols(), 1.0);
        return signs;
    }
    for mut column in axes.column_iter_mut() {
        let magnitudes: Vec<f64> = column.iter().map(|v| v.abs()).collect();
        let anchor = pivot_index(&magnitudes, relative_tie_band);
        if column[anchor] < 0.0 {
            column.scale_mut(-1.0);
            signs.push(-1.0);
        } else {
            signs.push(1.0);
        }
    }
    signs
}

fn orient_tied_block(
    axes: &mut DMatrix<f64>,
    start: usize,
    end: usize,
    relative_tie_band: f64,
) -> Result<()> {
    let block = axes.columns(start, end - start).into_owned();
    let mut diagonal: Vec<f64> = block.row_iter().map(|row| row.norm_squared()).collect();
    for j in start..end {
        let anchor = pivot_index(&diagonal, relative_tie_band);
        let mut vector = &block * block.row(anchor).transpose();
        for _ in 0..2 {
            for prior in axes.columns(start, j - start).column_iter() {
                vector.axpy(-prior.dot(&vector), &prior, 1.0);
            }
        }
        let norm = vector.norm();
        if !norm.is_finite() || norm <= f64::EPSILON {
            return Err(Error::Internal(
                "PCA could not orient a tied eigenspace".into(),
            ));
        }
        vector.unscale_mut(norm);
        for (d, v) in diagonal.iter_mut().zip(vector.iter()) {
            *d -= v * v;
        }
        axes.set_column(j, &vector);
    }
    Ok(())
}

/// Deterministically orient retained loading axes, building an invariant basis across tied blocks.
///
/// Consecutive singular values within `tolerance` are treated as one tied eigenspace and
/// oriented by double-Gram-Schmidt coordinate projection before enforcing positive anchor signs.
///
/// # Arguments
///
/// * `axes` - Retained column-major loadings (`p × k`), oriented in place.
/// * `spectrum` - Full singular spectrum of length at least `axes.ncols()`.
/// * `tolerance` - Additive singular-value gap below which consecutive axes count as tied.
/// * `relative_tie_band` - Relative tolerance for anchor index selection inside each column.
///
/// # Errors
///
/// Returns [`Error::Validation`] if `spectrum` is shorter than `axes.ncols()`, or
/// [`Error::Internal`] if a tied subspace fails orthogonalization.
pub fn orient_tied_subspaces(
    axes: &mut DMatrix<f64>,
    spectrum: &[f64],
    tolerance: f64,
    relative_tie_band: f64,
) -> Result<()> {
    if spectrum.len() < axes.ncols() {
        return Err(Error::Validation(
            "singular spectrum shorter than retained PCA loading matrix".into(),
        ));
    }
    let mut first = 0;
    while first < axes.ncols() {
        let mut end = first + 1;
        while end < axes.ncols() && spectrum[end - 1] - spectrum[end] <= tolerance {
            end += 1;
        }
        if end - first > 1 {
            orient_tied_block(axes, first, end, relative_tie_band)?;
        }
        let mut slice = axes.columns_mut(first, end - first);
        for mut column in slice.column_iter_mut() {
            let magnitudes: Vec<f64> = column.iter().map(|v| v.abs()).collect();
            let anchor = pivot_index(&magnitudes, relative_tie_band);
            if column[anchor] < 0.0 {
                column.scale_mut(-1.0);
            }
        }
        first = end;
    }
    Ok(())
}

/// Project one original-unit observation row onto `k` loading axes using two-part centering.
///
/// # Arguments
///
/// * `row` - Finite observation vector of length `p`.
/// * `centers` - Fitted [`TwoPartCenter`] per series (length `p`).
/// * `scales` - Optional positive standard deviation divisors per series (length `p`).
/// * `loadings_rows` - Series-by-component loading rows (`loadings_rows[series][comp]`, `p × k`).
/// * `k` - Number of retained component scores to emit.
///
/// # Errors
///
/// Returns [`Error::Validation`] on shape mismatches or nonfinite inputs, and
/// [`Error::Internal`] on overflow or non-representable centered values.
pub fn project_row_centered(
    row: &[f64],
    centers: &[TwoPartCenter],
    scales: Option<&[f64]>,
    loadings_rows: &[Vec<f64>],
    k: usize,
) -> Result<Vec<f64>> {
    let p = centers.len();
    if row.len() != p
        || loadings_rows.len() != p
        || scales.is_some_and(|s| s.len() != p)
        || loadings_rows.iter().any(|l| l.len() != k)
    {
        return Err(Error::Validation(
            "PCA projection inputs have mismatched dimensions".into(),
        ));
    }
    let mut standardized = Vec::with_capacity(p);
    for i in 0..p {
        let centered = centers[i].center_value(row[i])?;
        let val = if let Some(s) = scales {
            if !s[i].is_finite() || s[i] <= 0.0 {
                return Err(Error::Validation(
                    "PCA scale factors must be positive and finite".into(),
                ));
            }
            centered / s[i]
        } else {
            centered
        };
        if !val.is_finite() {
            return Err(Error::Internal(
                "PCA standardized observation exceeds finite binary64 range".into(),
            ));
        }
        standardized.push(val);
    }
    (0..k)
        .map(|j| {
            neumaier_sum(
                standardized
                    .iter()
                    .zip(loadings_rows)
                    .map(|(&z, axis)| z * axis[j]),
            )
        })
        .collect()
}

/// Reconstruct one original-unit observation row from component scores using two-part centering.
///
/// # Arguments
///
/// * `scores` - Component scores for the observation (length `k`).
/// * `centers` - Fitted [`TwoPartCenter`] per series (length `p`).
/// * `scales` - Optional positive standard deviation multipliers per series (length `p`).
/// * `loadings_rows` - Series-by-component loading rows (`loadings_rows[series][comp]`, `p × k`).
///
/// # Errors
///
/// Returns [`Error::Validation`] on shape mismatches or nonfinite inputs, and
/// [`Error::Internal`] if reconstruction overflows binary64.
pub fn reconstruct_row_centered(
    scores: &[f64],
    centers: &[TwoPartCenter],
    scales: Option<&[f64]>,
    loadings_rows: &[Vec<f64>],
) -> Result<Vec<f64>> {
    let p = centers.len();
    let k = scores.len();
    if loadings_rows.len() != p
        || scales.is_some_and(|s| s.len() != p)
        || scores.iter().any(|s| !s.is_finite())
        || loadings_rows.iter().any(|l| l.len() != k)
    {
        return Err(Error::Validation(
            "PCA reconstruction inputs have mismatched dimensions or nonfinite scores".into(),
        ));
    }
    let mut out = Vec::with_capacity(p);
    for i in 0..p {
        let dot = neumaier_sum(
            loadings_rows[i]
                .iter()
                .zip(scores)
                .map(|(&loading, &score)| loading * score),
        )?;
        let delta = if let Some(s) = scales {
            if !s[i].is_finite() || s[i] <= 0.0 {
                return Err(Error::Validation(
                    "PCA scale factors must be positive and finite".into(),
                ));
            }
            dot * s[i]
        } else {
            dot
        };
        out.push(centers[i].reconstruct_value(delta)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_part_center_round_trips_adjacent_floats_and_large_offsets() {
        let x0 = 0.001_f64;
        let x1 = x0.next_up();
        let cs = CenterScale::fit(&[x0, x1]).expect("fit adjacent floats");
        let center = TwoPartCenter::from_center_scale(&cs).expect("two-part center");
        let c0 = center.center_value(x0).expect("center x0");
        let c1 = center.center_value(x1).expect("center x1");
        assert!(c0 < 0.0 && c1 > 0.0);
        assert_eq!(
            center
                .reconstruct_value(c0)
                .expect("reconstruct x0")
                .to_bits(),
            x0.to_bits()
        );
        assert_eq!(
            center
                .reconstruct_value(c1)
                .expect("reconstruct x1")
                .to_bits(),
            x1.to_bits()
        );

        let y0 = 1.0e16_f64;
        let y1 = y0 + 2.0;
        let cs_big = CenterScale::fit(&[y0, y1]).expect("fit large pair");
        let center_big = TwoPartCenter::from_center_scale(&cs_big).expect("two-part center");
        assert_eq!(center_big.center_value(y0).expect("c y0"), -1.0);
        assert_eq!(center_big.center_value(y1).expect("c y1"), 1.0);
        assert_eq!(center_big.reconstruct_value(-1.0).expect("r y0"), y0);
        assert_eq!(center_big.reconstruct_value(1.0).expect("r y1"), y1);
    }

    #[test]
    fn contrasts_and_unreflection_preserve_centered_energies() {
        let centered = DMatrix::from_row_slice(3, 2, &[-1.0, 2.0, 0.0, -1.0, 1.0, -1.0]);
        let contrasts = centered_contrasts(&centered, 2);
        assert_eq!(contrasts.shape(), (2, 2));
        // Unreflecting canonical unit vectors gives zero-mean unit-norm columns in R^3.
        for col in [vec![1.0, 0.0], vec![0.0, 1.0]] {
            let v = unreflect_left_vector(&col, 3).expect("unreflected");
            let sum: f64 = v.iter().sum();
            let norm_sq: f64 = v.iter().map(|x| x * x).sum();
            assert!(sum.abs() < 1e-14);
            assert!((norm_sq - 1.0).abs() < 1e-14);
        }
    }
}
