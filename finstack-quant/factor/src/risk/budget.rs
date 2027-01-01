//! Risk budgeting for position-level VaR decomposition.
//!
//! A risk budget assigns a target share of total portfolio VaR to each
//! position (or group of positions). The budgeting engine compares actual
//! component VaR against targets and computes utilization ratios.

use super::kernel::{validate_position_ids, verify_net_conservation};
use super::position::engine::PositionRiskDecomposition;
use finstack_quant_core::wire::NonFiniteFields;
use finstack_quant_core::{
    Error,
    decimal::f64_to_decimal,
    math::{stats::exact, summation::scaled_sum},
};
use num_rational::BigRational;
use std::collections::BTreeMap;

finstack_quant_core::wire_fields! {
    /// Comparison of a signed portfolio VaR allocation to an explicit budget.
    ///
    /// Exposure that offsets the portfolio loss earns hedge credit and never
    /// contributes to the sum of positive exceedances.
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct RiskBudgetResult {
        /// Signed portfolio VaR on which the targets are based. Keep this
        /// amount because the individually rounded allocations need not sum
        /// to its exact last bit.
        #[schemars(range(max = 0.0))]
        pub portfolio_var: f64,
        /// Per-position comparison in source order, with unique nonblank IDs.
        pub positions: Vec<PositionBudgetEntry>,
        /// Sum of positive consuming-side excesses, in the portfolio VaR units.
        #[schemars(range(min = 0.0))]
        pub total_overbudget: f64,
        /// Whether any position exceeds its utilization threshold.
        pub has_breach: bool,
        /// Positive utilization ratio above which a position breaches.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        pub utilization_threshold: f64,
    }

    #[serde(remote = "RiskBudgetResult", deny_unknown_fields)]
    struct BudgetResultWire;
}

finstack_quant_core::checked_wire!(
    RiskBudgetResult,
    BudgetResultWire,
    RiskBudgetResult::validate
);

impl RiskBudgetResult {
    // A restored result must be reproducible from its own published inputs.
    // Never replace the supplied result with the replay.
    pub(super) fn validate(&self) -> finstack_quant_core::Result<()> {
        let ids = self
            .positions
            .iter()
            .map(|row| row.position_id.clone())
            .collect();
        let (actual, targets): (Vec<_>, Vec<_>) = self
            .positions
            .iter()
            .map(|row| (row.actual_component_var, row.target_var_share))
            .unzip();
        let checked = evaluate_risk_budget(
            ids,
            &actual,
            &targets,
            self.portfolio_var,
            self.utilization_threshold,
        )?;
        if (checked.has_breach, checked.total_overbudget)
            != (self.has_breach, self.total_overbudget)
            || checked
                .positions
                .iter()
                .map(PositionBudgetEntry::outcome)
                .ne(self.positions.iter().map(PositionBudgetEntry::outcome))
        {
            return Err(Error::Validation(
                "risk budget amounts, utilization and breaches must match the signed VaR allocation".into(),
            ));
        }
        Ok(())
    }

    pub(super) fn check_against(
        &self,
        decomposition: &PositionRiskDecomposition,
    ) -> finstack_quant_core::Result<()> {
        if self.portfolio_var.partial_cmp(&decomposition.portfolio_var)
            != Some(std::cmp::Ordering::Equal)
            || self
                .positions
                .iter()
                .map(|row| (&row.position_id, row.actual_component_var))
                .ne(decomposition
                    .var_contributions
                    .iter()
                    .map(|row| (&row.position_id, row.component_var)))
        {
            return Err(Error::Validation(
                "budget position_ids and signed VaR must match the decomposition in order".into(),
            ));
        }
        Ok(())
    }
}

finstack_quant_core::wire_fields! {
    /// Budget comparison for a single position.
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct PositionBudgetEntry {
        /// Position identifier.
        #[schemars(regex(pattern = r"\S"))]
        pub position_id: String,

        /// Actual component VaR from the decomposition, signed as reported by
        /// the engine (loss convention: negative for risk consumers when the
        /// portfolio VaR is negative).
        pub actual_component_var: f64,

        /// Applied fraction of portfolio VaR for this exact position ID.
        #[schemars(range(min = 0.0, max = 1.0))]
        pub target_var_share: f64,

        /// Target component VaR level: target fraction times |portfolio VaR|.
        pub target_component_var: f64,

        /// Utilization ratio: consuming-side component VaR over the target level.
        ///
        /// The component is measured on the consuming side (positive when it has
        /// the same sign as portfolio VaR). Values > 1.0 indicate the position
        /// uses more risk than budgeted; values in (0, 1) indicate unused
        /// budget; **negative values indicate a diversifier** whose component
        /// VaR offsets portfolio risk — a diversifier can never breach.
        /// At zero target, `inf` indicates consumption, `-inf` a hedge and
        /// `nan` undefined utilization for zero use. Only consumption breaches.
        #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
        #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
        pub utilization: f64,

        /// Over/under-budget amount on the consuming side: consuming component
        /// VaR minus the target level. Negative when under budget, and always
        /// negative for diversifiers.
        pub excess: f64,

        /// Whether utilization strictly exceeds the threshold used to evaluate
        /// this budget. A position can be over target without breaching.
        pub breach: bool,
    }

    #[serde(remote = "PositionBudgetEntry", deny_unknown_fields)]
    struct BudgetEntryWire;
}

finstack_quant_core::checked_wire!(
    PositionBudgetEntry,
    BudgetEntryWire,
    PositionBudgetEntry::validate
);

impl PositionBudgetEntry {
    fn outcome(&self) -> (f64, finstack_quant_core::wire::NonFiniteF64Wire, f64, bool) {
        // Undefined (0/0) utilization compares as the typed wire sentinel.
        (
            self.target_component_var,
            self.utilization.into(),
            self.excess,
            self.breach,
        )
    }

    // A standalone row has no threshold or portfolio total. Its parent checks
    // those inputs, including the precise breach rule for positive consumption.
    pub(super) fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.position_id.trim().is_empty() {
            return Err(Error::Validation("position_id must not be blank".into()));
        }
        if !self.actual_component_var.is_finite()
            || !(0.0..=1.0).contains(&self.target_var_share)
            || !self.target_component_var.is_finite()
            || self.target_component_var < 0.0
            || (self.target_var_share == 0.0 && self.target_component_var != 0.0)
            || (self.target_var_share > 0.0
                && self.target_component_var == 0.0
                && self.actual_component_var != 0.0)
        {
            return Err(Error::Validation(
                "inconsistent risk budget share or signed amount".into(),
            ));
        }
        f64_to_decimal(self.target_var_share)?;
        let (ratio, excess) =
            utilization_and_excess(-self.actual_component_var, self.target_component_var)?;
        if self.outcome() != (self.target_component_var, ratio.into(), excess, self.breach)
            || (self.actual_component_var >= 0.0 && self.breach)
            || (self.target_component_var == 0.0 && self.actual_component_var < 0.0 && !self.breach)
        {
            return Err(Error::Validation(
                "risk budget utilization, excess or breach is inconsistent".into(),
            ));
        }
        Ok(())
    }
}

fn utilization_and_excess(
    consumption: f64,
    target: f64,
) -> finstack_quant_core::Result<(f64, f64)> {
    let ratio = if target == 0.0 {
        if consumption > 0.0 {
            f64::INFINITY
        } else if consumption < 0.0 {
            f64::NEG_INFINITY
        } else {
            f64::NAN
        }
    } else {
        let ratio = consumption / target;
        if !ratio.is_finite() || (ratio == 0.0 && consumption != 0.0) {
            return Err(Error::Internal("unrepresentable budget utilization".into()));
        }
        ratio
    };
    let excess = consumption - target;
    if !excess.is_finite() {
        return Err(Error::Internal("nonfinite budget excess".into()));
    }
    Ok((ratio, excess))
}

impl NonFiniteFields for PositionBudgetEntry {
    const NON_FINITE_FIELDS: &'static [&'static str] = &["utilization"];
}

// Like tail confidence, a share is the shortest round-trip decimal spelling
// of the admitted number. Even 0.29 * 100.0 rounds below 29 if multiplied
// as two binary floats, which can incorrectly trigger a breach at equality.
pub(super) fn checked_targets(
    targets: impl IntoIterator<Item = f64>,
    utilization_threshold: f64,
) -> finstack_quant_core::Result<Vec<BigRational>> {
    if !utilization_threshold.is_finite() || utilization_threshold <= 0.0 {
        return Err(Error::Validation(
            "utilization_threshold must be finite and strictly positive".into(),
        ));
    }
    let mut sum = f64_to_decimal(0.0)?;
    let one = f64_to_decimal(1.0)?;
    let mut shares = Vec::new();
    for target in targets {
        if !(0.0..=1.0).contains(&target) {
            return Err(Error::Validation(
                "risk budget targets must be finite and in [0, 1]".into(),
            ));
        }
        let decimal = f64_to_decimal(target)?;
        // Each addend and the running total lie in [0,1], so adding at
        // Decimal's maximum scale of 28 places fits its 96-bit coefficient.
        sum += decimal;
        if sum > one {
            return Err(Error::Validation(
                "risk budget targets must sum to exactly one".into(),
            ));
        }
        shares.push(BigRational::new(
            decimal.mantissa().into(),
            10_u128.pow(decimal.scale()).into(),
        ));
    }
    if !shares.is_empty() && sum != one {
        return Err(Error::Validation(
            "risk budget targets must sum to exactly one".into(),
        ));
    }
    Ok(shares)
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
///   non-empty budget must sum to one exactly in shortest round-trip decimal notation.
/// * `portfolio_var` - Finite, nonpositive total signed VaR in the same units
///   and horizon as the components, which must reconcile to this value.
/// * `utilization_threshold` - Finite, strictly positive utilization ratio above which a breach is
///   flagged.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when the array lengths
/// disagree, a position id is duplicated, the non-empty targets do not sum to
/// exactly one, numeric inputs are non-finite, a target fraction is outside `[0, 1]`,
/// the threshold is non-positive, or non-zero component VaR is paired with
/// zero portfolio VaR. Also rejects inconsistent signed components or
/// a nonrepresentable level, utilization or excess.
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
    let shares = checked_targets(target_var_share.iter().copied(), utilization_threshold)?;
    for (position_id, component) in position_ids.iter().zip(actual_var) {
        if !component.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "component VaR for '{position_id}' must be finite"
            )));
        }
    }
    if portfolio_var > 0.0 {
        return Err(Error::Validation(
            "portfolio_var must be nonpositive on the signed P&L basis".into(),
        ));
    }
    if portfolio_var == 0.0 && actual_var.iter().any(|&c| c != 0.0) {
        return Err(Error::Validation(
            "portfolio VaR must be non-zero when component VaR is non-zero".to_string(),
        ));
    }
    verify_net_conservation(portfolio_var, actual_var, "component VaR")?;
    let magnitude = exact::rational(-portfolio_var)?;
    let mut positions = Vec::with_capacity(n);
    let mut positive_excess = Vec::new();
    let mut has_breach = false;
    for (index, position_id) in position_ids.into_iter().enumerate() {
        let signed_actual = actual_var[index];
        let consumption = -signed_actual;
        let target_component = exact::rational_to_f64(&(&shares[index] * &magnitude))?;
        let (utilization, excess) = utilization_and_excess(consumption, target_component)?;
        let breach = if target_component == 0.0 {
            consumption > 0.0
        } else {
            utilization > utilization_threshold
        };
        if excess > 0.0 {
            positive_excess.push(excess);
        }
        has_breach |= breach;
        positions.push(PositionBudgetEntry {
            position_id,
            actual_component_var: signed_actual,
            target_var_share: target_var_share[index],
            target_component_var: target_component,
            utilization,
            excess,
            breach,
        });
    }
    let total_overbudget = scaled_sum(&positive_excess)?;

    Ok(RiskBudgetResult {
        portfolio_var,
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
/// * `decomposition` - Complete VaR and ES allocation for every position. ES
///   rows allow the signed component VaRs to be checked against the selected
///   allocation method before applying the budget.
/// * `target_var_share` - Decimal VaR fraction in `[0, 1]` keyed by each exact
///   position ID. For a nonempty book the fractions must sum to exactly one.
/// * `utilization_threshold` - Finite, strictly positive utilization ratio above
///   which a breach is flagged.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] under the conditions
/// listed on [`evaluate_risk_budget`], or if any position lacks an ES allocation
/// or an entry in `target_var_share`.
pub fn evaluate_risk_budget_from_decomposition(
    decomposition: &PositionRiskDecomposition,
    target_var_share: &BTreeMap<String, f64>,
    utilization_threshold: f64,
) -> finstack_quant_core::Result<RiskBudgetResult> {
    decomposition.validate_positions()?;
    // A display projection may omit ES rows. Net VaR closure alone cannot
    // detect allocations moved between the positions missing those rows.
    if decomposition.es_contributions.len() != decomposition.n_positions {
        return Err(Error::Validation(
            "a risk budget requires an ES allocation for every position_id".into(),
        ));
    }
    let (position_ids, actual_var): (Vec<String>, Vec<f64>) = decomposition
        .var_contributions
        .iter()
        .map(|contribution| (contribution.position_id.clone(), contribution.component_var))
        .unzip();
    if target_var_share.len() != position_ids.len() {
        return Err(Error::Validation(format!(
            "target_var_share length ({}) must match position_ids length ({})",
            target_var_share.len(),
            position_ids.len()
        )));
    }
    let shares = position_ids
        .iter()
        .map(|id| {
            target_var_share.get(id).copied().ok_or_else(|| {
                Error::Validation(format!("missing target_var_share for position_id '{id}'"))
            })
        })
        .collect::<finstack_quant_core::Result<Vec<_>>>()?;
    evaluate_risk_budget(
        position_ids,
        &actual_var,
        &shares,
        decomposition.portfolio_var,
        utilization_threshold,
    )
}

#[cfg(test)]
mod tests {
    use super::super::{
        PositionRiskRequest, PositionRiskSource, parametric_var_decomposition, position_risk_report,
    };
    use super::*;

    type TestResult = finstack_quant_core::Result<()>;

    #[test]
    fn position_budget_entry_non_finite_fields_match_serde_sentinels() {
        let result = evaluate_risk_budget(vec!["P".into()], &[0.0], &[1.0], 0.0, 1.2)
            .expect("zero-risk book");
        let json = serde_json::to_value(&result.positions[0]).expect("serialize");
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
    fn signed_budget_matches_factor_010_and_preserves_hedge_credit() -> TestResult {
        // FACTOR-010 §2. Integer targets of 50, 40 and 10 on a loss of 100.
        // The exact rational utilizations round to the literals below.
        let result = evaluate_risk_budget(
            vec!["A".into(), "B".into(), "H".into()],
            &[-80., -40., 20.],
            &[0.5, 0.4, 0.1],
            -100.,
            1.2,
        )?;
        assert_eq!(result.total_overbudget, 30.);
        assert!(result.has_breach);
        for (row, (level, ratio, excess, breach)) in result.positions.iter().zip([
            (50., 1.6, 30., true),
            (40., 1., 0., false),
            (10., -2., -30., false),
        ]) {
            assert_eq!(row.target_component_var, level);
            assert_eq!(row.utilization, ratio);
            assert_eq!(row.excess, excess);
            assert_eq!(row.breach, breach);
        }
        Ok(())
    }

    #[test]
    fn decimal_threshold_equality_and_tiny_target_mismatch() -> TestResult {
        // Decimal 29% of a 100 loss is 29 exactly. Binary multiplication of
        // 0.29 by 100 rounds downward and can produce a spurious breach.
        let ids = vec!["A".into(), "B".into()];
        let result = evaluate_risk_budget(ids.clone(), &[-29., -71.], &[0.29, 0.71], -100., 1.)?;
        assert!(!result.has_breach);
        assert_eq!(result.total_overbudget, 0.);
        assert_eq!(result.positions[0].target_component_var, 29.);
        assert_eq!(result.positions[0].utilization, 1.);
        // Even if binary addition rounds to one the decimal discrepancy persists.
        for targets in [
            [0.5, 0.5000000000000001],
            [0.5, 0.49999999999999994],
            [0.5, 0.49],
        ] {
            assert!(evaluate_risk_budget(ids.clone(), &[-29., -71.], &targets, -100., 1.).is_err());
        }
        Ok(())
    }

    #[test]
    fn zero_target_distinguishes_consumption_hedge_and_undefined() -> TestResult {
        // A carries exactly the threshold amount, B and H offset, C is idle.
        let result = evaluate_risk_budget(
            vec!["A".into(), "B".into(), "H".into(), "C".into()],
            &[-10., -2., 2., 0.],
            &[1., 0., 0., 0.],
            -10.,
            1.,
        )?;
        assert_eq!(result.total_overbudget, 2.);
        assert!(!result.positions[0].breach);
        assert_eq!(result.positions[1].utilization, f64::INFINITY);
        assert!(result.positions[1].breach);
        assert_eq!(result.positions[2].utilization, f64::NEG_INFINITY);
        assert!(!result.positions[2].breach);
        assert!(result.positions[3].utilization.is_nan());
        assert!(!result.positions[3].breach);
        let wire = serde_json::to_value(result).expect("wire");
        assert_eq!(wire["positions"][1]["utilization"], "inf");
        assert_eq!(wire["positions"][2]["utilization"], "-inf");
        assert_eq!(wire["positions"][3]["utilization"], "nan");
        Ok(())
    }

    #[test]
    fn checked_excess_rejects_overflow_after_signed_cancellation() {
        // Two exactly hedged pairs plus a loss of 10 reconcile. Their
        // positive excesses alone total 2e308, outside the binary64 range.
        let err = evaluate_risk_budget(
            vec!["A".into(), "HA".into(), "B".into(), "HB".into(), "C".into()],
            &[-1e308, 1e308, -1e308, 1e308, -10.],
            &[0., 0., 0., 0., 1.],
            -10.,
            1.2,
        )
        .expect_err("aggregate positive excess must be representable");
        assert!(matches!(err, Error::Internal(_)));
    }

    #[test]
    fn cancellation_cannot_erase_or_reverse_the_declared_loss() {
        // The huge legs cancel exactly. The third component discloses
        // either zero net loss or a gain, never the declared loss of one.
        for third in [0., 1.] {
            let err = evaluate_risk_budget(
                vec!["A".into(), "B".into(), "C".into()],
                &[-1e16, 1e16, third],
                &[0.5, 0.5, 0.],
                -1.,
                1.2,
            )
            .expect_err("wrong aggregate sign");
            assert!(err.to_string().contains("component VaR"));
        }
    }

    #[test]
    fn large_offsetting_legs_do_not_hide_a_net_shortfall() -> TestResult {
        // Exact cancellation leaves a loss of 1. A 100 loss would allocate
        // 99 of budget that the supplied components do not explain.
        let ids = vec!["A".into(), "B".into(), "C".into()];
        let amounts = [-1e16, 1e16, -1.];
        let targets = [0., 0., 1.];
        let err = evaluate_risk_budget(ids.clone(), &amounts, &targets, -100., 1.2)
            .expect_err("99 of unexplained loss");
        assert!(err.to_string().contains("component VaR"));
        let budget = evaluate_risk_budget(ids, &amounts, &targets, -1., 1.2)?;
        assert_eq!(budget.portfolio_var, -1.);
        assert_eq!(budget.positions[2].target_component_var, 1.);
        assert_eq!(budget.positions[2].utilization, 1.);
        assert_eq!(budget.total_overbudget, 1e16);
        Ok(())
    }

    #[test]
    fn nonclosing_components_and_unrepresentable_positive_target_are_rejected() {
        let ids = vec!["A".into(), "B".into()];
        let err = evaluate_risk_budget(ids.clone(), &[-30., -69.], &[0.5, 0.5], -100., 1.2)
            .expect_err("components sum to -99");
        assert!(err.to_string().contains("component VaR"));
        // Neither half of the least positive subnormal is representable.
        assert!(evaluate_risk_budget(ids, &[-5e-324, 0.], &[0.5, 0.5], -5e-324, 1.2).is_err());
    }

    #[test]
    fn standalone_budget_rejects_stale_amounts_utilization_and_alerts() -> TestResult {
        // Two signed losses of 8 and 2 on a budget of 5 each give ratios
        // 1.6 and 0.4, one breach, and total positive excess 3.
        let mut result = evaluate_risk_budget(
            vec!["A".into(), "B".into()],
            &[-8., -2.],
            &[0.5, 0.5],
            -10.,
            1.1,
        )?;
        let wire = serde_json::to_value(&result).expect("budget");
        assert_eq!(wire["portfolio_var"], -10.);
        assert_eq!(wire["total_overbudget"], 3.);
        assert_eq!(wire["positions"][0]["utilization"], 1.6);
        assert_eq!(wire["positions"][1]["utilization"], 0.4);
        assert!(serde_json::from_value::<RiskBudgetResult>(wire.clone()).is_ok());
        for (path, value) in [
            ("/positions/0/utilization", "nan".into()),
            ("/positions/0/utilization", "-inf".into()),
            ("/positions/1/breach", true.into()),
            ("/positions/0/breach", false.into()),
            ("/positions/1/target_var_share", 0.49.into()),
            ("/positions/0/target_component_var", 6.0.into()),
            ("/positions/0/actual_component_var", 8.0.into()),
            ("/positions/0/excess", 2.0.into()),
            ("/total_overbudget", 2.0.into()),
            ("/has_breach", false.into()),
            ("/portfolio_var", 10.0.into()),
            ("/utilization_threshold", 1.6.into()),
        ] {
            let mut bad = wire.clone();
            *bad.pointer_mut(path).expect("budget field") = value;
            assert!(
                serde_json::from_value::<RiskBudgetResult>(bad).is_err(),
                "{path}"
            );
        }
        let mut row = wire["positions"][0].clone();
        row["utilization"] = "nan".into();
        assert!(serde_json::from_value::<PositionBudgetEntry>(row).is_err());
        result.positions[0].breach = false;
        assert!(serde_json::to_string(&result).is_err());
        assert!(result.to_table().is_err());
        result.positions[0].breach = true;
        result.total_overbudget = f64::INFINITY;
        assert!(serde_json::to_string(&result).is_err());
        Ok(())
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
        let target_share = targets
            .iter()
            .map(|(id, pct)| ((*id).to_owned(), *pct))
            .collect();
        evaluate_risk_budget_from_decomposition(decomposition, &target_share, utilization_threshold)
    }

    #[test]
    fn zero_target_with_zero_use_is_not_a_breach() -> TestResult {
        // The original -9,0 allocation does not explain the full loss of 10.
        let err = evaluate_risk_budget(
            vec!["A".into(), "B".into()],
            &[-9.0, 0.0],
            &[1.0, 0.0],
            -10.0,
            0.9,
        )
        .expect_err("non-closing signed allocation");
        assert!(err.to_string().contains("component VaR"));
        // The additional -1 position closes the book. A is exactly on the
        // threshold, B has no budget and no use, C alone consumes unbudgeted risk.
        let result = evaluate_risk_budget(
            vec!["A".into(), "B".into(), "C".into()],
            &[-9.0, 0.0, -1.0],
            &[1.0, 0.0, 0.0],
            -10.0,
            0.9,
        )?;
        assert_eq!(result.positions[0].utilization, 0.9);
        assert!(!result.positions[0].breach);
        assert!(result.positions[1].utilization.is_nan());
        assert!(!result.positions[1].breach);
        assert!(result.positions[2].breach);
        assert!(result.has_breach);
        let idle = evaluate_risk_budget(
            vec!["A".into(), "B".into()],
            &[0.0, 0.0],
            &[1.0, 0.0],
            0.0,
            0.9,
        )?;
        assert!(!idle.has_breach);
        assert!(idle.positions.iter().all(|row| row.utilization.is_nan()));
        Ok(())
    }

    #[test]
    fn positive_loss_magnitudes_are_not_signed_var() {
        for (ids, components, targets, threshold) in [
            (
                vec!["A".into(), "B".into(), "C".into()],
                vec![40., 35., 25.],
                vec![0.33, 0.34, 0.33],
                1.2,
            ),
            (
                vec!["A".into(), "B".into(), "C".into()],
                vec![40., 35., 25.],
                vec![0.2, 0.4, 0.4],
                1.5,
            ),
            (
                vec!["A".into(), "B".into()],
                vec![40., 60.],
                vec![0.2, 0.8],
                1.5,
            ),
        ] {
            let err = evaluate_risk_budget(ids, &components, &targets, 100., threshold)
                .expect_err("positive portfolio VaR");
            assert!(err.to_string().contains("nonpositive"));
        }
    }

    fn sample_decomposition() -> PositionRiskDecomposition {
        // Constant losses in all 40 scenarios. The two observation-equivalents
        // in the 95% tail have the same -100 loss and -40/-35/-25 allocation.
        let request = PositionRiskRequest {
            position_ids: vec!["A".into(), "B".into(), "C".into()],
            source: PositionRiskSource::Historical {
                pnls: vec![vec![-40.; 40], vec![-35.; 40], vec![-25.; 40]],
                scenario_ids: None,
            },
            confidence: 0.95,
            units: "USD".into(),
            horizon_years: 1.,
            budget: None,
        };
        position_risk_report(&request)
            .expect("constant losses")
            .decomposition
    }

    #[test]
    fn historical_display_projection_cannot_hide_swapped_var_allocations() -> TestResult {
        // The historical source loses 40, 35 and 25 in every scenario.
        // Relabelling the last two losses would move the breach from B to C
        // while conserving the full loss and all signed shares.
        let full = sample_decomposition();
        let targets = BTreeMap::from([("A".into(), 0.4), ("B".into(), 0.3), ("C".into(), 0.3)]);
        let budget = evaluate_risk_budget_from_decomposition(&full, &targets, 1.0)?;
        assert_eq!(budget.positions[1].actual_component_var, -35.0);
        assert!(budget.positions[1].breach);
        assert_eq!(budget.positions[2].actual_component_var, -25.0);
        assert!(!budget.positions[2].breach);

        for retained in [0, 1] {
            let mut wire = serde_json::to_value(&full).expect("complete historical allocation");
            wire["es_contributions"]
                .as_array_mut()
                .expect("ES rows")
                .truncate(retained);
            let mut display: PositionRiskDecomposition =
                serde_json::from_value(wire).expect("display projection");
            let (left, right) = display.var_contributions.split_at_mut(2);
            std::mem::swap(&mut left[1].component_var, &mut right[0].component_var);
            std::mem::swap(&mut left[1].relative_var, &mut right[0].relative_var);
            let error = evaluate_risk_budget_from_decomposition(&display, &targets, 1.0)
                .expect_err("the missing ES rows prevent position-level verification");
            assert!(error.to_string().contains("ES allocation"));
        }
        Ok(())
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
            (a_entry.actual_component_var - (-40.0)).abs() < 1e-10,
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
        // Litterman Euler shares are 85/79 and -6/79 at variance 0.0316.
        // R qnorm(0.95) gives the loss-signed components below. Allow
        // 2e-15 absolute for the normal quantile and binary64 arithmetic.
        assert!((decomp.portfolio_var - (-0.29239557648742737)).abs() <= 2e-15);
        assert!(
            (decomp.var_contributions[0].component_var - (-0.31460283546115597)).abs() <= 2e-15
        );
        assert!((decomp.var_contributions[1].component_var - 0.022207258973728654).abs() <= 2e-15);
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
        assert!((b_entry.utilization - (-0.7594936708860757)).abs() <= 2e-15);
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
        let result = evaluate_risk_budget(
            vec!["A".into(), "B".into()],
            &[-1., -1.],
            &[0., 1.],
            -2.,
            1.2,
        )
        .expect("zero target");
        let entry = &result.positions[0];
        let json = serde_json::to_string(entry).expect("serialize");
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
        let targets = BTreeMap::from([("A".into(), 0.5), ("B".into(), 0.5)]);
        let result = evaluate_risk_budget_from_decomposition(&decomposition, &targets, 1.2)?;
        assert_eq!(
            serde_json::to_value(&result).expect("serializes"),
            serde_json::to_value(&joined).expect("serializes")
        );
        assert_eq!(result.positions[0].position_id.as_str(), "A");

        // Litterman (1996), reproduced by risk_budget_reference.py. The Gaussian
        // calculation allows 2e-15 absolute quantile and allocation roundoff.
        for budget in [&joined, &result] {
            assert!((budget.total_overbudget - 0.0832237420600892).abs() <= 2e-15);
            assert!((budget.positions[0].utilization - 1.8).abs() <= 2e-15);
            assert!((budget.positions[1].utilization - 0.2).abs() <= 2e-15);
            assert!(
                (budget.positions[0].actual_component_var - (-0.1872534196352007)).abs() <= 2e-15
            );
            assert!(
                (budget.positions[1].actual_component_var - (-0.0208059355150223)).abs() <= 2e-15
            );
        }

        let strict = evaluate_risk_budget_from_decomposition(&decomposition, &targets, 0.01)?;
        assert!(strict.has_breach);

        let err = evaluate_risk_budget_from_decomposition(
            &decomposition,
            &BTreeMap::from([("A".into(), 1.)]),
            1.2,
        )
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
            &[-40.0, -60.0],
            &[0.2, 0.8],
            -100.0,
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
