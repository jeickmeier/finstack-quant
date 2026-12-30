//! Basket projection, hedge application and spread signals.

use crate::{
    check_finite, check_names, check_work, check_workspace,
    checks::map_core_numeric,
    cointegration::decompose,
    scale::{midpoint_power_of_two_scale, scaled_levels},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::BoundedSvd,
        stats::CenterScale,
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::DMatrix;

pub(super) fn dimensions(x: &[f64], names: &[String]) -> Result<(usize, usize)> {
    let k = names.len();
    if k < 2 || !x.len().is_multiple_of(k) || x.len() / k < 2 {
        return Err(Error::Validation(
            "Formation requires at least two complete rows and two securities".into(),
        ));
    }
    check_names(names, false)?;
    check_finite(x)?;
    Ok((x.len() / k, k))
}

/// Screen pairs by [Gatev et al.](https://www.nber.org/papers/w7032) normalized path distance.
///
/// Returns a symmetric square matrix in column order, with zero diagonal.
/// Each entry sums squared differences after rebasing each column to one
/// at the first row. Smaller values indicate closer paths over this window.
/// This is a formation statistic. It does not test cointegration.
///
/// # Arguments
///
/// * `x` - At least two aligned chronological formation rows, flattened row
///   first. Use strictly positive finite total-return indices in consistent
///   units per column, including reinvested distributions.
/// * `names` - Distinct nonempty column labels for at least two securities.
///
/// # Errors
///
/// Rejects invalid panels, excessive work or unrepresentable distances.
pub fn pair_distances(x: &[f64], names: &[String]) -> Result<Vec<Vec<f64>>> {
    let (_, k) = dimensions(x, names)?;
    check_workspace(x.len().saturating_add(k.saturating_mul(k + 3)))?;
    check_work(x.len().saturating_mul(k), "Pair distances")?;
    if x.iter().any(|v| *v <= 0.) {
        return Err(Error::Validation(
            "Pair distances require strictly positive indices".into(),
        ));
    }
    let mut paths = Vec::with_capacity(x.len());
    for row in x.chunks_exact(k) {
        for (level, base) in row.iter().zip(&x[..k]) {
            let ratio = level / base;
            if !ratio.is_finite() || ratio == 0. {
                return Err(Error::Computation(
                    "Unrepresentable normalized index".into(),
                ));
            }
            paths.push(ratio);
        }
    }
    let mut result = vec![vec![0.; k]; k];
    for i in 0..k {
        for j in 0..i {
            let mut different = false;
            let distance = neumaier_sum(paths.chunks_exact(k).map(|row| {
                let d = row[i] - row[j];
                different |= d != 0.;
                d * d
            }))
            .map_err(|e| map_core_numeric("Pair distance", e))?;
            if distance == 0. && different {
                return Err(Error::Computation("Pair distance underflow".into()));
            }
            result[i][j] = distance;
            result[j][i] = distance;
        }
    }
    Ok(result)
}

pub(super) struct BasketProjection {
    pub(super) lag: BoundedSvd,
    pub(super) response: BoundedSvd,
    pub(super) scales: Vec<(f64, f64)>,
    pub(super) model: BoundedSvd,
}

pub(super) fn project_basket(x: &[f64], names: &[String]) -> Result<BasketProjection> {
    let (rows, k) = dimensions(x, names)?;
    let n = rows - 1;
    if n <= 2 * k {
        return Err(Error::Validation(
            "Basket needs at least 2k + 2 formation rows".into(),
        ));
    }
    check_workspace(x.len().saturating_mul(16))?;
    check_work(
        x.len().saturating_mul(k).saturating_mul(4),
        "Basket projection",
    )?;
    // Center the lag and response blocks separately for the intercept.
    let block = |data: &[f64]| {
        let mut matrix = DMatrix::from_row_slice(n, k, data);
        let mut scales = Vec::with_capacity(k);
        for mut col in matrix.column_iter_mut() {
            let (levels, scale) = scaled_levels(col.as_slice())?;
            let cs = CenterScale::fit(&levels)?;
            for (v, level) in col.iter_mut().zip(levels) {
                *v = cs.centered(level)?;
            }
            let norm = col.norm();
            if norm == 0. {
                return Err(Error::Validation("Constant basket leg".into()));
            }
            col /= norm;
            scales.push((scale, norm));
        }
        let svd = decompose(matrix, true).map_err(|err| match err {
            Error::Validation(_) => Error::Validation(
                "Basket requires full rank in both lag and response blocks".into(),
            ),
            _ => err,
        })?;
        Ok::<_, Error>((svd, scales))
    };
    let (lag, _) = block(&x[..n * k])?;
    let (response, scales) = block(&x[k..])?;
    let missing = || Error::Computation("Missing basket singular vectors".into());
    // Canonical correlations are the square roots of fitted variance shares.
    let cross = lag
        .u()
        .ok_or_else(missing)?
        .tr_mul(response.u().ok_or_else(missing)?);
    let model = decompose(cross, false)?;
    Ok(BasketProjection {
        lag,
        response,
        scales,
        model,
    })
}

/// Fit the least predictable unconstrained basket using the
/// [Box–Tiao criterion](https://proceedings.mlr.press/v28/cuturi13.pdf).
///
/// Minimize the in-sample R² of the basket on all lagged legs and an
/// intercept. The predictor is a VAR(1). Returns weights in original column
/// units with the first largest absolute coefficient normalized to +1.
/// This dense direction neither enforces neutrality nor establishes stationarity.
///
/// # Arguments
///
/// * `x` - Finite consecutive equally spaced training levels, oldest first,
///   flattened by row. Use at least 2k + 2 rows for k columns, with consistent
///   units per leg. Interpret predictability on stationary inputs.
/// * `names` - Distinct nonempty labels in column order, at least two.
///
/// # Errors
///
/// Rejects incomplete data, rank loss, a tied minimum, excessive work and
/// numerically unresolved coefficients.
pub fn least_predictable_basket(x: &[f64], names: &[String]) -> Result<Vec<f64>> {
    let BasketProjection {
        response,
        scales,
        model,
        ..
    } = project_basket(x, names)?;
    direction(&response, &model, &scales, x.len() / names.len() - 1)
}

pub(super) fn direction(
    response: &BoundedSvd,
    model: &BoundedSvd,
    scales: &[(f64, f64)],
    n: usize,
) -> Result<Vec<f64>> {
    let k = scales.len();
    let missing = || Error::Computation("Missing basket singular vectors".into());
    let s = model.singular_values();
    if s[k - 2] - s[k - 1] <= 16. * f64::EPSILON * n as f64 {
        return Err(Error::Validation(
            "Minimum predictability direction is unidentified".into(),
        ));
    }
    let mut axis = model.v_t().ok_or_else(missing)?.row(k - 1).into_owned();
    for (v, sigma) in axis.iter_mut().zip(response.singular_values()) {
        *v /= sigma;
    }
    let raw = axis * response.v_t().ok_or_else(missing)?;
    let reference = midpoint_power_of_two_scale(&scales.iter().map(|v| v.0).collect::<Vec<_>>())?;
    let mut weights: Vec<_> = raw
        .iter()
        .zip(scales.iter().copied())
        .map(|(v, (scale, norm))| v / norm / (scale / reference))
        .collect();
    let pivot = weights
        .iter()
        .copied()
        .fold(0.0_f64, |a, b| if a.abs() >= b.abs() { a } else { b });
    for (v, original) in weights.iter_mut().zip(raw.iter()) {
        *v /= pivot;
        if !v.is_finite() || (*v == 0. && *original != 0.) {
            return Err(Error::Computation("Unrepresentable basket weights".into()));
        }
    }
    Ok(weights)
}

/// Apply a fixed linear hedge to each row without fitting a model.
///
/// # Arguments
///
/// * `data` - One or more finite chronological rows of aligned leg levels,
///   flattened by row, in the units assumed by the weights.
/// * `weights` - Two or more finite signed multipliers in column order, at
///   least one nonzero. Positive buys the leg for a long spread. No rescaling.
///
/// # Errors
///
/// Rejects an incomplete panel, invalid weights or numerical overflow.
pub fn basket_spread(data: &[f64], weights: &[f64]) -> Result<Vec<f64>> {
    let k = weights.len();
    if k < 2 || data.is_empty() || !data.len().is_multiple_of(k) || weights.iter().all(|w| *w == 0.)
    {
        return Err(Error::Validation(
            "Basket needs complete rows and a nonzero hedge of at least two legs".into(),
        ));
    }
    check_workspace(data.len() / k)?;
    check_work(data.len(), "Basket spread")?;
    check_finite(weights)?;
    check_finite(data)?;
    data.chunks_exact(k)
        .map(|row| scaled_dot(weights, row).map_err(|e| map_core_numeric("Basket spread", e)))
        .collect()
}

pub(crate) fn spread_scale(training: &[f64]) -> Result<CenterScale> {
    let cs = CenterScale::fit(training)?;
    if cs.population_std_scaled().is_none_or(|s| s == 0.) {
        return Err(Error::Validation(
            "Spread has no training dispersion".into(),
        ));
    }
    Ok(cs)
}

pub(crate) fn score(cs: &CenterScale, level: f64) -> Result<f64> {
    cs.standardize_population(level)
        .map_err(|e| map_core_numeric("Spread score", e))?
        .ok_or_else(|| Error::Computation("Unrepresentable spread Z-score".into()))
}

/// Standardize later levels with frozen training moments, including a single new observation.
///
/// # Arguments
///
/// * `training` - Finite, nonconstant historical spread levels. The variance
///   divisor is the full training count.
/// * `holdout` - One or more later finite spread levels in the same units and
///   hedge convention, oldest first. Returns one dimensionless Z-score per row.
///
/// # Errors
///
/// Rejects empty windows, nonfinite levels, constant training data and overflow.
pub fn spread_scores(training: &[f64], holdout: &[f64]) -> Result<Vec<f64>> {
    if holdout.is_empty() {
        return Err(Error::Validation("Missing holdout spread".into()));
    }
    check_workspace(holdout.len())?;
    check_finite(training)?;
    check_finite(holdout)?;
    let cs = spread_scale(training)?;
    holdout.iter().map(|&v| score(&cs, v)).collect()
}

/// Score each spread against only the preceding window of observations.
///
/// # Arguments
///
/// * `y` - Finite consecutive spread levels in fixed units, oldest first.
/// * `window` - Number of prior observations for each population mean and
///   standard deviation, from two to one less than the series length.
///   Output starts at zero-based row `window`.
///
/// # Errors
///
/// Rejects invalid windows, any constant history window, nonfinite data,
/// excessive work and unrepresentable results.
pub fn rolling_spread_scores(y: &[f64], window: usize) -> Result<Vec<f64>> {
    if window < 2 || window >= y.len() {
        return Err(Error::Validation(
            "Spread window must be at least two and shorter than the series".into(),
        ));
    }
    check_workspace(y.len() - window)?;
    check_work(
        (y.len() - window).saturating_mul(window),
        "Rolling spread scores",
    )?;
    check_finite(y)?;
    y.windows(window + 1)
        .map(|w| score(&spread_scale(&w[..window])?, w[window]))
        .collect()
}

/// Generate contrarian spread targets on outward threshold crossings.
///
/// Start flat. Enter short at an upward crossing of +entry, long at a downward
/// crossing of −entry. Touching the threshold counts from strictly inside.
/// Exit a long at or above −exit and a short at or below +exit. A jump across
/// both bands closes an open trade without reversing on that row. No forced
/// final close. Targets are known after observing each score and imply no fill.
///
/// # Arguments
///
/// * `scores` - Nonempty finite chronological Z-scores. The first establishes
///   the previous reading. Returns one direction per score, +1 long the
///   supplied basket, −1 short or 0 flat.
/// * `entry` - Positive finite outer threshold in standard deviations.
/// * `exit` - Finite inner threshold in standard deviations, in [0, entry).
///
/// # Errors
///
/// Rejects nonfinite values, missing scores and invalid threshold ordering.
pub fn band_positions(scores: &[f64], entry: f64, exit: f64) -> Result<Vec<i8>> {
    if scores.is_empty() || !entry.is_finite() || !(0.0..entry).contains(&exit) {
        return Err(Error::Validation(
            "Band positions require scores and finite 0 <= exit < entry".into(),
        ));
    }
    check_workspace(scores.len())?;
    check_finite(scores)?;
    let mut positions = Vec::with_capacity(scores.len());
    let mut position = 0;
    positions.push(position);
    for pair in scores.windows(2) {
        let (prev, z) = (pair[0], pair[1]);
        position = match position {
            1 if z >= -exit => 0,
            -1 if z <= exit => 0,
            0 if prev < entry && z >= entry => -1,
            0 if prev > -entry && z <= -entry => 1,
            _ => position,
        };
        positions.push(position);
    }
    Ok(positions)
}
