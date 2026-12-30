//! Basket projection, hedge application and spread signals.
//!
//! The projection uses all lagged columns to predict the current basket. Weight
//! normalization fixes the arbitrary sign and scale of a fitted direction. Subsequent
//! spread construction preserves the caller's chosen units and orientation.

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

/// Screen pairs by the squared distance between normalized paths.
///
/// Each entry sums squared differences after rebasing each column to one
/// at the first row. Smaller values indicate closer paths over this window.
/// This is a formation statistic. It does not test cointegration.
///
/// # Arguments
///
/// * `x` - Formation panel flattened by date, oldest first, with at least two complete rows
///   of `names.len()` strictly positive finite total-return indices. Include reinvested
///   distributions. Each column is rebased to its own first value, so scales can differ
///   across columns.
/// * `names` - One nonblank security label per column, unique after trimming. Supply at
///   least two. Their order fixes both axes of the distance matrix.
///
/// # Returns
///
/// A symmetric square distance matrix with both axes in `names` order and zero diagonal.
/// Distances are sums over the full formation window, so comparisons should use the same
/// dates.
///
/// # Errors
///
/// Rejects invalid panels, excessive work or unrepresentable distances.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::pair_distances;
///
/// let d = pair_distances(&[100., 50., 102., 52., 101., 53.], &["A".into(), "B".into()])?;
/// assert_eq!(d.len(), 2);
/// assert_eq!(d[0].len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Gatev, Goetzmann and Rouwenhorst (1999). [Pairs Trading: Performance of a Relative Value
///   Arbitrage Rule](https://www.nber.org/papers/w7032). The normalized path distance is the
///   formation screen.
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

/// Align rows 0 through n−2 as predictors of rows 1 through n−1. Keep the
/// response scales for translating directions back to the original leg units.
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
/// Box–Tiao criterion.
///
/// Minimize the in-sample R² of the basket on all lagged legs and an
/// intercept. The predictor is a VAR(1).
/// This dense direction neither enforces neutrality nor establishes stationarity.
///
/// # Arguments
///
/// * `x` - Chronological row-major panel of finite, equally spaced training levels. For `k`
///   securities supply at least `2k + 2` complete rows and keep each column in fixed units.
///   Both the current and lagged blocks must have full rank after centering. Interpret
///   fitted predictability on stationary inputs.
/// * `names` - At least two nonblank security labels, unique after trimming. Their order
///   defines the row width of `x` and the order of the returned hedge weights.
///
/// # Returns
///
/// One signed multiplier per input column in original level units. The first largest
/// absolute coefficient is normalized to +1. Use the entire vector with
/// [`crate::basket_spread()`].
///
/// # Errors
///
/// Rejects incomplete data, rank loss, a tied minimum, excessive work and
/// numerically unresolved coefficients.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{basket_spread, least_predictable_basket};
///
/// let levels = [1., 2., 2., 4., 3., 5., 5., 2., 2., 7., 6., 8., 9., 2., 4., 8.];
/// let weights = least_predictable_basket(&levels, &["A".into(), "B".into()])?;
/// let later = basket_spread(&[3., 9., 7., 3.], &weights)?;
/// assert_eq!(later.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Cuturi and d’Aspremont (2013). [Mean Reversion with a Variance
///   Threshold](https://proceedings.mlr.press/v28/cuturi13.html). Uses the predictability
///   criterion here without a variance floor.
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
/// * `data` - One or more chronological rows of finite aligned levels, flattened by row with
///   exactly `weights.len()` columns. Preserve the column order and units used to fit or
///   specify the hedge.
/// * `weights` - Fixed signed multipliers for at least two legs. Supply one finite value per
///   column with at least one nonzero entry. A positive multiplier buys the leg for a long
///   spread. The same multipliers apply to every row without normalization.
///
/// # Returns
///
/// One signed spread level per input row in chronological order. The result includes no
/// intercept, financing or transaction costs.
///
/// # Errors
///
/// Rejects an incomplete panel, invalid weights or numerical overflow.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::basket_spread;
///
/// // One row per date, with issuer and hedge index in that order.
/// let spread = basket_spread(&[103., 50., 108., 52.], &[1., -2.])?;
/// assert_eq!(spread, [3., 4.]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Cuturi and d’Aspremont (2013). [Mean Reversion with a Variance
///   Threshold](https://proceedings.mlr.press/v28/cuturi13.html). The linear spread
///   construction applies to any fixed direction, including weights supplied without
///   optimization.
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
/// * `training` - Historical spread levels used to fit the reference mean and population
///   standard deviation. Supply finite values with positive dispersion. The variance divisor
///   is the full training count.
/// * `holdout` - One or more subsequent finite levels, oldest first, using the training
///   hedge and units. Each receives a score without updating the reference moments.
///
/// # Returns
///
/// One dimensionless Z-score per holdout level. All scores use the same training mean and
/// population standard deviation.
///
/// # Errors
///
/// Rejects empty windows, nonfinite levels, constant training data and overflow.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{basket_spread, spread_scores, band_positions};
///
/// let weights = [1., -1.];
/// let training = basket_spread(&[11., 10., 9., 10., 12., 11., 10., 11.], &weights)?;
/// let held_out = basket_spread(&[10., 10., 12., 10., 11., 11.], &weights)?;
/// let scores = spread_scores(&training, &held_out)?;
/// let targets = band_positions(&scores, 2., 0.5)?;
/// assert_eq!(targets, [0, -1, 0]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Gatev, Goetzmann and Rouwenhorst (1999). [Pairs Trading: Performance of a Relative Value
///   Arbitrage Rule](https://www.nber.org/papers/w7032). Formation-period dispersion motivates
///   this scale. Here both mean and population variance are frozen.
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
/// * `y` - Chronological series of finite, consecutive spread levels in a fixed hedge
///   convention. The first `window` levels provide history only. Every trailing reference
///   window must have positive dispersion.
/// * `window` - Number of prior levels used for each population mean and standard deviation,
///   from two through `y.len() - 1`. The observation being scored is excluded from its own
///   window.
///
/// # Returns
///
/// A vector of `y.len() - window` dimensionless Z-scores. Entry zero scores the observation
/// at zero-based index `window` against the preceding levels.
///
/// # Errors
///
/// Rejects invalid windows, any constant history window, nonfinite data,
/// excessive work and unrepresentable results.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::rolling_spread_scores;
///
/// let scores = rolling_spread_scores(&[1., 3., 5., 4., 6.], 2)?;
/// assert_eq!(scores.len(), 3); // The first two levels initialize the first window.
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Gatev, Goetzmann and Rouwenhorst (1999). [Pairs Trading: Performance of a Relative Value
///   Arbitrage Rule](https://www.nber.org/papers/w7032). The formation-window convention
///   provides context. This rolling variant updates the reference sample before each
///   observation.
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
/// Start flat. While flat, enter short when the previous score was below
/// `+entry` and the new score reaches or exceeds it. Enter long when the
/// previous score was above `−entry` and the new score reaches or falls below
/// it. Only the crossed threshold matters, so a jump from −3 to +2 with an
/// entry threshold of 2 qualifies for a short target.
///
/// While holding, exit a long at or above `−exit` and a short at or below
/// `+exit`. A jump across both bands closes an open position without reversing
/// on that row. There is no forced final close. Targets become known after
/// observing each score and imply no fill.
///
/// # Arguments
///
/// * `scores` - Nonempty chronological series of finite spread Z-scores, with larger scores
///   indicating a higher spread in the chosen hedge orientation. The first reading sets the
///   crossing baseline and always produces a flat target.
/// * `entry` - Finite positive outer distance from zero, in standard deviations. While flat,
///   crossing the positive boundary opens a short target and crossing the negative boundary
///   opens a long target.
/// * `exit` - Inner distance from zero, in standard deviations, finite and in `[0, entry)`.
///   A value of zero requires reaching or crossing the mean to close. Positive values allow
///   an earlier exit on reversion.
///
/// # Returns
///
/// One direction per score, starting with zero. A value of +1 means long the supplied
/// spread, −1 means short and zero means flat. Repeated values retain the same target.
///
/// # Errors
///
/// Rejects nonfinite values, missing scores and invalid threshold ordering.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::band_positions;
///
/// // The first jump starts flat. The next jump starts short and can only close.
/// let targets = band_positions(&[-3., 2., -3., -3.], 2., 0.5)?;
/// assert_eq!(targets, [0, -1, 0, 0]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Gatev, Goetzmann and Rouwenhorst (1999). [Pairs Trading: Performance of a Relative Value
///   Arbitrage Rule](https://www.nber.org/papers/w7032). The relative-value rule motivates the
///   signal. Here the crossing and exit thresholds are configurable and the output contains
///   only targets.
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
