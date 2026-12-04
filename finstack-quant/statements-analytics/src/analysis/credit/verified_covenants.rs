//! Point-in-time covenant testing over explicitly qualified statement observations.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Period, PeriodId};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, InputError, Result};
use finstack_quant_covenants::{
    CovenantAssessment, CovenantAssessmentState, CovenantEngine, CovenantForecastConfig,
    CovenantMetricId, CovenantMetricSource, CovenantScope, CovenantType, FutureBreach,
    ModelTimeSeries, ThresholdTest, forecast_breaches_generic,
};
use finstack_quant_statements::evaluator::{ObservationCutoff, RunProvenance, StatementResult};
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec, NodeValueType};
use rust_decimal::{Decimal, prelude::FromPrimitive};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;

fn invalid(message: impl Into<String>) -> Error {
    Error::Validation(message.into())
}

/// Comparable units of the elected statement observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CovenantStatementUnit {
    /// Scalar ratio in turns, such as 4.2 for 4.2x.
    Ratio,
    /// Monetary amount whose denomination must match the covenant terms.
    Money {
        /// Expected consistent ISO reporting currency.
        currency: Currency,
    },
}

/// Bind one contractual metric, denominator or springing trigger to a named node.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CovenantObservationBinding {
    /// Exact statement node identifier, with no name fallback.
    pub node: String,
    /// Expected monetary or ratio units.
    pub unit: CovenantStatementUnit,
}

/// Authoritative scope, cutoff and statement node bindings for covenant tests.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StatementCovenantSpec {
    /// Analysis scope applied to all selected contracts.
    pub scope: CovenantScope,
    /// Existing covenant instance IDs, unique and in presentation order.
    pub covenant_ids: Vec<String>,
    /// Existing period IDs, unique and in model timeline order.
    pub periods: Vec<PeriodId>,
    /// Inclusive publication cutoff agreed with the evaluated statement run.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub observed_through: Date,
    /// Named metric aliases and their admitted native units.
    pub bindings: BTreeMap<String, CovenantObservationBinding>,
}

/// Covenant results over one verified statement reporting interval.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StatementCovenantPeriod {
    /// Stored reporting period selected by the caller.
    pub period: PeriodId,
    /// Last included day of the stored fiscal or calendar interval.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub date: Date,
    /// Whether observations in this period are historical actuals.
    pub is_actual: bool,
    /// Individual effective terms, status and reports from the covenant owner.
    pub assessments: Vec<CovenantAssessment>,
    /// Available typed observations by contractual metric identity.
    pub observations: BTreeMap<String, AmountOrScalar>,
}

/// Scoped compliance and evidence retained for every requested date.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StatementCovenantAssessment {
    /// Run identity of the admitted statement.
    pub provenance: RunProvenance,
    /// Maintenance or incurrence selection.
    pub scope: CovenantScope,
    /// Historical and projected observations in request order.
    pub periods: Vec<StatementCovenantPeriod>,
}

impl StatementCovenantAssessment {
    /// Export one row per covenant test while preserving period and test order.
    ///
    /// Dates are ISO strings. Results absent for an unassessed test stay null.
    ///
    /// # Errors
    ///
    /// Returns an error if a state cannot be represented by its canonical label.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<_> = self
            .periods
            .iter()
            .flat_map(|period| period.assessments.iter().map(move |test| (period, test)))
            .collect();
        let states = rows
            .iter()
            .map(|(_, test)| finstack_quant_core::wire::serde_label(&test.state).map(Some))
            .collect::<Result<_>>()?;
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "period",
                    TableColumnData::NullableString(
                        rows.iter()
                            .map(|(p, _)| Some(p.period.to_string()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "date",
                    TableColumnData::NullableString(
                        rows.iter().map(|(p, _)| Some(p.date.to_string())).collect(),
                    ),
                ),
                TableColumn::new(
                    "is_actual",
                    TableColumnData::NullableBoolean(
                        rows.iter().map(|(p, _)| Some(p.is_actual)).collect(),
                    ),
                ),
                TableColumn::new(
                    "covenant_id",
                    TableColumnData::NullableString(
                        rows.iter()
                            .map(|(_, test)| Some(test.covenant_id.clone()))
                            .collect(),
                    ),
                ),
                TableColumn::new("state", TableColumnData::NullableString(states)),
                TableColumn::new(
                    "passed",
                    TableColumnData::NullableBoolean(
                        rows.iter()
                            .map(|(_, test)| test.report.as_ref().map(|r| r.passed))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "threshold",
                    TableColumnData::NullableFloat64(
                        rows.iter()
                            .map(|(_, test)| test.effective_threshold.filter(|x| x.is_finite()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "headroom_raw",
                    TableColumnData::NullableFloat64(
                        rows.iter()
                            .map(|(_, test)| {
                                test.report
                                    .as_ref()
                                    .and_then(|r| r.headroom_raw)
                                    .filter(|x| x.is_finite())
                            })
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "missing_metric",
                    TableColumnData::NullableString(
                        rows.iter()
                            .map(|(_, test)| test.missing_metric.clone())
                            .collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}

/// Scoped breach forecast and coverage on the approved information cut.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StatementCovenantForecast {
    /// Elected stochastic reference date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub reference_date: Date,
    /// Evidence and availability for every elected projected period.
    pub assessment: StatementCovenantAssessment,
    /// Native breach probabilities or deterministic breaches from assessed dates.
    pub breaches: Vec<FutureBreach>,
}

impl StatementCovenantForecast {
    /// Export the predicted breaches in the same order as the forecast.
    ///
    /// Dates are ISO strings. Values and headroom use the source metric's units,
    /// and breach probability is a decimal fraction. Use the assessment for
    /// the coverage and status of all elected periods.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the resulting column names or lengths are inconsistent.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        FutureBreach::to_table(&self.breaches)
    }
}

struct BoundStatement<'a> {
    results: &'a StatementResult,
    spec: &'a StatementCovenantSpec,
}

impl BoundStatement<'_> {
    fn period(&self, id: &PeriodId) -> Result<&Period> {
        self.results
            .get_periods()
            .iter()
            .find(|period| period.id == *id)
            .ok_or_else(|| {
                invalid(format!(
                    "Covenant period {id} is absent from the admitted run"
                ))
            })
    }

    fn observation(&self, metric: &str, period: &PeriodId) -> Result<AmountOrScalar> {
        let binding = self.spec.bindings.get(metric).ok_or_else(|| {
            invalid(format!(
                "No explicit statement binding for covenant metric '{metric}'"
            ))
        })?;
        let expected = match binding.unit {
            CovenantStatementUnit::Ratio => NodeValueType::Scalar,
            CovenantStatementUnit::Money { currency } => NodeValueType::Monetary { currency },
        };
        if self.results.node_value_types.get(&binding.node) != Some(&expected) {
            return Err(invalid(format!(
                "Covenant metric '{metric}' has a missing node or different stated units"
            )));
        }
        let value = self
            .results
            .get_cell(&binding.node, period)
            .and_then(|cell| cell.value)
            .ok_or_else(|| InputError::NotFound {
                id: metric.to_owned(),
            })?;
        match (binding.unit, value) {
            (CovenantStatementUnit::Ratio, AmountOrScalar::Scalar(scalar))
                if scalar.is_finite() =>
            {
                Ok(value)
            }
            (CovenantStatementUnit::Money { currency }, AmountOrScalar::Amount(money))
                if money.currency() == currency
                    && Decimal::from_f64(money.amount()) == Some(money.amount_decimal()) =>
            {
                Ok(value)
            }
            _ => Err(invalid(format!(
                "Covenant metric '{metric}' has invalid, mismatched or unrepresentable observation units"
            ))),
        }
    }
}

struct PeriodSource<'a> {
    source: &'a BoundStatement<'a>,
    period: PeriodId,
    observations: Mutex<BTreeMap<String, AmountOrScalar>>,
}

impl CovenantMetricSource for PeriodSource<'_> {
    fn get_metric(&self, metric: &CovenantMetricId) -> Result<f64> {
        let value = self.source.observation(metric.as_str(), &self.period)?;
        self.observations
            .lock()
            .map_err(|error| Error::Internal(error.to_string()))?
            .insert(metric.as_str().to_owned(), value);
        Ok(value.value())
    }
}

impl ModelTimeSeries for BoundStatement<'_> {
    fn get_scalar(&self, node_id: &str, period: &PeriodId) -> Option<f64> {
        self.observation(node_id, period)
            .ok()
            .map(|value| value.value())
    }

    fn period_start_date(&self, period: &PeriodId) -> Result<Date> {
        Ok(self.period(period)?.start)
    }

    fn period_end_date(&self, period: &PeriodId) -> Result<Date> {
        self.period(period)?
            .end
            .previous_day()
            .ok_or_else(|| invalid("Covenant period has no included last day"))
    }
}

/// Assess selected covenants against authored observations from a verified statement model.
///
/// # Arguments
/// * `engine` - Covenant terms, schedules, waivers and windows, held read-only.
/// * `model` - Unchanged source model whose periods and source identity produced the results.
/// * `results` - Dated evaluations of the selected source model.
/// * `spec` - Explicit cutoff, scope, selected covenant IDs and ordered dates, plus metric bindings.
///
/// # Errors
/// Rejects mismatched point-in-time provenance, invalid bindings, unknown or
/// duplicate requests and invalid financial observations. Missing or masked
/// applicable observations are recorded as incomplete on their test row.
pub fn assess_statement_covenants(
    engine: &CovenantEngine,
    model: &FinancialModelSpec,
    results: &StatementResult,
    spec: &StatementCovenantSpec,
) -> Result<StatementCovenantAssessment> {
    let verified = results
        .provenance
        .as_ref()
        .filter(|run| {
            run.source_snapshot.is_some()
                && run
                    .valuation_date
                    .is_some_and(|date| date >= spec.observed_through)
                && run.observation_cutoff == ObservationCutoff::Through(spec.observed_through)
        })
        .ok_or_else(|| {
            invalid("Covenant observations require a sourced statement run at the elected cutoff")
        })?;
    let expected = RunProvenance::for_run(
        model,
        verified.observation_cutoff,
        verified.valuation_date,
        verified.market_content_hash.clone(),
    )?;
    if &expected != verified || results.periods.as_ref() != Some(&model.periods) {
        return Err(invalid(
            "Covenant statement run does not match its source model or period plan",
        ));
    }
    let source = BoundStatement { results, spec };
    let ordered = spec
        .periods
        .iter()
        .map(|id| source.period(id))
        .collect::<Result<Vec<_>>>()?;
    if ordered.is_empty()
        || ordered
            .windows(2)
            .any(|window| window[0].end >= window[1].end)
    {
        return Err(invalid(
            "Covenant assessment needs distinct periods in statement order",
        ));
    }
    let mut rows = Vec::with_capacity(ordered.len());
    for period in ordered {
        let date = source.period_end_date(&period.id)?;
        if period.is_actual && date > spec.observed_through {
            return Err(invalid(
                "Actual covenant period closes after the elected information cutoff",
            ));
        }
        let period_source = PeriodSource {
            source: &source,
            period: period.id,
            observations: Mutex::default(),
        };
        let assessments =
            engine.assess_selected(&period_source, date, spec.scope, &spec.covenant_ids)?;
        let observations = period_source
            .observations
            .into_inner()
            .map_err(|error| Error::Internal(error.to_string()))?;
        rows.push(StatementCovenantPeriod {
            period: period.id,
            date,
            is_actual: period.is_actual,
            assessments,
            observations,
        });
    }
    Ok(StatementCovenantAssessment {
        provenance: verified.clone(),
        scope: spec.scope,
        periods: rows,
    })
}

/// Forecast breaches on the explicitly selected, assessed projected intervals.
///
/// # Arguments
/// * `engine` - Immutable covenant engine selecting effective terms and lender waivers.
/// * `model` - Original statement model on the elected publication basis.
/// * `results` - Verified evaluated observations carrying the approved period plan.
/// * `spec` - The selected forecasts, covenant identities, bindings and information cutoff.
/// * `config` - Elected stochastic or deterministic policy with an explicit reference date.
///
/// # Errors
/// Rejects invalid or mismatched scope, actual periods, missing reference date,
/// and inadmissible volatility or forecast inputs. Coverage remains visible
/// for projected periods on which measurements were incomplete.
pub fn forecast_statement_covenants(
    engine: &CovenantEngine,
    model: &FinancialModelSpec,
    results: &StatementResult,
    spec: &StatementCovenantSpec,
    config: CovenantForecastConfig,
) -> Result<StatementCovenantForecast> {
    let reference_date = config
        .reference_date
        .filter(|date| *date >= spec.observed_through)
        .ok_or_else(|| {
            invalid("Covenant forecast requires an explicit reference date on or after the cutoff")
        })?;
    if config.scope != spec.scope || (config.stochastic && config.volatility.is_none()) {
        return Err(invalid(
            "Covenant forecast requires the elected scope and explicit stochastic volatility",
        ));
    }
    let assessment = assess_statement_covenants(engine, model, results, spec)?;
    if assessment
        .periods
        .iter()
        .any(|period| period.is_actual || period.date <= reference_date)
    {
        return Err(invalid(
            "Covenant forecasts require projected test dates after the reference date",
        ));
    }
    let time_series = BoundStatement { results, spec };
    let mut breaches = Vec::new();
    let mut forecasted = false;
    for id in &spec.covenant_ids {
        let periods = assessment
            .periods
            .iter()
            .filter(|period| {
                period.assessments.iter().any(|outcome| {
                    outcome.covenant_id == *id && outcome.state == CovenantAssessmentState::Assessed
                })
            })
            .map(|period| period.period)
            .collect::<Vec<_>>();
        if periods.is_empty() {
            continue;
        }
        forecasted = true;
        let mut scoped = engine.clone();
        scoped.specs.retain(|test| test.covenant.label == *id);
        for window in &mut scoped.windows {
            window.covenants.retain(|test| test.covenant.label == *id);
        }
        scoped.waivers.retain(|waiver| waiver.covenant_id == *id);
        breaches.extend(forecast_breaches_generic(
            &scoped,
            &time_series,
            &periods,
            config.clone(),
        )?);
    }
    if !forecasted {
        return Ok(StatementCovenantForecast {
            reference_date,
            assessment,
            breaches: forecast_breaches_generic(engine, &time_series, &[], config)?,
        });
    }
    breaches.sort_by(|a, b| {
        a.breach_date
            .cmp(&b.breach_date)
            .then_with(|| a.covenant_id.cmp(&b.covenant_id))
    });
    Ok(StatementCovenantForecast {
        reference_date,
        assessment,
        breaches,
    })
}

/// Optional component-node binding mapping one ratio covenant to its numerator
/// and/or denominator monetary statement nodes so dollar EBITDA cushion, equity
/// cure, and debt paydown amounts can be derived from a [`StatementCovenantAssessment`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CovenantCushionBinding {
    /// Covenant instance identifier matching `CovenantAssessment::covenant_id`.
    pub covenant_id: String,
    /// Statement node holding the ratio numerator (e.g., gross/net debt for
    /// max-leverage tests, or LTM EBITDA for min-coverage/DSCR tests).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numerator_node: Option<String>,
    /// Statement node holding the ratio denominator (e.g., LTM EBITDA for
    /// max-leverage tests, or LTM cash interest / debt service for min-coverage tests).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denominator_node: Option<String>,
}

/// Per-period, per-covenant EBITDA cushion and cure sizing row returned by
/// [`compute_covenant_cushions`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CovenantCushionRow {
    /// Assessment period identifier.
    pub period: PeriodId,
    /// Inclusive period-end observation date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub date: Date,
    /// Covenant instance identifier.
    pub covenant_id: String,
    /// Whether the covenant passed (`None` if unassessed/waived/inactive).
    pub passed: Option<bool>,
    /// Observed covenant metric value (`None` if unassessed).
    pub actual_value: Option<f64>,
    /// Effective covenant threshold after schedules and waivers (`None` if unassessed).
    pub threshold: Option<f64>,
    /// Percentage drop in EBITDA before breaching as a decimal (`0.25` means
    /// EBITDA can fall 25% before breach; negative means EBITDA must rise to
    /// cure). Computed as `1 - actual / threshold` for max-leverage tests and
    /// `1 - threshold / actual` for min-coverage/DSCR tests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ebitda_cushion_pct: Option<f64>,
    /// Signed monetary EBITDA cushion before breach (negative when in breach),
    /// derived from the bound component nodes in their currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denominator_cushion_amount: Option<Money>,
    /// Non-negative monetary EBITDA equity cure required to satisfy the test
    /// (`0` when passing; `debt / threshold - ebitda` for max-leverage breaches
    /// and `threshold * service - ebitda` for min-coverage breaches).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equity_cure_required: Option<Money>,
    /// Non-negative monetary debt paydown required to satisfy a max-leverage
    /// test (`0` when passing; `debt - threshold * ebitda` when breaching;
    /// `None` for non-leverage covenants or when debt/EBITDA bindings are absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debt_paydown_required: Option<Money>,
}

impl CovenantCushionRow {
    /// Export covenant cushion rows as a [`TableEnvelope`].
    ///
    /// Columns: `period`, `date`, `covenant_id`, `passed`, `actual_value`,
    /// `threshold`, `ebitda_cushion_pct`, `denominator_cushion_amount`,
    /// `equity_cure_required`, `debt_paydown_required`, and `currency`.
    ///
    /// # Arguments
    ///
    /// * `rows` - Cushion rows returned by [`compute_covenant_cushions`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if table assembly fails.
    pub fn to_table(rows: &[Self]) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "period",
                    TableColumnData::String(rows.iter().map(|r| r.period.to_string()).collect()),
                ),
                TableColumn::new(
                    "date",
                    TableColumnData::String(rows.iter().map(|r| r.date.to_string()).collect()),
                ),
                TableColumn::new(
                    "covenant_id",
                    TableColumnData::String(rows.iter().map(|r| r.covenant_id.clone()).collect()),
                ),
                TableColumn::new(
                    "passed",
                    TableColumnData::NullableBoolean(rows.iter().map(|r| r.passed).collect()),
                ),
                TableColumn::new(
                    "actual_value",
                    TableColumnData::NullableFloat64(rows.iter().map(|r| r.actual_value).collect()),
                ),
                TableColumn::new(
                    "threshold",
                    TableColumnData::NullableFloat64(rows.iter().map(|r| r.threshold).collect()),
                ),
                TableColumn::new(
                    "ebitda_cushion_pct",
                    TableColumnData::NullableFloat64(
                        rows.iter().map(|r| r.ebitda_cushion_pct).collect(),
                    ),
                ),
                TableColumn::new(
                    "denominator_cushion_amount",
                    TableColumnData::NullableFloat64(
                        rows.iter()
                            .map(|r| r.denominator_cushion_amount.map(|m| m.amount()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "equity_cure_required",
                    TableColumnData::NullableFloat64(
                        rows.iter()
                            .map(|r| r.equity_cure_required.map(|m| m.amount()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "debt_paydown_required",
                    TableColumnData::NullableFloat64(
                        rows.iter()
                            .map(|r| r.debt_paydown_required.map(|m| m.amount()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "currency",
                    TableColumnData::NullableString(
                        rows.iter()
                            .map(|r| {
                                r.denominator_cushion_amount
                                    .or(r.equity_cure_required)
                                    .or(r.debt_paydown_required)
                                    .map(|m| m.currency().to_string())
                            })
                            .collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}

#[derive(Clone, Copy)]
enum RatioCovenantKind {
    /// Ratio = Debt / EBITDA <= threshold (EBITDA in denominator).
    MaxLeverage,
    /// Ratio = EBITDA / Service >= threshold (EBITDA in numerator).
    MinCoverage,
}

fn classify_ratio_covenant(
    terms: Option<&finstack_quant_covenants::CovenantSpec>,
) -> Option<RatioCovenantKind> {
    let spec = terms?;
    match &spec.covenant.covenant_type {
        CovenantType::MaxDebtToEbitda { .. }
        | CovenantType::MaxTotalLeverage { .. }
        | CovenantType::MaxSeniorLeverage { .. }
        | CovenantType::MaxNetDebtToEbitda { .. }
        | CovenantType::Custom {
            test: ThresholdTest::Maximum(_),
            ..
        } => Some(RatioCovenantKind::MaxLeverage),
        CovenantType::MinInterestCoverage { .. }
        | CovenantType::MinFixedChargeCoverage { .. }
        | CovenantType::MinDscr { .. }
        | CovenantType::MinAssetCoverage { .. }
        | CovenantType::Custom {
            test: ThresholdTest::Minimum(_),
            ..
        } => Some(RatioCovenantKind::MinCoverage),
        _ => None,
    }
}

/// Compute per-period EBITDA percentage cushions, dollar EBITDA cushions,
/// equity cures, and debt paydown amounts from a verified
/// [`StatementCovenantAssessment`].
///
/// # Arguments
///
/// * `assessment` - Assessed statement covenant report produced by
///   [`assess_statement_covenants`].
/// * `results` - Evaluated statement results holding any monetary numerator and
///   denominator nodes named in `bindings`.
/// * `bindings` - Optional per-covenant component bindings supplying numerator
///   and/or denominator statement nodes for dollar cushion and cure sizing.
///   Covenants without a binding still receive `ebitda_cushion_pct` when
///   assessed.
///
/// # Returns
///
/// One [`CovenantCushionRow`] per `(period, covenant)` entry in `assessment`,
/// preserving period and covenant order.
///
/// # Errors
///
/// Returns a validation error if `bindings` contains duplicate `covenant_id`
/// entries or if a bound numerator and denominator node are in different
/// currencies in the same period.
pub fn compute_covenant_cushions(
    assessment: &StatementCovenantAssessment,
    results: &StatementResult,
    bindings: &[CovenantCushionBinding],
) -> Result<Vec<CovenantCushionRow>> {
    let mut binding_map: BTreeMap<&str, &CovenantCushionBinding> = BTreeMap::new();
    for b in bindings {
        if binding_map.insert(b.covenant_id.as_str(), b).is_some() {
            return Err(invalid(format!(
                "Duplicate covenant cushion binding for '{}'",
                b.covenant_id
            )));
        }
    }

    let mut rows = Vec::new();
    for period_row in &assessment.periods {
        for cov in &period_row.assessments {
            let report = cov.report.as_ref();
            let passed = report.map(|r| r.passed);
            let actual = report
                .and_then(|r| r.actual_value)
                .filter(|v| v.is_finite());
            let threshold = cov
                .effective_threshold
                .or_else(|| report.and_then(|r| r.threshold))
                .filter(|v| v.is_finite());

            let kind = (cov.state == CovenantAssessmentState::Assessed)
                .then(|| classify_ratio_covenant(cov.terms.as_ref()))
                .flatten();

            let ebitda_cushion_pct = match (kind, actual, threshold) {
                (Some(RatioCovenantKind::MaxLeverage), Some(act), Some(thr)) if thr > 0.0 => {
                    let c = 1.0 - act / thr;
                    c.is_finite().then_some(c)
                }
                (Some(RatioCovenantKind::MinCoverage), Some(act), Some(thr)) if act > 0.0 => {
                    let c = 1.0 - thr / act;
                    c.is_finite().then_some(c)
                }
                _ => None,
            };

            let binding = binding_map.get(cov.covenant_id.as_str()).copied();
            let read_money = |node: Option<&str>| -> Option<Money> {
                node.and_then(|n| results.get_money(n, &period_row.period))
            };
            let num_money = binding.and_then(|b| read_money(b.numerator_node.as_deref()));
            let den_money = binding.and_then(|b| read_money(b.denominator_node.as_deref()));

            if let (Some(n), Some(d)) = (num_money, den_money)
                && n.currency() != d.currency()
            {
                return Err(invalid(format!(
                    "Covenant '{}' cushion bindings have mismatched currencies ({} vs {}) in {}",
                    cov.covenant_id,
                    n.currency(),
                    d.currency(),
                    period_row.period
                )));
            }

            let mut denominator_cushion_amount = None;
            let mut equity_cure_required = None;
            let mut debt_paydown_required = None;

            if let (Some(kind), Some(thr)) = (kind, threshold)
                && thr > 0.0
            {
                match kind {
                    RatioCovenantKind::MaxLeverage => {
                        if let (Some(debt), Some(ebitda)) = (num_money, den_money) {
                            let ccy = ebitda.currency();
                            let cushion_amt = ebitda.amount() - debt.amount() / thr;
                            if cushion_amt.is_finite() {
                                denominator_cushion_amount = Some(Money::new(cushion_amt, ccy)?);
                                equity_cure_required =
                                    Some(Money::new((-cushion_amt).max(0.0), ccy)?);
                            }
                            let paydown_amt = (debt.amount() - thr * ebitda.amount()).max(0.0);
                            if paydown_amt.is_finite() {
                                debt_paydown_required = Some(Money::new(paydown_amt, ccy)?);
                            }
                        } else if let (Some(ebitda), Some(pct)) = (den_money, ebitda_cushion_pct) {
                            let ccy = ebitda.currency();
                            let cushion_amt = ebitda.amount() * pct;
                            if cushion_amt.is_finite() {
                                denominator_cushion_amount = Some(Money::new(cushion_amt, ccy)?);
                                equity_cure_required =
                                    Some(Money::new((-cushion_amt).max(0.0), ccy)?);
                            }
                        }
                    }
                    RatioCovenantKind::MinCoverage => {
                        if let (Some(ebitda), Some(service)) = (num_money, den_money) {
                            let ccy = ebitda.currency();
                            let cushion_amt = ebitda.amount() - thr * service.amount();
                            if cushion_amt.is_finite() {
                                denominator_cushion_amount = Some(Money::new(cushion_amt, ccy)?);
                                equity_cure_required =
                                    Some(Money::new((-cushion_amt).max(0.0), ccy)?);
                            }
                        } else if let (Some(ebitda), Some(pct)) = (num_money, ebitda_cushion_pct) {
                            let ccy = ebitda.currency();
                            let cushion_amt = ebitda.amount() * pct;
                            if cushion_amt.is_finite() {
                                denominator_cushion_amount = Some(Money::new(cushion_amt, ccy)?);
                                equity_cure_required =
                                    Some(Money::new((-cushion_amt).max(0.0), ccy)?);
                            }
                        }
                    }
                }
            }

            rows.push(CovenantCushionRow {
                period: period_row.period,
                date: period_row.date,
                covenant_id: cov.covenant_id.clone(),
                passed,
                actual_value: actual,
                threshold,
                ebitda_cushion_pct,
                denominator_cushion_amount,
                equity_cure_required,
                debt_paydown_required,
            });
        }
    }

    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::{dates::Tenor, market_data::context::MarketContext};
    use finstack_quant_covenants::{
        Covenant, CovenantSpec, CovenantType, CovenantWaiver, SpringingCondition, ThresholdTest,
    };
    use finstack_quant_statements::{builder::ModelBuilder, evaluator::Evaluator};
    use time::macros::date;

    #[test]
    fn qualified_covenants_keep_breach_missing_and_untriggered_evidence() {
        let q1 = PeriodId::quarter(2025, 1).unwrap();
        let q2 = PeriodId::quarter(2025, 2).unwrap();
        let day = date!(2024 - 12 - 31);
        let mut b = ModelBuilder::new("observations");
        b.periods("2025Q1..Q2", None).unwrap();
        b.source_snapshot("approved-forecast");
        b.value_scalar("net_leverage", &[(q1, 4.2)]);
        b.value_scalar("utilization", &[(q1, 0.3), (q2, 0.3)]);
        let model = b.build().unwrap();
        let results = Evaluator::new()
            .evaluate_with_market(
                &model,
                &MarketContext::new(),
                day,
                ObservationCutoff::Through(day),
            )
            .unwrap();

        let mut engine = CovenantEngine::default();
        let ordinary = |label| {
            Covenant::new(
                CovenantType::MaxDebtToEbitda { threshold: 4.0 },
                Tenor::quarterly(),
                label,
            )
        };
        engine.add_spec(CovenantSpec::with_metric(ordinary("leverage"), "leverage"));
        let mut inactive = ordinary("inactive");
        inactive.is_active = false;
        engine.add_spec(CovenantSpec::with_metric(inactive, "never-used"));
        let mut spring = ordinary("spring");
        spring.springing_condition = Some(SpringingCondition {
            metric_id: CovenantMetricId::from("utilization"),
            test: ThresholdTest::Minimum(0.5),
        });
        engine.add_spec(CovenantSpec::with_metric(spring, "never-used"));
        engine.add_spec(CovenantSpec::with_metric(ordinary("waived"), "never-used"));
        engine.waivers.push(CovenantWaiver {
            covenant_id: "waived".to_owned(),
            effective_date: day,
            expiry_date: None,
            amended_threshold: None,
            description: "training waiver".to_owned(),
        });
        let spec = StatementCovenantSpec {
            scope: CovenantScope::Maintenance,
            covenant_ids: ["leverage", "inactive", "spring", "waived"]
                .map(str::to_owned)
                .to_vec(),
            periods: vec![q1, q2],
            observed_through: day,
            bindings: BTreeMap::from([
                (
                    "leverage".into(),
                    CovenantObservationBinding {
                        node: "net_leverage".into(),
                        unit: CovenantStatementUnit::Ratio,
                    },
                ),
                (
                    "utilization".into(),
                    CovenantObservationBinding {
                        node: "utilization".into(),
                        unit: CovenantStatementUnit::Ratio,
                    },
                ),
            ]),
        };
        let reported = assess_statement_covenants(&engine, &model, &results, &spec).unwrap();
        let first = &reported.periods[0];
        let second = &reported.periods[1];
        assert_eq!(first.date, date!(2025 - 03 - 31));
        assert!(!first.is_actual);
        assert_eq!(
            first
                .assessments
                .iter()
                .map(|row| row.state)
                .collect::<Vec<_>>(),
            [
                CovenantAssessmentState::Assessed,
                CovenantAssessmentState::Inactive,
                CovenantAssessmentState::Untriggered,
                CovenantAssessmentState::Waived
            ],
        );
        let measured = first.assessments[0].report.as_ref().unwrap();
        assert!(!measured.passed);
        assert!((measured.headroom_raw.unwrap() + 0.2).abs() < 1e-12);
        assert_eq!(
            second.assessments[0].state,
            CovenantAssessmentState::Incomplete
        );
        assert_eq!(
            second.assessments[0].missing_metric.as_deref(),
            Some("leverage")
        );
        assert!(engine.breach_history.is_empty());
        let forecast = forecast_statement_covenants(
            &engine,
            &model,
            &results,
            &spec,
            CovenantForecastConfig {
                reference_date: Some(day),
                ..CovenantForecastConfig::default()
            },
        )
        .unwrap();
        assert_eq!(forecast.breaches.len(), 1);
        assert_eq!(
            forecast.assessment.periods[1].assessments[0].state,
            CovenantAssessmentState::Incomplete
        );
        assert!(engine.breach_history.is_empty());
    }

    #[test]
    fn compute_covenant_cushions_sizes_ebitda_cushion_equity_cure_and_debt_paydown() {
        let q1 = PeriodId::quarter(2025, 1).unwrap();
        let q2 = PeriodId::quarter(2025, 2).unwrap();
        let day = date!(2024 - 12 - 31);
        let usd = |v: f64| Money::new(v, Currency::USD).unwrap();

        // Q1 (passing): Debt = 300, EBITDA = 100 (3.0x vs max 4.0x), Service = 25 (4.0x vs min 2.0x)
        //   MaxLeverage: ebitda_cushion_pct = 1 - 3/4 = +25%, cushion = +25, cure = 0, paydown = 0.
        //   MinCoverage: ebitda_cushion_pct = 1 - 2/4 = +50%, cushion = +50, cure = 0.
        // Q2 (breaching): Debt = 500, EBITDA = 100 (5.0x vs max 4.0x), Service = 60 (1.6667x vs min 2.0x)
        //   MaxLeverage: ebitda_cushion_pct = 1 - 5/4 = -25%, cushion = -25, cure = 25, paydown = 100.
        //   MinCoverage: ebitda_cushion_pct = 1 - 2/(100/60) = -20%, cushion = -20, cure = 20.
        let mut b = ModelBuilder::new("cushions");
        b.periods("2025Q1..Q2", None).unwrap();
        b.source_snapshot("approved-forecast");
        b.value_money("debt", &[(q1, usd(300.0)), (q2, usd(500.0))]);
        b.value_money("ebitda", &[(q1, usd(100.0)), (q2, usd(100.0))]);
        b.value_money("service", &[(q1, usd(25.0)), (q2, usd(60.0))]);
        b.compute("leverage", "ratio(debt, ebitda)").unwrap();
        b.compute("dscr", "ratio(ebitda, service)").unwrap();
        let model = b.build().unwrap();
        let results = Evaluator::new()
            .evaluate_with_market(
                &model,
                &MarketContext::new(),
                day,
                ObservationCutoff::Through(day),
            )
            .unwrap();

        let mut engine = CovenantEngine::default();
        engine.add_spec(CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MaxTotalLeverage { threshold: 4.0 },
                Tenor::quarterly(),
                "max_lev",
            ),
            "lev_metric",
        ));
        engine.add_spec(CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MinDscr { threshold: 2.0 },
                Tenor::quarterly(),
                "min_dscr",
            ),
            "dscr_metric",
        ));
        let spec = StatementCovenantSpec {
            scope: CovenantScope::Maintenance,
            covenant_ids: vec!["max_lev".into(), "min_dscr".into()],
            periods: vec![q1, q2],
            observed_through: day,
            bindings: BTreeMap::from([
                (
                    "lev_metric".into(),
                    CovenantObservationBinding {
                        node: "leverage".into(),
                        unit: CovenantStatementUnit::Ratio,
                    },
                ),
                (
                    "dscr_metric".into(),
                    CovenantObservationBinding {
                        node: "dscr".into(),
                        unit: CovenantStatementUnit::Ratio,
                    },
                ),
            ]),
        };
        let assessed = assess_statement_covenants(&engine, &model, &results, &spec).unwrap();
        let cushion_rows = compute_covenant_cushions(
            &assessed,
            &results,
            &[
                CovenantCushionBinding {
                    covenant_id: "max_lev".into(),
                    numerator_node: Some("debt".into()),
                    denominator_node: Some("ebitda".into()),
                },
                CovenantCushionBinding {
                    covenant_id: "min_dscr".into(),
                    numerator_node: Some("ebitda".into()),
                    denominator_node: Some("service".into()),
                },
            ],
        )
        .unwrap();
        assert_eq!(cushion_rows.len(), 4);

        // Q1 max_lev (passing)
        assert!((cushion_rows[0].ebitda_cushion_pct.unwrap() - 0.25).abs() < 1e-12);
        assert_eq!(cushion_rows[0].denominator_cushion_amount, Some(usd(25.0)));
        assert_eq!(cushion_rows[0].equity_cure_required, Some(usd(0.0)));
        assert_eq!(cushion_rows[0].debt_paydown_required, Some(usd(0.0)));

        // Q1 min_dscr (passing)
        assert!((cushion_rows[1].ebitda_cushion_pct.unwrap() - 0.50).abs() < 1e-12);
        assert_eq!(cushion_rows[1].denominator_cushion_amount, Some(usd(50.0)));
        assert_eq!(cushion_rows[1].equity_cure_required, Some(usd(0.0)));
        assert_eq!(cushion_rows[1].debt_paydown_required, None);

        // Q2 max_lev (breaching)
        assert!((cushion_rows[2].ebitda_cushion_pct.unwrap() + 0.25).abs() < 1e-12);
        assert_eq!(cushion_rows[2].denominator_cushion_amount, Some(usd(-25.0)));
        assert_eq!(cushion_rows[2].equity_cure_required, Some(usd(25.0)));
        assert_eq!(cushion_rows[2].debt_paydown_required, Some(usd(100.0)));

        // Q2 min_dscr (breaching)
        assert!((cushion_rows[3].ebitda_cushion_pct.unwrap() + 0.20).abs() < 1e-12);
        assert_eq!(cushion_rows[3].denominator_cushion_amount, Some(usd(-20.0)));
        assert_eq!(cushion_rows[3].equity_cure_required, Some(usd(20.0)));
        assert_eq!(cushion_rows[3].debt_paydown_required, None);

        let table = CovenantCushionRow::to_table(&cushion_rows).unwrap();
        assert_eq!(table.row_count, 4);
        assert_eq!(table.columns.len(), 11);
    }
}
