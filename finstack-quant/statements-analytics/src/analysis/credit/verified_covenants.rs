//! Point-in-time covenant testing over explicitly qualified statement observations.

use finstack_quant_core::dates::{Date, Period, PeriodId};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, InputError, Result};
use finstack_quant_covenants::{
    CovenantAssessment, CovenantEngine, CovenantForecastConfig, CovenantMetricId,
    CovenantMetricSource, CovenantOutcome, CovenantReport, CovenantScope, CovenantType,
    CovenantValue, FutureBreach, ModelTimeSeries, MonteCarloSamplingMeta,
    forecast_breaches_selected_generic,
};
use finstack_quant_statements::evaluator::{ObservationCutoff, RunProvenance, StatementResult};
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec, NodeValueType};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

fn invalid(message: impl Into<String>) -> Error {
    Error::Validation(message.into())
}

fn amount_or_scalar_to_covenant_value(value: AmountOrScalar) -> CovenantValue {
    match value {
        AmountOrScalar::Scalar(x) => CovenantValue::Scalar(x),
        AmountOrScalar::Amount(m) => CovenantValue::Money(m),
    }
}

use finstack_quant_statements::capital_structure::{
    CovenantObservationBinding, CovenantStatementUnit,
};

/// Authoritative scope, cutoff and statement node bindings for covenant tests.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatementCovenantSpec {
    /// Analysis scope applied to all selected contracts.
    pub scope: CovenantScope,
    /// Existing covenant instance IDs, unique and in presentation order.
    pub covenant_ids: Vec<String>,
    /// Existing period IDs, unique and in model timeline order.
    pub periods: Vec<PeriodId>,
    /// Inclusive publication cutoff agreed with the evaluated statement run.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub observed_through: Date,
    /// Named metric aliases and their admitted native units.
    pub bindings: BTreeMap<String, CovenantObservationBinding>,
}

/// Covenant results over one verified statement reporting interval.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatementCovenantPeriod {
    /// Stored reporting period selected by the caller.
    pub period: PeriodId,
    /// Last included day of the stored fiscal or calendar interval.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Whether observations in this period are historical actuals.
    pub is_actual: bool,
    /// Individual effective terms, status and reports from the covenant owner.
    pub assessments: Vec<CovenantAssessment>,
    /// Available typed observations by contractual metric identity.
    pub observations: BTreeMap<String, AmountOrScalar>,
}

/// Scoped compliance and evidence retained for every requested date.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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
    /// Returns an error if a label cannot be serialized or a numeric value
    /// overflows binary64.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<_> = self
            .periods
            .iter()
            .flat_map(|period| period.assessments.iter().map(move |test| (period, test)))
            .collect();
        let outcomes = rows
            .iter()
            .map(|(_, test)| finstack_quant_core::wire::serde_label(&test.outcome))
            .collect::<Result<_>>()?;
        let thresholds = rows
            .iter()
            .map(|(_, test)| {
                test.effective_threshold
                    .as_ref()
                    .map(CovenantValue::to_f64_checked)
                    .transpose()
            })
            .collect::<Result<_>>()?;
        let threshold_sources = rows
            .iter()
            .map(|(_, test)| {
                test.threshold_source
                    .as_ref()
                    .map(finstack_quant_core::wire::serde_label)
                    .transpose()
            })
            .collect::<Result<_>>()?;
        let headrooms_raw = rows
            .iter()
            .map(|(_, test)| {
                test.report
                    .as_ref()
                    .and_then(|r| r.headroom_raw.as_ref())
                    .map(CovenantValue::to_f64_checked)
                    .transpose()
            })
            .collect::<Result<_>>()?;
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "period",
                    TableColumnData::String(
                        rows.iter().map(|(p, _)| p.period.to_string()).collect(),
                    ),
                ),
                TableColumn::new(
                    "date",
                    TableColumnData::String(rows.iter().map(|(p, _)| p.date.to_string()).collect()),
                ),
                TableColumn::new(
                    "is_actual",
                    TableColumnData::Boolean(rows.iter().map(|(p, _)| p.is_actual).collect()),
                ),
                TableColumn::new(
                    "covenant_id",
                    TableColumnData::String(
                        rows.iter()
                            .map(|(_, test)| test.covenant_id.clone())
                            .collect(),
                    ),
                ),
                TableColumn::new("outcome", TableColumnData::String(outcomes)),
                TableColumn::new(
                    "passed",
                    TableColumnData::NullableBoolean(
                        rows.iter()
                            .map(|(_, test)| test.report.as_ref().and_then(CovenantReport::passed))
                            .collect(),
                    ),
                ),
                TableColumn::new("threshold", TableColumnData::NullableFloat64(thresholds)),
                TableColumn::new(
                    "threshold_source",
                    TableColumnData::NullableString(threshold_sources),
                ),
                TableColumn::new(
                    "headroom_raw",
                    TableColumnData::NullableFloat64(headrooms_raw),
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
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatementCovenantForecast {
    /// Resolved forecast configuration used to produce this forecast.
    pub config: CovenantForecastConfig,
    /// Monte Carlo sampling metadata when run in Monte Carlo mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampling_meta: Option<MonteCarloSamplingMeta>,
    /// Explicit stochastic reference date (`None` in deterministic mode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub reference_date: Option<Date>,
    /// Evidence and availability for every elected projected period.
    pub assessment: StatementCovenantAssessment,
    /// Base-case breaches and stochastic probability alerts from assessed dates.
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
    /// Returns a validation error if any breach fails validation or table assembly fails.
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
            .find(|period| period.get_id() == *id)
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
                if money.currency() == currency =>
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
    fn get_metric(&self, metric: &CovenantMetricId) -> Result<CovenantValue> {
        let value = self.source.observation(metric.as_str(), &self.period)?;
        self.observations
            .lock()
            .map_err(|error| Error::Internal(error.to_string()))?
            .insert(metric.as_str().to_owned(), value);
        Ok(amount_or_scalar_to_covenant_value(value))
    }
}

impl ModelTimeSeries for BoundStatement<'_> {
    fn get_metric(&self, node_id: &str, period: &PeriodId) -> Result<Option<CovenantValue>> {
        match self.observation(node_id, period) {
            Ok(value) => Ok(Some(amount_or_scalar_to_covenant_value(value))),
            Err(Error::Input(InputError::NotFound { .. })) => Ok(None),
            Err(err) => Err(err),
        }
    }

    fn period_start_date(&self, period: &PeriodId) -> Result<Date> {
        Ok(self.period(period)?.get_start())
    }

    fn period_end_date(&self, period: &PeriodId) -> Result<Date> {
        self.period(period)?
            .get_end()
            .previous_day()
            .ok_or_else(|| invalid("Covenant period has no included last day"))
    }

    fn period_is_actual(&self, period: &PeriodId) -> Result<Option<bool>> {
        Ok(Some(self.period(period)?.is_actual()))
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
            .any(|window| window[0].get_end() >= window[1].get_end())
    {
        return Err(invalid(
            "Covenant assessment needs distinct periods in statement order",
        ));
    }
    let mut rows = Vec::with_capacity(ordered.len());
    for period in ordered {
        let date = source.period_end_date(&period.get_id())?;
        if period.is_actual() && date > spec.observed_through {
            return Err(invalid(
                "Actual covenant period closes after the elected information cutoff",
            ));
        }
        let period_source = PeriodSource {
            source: &source,
            period: period.get_id(),
            observations: Mutex::default(),
        };
        let mut assessments =
            engine.assess_selected(&period_source, date, spec.scope, &spec.covenant_ids)?;
        for item in &mut assessments {
            if let Some(report) = item.report.as_mut() {
                report.is_actual = Some(period.is_actual());
            }
        }
        let observations = period_source
            .observations
            .into_inner()
            .map_err(|error| Error::Internal(error.to_string()))?;
        rows.push(StatementCovenantPeriod {
            period: period.get_id(),
            date,
            is_actual: period.is_actual(),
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
/// * `config` - Explicit deterministic, analytic, or Monte Carlo forecast configuration.
///
/// # Errors
/// Rejects invalid or mismatched scope, actual periods, stochastic reference
/// dates before the cutoff or on/after any forecast date, and invalid forecast
/// or observation inputs. Coverage remains visible for every selected test.
pub fn forecast_statement_covenants(
    engine: &CovenantEngine,
    model: &FinancialModelSpec,
    results: &StatementResult,
    spec: &StatementCovenantSpec,
    config: CovenantForecastConfig,
) -> Result<StatementCovenantForecast> {
    config.validate()?;
    if config.scope != spec.scope {
        return Err(invalid(
            "Covenant forecast scope must match StatementCovenantSpec scope",
        ));
    }
    let reference_date = config.mode.reference_date();
    if let Some(ref_date) = reference_date
        && ref_date < spec.observed_through
    {
        return Err(invalid(
            "Covenant forecast reference date must be on or after the cutoff",
        ));
    }
    let assessment = assess_statement_covenants(engine, model, results, spec)?;
    if assessment.periods.iter().any(|period| {
        period.is_actual || reference_date.is_some_and(|ref_date| period.date <= ref_date)
    }) {
        return Err(invalid(
            "Covenant forecasts require projected test dates after the reference date",
        ));
    }
    let time_series = BoundStatement { results, spec };
    let all_periods: BTreeSet<PeriodId> = spec.periods.iter().copied().collect();
    let selected: BTreeMap<String, BTreeSet<PeriodId>> = spec
        .covenant_ids
        .iter()
        .map(|id| (id.clone(), all_periods.clone()))
        .collect();
    let batch =
        forecast_breaches_selected_generic(engine, &time_series, &spec.periods, &selected, config)?;
    Ok(StatementCovenantForecast {
        config: batch.config,
        sampling_meta: batch.sampling_meta,
        reference_date,
        assessment,
        breaches: batch.breaches,
    })
}

/// Optional component-node binding mapping one ratio covenant to its numerator
/// and/or denominator monetary statement nodes so dollar EBITDA cushion, equity
/// cure, and debt paydown amounts can be derived from a [`StatementCovenantAssessment`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantCushionRow {
    /// Assessment period identifier.
    pub period: PeriodId,
    /// Inclusive period-end observation date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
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
    /// cure). Computed as `1 - actual / threshold` for EBITDA max-leverage tests
    /// (`MaxDebtToEbitda`, `MaxTotalLeverage`, `MaxSeniorLeverage`,
    /// `MaxNetDebtToEbitda`) and `1 - threshold / actual` for EBITDA
    /// min-coverage tests (`MinInterestCoverage`, `MinFixedChargeCoverage`,
    /// `MinDscr`). `None` for non-EBITDA covenants, net-cash leverage
    /// (`actual < 0` or negative numerator), or non-positive EBITDA / service.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ebitda_cushion_fraction: Option<f64>,
    /// Signed monetary EBITDA cushion before breach (negative when in breach),
    /// derived from the bound component nodes in their currency. `None` for
    /// non-EBITDA covenants, net-cash leverage (`debt < 0`), non-positive
    /// coverage debt service, or unguarded negative-EBITDA fallback cases.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denominator_cushion_amount: Option<Money>,
    /// Non-negative monetary EBITDA equity cure required to satisfy an EBITDA
    /// ratio test (`0` when passing or in net cash; `debt / threshold - ebitda`
    /// for max-leverage breaches with `debt >= 0` and `threshold * service -
    /// ebitda` for min-coverage breaches with `service > 0`). `None` for
    /// non-EBITDA covenants or invalid denominator domains.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equity_cure_required: Option<Money>,
    /// Non-negative monetary debt paydown required to satisfy an EBITDA
    /// max-leverage test (`0` when passing or in net cash;
    /// `debt - threshold * ebitda` when breaching with `ebitda > 0`). `None`
    /// for non-leverage covenants, non-positive EBITDA with positive debt, or
    /// when debt/EBITDA bindings are absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debt_paydown_required: Option<Money>,
}

impl CovenantCushionRow {
    /// Export covenant cushion rows as a [`TableEnvelope`].
    ///
    /// Columns: `period`, `date`, `covenant_id`, `passed`, `actual_value`,
    /// `threshold`, `ebitda_cushion_fraction`, `denominator_cushion_amount`,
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
                    TableColumnData::NullableFloat64(
                        rows.iter()
                            .map(|r| r.actual_value.filter(|x| x.is_finite()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "threshold",
                    TableColumnData::NullableFloat64(
                        rows.iter()
                            .map(|r| r.threshold.filter(|x| x.is_finite()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "ebitda_cushion_fraction",
                    TableColumnData::NullableFloat64(
                        rows.iter()
                            .map(|r| r.ebitda_cushion_fraction.filter(|x| x.is_finite()))
                            .collect(),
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
        | CovenantType::MaxNetDebtToEbitda { .. } => Some(RatioCovenantKind::MaxLeverage),
        CovenantType::MinInterestCoverage { .. }
        | CovenantType::MinFixedChargeCoverage { .. }
        | CovenantType::MinDscr { .. } => Some(RatioCovenantKind::MinCoverage),
        CovenantType::MinAssetCoverage { .. }
        | CovenantType::MaxLtv { .. }
        | CovenantType::MinDebtYield { .. }
        | CovenantType::MaxCapex { .. }
        | CovenantType::MinLiquidity { .. }
        | CovenantType::Basket { .. }
        | CovenantType::Negative { .. }
        | CovenantType::Affirmative { .. }
        | CovenantType::Custom { .. } => None,
    }
}

/// Compute per-period EBITDA percentage cushions, dollar EBITDA cushions,
/// equity cures, and debt paydown amounts from a verified
/// [`StatementCovenantAssessment`].
///
/// Only explicit EBITDA leverage covenants (`MaxDebtToEbitda`,
/// `MaxTotalLeverage`, `MaxSeniorLeverage`, `MaxNetDebtToEbitda`) and EBITDA
/// coverage covenants (`MinInterestCoverage`, `MinFixedChargeCoverage`,
/// `MinDscr`) are sized; non-EBITDA covenants (`MinAssetCoverage`, `MaxLtv`,
/// `MinDebtYield`, `Custom`, and operational/dollar covenants) leave all four
/// cushion/cure/paydown fields `None`. Net-cash leverage (`debt < 0` or
/// `actual < 0`) omits percentage and dollar cushions and reports zero cure and
/// paydown when bound; non-positive EBITDA with positive debt omits
/// `debt_paydown_required` and `ebitda_cushion_fraction`; non-positive coverage
/// debt service omits percentage, dollar cushion, and cure.
///
/// # Arguments
///
/// * `assessment` - Assessed statement covenant report produced by
///   [`assess_statement_covenants`].
/// * `results` - Evaluated statement results holding any monetary numerator and
///   denominator nodes named in `bindings`.
/// * `bindings` - Optional per-covenant component bindings supplying numerator
///   and/or denominator statement nodes for dollar cushion and cure sizing.
///   Covenants without a binding still receive `ebitda_cushion_fraction` when
///   assessed on a supported EBITDA ratio in a valid domain.
///
/// # Returns
///
/// One [`CovenantCushionRow`] per `(period, covenant)` entry in `assessment`,
/// preserving period and covenant order.
///
/// # Errors
///
/// Returns a validation error if `bindings` contains blank or duplicate
/// `covenant_id` entries, blank or missing/non-monetary `numerator_node` or
/// `denominator_node` references, mismatched currencies in the same period, or
/// monetary arithmetic overflow.
pub fn compute_covenant_cushions(
    assessment: &StatementCovenantAssessment,
    results: &StatementResult,
    bindings: &[CovenantCushionBinding],
) -> Result<Vec<CovenantCushionRow>> {
    let mut binding_map: BTreeMap<&str, &CovenantCushionBinding> = BTreeMap::new();
    for b in bindings {
        if b.covenant_id.trim().is_empty() {
            return Err(invalid(
                "Covenant cushion binding covenant_id must not be empty",
            ));
        }
        if binding_map.insert(b.covenant_id.as_str(), b).is_some() {
            return Err(invalid(format!(
                "Duplicate covenant cushion binding for '{}'",
                b.covenant_id
            )));
        }
        for (role, node_opt) in [
            ("numerator_node", b.numerator_node.as_deref()),
            ("denominator_node", b.denominator_node.as_deref()),
        ] {
            if let Some(node) = node_opt {
                if node.trim().is_empty() {
                    return Err(invalid(format!(
                        "Covenant '{}' cushion binding {role} must not be empty",
                        b.covenant_id
                    )));
                }
                if !matches!(
                    results.node_value_types.get(node),
                    Some(NodeValueType::Monetary { .. })
                ) {
                    return Err(invalid(format!(
                        "Covenant '{}' cushion binding {role} '{node}' is missing or not monetary",
                        b.covenant_id
                    )));
                }
            }
        }
    }

    let zero_money = |ccy| Money::from((0_i64, ccy));
    let cure_from_cushion = |cushion: Money| -> Result<Money> {
        if cushion.amount_decimal() < Decimal::ZERO {
            zero_money(cushion.currency()).checked_sub(cushion)
        } else {
            Ok(zero_money(cushion.currency()))
        }
    };

    let mut rows = Vec::new();
    for period_row in &assessment.periods {
        for cov in &period_row.assessments {
            let report = cov.report.as_ref();
            let passed = report.and_then(CovenantReport::passed);
            let actual = report
                .and_then(|r| r.actual_value.as_ref())
                .map(CovenantValue::to_f64_checked)
                .transpose()?
                .filter(|v| v.is_finite());
            let is_assessed = matches!(
                cov.outcome,
                CovenantOutcome::Passed | CovenantOutcome::Breached
            );
            let threshold = is_assessed
                .then(|| {
                    cov.effective_threshold
                        .as_ref()
                        .or_else(|| report.and_then(|r| r.threshold.as_ref()))
                        .map(CovenantValue::to_f64_checked)
                        .transpose()
                })
                .transpose()?
                .flatten()
                .filter(|v| v.is_finite());

            let kind = is_assessed
                .then(|| classify_ratio_covenant(cov.terms.as_ref()))
                .flatten();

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

            let ebitda_cushion_fraction = match (kind, actual, threshold) {
                (Some(RatioCovenantKind::MaxLeverage), Some(act), Some(thr))
                    if act >= 0.0
                        && thr > 0.0
                        && den_money.is_none_or(|e| e.amount_decimal() > Decimal::ZERO)
                        && num_money.is_none_or(|d| d.amount_decimal() >= Decimal::ZERO) =>
                {
                    let c = 1.0 - act / thr;
                    c.is_finite().then_some(c)
                }
                (Some(RatioCovenantKind::MinCoverage), Some(act), Some(thr))
                    if act > 0.0
                        && thr > 0.0
                        && num_money.is_none_or(|e| e.amount_decimal() > Decimal::ZERO)
                        && den_money.is_none_or(|s| s.amount_decimal() > Decimal::ZERO) =>
                {
                    let c = 1.0 - thr / act;
                    c.is_finite().then_some(c)
                }
                _ => None,
            };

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
                            let debt_dec = debt.amount_decimal();
                            let ebitda_dec = ebitda.amount_decimal();
                            if debt_dec >= Decimal::ZERO && ebitda_dec > Decimal::ZERO {
                                let cushion = ebitda.checked_sub(debt.checked_div_f64(thr)?)?;
                                denominator_cushion_amount = Some(cushion);
                                equity_cure_required = Some(if passed == Some(true) {
                                    zero_money(ccy)
                                } else {
                                    cure_from_cushion(cushion)?
                                });
                                let raw_paydown = debt.checked_sub(ebitda.checked_mul_f64(thr)?)?;
                                debt_paydown_required = Some(
                                    if passed == Some(true)
                                        || raw_paydown.amount_decimal() <= Decimal::ZERO
                                    {
                                        zero_money(ccy)
                                    } else {
                                        raw_paydown
                                    },
                                );
                            } else if debt_dec < Decimal::ZERO && ebitda_dec > Decimal::ZERO {
                                equity_cure_required = Some(zero_money(ccy));
                                debt_paydown_required = Some(zero_money(ccy));
                            } else if debt_dec > Decimal::ZERO && ebitda_dec <= Decimal::ZERO {
                                let cushion = ebitda.checked_sub(debt.checked_div_f64(thr)?)?;
                                denominator_cushion_amount = Some(cushion);
                                equity_cure_required = Some(if passed == Some(true) {
                                    zero_money(ccy)
                                } else {
                                    cure_from_cushion(cushion)?
                                });
                            }
                        } else if let (None, Some(ebitda), Some(pct)) =
                            (num_money, den_money, ebitda_cushion_fraction)
                            && ebitda.amount_decimal() > Decimal::ZERO
                        {
                            let cushion = ebitda.checked_mul_f64(pct)?;
                            denominator_cushion_amount = Some(cushion);
                            equity_cure_required = Some(if passed == Some(true) {
                                zero_money(ebitda.currency())
                            } else {
                                cure_from_cushion(cushion)?
                            });
                        }
                    }
                    RatioCovenantKind::MinCoverage => {
                        if let (Some(ebitda), Some(service)) = (num_money, den_money) {
                            if service.amount_decimal() > Decimal::ZERO {
                                let cushion = ebitda.checked_sub(service.checked_mul_f64(thr)?)?;
                                denominator_cushion_amount = Some(cushion);
                                equity_cure_required = Some(if passed == Some(true) {
                                    zero_money(ebitda.currency())
                                } else {
                                    cure_from_cushion(cushion)?
                                });
                            }
                        } else if let (Some(ebitda), None, Some(pct)) =
                            (num_money, den_money, ebitda_cushion_fraction)
                            && ebitda.amount_decimal() > Decimal::ZERO
                        {
                            let cushion = ebitda.checked_mul_f64(pct)?;
                            denominator_cushion_amount = Some(cushion);
                            equity_cure_required = Some(if passed == Some(true) {
                                zero_money(ebitda.currency())
                            } else {
                                cure_from_cushion(cushion)?
                            });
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
                ebitda_cushion_fraction,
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
    use finstack_quant_core::{
        currency::Currency, dates::Tenor, market_data::context::MarketContext,
    };
    use finstack_quant_covenants::{
        Covenant, CovenantSpec, CovenantType, CovenantWaiver, ForecastMode, SpringingCondition,
        ThresholdTest,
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
        b.value_scalar("ebitda", &[(q1, 100.0), (q2, 100.0)]);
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
                label,
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            )
        };
        engine.add_spec(
            CovenantSpec::with_metric(ordinary("leverage"), "leverage")
                .with_denominator_metric("ebitda"),
        );
        let mut inactive = ordinary("inactive");
        inactive.is_active = false;
        engine.add_spec(
            CovenantSpec::with_metric(inactive, "never-used").with_denominator_metric("ebitda"),
        );
        let mut spring = ordinary("spring");
        spring.springing_condition = Some(SpringingCondition {
            metric_id: CovenantMetricId::from("utilization"),
            test: ThresholdTest::Minimum(CovenantValue::Scalar(0.5)),
        });
        engine.add_spec(
            CovenantSpec::with_metric(spring, "never-used").with_denominator_metric("ebitda"),
        );
        engine.add_spec(
            CovenantSpec::with_metric(ordinary("waived"), "never-used")
                .with_denominator_metric("ebitda"),
        );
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
                    "ebitda".into(),
                    CovenantObservationBinding {
                        node: "ebitda".into(),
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
                .map(|row| row.outcome)
                .collect::<Vec<_>>(),
            [
                CovenantOutcome::Breached,
                CovenantOutcome::Inactive,
                CovenantOutcome::Untriggered,
                CovenantOutcome::Waived
            ],
        );
        let measured = first.assessments[0].report.as_ref().unwrap();
        assert_eq!(measured.passed(), Some(false));
        let CovenantValue::Scalar(raw) = measured.headroom_raw.unwrap() else {
            panic!("expected scalar headroom_raw");
        };
        assert!((raw + 0.2).abs() < 1e-12);
        assert_eq!(second.assessments[0].outcome, CovenantOutcome::Incomplete);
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
            CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
        )
        .unwrap();
        assert_eq!(forecast.breaches.len(), 1);
        assert_eq!(
            forecast.assessment.periods[1].assessments[0].outcome,
            CovenantOutcome::Incomplete
        );
        assert!(engine.breach_history.is_empty());
    }

    #[test]
    fn compute_covenant_cushions_sizes_ebitda_cushion_equity_cure_and_debt_paydown() {
        let q1 = PeriodId::quarter(2025, 1).unwrap();
        let q2 = PeriodId::quarter(2025, 2).unwrap();
        let day = date!(2024 - 12 - 31);
        let usd = |v: f64| Money::new(v, Currency::USD).unwrap();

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
        engine.add_spec(
            CovenantSpec::with_metric(
                Covenant::new(
                    CovenantType::MaxTotalLeverage { threshold: 4.0 },
                    "max_lev",
                    CovenantScope::Maintenance,
                    Tenor::quarterly(),
                    true,
                    Some(30),
                ),
                "lev_metric",
            )
            .with_denominator_metric("ebitda"),
        );
        engine.add_spec(
            CovenantSpec::with_metric(
                Covenant::new(
                    CovenantType::MinDscr { threshold: 2.0 },
                    "min_dscr",
                    CovenantScope::Maintenance,
                    Tenor::quarterly(),
                    true,
                    Some(30),
                ),
                "dscr_metric",
            )
            .with_denominator_metric("service"),
        );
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
                    "ebitda".into(),
                    CovenantObservationBinding {
                        node: "ebitda".into(),
                        unit: CovenantStatementUnit::Money {
                            currency: Currency::USD,
                        },
                    },
                ),
                (
                    "dscr_metric".into(),
                    CovenantObservationBinding {
                        node: "dscr".into(),
                        unit: CovenantStatementUnit::Ratio,
                    },
                ),
                (
                    "service".into(),
                    CovenantObservationBinding {
                        node: "service".into(),
                        unit: CovenantStatementUnit::Money {
                            currency: Currency::USD,
                        },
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

        assert!((cushion_rows[0].ebitda_cushion_fraction.unwrap() - 0.25).abs() < 1e-12);
        assert_eq!(cushion_rows[0].denominator_cushion_amount, Some(usd(25.0)));
        assert_eq!(cushion_rows[0].equity_cure_required, Some(usd(0.0)));
        assert_eq!(cushion_rows[0].debt_paydown_required, Some(usd(0.0)));

        assert!((cushion_rows[1].ebitda_cushion_fraction.unwrap() - 0.50).abs() < 1e-12);
        assert_eq!(cushion_rows[1].denominator_cushion_amount, Some(usd(50.0)));
        assert_eq!(cushion_rows[1].equity_cure_required, Some(usd(0.0)));
        assert_eq!(cushion_rows[1].debt_paydown_required, None);

        assert!((cushion_rows[2].ebitda_cushion_fraction.unwrap() + 0.25).abs() < 1e-12);
        assert_eq!(cushion_rows[2].denominator_cushion_amount, Some(usd(-25.0)));
        assert_eq!(cushion_rows[2].equity_cure_required, Some(usd(25.0)));
        assert_eq!(cushion_rows[2].debt_paydown_required, Some(usd(100.0)));

        assert!((cushion_rows[3].ebitda_cushion_fraction.unwrap() + 0.20).abs() < 1e-12);
        assert_eq!(cushion_rows[3].denominator_cushion_amount, Some(usd(-20.0)));
        assert_eq!(cushion_rows[3].equity_cure_required, Some(usd(20.0)));
        assert_eq!(cushion_rows[3].debt_paydown_required, None);

        let table = CovenantCushionRow::to_table(&cushion_rows).unwrap();
        assert_eq!(table.row_count, 4);
        assert_eq!(table.columns.len(), 11);
    }

    #[test]
    fn compute_covenant_cushions_omits_non_ebitda_covenants() {
        let q1 = PeriodId::quarter(2025, 1).unwrap();
        let day = date!(2024 - 12 - 31);
        let usd = |v: f64| Money::new(v, Currency::USD).unwrap();

        let mut b = ModelBuilder::new("non-ebitda-cushions");
        b.periods("2025Q1..Q1", None).unwrap();
        b.source_snapshot("approved-forecast");
        b.value_money("num", &[(q1, usd(60.0))]);
        b.value_money("den", &[(q1, usd(100.0))]);
        b.compute("r", "ratio(num, den)").unwrap();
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
        let specs = [
            (
                "custom_max",
                CovenantType::Custom {
                    metric: "m".into(),
                    test: ThresholdTest::Maximum(CovenantValue::Scalar(0.8)),
                },
                false,
            ),
            (
                "custom_min",
                CovenantType::Custom {
                    metric: "m".into(),
                    test: ThresholdTest::Minimum(CovenantValue::Scalar(0.5)),
                },
                false,
            ),
            (
                "asset_cov",
                CovenantType::MinAssetCoverage { threshold: 0.5 },
                true,
            ),
            ("max_ltv", CovenantType::MaxLtv { threshold: 0.8 }, true),
            (
                "debt_yield",
                CovenantType::MinDebtYield { threshold: 0.5 },
                true,
            ),
        ];
        let mut cov_ids = Vec::with_capacity(specs.len());
        for (id, ty, needs_denom) in specs {
            cov_ids.push(id.to_string());
            let mut spec = CovenantSpec::with_metric(
                Covenant::new(
                    ty,
                    id,
                    CovenantScope::Maintenance,
                    Tenor::quarterly(),
                    true,
                    Some(30),
                ),
                "r_metric",
            );
            if needs_denom {
                spec = spec.with_denominator_metric("den");
            }
            engine.add_spec(spec);
        }
        let assessed = assess_statement_covenants(
            &engine,
            &model,
            &results,
            &StatementCovenantSpec {
                scope: CovenantScope::Maintenance,
                covenant_ids: cov_ids.clone(),
                periods: vec![q1],
                observed_through: day,
                bindings: BTreeMap::from([
                    (
                        "r_metric".into(),
                        CovenantObservationBinding {
                            node: "r".into(),
                            unit: CovenantStatementUnit::Ratio,
                        },
                    ),
                    (
                        "den".into(),
                        CovenantObservationBinding {
                            node: "den".into(),
                            unit: CovenantStatementUnit::Money {
                                currency: Currency::USD,
                            },
                        },
                    ),
                ]),
            },
        )
        .unwrap();
        let bindings: Vec<_> = cov_ids
            .iter()
            .map(|id| CovenantCushionBinding {
                covenant_id: id.clone(),
                numerator_node: Some("num".into()),
                denominator_node: Some("den".into()),
            })
            .collect();
        let rows = compute_covenant_cushions(&assessed, &results, &bindings).unwrap();
        assert_eq!(rows.len(), 5);
        for row in rows {
            assert_eq!(row.ebitda_cushion_fraction, None, "{}", row.covenant_id);
            assert_eq!(row.denominator_cushion_amount, None, "{}", row.covenant_id);
            assert_eq!(row.equity_cure_required, None, "{}", row.covenant_id);
            assert_eq!(row.debt_paydown_required, None, "{}", row.covenant_id);
        }
    }

    #[test]
    fn compute_covenant_cushions_guards_net_cash_negative_ebitda_and_negative_service() {
        let q1 = PeriodId::quarter(2025, 1).unwrap();
        let q2 = PeriodId::quarter(2025, 2).unwrap();
        let day = date!(2024 - 12 - 31);
        let usd = |v: f64| Money::new(v, Currency::USD).unwrap();

        let mut b = ModelBuilder::new("guarded-cushions");
        b.periods("2025Q1..Q2", None).unwrap();
        b.source_snapshot("approved-forecast");
        b.value_money("net_debt", &[(q1, usd(-200.0)), (q2, usd(100.0))]);
        b.value_money("ebitda", &[(q1, usd(100.0)), (q2, usd(-50.0))]);
        b.value_money("ebitda_pos", &[(q1, usd(100.0)), (q2, usd(100.0))]);
        b.value_money("service_neg", &[(q1, usd(-25.0)), (q2, usd(-25.0))]);
        b.value_money("service_pos", &[(q1, usd(25.0)), (q2, usd(25.0))]);
        b.compute("net_lev", "net_debt / ebitda").unwrap();
        b.compute("cov_neg_svc", "ebitda_pos / service_neg")
            .unwrap();
        b.compute("cov_neg_ebitda", "ebitda / service_pos").unwrap();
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
        engine.add_spec(
            CovenantSpec::with_metric(
                Covenant::new(
                    CovenantType::MaxNetDebtToEbitda { threshold: 4.0 },
                    "net_lev",
                    CovenantScope::Maintenance,
                    Tenor::quarterly(),
                    true,
                    Some(30),
                ),
                "net_lev_m",
            )
            .with_denominator_metric("ebitda"),
        );
        engine.add_spec(
            CovenantSpec::with_metric(
                Covenant::new(
                    CovenantType::MinInterestCoverage { threshold: 2.0 },
                    "cov_neg_svc",
                    CovenantScope::Maintenance,
                    Tenor::quarterly(),
                    true,
                    Some(30),
                ),
                "cov_neg_svc_m",
            )
            .with_denominator_metric("service_neg"),
        );
        engine.add_spec(
            CovenantSpec::with_metric(
                Covenant::new(
                    CovenantType::MinInterestCoverage { threshold: 2.0 },
                    "cov_neg_ebitda",
                    CovenantScope::Maintenance,
                    Tenor::quarterly(),
                    true,
                    Some(30),
                ),
                "cov_neg_ebitda_m",
            )
            .with_denominator_metric("service_pos"),
        );
        let assessed = assess_statement_covenants(
            &engine,
            &model,
            &results,
            &StatementCovenantSpec {
                scope: CovenantScope::Maintenance,
                covenant_ids: vec![
                    "net_lev".into(),
                    "cov_neg_svc".into(),
                    "cov_neg_ebitda".into(),
                ],
                periods: vec![q1, q2],
                observed_through: day,
                bindings: BTreeMap::from([
                    (
                        "net_lev_m".into(),
                        CovenantObservationBinding {
                            node: "net_lev".into(),
                            unit: CovenantStatementUnit::Ratio,
                        },
                    ),
                    (
                        "ebitda".into(),
                        CovenantObservationBinding {
                            node: "ebitda".into(),
                            unit: CovenantStatementUnit::Money {
                                currency: Currency::USD,
                            },
                        },
                    ),
                    (
                        "cov_neg_svc_m".into(),
                        CovenantObservationBinding {
                            node: "cov_neg_svc".into(),
                            unit: CovenantStatementUnit::Ratio,
                        },
                    ),
                    (
                        "service_neg".into(),
                        CovenantObservationBinding {
                            node: "service_neg".into(),
                            unit: CovenantStatementUnit::Money {
                                currency: Currency::USD,
                            },
                        },
                    ),
                    (
                        "cov_neg_ebitda_m".into(),
                        CovenantObservationBinding {
                            node: "cov_neg_ebitda".into(),
                            unit: CovenantStatementUnit::Ratio,
                        },
                    ),
                    (
                        "service_pos".into(),
                        CovenantObservationBinding {
                            node: "service_pos".into(),
                            unit: CovenantStatementUnit::Money {
                                currency: Currency::USD,
                            },
                        },
                    ),
                ]),
            },
        )
        .unwrap();

        let rows = compute_covenant_cushions(
            &assessed,
            &results,
            &[
                CovenantCushionBinding {
                    covenant_id: "net_lev".into(),
                    numerator_node: Some("net_debt".into()),
                    denominator_node: Some("ebitda".into()),
                },
                CovenantCushionBinding {
                    covenant_id: "cov_neg_svc".into(),
                    numerator_node: Some("ebitda_pos".into()),
                    denominator_node: Some("service_neg".into()),
                },
                CovenantCushionBinding {
                    covenant_id: "cov_neg_ebitda".into(),
                    numerator_node: Some("ebitda".into()),
                    denominator_node: Some("service_pos".into()),
                },
            ],
        )
        .unwrap();

        // Q1 net cash (net_debt = -200, ebitda = 100, thr = 4.0)
        assert_eq!(rows[0].ebitda_cushion_fraction, None);
        assert_eq!(rows[0].denominator_cushion_amount, None);
        assert_eq!(rows[0].equity_cure_required, Some(usd(0.0)));
        assert_eq!(rows[0].debt_paydown_required, Some(usd(0.0)));

        // Q1 negative debt service => Indeterminate, all cushions omitted.
        assert_eq!(
            assessed.periods[0].assessments[1].outcome,
            CovenantOutcome::Indeterminate
        );
        assert_eq!(rows[1].ebitda_cushion_fraction, None);
        assert_eq!(rows[1].denominator_cushion_amount, None);
        assert_eq!(rows[1].equity_cure_required, None);

        // Q2 negative EBITDA on net leverage => Indeterminate.
        assert_eq!(
            assessed.periods[1].assessments[0].outcome,
            CovenantOutcome::Indeterminate
        );
        assert_eq!(rows[3].ebitda_cushion_fraction, None);
        assert_eq!(rows[3].denominator_cushion_amount, None);
        assert_eq!(rows[3].equity_cure_required, None);
        assert_eq!(rows[3].debt_paydown_required, None);

        // Q2 negative EBITDA with positive service (ebitda = -50, service = 25, thr = 2.0)
        assert_eq!(rows[5].ebitda_cushion_fraction, None);
        assert_eq!(rows[5].denominator_cushion_amount, Some(usd(-100.0)));
        assert_eq!(rows[5].equity_cure_required, Some(usd(100.0)));

        let unbound_rows = compute_covenant_cushions(&assessed, &results, &[]).unwrap();
        assert_eq!(unbound_rows[0].ebitda_cushion_fraction, None);
        assert_eq!(unbound_rows[0].denominator_cushion_amount, None);
        assert_eq!(unbound_rows[0].equity_cure_required, None);
        assert_eq!(unbound_rows[0].debt_paydown_required, None);
    }

    #[test]
    fn statement_covenants_cover_shared_mc_external_assessment_validation_and_tables() {
        let q1 = PeriodId::quarter(2025, 1).unwrap();
        let q2 = PeriodId::quarter(2025, 2).unwrap();
        let day = date!(2024 - 12 - 31);
        let usd = |v: f64| Money::new(v, Currency::USD).unwrap();

        let mut b = ModelBuilder::new("majors-moderates");
        b.periods("2025Q1..Q2", None).unwrap();
        b.source_snapshot("approved-forecast");
        b.value_scalar("dscr", &[(q1, 1.25), (q2, 1.25)]);
        b.value_money("service", &[(q1, usd(100.0)), (q2, usd(100.0))]);
        b.value_scalar("ratio_scalar", &[(q1, 2.0), (q2, 2.0)]);
        b.value_money("ebitda", &[(q1, usd(100.0)), (q2, usd(100.0))]);
        let model = b.build().unwrap();
        let results = Evaluator::new()
            .evaluate_with_market(
                &model,
                &MarketContext::new(),
                day,
                ObservationCutoff::Through(day),
            )
            .unwrap();

        let dscr_spec = |label: &str, threshold: f64| {
            CovenantSpec::with_metric(
                Covenant::new(
                    CovenantType::MinDscr { threshold },
                    label,
                    CovenantScope::Maintenance,
                    Tenor::quarterly(),
                    true,
                    Some(30),
                ),
                "dscr",
            )
            .with_denominator_metric("service")
        };

        let mut engine = CovenantEngine::new(vec![
            dscr_spec("dscr_default", 1.1),
            dscr_spec("dscr_lockup", 1.3),
            CovenantSpec::qualitative(Covenant::new(
                CovenantType::Negative {
                    restriction: "No liens".into(),
                },
                "neg_liens",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                None,
            )),
            dscr_spec("dscr_waived", 1.2),
        ]);
        engine.add_waiver(CovenantWaiver {
            covenant_id: "dscr_waived".into(),
            effective_date: day,
            expiry_date: None,
            amended_threshold: None,
            description: "waived".into(),
        });

        let spec = StatementCovenantSpec {
            scope: CovenantScope::Maintenance,
            covenant_ids: vec![
                "dscr_default".into(),
                "dscr_lockup".into(),
                "neg_liens".into(),
                "dscr_waived".into(),
            ],
            periods: vec![q1, q2],
            observed_through: day,
            bindings: BTreeMap::from([
                (
                    "dscr".into(),
                    CovenantObservationBinding {
                        node: "dscr".into(),
                        unit: CovenantStatementUnit::Ratio,
                    },
                ),
                (
                    "service".into(),
                    CovenantObservationBinding {
                        node: "service".into(),
                        unit: CovenantStatementUnit::Money {
                            currency: Currency::USD,
                        },
                    },
                ),
            ]),
        };
        let mc_cfg = CovenantForecastConfig::new(
            CovenantScope::Maintenance,
            ForecastMode::MonteCarlo {
                volatility: 0.25,
                reference_date: day,
                num_paths: 200,
                seed: 7,
                antithetic: true,
            },
            Some(0.0),
        )
        .unwrap();
        let forecast =
            forecast_statement_covenants(&engine, &model, &results, &spec, mc_cfg.clone()).unwrap();
        let neg_row = &forecast.assessment.periods[0].assessments[2];
        assert_eq!(neg_row.outcome, CovenantOutcome::RequiresExternalAssessment);
        assert_eq!(neg_row.effective_threshold, None);
        assert!(
            forecast
                .breaches
                .iter()
                .all(|br| br.covenant_id != "neg_liens")
        );
        assert_eq!(
            forecast.assessment.periods[0].assessments[3].effective_threshold,
            None
        );
        let p_def = forecast
            .breaches
            .iter()
            .find(|br| br.covenant_id == "dscr_default" && br.breach_date == date!(2025 - 06 - 30))
            .unwrap()
            .breach_probability
            .unwrap();
        let p_lock = forecast
            .breaches
            .iter()
            .find(|br| br.covenant_id == "dscr_lockup" && br.breach_date == date!(2025 - 06 - 30))
            .unwrap()
            .breach_probability
            .unwrap();
        assert!(p_def <= p_lock);

        let neg_only = StatementCovenantSpec {
            covenant_ids: vec!["neg_liens".into()],
            ..spec
        };
        let neg_fc =
            forecast_statement_covenants(&engine, &model, &results, &neg_only, mc_cfg).unwrap();
        assert!(neg_fc.breaches.is_empty());
        assert!(
            CovenantForecastConfig::new(
                CovenantScope::Maintenance,
                ForecastMode::MonteCarlo {
                    volatility: 0.25,
                    reference_date: day,
                    num_paths: 3,
                    seed: 7,
                    antithetic: true,
                },
                Some(0.05),
            )
            .is_err()
        );

        let table = forecast.assessment.to_table().unwrap();
        assert_eq!(table.columns.len(), 10);
        assert!(matches!(table.columns[0].data, TableColumnData::String(_)));
        assert!(matches!(table.columns[1].data, TableColumnData::String(_)));
        assert!(matches!(table.columns[2].data, TableColumnData::Boolean(_)));
        assert!(matches!(table.columns[3].data, TableColumnData::String(_)));
        assert!(matches!(table.columns[4].data, TableColumnData::String(_)));

        assert!(
            compute_covenant_cushions(
                &forecast.assessment,
                &results,
                &[CovenantCushionBinding {
                    covenant_id: "dscr_default".into(),
                    numerator_node: Some("missing_node".into()),
                    denominator_node: None,
                }],
            )
            .is_err()
        );
        assert!(
            compute_covenant_cushions(
                &forecast.assessment,
                &results,
                &[CovenantCushionBinding {
                    covenant_id: "dscr_default".into(),
                    numerator_node: Some("ratio_scalar".into()),
                    denominator_node: None,
                }],
            )
            .is_err()
        );
        let cushions = compute_covenant_cushions(&forecast.assessment, &results, &[]).unwrap();
        assert_eq!(cushions[2].threshold, None);
        assert_eq!(cushions[3].threshold, None);

        let bad_row = CovenantCushionRow {
            period: q1,
            date: date!(2025 - 03 - 31),
            covenant_id: "bad".into(),
            passed: Some(true),
            actual_value: Some(f64::NAN),
            threshold: Some(f64::INFINITY),
            ebitda_cushion_fraction: Some(f64::NEG_INFINITY),
            denominator_cushion_amount: None,
            equity_cure_required: None,
            debt_paydown_required: None,
        };
        let bad_tbl = CovenantCushionRow::to_table(&[bad_row]).unwrap();
        assert_eq!(
            bad_tbl.columns[4].data,
            TableColumnData::NullableFloat64(vec![None])
        );
        assert_eq!(
            bad_tbl.columns[5].data,
            TableColumnData::NullableFloat64(vec![None])
        );
        assert_eq!(
            bad_tbl.columns[6].data,
            TableColumnData::NullableFloat64(vec![None])
        );
    }
}
