//! FRTB Sensitivity-Based Approach engine.
//!
//! Computes the standardized market risk capital charge per BCBS d457.
//! The engine is configured at construction; all configuration validation
//! happens in [`FrtbSbaEngine::new`] so `calculate()` only validates inputs.

use super::aggregation::aggregate_sba;
use super::curvature::curvature_charge;
use super::delta::delta_charge;
use super::drc::drc_charge;
use super::rrao::rrao_charge;
use super::types::{
    CorrelationScenario, FrtbRiskClass, FrtbSbaResult, FrtbScenarioCharges, FrtbSensitivities,
};
use super::vega::vega_charge;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::Result;

/// FRTB Sensitivity-Based Approach engine.
///
/// Computes the standardized market risk capital charge per BCBS d457.
/// Prescribed risk weights and correlations come directly from the fixed
/// D457 constants in [`super::params`].
#[derive(Debug)]
pub struct FrtbSbaEngine {
    /// Which correlation scenarios to evaluate (default: all three).
    scenarios: Vec<CorrelationScenario>,
    /// Which risk classes to include (default: all).
    risk_classes: Vec<FrtbRiskClass>,
}

impl Default for FrtbSbaEngine {
    /// All three correlation scenarios and every risk class.
    fn default() -> Self {
        Self {
            scenarios: CorrelationScenario::ALL.to_vec(),
            risk_classes: FrtbRiskClass::ALL.to_vec(),
        }
    }
}

impl FrtbSbaEngine {
    /// Create an engine restricted to the given scenarios and risk classes.
    ///
    /// # Arguments
    ///
    /// * `scenarios` - Correlation scenarios to evaluate; the charge is the
    ///   maximum across them. Use [`CorrelationScenario::ALL`] for the
    ///   regulatory three.
    /// * `risk_classes` - Risk classes whose delta, vega and curvature
    ///   charges are included. Use [`FrtbRiskClass::ALL`] for a full run.
    ///
    /// # Errors
    ///
    /// Returns a validation error if either list is empty.
    pub fn new(
        scenarios: Vec<CorrelationScenario>,
        risk_classes: Vec<FrtbRiskClass>,
    ) -> Result<Self> {
        if scenarios.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "FRTB SBA engine requires at least one correlation scenario".into(),
            ));
        }
        if risk_classes.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "FRTB SBA engine requires at least one risk class".into(),
            ));
        }
        Ok(Self {
            scenarios,
            risk_classes,
        })
    }

    /// Create an engine from optional selections, defaulting each to the full set.
    ///
    /// # Arguments
    ///
    /// * `scenarios` - Correlation scenarios to evaluate, or `None` for
    ///   [`CorrelationScenario::ALL`] (the regulatory three).
    /// * `risk_classes` - Risk classes to include, or `None` for
    ///   [`FrtbRiskClass::ALL`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if a supplied list is empty.
    pub fn with_selection(
        scenarios: Option<Vec<CorrelationScenario>>,
        risk_classes: Option<Vec<FrtbRiskClass>>,
    ) -> Result<Self> {
        Self::new(
            scenarios.unwrap_or_else(|| CorrelationScenario::ALL.to_vec()),
            risk_classes.unwrap_or_else(|| FrtbRiskClass::ALL.to_vec()),
        )
    }

    /// Correlation scenarios evaluated by this engine, in configured order.
    #[must_use]
    pub fn scenarios(&self) -> &[CorrelationScenario] {
        &self.scenarios
    }

    /// Risk classes whose delta, vega and curvature charges are included.
    #[must_use]
    pub fn risk_classes(&self) -> &[FrtbRiskClass] {
        &self.risk_classes
    }

    /// Compute the full FRTB SBA capital charge.
    ///
    /// Evaluates delta, vega, and curvature charges under each configured
    /// correlation scenario, takes the maximum, then adds DRC and RRAO.
    pub fn calculate(&self, sensitivities: &FrtbSensitivities) -> Result<FrtbSbaResult> {
        sensitivities.validate()?;
        let mut scenario_charges: FxHashMap<CorrelationScenario, f64> = FxHashMap::default();
        let mut scenario_breakdown = std::collections::BTreeMap::new();
        let mut best_scenario = CorrelationScenario::Medium;
        let mut max_sba_charge = f64::NEG_INFINITY;

        // Charges from the binding (max) scenario are stored for the result.
        let mut best_delta: FxHashMap<FrtbRiskClass, f64> = FxHashMap::default();
        let mut best_vega: FxHashMap<FrtbRiskClass, f64> = FxHashMap::default();
        let mut best_curvature: FxHashMap<FrtbRiskClass, f64> = FxHashMap::default();

        for &scenario in &self.scenarios {
            let mut delta_charges = FxHashMap::default();
            let mut vega_charges = FxHashMap::default();
            let mut curvature_charges = FxHashMap::default();

            for &rc in &self.risk_classes {
                let d = delta_charge(rc, sensitivities, scenario);
                let v = vega_charge(rc, sensitivities, scenario);
                let c = curvature_charge(rc, sensitivities, scenario);

                if d > 0.0 {
                    delta_charges.insert(rc, d);
                }
                if v > 0.0 {
                    vega_charges.insert(rc, v);
                }
                if c > 0.0 {
                    curvature_charges.insert(rc, c);
                }
            }

            let sba_agg = aggregate_sba(&delta_charges, &vega_charges, &curvature_charges);
            scenario_charges.insert(scenario, sba_agg);
            scenario_breakdown.insert(
                scenario,
                FrtbScenarioCharges {
                    delta_by_risk_class: delta_charges.iter().map(|(k, v)| (*k, *v)).collect(),
                    vega_by_risk_class: vega_charges.iter().map(|(k, v)| (*k, *v)).collect(),
                    curvature_by_risk_class: curvature_charges
                        .iter()
                        .map(|(k, v)| (*k, *v))
                        .collect(),
                },
            );

            if sba_agg > max_sba_charge {
                max_sba_charge = sba_agg;
                best_scenario = scenario;
                best_delta = delta_charges;
                best_vega = vega_charges;
                best_curvature = curvature_charges;
            }
        }

        // DRC and RRAO are not subject to correlation scenarios.
        let drc = drc_charge(&sensitivities.drc_positions)?;
        let rrao = rrao_charge(&sensitivities.rrao_exotic_notionals);

        // Total = max(SBA across scenarios) + DRC + RRAO.
        let total = f64::max(max_sba_charge, 0.0) + drc + rrao;

        Ok(FrtbSbaResult {
            total,
            delta_by_risk_class: best_delta.into_iter().collect(),
            vega_by_risk_class: best_vega.into_iter().collect(),
            curvature_by_risk_class: best_curvature.into_iter().collect(),
            drc,
            rrao,
            binding_scenario: best_scenario,
            scenario_charges: scenario_charges.into_iter().collect(),
            scenario_breakdown,
            meta: finstack_quant_core::config::results_meta(
                &finstack_quant_core::config::FinstackConfig::default(),
            ),
        })
    }
}
