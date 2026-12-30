//! Translate standardized conditional moments and unit shocks into publication units.
//!
//! Rolling measurement rules yield monthly common components and responses.
//! Keep the published-frequency eligibility mask for nowcasts and forecasts.
use super::{
    dynamic::{FactorMethod, FactorSystemSpec, System},
    rank::invalid,
    transition,
};
use crate::{
    KalmanFit, check_finite, ensure_finite_computation, factors::Vintage, normal_critical,
};
use finstack_quant_core::{
    Result,
    math::{
        elementary::log,
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Dated latent estimates and observation projections at one information cutoff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorSystemFit {
    /// Estimation method applied to the training panel.
    pub method: FactorMethod,
    /// Observation labels in the input series order shared by the measurement arrays.
    pub names: Vec<String>,
    /// First monthly ordinal of all historical paths.
    pub first_month: i32,
    /// Inclusive information cutoff in days since the Unix epoch.
    pub cutoff: i32,
    /// Selected publication IDs by month and series, absent for missing cells.
    pub source_ids: Vec<Vec<Option<String>>>,
    /// Training means in original units, one per observed series.
    pub means: Vec<f64>,
    /// Training sample standard deviations in the same order and units as `means`.
    pub scales: Vec<f64>,
    /// Original-unit slopes by series and factor before time aggregation.
    pub loadings: Vec<Vec<f64>>,
    /// Factor transition coefficients by lag starting at one, response, then predictor.
    pub transition: Vec<Vec<Vec<f64>>>,
    /// Factor innovation covariance in factor order, using the ML divisor.
    pub innovation_covariance: Vec<Vec<f64>>,
    /// Largest absolute factor companion root, evaluated at the fitted transition.
    pub spectral_radius: f64,
    /// True if all factor companion roots lie strictly within the stability boundary.
    pub stable: bool,
    /// Predictive factor means by future month and factor.
    pub factor_forecasts: Vec<Vec<f64>>,
    /// Predictive factor covariance by future month, factor and factor.
    pub factor_forecast_covariance: Vec<Vec<Vec<f64>>>,
    /// Own-lag coefficient at lag one per common factor.
    pub persistence: Vec<f64>,
    /// AR(1) coefficients by series, absent for series without a latent error state.
    pub idiosyncratic_ar: Vec<Option<f64>>,
    /// Optional monthly idiosyncratic innovation variance in squared publication units.
    pub idiosyncratic_variance: Vec<Option<f64>>,
    /// White measurement variances in squared publication units.
    pub noise: Vec<f64>,
    /// Filtered paths by month then factor, conditional on fitted parameters.
    pub filtered: Vec<Vec<f64>>,
    /// Smoothed paths by month then factor, using all selected publications.
    pub smoothed: Vec<Vec<f64>>,
    /// Smoothed common levels with training means, by month and series. Quarterly windows roll monthly.
    pub common: Vec<Vec<f64>>,
    /// Conditional measurement means by date and series, absent outside eligible months.
    /// Known releases retain their selected values.
    pub nowcasts: Vec<Vec<Option<f64>>>,
    /// Corresponding variances in squared publication units, zero for published observations.
    pub variance: Vec<Vec<Option<f64>>>,
    /// Forecasts by future month and series, absent outside eligible months.
    pub forecasts: Vec<Vec<Option<f64>>>,
    /// Pointwise Gaussian lower endpoints including future observation noise.
    pub lower: Vec<Vec<Option<f64>>>,
    /// Pointwise Gaussian upper endpoints including future observation noise.
    pub upper: Vec<Vec<Option<f64>>>,
    /// Responses to unit orthogonal innovations from impact, month by factor by shock.
    pub latent_responses: Vec<Vec<Vec<f64>>>,
    /// Responses in original units by month, series and shock. Quarterly windows roll monthly.
    pub responses: Vec<Vec<Vec<f64>>>,
    /// Observed Gaussian log likelihood in original measurement units.
    pub log_likelihood: f64,
    /// Completed EM updates. Zero for a two-step fit.
    pub iterations: usize,
}

fn finite(x: f64) -> Result<f64> {
    ensure_finite_computation(x, "unrepresentable factor projection")
}

pub(super) fn report(
    s: &FactorSystemSpec,
    v: &Vintage<'_>,
    sys: &System,
    f: &KalmanFit,
    means: Vec<f64>,
    scales: Vec<f64>,
    iterations: usize,
) -> Result<FactorSystemFit> {
    let (m, n, k, r, h) = (v.width, v.months, f.states, s.model.factors, s.horizon);
    let model = &sys.model;
    let paths = |x: &[f64]| {
        x.chunks_exact(k)
            .map(|row| row[..r].to_vec())
            .collect::<Vec<_>>()
    };
    let mut log_likelihood = f.log_likelihood;
    let mut loadings = vec![vec![0.; r]; m];
    let mut noise = vec![0.; m];
    let mut idiosyncratic_ar = vec![None; m];
    let mut idiosyncratic_variance = vec![None; m];
    let mut common = vec![vec![0.; m]; n];
    let mut nowcasts = vec![vec![None; m]; n];
    let mut variance = nowcasts.clone();
    let mut forecasts = vec![vec![None; m]; h];
    let mut lower = forecasts.clone();
    let mut upper = forecasts.clone();
    let critical = normal_critical(s.level)?;
    let month = |t: usize| {
        i32::try_from(i64::from(v.first_month) + t as i64)
            .map_err(|_| invalid("factor month overflow"))
    };
    for (j, series) in s.model.series.iter().enumerate() {
        let scale = scales[j];
        let z = &model.observation[j * k..(j + 1) * k];
        let row = DVector::from_column_slice(z);
        let weight = series.aggregation.weights()[0];
        for c in 0..r {
            loadings[j][c] = finite(z[c] * scale / weight)?
        }
        noise[j] = finite(model.measurement_covariance[j * (m + 1)] * scale * scale)?;
        if let Some(id) = sys.ids[j] {
            idiosyncratic_ar[j] = Some(model.transition[id * (k + 1)]);
            idiosyncratic_variance[j] = Some(finite(
                model.process_covariance[id * (k + 1)] * scale * scale,
            )?);
        }
        for t in 0..n {
            let state = &f.smoothed_mean[t * k..(t + 1) * k];
            let common_part = neumaier_sum(
                z.iter()
                    .zip(state)
                    .enumerate()
                    .filter(|(a, _)| a % sys.width < r)
                    .map(|(_, (&b, &x))| b * x),
            )?;
            common[t][j] = finite(means[j] + scale * common_part)?;
            if !series.aggregation.eligible(month(t)?) {
                continue;
            }
            let (mu, var) = if let Some(release) = v.cells[t * m + j] {
                log_likelihood -= log(scale);
                (release.value, 0.)
            } else {
                let p = DMatrix::from_row_slice(
                    k,
                    k,
                    &f.smoothed_covariance[t * k * k..(t + 1) * k * k],
                );
                let mu = scaled_dot(z, state)?;
                let var = finite(noise[j] + row.dot(&(p * &row)) * scale * scale)?;
                if var <= 0. {
                    return Err(invalid("unresolved factor prediction variance"));
                }
                (finite(means[j] + scale * mu)?, var)
            };
            nowcasts[t][j] = Some(mu);
            variance[t][j] = Some(var);
        }
        for t in 0..h {
            if series.aggregation.eligible(month(n + t)?) {
                let mu = finite(means[j] + scale * f.forecast_mean[t * m + j])?;
                let bound =
                    critical * scale * f.forecast_covariance[t * m * m + j * (m + 1)].sqrt();
                forecasts[t][j] = Some(mu);
                lower[t][j] = Some(finite(mu - bound)?);
                upper[t][j] = Some(finite(mu + bound)?)
            }
        }
    }
    let summary = transition::summarize(sys, f, r, h)?;
    let mut latent_responses = vec![vec![vec![0.; r]; r]; h + 1];
    let mut responses = vec![vec![vec![0.; r]; m]; h + 1];
    let transition = DMatrix::from_row_slice(k, k, &model.transition);
    let measurement = DMatrix::from_row_slice(m, k, &model.observation);
    let mut state = DMatrix::zeros(k, r);
    state.rows_mut(0, r).copy_from(&summary.impact);
    for (a, b) in latent_responses.iter_mut().zip(&mut responses) {
        let impact = &measurement * &state;
        for (j, row) in a.iter_mut().enumerate() {
            *row = state.row(j).iter().copied().collect()
        }
        for (j, row) in b.iter_mut().enumerate() {
            *row = impact.row(j).iter().map(|v| v * scales[j]).collect()
        }
        state = &transition * state;
    }
    check_finite(
        responses
            .iter()
            .chain(&latent_responses)
            .flatten()
            .flatten(),
    )?;
    Ok(FactorSystemFit {
        method: s.method,
        names: v.names.clone(),
        first_month: v.first_month,
        cutoff: s.model.cutoff,
        source_ids: v
            .cells
            .chunks_exact(m)
            .map(|row| row.iter().map(|x| x.map(|v| v.id.clone())).collect())
            .collect(),
        means,
        scales,
        loadings,
        transition: summary.lags,
        innovation_covariance: summary.covariance,
        spectral_radius: summary.radius,
        stable: summary.radius < crate::series::var::ROOT_LIMIT,
        factor_forecasts: summary.forecasts,
        factor_forecast_covariance: summary.forecast_covariance,
        persistence: (0..r).map(|c| model.transition[c * (k + 1)]).collect(),
        idiosyncratic_ar,
        idiosyncratic_variance,
        noise,
        filtered: paths(&f.filtered_mean),
        smoothed: paths(&f.smoothed_mean),
        common,
        nowcasts,
        variance,
        forecasts,
        lower,
        upper,
        latent_responses,
        responses,
        log_likelihood: finite(log_likelihood)?,
        iterations,
    })
}
