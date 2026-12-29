//! Attribution of one covenant ratio's move between two assessments.

use super::verified_covenants::{CovenantCushionBinding, StatementCovenantAssessment};
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use finstack_quant_covenants::{CovenantOutcome, CovenantValue};
use finstack_quant_statements::evaluator::{ObservationCutoff, StatementResult};
use serde::{Deserialize, Serialize};

/// Relative gap allowed between the tested ratio and the ratio of its bound nodes.
const RATIO_TOLERANCE: f64 = 1e-9;

fn invalid(message: impl Into<String>) -> Error {
    Error::Validation(message.into())
}

/// One side of a covenant bridge: an assessed quarter and the statement run behind it.
#[derive(Clone, Copy, Debug)]
pub struct CovenantBridgePoint<'a> {
    /// Covenant tests on this side.
    pub assessment: &'a StatementCovenantAssessment,
    /// Evaluated statement run that produced `assessment`.
    pub results: &'a StatementResult,
    /// Assessed period to read.
    pub period: PeriodId,
}

/// Covenant test and its components on one side of the bridge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantBridgeSide {
    /// Assessed period.
    pub period: PeriodId,
    /// Inclusive period-end observation date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Inclusive publication cutoff of the statement run.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub observed_through: Date,
    /// Test outcome on this side.
    pub outcome: CovenantOutcome,
    /// Bound numerator amount.
    pub numerator: Money,
    /// Bound denominator amount, always positive.
    pub denominator: Money,
    /// Tested ratio, in turns.
    pub ratio: f64,
    /// Effective threshold after schedules and amendments, in turns.
    pub threshold: Option<f64>,
    /// Signed distance to the threshold in turns, positive when the test passes.
    pub headroom: Option<f64>,
    /// Headroom divided by the absolute threshold, as a decimal.
    pub headroom_fraction: Option<f64>,
}

/// Change in one covenant ratio split into its numerator, denominator and interaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantBridge {
    /// Covenant instance identifier.
    pub covenant_id: String,
    /// Earlier quarter or earlier information cutoff.
    pub before: CovenantBridgeSide,
    /// Later quarter or later information cutoff.
    pub after: CovenantBridgeSide,
    /// Ratio after less ratio before, in turns.
    pub change: f64,
    /// Numerator change at the earlier denominator, in turns.
    pub numerator_effect: f64,
    /// Denominator change at the earlier numerator, in turns.
    pub denominator_effect: f64,
    /// Joint effect of both changes, in turns. The three effects sum to `change`.
    pub interaction: f64,
}

fn side(
    point: CovenantBridgePoint<'_>,
    binding: &CovenantCushionBinding,
) -> Result<CovenantBridgeSide> {
    let (id, period) = (&binding.covenant_id, point.period);
    let row = point
        .assessment
        .periods
        .iter()
        .find(|row| row.period == period)
        .ok_or_else(|| invalid(format!("Covenant '{id}' has no assessment in {period}")))?;
    let test = row
        .assessments
        .iter()
        .find(|test| test.covenant_id == *id)
        .ok_or_else(|| invalid(format!("Covenant '{id}' was not assessed in {period}")))?;
    if point.results.provenance.as_ref() != Some(&point.assessment.provenance) {
        return Err(invalid(format!(
            "Covenant '{id}' results in {period} come from a different statement run than its assessment"
        )));
    }
    let ObservationCutoff::Through(observed_through) =
        point.assessment.provenance.observation_cutoff
    else {
        return Err(invalid(format!(
            "Covenant '{id}' assessment in {period} has no publication cutoff"
        )));
    };
    let report = test.report.as_ref();
    let number =
        |value: Option<&CovenantValue>| value.map(CovenantValue::to_f64_checked).transpose();
    let ratio = number(report.and_then(|r| r.actual_value.as_ref()))?
        .ok_or_else(|| invalid(format!("Covenant '{id}' has no numeric test in {period}")))?;
    let read = |role: &str, node: Option<&String>| -> Result<Money> {
        let node =
            node.ok_or_else(|| invalid(format!("Covenant bridge for '{id}' needs a {role}_node")))?;
        point.results.get_money(node, &period).ok_or_else(|| {
            invalid(format!(
                "Covenant '{id}' {role} node '{node}' has no monetary value in {period}"
            ))
        })
    };
    let numerator = read("numerator", binding.numerator_node.as_ref())?;
    let denominator = read("denominator", binding.denominator_node.as_ref())?;
    if numerator.currency() != denominator.currency() {
        return Err(invalid(format!(
            "Covenant '{id}' components have mismatched currencies ({} vs {}) in {period}",
            numerator.currency(),
            denominator.currency()
        )));
    }
    if denominator.amount() <= 0.0 {
        return Err(invalid(format!(
            "Covenant '{id}' has a nonpositive denominator in {period}, so its ratio cannot be split"
        )));
    }
    let bound = numerator.amount() / denominator.amount();
    if (bound - ratio).abs() > RATIO_TOLERANCE * ratio.abs().max(1.0) {
        return Err(invalid(format!(
            "Covenant '{id}' tested {ratio} in {period} but its bound nodes give {bound}"
        )));
    }
    Ok(CovenantBridgeSide {
        period,
        date: row.date,
        observed_through,
        outcome: test.outcome,
        numerator,
        denominator,
        ratio,
        threshold: number(test.effective_threshold.as_ref())?,
        headroom: number(report.and_then(|r| r.headroom_raw.as_ref()))?,
        headroom_fraction: report.and_then(|r| r.headroom),
    })
}

/// Split the change in one covenant ratio between two assessments.
///
/// With numerator `n` and denominator `d`, the numerator effect is
/// `(n1 - n0) / d0`, the denominator effect is `n0 * (1/d1 - 1/d0)` and the
/// interaction is `(n1 - n0) * (1/d1 - 1/d0)`. Compare two quarters of one run,
/// or the same quarter as first filed and as restated by running the statement
/// at two publication cutoffs.
///
/// # Arguments
///
/// * `before` - Earlier quarter, or the assessment at the earlier cutoff.
/// * `after` - Later quarter, or the assessment at the later cutoff.
/// * `binding` - Covenant ID with both `numerator_node` and `denominator_node`,
///   monetary nodes in one currency whose quotient is the tested ratio.
///
/// # Returns
///
/// Both tests with their components, thresholds and headroom, and the three
/// effects in turns of the ratio.
///
/// # Errors
///
/// Returns a validation error when the two sides have different model IDs, the
/// covenant has no numeric test on either side, results and assessment come
/// from different runs, a component is missing, currencies differ, a
/// denominator is not positive, or the bound nodes do not reproduce the tested
/// ratio.
pub fn covenant_bridge(
    before: CovenantBridgePoint<'_>,
    after: CovenantBridgePoint<'_>,
    binding: &CovenantCushionBinding,
) -> Result<CovenantBridge> {
    // A restatement changes the model's content but keeps its ID.
    let first = &before.assessment.provenance.model_id;
    let second = &after.assessment.provenance.model_id;
    if first != second {
        return Err(invalid(format!(
            "Covenant '{}' comes from model '{first}' before and '{second}' after",
            binding.covenant_id
        )));
    }
    let (before, after) = (side(before, binding)?, side(after, binding)?);
    if before.numerator.currency() != after.numerator.currency() {
        return Err(invalid(format!(
            "Covenant '{}' is reported in {} before and {} after",
            binding.covenant_id,
            before.numerator.currency(),
            after.numerator.currency()
        )));
    }
    let (n0, d0) = (before.numerator.amount(), before.denominator.amount());
    let (n1, d1) = (after.numerator.amount(), after.denominator.amount());
    let inverse = 1.0 / d1 - 1.0 / d0;
    Ok(CovenantBridge {
        covenant_id: binding.covenant_id.clone(),
        change: after.ratio - before.ratio,
        numerator_effect: (n1 - n0) / d0,
        denominator_effect: n0 * inverse,
        interaction: (n1 - n0) * inverse,
        before,
        after,
    })
}
