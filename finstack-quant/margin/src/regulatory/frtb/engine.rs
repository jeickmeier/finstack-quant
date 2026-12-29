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
use crate::aggregation::floor_zero_preserving_nan;
use finstack_quant_core::Result;
use finstack_quant_core::math::summation::scaled_sum;
use std::collections::BTreeMap;

/// FRTB Sensitivity-Based Approach engine.
///
/// Computes the standardized market risk capital charge per BCBS d457.
/// Prescribed risk weights and correlations come directly from the fixed
/// D457 constants in `regulatory::frtb::params`.
#[derive(Debug, Clone)]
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
    ///
    /// # Arguments
    ///
    /// * `sensitivities` - Validated FRTB sensitivity inputs across delta, vega,
    ///   curvature, DRC, and RRAO components.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `sensitivities` fail validation or if any
    /// intermediate or total capital charge overflows to a non-finite or
    /// negative value.
    pub fn calculate(&self, sensitivities: &FrtbSensitivities) -> Result<FrtbSbaResult> {
        sensitivities.validate()?;
        let mut scenario_charges: BTreeMap<CorrelationScenario, f64> = BTreeMap::new();
        let mut scenario_breakdown = BTreeMap::new();
        let mut best_scenario = CorrelationScenario::Medium;
        let mut max_sba_charge = f64::NEG_INFINITY;

        // Charges from the binding (max) scenario are stored for the result.
        let mut best_delta: BTreeMap<FrtbRiskClass, f64> = BTreeMap::new();
        let mut best_vega: BTreeMap<FrtbRiskClass, f64> = BTreeMap::new();
        let mut best_curvature: BTreeMap<FrtbRiskClass, f64> = BTreeMap::new();

        for &scenario in &self.scenarios {
            let mut delta_charges: BTreeMap<FrtbRiskClass, f64> = BTreeMap::new();
            let mut vega_charges: BTreeMap<FrtbRiskClass, f64> = BTreeMap::new();
            let mut curvature_charges: BTreeMap<FrtbRiskClass, f64> = BTreeMap::new();

            for &rc in &self.risk_classes {
                let d = validate_non_negative_charge(
                    delta_charge(rc, sensitivities, scenario),
                    &format!("{rc} delta charge under {scenario} scenario"),
                )?;
                let v = validate_non_negative_charge(
                    vega_charge(rc, sensitivities, scenario),
                    &format!("{rc} vega charge under {scenario} scenario"),
                )?;
                let c = validate_non_negative_charge(
                    curvature_charge(rc, sensitivities, scenario),
                    &format!("{rc} curvature charge under {scenario} scenario"),
                )?;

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

            let sba_agg = validate_non_negative_charge(
                aggregate_sba(&delta_charges, &vega_charges, &curvature_charges),
                &format!("SBA aggregate charge under {scenario} scenario"),
            )?;
            scenario_charges.insert(scenario, sba_agg);
            scenario_breakdown.insert(
                scenario,
                FrtbScenarioCharges {
                    delta_by_risk_class: delta_charges.clone(),
                    vega_by_risk_class: vega_charges.clone(),
                    curvature_by_risk_class: curvature_charges.clone(),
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
        let drc = validate_non_negative_charge(
            drc_charge(&sensitivities.drc_positions)?,
            "default risk charge (DRC)",
        )?;
        let rrao = validate_non_negative_charge(
            rrao_charge(&sensitivities.rrao_exotic_notionals),
            "residual risk add-on (RRAO)",
        )?;

        // Total = max(SBA across scenarios) + DRC + RRAO.
        let sba = validate_non_negative_charge(
            floor_zero_preserving_nan(max_sba_charge),
            "maximum SBA charge",
        )?;
        let total = scaled_sum(&[sba, drc, rrao]).map_err(|_| {
            finstack_quant_core::Error::Validation(
                "FRTB total capital charge overflowed to non-finite value".into(),
            )
        })?;
        let total = validate_non_negative_charge(total, "total capital charge")?;

        Ok(FrtbSbaResult {
            total,
            delta_by_risk_class: best_delta,
            vega_by_risk_class: best_vega,
            curvature_by_risk_class: best_curvature,
            drc,
            rrao,
            binding_scenario: best_scenario,
            scenario_charges,
            scenario_breakdown,
            meta: finstack_quant_core::config::results_meta(
                &finstack_quant_core::config::FinstackConfig::default(),
            ),
        })
    }
}

fn validate_non_negative_charge(val: f64, context: &str) -> Result<f64> {
    if !val.is_finite() || val < 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FRTB {context} produced invalid charge {val}"
        )));
    }
    Ok(val)
}
