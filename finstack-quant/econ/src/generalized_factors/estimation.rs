//! Window validation, transformations and reconstruction in input units.
//!
//! Fit each trailing window in its own centered coordinates and restore
//! original units before concatenating endpoints. For integrated inputs retain
//! the level anchor when accumulating estimated changes.
use super::{
    GeneralizedFactorsFit, GeneralizedFactorsSpec,
    projection::Recovery,
    spectral::{Filters, rows},
};
use crate::{
    check_finite, check_names, check_work, check_workspace, ensure_finite_computation,
    map_core_numeric,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        stats::{mean, population_std},
        summation::neumaier_sum,
    },
};

pub(super) fn validate(spec: &GeneralizedFactorsSpec) -> Result<usize> {
    let p = spec.names.len();
    let n = spec.values.len();
    let b = spec.bandwidth;
    let history = spec.history.unwrap_or(0);
    let transformed = n.saturating_sub(usize::from(spec.integrated));
    let w = spec.local_window.unwrap_or(transformed);
    if p < 2
        || w < 3
        || w > transformed
        || b == 0
        || b >= w
        || n > i32::MAX as usize
        || spec.horizon.saturating_add(history) > b
        || spec.rank == 0
        || spec.rank >= p
        || spec.static_rank.is_some_and(|r| r == 0 || r > p)
    {
        return Err(Error::Validation(
            "invalid generalized factor panel dimensions, window, rank, bandwidth or horizon"
                .into(),
        ));
    }
    let windows = transformed - w + 1;
    let pp = p.saturating_mul(p);
    let spectral = (b + 1).saturating_mul(w.saturating_add(b).saturating_add(p));
    // Consecutive rows with identical observed subsets reuse the solve.
    // Each mask change can affect at most one stack per history lag.
    // Differencing can propagate a change to one additional observation.
    let changes = spec
        .values
        .windows(2)
        .filter(|pair| {
            pair[0]
                .iter()
                .zip(&pair[1])
                .any(|(a, b)| a.is_some() != b.is_some())
        })
        .count();
    let depth = history + 1;
    let solves = depth
        .saturating_mul(1 + changes.saturating_mul(1 + usize::from(spec.integrated)))
        .min(w);
    let projection = solves
        .saturating_mul(p)
        .saturating_mul(depth.saturating_pow(3))
        .saturating_add(w.saturating_mul(depth.saturating_pow(2)));
    check_work(
        windows
            .saturating_mul(pp)
            .saturating_mul(spectral.saturating_add(projection)),
        "generalized factors",
    )?;
    check_workspace(
        pp.saturating_mul((b + 1).saturating_add((history + 1).saturating_pow(2)))
            .saturating_mul(32)
            .saturating_add(n.saturating_mul(p).saturating_mul(32)),
    )?;
    check_names(&spec.names, false)?;
    if let Some(t) = &spec.periods
        && (t.len() != n || t.windows(2).any(|v| v[0].checked_add(1) != Some(v[1])))
    {
        return Err(Error::Validation(
            "factor periods must be consecutive and aligned".into(),
        ));
    }
    if spec.values.iter().any(|r| r.len() != p) {
        return Err(Error::Validation(
            "factor rows must match the series count".into(),
        ));
    }
    if spec.integrated && spec.values[0].contains(&None) {
        return Err(Error::Validation(
            "integrated factors require complete anchor levels".into(),
        ));
    }
    check_finite(spec.values.iter().flatten().flatten())?;
    if let Some([lo, hi]) = spec.band
        && (!(0.0..=0.5).contains(&lo)
            || !(lo..=0.5).contains(&hi)
            || !(0..=b).any(|k| (lo..=hi).contains(&(k as f64 / (2 * b + 1) as f64))))
    {
        return Err(Error::Validation(
            "factor passband needs at least one grid frequency in [0, 0.5]".into(),
        ));
    }
    if let Some(test) = &spec.rank_test
        && (test.null_rank >= test.max_rank
            || test.max_rank > p - 2
            || test.bin == 0
            || test.bin > b)
    {
        return Err(Error::Validation(
            "invalid dynamic rank hypotheses, bin or critical value".into(),
        ));
    }
    if let Some(test) = &spec.rank_test {
        super::choice::critical(test)?;
    }
    if let Some(c) = &spec.cointegration
        && (!spec.integrated || !(2..=12).contains(&c.names.len()) || c.lags == 0)
    {
        return Err(Error::Validation("Johansen common directions require integrated levels, two to twelve series and positive lags".into()));
    }
    if let Some(lags) = spec.block_lags {
        super::structural::preflight(spec, lags)?;
    }
    Ok(w)
}

pub(super) struct Window {
    pub x: Vec<Vec<Option<f64>>>,
    pub means: Vec<f64>,
    pub scales: Vec<f64>,
    deviations: Vec<f64>,
}

impl Window {
    /// Transform one validated window while keeping the input missingness mask.
    ///
    /// # Arguments
    ///
    /// * `spec` - Panel levels, integration flag and scaling convention.
    /// * `start` - First input row in this window, at least one for differences.
    /// * `w` - Number of transformed rows within the validated sample bounds.
    ///
    /// # Returns
    ///
    /// Centered rows and the training moments needed to restore levels. A
    /// difference is absent if either of its two source observations is missing.
    ///
    /// # Errors
    ///
    /// Rejects unobserved or constant columns and unrepresentable transformations.
    pub fn prepare(spec: &GeneralizedFactorsSpec, start: usize, w: usize) -> Result<Self> {
        let p = spec.names.len();
        let mut x = spec.values[start..start + w].to_vec();
        if spec.integrated {
            for (row, prior) in x.iter_mut().zip(&spec.values[start - 1..]) {
                for (v, &lag) in row.iter_mut().zip(prior) {
                    *v = match (*v, lag) {
                        (Some(a), Some(b)) => Some(ensure_finite_computation(
                            a - b,
                            "factor difference overflow",
                        )?),
                        _ => None,
                    }
                }
            }
        }
        let mut means = Vec::with_capacity(p);
        let mut scales = Vec::with_capacity(p);
        let mut deviations = Vec::with_capacity(p);
        for j in 0..p {
            let sample: Vec<_> = x.iter().filter_map(|r| r[j]).collect();
            let mu = mean(&sample)
                .map_err(|e| map_core_numeric("factor mean", e))?
                .ok_or_else(|| Error::Validation("unobserved factor series".into()))?;
            let sd = population_std(&sample)
                .map_err(|e| map_core_numeric("factor deviation", e))?
                .unwrap_or(0.);
            if sd <= 0. {
                return Err(Error::Validation(
                    "factor series needs variation in every window".into(),
                ));
            }
            let scale = if spec.standardize { sd } else { 1. };
            for value in x.iter_mut().filter_map(|r| r[j].as_mut()) {
                *value =
                    ensure_finite_computation((*value - mu) / scale, "factor centering overflow")?;
            }
            means.push(mu);
            scales.push(scale);
            deviations.push(sd);
        }
        Ok(Self {
            x,
            means,
            scales,
            deviations,
        })
    }

    fn levels(&self, values: &[f64], base: &mut [f64], integrated: bool) -> Result<Vec<f64>> {
        for (j, (y, &v)) in base.iter_mut().zip(values).enumerate() {
            let step = self.means[j] + self.scales[j] * v;
            *y = ensure_finite_computation(
                if integrated { *y + step } else { step },
                "factor level overflow",
            )?;
        }
        Ok(base.to_vec())
    }
}

#[derive(Default)]
struct Paths {
    common: Vec<Vec<f64>>,
    nowcasts: Vec<Vec<f64>>,
    completed: Vec<Vec<f64>>,
    cycles: Vec<Vec<f64>>,
    band_nowcasts: Vec<Vec<f64>>,
    coincident: Vec<f64>,
    common_base: Vec<f64>,
    nowcast_base: Vec<f64>,
}

impl Paths {
    fn append(
        &mut self,
        spec: &GeneralizedFactorsSpec,
        win: &Window,
        filters: &Filters,
        recovery: &Recovery,
        start: usize,
    ) -> Result<()> {
        let first = if spec.local_window.is_some() {
            win.x.len() - 1
        } else {
            0
        };
        for t in first..win.x.len() {
            let row = &spec.values[start + t];
            let filtered = recovery.filter(&filters.full, t)?;
            let cyc = recovery.filter(&filters.cycle, t)?;
            self.cycles.push(
                cyc.iter()
                    .zip(&win.scales)
                    .map(|(y, s)| ensure_finite_computation(y * s, "factor cycle overflow"))
                    .collect::<Result<_>>()?,
            );
            self.common.push(win.levels(
                filtered.as_slice(),
                &mut self.common_base,
                spec.integrated,
            )?);
            self.band_nowcasts.push(
                recovery.band[t]
                    .iter()
                    .zip(&win.scales)
                    .map(|(y, s)| ensure_finite_computation(y * s, "factor band nowcast overflow"))
                    .collect::<Result<_>>()?,
            );
            let estimated = recovery.nowcasts[t].as_slice();
            let now = win.levels(estimated, &mut self.nowcast_base, spec.integrated)?;
            self.completed.push(
                row.iter()
                    .zip(&now)
                    .map(|(&y, &v)| y.unwrap_or(v))
                    .collect(),
            );
            self.nowcasts.push(now);
            let coincident = neumaier_sum(
                estimated
                    .iter()
                    .enumerate()
                    .map(|(j, y)| y * win.scales[j] / win.deviations[j]),
            )
            .map_err(|e| map_core_numeric("coincident indicator", e))?
                / row.len() as f64;
            self.coincident.push(coincident);
        }
        Ok(())
    }
}

/// Estimate generalized dynamic factors by frequency-specific principal components.
///
/// Pairwise lag products use Bartlett weights and the complete-sample divisor
/// with overlap correction. Negative spectral eigenvalues are clipped and
/// disclosed. The two-sided filter uses one-sided imputations for missing
/// cells. Whitened projections condition on available current and requested past rows.
/// Full-sample weights can reflect later data. Use local windows for a sequence
/// of endpoint estimates with no future rows in the estimation window.
///
/// # Arguments
///
/// * `spec` - [`crate::GeneralizedFactorsSpec`] describes one vintage with consecutive
///   periods and at least two series in column order. Supply chronological levels,
///   marking missing cells with `None`. Integration requires a complete initial row.
///   Choose a positive dynamic rank below the series count and a band in cycles per
///   period if desired. The forecast horizon plus projection history cannot exceed the
///   effective Bartlett lag limit.
///
/// # Returns
///
/// Recovered rows aligned to `periods`, including two-sided common levels,
/// one-sided estimates and the panel completed only at missing cells.
/// Spectral diagnostics and future common levels refer to the last window.
/// `min_overlap` covers all windows, ordered series pairs and fitted lags.
///
/// # Errors
///
/// Rejects invalid dimensions, nonfinite inputs, gaps in dates, absent lag
/// overlaps, constant series, unidentifiable ranks, invalid spectral tests,
/// missing integrated anchors, excessive work or numerical failure.
///
/// # References
///
/// Forni, Hallin, Lippi and Reichlin (2000), [The Generalized Dynamic-Factor
/// Model: Identification and Estimation](https://doi.org/10.1162/003465300559037),
/// motivate dynamic principal components. Econ handles missing cells through
/// overlap corrections and one-sided recovery. The optional spectral rank
/// test follows Onatski (2009), [Testing Hypotheses About the Number of Factors
/// in Large Factor Models](https://doi.org/10.3982/ECTA6964).
///
/// # Examples
///
/// Recover the common components of four series and project two periods.
///
/// ```
/// use finstack_quant_econ::{GeneralizedFactorsSpec, generalized_factors};
///
/// let values = [
///     [1., 5., 9., 2.], [3., 6., 8., 3.], [2., 2., 6., 1.], [4., 4., 2., 4.],
///     [7., 3., 1., 7.], [8., 1., 3., 9.], [6., 8., 5., 6.], [5., 7., 7., 8.],
///     [9., 5., 6., 4.], [7., 9., 4., 3.], [8., 10., 6., 7.], [12., 7., 1., 8.],
/// ].into_iter().map(|row| row.map(Some).to_vec()).collect();
/// let fit = generalized_factors(&GeneralizedFactorsSpec {
///     names: vec!["a".into(), "b".into(), "c".into(), "d".into()],
///     values, periods: None, rank: 2, static_rank: Some(2), bandwidth: 2,
///     standardize: true, integrated: false, local_window: None, history: None,
///     auto_window: None, cointegration: None, block_lags: None,
///     band: Some([0.15, 0.25]), rank_test: None, horizon: 2,
/// })?;
/// assert_eq!(fit.periods.len(), 12);
/// assert_eq!(fit.forecasts.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn generalized_factors(spec: &GeneralizedFactorsSpec) -> Result<GeneralizedFactorsFit> {
    let (selected, pilot_end) = super::choice::select(spec)?;
    let spec = selected.as_ref().unwrap_or(spec);
    let w = validate(spec)?;
    let n = spec.values.len();
    let offset = usize::from(spec.integrated);
    let first = if spec.local_window.is_some() {
        offset + (w - 1).max(pilot_end)
    } else {
        offset
    };
    let base = if spec.integrated {
        spec.values[first - 1]
            .iter()
            .copied()
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| Error::Validation("missing integrated local anchor".into()))?
    } else {
        vec![0.; spec.names.len()]
    };
    let mut paths = Paths {
        common_base: base.clone(),
        nowcast_base: base,
        ..Paths::default()
    };
    let mut min_overlap = w;
    let mut start = if spec.local_window.is_some() {
        first + 1 - w
    } else {
        offset
    };
    let (win, filters, recovery) = loop {
        let win = Window::prepare(spec, start, w)?;
        let filters = Filters::estimate(spec, &win.x)?;
        min_overlap = min_overlap.min(filters.min_overlap);
        let recovery = Recovery::estimate(&filters, &win.x, spec.static_rank, spec.horizon)?;
        paths.append(spec, &win, &filters, &recovery, start)?;
        if start + w == n {
            break (win, filters, recovery);
        }
        start += 1;
    };
    let forecasts = recovery
        .forecasts
        .iter()
        .map(|step| win.levels(step.as_slice(), &mut paths.nowcast_base, spec.integrated))
        .collect::<Result<_>>()?;
    let rank_test = spec
        .rank_test
        .as_ref()
        .map(|test| filters.test(test))
        .transpose()?;
    let total = ensure_finite_computation(filters.total[0].trace(), "total factor power overflow")?;
    let common_share =
        ensure_finite_computation(filters.common[0].trace() / total, "undefined common share")?
            .clamp(0., 1.);
    Ok(GeneralizedFactorsFit {
        names: spec.names.clone(),
        bandwidth: spec.bandwidth,
        selected_window: spec.local_window,
        cointegration: super::structural::cointegration(spec, &paths.common)?,
        block_var: spec
            .block_lags
            .map(|lags| {
                super::structural::block_var(
                    spec,
                    lags,
                    &filters.common,
                    &win.scales,
                    &recovery.filled,
                )
            })
            .transpose()?,
        n_obs: n,
        periods: (first..n)
            .map(|i| spec.periods.as_ref().map_or(i as i32, |t| t[i]))
            .collect(),
        common: paths.common,
        nowcasts: paths.nowcasts,
        completed: paths.completed,
        cycles: paths.cycles,
        band_nowcasts: paths.band_nowcasts,
        coincident: paths.coincident,
        forecasts,
        means: win.means,
        scales: win.scales,
        min_overlap,
        spectrum: filters.spectrum,
        common_covariance: rows(&filters.common[0]),
        common_share,
        rank_test,
    })
}
