//! Risk budgeting for position-level VaR decomposition.
//!
//! A risk budget assigns a target share of total portfolio VaR to each
//! position (or group of positions). The budgeting engine compares actual
//! component VaR against targets and computes utilization ratios.

use super::kernel::validate_position_ids;
use super::position::engine::PositionRiskDecomposition;
use finstack_quant_core::wire::NonFiniteFields;
use serde::{Deserialize, Serialize};

/// Result of comparing actual risk decomposition against a risk budget.
///
/// Utilization is measured on the *consuming* side: a position's component
/// VaR is positive utilization when it carries the same sign as the portfolio
/// VaR (it consumes risk) and negative utilization when it offsets portfolio
/// risk (a diversifier / hedge). Diversifiers can never breach the budget and
/// never contribute to [`Self::total_overbudget`].
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiskBudgetResult {
    /// Per-position budget comparison in source order, with unique nonblank IDs.
    #[serde(
        serialize_with = "serialize_positions",
        deserialize_with = "deserialize_positions"
    )]
    pub positions: Vec<PositionBudgetEntry>,

    /// Total over-budget amount: sum of positive consuming-side exceedances.
    pub total_overbudget: f64,

    /// Whether any position exceeds its utilization threshold.
    pub has_breach: bool,

    /// Utilization ratio above which a position breaches, as supplied to the
    /// evaluation (`1.10` flags component VaR more than 10% above target).
    pub utilization_threshold: f64,
}

fn serialize_positions<S: serde::Serializer>(
    positions: &[PositionBudgetEntry],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    validate_position_ids(positions.iter().map(|row| &row.position_id))
        .map_err(serde::ser::Error::custom)?;
    positions.serialize(serializer)
}

fn deserialize_positions<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<PositionBudgetEntry>, D::Error> {
    let positions = Vec::<PositionBudgetEntry>::deserialize(deserializer)?;
    validate_position_ids(positions.iter().map(|row| &row.position_id))
        .map_err(serde::de::Error::custom)?;
    Ok(positions)
}

/// Budget comparison for a single position.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionBudgetEntry {
    /// Position identifier.
    pub position_id: String,

    /// Actual component VaR from the decomposition, signed as reported by
    /// the engine (loss convention: negative for risk consumers when the
    /// portfolio VaR is negative).
    pub actual_component_var: f64,

    /// Target component VaR level: target fraction times |portfolio VaR|.
    pub target_component_var: f64,

    /// Utilization ratio: consuming-side component VaR over the target level.
    ///
    /// The component is measured on the consuming side (positive when it has
    /// the same sign as portfolio VaR). Values > 1.0 indicate the position
    /// uses more risk than budgeted; values in (0, 1) indicate unused
    /// budget; **negative values indicate a diversifier** whose component
    /// VaR offsets portfolio risk — a diversifier can never breach.
    /// `±inf` marks a non-zero component against a zero target.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub utilization: f64,

    /// Over/under-budget amount on the consuming side: consuming component
    /// VaR minus the target level. Negative when under budget, and always
    /// negative for diversifiers.
    pub excess: f64,

    /// Whether utilization strictly exceeds the threshold used to evaluate
    /// this budget. A position can be over target without breaching.
    pub breach: bool,
}

impl NonFiniteFields for PositionBudgetEntry {
    const NON_FINITE_FIELDS: &'static [&'static str] = &["utilization"];
}

/// Evaluate a per-position risk budget from parallel binding-style arrays.
///
/// Owns numeric-domain, array-length and duplicate-position validation so
/// the Python `evaluate_risk_budget` function and the
/// WASM `evaluateRiskBudget` export share one behavior and one set of
/// diagnostics.
///
/// # Arguments
///
/// * `position_ids` - Position identifiers, one per entry of `actual_var` and
///   `target_var_share`. Blank identifiers and duplicates are rejected.
/// * `actual_var` - Finite actual component VaR per position (loss convention;
///   signs are kept — a component whose sign opposes `portfolio_var` is a
///   diversifier and reports negative utilization).
/// * `target_var_share` - Finite target fraction in `[0, 1]` per position; a
///   non-empty budget must sum to ~1.0 (within 0.05).
/// * `portfolio_var` - Finite total portfolio VaR used to convert target fractions
///   into levels.
/// * `utilization_threshold` - Finite, strictly positive utilization ratio above which a breach is
///   flagged.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when the array lengths
/// disagree, a position id is duplicated, the non-empty targets do not sum to
/// ~1.0, numeric inputs are non-finite, a target fraction is outside `[0, 1]`,
/// the threshold is non-positive, or non-zero component VaR is paired with
/// zero portfolio VaR.
pub fn evaluate_risk_budget(
    position_ids: Vec<String>,
    actual_var: &[f64],
    target_var_share: &[f64],
    portfolio_var: f64,
    utilization_threshold: f64,
) -> finstack_quant_core::Result<RiskBudgetResult> {
    let n = position_ids.len();
    if actual_var.len() != n {
        return Err(finstack_quant_core::Error::Validation(format!(
            "actual_var length ({}) must match position_ids length ({n})",
            actual_var.len()
        )));
    }
    if target_var_share.len() != n {
        return Err(finstack_quant_core::Error::Validation(format!(
            "target_var_share length ({}) must match position_ids length ({n})",
            target_var_share.len()
        )));
    }

    validate_position_ids(&position_ids)?;
    if !portfolio_var.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "portfolio_var must be finite".into(),
        ));
    }
    if !utilization_threshold.is_finite() || utilization_threshold <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "utilization_threshold must be finite and strictly positive".into(),
        ));
    }
    for (position_id, target) in position_ids.iter().zip(target_var_share) {
        if !target.is_finite() || !(0.0..=1.0).contains(target) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "risk budget target for '{position_id}' must be finite and in [0, 1]"
            )));
        }
    }
    let target_sum: f64 = target_var_share.iter().sum();
    if n > 0 && (target_sum - 1.0).abs() > 0.05 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "risk budget targets must sum to ~1.0, got {target_sum}"
        )));
    }
    for (position_id, component) in position_ids.iter().zip(actual_var) {
        if !component.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "component VaR for '{position_id}' must be finite"
            )));
        }
    }
    let portfolio_var_magnitude = portfolio_var.abs();
    if portfolio_var_magnitude == 0.0 && actual_var.iter().any(|&c| c != 0.0) {
        return Err(finstack_quant_core::Error::Validation(
            "portfolio VaR must be non-zero when component VaR is non-zero".to_string(),
        ));
    }

    // Consuming-side orientation: a component VaR with the same sign as
    // the portfolio VaR consumes risk; the opposite sign diversifies.
    // The magnitude of the portfolio VaR is used only to convert target
    // fractions into levels.
    let portfolio_sign = if portfolio_var < 0.0 { -1.0 } else { 1.0 };

    let mut positions = Vec::with_capacity(n);
    let mut total_overbudget = 0.0;
    let mut has_breach = false;

    for ((position_id, &signed_actual), &target_frac) in position_ids
        .into_iter()
        .zip(actual_var)
        .zip(target_var_share)
    {
        // Positive when the position consumes portfolio risk, negative
        // for diversifiers.
        let consuming_actual = signed_actual * portfolio_sign;

        let target_component = target_frac * portfolio_var_magnitude;

        let utilization = if target_component != 0.0 {
            consuming_actual / target_component
        } else if consuming_actual != 0.0 {
            // Zero target, non-zero component: infinitely over budget on
            // the consuming side, infinitely under on the diversifying
            // side.
            if consuming_actual > 0.0 {
                f64::INFINITY
            } else {
                f64::NEG_INFINITY
            }
        } else {
            // No budget and no use: nothing consumed, so no utilization
            // (and no breach under any threshold).
            0.0
        };

        // Over-budget only on the consuming side: a diversifier's excess
        // is always negative and never breaches.
        let excess = consuming_actual - target_component;
        if excess > 0.0 {
            total_overbudget += excess;
        }

        let breach = utilization > utilization_threshold;
        has_breach |= breach;

        positions.push(PositionBudgetEntry {
            position_id,
            actual_component_var: signed_actual,
            target_component_var: target_component,
            utilization,
            excess,
            breach,
        });
    }

    Ok(RiskBudgetResult {
        positions,
        total_overbudget,
        has_breach,
        utilization_threshold,
    })
}

/// Evaluate a risk budget against a position risk decomposition.
///
/// Reads each position's component VaR and the portfolio VaR from
/// `decomposition`, then applies [`evaluate_risk_budget`], so a host joins
/// nothing itself. Rows keep the decomposition's position order, which is the
/// order the positions were supplied to the decomposition.
///
/// # Arguments
///
/// * `decomposition` - Decomposition supplying the position ids, component VaRs
///   (losses negative) and portfolio VaR.
/// * `target_var_share` - Finite target fraction in `[0, 1]` per position, aligned
///   with `decomposition.var_contributions`; a non-empty budget must sum to ~1.0
///   (within 0.05).
/// * `utilization_threshold` - Finite, strictly positive utilization ratio above
///   which a breach is flagged.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] under the conditions
/// listed on [`evaluate_risk_budget`], including when `target_var_share` does not
/// have one entry per position.
pub fn evaluate_risk_budget_from_decomposition(
    decomposition: &PositionRiskDecomposition,
    target_var_share: &[f64],
    utilization_threshold: f64,
) -> finstack_quant_core::Result<RiskBudgetResult> {
    decomposition.validate_positions()?;
    let (position_ids, actual_var): (Vec<String>, Vec<f64>) = decomposition
        .var_contributions
        .iter()
        .map(|contribution| (contribution.position_id.clone(), contribution.component_var))
        .unzip();
    evaluate_risk_budget(
        position_ids,
        &actual_var,
        target_var_share,
        decomposition.portfolio_var,
        utilization_threshold,
    )
}

#[cfg(test)]
mod tests {
    use super::super::position::engine::{
        DecompositionMethod, PositionRiskDecomposition, PositionVarContribution,
        parametric_var_decomposition,
    };
    use super::*;

    type TestResult = finstack_quant_core::Result<()>;

    #[test]
    fn position_budget_entry_non_finite_fields_match_serde_sentinels() {
        let entry = PositionBudgetEntry {
            position_id: "P".to_string(),
            actual_component_var: f64::NAN,
            target_component_var: f64::NAN,
            utilization: f64::NAN,
            excess: f64::NAN,
            breach: false,
        };
        let json = serde_json::to_value(&entry).expect("serialize");
        let mut sentinels: Vec<&str> = json
            .as_object()
            .expect("object")
            .iter()
            .filter(|(key, value)| value.is_string() && key.as_str() != "position_id")
            .map(|(key, _)| key.as_str())
            .collect();
        sentinels.sort_unstable();
        assert_eq!(sentinels, PositionBudgetEntry::NON_FINITE_FIELDS);
    }

    #[test]
    fn risk_budget_rejects_invalid_numeric_inputs_instead_of_reporting_no_breach() {
        let ids = vec!["P".to_string()];
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(evaluate_risk_budget(ids.clone(), &[value], &[1.0], -100.0, 1.2).is_err());
            assert!(evaluate_risk_budget(ids.clone(), &[-100.0], &[1.0], value, 1.2).is_err());
            assert!(evaluate_risk_budget(ids.clone(), &[-100.0], &[value], -100.0, 1.2).is_err());
            assert!(evaluate_risk_budget(ids.clone(), &[-100.0], &[1.0], -100.0, value).is_err());
        }
        for threshold in [0.0, -1.0] {
            assert!(
                evaluate_risk_budget(ids.clone(), &[-100.0], &[1.0], -100.0, threshold).is_err()
            );
        }
        assert!(
            evaluate_risk_budget(
                vec!["A".into(), "B".into()],
                &[-120.0, 20.0],
                &[-0.1, 1.1],
                -100.0,
                1.2,
            )
            .is_err()
        );
    }

    /// Evaluate `(position_id, target fraction)` pairs against a decomposition
    /// whose contributions are listed in the same position order.
    fn evaluate(
        targets: &[(&str, f64)],
        utilization_threshold: f64,
        decomposition: &PositionRiskDecomposition,
    ) -> finstack_quant_core::Result<RiskBudgetResult> {
        assert!(
            decomposition
                .var_contributions
                .iter()
                .map(|c| c.position_id.as_str())
                .eq(targets.iter().map(|(id, _)| *id))
        );
        let target_share: Vec<f64> = targets.iter().map(|(_, pct)| *pct).collect();
        evaluate_risk_budget_from_decomposition(decomposition, &target_share, utilization_threshold)
    }

    /// S18 (F4-9). A position with no budget (target 0) that uses none
    /// (component 0) has utilization 0 and does not breach. Portfolio VaR −10:
    /// A uses −9 of a 100% target (utilization 0.9, not above 0.9).
    ///
    /// (Before: 0/0 reported utilization 1.0, a breach under threshold 0.9.)
    #[test]
    fn zero_target_with_zero_use_is_not_a_breach() {
        let result = evaluate_risk_budget(
            vec!["A".into(), "B".into()],
            &[-9.0, 0.0],
            &[1.0, 0.0],
            -10.0,
            0.9,
        )
        .expect("budget");
        assert_eq!(result.positions[1].utilization, 0.0);
        assert!(!result.positions[1].breach);
        assert!(!result.has_breach);
    }

    fn sample_decomposition() -> PositionRiskDecomposition {
        // Manually construct a decomposition for budget tests.
        PositionRiskDecomposition {
            raw_portfolio_var: 100.0,
            raw_portfolio_es: 120.0,
            portfolio_var: 100.0,
            portfolio_es: 120.0,
            confidence: 0.95,
            tail_mass: None,
            method: DecompositionMethod::Parametric,
            var_contributions: vec![
                PositionVarContribution {
                    position_id: String::from("A"),
                    component_var: 40.0,
                    relative_var: Some(0.40),
                    marginal_var: Some(0.10),
                    incremental_var: None,
                },
                PositionVarContribution {
                    position_id: String::from("B"),
                    component_var: 35.0,
                    relative_var: Some(0.35),
                    marginal_var: Some(0.09),
                    incremental_var: None,
                },
                PositionVarContribution {
                    position_id: String::from("C"),
                    component_var: 25.0,
                    relative_var: Some(0.25),
                    marginal_var: Some(0.08),
                    incremental_var: None,
                },
            ],
            es_contributions: Vec::new(),
            n_positions: 3,
            euler_residual: Some(0.0),
        }
    }

    #[test]
    fn risk_budget_utilization_calculation() -> TestResult {
        let decomp = sample_decomposition();

        let targets = [("A", 0.33), ("B", 0.34), ("C", 0.33)];

        let result = evaluate(&targets, 1.2, &decomp)?;

        // Position A: actual 40/100 = 40%, target 33% => over-budget.
        let a_entry = result
            .positions
            .iter()
            .find(|e| e.position_id == "A")
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("Position A not found".to_string())
            })?;
        assert!(
            (a_entry.actual_component_var - 40.0).abs() < 1e-10,
            "actual_component_var = {}",
            a_entry.actual_component_var
        );
        assert!(
            (a_entry.target_component_var - 33.0).abs() < 1e-10,
            "target_component_var = {}",
            a_entry.target_component_var
        );
        assert!(
            (a_entry.utilization - 1.2121212121212122).abs() < 1e-10,
            "utilization = {}",
            a_entry.utilization
        );
        assert!(a_entry.excess > 0.0);

        // Position C: actual 25/100 = 25%, target 33% => under-budget.
        let c_entry = result
            .positions
            .iter()
            .find(|e| e.position_id == "C")
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("Position C not found".to_string())
            })?;
        assert!(c_entry.excess < 0.0);
        assert!(c_entry.utilization < 1.0);

        Ok(())
    }

    #[test]
    fn risk_budget_breach_detection() -> TestResult {
        let decomp = sample_decomposition();

        let targets = [
            ("A", 0.20), // Actual 40% vs target 20% => 200% utilization.
            ("B", 0.40),
            ("C", 0.40),
        ];

        let result = evaluate(&targets, 1.50, &decomp)?;

        assert!(result.has_breach, "should detect breach for position A");
        assert_eq!(
            result
                .positions
                .iter()
                .map(|row| row.breach)
                .collect::<Vec<_>>(),
            [true, false, false]
        );
        assert!(result.total_overbudget > 0.0);

        Ok(())
    }

    #[test]
    fn risk_budget_handles_negative_loss_convention_components() -> TestResult {
        let result = evaluate_risk_budget(
            vec!["A".to_string(), "B".to_string()],
            &[-40.0, -60.0],
            &[0.20, 0.80],
            -100.0,
            1.50,
        )?;

        let a_entry = result
            .positions
            .iter()
            .find(|entry| entry.position_id == "A")
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("Position A not found".to_string())
            })?;
        assert!(result.has_breach);
        assert!(result.total_overbudget > 0.0);
        assert!((a_entry.utilization - 2.0).abs() < 1e-12);
        assert!(a_entry.excess > 0.0);
        Ok(())
    }

    // Diversifiers (component VaR opposite in sign to portfolio VaR) must
    // report negative utilization and can never breach; taking |component|
    // inverted them into apparent risk consumers.
    #[test]
    fn risk_budget_diversifier_has_negative_utilization_and_cannot_breach() -> TestResult {
        let weights = [1.0, 0.2];
        let covariance = [0.04, -0.03, -0.03, 0.09];
        let ids = [String::from("A"), String::from("B")];
        let decomp = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, false)?;

        // B is a hedge: its component VaR carries the opposite sign of the
        // portfolio VaR.
        assert!(decomp.portfolio_var < 0.);
        let b_component = decomp
            .var_contributions
            .iter()
            .find(|c| c.position_id == "B")
            .map(|c| c.component_var)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("Position B not found".to_string())
            })?;
        assert!(b_component > 0.0, "B must be a diversifier");

        let targets = [("A", 0.9), ("B", 0.1)];
        let result = evaluate(&targets, 1.2, &decomp)?;

        let a_entry = result
            .positions
            .iter()
            .find(|entry| entry.position_id == "A")
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("Position A not found".to_string())
            })?;
        let b_entry = result
            .positions
            .iter()
            .find(|entry| entry.position_id == "B")
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("Position B not found".to_string())
            })?;

        // A consumes cv_A / (0.9 * sigma^2) = 1.1954992967651195 of its
        // budget (the z-score cancels).
        assert!(
            (a_entry.utilization - 1.1954992967651195).abs() < 1e-9,
            "A utilization = {}",
            a_entry.utilization
        );
        assert!(
            b_entry.utilization < 0.0,
            "diversifier utilization must be negative, got {}",
            b_entry.utilization
        );
        assert!(
            b_entry.excess < 0.0,
            "a diversifier can never be over budget, excess = {}",
            b_entry.excess
        );
        assert!(!b_entry.breach);
        assert!(!result.has_breach, "no position consumes above threshold");
        Ok(())
    }

    #[test]
    fn risk_budget_entry_serializes_non_finite_utilization() {
        let entry = PositionBudgetEntry {
            position_id: String::from("A"),
            actual_component_var: 1.0,
            target_component_var: 0.0,
            utilization: f64::INFINITY,
            excess: 1.0,
            breach: true,
        };
        let json = serde_json::to_string(&entry).expect("serialize");
        assert!(
            json.contains("\"utilization\":\"inf\""),
            "infinite utilization must survive the wire, got {json}"
        );
        let restored: PositionBudgetEntry = serde_json::from_str(&json).expect("deserialize");
        assert!(restored.utilization.is_infinite());
        assert!(restored.breach);
    }

    #[test]
    fn risk_budget_rejects_bad_target_sum() {
        let decomp = sample_decomposition();

        let targets = [("A", 0.5), ("B", 0.5), ("C", 0.5)];

        let result = evaluate(&targets, 1.2, &decomp);
        assert!(result.is_err());
    }

    #[test]
    fn from_decomposition_joins_component_var_and_portfolio_var() -> TestResult {
        let decomposition = parametric_var_decomposition(
            &["A".to_string(), "B".to_string()],
            &[0.6, 0.4],
            &[0.04, 0.0, 0.0, 0.01],
            0.95,
            false,
        )?;
        let joined = evaluate_risk_budget(
            vec!["A".to_string(), "B".to_string()],
            &[
                decomposition.component_var("A")?,
                decomposition.component_var("B")?,
            ],
            &[0.5, 0.5],
            decomposition.portfolio_var,
            1.2,
        )?;
        let result = evaluate_risk_budget_from_decomposition(&decomposition, &[0.5, 0.5], 1.2)?;
        assert_eq!(
            serde_json::to_value(&result).expect("serializes"),
            serde_json::to_value(&joined).expect("serializes")
        );
        assert_eq!(result.positions[0].position_id.as_str(), "A");

        let strict = evaluate_risk_budget_from_decomposition(&decomposition, &[0.5, 0.5], 0.01)?;
        assert!(strict.has_breach);

        let err = evaluate_risk_budget_from_decomposition(&decomposition, &[1.0], 1.2)
            .expect_err("one target per position");
        assert!(err.to_string().contains("target_var_share length"));
        Ok(())
    }

    #[test]
    fn evaluate_risk_budget_rejects_duplicate_position_ids() {
        let err = evaluate_risk_budget(
            vec!["A".to_string(), "A".to_string()],
            &[40.0, 60.0],
            &[0.5, 0.5],
            100.0,
            1.2,
        )
        .expect_err("duplicate ids must be rejected");
        assert!(
            err.to_string().contains("duplicate position_id 'A'"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn evaluate_risk_budget_rejects_length_mismatches() {
        let err = evaluate_risk_budget(
            vec!["A".to_string(), "B".to_string()],
            &[40.0],
            &[0.5, 0.5],
            100.0,
            1.2,
        )
        .expect_err("actual_var length mismatch must be rejected");
        assert!(
            err.to_string()
                .contains("actual_var length (1) must match position_ids length (2)"),
            "unexpected error: {err}"
        );

        let err = evaluate_risk_budget(
            vec!["A".to_string(), "B".to_string()],
            &[40.0, 60.0],
            &[1.0],
            100.0,
            1.2,
        )
        .expect_err("target_var_share length mismatch must be rejected");
        assert!(
            err.to_string()
                .contains("target_var_share length (1) must match position_ids length (2)"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn evaluate_risk_budget_flags_breach_over_threshold() -> TestResult {
        let result = evaluate_risk_budget(
            vec!["A".to_string(), "B".to_string()],
            &[40.0, 60.0],
            &[0.2, 0.8],
            100.0,
            1.50,
        )?;
        assert_eq!(result.positions.len(), 2);
        let a_entry = result
            .positions
            .iter()
            .find(|entry| entry.position_id == "A")
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("Position A not found".to_string())
            })?;
        assert!((a_entry.utilization - 2.0).abs() < 1e-12);
        assert!(result.has_breach);
        Ok(())
    }

    #[test]
    fn risk_budget_with_real_decomposition() -> TestResult {
        // Run the full parametric decomposer then evaluate budget.
        let weights = [0.4, 0.35, 0.25];
        let covariance = [0.04, 0.01, 0.005, 0.01, 0.09, 0.02, 0.005, 0.02, 0.0625];
        let ids = [String::from("A"), String::from("B"), String::from("C")];

        let decomp = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, false)?;

        let targets = [("A", 0.33), ("B", 0.34), ("C", 0.33)];

        let result = evaluate(&targets, 1.2, &decomp)?;

        assert_eq!(result.positions.len(), 3);

        // SciPy 95% normal quantile with covariance Euler weights, targets
        // are portfolio loss magnitudes in the requested proportions.
        assert!(result.has_breach);
        for (id, target, actual, util, breach) in [
            (
                "A",
                0.09184623352149801,
                -0.08068358643180287,
                0.8784637468330985,
                false,
            ),
            (
                "B",
                0.09462945271911917,
                -0.13779395634588018,
                1.4561423783658842,
                true,
            ),
            (
                "C",
                0.09184623352149801,
                -0.059844376984432096,
                0.651571378486899,
                false,
            ),
        ] {
            let entry = result
                .positions
                .iter()
                .find(|e| e.position_id == id)
                .expect("position budget");
            assert!((entry.target_component_var - target).abs() < 1e-12);
            assert!((entry.actual_component_var - actual).abs() < 1e-12);
            assert!((entry.utilization - util).abs() < 1e-10);
            assert_eq!(entry.breach, breach);
        }
        Ok(())
    }
}
