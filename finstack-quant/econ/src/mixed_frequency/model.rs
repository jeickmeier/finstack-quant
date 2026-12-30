//! Mixed-frequency conditional moments with a publication cutoff.
//!
//! Separate the measurement calendar from the information cutoff. Only selected
//! cells condition latent states. The same aggregation weights map forecasts
//! and impulse responses onto the reference grid beyond the observed sample.

use super::{
    simulation::{Conditional, Parameters},
    types::*,
};
use crate::{VarSpec, bayesian_var::minnesota_step, factors::Vintage, series::var};
use finstack_quant_core::{
    Error, Result,
    math::{
        random::{Pcg64Rng, path_stream},
        stats::{OnlineStats, quantile_sorted},
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};

pub(super) fn invalid(reason: &str) -> Error {
    Error::Validation(format!("Mixed-frequency VAR requires {reason}"))
}

pub(super) struct Grid<'a> {
    pub spec: &'a MixedVarSpec,
    pub vintage: Vintage<'a>,
    pub states: usize,
    pub model: VarSpec,
    pub target: Option<usize>,
}

impl<'a> Grid<'a> {
    fn new(spec: &'a MixedVarSpec) -> Result<Self> {
        let k = spec.series.len();
        let p = spec.lags;
        if k == 0
            || p == 0
            || spec.draws == 0
            || spec.horizon == 0
            || spec.first_month > spec.last_month
            || !spec.initial.len().is_multiple_of(k)
            || spec.initial.len() / k < p
            || spec.horizon >= i32::MAX as usize
            || spec
                .last_month
                .checked_add(spec.horizon as i32 + 1)
                .is_none()
        {
            return Err(invalid(
                "ordered months, complete initial lags and positive representable lags, draws and horizon",
            ));
        }
        let months = usize::try_from(i64::from(spec.last_month) - i64::from(spec.first_month) + 1)
            .map_err(|_| invalid("representable grid"))?;
        let initial = spec.initial.len() / k;
        if initial > months
            || (matches!(spec.parameters, MixedVarParameters::Minnesota(_)) && months <= p)
        {
            return Err(invalid(
                "an initial history within the grid and observations after lag conditioning for estimation",
            ));
        }
        let memory = spec
            .series
            .iter()
            .map(|s| s.aggregation.weights().len())
            .fold(p, usize::max);
        let d = memory.saturating_mul(k);
        let m = p
            .saturating_mul(k)
            .saturating_add(usize::from(spec.intercept));
        // Independent shrinkage stacks all equations before the QR solve.
        // Include prior rows, the largest dummy block and all right hand sides.
        let (rows, system) = match &spec.parameters {
            MixedVarParameters::Minnesota(prior) => {
                let multiplier = if prior.cross.is_some() { k } else { 1 };
                let width = m.saturating_add(k);
                (
                    months
                        .saturating_add(width)
                        .saturating_add(k)
                        .saturating_add(1)
                        .saturating_mul(multiplier),
                    width.saturating_mul(multiplier),
                )
            }
            MixedVarParameters::Fixed { .. } => (0, 0),
        };
        let cells = months.saturating_add(spec.horizon).saturating_mul(k);
        let irf = spec
            .horizon
            .saturating_add(1)
            .saturating_mul(k)
            .saturating_mul(k);
        let save = if spec.retain_draws { spec.draws } else { 0 };
        let params = m.saturating_add(k).saturating_mul(k);
        let iterations = spec.burn_in.saturating_add(spec.draws);
        let smoothing =
            (months - initial).saturating_add(spec.target.as_ref().map_or(0, |target| {
                (i64::from(target.month) - i64::from(spec.last_month)).max(0) as usize
            }));
        let work = smoothing
            .saturating_mul(d.saturating_pow(3))
            .saturating_mul(2)
            .saturating_add(system.saturating_pow(2).saturating_mul(rows))
            .saturating_add(irf.saturating_mul(m))
            .saturating_add(cells.saturating_mul(m));
        crate::check_work(
            work.saturating_mul(iterations.saturating_add(1)),
            "mixed-frequency sampling",
        )?;
        let output = cells
            .saturating_mul(3)
            .saturating_add(params)
            .saturating_add(16);
        let scratch = smoothing
            .saturating_add(12)
            .saturating_mul(d.saturating_pow(2))
            .saturating_mul(8)
            .saturating_add(system.saturating_mul(rows).saturating_mul(16));
        let id_bytes = spec
            .releases
            .iter()
            .fold(0usize, |n, row| n.saturating_add(row.id.len()));
        crate::check_workspace(
            scratch
                .saturating_add(output.saturating_mul(12))
                .saturating_add(irf.saturating_mul(12))
                .saturating_add(save.saturating_mul(output).saturating_mul(3))
                .saturating_add(iterations)
                .saturating_add(id_bytes.div_ceil(size_of::<f64>()).saturating_mul(3))
                .saturating_add(spec.releases.len().saturating_mul(16)),
        )?;
        crate::check_finite(&spec.initial)?;
        let vintage = Vintage::select(
            &spec.series,
            &spec.releases,
            spec.first_month,
            spec.last_month,
            spec.cutoff,
        )?;
        let target = spec
            .target
            .as_ref()
            .map(|target| {
                let j = spec
                    .series
                    .iter()
                    .position(|s| s.name == target.name && s.aggregation.eligible(target.month))
                    .ok_or_else(|| {
                        invalid("a declared target series on an eligible measurement date")
                    })?;
                let t = usize::try_from(i64::from(target.month) - i64::from(spec.first_month))
                    .map_err(|_| invalid("target on the output grid"))?;
                if t >= months + spec.horizon || t + 1 < spec.series[j].aggregation.weights().len()
                {
                    return Err(invalid("a complete target window on the output grid"));
                }
                Ok(t * k + j)
            })
            .transpose()?;
        for (i, cell) in vintage.cells.iter().enumerate() {
            if cell.is_some() && i / k + 1 < spec.series[i % k].aggregation.weights().len() {
                return Err(invalid(
                    "all months of each visible measurement on the grid",
                ));
            }
        }
        let model = VarSpec {
            names: vintage.names.clone(),
            lags: p,
            intercept: spec.intercept,
            horizon: spec.horizon,
        };
        let grid = Self {
            spec,
            vintage,
            model,
            states: d,
            target,
        };
        grid.verify(&spec.initial)?;
        Ok(grid)
    }

    pub(super) fn last<'b>(&self, path: &'b [f64]) -> &'b [f64] {
        &path[path.len() - self.vintage.width * self.model.lags..]
    }

    pub(super) fn measure(&self, path: &[f64], index: usize) -> Result<Option<f64>> {
        let k = self.vintage.width;
        let month = (i64::from(self.spec.first_month) + (index / k) as i64) as i32;
        let rule = self.spec.series[index % k].aggregation;
        let weights = rule.weights();
        if !rule.eligible(month) || index / k + 1 < weights.len() {
            return Ok(None);
        }
        neumaier_sum(
            weights
                .iter()
                .enumerate()
                .map(|(lag, w)| w * path[index - lag * k]),
        )
        .map(Some)
    }

    fn mapped(&self, path: &[f64]) -> Result<Vec<Option<f64>>> {
        (0..path.len()).map(|i| self.measure(path, i)).collect()
    }

    fn map_irf(&self, irf: &[f64], months: &[i32]) -> Result<Vec<Option<f64>>> {
        let k = self.vintage.width;
        (0..irf.len())
            .map(|i| {
                let h = i / (k * k);
                let rule = self.spec.series[(i / k) % k].aggregation;
                if !rule.eligible(months[h]) {
                    return Ok(None);
                }
                neumaier_sum(
                    rule.weights()
                        .iter()
                        .take(h + 1)
                        .enumerate()
                        .map(|(lag, w)| w * irf[i - lag * k * k]),
                )
                .map(Some)
            })
            .collect()
    }
}

struct Average(Vec<NeumaierAccumulator>);
impl Average {
    fn new(n: usize) -> Self {
        Self(vec![NeumaierAccumulator::new(); n])
    }
    fn add(&mut self, values: &[f64]) -> Result<()> {
        for (total, &value) in self.0.iter_mut().zip(values) {
            total.add(value)?;
        }
        Ok(())
    }
    fn finish(self, draws: usize) -> Result<Vec<f64>> {
        self.0
            .into_iter()
            .map(|x| Ok(x.get_total()? / draws as f64))
            .collect()
    }
}

struct Report {
    monthly: Average,
    beta: Average,
    covariance: Average,
    responses: Average,
    target: Vec<f64>,
    within: NeumaierAccumulator,
    between: OnlineStats,
    retained: Option<Vec<MixedVarDraw>>,
    max_error: f64,
}
impl Report {
    fn new(grid: &Grid<'_>, params: &Parameters) -> Self {
        let k = grid.vintage.width;
        Self {
            monthly: Average::new((grid.vintage.months + grid.model.horizon) * k),
            beta: Average::new(params.beta.len()),
            covariance: Average::new(k * k),
            responses: Average::new((grid.model.horizon + 1) * k * k),
            target: Vec::new(),
            within: NeumaierAccumulator::new(),
            between: OnlineStats::new(),
            retained: grid.spec.retain_draws.then(Vec::new),
            max_error: 0.,
        }
    }

    fn add(
        &mut self,
        grid: &Grid<'_>,
        params: &Parameters,
        conditional: &Conditional,
        path: &[f64],
        rng: &mut Pcg64Rng,
    ) -> Result<()> {
        let mut mean = conditional.mean.clone();
        params.predict(grid, &mut mean, None)?;
        self.monthly.add(&mean)?;
        self.beta.add(&params.beta)?;
        self.covariance.add(&params.covariance)?;
        self.responses
            .add(&var::responses(&params.beta, &params.impact, &grid.model)?)?;
        if self.retained.is_some() || grid.target.is_some() {
            let mut monthly = path.to_vec();
            params.predict(grid, &mut monthly, Some(rng))?;
            if let Some(index) = grid.target {
                self.within.add(conditional.target_variance)?;
                self.between.update(
                    grid.measure(&mean, index)?
                        .ok_or_else(|| invalid("eligible target window"))?,
                )?;
                self.target.push(
                    grid.measure(&monthly, index)?
                        .ok_or_else(|| invalid("eligible target window"))?,
                );
            }
            if let Some(retained) = &mut self.retained {
                retained.push(MixedVarDraw {
                    coefficients: params.beta.clone(),
                    covariance: params.covariance.clone(),
                    mapped: grid.mapped(&monthly)?,
                    monthly,
                });
            }
        }
        Ok(())
    }

    fn finish(mut self, grid: &Grid<'_>) -> Result<MixedVarFit> {
        let spec = grid.spec;
        let n = spec.draws;
        let monthly = self.monthly.finish(n)?;
        let mapped = grid.mapped(&monthly)?;
        let source_ids: Vec<_> = grid
            .vintage
            .cells
            .iter()
            .map(|cell| cell.map(|r| r.id.clone()))
            .collect();
        let nowcast = if let (Some(index), Some(target)) = (grid.target, &spec.target) {
            self.target.sort_by(f64::total_cmp);
            let quantile = |p| {
                quantile_sorted(&self.target, p)?
                    .ok_or_else(|| invalid("positive predictive draws"))
            };
            let observed_id = source_ids.get(index).cloned().flatten();
            let variance = if observed_id.is_some() || index < spec.initial.len() {
                0.
            } else {
                let between = self
                    .between
                    .get_population_variance()?
                    .ok_or_else(|| invalid("nonempty target distribution"))?;
                neumaier_sum([self.within.get_total()? / n as f64, between])?
            };
            Some(MixedNowcast {
                target: target.clone(),
                observed_id,
                value: mapped[index].ok_or_else(|| invalid("mapped target"))?,
                variance,
                quantiles: [quantile(0.05)?, quantile(0.5)?, quantile(0.95)?],
            })
        } else {
            None
        };
        let months = (spec.first_month..=spec.last_month + spec.horizon as i32).collect();
        let response_months: Vec<_> =
            (spec.last_month + 1..=spec.last_month + 1 + spec.horizon as i32).collect();
        let responses = self.responses.finish(n)?;
        let mapped_responses = grid.map_irf(&responses, &response_months)?;
        Ok(MixedVarFit {
            series: spec.series.clone(),
            cutoff: spec.cutoff,
            months,
            source_ids,
            monthly,
            mapped,
            response_months,
            responses,
            mapped_responses,
            coefficients: self.beta.finish(n)?,
            covariance: self.covariance.finish(n)?,
            max_release_error: self.max_error,
            draws: n,
            retained: self.retained,
            nowcast,
        })
    }
}

/// Condition a monthly Gaussian VAR on a ragged vintage of exact measurements.
///
/// The first p supplied rows condition the likelihood. Later fixed rows
/// also inform parameter draws. Latent rows follow a simulation smoother,
/// alternating with conjugate or independent Litterman parameter updates.
/// Estimates average conditional means. Target percentiles use realized
/// paths including future shocks. Structural responses identify shocks by
/// an ordered lower Cholesky factor at the first forecast month.
///
/// # Arguments
///
/// * `spec` - [`crate::MixedVarSpec`] fixes series and recursive shock order, the
///   inclusive month grid and the publication cutoff in days since 1970-01-01. Flatten
///   complete initial monthly values by month then series, covering at least the
///   positive lag order. Supply fixed dynamics or a Minnesota prior and a positive draw
///   count after burn-in. The forecast horizon counts additional months. Any target
///   must be eligible with a complete measurement window.
///
/// # Returns
///
/// Monthly means and their measured counterparts for the sample and H future
/// months. The impulse arrays each have `(H + 1) × k × k` entries for k series,
/// with shock varying fastest. See [`crate::MixedVarFit`] for the distinct
/// axes of source IDs, forecasts and responses.
///
/// # Errors
///
/// Rejects ambiguous publications, incomplete or conflicting constraints,
/// invalid monthly dynamics, unsupported target dates, nonpositive draw
/// counts, nonfinite paths, failed conditional checks and excessive budgets.
///
/// # References
///
/// Schorfheide and Song (2015), [Real-Time Forecasting With a Mixed-Frequency VAR](https://doi.org/10.1080/07350015.2014.954707),
/// motivate monthly latent dynamics with lower-frequency observations.
/// Econ imposes exact measurement constraints and fixes the initial monthly
/// rows. Conditional paths use the approach of Durbin and Koopman (2002),
/// [A simple and efficient simulation smoother for state space time series analysis](https://doi.org/10.1093/biomet/89.3.603).
///
/// # Examples
///
/// A quarterly flow aggregates the effects of a monthly innovation at
/// quarter end. The response grid includes the impact month.
///
/// ```
/// use finstack_quant_econ::{FactorAggregation, FactorSeries, MixedVarParameters,
///     MixedVarSpec, mixed_var};
///
/// let fit = mixed_var(&MixedVarSpec {
///     series: vec![FactorSeries { name: "flow".into(), aggregation: FactorAggregation::Sum }],
///     first_month: 0, last_month: 2, cutoff: 90, releases: vec![],
///     initial: vec![3., 6., 9.], lags: 1, intercept: false, horizon: 2,
///     parameters: MixedVarParameters::Fixed { coefficients: vec![0.5], covariance: vec![4.] },
///     seed: 17, draws: 4, burn_in: 0, retain_draws: false, target: None,
/// })?;
/// assert_eq!(fit.response_months, [3, 4, 5]);
/// assert!(fit.mapped_responses[0].is_none());
/// assert!(fit.mapped_responses[2].is_some());
/// assert!(fit.retained.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn mixed_var(spec: &MixedVarSpec) -> Result<MixedVarFit> {
    let grid = Grid::new(spec)?;
    let mut params = Parameters::start(&grid)?;
    let mut report = Report::new(&grid, &params);
    let stream = |id| Pcg64Rng::new(u64::from(spec.seed), path_stream(id));
    let mut latent = stream(0);
    let mut coefficients = stream(1);
    let mut future = stream(2);
    let mut conditional = Conditional::new(&grid, &params)?;
    let mut path = conditional.path(&grid, &params, &mut latent)?;
    report.max_error = grid.verify(&path)?;
    for i in 0..spec.burn_in + spec.draws {
        if let MixedVarParameters::Minnesota(prior) = &spec.parameters {
            let (beta, covariance) = minnesota_step(
                &path,
                &grid.model,
                prior,
                Some(&params.covariance),
                &mut coefficients,
            )?;
            params = Parameters::new(&grid, beta, covariance)?;
            conditional = Conditional::new(&grid, &params)?;
        }
        if i > 0 || matches!(spec.parameters, MixedVarParameters::Minnesota(_)) {
            path = conditional.path(&grid, &params, &mut latent)?;
            report.max_error = report.max_error.max(grid.verify(&path)?);
        }
        if i >= spec.burn_in {
            report.add(&grid, &params, &conditional, &path, &mut future)?;
        }
    }
    report.finish(&grid)
}
