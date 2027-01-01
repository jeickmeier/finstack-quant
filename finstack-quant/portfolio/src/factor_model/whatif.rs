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
use finstack_quant_factor::risk::RiskDecomposition;
use finstack_quant_factor::{FactorId, SensitivityMatrix};

#[derive(Clone, Copy)]
enum PositionTarget {
    Unchanged,
    Removed,
    Resized(f64),
}

/// Base/after delta for a single factor contribution.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorContributionDelta {
    /// Factor identifier whose contribution changed.
    pub factor_id: FactorId,
    /// Absolute change in the reported risk contribution.
    pub absolute_change: f64,
    /// Relative change in the reported risk contribution (`None` when either baseline or scenario share is undefined).
    pub relative_change: Option<f64>,
}

/// Result of a position what-if scenario.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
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
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StressPnl {
    /// Total portfolio P&L under the stressed market.
    pub total_pnl: f64,
    /// Per-position P&L contributions.
    pub position_pnl: Vec<(PositionId, f64)>,
}

impl<'de> serde::Deserialize<'de> for WhatIfResult {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            before: RiskDecomposition,
            after: RiskDecomposition,
            delta: Vec<FactorContributionDelta>,
        }
        let Wire {
            before,
            after,
            delta,
        } = Wire::deserialize(deserializer)?;
        if delta != factor_deltas(&before, &after).map_err(serde::de::Error::custom)? {
            return Err(serde::de::Error::custom(
                "what-if deltas disagree with the reported contributions",
            ));
        }
        Ok(Self {
            before,
            after,
            delta,
        })
    }
}

impl StressPnl {
    fn from_rows(position_pnl: Vec<(PositionId, f64)>) -> Result<Self> {
        let mut ids = FxHashSet::default();
        let mut total = NeumaierAccumulator::new();
        for (id, pnl) in &position_pnl {
            if id.as_str().trim().is_empty() || !ids.insert(id) {
                return Err(Error::invalid_input(
                    "stress P&L requires unique nonblank position IDs",
                ));
            }
            total.add(*pnl)?;
        }
        Ok(Self {
            total_pnl: total.get_total()?,
            position_pnl,
        })
    }

    fn restore(total_pnl: f64, position_pnl: Vec<(PositionId, f64)>) -> Result<Self> {
        let pnl = Self::from_rows(position_pnl)?;
        if pnl.total_pnl.partial_cmp(&total_pnl) != Some(std::cmp::Ordering::Equal) {
            return Err(Error::invalid_input(
                "stress P&L differs from its position total",
            ));
        }
        Ok(pnl)
    }
}

impl<'de> serde::Deserialize<'de> for StressPnl {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            total_pnl: f64,
            position_pnl: Vec<(PositionId, f64)>,
        }
        let wire = Wire::deserialize(deserializer)?;
        Self::restore(wire.total_pnl, wire.position_pnl).map_err(serde::de::Error::custom)
    }
}

/// Wire representation of [`StressResult`] with flattened P&L fields and strict
/// unknown-field rejection.
#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "StressResult")]
struct StressResultWire {
    /// Total portfolio P&L under the stressed market.
    total_pnl: f64,
    /// Per-position P&L contributions.
    position_pnl: Vec<(PositionId, f64)>,
    /// Risk decomposition recomputed under the stressed market.
    stressed_decomposition: RiskDecomposition,
}

impl From<StressResult> for StressResultWire {
    fn from(result: StressResult) -> Self {
        Self {
            total_pnl: result.pnl.total_pnl,
            position_pnl: result.pnl.position_pnl,
            stressed_decomposition: result.stressed_decomposition,
        }
    }
}

impl TryFrom<StressResultWire> for StressResult {
    type Error = Error;
    fn try_from(wire: StressResultWire) -> Result<Self> {
        let pnl = StressPnl::restore(wire.total_pnl, wire.position_pnl)?;
        if !pnl.position_pnl.iter().map(|(id, _)| id.as_str()).eq(wire
            .stressed_decomposition
            .position_ids
            .iter()
            .map(String::as_str))
        {
            return Err(Error::invalid_input(
                "stress P&L and decomposition position axes differ",
            ));
        }
        Ok(Self {
            pnl,
            stressed_decomposition: wire.stressed_decomposition,
        })
    }
}

/// Result of a factor-stress scenario.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "StressResultWire", into = "StressResultWire")]
#[schemars(with = "StressResultWire")]
pub struct StressResult {
    /// Total and per-position P&L under the stressed market; its fields
    /// (`total_pnl`, `position_pnl`) are flattened into this object on the wire.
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
    /// Rejects unknown or duplicate factors, non-finite shocks, conflicting
    /// betas on shared hazard curves and missing issuer authorization for a
    /// credit shock under either coverage policy. Propagates market-bump,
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
    /// baseline: a removal drops the position from the after-state sensitivity
    /// matrix and residual risk, while a resize retains the position and scales
    /// its sensitivity row in proportion to the original nonzero quantity (or
    /// sets it to zero when resized to `0.0`).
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
    /// Rejects unknown or repeated position IDs, invalid or out-of-range
    /// `PositionUnit::Percentage` resize quantities, proportional resize from
    /// zero quantity to a non-zero quantity, and sensitivity scaling overflow.
    /// Propagates factor assignment, sensitivity, and decomposition failures.
    pub fn position_what_if(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
        changes: &[PositionChange],
    ) -> Result<WhatIfResult> {
        let (before, sensitivities, position_deps, mut credit_exposures) =
            self.analyze_for_what_if(portfolio, market, as_of)?;
        let position_index: finstack_quant_core::FxHashMap<&str, usize> = portfolio
            .positions()
            .iter()
            .enumerate()
            .map(|(idx, position)| (position.position_id.as_str(), idx))
            .collect();
        let mut targets = vec![PositionTarget::Unchanged; portfolio.positions().len()];
        let mut changed = FxHashSet::default();
        let mut removed = FxHashSet::default();

        for change in changes {
            match change {
                PositionChange::Remove { position_id } => {
                    if !changed.insert(position_id) {
                        return Err(Error::invalid_input(format!(
                            "Multiple what-if changes for position '{position_id}'; supply one final change per position"
                        )));
                    }
                    let Some(&position_idx) = position_index.get(position_id.as_str()) else {
                        return Err(Error::invalid_input(format!(
                            "Unknown position '{}'",
                            position_id
                        )));
                    };
                    targets[position_idx] = PositionTarget::Removed;
                    removed.insert(position_id.as_str());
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
                    let Some(&position_idx) = position_index.get(position_id.as_str()) else {
                        return Err(Error::invalid_input(format!(
                            "Unknown position '{}'",
                            position_id
                        )));
                    };
                    let position = &portfolio.positions()[position_idx];
                    crate::position::validate_position_quantity(*new_quantity, position.unit)
                        .map_err(|err| match err {
                            Error::InvalidInput(msg) => Error::invalid_input(format!(
                                "PositionChange::Resize invalid new_quantity for position '{position_id}': {msg}"
                            )),
                            other => other,
                        })?;
                    if *new_quantity != 0.0 && position.quantity == 0.0 {
                        return Err(Error::invalid_input(format!(
                            "Position '{}' has zero quantity and cannot be resized proportionally",
                            position_id
                        )));
                    }
                    targets[position_idx] = PositionTarget::Resized(*new_quantity);
                }
            }
        }

        let n_factors = sensitivities.n_factors();
        let mut after_position_ids = Vec::with_capacity(portfolio.positions().len());
        let mut after_rows = Vec::with_capacity(portfolio.positions().len());
        let mut surviving = Vec::with_capacity(portfolio.positions().len());

        for (orig_idx, (position, target)) in
            portfolio.positions().iter().zip(targets.iter()).enumerate()
        {
            match *target {
                PositionTarget::Removed => {}
                PositionTarget::Unchanged => {
                    after_position_ids.push(position.position_id.as_str().to_owned());
                    after_rows.push(sensitivities.position_deltas(orig_idx)?.to_vec());
                    surviving.push((orig_idx, position, position.scale_factor()));
                }
                PositionTarget::Resized(new_quantity) => {
                    after_position_ids.push(position.position_id.as_str().to_owned());
                    let scaled_row = if new_quantity == 0.0 {
                        vec![0.0; n_factors]
                    } else {
                        let scale = new_quantity / position.quantity;
                        sensitivities
                            .position_deltas(orig_idx)?
                            .iter()
                            .enumerate()
                            .map(|(factor_idx, &delta)| {
                                let scaled = if delta == 0.0 {
                                    0.0
                                } else if scale.is_normal() {
                                    delta * scale
                                } else {
                                    (delta / position.quantity) * new_quantity
                                };
                                if !scaled.is_finite() {
                                    return Err(Error::invalid_input(format!(
                                        "PositionChange::Resize produced non-finite sensitivity \
                                         for position '{}' on factor '{}' (quantity {} -> {})",
                                        position.position_id,
                                        sensitivities.factor_ids()[factor_idx],
                                        position.quantity,
                                        new_quantity
                                    )));
                                }
                                Ok(scaled)
                            })
                            .collect::<Result<Vec<f64>>>()?
                    };
                    after_rows.push(scaled_row);
                    surviving.push((orig_idx, position, position.unit.scale_of(new_quantity)));
                }
            }
        }

        let after_sensitivities = SensitivityMatrix::from_rows(
            after_position_ids,
            sensitivities.factor_ids().to_vec(),
            after_rows,
        )?
        .with_base_currency(portfolio.base_currency)?
        .with_sensitivity_units(
            sensitivities
                .get_sensitivity_units()
                .ok_or_else(|| {
                    Error::invalid_input("what-if requires original sensitivity coordinates")
                })?
                .to_vec(),
        )?;
        let mut after = finstack_quant_factor::risk::decompose_factors(
            &after_sensitivities,
            &self.covariance,
            &self.risk_measure,
            &before.basis,
        )?;
        // Dropped dependencies and factors carry over for the positions that
        // remain; the residual pass re-checks every issuer's calibration.
        after.unmodelled_risk = before
            .unmodelled_risk
            .iter()
            .filter(|entry| {
                !matches!(
                    entry.reason,
                    finstack_quant_factor::risk::UnmodelledReason::UncalibratedIssuer { .. }
                ) && !removed.contains(entry.position_id.as_str())
            })
            .cloned()
            .collect();
        self.add_credit_residual_risk_with_credit_exposures(
            &mut after,
            &surviving,
            &position_deps,
            as_of,
            &mut credit_exposures,
        )?;

        Ok(WhatIfResult {
            delta: factor_deltas(&before, &after)?,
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

        let mut position_pnl = Vec::with_capacity(portfolio.positions().len());
        for (position_index, position) in portfolio.positions().iter().enumerate() {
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

        Ok((StressPnl::from_rows(position_pnl)?, stressed_market))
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
    /// Rejects unknown or duplicate factors, non-finite shocks, conflicting
    /// betas on shared hazard curves and missing issuer authorization for a
    /// credit shock under either coverage policy. Propagates market-bump,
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

pub(crate) fn factor_deltas(
    before: &RiskDecomposition,
    after: &RiskDecomposition,
) -> Result<Vec<FactorContributionDelta>> {
    let mut positions = before.position_ids.iter();
    if before.basis != after.basis
        || before.measure != after.measure
        || before.residual_sources.is_some() != after.residual_sources.is_some()
        || before.factor_contributions.len() != after.factor_contributions.len()
        || !after
            .position_ids
            .iter()
            .all(|id| positions.any(|prior| prior == id))
    {
        return Err(Error::invalid_input(
            "inconsistent what-if basis, coverage or position axes",
        ));
    }
    before
        .factor_contributions
        .iter()
        .zip(&after.factor_contributions)
        .map(|(prior, scenario)| {
            let absolute_change = scenario.absolute_risk - prior.absolute_risk;
            let relative_change = scenario
                .relative_risk
                .zip(prior.relative_risk)
                .map(|(after, before)| after - before);
            if prior.factor_id != scenario.factor_id
                || !absolute_change.is_finite()
                || relative_change.is_some_and(|v| !v.is_finite())
            {
                return Err(Error::invalid_input(format!(
                    "inconsistent or unrepresentable what-if change for '{}'",
                    prior.factor_id
                )));
            }
            Ok(FactorContributionDelta {
                factor_id: prior.factor_id.clone(),
                absolute_change,
                relative_change,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/whatif.rs"]
mod tests;
