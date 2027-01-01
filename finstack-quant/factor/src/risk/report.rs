//! One position risk report: a VaR/ES decomposition from a parametric or
//! historical source, with an optional risk budget and, for scenario P&L, the
//! tail stress attribution.
//!
//! [`position_risk_report`] runs the existing kernels
//! ([`parametric_var_decomposition`], the historical VaR/ES decomposition,
//! [`evaluate_risk_budget_from_decomposition`], [`build_stress_attribution`](super::build_stress_attribution))
//! from one [`PositionRiskRequest`], so a host does not reshape matrices or
//! decide which analyses apply to which source.
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_factor::risk::{
//!     PositionRiskRequest, PositionRiskSource, position_risk_report,
//! };
//!
//! let report = position_risk_report(&PositionRiskRequest {
//!     position_ids: vec!["A".into(), "B".into()],
//!     confidence: 0.99,
//!     horizon_years: 1.0,
//!     units: "returns".into(),
//!     source: PositionRiskSource::Parametric {
//!         weights: vec![0.6, 0.4],
//!         covariance: vec![vec![0.04, 0.01], vec![0.01, 0.09]],
//!         compute_incremental: false,
//!     },
//!     budget: None,
//! })?;
//! // Signed 99% Gaussian quantile at variance 0.0336, allowing floating-point roundoff.
//! assert!((report.decomposition.portfolio_var - (-0.4264266090236699)).abs() < 1e-12);
//! assert!(report.stress.is_none());
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use finstack_quant_core::math::linalg::flatten_square_matrix;
use finstack_quant_core::validation::validate_f64_finite;
use finstack_quant_core::{Error, currency::Currency};

use super::budget::checked_targets;
use super::kernel::validate_position_ids;
use super::position::engine::historical_var_decomposition_prepared;
use super::stress::build_stress_attribution_prepared;
use super::{
    DecompositionMethod, PositionRiskDecomposition, PreparedHistoricalScenarios, RiskBudgetResult,
    StressAttribution, evaluate_risk_budget_from_decomposition, flatten_position_pnls,
    parametric_var_decomposition,
};

// Risk inputs are public Rust values. Guard both the authoring and wire
// boundaries so a nonfinite number never becomes a JSON null.
trait FiniteInput {
    fn check_finite(&self, field: &str) -> finstack_quant_core::Result<()>;
}

impl FiniteInput for f64 {
    fn check_finite(&self, field: &str) -> finstack_quant_core::Result<()> {
        validate_f64_finite(*self, field)
    }
}

impl<T: FiniteInput> FiniteInput for Vec<T> {
    fn check_finite(&self, field: &str) -> finstack_quant_core::Result<()> {
        self.iter().try_for_each(|value| value.check_finite(field))
    }
}

fn serialize_finite<T: FiniteInput + Serialize, S: serde::Serializer>(
    value: &T,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    value
        .check_finite("position risk input")
        .map_err(serde::ser::Error::custom)?;
    value.serialize(serializer)
}

fn deserialize_finite<'de, T: FiniteInput + Deserialize<'de>, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    let value = T::deserialize(deserializer)?;
    value
        .check_finite("position risk input")
        .map_err(serde::de::Error::custom)?;
    Ok(value)
}

/// Where a position VaR/ES decomposition comes from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PositionRiskSource {
    /// Euler allocation under normal returns.
    Parametric {
        /// Position weights or exposures in portfolio currency, one per
        /// position id.
        #[serde(
            serialize_with = "serialize_finite",
            deserialize_with = "deserialize_finite"
        )]
        weights: Vec<f64>,
        /// Position-return covariance: `n x n` rows in position order,
        /// symmetric positive semidefinite.
        #[serde(
            serialize_with = "serialize_finite",
            deserialize_with = "deserialize_finite"
        )]
        covariance: Vec<Vec<f64>>,
        /// Also compute leave-one-out incremental VaR (one repricing per
        /// position); omitted is `false`.
        #[serde(default)]
        compute_incremental: bool,
    },
    /// Historical simulation over scenario P&L; also yields the tail stress
    /// attribution.
    Historical {
        /// Position-major scenario P&L: one row per position, one column per
        /// scenario, losses negative.
        #[serde(
            serialize_with = "serialize_finite",
            deserialize_with = "deserialize_finite"
        )]
        pnls: Vec<Vec<f64>>,
        /// Optional label for each scenario column, such as its date, in the
        /// column order of `pnls`. Carried onto the tail scenarios of the
        /// stress attribution; omitted leaves them unlabeled.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("uniqueItems" = true, "items" = {"type": "string", "pattern": r"\S"}))]
        scenario_ids: Option<Vec<String>>,
    },
}

impl PositionRiskSource {
    fn check_finite(&self) -> finstack_quant_core::Result<()> {
        match self {
            Self::Parametric {
                weights,
                covariance,
                ..
            } => {
                weights.check_finite("weights")?;
                covariance.check_finite("covariance")
            }
            Self::Historical { pnls, .. } => pnls.check_finite("pnls"),
        }
    }

    /// Author finite exposures and return covariance rows for a normal allocation.
    ///
    /// # Arguments
    ///
    /// * `weights` - One finite signed weight or currency exposure per position.
    /// * `covariance` - Finite square return covariance rows in position order.
    /// * `compute_incremental` - Compute leave-one-out VaR for each position.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite numbers. Dimensions and covariance definiteness are
    /// checked by the report engine.
    pub fn parametric(
        weights: Vec<f64>,
        covariance: Vec<Vec<f64>>,
        compute_incremental: bool,
    ) -> finstack_quant_core::Result<Self> {
        let source = Self::Parametric {
            weights,
            covariance,
            compute_incremental,
        };
        source.check_finite()?;
        Ok(source)
    }

    /// Author a finite historical scenario panel for allocation and stress.
    ///
    /// # Arguments
    ///
    /// * `pnls` - One row of signed reporting-currency P&L per position,
    ///   with a common column order across scenarios.
    /// * `scenario_ids` - Optional unique nonblank label per scenario column (for
    ///   example its date), in the column order of `pnls`; the stress
    ///   attribution carries it onto each tail scenario. `None` leaves the
    ///   tail scenarios identified by index only.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite P&L before the source can be serialized, and labels
    /// that repeat, are blank or whose count differs from the scenario count of the
    /// first P&L row.
    pub fn historical(
        pnls: Vec<Vec<f64>>,
        scenario_ids: Option<Vec<String>>,
    ) -> finstack_quant_core::Result<Self> {
        let source = Self::Historical { pnls, scenario_ids };
        source.check_finite()?;
        source.check_scenario_ids()?;
        Ok(source)
    }

    fn check_scenario_ids(&self) -> finstack_quant_core::Result<()> {
        let Self::Historical {
            pnls,
            scenario_ids: Some(scenario_ids),
        } = self
        else {
            return Ok(());
        };
        if scenario_ids.iter().any(|id| id.trim().is_empty()) {
            return Err(finstack_quant_core::Error::Validation(
                "scenario_ids must not be blank".into(),
            ));
        }
        if scenario_ids.iter().collect::<BTreeSet<_>>().len() != scenario_ids.len() {
            return Err(Error::Validation("scenario_ids must be unique".into()));
        }
        let count = pnls.first().map_or(0, Vec::len);
        if count != scenario_ids.len() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "scenario_ids has {} labels but the P&L rows have {} scenarios",
                scenario_ids.len(),
                count,
            )));
        }
        Ok(())
    }
}

// Reject duplicate keys on the JSON boundary before a map can overwrite them.
fn deserialize_targets<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, f64>, D::Error> {
    struct Targets;
    impl<'de> serde::de::Visitor<'de> for Targets {
        type Value = BTreeMap<String, f64>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a target fraction for each unique position ID")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut targets = BTreeMap::new();
            while let Some((key, value)) = map.next_entry()? {
                if targets.insert(key, value).is_some() {
                    return Err(serde::de::Error::custom("duplicate risk budget target"));
                }
            }
            Ok(targets)
        }
    }
    deserializer.deserialize_map(Targets)
}

finstack_quant_core::wire_fields! {
    /// Target shares of portfolio VaR checked against the decomposition.
    #[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct PositionRiskBudget {
        /// Decimal shares by exact ID. The shares of a nonempty book sum to one.
        #[schemars(extend(
            "propertyNames" = {"pattern": r"\S"},
            "additionalProperties" = {"type": "number", "format": "double", "minimum": 0.0, "maximum": 1.0}
        ))]
        #[serde(deserialize_with = "deserialize_targets")]
        pub targets: BTreeMap<String, f64>,
        /// Explicit positive actual-to-target ratio above which a breach is flagged.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        pub utilization_threshold: f64,
    }

    #[serde(remote = "PositionRiskBudget", deny_unknown_fields)]
    struct BudgetWire;
}

finstack_quant_core::checked_wire!(PositionRiskBudget, BudgetWire, PositionRiskBudget::validate);

impl PositionRiskBudget {
    fn validate(&self) -> finstack_quant_core::Result<()> {
        validate_position_ids(self.targets.keys())?;
        checked_targets(self.targets.values().copied(), self.utilization_threshold)?;
        Ok(())
    }

    /// Author a budget with explicit decimal targets and a breach threshold.
    ///
    /// # Arguments
    ///
    /// * `targets` - Shares in [0, 1] keyed by each exact position identifier.
    /// * `utilization_threshold` - Positive actual-to-target ratio above which to flag a breach.
    ///
    /// # Errors
    ///
    /// Rejects blank IDs, invalid thresholds and shares, or nonempty shares
    /// not summing to exactly one in shortest round-trip decimal notation.
    pub fn new(
        targets: BTreeMap<String, f64>,
        utilization_threshold: f64,
    ) -> finstack_quant_core::Result<Self> {
        let budget = Self {
            targets,
            utilization_threshold,
        };
        budget.validate()?;
        Ok(budget)
    }
}

fn check_basis(
    horizon_years: f64,
    units: &str,
    historical: bool,
) -> finstack_quant_core::Result<()> {
    if !horizon_years.is_finite() || horizon_years < 0.0 {
        return Err(Error::Validation(
            "horizon_years must be finite and nonnegative".into(),
        ));
    }
    if units == "returns" && !historical {
        return Ok(());
    }
    if !units
        .parse::<Currency>()
        .is_ok_and(|currency| currency.code() == units)
    {
        return Err(Error::Validation(
            "units must be an uppercase ISO reporting currency or, for parametric weights only, returns".into(),
        ));
    }
    Ok(())
}

finstack_quant_core::wire_fields! {
    /// One position risk report request.
    #[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct PositionRiskRequest {
        /// Unique nonblank position identifiers in the order of the source's rows.
        #[schemars(extend("uniqueItems" = true), inner(regex(pattern = r"\S")))]
        pub position_ids: Vec<String>,
        /// Required tail confidence as a decimal strictly inside `(0.5, 1)`.
        #[schemars(extend("exclusiveMinimum" = 0.5, "exclusiveMaximum" = 1.0))]
        pub confidence: f64,
        /// Horizon of the supplied covariance or P&L in years. No scaling is applied.
        #[schemars(range(min = 0.0))]
        pub horizon_years: f64,
        /// ISO reporting currency or `returns` for a dimensionless normal allocation.
        pub units: String,
        /// Parametric covariance or historical scenario P&L.
        pub source: PositionRiskSource,
        /// Risk budget to evaluate against the decomposition; omitted skips it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub budget: Option<PositionRiskBudget>,
    }

    #[serde(remote = "PositionRiskRequest", deny_unknown_fields)]
    struct RequestWire;
}

finstack_quant_core::checked_wire!(
    PositionRiskRequest,
    RequestWire,
    PositionRiskRequest::validate_basis
);

impl PositionRiskRequest {
    fn validate_basis(&self) -> finstack_quant_core::Result<()> {
        let ids = validate_position_ids(&self.position_ids)?;
        self.confidence.check_finite("confidence")?;
        check_basis(
            self.horizon_years,
            &self.units,
            matches!(self.source, PositionRiskSource::Historical { .. }),
        )?;
        if self.horizon_years == 0.0
            && let PositionRiskSource::Parametric { covariance, .. } = &self.source
            && covariance.iter().flatten().any(|&value| value != 0.0)
        {
            return Err(Error::Validation(
                "nonzero covariance at zero horizon".into(),
            ));
        }
        self.source.check_scenario_ids()?;
        if let Some(budget) = &self.budget
            && budget.targets.keys().ne(ids)
        {
            return Err(Error::Validation(
                "risk budget targets must cover the exact position_ids".into(),
            ));
        }
        Ok(())
    }

    /// Author a position report with a specified confidence.
    ///
    /// # Arguments
    ///
    /// * `position_ids` - Unique nonblank position identifiers in source row order.
    /// * `source` - Finite parametric or historical inputs in that order.
    /// * `confidence` - Tail confidence as a decimal strictly between 0.5 and 1.
    /// * `horizon_years` - Finite nonnegative observation horizon in years, without rescaling.
    ///   At zero horizon a parametric source must supply a zero covariance matrix.
    /// * `units` - Uppercase ISO currency or `returns` for a normal model with dimensionless weights.
    /// * `budget` - Optional target fractions and their breach threshold.
    ///
    /// # Errors
    ///
    /// Rejects blank or duplicate identifiers, an invalid reporting basis, nonfinite
    /// confidence or source values, or invalid budget shares and thresholds.
    /// The report checks confidence range, dimensions and other domain constraints.
    pub fn new(
        position_ids: Vec<String>,
        source: PositionRiskSource,
        confidence: f64,
        horizon_years: f64,
        units: String,
        budget: Option<PositionRiskBudget>,
    ) -> finstack_quant_core::Result<Self> {
        let request = Self {
            horizon_years,
            units,
            position_ids,
            source,
            confidence,
            budget,
        };
        request.validate_basis()?;
        request.source.check_finite()?;
        if let Some(budget) = &request.budget {
            budget.validate()?;
        }
        Ok(request)
    }
}

finstack_quant_core::wire_fields! {
    /// Result of a [`PositionRiskRequest`].
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct PositionRiskReport {
        /// Declared horizon in years of the covariance or historical P&L.
        #[schemars(range(min = 0.0))]
        pub horizon_years: f64,
        /// ISO reporting currency or `returns` for a dimensionless normal allocation.
        pub units: String,
        /// Portfolio and per-position VaR/ES (losses negative).
        pub decomposition: PositionRiskDecomposition,
        /// Budget evaluation of the decomposition; `None` without a budget.
        pub budget: Option<RiskBudgetResult>,
        /// Tail stress attribution of a historical source's P&L; `None` for a
        /// parametric source.
        pub stress: Option<StressAttribution>,
    }

    #[serde(remote = "PositionRiskReport", deny_unknown_fields)]
    struct ReportWire;
}

impl PositionRiskReport {
    fn validate_sources(&self) -> finstack_quant_core::Result<()> {
        let risk = &self.decomposition;
        let historical = risk.method == DecompositionMethod::Historical;
        check_basis(self.horizon_years, &self.units, historical)?;
        if !historical
            && self.horizon_years == 0.0
            && (risk.portfolio_var != 0.0
                || risk.portfolio_es != 0.0
                || risk
                    .var_contributions
                    .iter()
                    .any(|row| row.incremental_var.is_some_and(|amount| amount != 0.0)))
        {
            return Err(Error::Validation(
                "nonzero parametric risk at zero horizon".into(),
            ));
        }
        if risk.es_contributions.len() != risk.n_positions {
            return Err(Error::Validation(
                "a report requires ES allocations for every position_id".into(),
            ));
        }
        if self.stress.is_some() != historical {
            return Err(Error::Validation(
                "stress is required only on historical reports".into(),
            ));
        }
        if let Some(stress) = &self.stress {
            if risk
                .var_contributions
                .iter()
                .map(|row| &row.position_id)
                .ne(&stress.position_ids)
            {
                return Err(Error::Validation(
                    "stress position_ids must match the decomposition in order".into(),
                ));
            }
            let boundary = stress
                .tail_scenarios
                .last()
                .map_or(0.0, |row| row.portfolio_pnl);
            if (
                stress.confidence,
                Some(stress.tail_mass),
                boundary,
                stress.var_threshold,
                stress.portfolio_tail_mean,
            ) != (
                risk.confidence,
                risk.tail_mass,
                risk.raw_portfolio_var,
                risk.portfolio_var,
                risk.raw_portfolio_es,
            ) {
                return Err(Error::Validation(
                    "stress must describe the same historical tail as the decomposition".into(),
                ));
            }
            // Stress entries are ranked by magnitude. Join by exact ID even
            // when the source and stress rows have different orders.
            let means: BTreeMap<_, _> = stress
                .position_contributions
                .iter()
                .map(|row| {
                    (
                        &row.position_id,
                        if stress.portfolio_tail_mean < 0.0 {
                            row.avg_tail_pnl
                        } else {
                            0.0
                        },
                    )
                })
                .collect();
            if risk
                .es_contributions
                .iter()
                .any(|row| means.get(&row.position_id) != Some(&row.component_es))
            {
                return Err(Error::Validation(
                    "stress position means must reconcile to the ES allocation".into(),
                ));
            }
        }
        if let Some(budget) = &self.budget {
            budget.check_against(&self.decomposition)?;
        }
        Ok(())
    }
}

finstack_quant_core::checked_wire!(
    PositionRiskReport,
    ReportWire,
    PositionRiskReport::validate_sources
);

/// Decompose position VaR/ES from one source, then evaluate the requested
/// budget and, for scenario P&L, the tail stress attribution.
///
/// # Arguments
///
/// * `request` - Position ids, confidence, the parametric or historical
///   source and an optional risk budget.
///
/// # Errors
///
/// Returns a validation error when position IDs are blank or repeat, source dimensions disagree with the
/// position ids, the covariance is invalid, too few scenarios resolve the
/// tail, the confidence is outside `(0.5, 1)`, the reporting basis is invalid,
/// or the budget is malformed.
pub fn position_risk_report(
    request: &PositionRiskRequest,
) -> finstack_quant_core::Result<PositionRiskReport> {
    request.validate_basis()?;
    let ids = &request.position_ids;
    let (decomposition, stress) = match &request.source {
        PositionRiskSource::Parametric {
            weights,
            covariance,
            compute_incremental,
        } => {
            let covariance =
                flatten_square_matrix(covariance.clone(), weights.len(), "covariance")?;
            let decomposition = parametric_var_decomposition(
                ids,
                weights,
                &covariance,
                request.confidence,
                *compute_incremental,
            )?;
            (decomposition, None)
        }
        PositionRiskSource::Historical { pnls, scenario_ids } => {
            let (flat, n_scenarios) = flatten_position_pnls(pnls, ids.len())?;
            let prepared =
                PreparedHistoricalScenarios::prepare(ids, &flat, n_scenarios, request.confidence)?;
            let decomposition = historical_var_decomposition_prepared(&prepared)?;
            let stress = build_stress_attribution_prepared(&prepared, scenario_ids.as_deref());
            (decomposition, Some(stress))
        }
    };
    let budget = request
        .budget
        .as_ref()
        .map(|budget| {
            evaluate_risk_budget_from_decomposition(
                &decomposition,
                &budget.targets,
                budget.utilization_threshold,
            )
        })
        .transpose()?;
    Ok(PositionRiskReport {
        horizon_years: request.horizon_years,
        units: request.units.clone(),
        decomposition,
        budget,
        stress,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> Vec<String> {
        vec!["A".into(), "B".into()]
    }

    #[test]
    fn parametric_report_matches_gaussian_reference_and_has_no_stress()
    -> finstack_quant_core::Result<()> {
        let report = position_risk_report(&PositionRiskRequest {
            horizon_years: 1.0,
            units: "USD".into(),
            position_ids: ids(),
            confidence: 0.99,
            source: PositionRiskSource::Parametric {
                weights: vec![0.6, 0.4],
                covariance: vec![vec![0.04, 0.01], vec![0.01, 0.09]],
                compute_incremental: true,
            },
            budget: Some(PositionRiskBudget {
                targets: BTreeMap::from([("A".into(), 0.5), ("B".into(), 0.5)]),
                utilization_threshold: 1.2,
            }),
        })?;
        let mut wire = serde_json::to_value(&report).expect("report");
        let rows = &mut wire["decomposition"]["var_contributions"];
        assert!(rows[0]["incremental_var"].is_number());
        assert!(rows[1]["incremental_var"].is_number());
        rows[1]["incremental_var"] = serde_json::Value::Null;
        assert!(
            serde_json::from_value::<PositionRiskDecomposition>(wire["decomposition"].clone())
                .is_err()
        );
        assert!(serde_json::from_value::<PositionRiskReport>(wire).is_err());

        // SciPy Gaussian 99% quantile and analytic normal tail integral.
        let risk = report.decomposition;
        assert!((risk.portfolio_var - (-0.4264266090236699)).abs() < 1e-12);
        assert!((risk.portfolio_es - (-0.4885418363202948)).abs() < 1e-12);
        assert!(report.stress.is_none());
        let budget = report.budget.expect("requested budget");
        assert_eq!(budget.positions.len(), 2);
        for row in budget.positions {
            assert!((row.target_component_var - 0.21321330451183496).abs() < 1e-12);
            assert!((row.actual_component_var + 0.21321330451183496).abs() < 1e-12);
            assert!((row.utilization - 1.).abs() < 1e-12);
            assert!(!row.breach);
        }
        Ok(())
    }

    #[test]
    fn zero_horizon_rejects_nonzero_covariance_even_for_a_perfect_hedge()
    -> finstack_quant_core::Result<()> {
        let mut request = PositionRiskRequest::new(
            ids(),
            PositionRiskSource::parametric(
                vec![1.0, -1.0],
                vec![vec![1.0, 1.0], vec![1.0, 1.0]],
                true,
            )?,
            0.95,
            1.0,
            "returns".into(),
            None,
        )?;
        // The hedge removes total risk, but removing either leg leaves unit
        // variance. Neither a nonzero covariance nor that removal exposure
        // can belong to a zero-horizon normal report.
        let mut result = serde_json::to_value(position_risk_report(&request)?).unwrap();
        result["horizon_years"] = 0.0.into();
        assert!(serde_json::from_value::<PositionRiskReport>(result).is_err());
        let mut wire = serde_json::to_value(&request).unwrap();
        wire["horizon_years"] = 0.0.into();
        assert!(serde_json::from_value::<PositionRiskRequest>(wire).is_err());
        request.horizon_years = 0.0;
        assert!(position_risk_report(&request).is_err());

        request.source = PositionRiskSource::parametric(
            vec![1.0, -1.0],
            vec![vec![0.0, 0.0], vec![0.0, 0.0]],
            true,
        )?;
        let report = position_risk_report(&request)?;
        assert_eq!(report.decomposition.portfolio_var, 0.0);
        assert_eq!(report.decomposition.portfolio_es, 0.0);
        for row in report.decomposition.var_contributions {
            assert_eq!(row.incremental_var, Some(0.0));
        }
        Ok(())
    }

    #[test]
    fn restored_directional_risk_requires_positive_horizon() -> finstack_quant_core::Result<()> {
        let request = PositionRiskRequest::new(
            vec!["A".into()],
            PositionRiskSource::parametric(vec![1.0], vec![vec![1.0]], false)?,
            0.95,
            1.0,
            "returns".into(),
            None,
        )?;
        let mut result = serde_json::to_value(position_risk_report(&request)?).unwrap();
        result["horizon_years"] = 0.0.into();
        assert!(serde_json::from_value::<PositionRiskReport>(result).is_err());
        Ok(())
    }

    #[test]
    fn keyed_budget_on_fractional_historical_tail() -> finstack_quant_core::Result<()> {
        // FACTOR-009's -120,-80,-40,-40 tail with weights 1,1,1/4,1/4.
        // Position means are -55 and -33, so their shares 5/8 and 3/8
        // allocate the -40 boundary loss as -25 and -15. B exceeds its
        // target by 5, but the 1.25 ratio is exactly the alert threshold.
        let request = PositionRiskRequest::new(
            vec!["B".into(), "A".into()],
            PositionRiskSource::historical(
                vec![
                    vec![-70., -55., -25., -25., 0., 1., 2., 3.],
                    vec![-50., -25., -15., -15., 0., 1., 2., 3.],
                ],
                None,
            )?,
            0.6875,
            0.25,
            "CAD".into(),
            Some(PositionRiskBudget::new(
                BTreeMap::from([("A".into(), 0.5), ("B".into(), 0.5)]),
                1.25,
            )?),
        )?;
        let report = position_risk_report(&request)?;
        assert_eq!(report.horizon_years, 0.25);
        assert_eq!(report.units, "CAD");
        assert_eq!(report.decomposition.confidence, 0.6875);
        assert_eq!(report.decomposition.portfolio_var, -40.);
        assert_eq!(report.decomposition.portfolio_es, -88.);
        let stress = report.stress.expect("historical");
        assert_eq!(stress.tail_mass, 2.5);
        assert_eq!(stress.portfolio_tail_mean, -88.);
        assert_eq!(stress.n_tail_scenarios, 4);
        let budget = report.budget.expect("requested");
        assert_eq!(budget.positions[0].position_id, "B");
        assert_eq!(budget.positions[0].actual_component_var, -25.);
        assert_eq!(budget.positions[1].actual_component_var, -15.);
        assert_eq!(budget.utilization_threshold, 1.25);
        assert_eq!(budget.positions[0].utilization, 1.25);
        assert_eq!(budget.total_overbudget, 5.);
        assert!(!budget.has_breach);
        Ok(())
    }

    #[test]
    fn report_checks_currency_horizon_target_ids_and_scenario_identity()
    -> finstack_quant_core::Result<()> {
        let mut request = PositionRiskRequest::new(
            vec!["B".into(), "A".into()],
            PositionRiskSource::historical(vec![vec![-2.; 8], vec![-6.; 8]], None)?,
            0.75,
            0.25,
            "CAD".into(),
            Some(PositionRiskBudget::new(
                BTreeMap::from([("A".into(), 0.75), ("B".into(), 0.25)]),
                1.,
            )?),
        )?;
        // Constant losses on every date, so target amounts are exactly 2 and 6.
        let report = position_risk_report(&request)?;
        let budget = report.budget.expect("requested");
        assert_eq!(budget.positions[0].position_id, "B");
        assert_eq!(budget.positions[0].target_var_share, 0.25);
        assert_eq!(budget.positions[0].target_component_var, 2.);
        assert_eq!(budget.positions[1].target_component_var, 6.);
        for bad in ["returns", "US", " ", "ZZZ"] {
            request.units = bad.into();
            assert!(position_risk_report(&request).is_err());
            assert!(serde_json::to_value(&request).is_err());
        }
        request.units = "CAD".into();
        for bad in [-1., f64::NAN, f64::INFINITY] {
            request.horizon_years = bad;
            assert!(position_risk_report(&request).is_err());
        }
        request.horizon_years = 0.25;
        request.budget = Some(PositionRiskBudget::new(
            BTreeMap::from([("a".into(), 0.75), ("B".into(), 0.25)]),
            1.,
        )?);
        assert!(position_risk_report(&request).is_err());
        assert!(
            PositionRiskSource::historical(vec![vec![-2.; 8]], Some(vec!["dup".into(); 8]))
                .is_err()
        );
        let mut wire = serde_json::to_value(historical_report_with_budget()?).expect("report");
        wire["units"] = "returns".into();
        assert!(serde_json::from_value::<PositionRiskReport>(wire).is_err());
        let repeated = r#"{"targets":{"A":0.5,"A":1.0},"utilization_threshold":1}"#;
        assert!(serde_json::from_str::<PositionRiskBudget>(repeated).is_err());
        Ok(())
    }

    #[test]
    fn historical_report_adds_the_stress_attribution() -> finstack_quant_core::Result<()> {
        let pnls = vec![
            vec![-5.0, 1.0, 2.0, -1.0, 0.5, 3.0, -2.0, 1.5, -0.5, 2.5],
            vec![-1.0, 0.5, -3.0, 1.0, 0.2, -0.5, 1.0, -2.0, 0.5, 1.0],
        ];
        let report = position_risk_report(&PositionRiskRequest {
            horizon_years: 1.0,
            units: "USD".into(),
            position_ids: ids(),
            confidence: 0.8,
            source: PositionRiskSource::Historical {
                pnls,
                scenario_ids: None,
            },
            budget: None,
        })?;
        // Worst two rows are -6 and -1, the second tied at the boundary.
        assert_eq!(report.decomposition.portfolio_var, -1.);
        assert_eq!(report.decomposition.portfolio_es, -3.5);
        let stress = report.stress.expect("historical stress");
        assert_eq!(stress.var_threshold, -1.);
        assert_eq!(stress.tail_mass, 2.);
        assert!(report.budget.is_none());
        Ok(())
    }

    #[test]
    fn historical_labels_name_the_tail_scenarios() -> finstack_quant_core::Result<()> {
        let pnls = vec![
            vec![-5.0, 1.0, 2.0, -1.0, 0.5, 3.0, -2.0, 1.5, -0.5, 2.5],
            vec![-1.0, 0.5, -3.0, 1.0, 0.2, -0.5, 1.0, -2.0, 0.5, 1.0],
        ];
        let labels: Vec<String> = (0..10).map(|day| format!("day-{day}")).collect();
        let report = position_risk_report(&PositionRiskRequest {
            horizon_years: 1.0,
            units: "USD".into(),
            position_ids: ids(),
            confidence: 0.8,
            source: PositionRiskSource::historical(pnls, Some(labels))?,
            budget: None,
        })?;
        let stress = report.stress.expect("historical stress");
        // Scenario 0 (-6) is the worst; scenarios 2 and 6 tie at -1 and share the boundary.
        let mut named: Vec<_> = stress
            .tail_scenarios
            .iter()
            .map(|row| (row.scenario_index, row.scenario_id.clone()))
            .collect();
        named.sort();
        assert_eq!(
            named,
            vec![
                (0, Some("day-0".to_string())),
                (2, Some("day-2".to_string())),
                (6, Some("day-6".to_string())),
            ]
        );
        let table = stress.to_scenario_table()?;
        let names: Vec<_> = table
            .get_columns()
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "scenario_index",
                "scenario_id",
                "weight",
                "portfolio_pnl",
                "A",
                "B"
            ]
        );
        let first = table.column("portfolio_pnl").expect("portfolio_pnl");
        assert_eq!(
            first.data,
            finstack_quant_core::table::TableColumnData::Float64(vec![-6.0, -1.0, -1.0])
        );
        Ok(())
    }

    #[test]
    fn historical_labels_must_match_the_scenarios() {
        let pnls = vec![vec![-1.0, 2.0, 0.5]];
        assert!(PositionRiskSource::historical(pnls.clone(), Some(vec!["a".into()])).is_err());
        let blank = vec!["a".into(), " ".into(), "c".into()];
        assert!(PositionRiskSource::historical(pnls, Some(blank)).is_err());
    }

    #[test]
    fn wire_form_is_tagged_and_strict() {
        let json = r#"{"horizon_years":1.0,"units":"USD","position_ids":["A"],"confidence":0.8,"source":{"kind":"historical","pnls":[[-1.0,2.0]]}}"#;
        let request: Result<PositionRiskRequest, _> = serde_json::from_str(json);
        assert!(request.is_ok());
        let unknown = json.replace(r#""pnls""#, r#""weights":[1.0],"pnls""#);
        assert!(serde_json::from_str::<PositionRiskRequest>(&unknown).is_err());
    }

    #[test]
    fn duplicate_ids_are_rejected_with_or_without_a_budget() {
        for source in [
            PositionRiskSource::Parametric {
                weights: vec![1.0, 2.0],
                covariance: vec![vec![1.0, 0.0], vec![0.0, 1.0]],
                compute_incremental: false,
            },
            PositionRiskSource::Historical {
                pnls: vec![vec![-1.0; 10]; 2],
                scenario_ids: None,
            },
        ] {
            for budget in [
                None,
                Some(PositionRiskBudget {
                    targets: BTreeMap::from([("A".into(), 0.5), ("B".into(), 0.5)]),
                    utilization_threshold: 1.2,
                }),
            ] {
                let error = position_risk_report(&PositionRiskRequest {
                    horizon_years: 1.0,
                    units: "USD".into(),
                    position_ids: vec!["A".into(), "A".into()],
                    confidence: 0.8,
                    source: source.clone(),
                    budget,
                })
                .expect_err("each component needs an unambiguous id");
                assert!(error.to_string().contains("duplicate position_id"));
            }
        }
    }

    #[test]
    fn component_lookup_rejects_ambiguous_restored_rows() -> finstack_quant_core::Result<()> {
        let mut restored =
            parametric_var_decomposition(&ids(), &[1.0, 2.0], &[1.0, 0.0, 0.0, 1.0], 0.95, false)?;
        restored.var_contributions[1].position_id = "A".into();
        assert!(restored.component_var("A").is_err());
        assert!(serde_json::to_value(&restored).is_err());
        Ok(())
    }

    #[test]
    fn blank_ids_are_rejected_at_request_and_report_boundaries() {
        let source = PositionRiskSource::historical(vec![vec![0.0; 20]], None).unwrap();
        for id in ["", " \t"] {
            let positions = vec![id.to_string()];
            assert!(
                PositionRiskRequest::new(
                    positions.clone(),
                    source.clone(),
                    0.9,
                    1.0,
                    "USD".into(),
                    None
                )
                .is_err()
            );
            let request = PositionRiskRequest {
                horizon_years: 1.0,
                units: "USD".into(),
                position_ids: positions,
                source: source.clone(),
                confidence: 0.9,
                budget: None,
            };
            assert!(position_risk_report(&request).is_err());
            assert!(serde_json::to_value(&request).is_err());
        }
    }

    fn historical_report_with_budget() -> finstack_quant_core::Result<PositionRiskReport> {
        let request = PositionRiskRequest::new(
            ids(),
            PositionRiskSource::historical(vec![vec![-1.0; 20], vec![-2.0; 20]], None)?,
            0.9,
            1.0,
            "USD".into(),
            Some(PositionRiskBudget::new(
                BTreeMap::from([("A".into(), 0.5), ("B".into(), 0.5)]),
                1.2,
            )?),
        )?;
        position_risk_report(&request)
    }

    #[test]
    fn nested_position_order_must_agree_on_restore() -> finstack_quant_core::Result<()> {
        let report = historical_report_with_budget()?;
        let wire = serde_json::to_value(&report).unwrap();
        assert_eq!(
            wire["stress"]["position_contributions"][0]["position_id"],
            "B"
        );
        assert!(serde_json::from_value::<PositionRiskReport>(wire.clone()).is_ok());
        for path in [
            "/budget/positions/0/position_id",
            "/stress/position_contributions/0/position_id",
            "/stress/position_ids/0",
            "/decomposition/es_contributions/0/position_id",
            "/decomposition/var_contributions/0/position_id",
        ] {
            let mut bad = wire.clone();
            *bad.pointer_mut(path).unwrap() = "unrelated".into();
            assert!(
                serde_json::from_value::<PositionRiskReport>(bad).is_err(),
                "{path}"
            );
        }
        Ok(())
    }

    #[test]
    fn restored_report_cannot_mix_risk_sources() -> finstack_quant_core::Result<()> {
        let wire = serde_json::to_value(historical_report_with_budget()?).expect("report");
        for path in [
            "/budget/positions/0/actual_component_var",
            "/budget/positions/0/target_var_share",
            "/budget/positions/0/target_component_var",
            "/budget/positions/0/utilization",
            "/budget/total_overbudget",
            "/stress/portfolio_tail_mean",
        ] {
            let mut bad = wire.clone();
            *bad.pointer_mut(path).expect("field") = 17.0.into();
            assert!(
                serde_json::from_value::<PositionRiskReport>(bad).is_err(),
                "{path}"
            );
        }
        let mut partial = wire.clone();
        partial["decomposition"]["es_contributions"]
            .as_array_mut()
            .expect("rows")
            .pop();
        assert!(serde_json::from_value::<PositionRiskReport>(partial).is_err());

        // Swapping the stress detail from an equally sized portfolio with
        // reversed P&Ls preserves the portfolio tail but changes both ES rows.
        let other = position_risk_report(&PositionRiskRequest::new(
            ids(),
            PositionRiskSource::historical(vec![vec![-2.0; 20], vec![-1.0; 20]], None)?,
            0.9,
            1.0,
            "USD".into(),
            None,
        )?)?;
        let mut stale = wire;
        stale["stress"] = serde_json::to_value(other.stress).expect("other tail");
        assert!(serde_json::from_value::<PositionRiskReport>(stale).is_err());
        Ok(())
    }

    #[test]
    fn direct_serde_calls_validate_position_results() -> finstack_quant_core::Result<()> {
        use serde_json::value::Serializer;

        let mut report = historical_report_with_budget()?;
        let mut wire = PositionRiskReport::serialize(&report, Serializer).unwrap();
        assert_eq!(wire, serde_json::to_value(&report).unwrap());
        wire["budget"]["positions"][0]["position_id"] = "other".into();
        assert!(PositionRiskReport::deserialize(wire.clone()).is_err());
        report.budget.as_mut().unwrap().positions.reverse();
        assert!(PositionRiskReport::serialize(&report, Serializer).is_err());

        let mut decomposition = report.decomposition;
        wire["decomposition"]["n_positions"] = 0.into();
        assert!(PositionRiskDecomposition::deserialize(wire["decomposition"].clone()).is_err());
        decomposition.n_positions = 0;
        assert!(PositionRiskDecomposition::serialize(&decomposition, Serializer).is_err());

        let mut stress = report.stress.unwrap();
        wire["stress"]["position_ids"][0] = "other".into();
        assert!(StressAttribution::deserialize(wire["stress"].clone()).is_err());
        stress.position_ids[0] = "other".into();
        assert!(StressAttribution::serialize(&stress, Serializer).is_err());
        Ok(())
    }

    #[test]
    fn nonfinite_inputs_cannot_be_authored_or_silently_serialized_as_null() {
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(PositionRiskSource::parametric(vec![invalid], vec![vec![1.0]], false).is_err());
            assert!(PositionRiskSource::parametric(vec![1.0], vec![vec![invalid]], false).is_err());
            assert!(PositionRiskSource::historical(vec![vec![invalid]], None).is_err());
            assert!(PositionRiskBudget::new(BTreeMap::from([("A".into(), invalid)]), 1.2).is_err());
            assert!(PositionRiskBudget::new(BTreeMap::from([("A".into(), 1.0)]), invalid).is_err());
            let source = PositionRiskSource::Historical {
                pnls: vec![vec![0.0; 10]; 2],
                scenario_ids: None,
            };
            assert!(
                PositionRiskRequest::new(ids(), source.clone(), invalid, 1.0, "USD".into(), None)
                    .is_err()
            );
            let mut request = PositionRiskRequest {
                horizon_years: 1.0,
                units: "USD".into(),
                position_ids: ids(),
                source,
                confidence: invalid,
                budget: None,
            };
            assert!(serde_json::to_string(&request).is_err());
            request.confidence = 0.8;
            request.budget = Some(PositionRiskBudget {
                targets: BTreeMap::from([("A".into(), 0.5), ("B".into(), 0.5)]),
                utilization_threshold: invalid,
            });
            assert!(serde_json::to_string(&request).is_err());
            request.budget = None;
            request.source = PositionRiskSource::Historical {
                pnls: vec![vec![invalid]],
                scenario_ids: None,
            };
            assert!(serde_json::to_string(&request).is_err());
        }
    }

    #[test]
    fn request_schema_requires_unique_ids_and_both_applicable_controls() {
        let schema =
            serde_json::to_value(schemars::schema_for!(PositionRiskRequest)).expect("schema");
        let validator = jsonschema::validator_for(&schema).expect("valid request schema");
        let mut request = serde_json::json!({
            "horizon_years":1.0,"units":"USD","position_ids":["A", "B"], "confidence":0.95,
            "source":{"kind":"parametric", "weights":[1.0,2.0], "covariance":[[1.0,0.0],[0.0,1.0]]},
            "budget":{"targets":{"A":0.5,"B":0.5}, "utilization_threshold":1.2},
        });
        assert!(validator.is_valid(&request));
        request["position_ids"][1] = serde_json::json!("A");
        assert!(!validator.is_valid(&request));
        request["position_ids"][1] = serde_json::json!("  ");
        assert!(!validator.is_valid(&request));
        request["position_ids"][1] = serde_json::json!("B");
        request["budget"]
            .as_object_mut()
            .expect("budget")
            .remove("utilization_threshold");
        assert!(!validator.is_valid(&request));
        let object = request.as_object_mut().expect("request");
        object.remove("budget");
        object.remove("confidence");
        assert!(!validator.is_valid(&request));
    }

    #[test]
    fn controls_are_required_on_the_wire() {
        let mut request = serde_json::json!({
            "horizon_years":1.0,"units":"USD","position_ids":["A"], "source":{"kind":"historical", "pnls":[[-1.0]]}
        });
        assert!(serde_json::from_value::<PositionRiskRequest>(request.clone()).is_err());
        request["confidence"] = serde_json::json!(0.8);
        request["budget"] = serde_json::json!({"targets":{"A":1.0}});
        assert!(serde_json::from_value::<PositionRiskRequest>(request).is_err());
    }

    #[test]
    fn mismatched_dimensions_are_rejected() {
        let result = position_risk_report(&PositionRiskRequest {
            horizon_years: 1.0,
            units: "USD".into(),
            position_ids: ids(),
            confidence: 0.95,
            source: PositionRiskSource::Parametric {
                weights: vec![1.0, 0.0],
                covariance: vec![vec![0.04]],
                compute_incremental: false,
            },
            budget: None,
        });
        assert!(result.is_err());
    }
}
