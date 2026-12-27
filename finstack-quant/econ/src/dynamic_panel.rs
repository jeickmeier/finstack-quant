//! [Arellano–Bond](https://doi.org/10.2307/2297968) difference GMM with
//! issuer-level moments and the [Windmeijer](https://doi.org/10.1016/j.jeconom.2004.02.005)
//! two-step correction. The lagged outcome is predetermined and controls
//! are strictly exogenous. Consistency requires serially uncorrelated level
//! innovations and independent entities.

use crate::{
    check_names, check_workspace, checks::map_core_numeric, panel::sorted_rows,
    regression::linear::negligible_residual,
};
use finstack_quant_core::{
    Error, ErrorKind, Result,
    math::{
        linalg::{BoundedSvd, RankCutoff, SvdOptions, rows_of, whitened_derivative_solve},
        special_functions::{chi_squared_survival, norm_cdf},
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::ops::{Range, SubAssign};

/// One lagged dependent variable and contemporaneous strictly exogenous controls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DynamicPanelSpec {
    /// Issuer identifiers, one per level observation, in any input order.
    pub entities: Vec<i32>,
    /// Integer calendar periods, unique within each issuer. Gaps start new runs.
    pub periods: Vec<i32>,
    /// Finite outcome levels, one per entity and period in consistent units.
    pub y: Vec<f64>,
    /// Strictly exogenous control names in column order, excluding the lag and intercept.
    pub names: Vec<String>,
    /// Finite control levels, flat by row. Use an empty array for no controls.
    pub x: Vec<f64>,
    /// First instrument lag in periods, at least two. Every equation needs this much history.
    pub min_lag: usize,
    /// Last instrument lag, inclusive. One instrument column per lag across all dates.
    pub max_lag: usize,
    /// Update the weight with one-step issuer moment products and correct the covariance.
    pub two_step: bool,
}

/// Arellano–Bond serial dependence test on fitted first-difference residuals.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SerialMomentTest {
    /// Number of within-issuer residual pairs separated by the requested number of periods.
    pub pairs: usize,
    /// Signed normal statistic for zero autocorrelation.
    pub statistic: Option<f64>,
    /// Asymptotic two-sided normal probability.
    pub p_value: Option<f64>,
    /// Why the moment could not be tested, if applicable.
    pub unavailable: Option<String>,
}

/// Difference GMM estimates and serial-correlation and overidentification diagnostics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DynamicPanelFit {
    /// Lagged outcome first, then contemporaneous controls.
    pub names: Vec<String>,
    /// Instruments in order, first lagged levels then differenced controls.
    pub instruments: Vec<String>,
    /// Count of available observations per instrument, including observed zeros.
    pub instrument_rows: Vec<usize>,
    /// Zero-based source indices of retained equation dates, sorted by entity and period.
    pub rows: Vec<usize>,
    /// Number of distinct issuers contributing moments.
    pub entities: usize,
    /// Whether the efficient second step and Windmeijer correction were used.
    pub two_step: bool,
    /// Level equation slopes in original outcome units per input unit.
    pub coefficients: Vec<f64>,
    /// Raw issuer-robust covariance in coefficient order, even for unsupported terms.
    pub covariance: Vec<Vec<f64>>,
    /// Robust standard errors. Null for unresolved variance or a slope
    /// unidentified after deleting a single issuer.
    pub std_errors: Vec<Option<f64>>,
    /// Why one or more standard errors are unavailable.
    pub uncertainty_unavailable: Option<String>,
    /// Observed minus fitted first differences in retained row order.
    pub residuals: Vec<f64>,
    /// First-order serial correlation, normally expected after differencing.
    pub ar1: SerialMomentTest,
    /// Second-order serial correlation, which can invalidate lagged instruments.
    pub ar2: SerialMomentTest,
    /// Efficient quadratic form of summed issuer moments for overidentified two-step fits.
    pub hansen_j: Option<f64>,
    /// Instrument count minus parameter count.
    pub df: usize,
    /// Upper-tail chi-square probability for Hansen's test.
    pub p_value: Option<f64>,
    /// Reason for withholding the overidentification test.
    pub unavailable: Option<String>,
}

struct Equations {
    y: DVector<f64>,
    x: DMatrix<f64>,
    z: DMatrix<f64>,
    rows: Vec<usize>,
    groups: Vec<Range<usize>>,
    periods: Vec<i32>,
    support: Vec<usize>,
}

fn invalid(message: &str) -> Error {
    Error::Validation(format!("Dynamic panel: {message}"))
}

fn equations(s: &DynamicPanelSpec) -> Result<Equations> {
    let n = s.y.len();
    if n != s.entities.len()
        || n.checked_mul(s.names.len()) != Some(s.x.len())
        || s.min_lag < 2
        || s.min_lag > s.max_lag
        || s.max_lag >= n
        || s.x.iter().chain(&s.y).any(|v| !v.is_finite())
    {
        return Err(invalid(
            "expected aligned finite levels and 2 <= min_lag <= max_lag < rows",
        ));
    }
    let lags = s.max_lag - s.min_lag + 1;
    let q = lags + s.names.len();
    check_workspace(n.saturating_mul(24).saturating_mul(q.saturating_add(1)))?;
    let order = sorted_rows(&s.entities, &s.periods)?;
    let mut runs = Vec::new();
    // Store the number of available consecutive lags for each usable date.
    let mut history = 0;
    for (i, &r) in order.iter().enumerate() {
        if i > 0
            && s.entities[r] == s.entities[order[i - 1]]
            && s.periods[r].checked_sub(s.periods[order[i - 1]]) == Some(1)
        {
            history += 1;
        } else {
            history = 0;
        }
        if history >= s.min_lag {
            runs.push((i, history));
        }
    }
    let rows: Vec<_> = runs.iter().map(|&(i, _)| order[i]).collect();
    let periods = rows.iter().map(|&r| s.periods[r]).collect();
    let mut groups = Vec::new();
    let mut start = 0;
    for chunk in rows.chunk_by(|&a, &b| s.entities[a] == s.entities[b]) {
        groups.push(start..start + chunk.len());
        start += chunk.len();
    }
    if groups.len() <= q {
        return Err(invalid("need more retained issuers than instruments"));
    }
    let m = rows.len();
    let mut y = DVector::zeros(m);
    let mut x = DMatrix::zeros(m, s.names.len() + 1);
    let mut z = DMatrix::zeros(m, q);
    let mut support = vec![0; q];
    for (r, &(i, available)) in runs.iter().enumerate() {
        let (t, p) = (order[i], order[i - 1]);
        y[r] = s.y[t] - s.y[p];
        x[(r, 0)] = s.y[p] - s.y[order[i - 2]];
        for h in s.min_lag..=available.min(s.max_lag) {
            z[(r, h - s.min_lag)] = s.y[order[i - h]];
            support[h - s.min_lag] += 1;
        }
        for j in 0..s.names.len() {
            let dx = s.x[t * s.names.len() + j] - s.x[p * s.names.len() + j];
            x[(r, j + 1)] = dx;
            z[(r, lags + j)] = dx;
            support[lags + j] += 1;
        }
    }
    if support.contains(&0) {
        return Err(invalid(
            "requested instrument lag has no consecutive history",
        ));
    }
    Ok(Equations {
        y,
        x,
        z,
        rows,
        groups,
        periods,
        support,
    })
}

impl Equations {
    // H = DD' for a row-selected first-difference operator D. Gaps break
    // the -1 off-diagonal, even when both runs belong to the same issuer.
    fn first_weight(&self) -> DMatrix<f64> {
        let mut hz = &self.z * 2.;
        for g in &self.groups {
            for i in g.start + 1..g.end {
                if self.periods[i].checked_sub(self.periods[i - 1]) == Some(1) {
                    hz.row_mut(i).sub_assign(self.z.row(i - 1));
                    hz.row_mut(i - 1).sub_assign(self.z.row(i));
                }
            }
        }
        self.z.tr_mul(&hz)
    }

    fn moments(&self, errors: &DVector<f64>) -> DMatrix<f64> {
        let mut g = DMatrix::zeros(self.z.ncols(), self.groups.len());
        for (i, r) in self.groups.iter().enumerate() {
            let zi = self.z.rows(r.start, r.len());
            g.column_mut(i)
                .copy_from(&zi.tr_mul(&errors.rows(r.start, r.len())));
        }
        g
    }

    // Differentiate the optimal coefficient map with respect to the
    // first-step coefficients through S = sum(g_i g_i'). Column j uses
    // -dS/db_j = sum(H_ij g_i' + g_i H_ij'), where H_i = Z_i' X_i.
    fn correction(&self, first: &DMatrix<f64>, weighted: &DVector<f64>) -> DMatrix<f64> {
        let mut d = DMatrix::zeros(self.z.ncols(), self.x.ncols());
        for (i, r) in self.groups.iter().enumerate() {
            let h = self
                .z
                .rows(r.start, r.len())
                .tr_mul(&self.x.rows(r.start, r.len()));
            let g = first.column(i);
            d += &h * g.dot(weighted) + g * (weighted.transpose() * h);
        }
        d
    }
}

fn rank_tolerance(w: &DMatrix<f64>, leading: f64) -> f64 {
    8. * f64::EPSILON * w.nrows() as f64 * leading.max(w.amax())
}

// Whiten moments, then solve a tall system without forming X'Z W Z'X.
fn weight_map(s: DMatrix<f64>, zx: &DMatrix<f64>) -> Result<(DMatrix<f64>, DMatrix<f64>)> {
    let q = s.nrows();
    let scale = s.amax();
    let l = s
        .cholesky()
        .ok_or_else(|| invalid("singular moment covariance"))?
        .l();
    if l.diagonal()
        .iter()
        .any(|v| !v.is_finite() || v * v <= 8. * f64::EPSILON * q as f64 * scale)
    {
        return Err(invalid("unresolved moment covariance"));
    }
    let w = l
        .solve_lower_triangular(&DMatrix::identity(q, q))
        .ok_or_else(|| invalid("invalid weight"))?;
    let map = whitened_derivative_solve(&w * zx, &w, 8.0, w.nrows(), w.amax()).map_err(|err| {
        if err.kind() == ErrorKind::Validation {
            invalid("instruments do not identify every slope")
        } else {
            err
        }
    })?;
    Ok((map, w))
}

// Rank using the original units of the scaled, whitened moment system.
// A coefficient remains estimable iff its column adds rank. The original
// weight is an invertible change of basis.
fn deletion_support(
    data: &Equations,
    zx: &DMatrix<f64>,
    w: &DMatrix<f64>,
    first_scores: Option<&DMatrix<f64>>,
    supported: &mut [bool],
) -> Result<()> {
    for (i, group) in data.groups.iter().enumerate() {
        let zi = data.z.rows(group.start, group.len());
        let xi = data.x.rows(group.start, group.len());
        let mut jacobian = w * (zx - zi.tr_mul(&xi));
        // For step one, Z' H Z and Z' X lose the same instrument
        // directions since H is positive definite. Step two's retained
        // first-step score covariance in whitened coordinates is I - u u'.
        // If issuer i alone supports u, discard that moment direction.
        if let Some(scores) = first_scores {
            let u = w * scores.column(i);
            let leverage = u.norm_squared();
            if 1. - leverage <= 8. * f64::EPSILON * w.nrows() as f64 {
                jacobian -= &u * (u.transpose() * &jacobian / leverage);
            }
        }
        let singular =
            |a| BoundedSvd::compute(a, SvdOptions::singular_values_only(f64::EPSILON, false));
        let svd = singular(jacobian.clone())?;
        let policy = RankCutoff::RowsEps {
            factor: 8.0,
            floor: w.amax(),
        };
        let rank = svd.rank(policy);
        // Only rank-deficient deletions need individual column checks.
        if rank < jacobian.ncols() {
            let tolerance =
                rank_tolerance(w, svd.singular_values().first().copied().unwrap_or(0.0));
            for (j, ok) in supported.iter_mut().enumerate() {
                if *ok {
                    let deleted = singular(jacobian.clone().remove_column(j))?;
                    let deleted_rank = deleted
                        .singular_values()
                        .iter()
                        .filter(|&&s| s > tolerance)
                        .count();
                    *ok = rank > 0 && deleted_rank < rank;
                }
            }
        }
    }
    Ok(())
}

fn serial_test(
    data: &Equations,
    errors: &DVector<f64>,
    influence: &DMatrix<f64>,
    covariance: &DMatrix<f64>,
    lag: usize,
) -> Result<SerialMomentTest> {
    let lag_i32 =
        i32::try_from(lag).map_err(|_| invalid("serial correlation lag exceeds i32 range"))?;
    let mut result = SerialMomentTest {
        pairs: 0,
        statistic: None,
        p_value: None,
        unavailable: None,
    };
    let map_sum = |err| map_core_numeric("Serial moment sum overflowed", err);
    let mut scores = DVector::zeros(data.groups.len());
    let mut derivative_acc = vec![NeumaierAccumulator::new(); data.x.ncols()];
    let mut contributing = 0;
    for (i, r) in data.groups.iter().enumerate() {
        let before = result.pairs;
        let mut score_acc = NeumaierAccumulator::new();
        for t in r.start + lag..r.end {
            if data.periods[t].checked_sub(data.periods[t - lag]) == Some(lag_i32) {
                score_acc
                    .add(errors[t] * errors[t - lag])
                    .map_err(map_sum)?;
                for (acc, &x_val) in derivative_acc.iter_mut().zip(data.x.row(t).iter()) {
                    acc.add(x_val * errors[t - lag]).map_err(map_sum)?;
                }
                result.pairs += 1;
            }
        }
        scores[i] = score_acc.get_total().map_err(map_sum)?;
        contributing += usize::from(before < result.pairs);
    }
    let derivative = DVector::from_vec(
        derivative_acc
            .into_iter()
            .map(|acc| acc.get_total().map_err(map_sum))
            .collect::<Result<Vec<_>>>()?,
    );
    // Arellano–Bond (1991), section 3. Include estimation effects, using the selected
    // step's robust coefficient covariance in the final quadratic term.
    let base = scores.norm_squared();
    let cross = 2. * derivative.dot(&(influence * &scores));
    let extra = derivative.dot(&(covariance * &derivative));
    let variance = base - cross + extra;
    if contributing < 2 {
        result.unavailable = Some("Need residual pairs from at least two issuers".into());
    } else if negligible_residual(errors.as_slice(), data.y.as_slice(), false) {
        result.unavailable = Some("Negligible residual variation".into());
    } else if !variance.is_finite() || variance <= 8. * f64::EPSILON * (base + cross.abs() + extra)
    {
        result.unavailable = Some("Serial moment variance is unresolved".into());
    } else {
        let z = neumaier_sum(scores.iter().copied()).map_err(map_sum)? / variance.sqrt();
        if !z.is_finite() {
            return Err(Error::Computation("Serial test arithmetic overflow".into()));
        }
        result.statistic = Some(z);
        result.p_value = Some(2. * norm_cdf(-z.abs())?);
    }
    Ok(result)
}

fn scale_columns(matrix: &mut DMatrix<f64>) -> Result<Vec<f64>> {
    let mut scales = Vec::new();
    for mut col in matrix.column_iter_mut() {
        let scale = col.amax();
        if scale == 0. || !scale.is_finite() {
            return Err(invalid("zero or unrepresentable design column"));
        }
        scales.push(scale);
        col.unscale_mut(scale);
    }
    Ok(scales)
}

fn moment_bounds(data: &Equations, residuals: &DVector<f64>, tol: f64) -> DMatrix<f64> {
    let mut bounds = DMatrix::zeros(data.z.ncols(), data.groups.len());
    for (i, r) in data.groups.iter().enumerate() {
        let relative = 8.0 * f64::EPSILON * r.len() as f64;
        for q in 0..data.z.ncols() {
            let mut bound = 0.0;
            for t in r.start..r.end {
                let z = data.z[(t, q)].abs();
                bound += z * (tol + relative * residuals[t].abs());
            }
            bounds[(q, i)] = bound;
        }
    }
    bounds
}

fn product_bounds(a: &DMatrix<f64>, m: &DMatrix<f64>, m_bound: &DMatrix<f64>) -> DMatrix<f64> {
    let relative = 8.0 * f64::EPSILON * a.ncols() as f64;
    let mut bounds = DMatrix::zeros(a.nrows(), m.ncols());
    for j in 0..a.nrows() {
        for i in 0..m.ncols() {
            let mut bound = 0.0;
            for l in 0..a.ncols() {
                bound += a[(j, l)].abs() * (m_bound[(l, i)] + relative * m[(l, i)].abs());
            }
            bounds[(j, i)] = bound;
        }
    }
    bounds
}

/// Estimate a first-order autoregressive panel by collapsed difference GMM.
///
/// Each issuer contributes a single vector of moments. First differences
/// remove issuer intercepts. Missing dates restart instrument history.
/// Earlier equations have zero entries for unavailable deeper instruments.
/// The one-step weight uses the inverse of the moment covariance under
/// homoskedastic independent level errors. Both steps use issuer-robust
/// uncertainty. Serial tests use the selected fit's differenced residuals.
/// Withhold a slope's standard error if deleting an issuer removes its
/// identification. The corrected two-step fit checks both moment systems
/// at the fitted first-step scores. Raw covariance remains diagnostic.
///
/// # Arguments
///
/// * `spec` - Aligned issuer and period codes, outcome and strictly exogenous
///   control levels, inclusive instrument lags and choice of one or two steps.
///   Supply one row per observed issuer-period in consistent original units.
///
/// # Errors
///
/// Rejects duplicate keys, nonfinite inputs, unsupported lag windows, too
/// many instruments for the issuer count, and singular or unidentified fits.
pub fn dynamic_panel(spec: &DynamicPanelSpec) -> Result<DynamicPanelFit> {
    let mut data = equations(spec)?;
    let mut names = vec!["lag_y".into()];
    names.extend(spec.names.iter().cloned());
    check_names(&names, false)?;
    let mut instruments: Vec<_> = (spec.min_lag..=spec.max_lag)
        .map(|h| format!("level_y_{h}"))
        .collect();
    instruments.extend(spec.names.iter().map(|s| format!("difference_{s}")));
    let scales = scale_columns(&mut data.x)?;
    scale_columns(&mut data.z)?;
    let scale = data.y.amax();
    if scale == 0. || !scale.is_finite() {
        return Err(invalid("differenced outcome has no finite variation"));
    }
    data.y.unscale_mut(scale);
    let zx = data.z.tr_mul(&data.x);
    let zy = data.z.tr_mul(&data.y);
    let (map, initial_weight) = weight_map(data.first_weight(), &zx)?;
    let mut supported = vec![true; names.len()];
    deletion_support(&data, &zx, &initial_weight, None, &mut supported)?;
    let mut beta = &map * &zy;
    let mut residuals = &data.y - &data.x * &beta;
    let first = data.moments(&residuals);
    let mut influence = &map * &first;
    let df = data.z.ncols() - data.x.ncols();
    let mut hansen_j = None;
    let mut p_value = None;
    let mut unavailable = None;
    let first_bounds = moment_bounds(
        &data,
        &residuals,
        crate::regression::linear::residual_tolerance(data.y.as_slice(), false),
    );
    let mut score_bounds = product_bounds(&map, &first, &first_bounds);
    let mut robust = if spec.two_step {
        let beta_l1 = neumaier_sum(beta.iter().map(|v| v.abs()))
            .map_err(|err| map_core_numeric("Dynamic panel coefficient norm overflowed", err))?;
        if residuals.amax() <= 8. * f64::EPSILON * data.y.len() as f64 * beta_l1.max(1.) {
            return Err(invalid(
                "two-step weighting needs first-step residual variation",
            ));
        }
        let (efficient, w) = weight_map(&first * first.transpose(), &zx)?;
        deletion_support(&data, &zx, &w, Some(&first), &mut supported)?;
        beta = &efficient * zy;
        residuals = &data.y - &data.x * &beta;
        let final_scores = data.moments(&residuals);
        let white = &w * final_scores.column_sum();
        if df > 0 {
            let j = white.norm_squared();
            if !j.is_finite() {
                return Err(Error::Computation("Hansen J arithmetic overflow".into()));
            }
            hansen_j = Some(j);
            p_value = Some(chi_squared_survival(j, df)?);
        }
        // B2 S B1' = B2 S B2'. Forming the corrected influence directly
        // gives V2 + D V2 + V2 D' + D V1 D' as a positive semidefinite product.
        let d = &efficient * data.correction(&first, &w.tr_mul(&white));
        let first_term = &efficient * &first;
        let windmeijer_term = &d * &influence;
        let first_term_bounds = product_bounds(&efficient, &first, &first_bounds);
        let windmeijer_bounds = product_bounds(&d, &influence, &score_bounds);
        score_bounds = DMatrix::from_fn(names.len(), data.groups.len(), |j, i| {
            first_term_bounds[(j, i)]
                + windmeijer_bounds[(j, i)]
                + 8.0 * f64::EPSILON * (first_term[(j, i)].abs() + windmeijer_term[(j, i)].abs())
        });
        let corrected = first_term + windmeijer_term;
        influence = efficient * final_scores;
        corrected
    } else {
        unavailable = Some("Hansen J requires efficient two-step weighting".into());
        influence.clone()
    };
    if df == 0 {
        unavailable = Some("Exactly identified model".into());
    }
    let covariance = &robust * robust.transpose();
    let ar1 = serial_test(&data, &residuals, &influence, &covariance, 1)?;
    let ar2 = serial_test(&data, &residuals, &influence, &covariance, 2)?;
    let exact = negligible_residual(residuals.as_slice(), data.y.as_slice(), false);
    for (j, &unit) in scales.iter().enumerate() {
        let ratio = scale / unit;
        beta[j] *= ratio;
        robust.row_mut(j).scale_mut(ratio);
        score_bounds.row_mut(j).scale_mut(ratio);
    }
    residuals *= scale;
    let covariance = &robust * robust.transpose();
    if covariance
        .iter()
        .chain(beta.iter())
        .chain(residuals.iter())
        .any(|v| !v.is_finite())
    {
        return Err(Error::Computation(
            "Dynamic panel arithmetic overflow".into(),
        ));
    }
    // Mirror regression::covariance::variance_bounds: if score j,i differs by at most d,
    // its square changes by at most d * (2 * |score| + d).
    let variance_bound: Vec<f64> = (0..names.len())
        .map(|j| {
            robust
                .row(j)
                .iter()
                .zip(score_bounds.row(j).iter())
                .map(|(&s, &d)| d * (2.0 * s.abs() + d))
                .sum::<f64>()
        })
        .collect();
    let std_errors: Vec<_> = covariance
        .diagonal()
        .iter()
        .zip(&supported)
        .zip(&variance_bound)
        .map(|((&v, &ok), &bound)| {
            (ok && !exact && bound.is_finite() && v > bound).then(|| v.sqrt())
        })
        .collect();
    let mut reasons = Vec::new();
    for ((name, ok), se) in names.iter().zip(supported).zip(&std_errors) {
        if !ok {
            reasons.push(format!("{name}: not identified after an issuer deletion"));
        } else if se.is_none() {
            reasons.push(format!(
                "{name}: negligible residuals or zero issuer-level variance"
            ));
        }
    }
    let uncertainty_unavailable = (!reasons.is_empty()).then(|| reasons.join(", "));
    Ok(DynamicPanelFit {
        names,
        instruments,
        instrument_rows: data.support,
        rows: data.rows,
        entities: data.groups.len(),
        two_step: spec.two_step,
        coefficients: beta.as_slice().to_vec(),
        covariance: rows_of(&covariance),
        std_errors,
        uncertainty_unavailable,
        residuals: residuals.as_slice().to_vec(),
        ar1,
        ar2,
        hansen_j,
        df,
        p_value,
        unavailable,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::causal::dynamic_panel_example;

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-10, "{actual} != {expected}");
    }

    #[test]
    fn matches_plm_pgmm_and_windmeijer() -> Result<()> {
        // Run tests/golden/dynamic_panel.R with R 4.6.1 and plm 2.6-7.
        let mut s = dynamic_panel_example();
        let fit = dynamic_panel(&s)?;
        assert_eq!(fit.instrument_rows, vec![48, 36, 24, 48]);
        assert_eq!(fit.df, 2);
        close(fit.coefficients[0], 0.4188120801712403);
        close(fit.coefficients[1], 0.2637220407707732);
        close(fit.covariance[0][0], 0.5922694068777656);
        close(fit.covariance[1][1], 0.01965492005471153);
        close(fit.covariance[0][1], 0.04833305678825282);
        close(fit.ar1.statistic.unwrap(), -0.7340128101706921);
        close(fit.ar2.statistic.unwrap(), 0.1810488642921886);
        close(fit.hansen_j.unwrap(), 1.083573957846338);
        close(fit.p_value.unwrap(), 0.5817078234186572);
        s.two_step = false;
        let first = dynamic_panel(&s)?;
        close(first.coefficients[0], 0.3554036936360482);
        close(first.coefficients[1], 0.1970909338022142);
        close(first.covariance[0][0], 0.2920923601223481);
        close(first.covariance[1][1], 0.01774203193954254);
        close(first.covariance[0][1], 0.02978715666580605);
        close(first.ar1.statistic.unwrap(), -0.8968177150643528);
        close(first.ar2.statistic.unwrap(), 0.09115853583160417);
        assert!(first.hansen_j.is_none() && first.unavailable.is_some());
        Ok(())
    }

    // Independently rebuild every deleted design. A column is estimable
    // if removing it reduces rank, even when another column is unidentified.
    fn literal_support(s: &DynamicPanelSpec) -> Result<Vec<bool>> {
        let data = equations(s)?;
        let zx = data.z.tr_mul(&data.x);
        let (map, _) = weight_map(data.first_weight(), &zx)?;
        let errors = &data.y - &data.x * (map * data.z.tr_mul(&data.y));
        let scores = data.moments(&errors);
        let mut valid = vec![true; data.x.ncols()];
        for (i, g) in data.groups.iter().enumerate() {
            let rows: Vec<_> = (0..data.rows.len()).filter(|j| !g.contains(j)).collect();
            let j = data.z.select_rows(&rows).tr_mul(&data.x.select_rows(&rows));
            let in_range = scores.clone().remove_column(i).transpose() * &j;
            for a in std::iter::once(j).chain(s.two_step.then_some(in_range)) {
                let rank = a.rank(1e-9);
                for (column, ok) in valid.iter_mut().enumerate() {
                    *ok &= rank > a.clone().remove_column(column).rank(1e-9);
                }
            }
        }
        Ok(valid)
    }

    fn single_issuer() -> DynamicPanelSpec {
        let mut s = dynamic_panel_example();
        s.max_lag = 2;
        s.two_step = false;
        s.y[1] = s.y[0];
        for (i, x) in s.x.iter_mut().enumerate() {
            *x = f64::from(s.entities[i] == 1 && s.periods[i] >= 3);
        }
        s
    }

    #[test]
    fn isolated_driver_keeps_lag_error_and_independent_serial_tests() -> Result<()> {
        let mut s = single_issuer();
        let one = dynamic_panel(&s)?;
        close(one.coefficients[1], 0.3125);
        close(one.std_errors[0].unwrap(), 0.4742017579247805);
        assert_eq!(one.std_errors[1], None);
        assert!(one.uncertainty_unavailable.unwrap().contains("growth"));
        close(one.ar1.statistic.unwrap(), -1.08418306882644);
        close(one.ar2.statistic.unwrap(), 0.1246779854256282);
        s.two_step = true;
        assert!(dynamic_panel(&s).is_err()); // Singular full-sample second weight.
        s.max_lag = 3;
        let corrected = dynamic_panel(&s)?;
        close(corrected.coefficients[1], 0.3119050218508013);
        close(corrected.covariance[1][1], 0.0009460285739922395);
        close(corrected.std_errors[0].unwrap(), 0.4276558630062606);
        assert_eq!(corrected.std_errors[1], None);
        close(corrected.ar1.statistic.unwrap(), -1.156651589592382);
        close(corrected.ar2.statistic.unwrap(), 0.09142025812537949);
        Ok(())
    }

    #[test]
    fn issuer_downdates_match_literal_deletions() -> Result<()> {
        let mut isolated = single_issuer();
        isolated.max_lag = 3;
        let mut replicated = isolated.clone();
        replicated.x[8..12].fill(1.);
        let mut short = dynamic_panel_example();
        for periods in short.periods.as_chunks_mut::<6>().0.iter_mut().skip(1) {
            periods[4..].copy_from_slice(&[7, 8]);
        }
        let mut redundant = dynamic_panel_example();
        redundant.names.push("other".into());
        redundant.x = redundant
            .x
            .iter()
            .enumerate()
            .flat_map(|(i, x)| [*x, *x + f64::from((2..6).contains(&i))])
            .collect();
        // First-step growth estimates use the independently rebuilt R designs.
        for (mut s, supported, growth) in [
            (isolated, vec![true, false], Some(0.3438455867789185)),
            (replicated, vec![true, true], Some(-3.6983194698012154)),
            (short, vec![true, true], Some(0.24066841274107806)),
            (
                dynamic_panel_example(),
                vec![true, true],
                Some(0.1970909338022143),
            ),
            (redundant, vec![true, false, false], None),
        ] {
            for step in [false, true] {
                s.two_step = step;
                let fit = dynamic_panel(&s)?;
                let actual: Vec<_> = fit.std_errors.iter().map(Option::is_some).collect();
                assert_eq!(actual, literal_support(&s)?);
                assert_eq!(actual, supported);
                if let (false, Some(reference)) = (step, growth) {
                    close(fit.coefficients[1], reference);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn recovers_persistence_with_random_issuer_intercepts() -> Result<()> {
        let mut rng = finstack_quant_core::math::random::Pcg64Rng::new(48121, 2);
        let mut spec = DynamicPanelSpec {
            entities: vec![],
            periods: vec![],
            x: vec![],
            y: vec![],
            names: vec!["growth".into()],
            min_lag: 2,
            max_lag: 4,
            two_step: true,
        };
        for id in 1..=1000 {
            let effect = rng.normal(0., 0.5)?;
            let mut y = rng.normal(2. * effect, 1.)?;
            for t in 1..=8 {
                let x = rng.normal(0., 1.)?;
                y = 0.5 * y + 0.25 * x + effect + rng.normal(0., 1.)?;
                spec.entities.push(id);
                spec.periods.push(t);
                spec.y.push(y);
                spec.x.push(x);
            }
        }
        let fit = dynamic_panel(&spec)?;
        for (j, true_value) in [0.5, 0.25].into_iter().enumerate() {
            let se = fit.std_errors[j].unwrap();
            assert!(se < 0.1);
            assert!((fit.coefficients[j] - true_value).abs() < 4. * se);
        }
        assert!(fit.ar1.statistic.unwrap() < -5.);
        assert!(fit.ar2.statistic.unwrap().abs() < 4.);
        Ok(())
    }

    #[test]
    fn interrupted_history_and_scrambled_rows() -> Result<()> {
        let mut s = dynamic_panel_example();
        s.periods[3..6].copy_from_slice(&[5, 6, 7]);
        let fit = dynamic_panel(&s)?;
        assert_eq!(&fit.rows[..3], &[2, 5, 8]);
        assert_eq!(fit.ar1.pairs, 33);
        assert_eq!(fit.ar2.pairs, 22);
        assert_eq!(fit.instrument_rows, vec![46, 33, 22, 46]);
        s.entities.reverse();
        s.periods.reverse();
        s.x.reverse();
        s.y.reverse();
        let rev = dynamic_panel(&s)?;
        assert_eq!(rev.coefficients, fit.coefficients);
        assert_eq!(rev.residuals, fit.residuals);
        assert_eq!(rev.rows[0], s.y.len() - 3);
        Ok(())
    }

    #[test]
    fn exact_identification_and_short_histories_withhold_unsupported_tests() -> Result<()> {
        let mut s = dynamic_panel_example();
        s.max_lag = 2;
        for p in s.periods.as_chunks_mut::<6>().0 {
            p.copy_from_slice(&[1, 2, 3, 4, 7, 8]);
        }
        let fit = dynamic_panel(&s)?;
        assert!(fit.ar2.statistic.is_none() && fit.ar2.unavailable.is_some());
        assert!(fit.ar1.statistic.is_some());
        assert!(fit.p_value.is_none() && fit.unavailable.is_some());
        s.two_step = false;
        let first = dynamic_panel(&s)?;
        close(first.coefficients[0], fit.coefficients[0]);
        close(first.std_errors[1].unwrap(), fit.std_errors[1].unwrap());
        Ok(())
    }

    #[test]
    fn rejects_duplicate_keys_bad_lag_windows_and_redundant_controls() {
        let mut s = dynamic_panel_example();
        s.periods[0] = 2;
        assert!(dynamic_panel(&s).is_err());
        s.periods[0] = 1;
        s.max_lag = usize::MAX;
        assert!(dynamic_panel(&s).is_err());
        s.max_lag = 6;
        assert!(dynamic_panel(&s).is_err());
        s.max_lag = 4;
        s.x.fill(1.);
        assert!(dynamic_panel(&s).is_err());
    }
}
