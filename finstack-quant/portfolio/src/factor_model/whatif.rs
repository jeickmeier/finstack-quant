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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct FactorContributionDelta {
    /// Factor identifier whose contribution changed.
    pub factor_id: FactorId,
    /// Absolute change in the reported risk contribution.
    pub absolute_change: f64,
    /// Relative change in the reported risk contribution.
    pub relative_change: f64,
}

/// Result of a position what-if scenario.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct StressPnl {
    /// Total portfolio P&L under the stressed market.
    pub total_pnl: f64,
    /// Per-position P&L contributions.
    pub position_pnl: Vec<(PositionId, f64)>,
}

/// Result of a factor-stress scenario.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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

        let base_valuation = evaluate_raw_portfolio(RawEvaluationInput {
            portfolio,
            market,
            as_of,
            execution: PositionExecution::Auto,
            seed: None,
        })?;

        let affected_indices = changed_factor_keys
            .as_ref()
            .map(|changed_factor_keys| -> Result<Option<Vec<usize>>> {
                if changed_factor_keys
                    .iter()
                    .any(|key| matches!(key, crate::dependencies::MarketFactorKey::Fx { .. }))
                {
                    // Translation through bumped spot FX can move every cross-currency
                    // position, including instruments that do not declare an FX
                    // dependency. Reprice the whole book so convert_to_base sees the
                    // bumped matrix.
                    Ok(None)
                } else {
                    Ok(Some(portfolio.dependency_index().affected_positions(
                        changed_factor_keys,
                        &stressed_market,
                    )?))
                }
            })
            .transpose()?
            .flatten();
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
                .unwrap_or((0.0, 0.0));
            FactorContributionDelta {
                factor_id: before_factor.factor_id.clone(),
                absolute_change: abs_after - before_factor.absolute_risk,
                relative_change: rel_after - before_factor.relative_risk,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Portfolio;
    use crate::factor_model::FactorModel;
    use crate::position::{Position, PositionUnit};
    use crate::sensitivity::FactorSensitivityEngine;
    use crate::test_utils::build_test_market_at;
    use crate::types::{DUMMY_ENTITY_ID, PositionId};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::bumps::BumpUnits;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{Attributes, CurveId};
    use finstack_quant_factor::SensitivityMatrix;
    use finstack_quant_factor::{
        CurveType, DependencyType, FactorCovarianceMatrix, FactorDefinition, FactorId,
        FactorModelConfig, FactorType, MarketMapping, RiskMeasure, UnmatchedPolicy,
    };
    use finstack_quant_factor::{DependencyFilter, MappingRule, MatchingConfig};
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::MarketDependencies;
    use finstack_quant_valuations::pricer::InstrumentType;
    use std::any::Any;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use time::macros::date;

    #[test]
    fn test_position_resize_scales_total_risk() {
        let setup = build_test_model();
        assert!(setup.is_some());
        let Some((model, portfolio, market)) = setup else {
            return;
        };
        let result = model.position_what_if(
            &portfolio,
            &market,
            date!(2024 - 01 - 01),
            &[PositionChange::Resize {
                position_id: PositionId::new("pos-1"),
                new_quantity: 4.0,
            }],
        );
        assert!(result.is_ok());
        let Ok(result) = result else {
            return;
        };

        assert!(result.after.total_risk > result.before.total_risk);
    }

    #[test]
    fn test_position_remove_zeroes_risk() {
        let setup = build_test_model();
        assert!(setup.is_some());
        let Some((model, portfolio, market)) = setup else {
            return;
        };
        let result = model.position_what_if(
            &portfolio,
            &market,
            date!(2024 - 01 - 01),
            &[PositionChange::Remove {
                position_id: PositionId::new("pos-1"),
            }],
        );
        assert!(result.is_ok());
        let Ok(result) = result else {
            return;
        };

        assert!((result.after.total_risk).abs() < 1e-12);
    }

    #[test]
    fn position_what_if_rejects_unknown_position() {
        let (model, portfolio, market) = build_test_model().expect("setup");
        let error = model
            .position_what_if(
                &portfolio,
                &market,
                date!(2024 - 01 - 01),
                &[PositionChange::Remove {
                    position_id: PositionId::new("missing"),
                }],
            )
            .expect_err("unknown position");
        assert!(error.to_string().contains("Unknown position"));
    }

    #[test]
    fn unsupported_position_add_is_rejected_at_deserialization() {
        let error = serde_json::from_value::<PositionChange>(serde_json::json!({
            "kind": "add", "position": {}
        }))
        .expect_err("unsupported position operation");
        assert!(error.to_string().contains("unknown variant `add`"));
    }

    #[test]
    fn repeated_position_changes_are_rejected() {
        let (model, portfolio, market) = build_test_model().expect("setup");
        let as_of = date!(2024 - 01 - 01);
        let changes = [20.0, 30.0].map(|new_quantity| PositionChange::Resize {
            position_id: PositionId::new("pos-1"),
            new_quantity,
        });
        let error = model
            .position_what_if(&portfolio, &market, as_of, &changes)
            .expect_err("duplicate changes");
        assert!(error.to_string().contains("Multiple what-if changes"));
    }

    #[test]
    fn test_m1_position_resize_rejects_non_finite_quantity() {
        let Some((model, portfolio, market)) = build_test_model() else {
            panic!("setup");
        };
        let result = model.position_what_if(
            &portfolio,
            &market,
            date!(2024 - 01 - 01),
            &[PositionChange::Resize {
                position_id: PositionId::new("pos-1"),
                new_quantity: f64::NAN,
            }],
        );

        let err = result.expect_err("M-1 non-finite resize quantity must fail at input boundary");
        assert!(
            err.to_string().contains("new_quantity"),
            "resize validation should name new_quantity, got {err}"
        );
    }

    #[test]
    fn test_factor_stress_returns_position_pnl() {
        let setup = build_test_model();
        assert!(setup.is_some());
        let Some((model, portfolio, market)) = setup else {
            return;
        };
        let stress_result = model.factor_stress(
            &portfolio,
            &market,
            date!(2024 - 01 - 01),
            &[(FactorId::new("Rates"), 1.0)],
        );
        assert!(stress_result.is_ok());
        let Ok(stress_result) = stress_result else {
            return;
        };

        assert_eq!(stress_result.pnl.position_pnl.len(), 1);
        assert!(stress_result.pnl.total_pnl.is_finite());
    }

    #[test]
    fn factor_stress_pnl_matches_factor_stress_totals() {
        let Some((model, portfolio, market)) = build_test_model() else {
            panic!("setup");
        };
        let as_of = date!(2024 - 01 - 01);
        let stresses = [(FactorId::new("Rates"), 1.0)];
        let full = model
            .factor_stress(&portfolio, &market, as_of, &stresses)
            .expect("full factor stress");
        let pnl = model
            .factor_stress_pnl(&portfolio, &market, as_of, &stresses)
            .expect("pnl-only factor stress");
        assert_eq!(pnl.total_pnl, full.pnl.total_pnl);
        assert_eq!(pnl.position_pnl, full.pnl.position_pnl);
    }

    #[test]
    fn test_factor_stress_percentage_unit_scales_by_one_hundredth() {
        // Regression for C5: `factor_stress` previously multiplied by
        // `position.quantity` directly, which over-scaled Percentage
        // positions by 100x. Routing through `scale_factor` must make
        // quantity=50.0/Percentage produce the same P&L as
        // quantity=0.5/Units (both represent a 0.5 effective multiplier).
        let Some((model_u, portfolio_u, market)) =
            build_test_model_with_unit(0.5, PositionUnit::Units)
        else {
            panic!("units setup");
        };
        let Some((model_p, portfolio_p, _)) =
            build_test_model_with_unit(50.0, PositionUnit::Percentage)
        else {
            panic!("percentage setup");
        };

        let run = |model: &FactorModel, portfolio: &Portfolio| -> f64 {
            model
                .factor_stress(
                    portfolio,
                    &market,
                    date!(2024 - 01 - 01),
                    &[(FactorId::new("Rates"), 1.0)],
                )
                .expect("stress")
                .pnl
                .total_pnl
        };

        let pnl_units = run(&model_u, &portfolio_u);
        let pnl_pct = run(&model_p, &portfolio_p);
        assert!(
            (pnl_units - pnl_pct).abs() < 1e-9,
            "units={pnl_units}, percentage={pnl_pct}"
        );
    }

    #[test]
    fn factor_stress_preserves_raw_pv_precision_in_shared_executor() {
        let Some((model, _, market)) = build_test_model() else {
            panic!("setup");
        };
        let as_of = date!(2024 - 01 - 01);
        let position = Position::new(
            "pos-raw",
            DUMMY_ENTITY_ID,
            "inst-raw",
            Arc::new(
                MockInstrument::new("inst-raw", "USD-OIS", 100.0)
                    .with_reported_value_override(42.0),
            ),
            2.0,
            PositionUnit::Units,
        )
        .expect("position");
        let portfolio = Portfolio::builder("raw-factor-stress")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .position(position)
            .build()
            .expect("portfolio");

        let result = model
            .factor_stress(&portfolio, &market, as_of, &[(FactorId::new("Rates"), 1.0)])
            .expect("factor stress");
        let (stressed_market, _) = model
            .stressed_market_with_factor_keys(
                &portfolio,
                &market,
                as_of,
                &[(FactorId::new("Rates"), 1.0)],
            )
            .expect("stressed market");
        let base_raw = portfolio.positions[0]
            .instrument
            .value_raw(&market, as_of)
            .expect("base raw");
        let stressed_raw = portfolio.positions[0]
            .instrument
            .value_raw(&stressed_market, as_of)
            .expect("stressed raw");
        let expected = (stressed_raw - base_raw) * portfolio.positions[0].scale_factor();

        assert!(expected.abs() > 1e-12);
        assert!((result.pnl.total_pnl - expected).abs() < 1e-12);
    }

    #[test]
    fn factor_stress_subtracts_raw_endpoints_before_position_scaling() {
        let Some((model, _, market)) = build_test_model() else {
            panic!("setup");
        };
        let as_of = date!(2024 - 01 - 01);
        let position = Position::new(
            "pos-cancellation",
            DUMMY_ENTITY_ID,
            "inst-cancellation",
            Arc::new(
                MockInstrument::new("inst-cancellation", "USD-OIS", 20_000.0)
                    .with_raw_offset(1.0e16),
            ),
            0.1,
            PositionUnit::Units,
        )
        .expect("position");
        let portfolio = Portfolio::builder("cancellation-factor-stress")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .position(position)
            .build()
            .expect("portfolio");

        let result = model
            .factor_stress(&portfolio, &market, as_of, &[(FactorId::new("Rates"), 1.0)])
            .expect("factor stress");
        let (stressed_market, _) = model
            .stressed_market_with_factor_keys(
                &portfolio,
                &market,
                as_of,
                &[(FactorId::new("Rates"), 1.0)],
            )
            .expect("stressed market");
        let base_raw = portfolio.positions[0]
            .instrument
            .value_raw(&market, as_of)
            .expect("base raw");
        let stressed_raw = portfolio.positions[0]
            .instrument
            .value_raw(&stressed_market, as_of)
            .expect("stressed raw");
        let expected = (stressed_raw - base_raw) * portfolio.positions[0].scale_factor();

        assert!(expected.abs() > 1e-12);
        assert_eq!(result.pnl.total_pnl, expected);
    }

    #[test]
    fn factor_stress_rejects_non_finite_raw_pv_without_panicking() {
        let Some((model, _, market)) = build_test_model() else {
            panic!("setup");
        };
        let as_of = date!(2024 - 01 - 01);
        let position = Position::new(
            "pos-non-finite",
            DUMMY_ENTITY_ID,
            "inst-non-finite",
            Arc::new(MockInstrument::new("inst-non-finite", "USD-OIS", f64::NAN)),
            1.0,
            PositionUnit::Units,
        )
        .expect("position");
        let portfolio = Portfolio::builder("non-finite-factor-stress")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .position(position)
            .build()
            .expect("portfolio");

        let error = model
            .factor_stress(&portfolio, &market, as_of, &[(FactorId::new("Rates"), 1.0)])
            .expect_err("non-finite raw PV must be a validation error");

        assert!(
            error.to_string().contains("M-1"),
            "unexpected error: {error}"
        );
        assert!(
            error.to_string().contains("pos-non-finite"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn factor_stress_fails_when_cross_currency_fx_is_missing() {
        let Some((model, _portfolio, market)) = build_test_model() else {
            panic!("setup");
        };
        let position = Position::new(
            "pos-eur",
            DUMMY_ENTITY_ID,
            "inst-eur",
            Arc::new(
                MockInstrument::new("inst-eur", "USD-OIS", 100.0).with_currency(Currency::EUR),
            ),
            1.0,
            PositionUnit::Units,
        )
        .expect("position");
        let portfolio = Portfolio::builder("portfolio-eur")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .position(position)
            .build()
            .expect("portfolio");
        let err = model
            .factor_stress(
                &portfolio,
                &market,
                date!(2024 - 01 - 01),
                &[(FactorId::new("Rates"), 1.0)],
            )
            .expect_err("cross-currency factor stress without FX must fail");
        let message = err.to_string();
        assert!(
            message.contains("FX matrix") || message.contains("FX conversion"),
            "unexpected error: {message}"
        );
    }

    #[test]
    fn factor_stress_matches_manually_stressed_market_for_credit_hierarchy() {
        use finstack_quant_factor::credit::hierarchy::{
            AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaRow,
            IssuerBetas, IssuerTags,
        };
        use finstack_quant_factor::{CreditHierarchicalConfig, ISSUER_ID_META_KEY};
        use std::collections::BTreeMap;

        let as_of = date!(2024 - 01 - 01);
        let curve_id = CurveId::new("ISSUER-B-HAZ");
        let market = super::super::model::tests::credit_market(as_of, curve_id.clone());
        let factors = vec![
            FactorDefinition {
                id: FactorId::new("credit::level0::Rating::B"),
                factor_type: FactorType::Credit,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![],
                    units: BumpUnits::RateBp,
                },
                description: None,
            },
            FactorDefinition {
                id: FactorId::new("credit::generic"),
                factor_type: FactorType::Credit,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![],
                    units: BumpUnits::RateBp,
                },
                description: None,
            },
        ];
        let covariance = FactorCovarianceMatrix::new(
            factors.iter().map(|factor| factor.id.clone()).collect(),
            vec![1.0, 0.0, 0.0, 1.0],
        )
        .expect("covariance");
        let mut tags = BTreeMap::new();
        tags.insert("rating".to_string(), "B".to_string());
        let model = FactorModel::from_config(FactorModelConfig {
            factors,
            covariance,
            matching: MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
                dependency_filter: Default::default(),
                hierarchy: CreditHierarchySpec {
                    levels: vec![HierarchyDimension::Rating],
                },
                issuer_betas: vec![IssuerBetaRow {
                    issuer_id: finstack_quant_core::types::IssuerId::new("ISSUER-B"),
                    tags: IssuerTags(tags),
                    mode: IssuerBetaMode::IssuerBeta,
                    betas: IssuerBetas {
                        pc: 9.0,
                        levels: vec![11.0],
                    },
                    adder_at_anchor: 0.0,
                    adder_vol_annualized: 0.0,
                    adder_vol_source: AdderVolSource::Default,
                    fit_quality: None,
                    level_fit_quality: vec![],
                    spread_duration: 1.0,
                }],
                require_issuer_id: false,
            }),

            risk_measure: RiskMeasure::Variance,
            bump_config: None,
            unmatched_policy: Some(UnmatchedPolicy::Warn),
        })
        .map(|model| model.with_custom_sensitivity_engine(FixedSensitivityEngine))
        .expect("model");
        let mut bond = finstack_quant_valuations::instruments::fixed_income::bond::Bond::fixed(
            "BOND-ISSUER-B",
            Money::from((1_000_000_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            as_of,
            date!(2030 - 01 - 01),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("bond");
        bond.credit_curve_id = Some(curve_id);
        bond.attributes = Attributes::new().with_meta(ISSUER_ID_META_KEY, "ISSUER-B");
        let position = Position::new(
            "pos-credit",
            DUMMY_ENTITY_ID,
            "bond-credit",
            Arc::new(bond),
            1.0,
            PositionUnit::Units,
        )
        .expect("position");
        let portfolio = Portfolio::builder("portfolio")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .position(position)
            .build()
            .expect("portfolio");
        let result = model
            .factor_stress(
                &portfolio,
                &market,
                as_of,
                &[
                    (FactorId::new("credit::level0::Rating::B"), 25.0),
                    (FactorId::new("credit::generic"), 5.0),
                ],
            )
            .expect("stress");
        let (manually_stressed, _) = model
            .stressed_market_with_factor_keys(
                &portfolio,
                &market,
                as_of,
                &[
                    (FactorId::new("credit::level0::Rating::B"), 25.0),
                    (FactorId::new("credit::generic"), 5.0),
                ],
            )
            .expect("manual stress");
        let base_value = portfolio.positions[0]
            .instrument
            .value_raw(&market, as_of)
            .expect("base value");
        let stressed_value = portfolio.positions[0]
            .instrument
            .value_raw(&manually_stressed, as_of)
            .expect("stressed value");

        assert!((result.pnl.total_pnl - (stressed_value - base_value)).abs() < 1e-8);
        assert!(result.pnl.total_pnl.abs() > 1e-8);
    }

    #[test]
    fn factor_stress_reuses_unaffected_prepared_endpoint() {
        let Some((model, _, base_market)) = build_test_model() else {
            panic!("model setup");
        };
        let as_of = date!(2024 - 01 - 01);
        let other_curve = DiscountCurve::builder("USD-OTHER")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, (-0.03_f64).exp())])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("other discount curve");
        let market = base_market
            .try_insert(other_curve)
            .expect("insert market curve");
        let affected_calls = Arc::new(AtomicUsize::new(0));
        let unaffected_calls = Arc::new(AtomicUsize::new(0));
        let affected = Position::new(
            "pos-affected",
            DUMMY_ENTITY_ID,
            "inst-affected",
            Arc::new(
                MockInstrument::new("inst-affected", "USD-OIS", 100.0)
                    .with_call_counter(Arc::clone(&affected_calls)),
            ),
            1.0,
            PositionUnit::Units,
        )
        .expect("affected position");
        let unaffected = Position::new(
            "pos-unaffected",
            DUMMY_ENTITY_ID,
            "inst-unaffected",
            Arc::new(
                MockInstrument::new("inst-unaffected", "USD-OTHER", 100.0)
                    .with_call_counter(Arc::clone(&unaffected_calls)),
            ),
            1.0,
            PositionUnit::Units,
        )
        .expect("unaffected position");
        let portfolio = Portfolio::builder("selective-factor-stress")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .position(affected)
            .position(unaffected)
            .build()
            .expect("portfolio");
        let result = model
            .factor_stress(&portfolio, &market, as_of, &[(FactorId::new("Rates"), 1.0)])
            .expect("factor stress");

        assert_eq!(
            result
                .pnl
                .position_pnl
                .iter()
                .map(|(position_id, _)| position_id.as_str())
                .collect::<Vec<_>>(),
            vec!["pos-affected", "pos-unaffected"]
        );
        assert_eq!(affected_calls.load(Ordering::SeqCst), 2);
        assert_eq!(unaffected_calls.load(Ordering::SeqCst), 1);
        assert_eq!(result.pnl.position_pnl[1].1, 0.0);
    }

    fn build_test_model() -> Option<(FactorModel, Portfolio, MarketContext)> {
        build_test_model_with_unit(2.0, PositionUnit::Units)
    }

    fn build_test_model_with_unit(
        quantity: f64,
        unit: PositionUnit,
    ) -> Option<(FactorModel, Portfolio, MarketContext)> {
        let covariance_result =
            FactorCovarianceMatrix::new(vec![FactorId::new("Rates")], vec![0.04]);
        assert!(covariance_result.is_ok());
        let Ok(covariance) = covariance_result else {
            return None;
        };

        let model_result = FactorModel::from_config(FactorModelConfig {
            factors: vec![FactorDefinition {
                id: FactorId::new("Rates"),
                factor_type: FactorType::Rates,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("USD-OIS")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            }],
            covariance,
            matching: MatchingConfig::MappingTable(vec![MappingRule {
                dependency_filter: DependencyFilter {
                    dependency_type: Some(DependencyType::Discount),
                    curve_type: Some(CurveType::Discount),
                    id: None,
                },
                attribute_filter: finstack_quant_factor::AttributeFilter::default(),
                factor_id: FactorId::new("Rates"),
            }]),

            risk_measure: RiskMeasure::Variance,
            bump_config: None,
            unmatched_policy: Some(UnmatchedPolicy::Warn),
        })
        .map(|model| model.with_custom_sensitivity_engine(FixedSensitivityEngine));
        assert!(model_result.is_ok());
        let Ok(model) = model_result else {
            return None;
        };

        let position_result = Position::new(
            "pos-1",
            DUMMY_ENTITY_ID,
            "inst-1",
            Arc::new(MockInstrument::new("inst-1", "USD-OIS", 100.0)),
            quantity,
            unit,
        );
        assert!(position_result.is_ok());
        let Ok(position) = position_result else {
            return None;
        };

        let portfolio_result = Portfolio::builder("portfolio")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .position(position)
            .build();
        assert!(portfolio_result.is_ok());
        let Ok(portfolio) = portfolio_result else {
            return None;
        };

        Some((
            model,
            portfolio,
            build_test_market_at(date!(2024 - 01 - 01)),
        ))
    }

    #[derive(Clone)]
    struct MockInstrument {
        id: String,
        attributes: Attributes,
        discount_curve: CurveId,
        scale: f64,
        currency: Currency,
        call_counter: Option<Arc<AtomicUsize>>,
        reported_value_override: Option<f64>,
        raw_offset: f64,
    }

    impl MockInstrument {
        fn new(id: &str, discount_curve: &str, scale: f64) -> Self {
            Self {
                id: id.to_string(),
                attributes: Attributes::default(),
                discount_curve: CurveId::new(discount_curve),
                scale,
                currency: Currency::USD,
                call_counter: None,
                reported_value_override: None,
                raw_offset: 0.0,
            }
        }

        fn with_currency(mut self, currency: Currency) -> Self {
            self.currency = currency;
            self
        }

        fn with_call_counter(mut self, call_counter: Arc<AtomicUsize>) -> Self {
            self.call_counter = Some(call_counter);
            self
        }

        fn with_reported_value_override(mut self, amount: f64) -> Self {
            self.reported_value_override = Some(amount);
            self
        }

        fn with_raw_offset(mut self, amount: f64) -> Self {
            self.raw_offset = amount;
            self
        }
    }

    finstack_quant_valuations::impl_empty_cashflow_provider!(
        MockInstrument,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );

    impl Instrument for MockInstrument {
        fn includes_valuation_date_cashflows(&self) -> bool {
            true
        }
        fn id(&self) -> &str {
            &self.id
        }

        fn key(&self) -> InstrumentType {
            InstrumentType::Bond
        }

        fn as_any(&self) -> &dyn Any {
            self
        }

        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }

        fn attributes(&self) -> &Attributes {
            &self.attributes
        }

        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.attributes
        }

        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }

        fn base_value(
            &self,
            market: &MarketContext,
            _as_of: finstack_quant_core::dates::Date,
        ) -> finstack_quant_core::Result<Money> {
            if let Some(call_counter) = &self.call_counter {
                call_counter.fetch_add(1, Ordering::SeqCst);
            }
            if let Some(amount) = self.reported_value_override {
                return Ok(Money::new(amount, self.currency).expect("valid money fixture"));
            }
            let pv = self.raw_offset
                + market
                    .get_discount(self.discount_curve.as_str())?
                    .zero_rate(1.0, finstack_quant_core::math::Compounding::Continuous)?
                    * self.scale;
            Ok(Money::new(pv, self.currency).expect("valid money fixture"))
        }

        fn base_value_raw(
            &self,
            market: &MarketContext,
            _as_of: finstack_quant_core::dates::Date,
        ) -> finstack_quant_core::Result<f64> {
            Ok(self.raw_offset
                + market
                    .get_discount(self.discount_curve.as_str())?
                    .zero_rate(1.0, finstack_quant_core::math::Compounding::Continuous)?
                    * self.scale)
        }

        fn base_value_raw_with_currency(
            &self,
            market: &MarketContext,
            as_of: finstack_quant_core::dates::Date,
        ) -> finstack_quant_core::Result<(f64, Currency)> {
            if let Some(call_counter) = &self.call_counter {
                call_counter.fetch_add(1, Ordering::SeqCst);
            }
            Ok((self.base_value_raw(market, as_of)?, self.currency))
        }

        fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
            let mut dependencies = MarketDependencies::new();
            dependencies
                .curves
                .discount_curves
                .push(self.discount_curve.clone());
            Ok(dependencies)
        }
    }

    #[derive(Clone)]

    struct FixedSensitivityEngine;

    impl FactorSensitivityEngine for FixedSensitivityEngine {
        fn compute_sensitivities(
            &self,
            positions: &[(String, &dyn Instrument, f64)],
            factors: &[FactorDefinition],
            _market: &MarketContext,
            _as_of: finstack_quant_core::dates::Date,
            _base_currency: finstack_quant_core::currency::Currency,
        ) -> finstack_quant_core::Result<SensitivityMatrix> {
            let mut matrix = SensitivityMatrix::zeros(
                positions
                    .iter()
                    .map(|(position_id, _, _)| position_id.clone())
                    .collect(),
                factors.iter().map(|factor| factor.id.clone()).collect(),
            );
            if !factors.is_empty() {
                for position_index in 0..positions.len() {
                    matrix.set_delta(position_index, 0, 10.0);
                }
            }
            Ok(matrix)
        }
    }
}
