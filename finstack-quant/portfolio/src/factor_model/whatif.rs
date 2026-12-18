//! Portfolio-level factor assignment, decomposition, and what-if analysis.
//!
use super::model::FactorModel;
use crate::Portfolio;
use crate::error::{Error, Result};
use crate::evaluation::{
    PositionExecution, RawEvaluationInput, RawSelectiveSeed, evaluate_raw_portfolio,
};
use crate::types::PositionId;
use finstack_quant_core::FxHashSet;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_factor::FactorId;
use finstack_quant_factor::risk::{FactorContribution, RiskDecomposition};

/// Base/after delta for a single factor contribution.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct FactorContributionDelta {
    /// Factor identifier whose contribution changed.
    pub factor_id: FactorId,
    /// Absolute change in the reported risk contribution.
    pub absolute_change: f64,
    /// Relative change in the reported risk contribution (`None` when either baseline or scenario share is undefined).
    pub relative_change: Option<f64>,
}

/// Result of a position what-if scenario.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct WhatIfResult {
    /// Baseline decomposition used as the comparison point.
    pub before: RiskDecomposition,
    /// Decomposition after applying the requested position changes.
    pub after: RiskDecomposition,
    /// Per-factor changes between `before` and `after`.
    pub delta: Vec<FactorContributionDelta>,
}

/// P&L-only result of a factor-stress scenario.
///
/// This is the stressed-minus-base present-value path without a risk
/// decomposition on the shocked market. Call [`FactorModel::factor_stress`]
/// when the stressed decomposition is required.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct StressPnl {
    /// Total portfolio P&L under the stressed market.
    pub total_pnl: f64,
    /// Per-position P&L contributions.
    pub position_pnl: Vec<(PositionId, f64)>,
}

/// Result of a factor-stress scenario.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct StressResult {
    /// Total and per-position P&L under the stressed market; its fields
    /// (`total_pnl`, `position_pnl`) are flattened into this object on the wire.
    #[serde(flatten)]
    pub pnl: StressPnl,
    /// Risk decomposition recomputed under the stressed market.
    pub stressed_decomposition: RiskDecomposition,
}

/// Position edits supported by `FactorModel::position_what_if`.
///
/// Serialized as an internally tagged object: `{"kind": "remove",
/// "position_id": ...}`, `{"kind": "resize", "position_id": ...,
/// "new_quantity": ...}`.
/// This is the wire shape every host binding accepts for what-if requests.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PositionChange {
    /// Remove an existing position by identifier.
    Remove {
        /// Position identifier to remove from the scenario.
        position_id: PositionId,
    },
    /// Resize an existing position to a new quantity.
    Resize {
        /// Position identifier to resize.
        position_id: PositionId,
        /// Replacement quantity for the position.
        new_quantity: f64,
    },
}

impl FactorModel {
    /// Shock configured factors and reprice the portfolio without decomposing
    /// stressed risk.
    ///
    /// Use this when only shocked-minus-base P&L is required. Call
    /// [`Self::factor_stress`] when the stressed risk decomposition is also
    /// needed; that path reuses this P&L evaluation and then analyzes the
    /// shocked market once.
    ///
    /// # Arguments
    ///
    /// * `portfolio` - Portfolio whose position P&L is evaluated.
    /// * `market` - Baseline market snapshot to shock.
    /// * `as_of` - Valuation date used for both endpoints.
    /// * `stresses` - Factor IDs and finite shock magnitudes in each factor's
    ///   configured market-mapping convention.
    ///
    /// # Returns
    ///
    /// Total and per-position stressed-minus-base P&L in the portfolio base
    /// currency.
    ///
    /// # Errors
    ///
    /// Rejects unknown factors and non-finite shocks. Propagates market-bump,
    /// valuation, and currency-validation failures.
    pub fn factor_stress_pnl(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
        stresses: &[(FactorId, f64)],
    ) -> Result<StressPnl> {
        self.stress_pnl_and_market(portfolio, market, as_of, stresses)
            .map(|(pnl, _)| pnl)
    }

    /// Run a position remove/resize what-if against this model's baseline.
    ///
    /// Decomposes the portfolio's baseline risk with
    /// the same sensitivities [`Self::analyze`] uses, then applies `changes` to that
    /// baseline: a removal zeroes the position's sensitivity row and a resize
    /// scales it in proportion to the original nonzero quantity.
    ///
    /// # Arguments
    ///
    /// * `portfolio` - Portfolio the baseline is computed for and the changes
    ///   are applied to.
    /// * `market` - Market data used to value positions and compute
    ///   sensitivities.
    /// * `as_of` - Valuation date of the analysis.
    /// * `changes` - Position removals and resizes to apply, in order; every
    ///   `position_id` must exist in `portfolio`.
    ///
    /// # Returns
    ///
    /// The baseline and post-change risk decompositions with per-factor deltas.
    ///
    /// # Errors
    ///
    /// Propagates factor assignment, sensitivity, decomposition and
    /// unknown-position failures.
    pub fn position_what_if(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
        changes: &[PositionChange],
    ) -> Result<WhatIfResult> {
        let (before, mut sensitivities) =
            self.analyze_with_sensitivities(portfolio, market, as_of)?;
        let position_ids = sensitivities.position_ids().to_vec();
        let position_index = |position_id: &PositionId| {
            position_ids
                .iter()
                .position(|current| current == position_id.as_str())
        };
        let mut scenario_positions = portfolio.positions().to_vec();

        let mut changed = FxHashSet::default();
        for change in changes {
            match change {
                PositionChange::Remove { position_id } => {
                    if !changed.insert(position_id) {
                        return Err(Error::invalid_input(format!(
                            "Multiple what-if changes for position '{position_id}'; supply one final change per position"
                        )));
                    }
                    let Some(position_idx) = position_index(position_id) else {
                        return Err(Error::invalid_input(format!(
                            "Unknown position '{}'",
                            position_id
                        )));
                    };
                    for factor_idx in 0..sensitivities.n_factors() {
                        sensitivities.set_delta(position_idx, factor_idx, 0.0);
                    }
                    scenario_positions.retain(|position| position.position_id != *position_id);
                }
                PositionChange::Resize {
                    position_id,
                    new_quantity,
                } => {
                    if !changed.insert(position_id) {
                        return Err(Error::invalid_input(format!(
                            "Multiple what-if changes for position '{position_id}'; supply one final change per position"
                        )));
                    }
                    if !new_quantity.is_finite() {
                        return Err(Error::invalid_input(format!(
                            "PositionChange::Resize new_quantity must be finite for position '{}', got {}",
                            position_id, new_quantity
                        )));
                    }
                    let Some(position_idx) = position_index(position_id) else {
                        return Err(Error::invalid_input(format!(
                            "Unknown position '{}'",
                            position_id
                        )));
                    };
                    let Some(position) = portfolio.get_position(position_id.as_str()) else {
                        return Err(Error::invalid_input(format!(
                            "Unknown position '{}'",
                            position_id
                        )));
                    };
                    if position.quantity.abs() < f64::EPSILON {
                        return Err(Error::invalid_input(format!(
                            "Position '{}' has zero quantity and cannot be resized proportionally",
                            position_id
                        )));
                    }
                    let scale = *new_quantity / position.quantity;
                    let row = sensitivities.position_deltas(position_idx)?.to_vec();
                    for (factor_idx, delta) in row.into_iter().enumerate() {
                        sensitivities.set_delta(position_idx, factor_idx, delta * scale);
                    }
                    if let Some(scenario_position) = scenario_positions
                        .iter_mut()
                        .find(|current| current.position_id == *position_id)
                    {
                        scenario_position.quantity = *new_quantity;
                    }
                }
            }
        }

        let mut after = finstack_quant_factor::risk::decompose_factors(
            &sensitivities,
            &self.covariance,
            &self.risk_measure,
        )?;
        let mut scenario_portfolio = portfolio.clone();
        scenario_portfolio.set_positions(scenario_positions)?;
        // Dropped dependencies and factors carry over for the positions that
        // remain; the residual pass re-checks every issuer's calibration.
        after.unmodelled_risk = before
            .unmodelled_risk
            .iter()
            .filter(|entry| {
                !matches!(
                    entry.reason,
                    finstack_quant_factor::risk::UnmodelledReason::UncalibratedIssuer { .. }
                ) && scenario_portfolio
                    .get_position(entry.position_id.as_str())
                    .is_some()
            })
            .cloned()
            .collect();
        self.add_credit_residual_risk(&mut after, &scenario_portfolio, market, as_of)?;

        Ok(WhatIfResult {
            delta: factor_deltas(&before, &after),
            before,
            after,
        })
    }

    /// Stressed-minus-base P&L plus the stressed market it was priced on.
    fn stress_pnl_and_market(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
        stresses: &[(FactorId, f64)],
    ) -> Result<(StressPnl, MarketContext)> {
        let (stressed_market, changed_factor_keys) =
            self.stressed_market_with_factor_keys(portfolio, market, as_of, stresses)?;

        let fx_revision = market.fx().and_then(|fx| fx.get_quote_revision());
        let base_valuation = evaluate_raw_portfolio(RawEvaluationInput {
            portfolio,
            market,
            as_of,
            execution: PositionExecution::Auto,
            seed: None,
        })?;

        let affected_indices = changed_factor_keys
            .as_ref()
            .and_then(|changed_factor_keys| {
                if crate::dependencies::fx_changed(market, fx_revision, &stressed_market)
                    || changed_factor_keys
                        .iter()
                        .any(|key| matches!(key, crate::dependencies::MarketFactorKey::Fx { .. }))
                {
                    // Translation through bumped spot FX can move every cross-currency
                    // position, including instruments that do not declare an FX
                    // dependency. Reprice the whole book so convert_to_base sees the
                    // bumped matrix.
                    None
                } else {
                    portfolio
                        .dependency_index()
                        .affected_between(changed_factor_keys, market, &stressed_market)
                        .ok()
                }
            });
        let stressed_valuation = evaluate_raw_portfolio(RawEvaluationInput {
            portfolio,
            market: &stressed_market,
            as_of,
            execution: PositionExecution::Auto,
            seed: affected_indices
                .as_ref()
                .map(|reprice_indices| RawSelectiveSeed {
                    prior: &base_valuation,
                    reprice_indices,
                }),
        })?;

        let mut position_pnl = Vec::with_capacity(portfolio.positions.len());
        for (position_index, position) in portfolio.positions.iter().enumerate() {
            let base_endpoint = base_valuation.endpoint(position_index).ok_or_else(|| {
                Error::invalid_input(format!(
                    "Factor stress base endpoint is missing position '{}'",
                    position.position_id
                ))
            })?;
            let stressed_endpoint =
                stressed_valuation.endpoint(position_index).ok_or_else(|| {
                    Error::invalid_input(format!(
                        "Factor stress stressed endpoint is missing position '{}'",
                        position.position_id
                    ))
                })?;
            position_pnl.push((
                position.position_id.clone(),
                (stressed_endpoint - base_endpoint) * position.scale_factor(),
            ));
        }

        let mut total_pnl_acc = NeumaierAccumulator::new();
        for (_, pnl) in &position_pnl {
            total_pnl_acc.add(*pnl)?;
        }

        Ok((
            StressPnl {
                total_pnl: total_pnl_acc.get_total()?,
                position_pnl,
            },
            stressed_market,
        ))
    }

    /// Shock configured factors, reprice the portfolio, and decompose risk
    /// under the stressed market.
    ///
    /// This direct workflow does not compute an unused baseline sensitivity
    /// matrix; use [`Self::position_what_if`] for position remove/resize
    /// scenarios against a baseline decomposition.
    ///
    /// # Arguments
    ///
    /// * `portfolio` - Portfolio whose position P&L and stressed risk are
    ///   evaluated.
    /// * `market` - Baseline market snapshot to shock.
    /// * `as_of` - Valuation date used for both endpoints and stressed
    ///   sensitivities.
    /// * `stresses` - Factor IDs and finite shock magnitudes in each factor's
    ///   configured market-mapping convention.
    ///
    /// # Returns
    ///
    /// Total and per-position stressed-minus-base P&L plus the risk
    /// decomposition under the stressed market.
    ///
    /// # Errors
    ///
    /// Rejects unknown factors and non-finite shocks. Propagates market-bump,
    /// valuation, currency-validation, sensitivity, and decomposition failures.
    pub fn factor_stress(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
        stresses: &[(FactorId, f64)],
    ) -> Result<StressResult> {
        let (pnl, stressed_market) =
            self.stress_pnl_and_market(portfolio, market, as_of, stresses)?;
        let stressed_decomposition = self.analyze(portfolio, &stressed_market, as_of)?;

        Ok(StressResult {
            pnl,
            stressed_decomposition,
        })
    }
}

fn factor_deltas(
    before: &RiskDecomposition,
    after: &RiskDecomposition,
) -> Vec<FactorContributionDelta> {
    let after_by_id: std::collections::HashMap<&FactorId, &FactorContribution> = after
        .factor_contributions
        .iter()
        .map(|fc| (&fc.factor_id, fc))
        .collect();

    before
        .factor_contributions
        .iter()
        .map(|before_factor| {
            let (abs_after, rel_after) = after_by_id
                .get(&before_factor.factor_id)
                .map(|af| (af.absolute_risk, af.relative_risk))
                .unwrap_or((0.0, None));
            FactorContributionDelta {
                factor_id: before_factor.factor_id.clone(),
                absolute_change: abs_after - before_factor.absolute_risk,
                relative_change: rel_after
                    .zip(before_factor.relative_risk)
                    .map(|(after_rel, before_rel)| after_rel - before_rel),
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/whatif.rs"]
mod tests;
