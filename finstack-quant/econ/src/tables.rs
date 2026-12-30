//! Table views of econometric results.
//!
//! Each `to_table` lays one result out as a [`TableEnvelope`] in the order the
//! result already holds, so hosts read it as a data frame without reshaping
//! nested records. Absent estimates are nulls. Units follow the original result.

use crate::{
    ArdlSimulation, ArimaFit, BalanceFit, ConditionalVarFit, CorrelogramFit, DccFit, DccLoss,
    DecompositionFit, DidFit, DynamicFactorFit, EncompassingFit, EquilibriumFit,
    EvaluateSignalsFit, EventEvaluation, EventMetrics, EventStudyFit, FamaMacBethFit,
    ForecastEvaluation, ForecastExplanation, ForecastSummary, GarchFit, JointMetricTest, KalmanFit,
    LogitFit, MixedEffectsFit, ModelConfidenceSetFit, NewsFit, NowcastFit, PcaFit, PenalizedFit,
    PredictiveFit, QuantileFit, RegimeFit, ReversionReport, ReviewMetrics, RiskReplay, RobustFit,
    RollingFit, SignalDelay, SignalStudy, SpreadStudy, VarFit, VarianceRatioTest, VecmFit,
};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};

fn nullable_int(name: &str, values: impl IntoIterator<Item = Option<i64>>) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableInt64(values.into_iter().collect()),
    )
}

fn nullable(name: &str, values: impl IntoIterator<Item = Option<f64>>) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableFloat64(values.into_iter().collect()),
    )
}

fn boolean(name: &str, values: impl IntoIterator<Item = bool>) -> TableColumn {
    TableColumn::new(name, TableColumnData::Boolean(values.into_iter().collect()))
}

fn nullable_bool(name: &str, values: impl IntoIterator<Item = Option<bool>>) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableBoolean(values.into_iter().collect()),
    )
}

fn text(name: &str, values: impl IntoIterator<Item = String>) -> TableColumn {
    TableColumn::new(name, TableColumnData::String(values.into_iter().collect()))
}

fn table(columns: Vec<TableColumn>) -> Result<TableEnvelope> {
    TableEnvelope::new(columns, Default::default())
}

fn checked_product(rows: usize, cols: usize, what: &str) -> Result<usize> {
    rows.checked_mul(cols)
        .ok_or_else(|| Error::Validation(format!("{what} dimensions {rows} x {cols} overflow")))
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
        .map(|(j, name)| TableColumn::float64(name, values.iter().skip(j).step_by(k).copied()))
        .collect())
}

/// One wide block of `names` columns from row-major slices without flattening.
fn wide_rows(names: &[String], rows: &[Vec<f64>], what: &str) -> Result<Vec<TableColumn>> {
    let k = names.len();
    if k == 0 || rows.iter().any(|row| row.len() != k) {
        return Err(Error::Validation(format!(
            "{what} must hold whole rows of {k} columns"
        )));
    }
    Ok(names
        .iter()
        .enumerate()
        .map(|(j, name)| TableColumn::float64(name, rows.iter().map(|row| row[j])))
        .collect())
}

/// Columns shared by one signal decay row per entry delay.
fn delay_columns(delays: &[&SignalDelay]) -> Result<Vec<TableColumn>> {
    let quantile = |delay: &SignalDelay, top: bool| {
        let pick = if top {
            delay.quantiles.last()
        } else {
            delay.quantiles.first()
        };
        pick.and_then(|mean| mean.mean)
    };
    Ok(vec![
        TableColumn::try_int64("delay", delays.iter().map(|d| d.delay))?,
        TableColumn::try_int64("dates", delays.iter().map(|d| d.spread.n_dates))?,
        nullable("ic", delays.iter().map(|d| d.ic.mean)),
        nullable("rank_ic", delays.iter().map(|d| d.rank_ic.mean)),
        nullable("bottom", delays.iter().map(|d| quantile(d, false))),
        nullable("top", delays.iter().map(|d| quantile(d, true))),
        nullable("spread", delays.iter().map(|d| d.spread.mean)),
        nullable("spread_p_value", delays.iter().map(|d| d.spread.p_value)),
    ])
}

impl ConditionalVarFit {
    /// Export the driver means: one row per path and fiscal quarter.
    ///
    /// # Returns
    ///
    /// Columns include `path` (scenario name, `"base"` first), `period` (fiscal
    /// quarter ordinal from each path's `first`), then one column per driver
    /// label in the path's driver order holding its mean in original units.
    /// Rows run in path order, then ascending quarter.
    ///
    /// # Errors
    ///
    /// Returns a validation error when paths disagree on driver labels, a
    /// path supplies means without driver labels, a path's means are not whole
    /// quarters, or a label repeats `path` or `period`.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let names = self.paths.first().map_or(&[][..], |p| p.names.as_slice());
        let mut path = Vec::new();
        let mut period = Vec::new();
        let mut means = Vec::new();
        for p in &self.paths {
            if p.names != names
                || (names.is_empty() && !p.mean.is_empty())
                || !p.mean.len().is_multiple_of(names.len().max(1))
            {
                return Err(Error::Validation(
                    "Conditional VAR paths must share drivers and hold whole quarters".into(),
                ));
            }
            let quarters = p.mean.len() / names.len().max(1);
            path.extend(std::iter::repeat_n(p.name.clone(), quarters));
            period.extend((i64::from(p.first)..).take(quarters));
            means.extend_from_slice(&p.mean);
        }
        let mut columns = vec![
            text("path", path),
            TableColumn::try_int64("period", period)?,
        ];
        if !names.is_empty() {
            columns.extend(wide(names, &means, "Conditional VAR means")?);
        }
        table(columns)
    }
}

impl ArdlSimulation {
    /// Export one row per simulated forecast quarter.
    ///
    /// # Returns
    ///
    /// Columns include `period` (fiscal quarter ordinal), `p10`, `p50` and `p90`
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
            TableColumn::try_int64("period", steps.iter().map(|s| s.period))?,
            nullable("p10", steps.iter().map(|s| s.p10)),
            nullable("p50", steps.iter().map(|s| s.p50)),
            nullable("p90", steps.iter().map(|s| s.p90)),
            nullable(
                "negative_frequency",
                steps.iter().map(|s| s.distribution.negative_frequency),
            ),
            TableColumn::try_int64(
                "replications",
                steps.iter().map(|s| s.distribution.replications),
            )?,
            TableColumn::try_int64(
                "successful",
                steps.iter().map(|s| s.distribution.successful),
            )?,
        ])
    }
}

impl ForecastEvaluation {
    /// Export model accuracy: one row per comparison summary and model.
    ///
    /// # Returns
    ///
    /// Columns include `issuer`, `target`, `unit`, `slot`, `scenario`, `horizon`
    /// (periods ahead), `matched` (scored origins), `model`, `bias` (mean
    /// forecast minus actual), `mae`, `rmse` (target units) and `coverage`
    /// (share of intervals holding the actual, null without intervals). Rows
    /// follow the summary order, then [`models`](Self::models) order. A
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
            TableColumn::try_int64("horizon", rows.iter().map(|(s, _, _)| s.horizon))?,
            TableColumn::try_int64("matched", rows.iter().map(|(s, _, _)| s.matched))?,
            text("model", rows.iter().map(|(_, m, _)| (*m).clone())),
            TableColumn::float64("bias", rows.iter().map(|(_, _, c)| c.bias)),
            TableColumn::float64("mae", rows.iter().map(|(_, _, c)| c.mae)),
            TableColumn::float64("rmse", rows.iter().map(|(_, _, c)| c.rmse)),
            nullable("coverage", rows.iter().map(|(_, _, c)| c.coverage)),
        ])
    }

    /// Export predictions, selected releases and errors by schedule ID and model.
    ///
    /// # Returns
    ///
    /// One row per visible `schedule` and `model` in [`rows`](Self::rows)
    /// then [`models`](Self::models) order. The target fiscal ordinal is
    /// `period`. The decision, cutoff, issue, publication and evaluation
    /// dates are whole days since 1970-01-01. A missing attempt has no
    /// `issued` date. Missing and failed attempts have a `reason` and no
    /// `prediction`. The selected release ID (`actual`), `actual_value`
    /// and `actual_available` stay null until publication. The `error`
    /// is prediction minus actual in target units whenever both exist,
    /// even on excluded rows. Filter to null `exclusion` for scored rows.
    ///
    /// # Errors
    ///
    /// Rejects model vectors of inconsistent width or an invalid table schema.
    pub fn to_errors_table(&self) -> Result<TableEnvelope> {
        let width = self.models.len();
        for row in &self.rows {
            if row.predictions.len() != width
                || row.issued.len() != width
                || row.reasons.len() != width
                || row.errors.len() != width
                || row.forecast_rows.len() != width
            {
                return Err(Error::Validation(format!(
                    "Forecast attempts for schedule {} must align with all {width} models",
                    row.schedule.id
                )));
            }
        }
        let policy = match self.policy {
            crate::ReleasePolicy::First => "first",
            crate::ReleasePolicy::Latest => "latest",
        };
        let rows: Vec<_> = self
            .rows
            .iter()
            .flat_map(|row| (0..width).map(move |m| (row, m)))
            .collect();
        let exclusions = rows
            .iter()
            .map(|(r, _)| r.exclusion.map(|e| e.as_str().to_owned()));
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
            text("unit", rows.iter().map(|(r, _)| r.schedule.unit.clone())),
            text(
                "scenario",
                rows.iter().map(|(r, _)| r.schedule.scenario.clone()),
            ),
            text("slot", rows.iter().map(|(r, _)| r.schedule.slot.clone())),
            text(
                "cohort",
                rows.iter().map(|(r, _)| r.schedule.cohort.clone()),
            ),
            boolean("post_close", rows.iter().map(|(r, _)| r.post_close)),
            TableColumn::try_int64("period", rows.iter().map(|(r, _)| r.schedule.period))?,
            TableColumn::try_int64("horizon", rows.iter().map(|(r, _)| r.horizon))?,
            TableColumn::try_int64("decision", rows.iter().map(|(r, _)| r.schedule.decision))?,
            TableColumn::try_int64("cutoff", rows.iter().map(|(r, _)| r.schedule.cutoff))?,
            text("model", rows.iter().map(|(_, m)| self.models[*m].clone())),
            nullable_int(
                "issued",
                rows.iter().map(|(r, m)| r.issued[*m].map(i64::from)),
            ),
            nullable("prediction", rows.iter().map(|(r, m)| r.predictions[*m])),
            TableColumn::nullable_string("reason", rows.iter().map(|(r, m)| r.reasons[*m].clone())),
            TableColumn::try_int64("as_of", rows.iter().map(|_| self.as_of))?,
            text("policy", rows.iter().map(|_| policy.to_owned())),
            TableColumn::nullable_string("actual", rows.iter().map(|(r, _)| r.actual_id.clone())),
            nullable_int(
                "actual_available",
                rows.iter().map(|(r, _)| r.actual_available.map(i64::from)),
            ),
            nullable("actual_value", rows.iter().map(|(r, _)| r.actual_value)),
            nullable("error", rows.iter().map(|(r, m)| r.errors[*m])),
            TableColumn::nullable_string("exclusion", exclusions),
        ])
    }
}

impl EventEvaluation {
    /// Export review outcomes: one row per group and selection rule.
    ///
    /// # Returns
    ///
    /// Columns include `dimension` (`overall`, `segment`, `vintage` or `grade`),
    /// `group` (the segment, vintage or grade key, `all` for `overall`),
    /// `rule` (`model`, `policy` or `overridden`), `reviewed`, `hits`,
    /// `false_alerts`, `missed`, `precision`, `recall` and `mean_lead_days`
    /// (calendar days from review to event over hits, null without hits).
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
            TableColumn::try_int64("reviewed", rows.iter().map(|r| r.3.reviewed))?,
            TableColumn::try_int64("hits", rows.iter().map(|r| r.3.hits))?,
            TableColumn::try_int64("false_alerts", rows.iter().map(|r| r.3.false_alerts))?,
            TableColumn::try_int64("missed", rows.iter().map(|r| r.3.missed))?,
            nullable("precision", rows.iter().map(|r| r.3.precision)),
            nullable("recall", rows.iter().map(|r| r.3.recall)),
            nullable("mean_lead_days", rows.iter().map(|r| r.3.mean_lead_days)),
        ])
    }
}

impl VecmFit {
    /// Export the level forecasts: one row per step ahead.
    ///
    /// # Returns
    ///
    /// Columns include `step` (periods after the last level, from one) and one column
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
        let mut columns = vec![TableColumn::try_int64("step", 1..=steps)?];
        columns.extend(wide(names, values, "VECM forecasts")?);
        table(columns)
    }
}

impl VarianceRatioTest {
    /// Export one row per tested horizon, in requested order.
    ///
    /// # Returns
    ///
    /// Columns include `horizon` (periods per difference), `ratio`, `statistic`,
    /// `p_value` and `adjusted_p_value` (Holm-adjusted across the horizons).
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let t = &self.tests;
        table(vec![
            TableColumn::try_int64("horizon", t.iter().map(|r| r.horizon))?,
            TableColumn::float64("ratio", t.iter().map(|r| r.ratio)),
            TableColumn::float64("statistic", t.iter().map(|r| r.statistic)),
            TableColumn::float64("p_value", t.iter().map(|r| r.p_value)),
            TableColumn::float64("adjusted_p_value", t.iter().map(|r| r.adjusted_p_value)),
        ])
    }
}

impl ReversionReport {
    /// Export the report's headline readings as one row.
    ///
    /// # Returns
    ///
    /// Columns include `n_obs`, `current` (last spread level, original units),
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
        let evidence = self.evidence.as_str().to_owned();
        let interval = self.half_life_interval.as_ref();
        table(vec![
            TableColumn::try_int64("n_obs", [self.n_obs])?,
            TableColumn::float64("current", [self.current]),
            text("evidence", [evidence]),
            nullable("phi", [self.reversion.as_ref().map(|r| r.phi)]),
            nullable(
                "half_life",
                [self.reversion.as_ref().and_then(|r| r.half_life)],
            ),
            nullable("half_life_lower", [interval.and_then(|i| i.lower)]),
            nullable("half_life_upper", [interval.and_then(|i| i.upper)]),
            TableColumn::float64("hurst", [self.hurst.exponent]),
            nullable("stationary_std", [self.stationary_std]),
            nullable("z_score", [self.z_score]),
            nullable_bool("break_detected", [self.break_detected]),
            TableColumn::nullable_string("unavailable", [self.unavailable.clone()]),
        ])
    }
}

impl SignalStudy {
    /// Export the decay profile: one row per entry delay, ascending.
    ///
    /// # Returns
    ///
    /// Columns include `delay` (periods), `dates` (decision dates with a
    /// high-minus-low spread), `ic` and `rank_ic` (date-mean correlations),
    /// `bottom` and `top` (date-mean return of the lowest and highest signal
    /// quantile), `spread` (date-mean high-minus-low return) and
    /// `spread_p_value` (its two-sided HAC p-value). Returns are decimals per
    /// holding period. Absent estimates are null.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        table(delay_columns(&self.delays.iter().collect::<Vec<_>>())?)
    }
}

impl EvaluateSignalsFit {
    /// Export one row per holding period and entry delay, in requested
    /// horizon order and ascending delay.
    ///
    /// # Returns
    ///
    /// Columns include `horizon` and `delay` (periods), `dates` (decision dates with
    /// a high-minus-low spread), `ic` and `rank_ic` (date-mean correlations),
    /// `bottom` and `top` (date-mean excess return of the lowest and highest
    /// signal quantile), `spread` (date-mean high-minus-low return) and
    /// `spread_p_value` (its two-sided HAC p-value). Returns are decimals per
    /// holding period. Absent estimates are null.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<_> = self
            .horizons
            .iter()
            .flat_map(|h| h.study.delays.iter().map(move |d| (h.horizon, d)))
            .collect();
        let mut columns = vec![TableColumn::try_int64(
            "horizon",
            rows.iter().map(|(h, _)| *h),
        )?];
        columns.extend(delay_columns(
            &rows.iter().map(|(_, d)| *d).collect::<Vec<_>>(),
        )?);
        table(columns)
    }
}

impl FamaMacBethFit {
    /// Export the mean coefficients: one row per entry delay and coefficient.
    ///
    /// # Returns
    ///
    /// Columns include `delay` (periods), `name` (`names` label, intercept first),
    /// `mean` (date-average coefficient, expressed for a premium in decimal return per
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
            TableColumn::try_int64("delay", rows.iter().map(|r| r.0))?,
            text("name", rows.iter().map(|r| r.1.clone())),
            nullable("mean", rows.iter().map(|r| r.2.mean)),
            nullable("std_error", rows.iter().map(|r| r.2.std_error)),
            nullable("statistic", rows.iter().map(|r| r.2.statistic)),
            nullable("p_value", rows.iter().map(|r| r.2.p_value)),
            nullable("lower", rows.iter().map(|r| r.2.lower)),
            nullable("upper", rows.iter().map(|r| r.2.upper)),
            TableColumn::try_int64("dates", rows.iter().map(|r| r.2.n_dates))?,
        ])
    }
}

impl PredictiveFit {
    /// Export the walk-forward forecasts: one row per origin, oldest first.
    ///
    /// # Returns
    ///
    /// Columns include `origin` and `target` (periods of the last known return and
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
            TableColumn::try_int64("origin", f.iter().map(|r| r.origin))?,
            TableColumn::try_int64("target", f.iter().map(|r| r.target))?,
            TableColumn::try_int64("training", f.iter().map(|r| r.training))?,
            TableColumn::float64("forecast", f.iter().map(|r| r.forecast)),
            TableColumn::float64("benchmark", f.iter().map(|r| r.benchmark)),
            TableColumn::float64("actual", f.iter().map(|r| r.actual)),
        ])
    }
}

impl EventStudyFit {
    /// Export one row per announcement, in asset and announcement order.
    ///
    /// # Returns
    ///
    /// Columns include `issuer`, `session` (first affected session), `overlaps`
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
            TableColumn::try_int64("session", e.iter().map(|r| r.session))?,
            boolean("overlaps", e.iter().map(|r| r.overlaps)),
            nullable("alpha", e.iter().map(|r| r.coefficients.map(|c| c[0]))),
            nullable("beta", e.iter().map(|r| r.coefficients.map(|c| c[1]))),
            nullable("car", e.iter().map(|r| r.car)),
            TableColumn::nullable_string("unavailable", e.iter().map(|r| r.unavailable.clone())),
        ])
    }
}

impl VarFit {
    /// Export the variance decomposition: one row per horizon and response.
    ///
    /// # Returns
    ///
    /// Columns include `horizon` (forecast steps ahead, from one), `response` (series
    /// whose forecast error is decomposed) and one column per shock, in
    /// `spec.names` order, holding the share of that error variance due to the
    /// orthogonalized shock (decimal, each row sums to one). Rows run by
    /// horizon, then response in series order.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the shares are not whole horizons of
    /// the series, or a series is named `horizon` or `response`.
    pub fn to_fevd_table(&self) -> Result<TableEnvelope> {
        let names = &self.spec.names;
        let k = names.len();
        let block = checked_product(k, k, "VAR variance decomposition")?;
        if block == 0 || !self.fevd.len().is_multiple_of(block) {
            return Err(Error::Validation(
                "VAR variance decomposition requires whole horizons".into(),
            ));
        }
        let rows = self.fevd.len() / k;
        let mut columns = vec![
            TableColumn::try_int64("horizon", (0..rows).map(|r| r / k + 1))?,
            text("response", (0..rows).map(|r| names[r % k].clone())),
        ];
        columns.extend(wide(names, &self.fevd, "VAR variance decomposition")?);
        table(columns)
    }
}

impl PenalizedFit {
    /// Export the penalty path: one row per penalty, strongest first.
    ///
    /// # Returns
    ///
    /// Columns include `lambda` (regularization strength), `selected` (the path point
    /// used for prediction), `validation_mse` (equal-date average validation
    /// error in squared response units, null without validation), `objective`,
    /// `intercept` (original units) and one slope column per predictor in
    /// `model.names` order (original units per predictor unit).
    ///
    /// # Errors
    ///
    /// Returns a validation error when a path point does not hold one slope per
    /// predictor, or a predictor repeats a key column.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let names = &self.model.names;
        let slopes: Vec<f64> = self
            .path
            .iter()
            .flat_map(|p| p.coefficients.iter().copied())
            .collect();
        let p = &self.path;
        let mut columns = vec![
            TableColumn::float64("lambda", p.iter().map(|c| c.lambda)),
            boolean("selected", (0..p.len()).map(|i| i == self.selected)),
            nullable("validation_mse", p.iter().map(|c| c.validation_mse)),
            TableColumn::float64("objective", p.iter().map(|c| c.objective)),
            TableColumn::float64("intercept", p.iter().map(|c| c.intercept)),
        ];
        if !names.is_empty() {
            columns.extend(wide(names, &slopes, "Penalty path slopes")?);
        }
        table(columns)
    }
}

impl EncompassingFit {
    /// Export the encompassing tests: one row per group and ordered model pair.
    ///
    /// # Returns
    ///
    /// Columns include `group` (zero-based forecast series in summary order),
    /// `baseline`, `challenger`, `intercept` (target units), `slope`
    /// (challenger weight), `std_error`, `p_value` (two-sided, unadjusted),
    /// `adjusted_p_value` (Holm step-down across the group's available tests)
    /// and `unavailable` (why a test is withheld). Absent estimates are null.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<_> = self
            .groups
            .iter()
            .enumerate()
            .flat_map(|(g, group)| group.tests.iter().map(move |t| (g, t)))
            .collect();
        table(vec![
            TableColumn::try_int64("group", rows.iter().map(|r| r.0))?,
            text("baseline", rows.iter().map(|r| r.1.baseline.clone())),
            text("challenger", rows.iter().map(|r| r.1.challenger.clone())),
            nullable("intercept", rows.iter().map(|r| r.1.intercept)),
            nullable("slope", rows.iter().map(|r| r.1.slope)),
            nullable("std_error", rows.iter().map(|r| r.1.std_error)),
            nullable("p_value", rows.iter().map(|r| r.1.p_value)),
            nullable(
                "adjusted_p_value",
                rows.iter().map(|r| r.1.adjusted_p_value),
            ),
            TableColumn::nullable_string(
                "unavailable",
                rows.iter().map(|r| r.1.unavailable.clone()),
            ),
        ])
    }
}

impl ModelConfidenceSetFit {
    /// Export the elimination steps: one row per group and range test.
    ///
    /// # Returns
    ///
    /// Columns include `group` (zero-based forecast series in summary order), `step`
    /// (test order from one), `statistic` (maximum studentized loss
    /// difference), `p_value`, `adjusted_p_value` (running maximum) and
    /// `eliminated` (model removed at this step, null when the test stopped).
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<_> = self
            .groups
            .iter()
            .enumerate()
            .flat_map(|(g, group)| group.tests.iter().enumerate().map(move |(i, t)| (g, i, t)))
            .collect();
        table(vec![
            TableColumn::try_int64("group", rows.iter().map(|r| r.0))?,
            TableColumn::try_int64("step", rows.iter().map(|r| r.1 + 1))?,
            TableColumn::float64("statistic", rows.iter().map(|r| r.2.statistic)),
            TableColumn::float64("p_value", rows.iter().map(|r| r.2.p_value)),
            TableColumn::float64(
                "adjusted_p_value",
                rows.iter().map(|r| r.2.adjusted_p_value),
            ),
            TableColumn::nullable_string("eliminated", rows.iter().map(|r| r.2.eliminated.clone())),
        ])
    }
}

impl MixedEffectsFit {
    /// Export the issuer effects: one row per training issuer, in lexical order.
    ///
    /// # Returns
    ///
    /// Columns include `issuer`, `sector`, `count` (retained observations), `weight`
    /// (shrinkage weight on the issuer's mean residual, zero for complete
    /// pooling) and `offset` (conditional intercept adjustment, outcome units).
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let e = &self.random.effects;
        table(vec![
            text("issuer", e.iter().map(|r| r.issuer.clone())),
            text("sector", e.iter().map(|r| r.sector.clone())),
            TableColumn::try_int64("count", e.iter().map(|r| r.count))?,
            TableColumn::float64("weight", e.iter().map(|r| r.weight)),
            TableColumn::float64("offset", e.iter().map(|r| r.offset)),
        ])
    }
}

impl NewsFit {
    /// Export the release contributions: one row per changed cell.
    ///
    /// # Returns
    ///
    /// Columns include `id` (latest publication), `previous_id` (superseded
    /// publication, null for a new observation), `surprise` (series units),
    /// `weight` (target units per series unit) and `impact` (weight times
    /// surprise, target units). Rows are chronological, then in series order.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let c = &self.contributions;
        table(vec![
            text("id", c.iter().map(|r| r.id.clone())),
            TableColumn::nullable_string("previous_id", c.iter().map(|r| r.previous_id.clone())),
            TableColumn::float64("surprise", c.iter().map(|r| r.surprise)),
            TableColumn::float64("weight", c.iter().map(|r| r.weight)),
            TableColumn::float64("impact", c.iter().map(|r| r.impact)),
        ])
    }
}

impl DynamicFactorFit {
    /// Export the release identifiers: one row per month of the grid.
    ///
    /// # Returns
    ///
    /// Columns include `month` (monthly ordinal from `first_month`) and one column per
    /// series, in `names` order, holding the id of the release used for that
    /// cell (null where nothing was published by the cutoff).
    ///
    /// # Errors
    ///
    /// Returns a validation error when the identifiers are not whole months of
    /// the series, or a series is named `month`.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let k = self.names.len();
        if k == 0 || !self.source_ids.len().is_multiple_of(k) {
            return Err(Error::Validation(
                "Release identifiers are not whole months of the series".into(),
            ));
        }
        let months = self.source_ids.len() / k;
        let mut columns = vec![TableColumn::try_int64(
            "month",
            (i64::from(self.first_month)..).take(months),
        )?];
        columns.extend(self.names.iter().enumerate().map(|(j, name)| {
            TableColumn::nullable_string(name, self.source_ids.iter().skip(j).step_by(k).cloned())
        }));
        table(columns)
    }
}

/// Preserve the fitted term axis, including any automatically added constant.
fn coefficient_columns(
    names: &[String],
    intercept: bool,
    estimates: &[f64],
) -> Result<Vec<TableColumn>> {
    if names.is_empty() || names.len() != estimates.len() || (intercept && names[0] != "intercept")
    {
        return Err(Error::Validation(
            "Expected one estimate per named term with any intercept first".into(),
        ));
    }
    crate::check_names(names, false)?;
    crate::check_finite(estimates)?;
    Ok(vec![
        text("term", names.iter().cloned()),
        TableColumn::float64("estimate", estimates.iter().copied()),
    ])
}

/// A stored vector must span the whole axis. The table validates its length.
fn optional_column(name: &str, values: Option<&[f64]>, rows: usize) -> TableColumn {
    match values {
        Some(values) => nullable(name, values.iter().copied().map(Some)),
        None => nullable(name, std::iter::repeat_n(None, rows)),
    }
}

/// Both Huber and quantile regression retain pointwise pairs-bootstrap summaries.
fn bootstrap_columns(
    summary: Option<&crate::BootstrapFit>,
    rows: usize,
) -> Result<[TableColumn; 3]> {
    let errors = summary.and_then(|s| s.std_errors.as_deref());
    let lower = summary.and_then(|s| s.lower.as_deref());
    let upper = summary.and_then(|s| s.upper.as_deref());
    if errors.is_some() != lower.is_some() || errors.is_some() != upper.is_some() {
        return Err(Error::Validation(
            "Bootstrap errors and both percentile limits must be present together".into(),
        ));
    }
    Ok([
        optional_column("std_error", errors, rows),
        optional_column("lower", lower, rows),
        optional_column("upper", upper, rows),
    ])
}

impl LogitFit {
    /// Export the coefficients of a fitted binary logistic regression.
    ///
    /// # Returns
    ///
    /// One row per `term` in [fitted order](Self::names), intercept first when
    /// present. The intercept `estimate` is in log odds and slopes are log-odds
    /// changes per original predictor unit. The stored Fisher `std_error` uses
    /// the same units. It is null for every term when ridge penalizes slopes.
    /// An intercept-only fit retains its standard error.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent fitted diagnostics, term labels, estimates or
    /// standard errors, including errors supplied for a penalized slope model.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_econ::{LogitSpec, logit};
    ///
    /// let spec = LogitSpec { names: vec![], intercept: true, ridge: 0. };
    /// let fit = logit(&[], &[0., 1., 1., 1.], &spec)?;
    /// let terms = fit.to_table()?;
    /// assert_eq!(terms.get_row_count(), 1);
    /// assert!(terms.column("std_error").is_some());
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn to_table(&self) -> Result<TableEnvelope> {
        crate::regression::logit::validate_fit(self)?;
        let mut columns = coefficient_columns(&self.names, self.intercept, &self.coefficients)?;
        columns.push(optional_column(
            "std_error",
            self.std_errors.as_deref(),
            self.names.len(),
        ));
        table(columns)
    }
}

impl RobustFit {
    /// Export Huber coefficients and any stored bootstrap uncertainty.
    ///
    /// # Returns
    ///
    /// One row per `term` in [fitted order](Self::names). The optional intercept
    /// comes first in response units, followed by slopes in response units per
    /// original predictor unit. Each `estimate` and its bootstrap `std_error`,
    /// `lower` and `upper` share the same units. The limits are pointwise
    /// percentiles at the original confidence level. All three uncertainty
    /// columns are null without resampling or when inference was suppressed.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent term labels or estimates, partial bootstrap
    /// summaries and summaries whose lengths differ from the coefficient count.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_core::table::TableColumnData;
    /// use finstack_quant_econ::{RobustSpec, robust};
    ///
    /// let spec = RobustSpec {
    ///     names: vec!["x".into()], intercept: true, tuning: 1.345,
    ///     tolerance: 1e-8, max_iterations: 100, bootstrap: None,
    /// };
    /// let fit = robust(&[-2., -1., 0., 1., 2.], &[-3., -2., 2., 4., 9.], &spec)?;
    /// let terms = fit.to_table()?;
    /// assert_eq!(terms.get_row_count(), 2);
    /// assert_eq!(terms.get_columns()[2].data, TableColumnData::NullableFloat64(vec![None, None]));
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let mut columns = coefficient_columns(&self.names, self.intercept, &self.coefficients)?;
        columns.extend(bootstrap_columns(
            self.uncertainty.as_ref(),
            self.names.len(),
        )?);
        table(columns)
    }
}

impl QuantileFit {
    /// Export the coefficients: one row per quantile and term.
    ///
    /// # Returns
    ///
    /// Columns include `quantile` (probability), `term` (`names` label, intercept
    /// first when fitted), `estimate` (original units), and the bootstrap
    /// `std_error`, `lower` and `upper` (coefficient units, null without a
    /// bootstrap or when inference is suppressed). Rows run by increasing
    /// quantile, then term.
    ///
    /// # Errors
    ///
    /// Returns a validation error when bootstrap summaries are incomplete,
    /// a coefficient row or the bootstrap summaries do not hold one value
    /// per term and quantile, or the dimensions overflow.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let k = self.names.len();
        let size = checked_product(self.quantiles.len(), k, "Quantile coefficients")?;
        let row_values = self.coefficients.iter().try_fold(0usize, |acc, row| {
            if row.len() != k {
                return None;
            }
            acc.checked_add(row.len())
        });
        if row_values != Some(size) {
            return Err(Error::Validation(
                "Quantile coefficients need one value per term and quantile".into(),
            ));
        }
        let mut columns = vec![
            TableColumn::float64("quantile", (0..size).map(|i| self.quantiles[i / k.max(1)])),
            text("term", (0..size).map(|i| self.names[i % k].clone())),
            TableColumn::float64(
                "estimate",
                self.coefficients.iter().flat_map(|row| row.iter().copied()),
            ),
        ];
        columns.extend(bootstrap_columns(self.uncertainty.as_ref(), size)?);
        table(columns)
    }
}

impl PcaFit {
    /// Export the loadings: one row per original series.
    ///
    /// # Returns
    ///
    /// Columns include `name` (series label, input order) and `pc1` through `pcK`,
    /// one per retained component in decreasing variance order, holding the
    /// orthonormal direction weight of that series.
    ///
    /// # Errors
    ///
    /// Returns a validation error when a loading row does not hold one value
    /// per retained component.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let components: Vec<String> = (1..=self.components).map(|c| format!("pc{c}")).collect();
        if self.loadings.len() != self.names.len()
            || self
                .loadings
                .iter()
                .any(|row| row.len() != components.len())
        {
            return Err(Error::Validation(
                "PCA loadings need one row per series and one value per component".into(),
            ));
        }
        let mut columns = vec![text("name", self.names.clone())];
        if !self.names.is_empty() && !components.is_empty() {
            columns.extend(wide_rows(&components, &self.loadings, "PCA loadings")?);
        }
        table(columns)
    }
}

impl EquilibriumFit {
    /// Export the simulated levels: one row per simulated period.
    ///
    /// # Returns
    ///
    /// Columns include `period` (zero on impact) and one column per variable, in
    /// `variables` order, holding its simulated level in the declared units.
    /// No rows when no innovations were supplied.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the simulation is not whole periods of
    /// the variables, or a variable is named `period`.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        if self.variables.is_empty()
            || checked_product(self.periods, self.variables.len(), "Equilibrium simulation")?
                != self.simulation.len()
        {
            return Err(Error::Validation(
                "Invalid equilibrium simulation dimensions".into(),
            ));
        }
        let mut columns = vec![TableColumn::try_int64("period", 0..self.periods)?];
        columns.extend(wide(
            &self.variables,
            &self.simulation,
            "Equilibrium simulation",
        )?);
        table(columns)
    }
}

impl BalanceFit {
    /// Export the balanced matrix: one row per supplier.
    ///
    /// # Returns
    ///
    /// Columns include `sector` (supplier label), one column per purchaser in
    /// `columns` order holding the balanced flow, then `row_target` (required
    /// sales total) and `row_residual` (achieved less targeted sales), all in
    /// table units.
    ///
    /// # Errors
    ///
    /// Returns a validation error when a row does not hold one flow per
    /// purchaser, or a purchaser repeats a key column.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        if self.transactions.len() != self.sectors.len()
            || self
                .transactions
                .iter()
                .any(|row| row.len() != self.columns.len())
        {
            return Err(Error::Validation(
                "Balanced flows need one row per supplier and one value per purchaser".into(),
            ));
        }
        let mut columns = vec![text("sector", self.sectors.clone())];
        if !self.columns.is_empty() {
            columns.extend(wide_rows(
                &self.columns,
                &self.transactions,
                "Balanced flows",
            )?);
        }
        columns.push(TableColumn::float64(
            "row_target",
            self.row_targets.iter().copied(),
        ));
        columns.push(TableColumn::float64(
            "row_residual",
            self.row_residuals.iter().copied(),
        ));
        table(columns)
    }
}

impl ForecastExplanation {
    /// Export the update and error breakdowns as one long table.
    ///
    /// # Returns
    ///
    /// Columns include `section` (`update` or `error`), `component` and `value`
    /// (target units, null when the component is absent). Update rows are
    /// `change`, `revisions`, `news`, `assumptions`, `refit`, `reweight` and
    /// `membership`. Error rows are `first_error`, `latest_error`,
    /// `driver_error`, `residual_error`, `unattributed` and `revision`. A
    /// section is omitted when the explanation has none.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let mut rows: Vec<(&str, &str, Option<f64>)> = Vec::new();
        if let Some(u) = &self.update {
            rows.extend([
                ("update", "change", Some(u.change)),
                ("update", "revisions", Some(u.revisions)),
                ("update", "news", Some(u.news)),
                ("update", "assumptions", Some(u.assumptions)),
                ("update", "refit", Some(u.refit)),
                ("update", "reweight", Some(u.reweight)),
                ("update", "membership", Some(u.membership)),
            ]);
        }
        if let Some(e) = &self.error {
            rows.extend([
                ("error", "first_error", Some(e.first_error)),
                ("error", "latest_error", e.latest_error),
                ("error", "driver_error", e.driver_error),
                ("error", "residual_error", e.residual_error),
                ("error", "unattributed", Some(e.unattributed)),
                ("error", "revision", e.revision),
            ]);
        }
        table(vec![
            text("section", rows.iter().map(|r| r.0.to_owned())),
            text("component", rows.iter().map(|r| r.1.to_owned())),
            nullable("value", rows.iter().map(|r| r.2)),
        ])
    }
}

impl DccFit {
    /// Export the holdout scores: one row per covariance model.
    ///
    /// # Returns
    ///
    /// Columns include `model` (`model` for the fitted CCC or DCC, then `ewma`,
    /// `shrinkage` and `historical`), `periods` (held-out observations),
    /// `qlike` and `negative_log_score` (means of the one-step losses over the
    /// holdout, lower is better). Means are null without a holdout.
    ///
    /// # Errors
    ///
    /// Returns an error when a loss is nonfinite or the means overflow.
    pub fn to_scores_table(&self) -> Result<TableEnvelope> {
        type Pick = fn(&crate::DccScores) -> &DccLoss;
        let models: [(&str, Pick); 4] = [
            ("model", |s| &s.model),
            ("ewma", |s| &s.ewma),
            ("shrinkage", |s| &s.shrinkage),
            ("historical", |s| &s.historical),
        ];
        let mean = |values: Vec<f64>| -> Result<Option<f64>> {
            finstack_quant_core::math::stats::mean(&values)
        };
        let mut qlike = Vec::new();
        let mut score = Vec::new();
        for (_, pick) in &models {
            qlike.push(mean(self.scores.iter().map(|s| pick(s).qlike).collect())?);
            score.push(mean(
                self.scores
                    .iter()
                    .map(|s| pick(s).negative_log_score)
                    .collect(),
            )?);
        }
        table(vec![
            text("model", models.iter().map(|m| m.0.to_owned())),
            TableColumn::try_int64("periods", models.iter().map(|_| self.scores.len()))?,
            nullable("qlike", qlike),
            nullable("negative_log_score", score),
        ])
    }
}

impl JointMetricTest {
    /// Export the metric tests: one row per metric, in label order.
    ///
    /// # Returns
    ///
    /// Columns include `name`, `estimate` and `null_value` (metric units),
    /// `std_error`, `statistic`, `p_value` (unadjusted), `adjusted_p_value`
    /// (the requested family correction), `lower` and `upper` (pointwise
    /// bounds) and `simultaneous_lower` and `simultaneous_upper` (family-wide
    /// bounds). An unbounded side is null.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let m = &self.metrics;
        table(vec![
            text("name", m.iter().map(|r| r.name.clone())),
            TableColumn::float64("estimate", m.iter().map(|r| r.estimate)),
            TableColumn::float64("null_value", m.iter().map(|r| r.null_value)),
            TableColumn::float64("std_error", m.iter().map(|r| r.std_error)),
            TableColumn::float64("statistic", m.iter().map(|r| r.statistic)),
            TableColumn::float64("p_value", m.iter().map(|r| r.p_value)),
            TableColumn::float64("adjusted_p_value", m.iter().map(|r| r.adjusted_p_value)),
            nullable("lower", m.iter().map(|r| r.lower)),
            nullable("upper", m.iter().map(|r| r.upper)),
            nullable("simultaneous_lower", m.iter().map(|r| r.simultaneous_lower)),
            nullable("simultaneous_upper", m.iter().map(|r| r.simultaneous_upper)),
        ])
    }
}

impl NowcastFit {
    /// Export one row per quarterly target estimate, in the order of
    /// [`means`](Self::means).
    ///
    /// # Returns
    ///
    /// Columns include `period` (fiscal quarter ordinal), `target`, `value` (latest
    /// outcome or estimate, series units), `observed` (whether `value` is a
    /// released outcome), `months_observed` (most visible months of the
    /// quarter among the target's equations, null for an observed outcome),
    /// `std_error` (square root of the joint covariance diagonal, null without
    /// a covariance) and `reason` (why no estimate, null otherwise).
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let n = self.rows.len();
        let std_error = (0..n).map(|i| {
            self.covariance
                .as_ref()
                .and_then(|cov| {
                    let diag = i.checked_mul(n)?.checked_add(i)?;
                    cov.get(diag)
                })
                .map(|variance| variance.max(0.0).sqrt())
        });
        table(vec![
            TableColumn::try_int64("period", self.rows.iter().map(|r| r.period))?,
            text("target", self.rows.iter().map(|r| r.target.clone())),
            nullable("value", self.rows.iter().map(|r| r.value)),
            boolean(
                "observed",
                self.rows.iter().map(|r| r.observed_id.is_some()),
            ),
            nullable_int(
                "months_observed",
                self.rows.iter().map(|r| {
                    r.equations
                        .iter()
                        .map(|eq| eq.mask.iter().copied().map(i64::from).sum::<i64>())
                        .max()
                }),
            ),
            nullable("std_error", std_error),
            TableColumn::nullable_string("reason", self.rows.iter().map(|r| r.reason.clone())),
        ])
    }
}

impl RollingFit {
    /// Export coefficient estimates by window end period in original units.
    ///
    /// # Returns
    ///
    /// One row per completed window in fit order. `end_period` is the
    /// last period ordinal in the window. The remaining columns follow
    /// `names`, with each coefficient on the scale of the original model.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent column lengths or invalid table dimensions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let mut columns = vec![TableColumn::try_int64(
            "end_period",
            self.end_periods.iter().copied(),
        )?];
        columns.extend(wide_rows(
            &self.names,
            &self.coefficients,
            "rolling coefficients",
        )?);
        table(columns)
    }
}

impl CorrelogramFit {
    /// Export pair counts, covariance and correlations by calendar lag including zero.
    ///
    /// # Returns
    ///
    /// One row per `lag` from zero upward. `pairs` counts usable observations
    /// at that separation. `acf` and `pacf` are dimensionless correlations.
    /// `autocovariance` is in squared series units.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent column lengths or invalid table dimensions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        table(vec![
            TableColumn::try_int64("lag", 0..self.acf.len())?,
            TableColumn::try_int64("pairs", self.pair_counts.iter().copied())?,
            TableColumn::float64("acf", self.acf.iter().copied()),
            TableColumn::float64("pacf", self.pacf.iter().copied()),
            TableColumn::float64("autocovariance", self.autocovariance.iter().copied()),
        ])
    }
}

impl DidFit {
    /// Export event-time contrasts with nullable uncertainty in outcome units.
    ///
    /// # Returns
    ///
    /// One row per reported `event_time` relative to adoption. The effect
    /// `estimate` is accompanied by `std_error`, `lower` and `upper`, which
    /// remain null when the corresponding inference is unavailable.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent column lengths or invalid table dimensions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        table(vec![
            TableColumn::try_int64("event_time", self.events.iter().map(|e| e.event_time))?,
            TableColumn::float64("estimate", self.events.iter().map(|e| e.effect.estimate)),
            nullable("std_error", self.events.iter().map(|e| e.effect.std_error)),
            nullable("lower", self.events.iter().map(|e| e.effect.lower)),
            nullable("upper", self.events.iter().map(|e| e.effect.upper)),
        ])
    }
}

impl GarchFit {
    /// Export in-sample conditional variances and standardized residuals by observation.
    ///
    /// # Returns
    ///
    /// One row per input observation. `row` starts at zero, `variance` is
    /// in squared return units and `standardized_residual` is dimensionless.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent column lengths or invalid table dimensions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        if self.n_obs != self.variance.len() {
            return Err(Error::Validation(
                "Expected one variance per observation".into(),
            ));
        }
        table(vec![
            TableColumn::try_int64("row", 0..self.variance.len())?,
            TableColumn::float64("variance", self.variance.iter().copied()),
            TableColumn::float64(
                "standardized_residual",
                self.standardized_residuals.iter().copied(),
            ),
        ])
    }
}

impl RegimeFit {
    /// Export two-state probabilities by zero-based modeled row.
    ///
    /// # Returns
    ///
    /// The `row` index starts at `first` after conditioning lags.
    /// `predicted_0`, `filtered_0` and `smoothed_0` give state zero's
    /// probability before the reading, after it and with later observations.
    /// The matching `_1` columns describe state one.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent column lengths or invalid table dimensions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let end = self
            .first
            .checked_add(self.filtered.len())
            .filter(|n| i64::try_from(*n).is_ok())
            .ok_or_else(|| Error::Validation("Regime row index overflow".into()))?;
        let mut columns = vec![TableColumn::try_int64("row", self.first..end)?];
        for (name, rows) in [
            ("predicted", &self.predicted),
            ("filtered", &self.filtered),
            ("smoothed", &self.smoothed),
        ] {
            for state in 0..2 {
                columns.push(TableColumn::float64(
                    format!("{name}_{state}"),
                    rows.iter().map(|pair| pair[state]),
                ));
            }
        }
        table(columns)
    }
}

impl KalmanFit {
    /// Export predicted, filtered and smoothed means by zero-based period and state.
    ///
    /// # Returns
    ///
    /// One row per `period`, then `state`, including periods with missing
    /// measurements. `predicted`, `filtered` and `smoothed` are in state
    /// units. Only the smoothed estimate conditions on later observations.
    ///
    /// # References
    ///
    /// Kalman (1960), [A New Approach to Linear Filtering and Prediction
    /// Problems](https://doi.org/10.1115/1.3662552), describes the forward
    /// prediction and filter. The smoothed column also uses the backward pass.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent column lengths or invalid table dimensions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        if self.states == 0
            || checked_product(self.periods, self.states, "state means")?
                != self.filtered_mean.len()
        {
            return Err(Error::Validation("Invalid state mean dimensions".into()));
        }
        let count = self.filtered_mean.len();
        table(vec![
            TableColumn::try_int64("period", (0..count).map(|i| i / self.states))?,
            TableColumn::try_int64("state", (0..count).map(|i| i % self.states))?,
            TableColumn::float64("filtered", self.filtered_mean.iter().copied()),
            TableColumn::float64("smoothed", self.smoothed_mean.iter().copied()),
            TableColumn::float64("predicted", self.predicted_mean.iter().copied()),
        ])
    }
}

impl ArimaFit {
    /// Export forecasts and variances by one-based horizon.
    ///
    /// # Returns
    ///
    /// One row per `horizon` in ascending order. `forecast` gives the level
    /// in original series units and `variance` the forecast error variance
    /// in squared units. A zero horizon returns an empty table.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent column lengths or invalid table dimensions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        table(vec![
            TableColumn::try_int64("horizon", 1..=self.forecasts.len())?,
            TableColumn::float64("forecast", self.forecasts.iter().copied()),
            TableColumn::float64("variance", self.forecast_variance.iter().copied()),
        ])
    }
}

impl ForecastSummary {
    /// Export accuracy by model in target units with fractional coverage.
    ///
    /// # Returns
    ///
    /// One row per `model` in score-map order. `bias` uses forecast minus
    /// actual, `mae` and `rmse` measure error magnitude, and `coverage` is
    /// null when no interval coverage was computed.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent column lengths or invalid table dimensions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        table(vec![
            text("model", self.scores.keys().cloned()),
            TableColumn::float64("bias", self.scores.values().map(|s| s.bias)),
            TableColumn::float64("mae", self.scores.values().map(|s| s.mae)),
            TableColumn::float64("rmse", self.scores.values().map(|s| s.rmse)),
            nullable("coverage", self.scores.values().map(|s| s.coverage)),
        ])
    }
}

impl DecompositionFit {
    /// Export output levels and contributions by sector in output units.
    ///
    /// # Returns
    ///
    /// One row per `sector` in input order. `base_output` and `current_output`
    /// give levels, with `change` broken down into `technology`, `final_demand`
    /// and the remaining `residual`.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent column lengths or invalid table dimensions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        table(vec![
            text("sector", self.sectors.iter().cloned()),
            TableColumn::float64("base_output", self.base_output.iter().copied()),
            TableColumn::float64("current_output", self.current_output.iter().copied()),
            TableColumn::float64("change", self.change.iter().copied()),
            TableColumn::float64("technology", self.technology.iter().copied()),
            TableColumn::float64("final_demand", self.final_demand.iter().copied()),
            TableColumn::float64("residual", self.residual.iter().copied()),
        ])
    }
}

impl SpreadStudy {
    /// Export all spreads by period, with standardized deviations only for the holdout.
    ///
    /// # Returns
    ///
    /// One row per `period` in input order with the fitted `spread`.
    /// `z_score` is null on training rows. Holdout scores use the frozen
    /// training moments.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent column lengths or invalid table dimensions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        table(vec![
            TableColumn::try_int64("period", self.spec.periods.iter().copied())?,
            TableColumn::float64(
                "spread",
                self.training_spread
                    .iter()
                    .chain(&self.holdout_spread)
                    .copied(),
            ),
            nullable(
                "z_score",
                std::iter::repeat_n(None, self.training_spread.len())
                    .chain(self.holdout_z_scores.iter().copied().map(Some)),
            ),
        ])
    }
}

impl RiskReplay {
    /// Export realizations and tail-risk forecasts by period including failed attempts.
    ///
    /// # Returns
    ///
    /// One row per scheduled `period`, oldest first. `actual`, `var` and
    /// `es` share signed decimal return or P&L units. `breached` means the
    /// actual is strictly below the quantile. A missing forecast leaves
    /// the classification null and records the reason in `failure`.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent column lengths or invalid table dimensions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        table(vec![
            TableColumn::try_int64("period", self.forecasts.iter().map(|r| r.period))?,
            TableColumn::float64("actual", self.forecasts.iter().map(|r| r.actual)),
            nullable("var", self.forecasts.iter().map(|r| r.var)),
            nullable("es", self.forecasts.iter().map(|r| r.es)),
            nullable_bool("breached", self.forecasts.iter().map(|r| r.breached)),
            TableColumn::nullable_string(
                "failure",
                self.forecasts.iter().map(|r| r.failure.clone()),
            ),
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
        assert_eq!(table.get_row_count(), 4);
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
    fn conditional_var_table_rejects_means_without_drivers() {
        let mut empty_names = path("base", 1, vec![0.01]);
        empty_names.names.clear();
        let fit = ConditionalVarFit {
            paths: vec![empty_names],
            warnings: vec![],
        };
        assert!(matches!(fit.to_table(), Err(Error::Validation(_))));
    }

    #[test]
    fn conditional_var_table_allows_empty_drivers_without_means() {
        let mut empty = path("base", 1, vec![]);
        empty.names.clear();
        let fit = ConditionalVarFit {
            paths: vec![empty],
            warnings: vec![],
        };
        let table = fit.to_table().expect("valid empty fit");
        assert_eq!(table.get_row_count(), 0);
        assert_eq!(table.get_columns().len(), 2);
    }

    #[test]
    fn checked_product_rejects_overflow() {
        assert!(matches!(
            checked_product(usize::MAX / 2 + 1, 2, "Quantile coefficients"),
            Err(Error::Validation(_))
        ));
        assert_eq!(
            checked_product(3, 4, "Quantile coefficients").expect("product fits"),
            12
        );
    }

    #[test]
    fn wide_rows_unstacks_and_rejects_ragged_rows() {
        let names = vec!["a".to_owned(), "b".to_owned()];
        let cols = wide_rows(&names, &[vec![1.0, 2.0], vec![3.0, 4.0]], "test matrix")
            .expect("rectangular rows");
        let table = table(cols).expect("table");
        assert_eq!(floats(&table, "a"), [1.0, 3.0]);
        assert_eq!(floats(&table, "b"), [2.0, 4.0]);
        assert!(matches!(
            wide_rows(&names, &[vec![1.0]], "test matrix"),
            Err(Error::Validation(_))
        ));
    }

    #[test]
    fn enum_as_str_matches_serde_tags() {
        for variant in [
            crate::ForecastExclusion::Incomplete,
            crate::ForecastExclusion::Failed,
            crate::ForecastExclusion::Superseded,
            crate::ForecastExclusion::Unmatured,
            crate::ForecastExclusion::ActualUnavailable,
        ] {
            let wire = serde_json::to_value(variant).expect("serialize ForecastExclusion");
            assert_eq!(variant.as_str(), wire.as_str().expect("string wire tag"));
        }
        for variant in [
            crate::StationarityEvidence::LevelStationary,
            crate::StationarityEvidence::TrendStationary,
            crate::StationarityEvidence::Nonstationary,
            crate::StationarityEvidence::Conflicting,
            crate::StationarityEvidence::Inconclusive,
        ] {
            let wire = serde_json::to_value(variant).expect("serialize StationarityEvidence");
            assert_eq!(variant.as_str(), wire.as_str().expect("string wire tag"));
        }
    }

    fn nullable_floats(table: &TableEnvelope, name: &str) -> Vec<Option<f64>> {
        match &table.column(name).expect("column").data {
            TableColumnData::NullableFloat64(v) => v.clone(),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn logit_table_preserves_fisher_errors_unless_slopes_are_penalized() -> Result<()> {
        let x = [0., 0., 0., 0., 1., 1., 1., 1.];
        let y = [0., 0., 0., 1., 0., 1., 1., 1.];
        let mut spec = crate::LogitSpec {
            names: vec!["signal".into()],
            intercept: true,
            ridge: 0.,
        };
        let mut fit = crate::logit(&x, &y, &spec)?;
        let table = fit.to_table()?;
        assert_eq!(table.get_row_count(), 2);
        assert_eq!(
            table.get_columns()[0].data,
            TableColumnData::String(vec!["intercept".into(), "signal".into()])
        );
        // Saturated binomial log odds and inverse Fisher errors for two groups of four.
        let estimates = floats(&table, "estimate");
        let errors = nullable_floats(&table, "std_error");
        assert!((estimates[0] - -1.0986122886681098).abs() < 1e-10);
        assert!((estimates[1] - 2.1972245773362196).abs() < 1e-10);
        assert!((errors[0].expect("intercept error") - 1.1547005383792515).abs() < 1e-10);
        assert!((errors[1].expect("slope error") - 1.632993161855452).abs() < 1e-10);

        fit.std_errors = None;
        assert!(matches!(fit.to_table(), Err(Error::Validation(_))));
        spec.ridge = 1.;
        let penalized = crate::logit(&x, &y, &spec)?.to_table()?;
        assert_eq!(nullable_floats(&penalized, "std_error"), [None, None]);
        spec.names.clear();
        let constant = crate::logit(&[], &[0., 1., 1., 1.], &spec)?.to_table()?;
        let error = nullable_floats(&constant, "std_error")[0].expect("unpenalized intercept");
        assert!((error - 1.1547005383792517).abs() < 1e-10);
        Ok(())
    }

    #[test]
    fn robust_table_preserves_term_order_and_stored_intervals() -> Result<()> {
        // Each cluster has the same symmetric residuals of ±1 about y = 2 + 3x.
        // All whole-cluster draws therefore have the same two coefficients.
        let x = [0., 0., 1., 1., 0., 0., 1., 1.];
        let y = [1., 3., 4., 6., 1., 3., 4., 6.];
        let mut spec = crate::RobustSpec {
            names: vec!["x".into()],
            intercept: true,
            tuning: 1.345,
            tolerance: 1e-8,
            max_iterations: 100,
            bootstrap: None,
        };
        let table = crate::robust(&x, &y, &spec)?.to_table()?;
        assert_eq!(table.get_row_count(), 2);
        assert_eq!(
            table.get_columns()[0].data,
            TableColumnData::String(vec!["intercept".into(), "x".into()])
        );
        let estimates = floats(&table, "estimate");
        assert!((estimates[0] - 2.).abs() < 1e-10);
        assert!((estimates[1] - 3.).abs() < 1e-10);
        for name in ["std_error", "lower", "upper"] {
            assert_eq!(nullable_floats(&table, name), [None, None]);
        }
        spec.bootstrap = Some(crate::BootstrapSpec {
            seed: 42,
            replications: 8,
            level: 0.95,
            clusters: Some(vec![1, 1, 1, 1, 2, 2, 2, 2]),
        });
        let mut fit = crate::robust(&x, &y, &spec)?;
        let table = fit.to_table()?;
        for error in nullable_floats(&table, "std_error") {
            assert!(error.expect("bootstrap error").abs() < 1e-10);
        }
        for name in ["lower", "upper"] {
            let bounds = nullable_floats(&table, name);
            assert!((bounds[0].expect("intercept bound") - 2.).abs() < 1e-10);
            assert!((bounds[1].expect("slope bound") - 3.).abs() < 1e-10);
        }
        fit.uncertainty.as_mut().expect("bootstrap").lower = Some(vec![2.]);
        assert!(matches!(fit.to_table(), Err(Error::Validation(_))));
        fit.uncertainty.as_mut().expect("bootstrap").lower = None;
        assert!(matches!(fit.to_table(), Err(Error::Validation(_))));
        Ok(())
    }

    #[test]
    fn encompassing_table_projects_adjusted_p_values_verbatim() {
        let test = |baseline: &str, p_value: Option<f64>, adjusted_p_value: Option<f64>| {
            crate::EncompassingTest {
                baseline: baseline.into(),
                challenger: "other".into(),
                intercept: None,
                slope: None,
                std_error: None,
                p_value,
                adjusted_p_value,
                unavailable: None,
            }
        };
        let empty_sample = || crate::ComparisonSample {
            first_row: 0,
            rows: vec![],
            excluded: 0,
            tested_depth: None,
        };
        // Pre-set adjusted_p_value values intentionally differ from Holm(p_value)
        // to prove to_table() projects stored fields without recomputing.
        let fit = EncompassingFit {
            groups: vec![
                crate::EncompassingGroup {
                    sample: empty_sample(),
                    tests: vec![
                        test("a", Some(0.04), Some(0.17)),
                        test("b", None, None),
                        test("c", Some(0.01), Some(0.09)),
                    ],
                },
                crate::EncompassingGroup {
                    sample: empty_sample(),
                    tests: vec![test("d", Some(0.21), Some(0.42))],
                },
            ],
        };
        let table = fit.to_table().expect("table");
        match &table.column("group").expect("group").data {
            TableColumnData::Int64(v) => assert_eq!(v, &[0, 0, 0, 1]),
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(
            nullable_floats(&table, "p_value"),
            [Some(0.04), None, Some(0.01), Some(0.21)]
        );
        assert_eq!(
            nullable_floats(&table, "adjusted_p_value"),
            [Some(0.17), None, Some(0.09), Some(0.42)]
        );
    }

    #[test]
    fn dynamic_factor_table_unstacks_month_major_ids() {
        let fit = DynamicFactorFit {
            names: vec!["orders".into(), "output".into()],
            first_month: 7,
            source_ids: vec![
                Some("o7".into()),
                None,
                Some("o8".into()),
                Some("q8".into()),
            ],
            means: vec![],
            scales: vec![],
            persistence: vec![],
            loadings: vec![],
            residual_variance: vec![],
            filtered: vec![],
            smoothed: vec![],
            log_likelihood: 0.0,
            iterations: 0,
        };
        let table = fit.to_table().expect("table");
        match &table.column("month").expect("month").data {
            TableColumnData::Int64(v) => assert_eq!(v, &[7, 8]),
            other => panic!("unexpected {other:?}"),
        }
        match &table.column("output").expect("output").data {
            TableColumnData::NullableString(v) => assert_eq!(v, &[None, Some("q8".into())]),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn equilibrium_rejects_wrong_period_count_before_allocating_a_column() {
        let fit = EquilibriumFit {
            variables: vec!["output".into()],
            shocks: vec!["shock".into()],
            steady_state: vec![0.],
            transition: vec![0.],
            impact: vec![1.],
            responses: vec![1.],
            simulation: vec![1.],
            horizon: 1,
            periods: usize::MAX,
            spectral_radius: 0.,
            max_relative_residual: 0.,
        };
        assert!(matches!(fit.to_table(), Err(Error::Validation(_))));
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn restored_table_rejects_an_unsigned_horizon_above_int64() {
        let input = r#"{"n_obs":50,"tests":[{
            "horizon":18446744073709551615,"ratio":0.5,"statistic":-2.0,
            "p_value":0.04,"adjusted_p_value":0.08
        }]}"#;
        let result: VarianceRatioTest = serde_json::from_str(input).expect("unsigned input");
        assert!(matches!(
            result.to_table(),
            Err(Error::Validation(message))
                if message == "column 'horizon' expected int64, got 18446744073709551615"
        ));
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
        assert_eq!(
            table.column("horizon").expect("horizon").data,
            TableColumnData::Int64(vec![4, 2])
        );
        assert_eq!(floats(&table, "ratio"), [0.5, 0.75]);
        assert_eq!(floats(&table, "adjusted_p_value"), [0.08, 0.3]);
    }
}
