//! Constrained EM with fixed initialization and factor innovation scales.
//!
//! Keep training transformations tied to the selected observations. A trailing
//! month with no release can extend state predictions without adding a new
//! observation to the fitted likelihood.

use super::{DynamicFactorFit, DynamicFactorSpec, FactorAggregation, Vintage, invalid};
use crate::{
    KalmanFit, KalmanSpec, PcaSpec,
    checks::{ensure_finite_computation, map_core_numeric},
    kalman, pca,
};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        stats::{mean, std_dev},
        summation::{NeumaierAccumulator, neumaier_sum, scaled_dot},
    },
};
use nalgebra::{DMatrix, DVector};

pub(super) struct Estimated {
    pub(super) fit: KalmanFit,
    pub(super) system: KalmanSpec,
    pub(super) means: Vec<f64>,
    pub(super) scales: Vec<f64>,
    loadings: DMatrix<f64>,
    iterations: usize,
}

const FINITE_ERROR: &str = "Dynamic factor moments exceeded finite range";

fn standardize(v: &Vintage<'_>, means: &[f64], scales: &[f64]) -> Vec<Option<f64>> {
    v.cells
        .iter()
        .enumerate()
        .map(|(i, cell)| {
            let j = i % v.width;
            cell.map(|row| (row.value - means[j]) / scales[j])
        })
        .collect()
}

impl Estimated {
    pub(super) fn filter(&self, data: &Vintage<'_>) -> Result<KalmanFit> {
        kalman(&standardize(data, &self.means, &self.scales), &self.system)
    }

    // Conditional measurement moments at an arbitrary point of this vintage.
    pub(super) fn moments(
        &self,
        v: &Vintage<'_>,
        index: usize,
        fit: &KalmanFit,
    ) -> Result<(f64, f64)> {
        if let Some(row) = v.cells[index] {
            return Ok((row.value, 0.));
        }
        let j = index % v.width;
        let t = index / v.width;
        let k = fit.states;
        let loading = DVector::from_column_slice(&self.system.observation[j * k..(j + 1) * k]);
        let m = DVector::from_column_slice(&fit.smoothed_mean[t * k..(t + 1) * k]);
        let p = DMatrix::from_row_slice(k, k, &fit.smoothed_covariance[t * k * k..(t + 1) * k * k]);
        let mu = self.means[j] + self.scales[j] * loading.dot(&m);
        let variance = elementary::powi(self.scales[j], 2)
            * (loading.dot(&(p * &loading))
                + self.system.measurement_covariance[j * (v.width + 1)]);
        if variance <= 0. {
            return Err(Error::Computation("Unresolved nowcast variance".into()));
        }
        Ok((
            ensure_finite_computation(mu, FINITE_ERROR)?,
            ensure_finite_computation(variance, FINITE_ERROR)?,
        ))
    }

    pub(super) fn report(&self, v: &Vintage<'_>) -> Result<DynamicFactorFit> {
        let k = self.fit.states;
        let r = self.loadings.ncols();
        let states = |values: &[f64]| values.chunks_exact(k).map(|x| x[..r].to_vec()).collect();
        let mut residual_variance = Vec::with_capacity(v.width);
        let mut loadings = Vec::with_capacity(v.width);
        let mut likelihood = self.fit.log_likelihood;
        for (j, &scale) in self.scales.iter().enumerate() {
            let observed = v.cells.iter().skip(j).step_by(v.width).flatten().count();
            likelihood -= observed as f64 * elementary::log(scale);
            let variance = ensure_finite_computation(
                elementary::powi(scale, 2) * self.system.measurement_covariance[j * (v.width + 1)],
                FINITE_ERROR,
            )?;
            if variance <= 0. {
                return Err(Error::Computation("Unresolved measurement variance".into()));
            }
            residual_variance.push(variance);
            loadings.push(
                self.loadings
                    .row(j)
                    .iter()
                    .map(|x| ensure_finite_computation(x * scale, FINITE_ERROR))
                    .collect::<Result<_>>()?,
            );
        }
        Ok(DynamicFactorFit {
            names: v.names.clone(),
            first_month: v.first_month,
            source_ids: v
                .cells
                .iter()
                .map(|entry| entry.map(|row| row.id.clone()))
                .collect(),
            means: self.means.clone(),
            scales: self.scales.clone(),
            persistence: (0..r)
                .map(|j| self.system.transition[j * (k + 1)])
                .collect(),
            loadings,
            residual_variance,
            filtered: states(&self.fit.filtered_mean),
            smoothed: states(&self.fit.smoothed_mean),
            log_likelihood: ensure_finite_computation(likelihood, FINITE_ERROR)?,
            iterations: self.iterations,
        })
    }
}

// At least one lag is retained so that the smoothed state covariance contains
// the exact lag-one cross moment. Older lags implement temporal aggregation.
fn system(spec: &DynamicFactorSpec) -> KalmanSpec {
    let width = spec.series.len();
    let r = spec.factors;
    let lags = spec
        .series
        .iter()
        .map(|s| s.aggregation.weights().len())
        .max()
        .unwrap_or(1)
        .max(2);
    let k = lags * r;
    let mut model = KalmanSpec {
        initial_mean: vec![0.; k],
        initial_covariance: vec![0.; k * k],
        transition: vec![0.; k * k],
        state_offset: vec![0.; k],
        process_covariance: vec![0.; k * k],
        observation: vec![0.; width * k],
        observation_offset: vec![0.; width],
        measurement_covariance: vec![0.; width * width],
        horizon: 0,
    };
    for i in 0..k {
        model.initial_covariance[i * (k + 1)] = 1.;
        if i < r {
            model.process_covariance[i * (k + 1)] = 1.;
            model.transition[i * (k + 1)] = 0.25;
        } else {
            model.transition[i * (k + 1) - r] = 1.;
        }
    }
    for i in 0..width {
        model.measurement_covariance[i * (width + 1)] = 1.;
    }
    model
}

fn initialize(spec: &DynamicFactorSpec, z: &[Option<f64>]) -> Result<DMatrix<f64>> {
    let columns: Vec<_> = spec
        .series
        .iter()
        .enumerate()
        .filter_map(|(j, s)| (s.aggregation == FactorAggregation::Monthly).then_some(j))
        .collect();
    let matrix: Vec<_> = z
        .chunks_exact(spec.series.len())
        .flat_map(|row| columns.iter().map(|&j| row[j].unwrap_or(0.)))
        .collect();
    let seed = pca(
        &matrix,
        &PcaSpec {
            names: columns
                .iter()
                .map(|&j| spec.series[j].name.clone())
                .collect(),
            standardize: false,
            components: Some(spec.factors),
            threshold: None,
        },
    )?;
    let mut slopes = DMatrix::zeros(spec.series.len(), spec.factors);
    for (i, &j) in columns.iter().enumerate() {
        for c in 0..spec.factors {
            slopes[(j, c)] = seed.loadings[i][c] * seed.eigenvalues[c].sqrt();
        }
    }
    Ok(slopes)
}

fn set_loadings(spec: &DynamicFactorSpec, model: &mut KalmanSpec, slopes: &DMatrix<f64>) {
    let k = model.initial_mean.len();
    for (j, s) in spec.series.iter().enumerate() {
        for (lag, w) in s.aggregation.weights().iter().enumerate() {
            for c in 0..spec.factors {
                model.observation[j * k + lag * spec.factors + c] = w * slopes[(j, c)];
            }
        }
    }
}

// M step. The process variance stays fixed at one. Fit each measurement
// equation on the exact expectation of the weighted lagged state products.
fn maximize(
    spec: &DynamicFactorSpec,
    z: &[Option<f64>],
    fit: &KalmanFit,
    model: &mut KalmanSpec,
    slopes: &mut DMatrix<f64>,
) -> Result<()> {
    let k = fit.states;
    let r = spec.factors;
    for c in 0..r {
        let prev = c + r;
        let mut cross = 0.;
        let mut second = 0.;
        for t in 1..fit.periods {
            let prior = fit.smoothed_mean[t * k + prev];
            cross += fit.smoothed_mean[t * k + c] * prior
                + fit.smoothed_covariance[t * k * k + c * k + prev];
            second += prior * prior + fit.smoothed_covariance[t * k * k + prev * k + prev];
        }
        model.transition[c * (k + 1)] =
            ensure_finite_computation(cross / second, FINITE_ERROR)?.clamp(-0.999, 0.999);
    }
    for (j, data) in spec.series.iter().enumerate() {
        let weights = data.aggregation.weights();
        let mut normal = DMatrix::<f64>::zeros(r, r);
        let mut right = DVector::<f64>::zeros(r);
        let mut count = 0;
        for (t, row) in z.chunks_exact(fit.series).enumerate() {
            let Some(y) = row[j] else { continue };
            count += 1;
            for (a, wa) in weights.iter().enumerate() {
                for c in 0..r {
                    let i = a * r + c;
                    let u = fit.smoothed_mean[t * k + i];
                    right[c] += y * wa * u;
                    for (b, wb) in weights.iter().enumerate() {
                        for d in 0..r {
                            let l = b * r + d;
                            let second = fit.smoothed_covariance[t * k * k + i * k + l]
                                + u * fit.smoothed_mean[t * k + l];
                            normal[(c, d)] += wa * wb * second;
                        }
                    }
                }
            }
        }
        let chol = normal
            .cholesky()
            .ok_or_else(|| invalid("unidentified measurement equation"))?;
        let beta = chol.solve(&right);
        slopes.set_row(j, &beta.transpose());
        // Accumulate E[(y_tj - beta_j' W_j s_t)^2 | Y] directly as nonnegative terms
        // (y_tj - beta_j' W_j s_hat_t)^2 + beta_j' W_j P_t W_j' beta_j to avoid
        // catastrophic cancellation when noise variance is tiny relative to y_tj^2.
        let loading: Vec<f64> = weights
            .iter()
            .flat_map(|&wa| beta.iter().map(move |&bc| wa * bc))
            .collect();
        let width = loading.len();
        let map_err = |error| map_core_numeric("Dynamic factor variance", error);
        let mut total = NeumaierAccumulator::new();
        for (t, row) in z.chunks_exact(fit.series).enumerate() {
            let Some(y) = row[j] else { continue };
            let mean_slice = &fit.smoothed_mean[t * k..t * k + width];
            let cov_slice = &fit.smoothed_covariance[t * k * k..(t + 1) * k * k];
            let predicted = scaled_dot(&loading, mean_slice).map_err(map_err)?;
            let residual = y - predicted;
            total.add(residual * residual).map_err(map_err)?;
            let loading_slice = loading.as_slice();
            let cov_term = neumaier_sum(loading_slice.iter().enumerate().flat_map(|(i, &gi)| {
                loading_slice
                    .iter()
                    .enumerate()
                    .map(move |(l, &gl)| gi * gl * cov_slice[i * k + l])
            }))
            .map_err(map_err)?;
            total.add(cov_term).map_err(map_err)?;
        }
        let variance = ensure_finite_computation(
            total.get_total().map_err(map_err)? / f64::from(count),
            FINITE_ERROR,
        )?;
        if variance < -1e-10 {
            return Err(Error::Computation(
                "Negative EM measurement variance".into(),
            ));
        }
        model.measurement_covariance[j * (fit.series + 1)] = variance.max(1e-8);
    }
    set_loadings(spec, model, slopes);
    Ok(())
}

pub(super) fn estimate(spec: &DynamicFactorSpec, v: &Vintage<'_>) -> Result<Estimated> {
    try_estimate(spec, v)?
        .ok_or_else(|| Error::Computation("Dynamic factor EM exceeded its iteration budget".into()))
}

pub(crate) struct Training {
    pub(crate) means: Vec<f64>,
    pub(crate) scales: Vec<f64>,
    pub(crate) full: Vec<Option<f64>>,
    pub(crate) dates: usize,
}

pub(crate) fn training(spec: &DynamicFactorSpec, v: &Vintage<'_>) -> Result<Training> {
    let mut means = Vec::with_capacity(v.width);
    let mut scales = Vec::with_capacity(v.width);
    for j in 0..v.width {
        let sample: Vec<_> = v
            .cells
            .iter()
            .skip(j)
            .step_by(v.width)
            .flatten()
            .map(|r| r.value)
            .collect();
        if sample.len() <= spec.factors + 1 {
            return Err(invalid(
                "every series needs at least two more observations than the rank",
            ));
        }
        means.push(mean(&sample)?.ok_or_else(|| invalid("empty series"))?);
        scales.push(
            std_dev(&sample)?
                .filter(|x| *x > 0.)
                .ok_or_else(|| invalid("constant series"))?,
        );
    }
    // Trailing months without any published series are pure forecasts.
    // They contribute no likelihood and must not affect PCA initialization,
    // EM convergence or estimates for an earlier date.
    let full = standardize(v, &means, &scales);
    let last = full
        .iter()
        .rposition(Option::is_some)
        .ok_or_else(|| invalid("no observations"))?
        / v.width;
    Ok(Training {
        means,
        scales,
        full,
        dates: last + 1,
    })
}
// Replays distinguish exhausted iterations from a numerical failure.
pub(super) fn try_estimate(spec: &DynamicFactorSpec, v: &Vintage<'_>) -> Result<Option<Estimated>> {
    let Training {
        means,
        scales,
        full,
        dates,
    } = training(spec, v)?;
    let z = &full[..dates * v.width];
    let mut system = system(spec);
    let mut loadings = initialize(spec, z)?;
    set_loadings(spec, &mut system, &loadings);
    let mut fit = kalman(z, &system)?;
    for iterations in 1..=spec.max_iterations {
        maximize(spec, z, &fit, &mut system, &mut loadings)?;
        let next = kalman(z, &system)?;
        let improvement =
            (next.log_likelihood - fit.log_likelihood) / (1. + fit.log_likelihood.abs());
        if improvement < -1e-9 {
            return Err(Error::Computation(
                "EM decreased the observed likelihood".into(),
            ));
        }
        fit = next;
        if improvement.abs() <= spec.tolerance {
            if z.len() < full.len() {
                fit = kalman(&full, &system)?;
            }
            return Ok(Some(Estimated {
                fit,
                system,
                means,
                scales,
                loadings,
                iterations,
            }));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factors::FactorSeries;

    #[test]
    fn noiseless_large_scale_series_keeps_variance_nonnegative() {
        let spec = DynamicFactorSpec {
            series: vec![FactorSeries {
                name: "x".into(),
                aggregation: FactorAggregation::Monthly,
            }],
            releases: vec![],
            first_month: 0,
            last_month: 5,
            cutoff: 0,
            factors: 1,
            max_iterations: 1,
            tolerance: 1e-4,
        };
        let states = [0.3, 0.7, 1.1, 1.3, 1.7, 2.3];
        let z: Vec<Option<f64>> = states.iter().map(|&s| Some(1e5 * s)).collect();
        let k = 2;
        let mut smoothed_mean = vec![0.0; states.len() * k];
        for (t, &s) in states.iter().enumerate() {
            smoothed_mean[t * k] = s;
            smoothed_mean[t * k + 1] = s;
        }
        let fit = KalmanFit {
            periods: states.len(),
            states: k,
            series: 1,
            observed: states.len(),
            log_likelihood: 0.0,
            predicted_mean: vec![],
            predicted_covariance: vec![],
            filtered_mean: vec![],
            filtered_covariance: vec![],
            smoothed_mean,
            smoothed_covariance: vec![0.0; states.len() * k * k],
            forecast_mean: vec![],
            forecast_covariance: vec![],
        };
        let mut model = system(&spec);
        let mut slopes = DMatrix::zeros(1, 1);
        maximize(&spec, &z, &fit, &mut model, &mut slopes).unwrap();
        assert!((slopes[(0, 0)] - 1e5).abs() < 1e-8);
        assert_eq!(model.measurement_covariance[0], 1e-8);
    }

    #[test]
    fn maximize_variance_matches_weighted_multifactor_hand_reference() {
        // r = 2 factors, Average aggregation (3 lags, weights [1/3, 1/3, 1/3]), k = 6.
        // Observed at t = 0 (y = 6) and t = 1 (y = 9); t = 2 is missing with sentinel covariance.
        // Exact hand derivation: normal = [[4, 1], [1, 4]], right = [6, 9], beta = [1, 2],
        // sum[(y - beta' W s_hat)^2 + beta' W P W' beta] = (25 + 14) + (49 + 5) = 93, variance = 46.5.
        let spec = DynamicFactorSpec {
            series: vec![FactorSeries {
                name: "q".into(),
                aggregation: FactorAggregation::Average,
            }],
            releases: vec![],
            first_month: 0,
            last_month: 2,
            cutoff: 0,
            factors: 2,
            max_iterations: 1,
            tolerance: 1e-4,
        };
        let k = 6;
        let mut smoothed_mean = vec![0.0; 3 * k];
        smoothed_mean[0] = 3.0;
        smoothed_mean[k + 1] = 3.0;
        let mut smoothed_covariance = vec![0.0; 3 * k * k];
        let set_sym = |buf: &mut [f64], t: usize, i: usize, j: usize, v: f64| {
            buf[t * k * k + i * k + j] = v;
            buf[t * k * k + j * k + i] = v;
        };
        set_sym(&mut smoothed_covariance, 0, 0, 0, 9.0);
        set_sym(&mut smoothed_covariance, 0, 1, 1, 9.0);
        set_sym(&mut smoothed_covariance, 0, 0, 1, 4.5);
        set_sym(&mut smoothed_covariance, 0, 2, 2, 9.0);
        set_sym(&mut smoothed_covariance, 0, 5, 5, 9.0);
        set_sym(&mut smoothed_covariance, 0, 2, 5, 4.5);
        set_sym(&mut smoothed_covariance, 1, 0, 0, 9.0);
        set_sym(&mut smoothed_covariance, 1, 3, 3, 9.0);
        set_sym(&mut smoothed_covariance, 2, 0, 0, 1e9);
        // Positive lag-1 variances on missing t = 2 keep the AR(1) transition denominator nonzero
        // without entering the measurement equation (since y[2] is None).
        set_sym(&mut smoothed_covariance, 2, 2, 2, 9.0);
        set_sym(&mut smoothed_covariance, 2, 3, 3, 9.0);
        let fit = KalmanFit {
            periods: 3,
            states: k,
            series: 1,
            observed: 2,
            log_likelihood: 0.0,
            predicted_mean: vec![],
            predicted_covariance: vec![],
            filtered_mean: vec![],
            filtered_covariance: vec![],
            smoothed_mean,
            smoothed_covariance,
            forecast_mean: vec![],
            forecast_covariance: vec![],
        };
        let mut model = system(&spec);
        let mut slopes = DMatrix::zeros(1, 2);
        maximize(
            &spec,
            &[Some(6.0), Some(9.0), None],
            &fit,
            &mut model,
            &mut slopes,
        )
        .unwrap();
        assert!((slopes[(0, 0)] - 1.0).abs() < 1e-13);
        assert!((slopes[(0, 1)] - 2.0).abs() < 1e-13);
        assert!((model.measurement_covariance[0] - 46.5).abs() < 1e-12);
    }
}
