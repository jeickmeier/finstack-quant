//! Generic covenant forecasting orchestration and [`ModelTimeSeries`] trait.

use super::sim::{McParams, McQuery, lognormal_breach_probability, simulate_metric_grid};
use super::types::{
    BatchCovenantForecast, BreachInclusionReason, CovenantForecast, CovenantForecastConfig,
    ForecastCoverageEntry, ForecastMode, FutureBreach, SamplingEndpointFlag,
};
use crate::engine::{
    BoundKind, CovenantEngine, CovenantOutcome, CovenantSpec, CovenantValue, HeadroomOverflow,
    IndeterminateReason, ThresholdSource, evaluate_numeric, springing_condition_met,
    validate_metric,
};
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};

/// Minimal read-only adapter to query typed model time-series values and map periods to dates.
pub trait ModelTimeSeries: Send + Sync {
    /// Read the typed metric observation, or `Ok(None)` when unavailable.
    ///
    /// # Arguments
    ///
    /// * `node_id` - Exact metric identifier in the model.
    /// * `period` - Model period identifying the observation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the observation exists but is invalid or unrepresentable.
    fn get_metric(&self, node_id: &str, period: &PeriodId) -> Result<Option<CovenantValue>>;

    /// Resolve the inclusive period end from the model calendar; unknown periods fail.
    ///
    /// # Arguments
    ///
    /// * `period` - Exact model period, including frequency and fiscal identity.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `period` is unknown or has a mismatched frequency.
    fn period_end_date(&self, period: &PeriodId) -> Result<Date>;

    /// Resolve the inclusive period start from the model calendar; unknown periods fail.
    ///
    /// # Arguments
    ///
    /// * `period` - Exact model period, including frequency and fiscal identity.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `period` is unknown or has a mismatched frequency.
    fn period_start_date(&self, period: &PeriodId) -> Result<Date>;

    /// Return the source actual/projected classification for `period`, when known.
    ///
    /// # Arguments
    ///
    /// * `period` - Exact model period.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `period` is unknown or invalid.
    fn period_is_actual(&self, period: &PeriodId) -> Result<Option<bool>> {
        let _ = period;
        Ok(None)
    }
}

struct PointResult {
    date: Date,
    effective_description: String,
    outcome: CovenantOutcome,
    projected_value: Option<CovenantValue>,
    threshold: Option<CovenantValue>,
    threshold_source: Option<ThresholdSource>,
    headroom: Option<f64>,
    headroom_raw: Option<CovenantValue>,
    headroom_overflow: Option<HeadroomOverflow>,
    indeterminate_reason: Option<IndeterminateReason>,
    missing_metric: Option<String>,
    breach_probability: Option<f64>,
    breach_probability_stderr: Option<f64>,
    sampling_endpoint_flag: Option<SamplingEndpointFlag>,
    mc_candidate: Option<(BoundKind, f64, f64)>,
}

/// Forecast one covenant (numeric or qualitative) across supplied model periods.
///
/// # Arguments
///
/// * `covenant` - Validated covenant specification.
/// * `model` - Read-only time-series model providing typed observations and dates.
/// * `periods` - Non-empty periods with strictly increasing end dates (projected only).
/// * `config` - Explicit forecast mode, scope, and optional stochastic alert cutoff.
///
/// # Errors
///
/// Returns [`Error::Validation`] for invalid config, terms, periods, actual periods,
/// dates before a stochastic reference date, or invalid observations; returns
/// [`Error::Computation`] for unresolved analytic or Monte Carlo numerical failures.
pub(crate) fn forecast_covenant_generic<MTS: ModelTimeSeries>(
    covenant: &CovenantSpec,
    model: &MTS,
    periods: &[PeriodId],
    config: CovenantForecastConfig,
) -> Result<CovenantForecast> {
    config.validate()?;
    covenant.validate()?;
    validate_periods(model, periods, config.mode.reference_date())?;
    let (grid_horizons, grid_index_by_date) = build_mc_grid(model, periods, &config.mode)?;
    let mut points = evaluate_spec_points(covenant, model, periods, None, &config.mode)?;
    if let ForecastMode::MonteCarlo {
        volatility,
        num_paths,
        seed,
        antithetic,
        ..
    } = config.mode
        && volatility > 0.0
    {
        let mut queries = Vec::new();
        let mut indices = Vec::new();
        for (i, pt) in points.iter().enumerate() {
            if let Some((bound_kind, base, threshold)) = pt.mc_candidate
                && let Some(&grid_index) = grid_index_by_date.get(&pt.date)
            {
                queries.push(McQuery {
                    grid_index,
                    bound_kind,
                    base,
                    threshold,
                });
                indices.push(i);
            }
        }
        if !queries.is_empty() {
            let metric_name = covenant
                .metric_id
                .as_ref()
                .map(|id| id.as_str())
                .ok_or_else(|| Error::Validation("numeric covenant requires metric_id".into()))?;
            let results = simulate_metric_grid(
                metric_name,
                &grid_horizons,
                &queries,
                McParams {
                    sigma: volatility,
                    seed,
                    num_paths,
                    antithetic,
                },
            )?;
            for (q_idx, &row_idx) in indices.iter().enumerate() {
                points[row_idx].breach_probability = Some(results[q_idx].probability);
                points[row_idx].breach_probability_stderr = Some(results[q_idx].stderr);
                points[row_idx].sampling_endpoint_flag = Some(results[q_idx].endpoint_flag);
            }
        }
    }
    assemble_forecast(covenant, config, points)
}

/// Forecast every applicable covenant in `config.scope` over `periods`.
///
/// Reports complete coverage (including inactive, waived, untriggered,
/// incomplete, indeterminate, and qualitative `RequiresExternalAssessment`
/// tests) separately from sorted base-case breaches and stochastic alerts.
///
/// # Arguments
///
/// * `engine` - Valid covenant engine supplying specs, windows, and waivers.
/// * `model` - Read-only time-series model providing typed observations and dates.
/// * `periods` - Non-empty periods with strictly increasing end dates (projected only).
/// * `config` - Explicit scope, forecast mode, and optional stochastic alert cutoff.
///
/// # Errors
///
/// Returns [`Error::Validation`] for invalid engine, config, periods, actual periods,
/// or invalid observations, and [`Error::Computation`] on numerical failures.
pub fn forecast_breaches_generic<MTS: ModelTimeSeries>(
    engine: &CovenantEngine,
    model: &MTS,
    periods: &[PeriodId],
    config: CovenantForecastConfig,
) -> Result<BatchCovenantForecast> {
    forecast_breaches_impl(engine, model, periods, None, config)
}

/// Forecast selected `(covenant_id, period)` pairs while keeping Monte Carlo
/// Brownian shocks aligned to the full `periods` time grid.
///
/// # Arguments
///
/// * `engine` - Valid covenant engine supplying specs, windows, and waivers.
/// * `model` - Read-only time-series model providing typed observations and dates.
/// * `periods` - Non-empty periods defining the full calendar and shared MC grid.
/// * `selected` - Map from covenant instance label to eligible period IDs.
/// * `config` - Explicit scope, forecast mode, and optional stochastic alert cutoff.
///
/// # Errors
///
/// Returns [`Error::Validation`] for invalid engine, config, periods, actual periods,
/// or invalid observations, and [`Error::Computation`] on numerical failures.
pub fn forecast_breaches_selected_generic<MTS: ModelTimeSeries>(
    engine: &CovenantEngine,
    model: &MTS,
    periods: &[PeriodId],
    selected: &BTreeMap<String, BTreeSet<PeriodId>>,
    config: CovenantForecastConfig,
) -> Result<BatchCovenantForecast> {
    forecast_breaches_impl(engine, model, periods, Some(selected), config)
}

fn forecast_breaches_impl<MTS: ModelTimeSeries>(
    engine: &CovenantEngine,
    model: &MTS,
    periods: &[PeriodId],
    selected: Option<&BTreeMap<String, BTreeSet<PeriodId>>>,
    config: CovenantForecastConfig,
) -> Result<BatchCovenantForecast> {
    config.validate()?;
    engine.validate()?;
    validate_periods(model, periods, config.mode.reference_date())?;

    let known_descriptions: Option<BTreeMap<&str, String>> = selected.map(|_| {
        let mut map = BTreeMap::new();
        for spec in engine
            .specs
            .iter()
            .chain(engine.windows.iter().flat_map(|w| w.covenants.iter()))
            .filter(|s| s.covenant.scope == config.scope)
        {
            map.entry(spec.covenant.label.as_str())
                .or_insert_with(|| spec.covenant.description());
        }
        map
    });
    if let (Some(sel), Some(known)) = (selected, &known_descriptions) {
        for cid in sel.keys() {
            if !known.contains_key(cid.as_str()) {
                return Err(Error::Validation(format!(
                    "Unknown selected covenant '{cid}' in the elected scope"
                )));
            }
        }
    }

    let mut test_dates = Vec::with_capacity(periods.len());
    let mut groups: Vec<(&CovenantSpec, Vec<PeriodId>)> = Vec::new();
    let mut inactive_coverage = Vec::new();
    for period in periods {
        let date = model.period_end_date(period)?;
        test_dates.push(date);
        let mut covered_on_date: BTreeSet<&str> = BTreeSet::new();
        for spec in engine.applicable_specs(date) {
            if spec.covenant.scope != config.scope {
                continue;
            }
            if selected.is_some_and(|sel| {
                !sel.get(&spec.covenant.label)
                    .is_some_and(|set| set.contains(period))
            }) {
                continue;
            }
            covered_on_date.insert(spec.covenant.label.as_str());
            if let Some((_, dates)) = groups
                .iter_mut()
                .find(|(existing, _)| std::ptr::eq(*existing, spec))
            {
                dates.push(*period);
            } else {
                groups.push((spec, vec![*period]));
            }
        }
        if let (Some(sel), Some(known)) = (selected, &known_descriptions) {
            for (cid, sel_periods) in sel {
                if sel_periods.contains(period) && !covered_on_date.contains(cid.as_str()) {
                    inactive_coverage.push(ForecastCoverageEntry {
                        covenant_id: cid.clone(),
                        test_date: date,
                        covenant_description: known[cid.as_str()].clone(),
                        outcome: CovenantOutcome::Inactive,
                        threshold: None,
                        threshold_source: None,
                        missing_metric: None,
                        breach_probability: None,
                        breach_probability_stderr: None,
                        sampling_endpoint_flag: None,
                    });
                }
            }
        }
    }

    let (grid_horizons, grid_index_by_date) = build_mc_grid(model, periods, &config.mode)?;
    let mut group_outputs: Vec<(&CovenantSpec, Vec<PointResult>)> =
        Vec::with_capacity(groups.len());
    let mut queries_by_metric: BTreeMap<String, Vec<(usize, usize, McQuery)>> = BTreeMap::new();

    for (g_idx, (spec, spec_periods)) in groups.into_iter().enumerate() {
        let points = evaluate_spec_points(spec, model, &spec_periods, Some(engine), &config.mode)?;
        if matches!(config.mode, ForecastMode::MonteCarlo { volatility, .. } if volatility > 0.0) {
            for (p_idx, pt) in points.iter().enumerate() {
                if let Some((bound_kind, base, threshold)) = pt.mc_candidate
                    && let Some(&grid_index) = grid_index_by_date.get(&pt.date)
                {
                    let name = spec
                        .metric_id
                        .as_ref()
                        .map(|id| id.as_str())
                        .ok_or_else(|| {
                            Error::Validation("numeric covenant requires metric_id".into())
                        })?;
                    queries_by_metric.entry(name.to_owned()).or_default().push((
                        g_idx,
                        p_idx,
                        McQuery {
                            grid_index,
                            bound_kind,
                            base,
                            threshold,
                        },
                    ));
                }
            }
        }
        group_outputs.push((spec, points));
    }

    if let ForecastMode::MonteCarlo {
        volatility,
        num_paths,
        seed,
        antithetic,
        ..
    } = config.mode
        && volatility > 0.0
    {
        let params = McParams {
            sigma: volatility,
            seed,
            num_paths,
            antithetic,
        };
        for (metric_name, entries) in queries_by_metric {
            let queries: Vec<McQuery> = entries.iter().map(|(_, _, q)| *q).collect();
            let results = simulate_metric_grid(&metric_name, &grid_horizons, &queries, params)?;
            for (q_idx, (g_idx, p_idx, _)) in entries.into_iter().enumerate() {
                let pt = &mut group_outputs[g_idx].1[p_idx];
                pt.breach_probability = Some(results[q_idx].probability);
                pt.breach_probability_stderr = Some(results[q_idx].stderr);
                pt.sampling_endpoint_flag = Some(results[q_idx].endpoint_flag);
            }
        }
    }

    let cutoff = config.breach_probability_cutoff;
    let mut coverage = inactive_coverage;
    let mut breaches = Vec::new();
    for (spec, points) in group_outputs {
        let cid = spec.covenant.label.clone();
        for pt in points {
            coverage.push(ForecastCoverageEntry {
                covenant_id: cid.clone(),
                test_date: pt.date,
                covenant_description: pt.effective_description.clone(),
                outcome: pt.outcome,
                threshold: pt.threshold,
                threshold_source: pt.threshold_source,
                missing_metric: pt.missing_metric.clone(),
                breach_probability: pt.breach_probability,
                breach_probability_stderr: pt.breach_probability_stderr,
                sampling_endpoint_flag: pt.sampling_endpoint_flag,
            });
            let mut reasons = Vec::new();
            if pt.outcome == CovenantOutcome::Breached {
                reasons.push(BreachInclusionReason::BaseCaseBreach);
            }
            if let Some(c) = cutoff
                && pt.breach_probability.is_some_and(|p| p > 0.0 && p >= c)
            {
                reasons.push(BreachInclusionReason::ProbabilityAlert);
            }
            if !reasons.is_empty()
                && let (Some(threshold), Some(threshold_source)) =
                    (pt.threshold, pt.threshold_source)
            {
                breaches.push(FutureBreach {
                    covenant_id: cid.clone(),
                    covenant_description: pt.effective_description,
                    breach_date: pt.date,
                    outcome: pt.outcome,
                    projected_value: pt.projected_value,
                    threshold,
                    threshold_source,
                    headroom: pt.headroom,
                    headroom_raw: pt.headroom_raw,
                    headroom_overflow: pt.headroom_overflow,
                    indeterminate_reason: pt.indeterminate_reason,
                    breach_probability: pt.breach_probability,
                    breach_probability_stderr: pt.breach_probability_stderr,
                    sampling_endpoint_flag: pt.sampling_endpoint_flag,
                    inclusion_reasons: reasons,
                });
            }
        }
    }

    coverage.sort_by(|a, b| {
        a.test_date
            .cmp(&b.test_date)
            .then_with(|| a.covenant_id.cmp(&b.covenant_id))
    });
    breaches.sort_by(|a, b| {
        a.breach_date
            .cmp(&b.breach_date)
            .then_with(|| a.covenant_id.cmp(&b.covenant_id))
    });

    let sampling_meta = config.mode.sampling_meta();
    Ok(BatchCovenantForecast {
        config,
        sampling_meta,
        test_dates,
        coverage,
        breaches,
    })
}

fn evaluate_spec_points<MTS: ModelTimeSeries>(
    spec: &CovenantSpec,
    model: &MTS,
    periods: &[PeriodId],
    engine: Option<&CovenantEngine>,
    mode: &ForecastMode,
) -> Result<Vec<PointResult>> {
    let mut points = Vec::with_capacity(periods.len());
    for period in periods {
        let date = model.period_end_date(period)?;
        let empty = |outcome, description: String| PointResult {
            date,
            effective_description: description,
            outcome,
            projected_value: None,
            threshold: None,
            threshold_source: None,
            headroom: None,
            headroom_raw: None,
            headroom_overflow: None,
            indeterminate_reason: None,
            missing_metric: None,
            breach_probability: None,
            breach_probability_stderr: None,
            sampling_endpoint_flag: None,
            mc_candidate: None,
        };

        if !spec.covenant.is_active {
            points.push(empty(
                CovenantOutcome::Inactive,
                spec.covenant.description(),
            ));
            continue;
        }
        if engine
            .and_then(|e| e.active_waiver(&spec.covenant.label, date))
            .is_some_and(|w| w.amended_threshold.is_none())
        {
            points.push(empty(CovenantOutcome::Waived, spec.covenant.description()));
            continue;
        }
        if let Some(cond) = &spec.covenant.springing_condition {
            let Some(val) = model.get_metric(cond.metric_id.as_str(), period)? else {
                let mut pt = empty(CovenantOutcome::Incomplete, spec.covenant.description());
                pt.missing_metric = Some(format!("springing_metric:{}", cond.metric_id.as_str()));
                points.push(pt);
                continue;
            };
            validate_metric(cond.metric_id.as_str(), val)?;
            if !springing_condition_met(val, cond.test)? {
                points.push(empty(
                    CovenantOutcome::Untriggered,
                    spec.covenant.description(),
                ));
                continue;
            }
        }
        let thr_pair = match engine {
            Some(e) => e.effective_threshold_with_source(spec, date),
            None => spec
                .threshold_schedule
                .as_ref()
                .and_then(|s| s.threshold_for(date))
                .map(|t| (t, ThresholdSource::Schedule))
                .or_else(|| {
                    spec.covenant
                        .covenant_type
                        .get_threshold()
                        .map(|t| (t, ThresholdSource::Static))
                }),
        };
        let Some((threshold, threshold_source)) = thr_pair else {
            points.push(empty(
                CovenantOutcome::RequiresExternalAssessment,
                spec.covenant.description(),
            ));
            continue;
        };
        let desc = spec.covenant.description_with_threshold(Some(threshold));
        let Some(metric_id) = &spec.metric_id else {
            return Err(Error::Validation(format!(
                "numeric covenant '{}' requires metric_id",
                spec.covenant.label
            )));
        };
        let Some(raw_value) = model.get_metric(metric_id.as_str(), period)? else {
            let mut pt = empty(CovenantOutcome::Incomplete, desc);
            pt.threshold = Some(threshold);
            pt.threshold_source = Some(threshold_source);
            pt.missing_metric = Some(format!(
                "metric '{}' in period {period}",
                metric_id.as_str()
            ));
            points.push(pt);
            continue;
        };
        validate_metric(metric_id.as_str(), raw_value)?;
        let denominator = match &spec.denominator_metric_id {
            Some(denom_id) => {
                let Some(val) = model.get_metric(denom_id.as_str(), period)? else {
                    let mut pt = empty(CovenantOutcome::Incomplete, desc);
                    pt.threshold = Some(threshold);
                    pt.threshold_source = Some(threshold_source);
                    pt.missing_metric =
                        Some(format!("metric '{}' in period {period}", denom_id.as_str()));
                    points.push(pt);
                    continue;
                };
                validate_metric(denom_id.as_str(), val)?;
                Some(val)
            }
            None => None,
        };

        let eval = evaluate_numeric(spec, raw_value, denominator, threshold, threshold_source)?;
        let mut pt = PointResult {
            date,
            effective_description: desc,
            outcome: eval.outcome,
            projected_value: eval.actual_value,
            threshold: eval.threshold,
            threshold_source: eval.threshold_source,
            headroom: eval.headroom,
            headroom_raw: eval.headroom_raw,
            headroom_overflow: eval.headroom_overflow,
            indeterminate_reason: eval.indeterminate_reason,
            missing_metric: None,
            breach_probability: None,
            breach_probability_stderr: None,
            sampling_endpoint_flag: None,
            mc_candidate: None,
        };

        if eval.indeterminate_reason.is_none()
            && let Some(bound_kind) = spec.covenant.covenant_type.bound_kind()
        {
            let base_indicator = f64::from(eval.outcome == CovenantOutcome::Breached);
            match *mode {
                ForecastMode::Deterministic => {
                    pt.breach_probability = Some(base_indicator);
                    pt.breach_probability_stderr = Some(0.0);
                }
                ForecastMode::Analytic {
                    volatility,
                    reference_date,
                } => {
                    let base = raw_value.to_f64_checked()?;
                    let thr = match spec.covenant.comparison_rounding {
                        Some(rounding) => {
                            rounding.stochastic_boundary_f64(threshold, bound_kind)?
                        }
                        None => threshold.to_f64_checked()?,
                    };
                    let t_years = (date - reference_date).whole_days() as f64 / 365.25;
                    if base > 0.0 {
                        if volatility == 0.0 || t_years == 0.0 {
                            pt.breach_probability = Some(base_indicator);
                        } else {
                            pt.breach_probability = Some(lognormal_breach_probability(
                                bound_kind, base, thr, volatility, t_years,
                            )?);
                        }
                        pt.breach_probability_stderr = Some(0.0);
                    }
                }
                ForecastMode::MonteCarlo {
                    volatility,
                    reference_date,
                    ..
                } => {
                    let base = raw_value.to_f64_checked()?;
                    let thr = match spec.covenant.comparison_rounding {
                        Some(rounding) => {
                            rounding.stochastic_boundary_f64(threshold, bound_kind)?
                        }
                        None => threshold.to_f64_checked()?,
                    };
                    let t_years = (date - reference_date).whole_days() as f64 / 365.25;
                    if base > 0.0 {
                        if volatility == 0.0 || t_years == 0.0 {
                            pt.breach_probability = Some(base_indicator);
                            pt.breach_probability_stderr = Some(0.0);
                        } else {
                            pt.mc_candidate = Some((bound_kind, base, thr));
                        }
                    }
                }
            }
        }
        points.push(pt);
    }
    Ok(points)
}

fn assemble_forecast(
    spec: &CovenantSpec,
    config: CovenantForecastConfig,
    points: Vec<PointResult>,
) -> Result<CovenantForecast> {
    let mut first_breach_date = None;
    let mut min_headroom_date = None;
    let mut min_headroom_value: Option<f64> = None;
    let mut min_headroom_raw_date = None;
    let mut min_headroom_raw_value: Option<CovenantValue> = None;

    let n = points.len();
    let mut test_dates = Vec::with_capacity(n);
    let mut effective_descriptions = Vec::with_capacity(n);
    let mut outcomes = Vec::with_capacity(n);
    let mut projected_values = Vec::with_capacity(n);
    let mut thresholds = Vec::with_capacity(n);
    let mut threshold_sources = Vec::with_capacity(n);
    let mut headroom = Vec::with_capacity(n);
    let mut headroom_raw = Vec::with_capacity(n);
    let mut headroom_overflow = Vec::with_capacity(n);
    let mut indeterminate_reasons = Vec::with_capacity(n);
    let mut missing_metrics = Vec::with_capacity(n);
    let mut breach_probability = Vec::with_capacity(n);
    let mut breach_probability_stderr = Vec::with_capacity(n);
    let mut sampling_endpoint_flags = Vec::with_capacity(n);

    for pt in points {
        if pt.outcome == CovenantOutcome::Breached && first_breach_date.is_none() {
            first_breach_date = Some(pt.date);
        }
        if let Some(h) = pt.headroom
            && min_headroom_value.is_none_or(|cur| h < cur)
        {
            min_headroom_date = Some(pt.date);
            min_headroom_value = Some(h);
        }
        if let Some(hr) = pt.headroom_raw {
            let is_smaller = match min_headroom_raw_value {
                None => true,
                Some(cur) if cur.same_domain(&hr) => hr.compare_same_domain(&cur)?.is_lt(),
                Some(_) => false,
            };
            if is_smaller {
                min_headroom_raw_date = Some(pt.date);
                min_headroom_raw_value = Some(hr);
            }
        }
        test_dates.push(pt.date);
        effective_descriptions.push(pt.effective_description);
        outcomes.push(pt.outcome);
        projected_values.push(pt.projected_value);
        thresholds.push(pt.threshold);
        threshold_sources.push(pt.threshold_source);
        headroom.push(pt.headroom);
        headroom_raw.push(pt.headroom_raw);
        headroom_overflow.push(pt.headroom_overflow);
        indeterminate_reasons.push(pt.indeterminate_reason);
        missing_metrics.push(pt.missing_metric);
        breach_probability.push(pt.breach_probability);
        breach_probability_stderr.push(pt.breach_probability_stderr);
        sampling_endpoint_flags.push(pt.sampling_endpoint_flag);
    }

    let sampling_meta = config.mode.sampling_meta();
    let forecast = CovenantForecast {
        covenant_id: spec.covenant.label.clone(),
        covenant_description: spec.covenant.description(),
        effective_descriptions,
        comparator: spec.covenant.covenant_type.bound_kind(),
        resolved_config: config,
        sampling_meta,
        test_dates,
        outcomes,
        projected_values,
        thresholds,
        threshold_sources,
        headroom,
        headroom_raw,
        headroom_overflow,
        indeterminate_reasons,
        missing_metrics,
        breach_probability,
        breach_probability_stderr,
        sampling_endpoint_flags,
        first_breach_date,
        min_headroom_date,
        min_headroom_value,
        min_headroom_raw_date,
        min_headroom_raw_value,
    };
    forecast.validate()?;
    Ok(forecast)
}

fn build_mc_grid<MTS: ModelTimeSeries>(
    model: &MTS,
    periods: &[PeriodId],
    mode: &ForecastMode,
) -> Result<(Vec<f64>, BTreeMap<Date, usize>)> {
    let mut grid_horizons = Vec::new();
    let mut grid_index_by_date = BTreeMap::new();
    if let ForecastMode::MonteCarlo { reference_date, .. } = *mode {
        for pid in periods {
            let date = model.period_end_date(pid)?;
            let t_years = (date - reference_date).whole_days() as f64 / 365.25;
            if t_years > 0.0 {
                let idx = grid_horizons.len();
                grid_horizons.push(t_years);
                grid_index_by_date.insert(date, idx);
            }
        }
    }
    Ok((grid_horizons, grid_index_by_date))
}

fn validate_periods<MTS: ModelTimeSeries>(
    model: &MTS,
    periods: &[PeriodId],
    reference: Option<Date>,
) -> Result<()> {
    if periods.is_empty() {
        return Err(Error::Validation("no periods provided".into()));
    }
    let mut previous = None;
    for period in periods {
        let date = model.period_end_date(period)?;
        if model.period_start_date(period)? > date {
            return Err(Error::Validation(
                "model period starts after its end".into(),
            ));
        }
        if model.period_is_actual(period)? == Some(true) {
            return Err(Error::Validation(
                "covenant forecasts require projected periods, not actuals".into(),
            ));
        }
        if previous.is_some_and(|p| date <= p) || reference.is_some_and(|r| date < r) {
            return Err(Error::Validation(
                "forecast dates must be strictly increasing and on or after reference_date".into(),
            ));
        }
        previous = Some(date);
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/forward.rs"]
mod tests;
