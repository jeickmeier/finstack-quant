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

use finstack_quant_core::math::linalg::flatten_square_matrix;
use finstack_quant_core::validation::validate_f64_finite;

use super::kernel::validate_position_ids;
use super::position::engine::historical_var_decomposition_prepared;
use super::stress::build_stress_attribution_prepared;
use super::{
    PositionRiskDecomposition, PreparedHistoricalScenarios, RiskBudgetResult, StressAttribution,
    evaluate_risk_budget_from_decomposition, flatten_position_pnls, parametric_var_decomposition,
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
    /// * `scenario_ids` - Optional nonblank label per scenario column (for
    ///   example its date), in the column order of `pnls`; the stress
    ///   attribution carries it onto each tail scenario. `None` leaves the
    ///   tail scenarios identified by index only.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite P&L before the source can be serialized, and labels
    /// that are blank or whose count differs from the scenario count of the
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
        if let Some(row) = pnls.first()
            && row.len() != scenario_ids.len()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "scenario_ids has {} labels but the P&L rows have {} scenarios",
                scenario_ids.len(),
                row.len(),
            )));
        }
        Ok(())
    }
}

/// Target shares of portfolio VaR checked against the decomposition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionRiskBudget {
    /// Target fraction of portfolio VaR per position, in `[0, 1]` and summing
    /// to ~1.0, in position order.
    #[serde(
        serialize_with = "serialize_finite",
        deserialize_with = "deserialize_finite"
    )]
    pub targets: Vec<f64>,
    /// Explicit positive actual-to-target ratio above which a breach is flagged.
    #[serde(
        serialize_with = "serialize_finite",
        deserialize_with = "deserialize_finite"
    )]
    pub utilization_threshold: f64,
}

impl PositionRiskBudget {
    fn check_finite(&self) -> finstack_quant_core::Result<()> {
        self.targets.check_finite("targets")?;
        self.utilization_threshold
            .check_finite("utilization_threshold")
    }

    /// Author a budget with explicit finite inputs.
    ///
    /// # Arguments
    ///
    /// * `targets` - Fractions of portfolio VaR aligned to the requested positions.
    /// * `utilization_threshold` - Positive actual-to-target ratio above which to flag a breach.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite numbers. The report checks target allocation and threshold domain.
    pub fn new(targets: Vec<f64>, utilization_threshold: f64) -> finstack_quant_core::Result<Self> {
        let budget = Self {
            targets,
            utilization_threshold,
        };
        budget.check_finite()?;
        Ok(budget)
    }
}

/// One position risk report request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionRiskRequest {
    /// Unique nonblank position identifiers in the order of the source's rows.
    #[serde(serialize_with = "serialize_ids", deserialize_with = "deserialize_ids")]
    #[schemars(extend("uniqueItems" = true), inner(regex(pattern = r"\S")))]
    pub position_ids: Vec<String>,
    /// Required tail confidence as a decimal strictly inside `(0.5, 1)`.
    #[serde(
        serialize_with = "serialize_finite",
        deserialize_with = "deserialize_finite"
    )]
    pub confidence: f64,
    /// Parametric covariance or historical scenario P&L.
    pub source: PositionRiskSource,
    /// Risk budget to evaluate against the decomposition; omitted skips it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<PositionRiskBudget>,
}

fn serialize_ids<S: serde::Serializer>(ids: &[String], serializer: S) -> Result<S::Ok, S::Error> {
    validate_position_ids(ids).map_err(serde::ser::Error::custom)?;
    ids.serialize(serializer)
}

fn deserialize_ids<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    let ids = Vec::<String>::deserialize(deserializer)?;
    validate_position_ids(&ids).map_err(serde::de::Error::custom)?;
    Ok(ids)
}

impl PositionRiskRequest {
    /// Author a position report with a specified confidence.
    ///
    /// # Arguments
    ///
    /// * `position_ids` - Unique nonblank position identifiers in source row order.
    /// * `source` - Finite parametric or historical inputs in that order.
    /// * `confidence` - Tail confidence as a decimal strictly between 0.5 and 1.
    /// * `budget` - Optional target fractions and their breach threshold.
    ///
    /// # Errors
    ///
    /// Rejects blank or duplicate identifiers and nonfinite confidence, source or budget values.
    /// The report checks confidence range, dimensions and other domain constraints.
    pub fn new(
        position_ids: Vec<String>,
        source: PositionRiskSource,
        confidence: f64,
        budget: Option<PositionRiskBudget>,
    ) -> finstack_quant_core::Result<Self> {
        validate_position_ids(&position_ids)?;
        confidence.check_finite("confidence")?;
        source.check_finite()?;
        if let Some(budget) = &budget {
            budget.check_finite()?;
        }
        Ok(Self {
            position_ids,
            source,
            confidence,
            budget,
        })
    }
}

finstack_quant_core::wire_fields! {
    /// Result of a [`PositionRiskRequest`].
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct PositionRiskReport {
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
    fn validate_order(&self) -> finstack_quant_core::Result<()> {
        let ids = self
            .decomposition
            .var_contributions
            .iter()
            .map(|row| &row.position_id);
        if self.budget.as_ref().is_some_and(|budget| {
            ids.clone()
                .ne(budget.positions.iter().map(|row| &row.position_id))
        }) || self
            .stress
            .as_ref()
            .is_some_and(|stress| ids.ne(&stress.position_ids))
        {
            return Err(finstack_quant_core::Error::Validation(
                "budget and stress position_ids must match the decomposition in order".into(),
            ));
        }
        Ok(())
    }
}

impl Serialize for PositionRiskReport {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate_order().map_err(serde::ser::Error::custom)?;
        ReportWire::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for PositionRiskReport {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = ReportWire::deserialize(deserializer)?;
        value.validate_order().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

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
/// tail, the confidence is outside `(0.5, 1)`, or the budget is malformed.
pub fn position_risk_report(
    request: &PositionRiskRequest,
) -> finstack_quant_core::Result<PositionRiskReport> {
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
            request.source.check_scenario_ids()?;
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
            position_ids: ids(),
            confidence: 0.99,
            source: PositionRiskSource::Parametric {
                weights: vec![0.6, 0.4],
                covariance: vec![vec![0.04, 0.01], vec![0.01, 0.09]],
                compute_incremental: true,
            },
            budget: Some(PositionRiskBudget {
                targets: vec![0.5, 0.5],
                utilization_threshold: 1.2,
            }),
        })?;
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
    fn historical_report_adds_the_stress_attribution() -> finstack_quant_core::Result<()> {
        let pnls = vec![
            vec![-5.0, 1.0, 2.0, -1.0, 0.5, 3.0, -2.0, 1.5, -0.5, 2.5],
            vec![-1.0, 0.5, -3.0, 1.0, 0.2, -0.5, 1.0, -2.0, 0.5, 1.0],
        ];
        let report = position_risk_report(&PositionRiskRequest {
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
        let json = r#"{"position_ids":["A"],"confidence":0.8,"source":{"kind":"historical","pnls":[[-1.0,2.0]]}}"#;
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
                    targets: vec![0.5, 0.5],
                    utilization_threshold: 1.2,
                }),
            ] {
                let error = position_risk_report(&PositionRiskRequest {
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
                PositionRiskRequest::new(positions.clone(), source.clone(), 0.9, None).is_err()
            );
            let request = PositionRiskRequest {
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
            Some(PositionRiskBudget::new(vec![0.5; 2], 1.2)?),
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
            assert!(PositionRiskBudget::new(vec![invalid], 1.2).is_err());
            assert!(PositionRiskBudget::new(vec![1.0], invalid).is_err());
            let source = PositionRiskSource::Historical {
                pnls: vec![vec![0.0; 10]; 2],
                scenario_ids: None,
            };
            assert!(PositionRiskRequest::new(ids(), source.clone(), invalid, None).is_err());
            let mut request = PositionRiskRequest {
                position_ids: ids(),
                source,
                confidence: invalid,
                budget: None,
            };
            assert!(serde_json::to_string(&request).is_err());
            request.confidence = 0.8;
            request.budget = Some(PositionRiskBudget {
                targets: vec![0.5, 0.5],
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
            "position_ids":["A", "B"], "confidence":0.95,
            "source":{"kind":"parametric", "weights":[1.0,2.0], "covariance":[[1.0,0.0],[0.0,1.0]]},
            "budget":{"targets":[0.5,0.5], "utilization_threshold":1.2},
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
            "position_ids":["A"], "source":{"kind":"historical", "pnls":[[-1.0]]}
        });
        assert!(serde_json::from_value::<PositionRiskRequest>(request.clone()).is_err());
        request["confidence"] = serde_json::json!(0.8);
        request["budget"] = serde_json::json!({"targets":[1.0]});
        assert!(serde_json::from_value::<PositionRiskRequest>(request).is_err());
    }

    #[test]
    fn mismatched_dimensions_are_rejected() {
        let result = position_risk_report(&PositionRiskRequest {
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
