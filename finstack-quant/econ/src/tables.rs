//! Table views of econometric results.
//!
//! Each `to_table` lays one result out as a [`TableEnvelope`] in the order the
//! result already holds, so hosts read it as a data frame without reshaping
//! nested records. Absent estimates are nulls; units are those of the result.

use crate::{
    ArdlSimulation, ConditionalVarFit, EventEvaluation, EventMetrics, EventStudyFit,
    FamaMacBethFit, ForecastEvaluation, PredictiveFit, ReversionReport, ReviewMetrics, SignalDelay,
    SignalStudy, VarianceRatioTest, VecmFit,
};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};

fn int(name: &str, values: impl IntoIterator<Item = i64>) -> TableColumn {
    TableColumn::new(name, TableColumnData::Int64(values.into_iter().collect()))
}

fn float(name: &str, values: impl IntoIterator<Item = f64>) -> TableColumn {
    TableColumn::new(name, TableColumnData::Float64(values.into_iter().collect()))
}

fn nullable(name: &str, values: impl IntoIterator<Item = Option<f64>>) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableFloat64(values.into_iter().collect()),
    )
}

fn text(name: &str, values: impl IntoIterator<Item = String>) -> TableColumn {
    TableColumn::new(name, TableColumnData::String(values.into_iter().collect()))
}

fn nullable_text(name: &str, values: impl IntoIterator<Item = Option<String>>) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableString(values.into_iter().collect()),
    )
}

/// The snake_case wire tag of a unit enum variant.
fn tag(value: impl serde::Serialize) -> Result<String> {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(tag)) => Ok(tag),
        _ => Err(Error::Internal("Enum variant has no string tag".into())),
    }
}

fn table(columns: Vec<TableColumn>) -> Result<TableEnvelope> {
    TableEnvelope::new(columns, Default::default())
}

/// One wide block of `names` columns from a flat row-major matrix.
fn wide(names: &[String], values: &[f64], what: &str) -> Result<Vec<TableColumn>> {
    let k = names.len();
    if k == 0 || !values.len().is_multiple_of(k) {
        return Err(Error::Validation(format!(
            "{what} holds {} values, not whole rows of {k} columns",
            values.len()
        )));
    }
    Ok(names
        .iter()
        .enumerate()
        .map(|(j, name)| float(name, values.iter().skip(j).step_by(k).copied()))
        .collect())
}

/// Columns shared by one signal decay row per entry delay.
pub(crate) fn delay_columns(delays: &[&SignalDelay]) -> Vec<TableColumn> {
    let quantile = |delay: &SignalDelay, top: bool| {
        let pick = if top {
            delay.quantiles.last()
        } else {
            delay.quantiles.first()
        };
        pick.and_then(|mean| mean.mean)
    };
    vec![
        int("delay", delays.iter().map(|d| d.delay as i64)),
        int("dates", delays.iter().map(|d| d.spread.n_dates as i64)),
        nullable("ic", delays.iter().map(|d| d.ic.mean)),
        nullable("rank_ic", delays.iter().map(|d| d.rank_ic.mean)),
        nullable("bottom", delays.iter().map(|d| quantile(d, false))),
        nullable("top", delays.iter().map(|d| quantile(d, true))),
        nullable("spread", delays.iter().map(|d| d.spread.mean)),
        nullable("spread_p_value", delays.iter().map(|d| d.spread.p_value)),
    ]
}

impl ConditionalVarFit {
    /// Export the driver means: one row per path and fiscal quarter.
    ///
    /// Columns: `path` (scenario name, `"base"` first), `period` (fiscal
    /// quarter ordinal from each path's `first`), then one column per driver
    /// label in the path's driver order holding its mean in original units.
    /// Rows run in path order, then ascending quarter.
    ///
    /// # Errors
    ///
    /// Returns a validation error when paths disagree on driver labels, a
    /// path's means are not whole quarters, or a label repeats `path` or
    /// `period`.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let names = self.paths.first().map_or(&[][..], |p| p.names.as_slice());
        let mut path = Vec::new();
        let mut period = Vec::new();
        let mut means = Vec::new();
        for p in &self.paths {
            if p.names != names || !p.mean.len().is_multiple_of(names.len().max(1)) {
                return Err(Error::Validation(
                    "Conditional VAR paths must share drivers and hold whole quarters".into(),
                ));
            }
            let quarters = p.mean.len() / names.len().max(1);
            path.extend(std::iter::repeat_n(p.name.clone(), quarters));
            period.extend((0..quarters).map(|q| i64::from(p.first) + q as i64));
            means.extend_from_slice(&p.mean);
        }
        let mut columns = vec![text("path", path), int("period", period)];
        if !names.is_empty() {
            columns.extend(wide(names, &means, "Conditional VAR means")?);
        }
        table(columns)
    }
}

impl ArdlSimulation {
    /// Export one row per simulated forecast quarter.
    ///
    /// Columns: `period` (fiscal quarter ordinal), `p10`, `p50` and `p90`
    /// (simulated percentiles in target units, null when a replication failed),
    /// `negative_frequency` (share of draws strictly below zero), `replications`
    /// and `successful` (attempted and finite paths).
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let steps = &self.steps;
        table(vec![
            int("period", steps.iter().map(|s| i64::from(s.period))),
            nullable("p10", steps.iter().map(|s| s.p10)),
            nullable("p50", steps.iter().map(|s| s.p50)),
            nullable("p90", steps.iter().map(|s| s.p90)),
            nullable(
                "negative_frequency",
                steps.iter().map(|s| s.distribution.negative_frequency),
            ),
            int(
                "replications",
                steps.iter().map(|s| s.distribution.replications as i64),
            ),
            int(
                "successful",
                steps.iter().map(|s| s.distribution.successful as i64),
            ),
        ])
    }
}

impl ForecastEvaluation {
    /// Export model accuracy: one row per comparison summary and model.
    ///
    /// Columns: `issuer`, `target`, `unit`, `slot`, `scenario`, `horizon`
    /// (periods ahead), `matched` (scored origins), `model`, `bias` (mean
    /// forecast minus actual), `mae`, `rmse` (target units) and `coverage`
    /// (share of intervals holding the actual, null without intervals). Rows
    /// follow the summary order, then [`models`](Self::models) order; a
    /// summary without matched observations has no rows.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_scores_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<_> = self
            .summaries
            .iter()
            .flat_map(|summary| {
                self.models.iter().filter_map(move |model| {
                    summary
                        .scores
                        .get(model)
                        .map(|score| (summary, model, score))
                })
            })
            .collect();
        table(vec![
            text("issuer", rows.iter().map(|(s, _, _)| s.issuer.clone())),
            text("target", rows.iter().map(|(s, _, _)| s.target.clone())),
            text("unit", rows.iter().map(|(s, _, _)| s.unit.clone())),
            text("slot", rows.iter().map(|(s, _, _)| s.slot.clone())),
            text("scenario", rows.iter().map(|(s, _, _)| s.scenario.clone())),
            int("horizon", rows.iter().map(|(s, _, _)| i64::from(s.horizon))),
            int("matched", rows.iter().map(|(s, _, _)| s.matched as i64)),
            text("model", rows.iter().map(|(_, m, _)| (*m).clone())),
            float("bias", rows.iter().map(|(_, _, c)| c.bias)),
            float("mae", rows.iter().map(|(_, _, c)| c.mae)),
            float("rmse", rows.iter().map(|(_, _, c)| c.rmse)),
            nullable("coverage", rows.iter().map(|(_, _, c)| c.coverage)),
        ])
    }

    /// Export forecast errors: one row per scheduled comparison and model.
    ///
    /// Columns: `schedule` (scheduled comparison id), `issuer`, `target`,
    /// `period` (target fiscal ordinal), `horizon`, `model`, `error`
    /// (prediction minus the actual selected by the release policy, target
    /// units; null when not scored), `reason` (why the model's attempt is
    /// missing or failed), `actual` (id of the scored actual) and `exclusion`
    /// (why the comparison is outside the sample; null when scored). Rows
    /// follow [`rows`](Self::rows), then [`models`](Self::models) order.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_errors_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<_> = self
            .rows
            .iter()
            .flat_map(|row| (0..self.models.len()).map(move |m| (row, m)))
            .collect();
        let exclusions = rows
            .iter()
            .map(|(r, _)| r.exclusion.map(tag).transpose())
            .collect::<Result<Vec<_>>>()?;
        table(vec![
            text("schedule", rows.iter().map(|(r, _)| r.schedule.id.clone())),
            text(
                "issuer",
                rows.iter().map(|(r, _)| r.schedule.issuer.clone()),
            ),
            text(
                "target",
                rows.iter().map(|(r, _)| r.schedule.target.clone()),
            ),
            int(
                "period",
                rows.iter().map(|(r, _)| i64::from(r.schedule.period)),
            ),
            int("horizon", rows.iter().map(|(r, _)| i64::from(r.horizon))),
            text("model", rows.iter().map(|(_, m)| self.models[*m].clone())),
            nullable(
                "error",
                rows.iter()
                    .map(|(r, m)| r.errors.get(*m).copied().flatten()),
            ),
            nullable_text(
                "reason",
                rows.iter()
                    .map(|(r, m)| r.reasons.get(*m).cloned().flatten()),
            ),
            nullable_text("actual", rows.iter().map(|(r, _)| r.actual_id.clone())),
            nullable_text("exclusion", exclusions),
        ])
    }
}

impl EventEvaluation {
    /// Export review outcomes: one row per group and selection rule.
    ///
    /// Columns: `dimension` (`overall`, `segment`, `vintage` or `grade`),
    /// `group` (the segment, vintage or grade key; `all` for `overall`),
    /// `rule` (`model`, `policy` or `overridden`), `reviewed`, `hits`,
    /// `false_alerts`, `missed`, `precision`, `recall` and `mean_lead_days`
    /// (calendar days from review to event over hits; null without hits).
    /// Rows run overall first, then segments, vintages and grades in key
    /// order, each with the three rules.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let groups = std::iter::once(("overall", "all", &self.overall))
            .chain(
                self.segments
                    .iter()
                    .map(|(k, m)| ("segment", k.as_str(), m)),
            )
            .chain(
                self.vintages
                    .iter()
                    .map(|(k, m)| ("vintage", k.as_str(), m)),
            )
            .chain(self.grades.iter().map(|(k, m)| ("grade", k.as_str(), m)));
        let rules = |m: &'_ EventMetrics| -> [(&'static str, ReviewMetrics); 3] {
            [
                ("model", m.model),
                ("policy", m.policy),
                ("overridden", m.overridden),
            ]
        };
        let rows: Vec<(&str, &str, &str, ReviewMetrics)> = groups
            .flat_map(|(dimension, group, metrics)| {
                rules(metrics)
                    .into_iter()
                    .map(move |(rule, review)| (dimension, group, rule, review))
            })
            .collect();
        table(vec![
            text("dimension", rows.iter().map(|r| r.0.to_owned())),
            text("group", rows.iter().map(|r| r.1.to_owned())),
            text("rule", rows.iter().map(|r| r.2.to_owned())),
            int("reviewed", rows.iter().map(|r| r.3.reviewed as i64)),
            int("hits", rows.iter().map(|r| r.3.hits as i64)),
            int("false_alerts", rows.iter().map(|r| r.3.false_alerts as i64)),
            int("missed", rows.iter().map(|r| r.3.missed as i64)),
            nullable("precision", rows.iter().map(|r| r.3.precision)),
            nullable("recall", rows.iter().map(|r| r.3.recall)),
            nullable("mean_lead_days", rows.iter().map(|r| r.3.mean_lead_days)),
        ])
    }
}

impl VecmFit {
    /// Export the level forecasts: one row per step ahead.
    ///
    /// Columns: `step` (periods after the last level, from one) and one column
    /// per series label in `relation.spec.names` order holding the forecast
    /// level in original units. No rows when the forecast is withheld or the
    /// horizon is zero.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the forecasts are not whole rows of
    /// the series, or a label repeats `step`.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let names = &self.relation.spec.names;
        let values = self.forecasts.as_deref().unwrap_or_default();
        let steps = values.len() / names.len().max(1);
        let mut columns = vec![int("step", (1..=steps).map(|s| s as i64))];
        columns.extend(wide(names, values, "VECM forecasts")?);
        table(columns)
    }
}

impl VarianceRatioTest {
    /// Export one row per tested horizon, in requested order.
    ///
    /// Columns: `horizon` (periods per difference), `ratio`, `statistic`,
    /// `p_value` and `adjusted_p_value` (Holm-adjusted across the horizons).
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let t = &self.tests;
        table(vec![
            int("horizon", t.iter().map(|r| r.horizon as i64)),
            float("ratio", t.iter().map(|r| r.ratio)),
            float("statistic", t.iter().map(|r| r.statistic)),
            float("p_value", t.iter().map(|r| r.p_value)),
            float("adjusted_p_value", t.iter().map(|r| r.adjusted_p_value)),
        ])
    }
}

impl ReversionReport {
    /// Export the report's headline readings as one row.
    ///
    /// Columns: `n_obs`, `current` (last spread level, original units),
    /// `evidence` (joint ADF and KPSS reading, for example
    /// `level_stationary`), `phi` (AR(1) persistence), `half_life`
    /// (observation periods), `half_life_lower` and `half_life_upper` (interval
    /// bounds), `hurst` (scaling exponent), `stationary_std` (spread units),
    /// `z_score`, `break_detected` and `unavailable` (why fixed-mean readings
    /// are missing). Absent readings are null.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let evidence = tag(self.evidence)?;
        let interval = self.half_life_interval.as_ref();
        table(vec![
            int("n_obs", [self.n_obs as i64]),
            float("current", [self.current]),
            text("evidence", [evidence]),
            nullable("phi", [self.reversion.as_ref().map(|r| r.phi)]),
            nullable(
                "half_life",
                [self.reversion.as_ref().and_then(|r| r.half_life)],
            ),
            nullable("half_life_lower", [interval.and_then(|i| i.lower)]),
            nullable("half_life_upper", [interval.and_then(|i| i.upper)]),
            float("hurst", [self.hurst.exponent]),
            nullable("stationary_std", [self.stationary_std]),
            nullable("z_score", [self.z_score]),
            TableColumn::new(
                "break_detected",
                TableColumnData::NullableBoolean(vec![self.break_detected]),
            ),
            nullable_text("unavailable", [self.unavailable.clone()]),
        ])
    }
}

impl SignalStudy {
    /// Export the decay profile: one row per entry delay, ascending.
    ///
    /// Columns: `delay` (periods), `dates` (decision dates with a
    /// high-minus-low spread), `ic` and `rank_ic` (date-mean correlations),
    /// `bottom` and `top` (date-mean return of the lowest and highest signal
    /// quantile), `spread` (date-mean high-minus-low return) and
    /// `spread_p_value` (its two-sided HAC p-value). Returns are decimals per
    /// holding period; absent estimates are null.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        table(delay_columns(&self.delays.iter().collect::<Vec<_>>()))
    }
}

impl FamaMacBethFit {
    /// Export the mean coefficients: one row per entry delay and coefficient.
    ///
    /// Columns: `delay` (periods), `name` (`names` label, intercept first),
    /// `mean` (date-average coefficient; a premium is decimal return per
    /// predictor unit), `std_error`, `statistic`, `p_value` (two-sided HAC),
    /// `lower` and `upper` (interval bounds) and `dates` (dates averaged).
    /// Rows run in delay order, then coefficient order.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<_> = self
            .delays
            .iter()
            .flat_map(|d| {
                d.coefficients
                    .iter()
                    .zip(&self.names)
                    .map(move |(c, n)| (d.delay, n, c))
            })
            .collect();
        table(vec![
            int("delay", rows.iter().map(|r| r.0 as i64)),
            text("name", rows.iter().map(|r| r.1.clone())),
            nullable("mean", rows.iter().map(|r| r.2.mean)),
            nullable("std_error", rows.iter().map(|r| r.2.std_error)),
            nullable("statistic", rows.iter().map(|r| r.2.statistic)),
            nullable("p_value", rows.iter().map(|r| r.2.p_value)),
            nullable("lower", rows.iter().map(|r| r.2.lower)),
            nullable("upper", rows.iter().map(|r| r.2.upper)),
            int("dates", rows.iter().map(|r| r.2.n_dates as i64)),
        ])
    }
}

impl PredictiveFit {
    /// Export the walk-forward forecasts: one row per origin, oldest first.
    ///
    /// Columns: `origin` and `target` (periods of the last known return and
    /// of the window's last return), `training` (fully observed training
    /// outcomes), `forecast` (direct OLS), `benchmark` (expanding historical
    /// mean) and `actual` (realized sum), all in additive return units.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let f = &self.forecasts;
        table(vec![
            int("origin", f.iter().map(|r| i64::from(r.origin))),
            int("target", f.iter().map(|r| i64::from(r.target))),
            int("training", f.iter().map(|r| r.training as i64)),
            float("forecast", f.iter().map(|r| r.forecast)),
            float("benchmark", f.iter().map(|r| r.benchmark)),
            float("actual", f.iter().map(|r| r.actual)),
        ])
    }
}

impl EventStudyFit {
    /// Export one row per announcement, in asset and announcement order.
    ///
    /// Columns: `issuer`, `session` (first affected session), `overlaps`
    /// (another window of the issuer intersects this one), `alpha` and `beta`
    /// (market-model intercept and slope), `car` (cumulative abnormal return,
    /// decimal) and `unavailable` (why the event is outside the mean). Absent
    /// estimates are null.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let e = &self.events;
        table(vec![
            text("issuer", e.iter().map(|r| r.issuer.clone())),
            int("session", e.iter().map(|r| i64::from(r.session))),
            TableColumn::new(
                "overlaps",
                TableColumnData::Boolean(e.iter().map(|r| r.overlaps).collect()),
            ),
            nullable("alpha", e.iter().map(|r| r.coefficients.map(|c| c[0]))),
            nullable("beta", e.iter().map(|r| r.coefficients.map(|c| c[1]))),
            nullable("car", e.iter().map(|r| r.car)),
            nullable_text("unavailable", e.iter().map(|r| r.unavailable.clone())),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MacroPath, VarianceRatio};

    fn path(name: &str, first: i32, mean: Vec<f64>) -> MacroPath {
        MacroPath {
            name: name.into(),
            names: vec!["output".into(), "rate".into()],
            first,
            mean,
            covariance: vec![],
            lags: 1,
            spectral_radius: 0.5,
            coefficients: vec![],
            innovation_covariance: vec![],
            innovations: vec![],
            n_obs: 0,
            restrictions: vec![],
            fixed_parameters: true,
        }
    }

    fn floats(table: &TableEnvelope, name: &str) -> Vec<f64> {
        match &table.column(name).expect("column").data {
            TableColumnData::Float64(v) => v.clone(),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn conditional_var_table_unstacks_quarter_major_means() {
        let fit = ConditionalVarFit {
            paths: vec![
                path("base", 12, vec![0.01, 0.04, 0.02, 0.05]),
                path("downside", 12, vec![-0.01, 0.06, -0.02, 0.07]),
            ],
            warnings: vec![],
        };
        let table = fit.to_table().expect("table");
        assert_eq!(table.row_count, 4);
        assert_eq!(floats(&table, "output"), [0.01, 0.02, -0.01, -0.02]);
        assert_eq!(floats(&table, "rate"), [0.04, 0.05, 0.06, 0.07]);
        match &table.column("period").expect("period").data {
            TableColumnData::Int64(v) => assert_eq!(v, &[12, 13, 12, 13]),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn conditional_var_table_rejects_partial_quarters() {
        let fit = ConditionalVarFit {
            paths: vec![path("base", 1, vec![0.01, 0.02, 0.03])],
            warnings: vec![],
        };
        assert!(fit.to_table().is_err());
    }

    #[test]
    fn variance_ratio_table_keeps_horizon_order() {
        let test = VarianceRatioTest {
            n_obs: 50,
            tests: vec![
                VarianceRatio {
                    horizon: 4,
                    ratio: 0.5,
                    statistic: -2.0,
                    p_value: 0.04,
                    adjusted_p_value: 0.08,
                },
                VarianceRatio {
                    horizon: 2,
                    ratio: 0.75,
                    statistic: -1.0,
                    p_value: 0.3,
                    adjusted_p_value: 0.3,
                },
            ],
        };
        let table = test.to_table().expect("table");
        assert_eq!(floats(&table, "ratio"), [0.5, 0.75]);
        assert_eq!(floats(&table, "adjusted_p_value"), [0.08, 0.3]);
    }
}
