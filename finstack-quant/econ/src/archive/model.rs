//! Split data and settings for informative diffs. Rebuild numerical workspaces
//! and reports from the production specifications rather than trusting cached fits.
use super::{
    format::{MAX_BYTES, canonical, hash, invalid},
    types::*,
};
use crate::{BvarDraw, GeneratorSource};
use finstack_quant_core::Result;
use serde::{Deserialize, Serialize};

fn fingerprint(value: &impl Serialize) -> Result<String> {
    Ok(hash(&canonical(value, MAX_BYTES)?))
}

fn settings(value: &impl Serialize) -> Result<String> {
    String::from_utf8(canonical(value, 65536)?).map_err(invalid)
}

fn check_design(rows: usize, columns: usize, len: usize) -> Result<usize> {
    if rows.checked_mul(columns) != Some(len) {
        return Err(invalid("regression design shape mismatch"));
    }
    Ok(rows)
}

impl StudyEntry {
    /// Check layouts before fitting or regenerating draws. Each scalar in a
    /// retained numeric JSON array consumes at least two encoded bytes.
    pub(super) fn check_layout(&self, retained: Option<&[BvarDraw]>) -> Result<()> {
        let cells = match &self.input {
            StudyInput::Regression { spec, x, y, .. } => {
                check_design(y.len(), spec.names.len(), x.len())?
            }
            StudyInput::Logit { spec, x, y, .. } => {
                check_design(y.len(), spec.names.len(), x.len())?
            }
            StudyInput::Robust { spec, x, y, .. } => {
                check_design(y.len(), spec.names.len(), x.len())?
            }
            StudyInput::Quantile { spec, x, y, .. } => {
                check_design(y.len(), spec.names.len(), x.len())?
                    .saturating_mul(spec.quantiles.len())
            }
            StudyInput::Pca { spec, x, project } => {
                let k = spec.names.len();
                if k == 0
                    || !x.len().is_multiple_of(k)
                    || project.as_ref().is_some_and(|v| !v.len().is_multiple_of(k))
                {
                    return Err(invalid("incomplete principal component row"));
                }
                x.len()
            }
            StudyInput::Arima { spec, y } => y.len().saturating_add(spec.horizon),
            StudyInput::Ardl {
                spec,
                x,
                y,
                periods,
                ..
            } => {
                if y.len() != periods.len() {
                    return Err(invalid("ARDL outcome and calendar lengths disagree"));
                }
                check_design(y.len(), spec.names.len(), x.len())?
            }
            StudyInput::Kalman { spec, y } => {
                let m = spec.observation_offset.len();
                let k = spec.initial_mean.len();
                if m == 0 || k == 0 || !y.len().is_multiple_of(m) {
                    return Err(invalid(
                        "invalid Kalman dimensions or incomplete date block",
                    ));
                }
                (y.len() / m)
                    .saturating_mul(k)
                    .saturating_mul(k)
                    .saturating_add(spec.horizon.saturating_mul(m).saturating_mul(m))
            }
            StudyInput::Garch { y, forecast, .. } => {
                y.len().saturating_add(forecast.map_or(0, |f| f.horizon))
            }
            StudyInput::Series { spec, x } => {
                let k = spec.names.len();
                if k == 0 || !x.len().is_multiple_of(k) {
                    return Err(invalid("incomplete time-series row"));
                }
                spec.horizon.saturating_mul(k).saturating_mul(k)
            }
            StudyInput::Structural(spec) => {
                let model = &spec.policy.model;
                spec.horizon
                    .saturating_mul(model.variables.len())
                    .saturating_mul(model.shocks.len())
            }
            StudyInput::Posterior(spec) => {
                let model = &spec.model;
                let k = model.names.len();
                if !spec.retain_draws || k == 0 || !spec.x.len().is_multiple_of(k) {
                    return Err(invalid("posterior requires complete rows and retain_draws"));
                }
                let coefficients = k.saturating_mul(
                    k.saturating_mul(model.lags)
                        .saturating_add(usize::from(model.intercept)),
                );
                let covariance = k.saturating_mul(k);
                let forecasts = k.saturating_mul(model.horizon);
                if let Some(draws) = retained
                    && (draws.len() != spec.draws
                        || draws.iter().any(|d| {
                            d.coefficients.len() != coefficients
                                || d.covariance.len() != covariance
                                || d.innovations.len() != forecasts
                                || d.forecasts.len() != forecasts
                        }))
                {
                    return Err(invalid("posterior draw shape mismatch"));
                }
                coefficients
                    .saturating_add(covariance)
                    .saturating_add(forecasts.saturating_mul(2))
                    .saturating_mul(spec.draws)
            }
            StudyInput::Generator(spec) => spec.observations.saturating_add(spec.burn_in),
            StudyInput::Data(spec) => spec.rows.len(),
            StudyInput::Report(_) => 0,
        };
        if cells > MAX_BYTES / 2 {
            return Err(invalid("replay dimensions exceed archive byte limit"));
        }
        if !matches!(self.input, StudyInput::Posterior(_))
            && retained.is_some_and(|d| !d.is_empty())
        {
            return Err(invalid("unexpected posterior block"));
        }
        Ok(())
    }

    pub(super) fn describe(&self) -> Result<StudyDescriptor> {
        let mut seed = None;
        let (method, shape, order, options, data) = match &self.input {
            StudyInput::Regression {
                spec,
                x,
                y,
                predict,
            } => (
                StudyMethod::Regression,
                vec![y.len(), spec.names.len()],
                spec.names.clone(),
                settings(spec)?,
                fingerprint(&(x, y, predict))?,
            ),
            StudyInput::Logit {
                spec,
                x,
                y,
                predict,
            } => (
                StudyMethod::Logit,
                vec![y.len(), spec.names.len()],
                spec.names.clone(),
                settings(spec)?,
                fingerprint(&(x, y, predict))?,
            ),
            StudyInput::Robust {
                spec,
                x,
                y,
                predict,
            } => {
                seed = spec.bootstrap.as_ref().map(|b| b.seed.to_string());
                (
                    StudyMethod::Robust,
                    vec![y.len(), spec.names.len()],
                    spec.names.clone(),
                    settings(spec)?,
                    fingerprint(&(x, y, predict))?,
                )
            }
            StudyInput::Quantile {
                spec,
                x,
                y,
                predict,
            } => {
                seed = spec.bootstrap.as_ref().map(|b| b.seed.to_string());
                (
                    StudyMethod::Quantile,
                    vec![y.len(), spec.names.len()],
                    spec.names.clone(),
                    settings(spec)?,
                    fingerprint(&(x, y, predict))?,
                )
            }
            StudyInput::Pca { spec, x, project } => (
                StudyMethod::Pca,
                vec![x.len() / spec.names.len().max(1), spec.names.len()],
                spec.names.clone(),
                settings(spec)?,
                fingerprint(&(x, project))?,
            ),
            StudyInput::Arima { spec, y } => (
                StudyMethod::Arima,
                vec![y.len()],
                vec![],
                settings(spec)?,
                fingerprint(y)?,
            ),
            StudyInput::Ardl {
                spec,
                x,
                y,
                periods,
                predict,
            } => (
                StudyMethod::Ardl,
                vec![y.len(), spec.names.len()],
                spec.names.clone(),
                settings(&(spec, predict.as_ref().map(|p| p.end)))?,
                fingerprint(&(
                    x,
                    y,
                    periods,
                    predict.as_ref().map(|p| (&p.history, &p.drivers)),
                ))?,
            ),
            StudyInput::Kalman { spec, y } => {
                let m = spec.observation_offset.len();
                (
                    StudyMethod::Kalman,
                    vec![y.len() / m.max(1), m, spec.initial_mean.len()],
                    vec![],
                    settings(spec)?,
                    fingerprint(y)?,
                )
            }
            StudyInput::Garch { spec, y, forecast } => {
                seed = forecast.map(|v| v.seed.to_string());
                (
                    StudyMethod::Garch,
                    vec![y.len()],
                    vec![],
                    settings(&(spec, forecast))?,
                    fingerprint(y)?,
                )
            }
            StudyInput::Series { spec, x } => (
                StudyMethod::Series,
                vec![x.len() / spec.names.len().max(1), spec.names.len()],
                spec.names.clone(),
                settings(spec)?,
                fingerprint(x)?,
            ),
            StudyInput::Posterior(s) => {
                let k = s.model.names.len();
                seed = Some(s.seed.to_string());
                (
                    StudyMethod::Posterior,
                    vec![s.x.len() / k.max(1), k, s.draws],
                    s.model.names.clone(),
                    settings(&(
                        &s.model,
                        &s.own_lag,
                        &s.tightness,
                        s.decay,
                        &s.scales,
                        s.draws,
                        s.retain_draws,
                    ))?,
                    fingerprint(&(&s.x, &s.actuals))?,
                )
            }
            StudyInput::Structural(s) => {
                let model = &s.policy.model;
                (
                    StudyMethod::Structural,
                    vec![
                        s.innovations.len(),
                        model.variables.len(),
                        model.shocks.len(),
                        s.horizon,
                    ],
                    model.variables.iter().map(|v| v.name.clone()).collect(),
                    settings(&(&s.policy, s.horizon))?,
                    fingerprint(&(&s.innovations, &s.dates, &s.initial))?,
                )
            }
            StudyInput::Data(s) => {
                let columns = if s.select.is_empty() {
                    s.columns.keys().cloned().collect()
                } else {
                    s.select.clone()
                };
                (
                    StudyMethod::Data,
                    vec![s.rows.len(), s.columns.len()],
                    columns,
                    settings(&(
                        s.origin,
                        s.data_cutoff,
                        s.as_of,
                        s.frequency,
                        s.lag,
                        s.lead,
                        &s.peers,
                        &s.select,
                        &s.missing,
                        s.common_sample,
                    ))?,
                    fingerprint(&(&s.rows, &s.columns))?,
                )
            }
            StudyInput::Generator(s) => {
                let (replicate, data) = match &s.source {
                    GeneratorSource::Seeded {
                        seed: value,
                        replicate,
                    } => {
                        seed = Some(value.clone());
                        (Some(*replicate), fingerprint(&s.mask)?)
                    }
                    GeneratorSource::Fixed { innovations } => {
                        (None, fingerprint(&(innovations, &s.mask))?)
                    }
                };
                (
                    StudyMethod::Generator,
                    vec![s.observations],
                    vec![],
                    settings(&(&s.design, s.burn_in, replicate))?,
                    data,
                )
            }
            StudyInput::Report(s) => {
                let (rows, order) = s.model.archive_axes();
                (
                    StudyMethod::Report,
                    vec![rows, order.len()],
                    order,
                    settings(&(&s.options, &s.scope))?,
                    fingerprint(&s.model)?,
                )
            }
        };
        let input = canonical(&self.input, MAX_BYTES)?;
        if serde_json::from_slice::<StudyInput>(&input).map_err(invalid)? != self.input {
            return Err(invalid("input is not losslessly representable"));
        }
        Ok(StudyDescriptor {
            key: self.key.clone(),
            method,
            method_version: 1,
            shape,
            order,
            seed,
            settings: options,
            functions: self.functions.clone(),
            data_sha256: data,
            specification_sha256: hash(&input),
            completed: true,
        })
    }

    pub(super) fn replay(&self, retained: Option<Vec<BvarDraw>>) -> Result<StudyResult> {
        Ok(match &self.input {
            StudyInput::Regression {
                spec,
                x,
                y,
                predict,
            } => {
                let fit = crate::linear(x, y, spec)?;
                let prediction = predict
                    .as_ref()
                    .map(|new| crate::predict(&fit, new, &spec.names).map(Box::new))
                    .transpose()?;
                StudyResult::Regression {
                    fit: Box::new(fit),
                    prediction,
                }
            }
            StudyInput::Logit {
                spec,
                x,
                y,
                predict,
            } => {
                let fit = crate::logit(x, y, spec)?;
                let prediction = predict
                    .as_ref()
                    .map(|new| crate::predict_logit(&fit, new, &spec.names))
                    .transpose()?;
                StudyResult::Logit {
                    fit: Box::new(fit),
                    prediction,
                }
            }
            StudyInput::Robust {
                spec,
                x,
                y,
                predict,
            } => {
                let fit = crate::robust(x, y, spec)?;
                let prediction = predict
                    .as_ref()
                    .map(|new| crate::predict_robust(&fit, new, &spec.names))
                    .transpose()?;
                StudyResult::Robust {
                    fit: Box::new(fit),
                    prediction,
                }
            }
            StudyInput::Quantile {
                spec,
                x,
                y,
                predict,
            } => {
                let fit = crate::quantile(x, y, spec)?;
                let prediction = predict
                    .as_ref()
                    .map(|new| crate::predict_quantile(&fit, new, &spec.names).map(Box::new))
                    .transpose()?;
                StudyResult::Quantile {
                    fit: Box::new(fit),
                    prediction,
                }
            }
            StudyInput::Pca { spec, x, project } => {
                let fit = crate::pca(x, spec)?;
                let projection = project
                    .as_ref()
                    .map(|new| crate::project_pca(&fit, new, &spec.names))
                    .transpose()?;
                StudyResult::Pca {
                    fit: Box::new(fit),
                    projection,
                }
            }
            StudyInput::Arima { spec, y } => StudyResult::Arima(Box::new(crate::arima(y, spec)?)),
            StudyInput::Ardl {
                spec,
                x,
                y,
                periods,
                predict,
            } => {
                let fit = crate::ardl(x, y, periods, spec)?;
                let prediction = predict
                    .as_ref()
                    .map(|s| crate::predict_ardl(&fit, s).map(Box::new))
                    .transpose()?;
                StudyResult::Ardl {
                    fit: Box::new(fit),
                    prediction,
                }
            }
            StudyInput::Kalman { spec, y } => {
                StudyResult::Kalman(Box::new(crate::kalman(y, spec)?))
            }
            StudyInput::Garch { spec, y, forecast } => {
                let fit = crate::garch(y, spec)?;
                let forecast = forecast
                    .as_ref()
                    .map(|s| crate::volatility_forecast(&fit, s).map(Box::new))
                    .transpose()?;
                StudyResult::Garch {
                    fit: Box::new(fit),
                    forecast,
                }
            }
            StudyInput::Series { spec, x } => StudyResult::Series(Box::new(crate::var(x, spec)?)),
            StudyInput::Structural(spec) => {
                StudyResult::Structural(Box::new(crate::dynamics(spec)?))
            }
            StudyInput::Data(spec) => StudyResult::Data(Box::new(crate::prepare_sample(spec)?)),
            StudyInput::Report(spec) => StudyResult::Report(Box::new(crate::report(spec)?)),
            StudyInput::Generator(spec) => {
                StudyResult::Generator(Box::new(crate::generate_sample(spec)?))
            }
            StudyInput::Posterior(spec) => {
                StudyResult::Posterior(Box::new(crate::bayesian::bvar_with_draws(spec, retained)?))
            }
        })
    }
}

impl StudyResult {
    pub(super) fn draws(&self) -> &[BvarDraw] {
        match self {
            Self::Posterior(fit) => &fit.draws,
            _ => &[],
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Payload {
    pub entry: StudyEntry,
    pub draws: Vec<BvarDraw>,
}

pub(super) fn encode(entry: &StudyEntry, draws: &[BvarDraw]) -> Result<Vec<u8>> {
    #[derive(Serialize)]
    struct Borrowed<'a> {
        entry: &'a StudyEntry,
        draws: &'a [BvarDraw],
    }
    canonical(&Borrowed { entry, draws }, MAX_BYTES)
}
