//! Build the stationary measurement system and recover dated contributions.
//!
//! The augmented state carries enough past shocks for the oldest loading.
//! Positive shifts use conditional forecasts. Masks preserve elapsed dates
//! and exclude missing cells from both demeaning and measurement updates.

use super::{density::invalid, types::*};
use crate::structural::dynamics::flat;
use crate::{
    KalmanSpec, LinearStateFit, LinearStateSpec, StateInitialization, check_finite, check_names,
    check_work, check_workspace,
};
use finstack_quant_core::{Result, math::summation::neumaier_sum};
use nalgebra::{DMatrix, DVector};

pub(super) type Mat = DMatrix<f64>;
pub(super) fn mat(rows: usize, cols: usize, m: &[f64]) -> Mat {
    Mat::from_row_slice(rows, cols, m)
}

struct Term {
    variable: usize,
    shift: i32,
    weight: f64,
}

pub(super) struct Sample {
    terms: Vec<Vec<Term>>,
    offset: Vec<f64>,
    demean: Vec<bool>,
    error: Vec<f64>,
    y: Vec<f64>,
    observed: Vec<bool>,
    pub scales: Vec<f64>,
    pub centers: Vec<f64>,
    size: usize,
    states: Vec<usize>,
    lag: usize,
    pub work: usize,
}
impl Sample {
    pub(super) fn new(spec: &EstimationSpec) -> Result<Self> {
        let n = spec.model.variables.len();
        let k = spec.model.shocks.len();
        let m = spec.observables.len();
        let dates = spec.data.len();
        let p = spec.parameters.len();
        if n == 0 || k == 0 || m == 0 || dates == 0 || spec.data.iter().any(|row| row.len() != m) {
            return Err(invalid(
                "need nonempty rectangular data, variables and innovations",
            ));
        }
        let mut lag = 0;
        let mut horizons = 0_usize;
        let mut terms = 0_usize;
        for obs in &spec.observables {
            terms = terms.saturating_add(obs.terms.len());
            if obs.terms.is_empty() || obs.error_sd < 0. {
                return Err(invalid("need loadings and nonnegative measurement noise"));
            }
            check_finite(&[obs.offset, obs.trend, obs.error_sd])?;
            for term in &obs.terms {
                check_finite(&[term.weight])?;
                if term.shift < 0 {
                    lag = lag.max(term.shift.unsigned_abs() as usize);
                } else {
                    horizons = horizons.saturating_add(term.shift as usize);
                }
            }
        }
        // Use structural lag sparsity, so a zero-valued autoregressive
        // coefficient retains its derivative direction.
        let equilibrium = crate::steady_state(&spec.model)?;
        let states = (0..n)
            .filter(|i| equilibrium.rows.iter().any(|row| row.inputs.contains(i)))
            .collect::<Vec<_>>();
        let size = k.saturating_mul(lag + 1).saturating_add(states.len());
        let width = size.max(n).saturating_add(m);
        let work = width
            .saturating_pow(3)
            .saturating_mul(dates.saturating_add(horizons).saturating_add(16))
            .saturating_add(terms.saturating_mul(n));
        check_work(
            work.saturating_mul(1 + 2 * p * p + 4 * p),
            "structural estimation",
        )?;
        check_workspace(
            width
                .saturating_pow(2)
                .saturating_mul(dates)
                .saturating_mul(24)
                .saturating_add(terms.saturating_mul(4))
                .saturating_add(width.saturating_pow(2).saturating_mul(lag + 1))
                .saturating_add(
                    (1 + 2 * size)
                        .saturating_mul(m)
                        .saturating_mul(m)
                        .saturating_mul(p + 1)
                        .saturating_mul(6),
                ),
        )?;
        if !spec.shock_scales.is_empty() && spec.shock_scales.len() != k {
            return Err(invalid("shock scales must cover all shocks"));
        }
        check_names(
            &spec
                .observables
                .iter()
                .map(|v| v.name.clone())
                .collect::<Vec<_>>(),
            false,
        )?;
        check_names(
            &spec
                .shock_scales
                .iter()
                .map(|v| v.shock.clone())
                .collect::<Vec<_>>(),
            false,
        )?;
        let mut scales = vec![1.; k];
        for scale in &spec.shock_scales {
            let j = spec
                .model
                .shocks
                .iter()
                .position(|v| v == &scale.shock)
                .ok_or_else(|| invalid("unknown innovation scale"))?;
            if scale.sd <= 0. || !scale.sd.is_finite() {
                return Err(invalid("shock scale must be positive and finite"));
            }
            scales[j] = scale.sd;
        }
        let mut sample = Self {
            terms: vec![],
            offset: vec![0.; m],
            demean: vec![false; m],
            error: vec![0.; m * m],
            y: vec![0.; dates * m],
            observed: vec![false; dates * m],
            scales,
            centers: vec![0.; m],
            size,
            states,
            lag,
            work,
        };
        for (i, obs) in spec.observables.iter().enumerate() {
            sample.terms.push(
                obs.terms
                    .iter()
                    .map(|v| {
                        Ok(Term {
                            variable: spec
                                .model
                                .variables
                                .iter()
                                .position(|a| a.name == v.variable)
                                .ok_or_else(|| invalid("unknown measurement variable"))?,
                            shift: v.shift,
                            weight: v.weight,
                        })
                    })
                    .collect::<Result<_>>()?,
            );
            sample.error[i * m + i] = obs.error_sd * obs.error_sd;
            sample.demean[i] = obs.demean;
            if !obs.demean {
                sample.offset[i] = obs.offset;
            }
            let mut cells = vec![];
            for (t, row) in spec.data.iter().enumerate() {
                if let Some(x) = row[i] {
                    let y = x - obs.trend * t as f64 - if obs.demean { obs.offset } else { 0. };
                    sample.observed[t * m + i] = true;
                    sample.y[t * m + i] = y;
                    cells.push(y);
                }
            }
            if cells.is_empty() {
                return Err(invalid("each measurement needs an observed cell"));
            }
            if obs.demean {
                sample.centers[i] = neumaier_sum(cells.iter().copied())? / cells.len() as f64;
                for t in 0..dates {
                    if sample.observed[t * m + i] {
                        sample.y[t * m + i] -= sample.centers[i];
                    }
                }
            }
        }
        check_finite(&sample.y)?;
        Ok(sample)
    }

    // The state stores only lagged policy inputs before the oldest
    // measurement lag, then standardized shocks through today. This avoids
    // stacking exactly dependent controls and shocks in a joint covariance.
    pub(super) fn system(
        &self,
        p: &Mat,
        b: &Mat,
        levels: &[f64],
    ) -> Result<(LinearStateSpec, Mat)> {
        let (n, k) = b.shape();
        let d = self.size;
        let r = self.states.len();
        let m = self.terms.len();
        let impact = Mat::from_fn(n, k, |i, j| b[(i, j)] * self.scales[j]);
        let mut map = Mat::zeros(n, d);
        for (i, &j) in self.states.iter().enumerate() {
            map.column_mut(i).copy_from(&p.column(j));
        }
        map.view_mut((0, r), (n, k)).copy_from(&impact);
        let mut a = Mat::zeros(d, d);
        for (i, &j) in self.states.iter().enumerate() {
            a.row_mut(i).copy_from(&map.row(j));
        }
        for i in r..d - k {
            a[(i, i + k)] = 1.;
        }
        let mut covariance = Mat::zeros(d, d);
        for j in d - k..d {
            covariance[(j, j)] = 1.;
        }
        let mut previous = Vec::with_capacity(self.lag);
        for lag in 1..=self.lag {
            let next = p * &map;
            previous.push(map);
            map = next;
            map.view_mut((0, r + lag * k), (n, k)).copy_from(&impact);
        }
        let mut h = Mat::zeros(m, d);
        let mut offset = self.offset.clone();
        for (i, terms) in self.terms.iter().enumerate() {
            for term in terms {
                let j = term.variable;
                if !self.demean[i] {
                    offset[i] += term.weight * levels[j];
                }
                let row = if term.shift < 0 {
                    previous[self.lag - term.shift.unsigned_abs() as usize]
                        .row(j)
                        .into_owned()
                } else if term.shift == 0 {
                    map.row(j).into_owned()
                } else {
                    let mut row = p.row(j).into_owned();
                    for _ in 1..term.shift {
                        row *= p;
                    }
                    row * &map
                };
                for c in 0..d {
                    h[(i, c)] += term.weight * row[c];
                }
            }
        }
        let system = KalmanSpec {
            initial_mean: vec![0.; d],
            initial_covariance: vec![0.; d * d],
            transition: flat(&a),
            state_offset: vec![0.; d],
            process_covariance: flat(&covariance),
            observation: flat(&h),
            observation_offset: offset,
            measurement_covariance: self.error.clone(),
            horizon: 0,
        };
        Ok((
            LinearStateSpec {
                system,
                y: self.y.clone(),
                observed: self.observed.clone(),
                initialization: StateInitialization::Stationary,
                cross: None,
                observation_path: None,
                regularization: 0.,
            },
            map,
        ))
    }
}
pub(super) struct History {
    pub levels: Vec<f64>,
    pub shocks: Vec<f64>,
    pub initial: Vec<f64>,
    pub contributions: Vec<f64>,
}
pub(super) fn history(
    p: &Mat,
    map: &Mat,
    levels: &[f64],
    k: usize,
    fit: &LinearStateFit,
) -> Result<History> {
    let d = fit.states.states;
    let n = levels.len();
    let b = map.columns(d - k, k);
    let mut h = History {
        levels: vec![],
        shocks: vec![],
        initial: vec![],
        contributions: vec![],
    };
    let mut effects = Mat::zeros(n, k);
    let mut initial = DVector::zeros(n);
    for (t, row) in fit.states.smoothed_mean.chunks_exact(d).enumerate() {
        let shocks = &row[d - k..];
        let current = map * DVector::from_column_slice(row);
        let row = current.as_slice();
        h.shocks.extend_from_slice(shocks);
        effects = p * effects;
        for i in 0..n {
            for j in 0..k {
                effects[(i, j)] += b[(i, j)] * shocks[j];
            }
            h.levels.push(levels[i] + row[i]);
        }
        if t == 0 {
            initial = DVector::from_column_slice(&row[..n]) - effects.column_sum();
        } else {
            initial = p * initial;
        }
        for i in 0..n {
            if (row[i] - initial[i] - effects.row(i).sum()).abs()
                > 1e-7 * (1. + row[i].abs() + initial[i].abs() + effects.row(i).abs().sum())
            {
                return Err(invalid("historical reconstruction failed"));
            }
        }
        h.initial.extend_from_slice(initial.as_slice());
        h.contributions.extend(flat(&effects));
    }
    check_finite(h.levels.iter().chain(&h.initial).chain(&h.contributions))?;
    Ok(h)
}
