//! Registry for external credit assumptions that are expected to change over time.

use crate::credit::lgd::{BetaRecovery, SeniorityCalibration, SeniorityClass};
use finstack_quant_core::embedded_registry::EmbeddedJsonRegistry;
use finstack_quant_core::{Error, InputError, Result};
use serde::{Deserialize, Serialize};

static EMBEDDED_REGISTRY: EmbeddedJsonRegistry<CreditAssumptionRegistry, RegistryDocument> =
    EmbeddedJsonRegistry::new(
        include_str!("../../data/credit/credit_assumptions.v1.json"),
        "credit assumptions",
        CreditAssumptionRegistry::build,
    );

/// Versioned credit-assumption registry loaded from JSON.
#[derive(Debug, Clone, Serialize)]
#[serde(transparent)]
pub(crate) struct CreditAssumptionRegistry {
    document: RegistryDocument,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RegistryDocument {
    schema: String,
    seniority_calibrations: Vec<SeniorityCalibrationRecord>,
}

impl CreditAssumptionRegistry {
    fn build(document: RegistryDocument) -> Result<Self> {
        let registry = Self { document };
        registry.validate()?;
        Ok(registry)
    }

    /// Named scenarios in authored order, with no preference.
    pub(crate) fn seniority_calibration_ids(&self) -> Vec<String> {
        self.document
            .seniority_calibrations
            .iter()
            .map(|record| record.id.clone())
            .collect()
    }

    pub(crate) fn seniority_calibration(&self, id: &str) -> Result<SeniorityCalibration> {
        let record = self
            .document
            .seniority_calibrations
            .iter()
            .find(|record| record.id == id)
            .ok_or_else(|| not_found("seniority calibration", id))?;
        let classes = record
            .classes
            .iter()
            .map(|c| Ok((c.seniority, BetaRecovery::new(c.mean, c.std_dev)?)))
            .collect::<Result<Vec<_>>>()?;
        SeniorityCalibration::new(
            record.id.clone(),
            record.source.clone(),
            record.recovery_basis.clone(),
            record.population.clone(),
            classes,
        )
    }

    fn validate(&self) -> Result<()> {
        if self.document.schema != "finstack_quant.credit_assumptions/1" {
            return Err(Error::Validation(format!(
                "unsupported credit assumptions schema version '{}'",
                self.document.schema
            )));
        }

        finstack_quant_core::validation::validate_unique_ids(
            "credit assumptions registry",
            "seniority calibration",
            self.document
                .seniority_calibrations
                .iter()
                .map(|record| std::slice::from_ref(&record.id)),
        )?;
        for record in &self.document.seniority_calibrations {
            self.seniority_calibration(&record.id)?;
        }
        Ok(())
    }
}

/// Load the embedded versioned registry of credit assumptions.
///
/// The registry provides explicit illustrative
/// recovery scenarios. All scenarios are validated before the registry is published.
///
///
/// # Errors
///
/// Returns [`Error::Validation`] if the bundled JSON cannot be parsed or fails
/// its schema/version, identifier uniqueness, recovery, or calibration validation. An error represents a package defect,
/// not missing market data that can safely be projected at runtime.
pub(crate) fn embedded_registry() -> Result<&'static CreditAssumptionRegistry> {
    EMBEDDED_REGISTRY.load()
}

/// Lookup miss for `id` in the `kind` section of the registry. Its kind is
/// [`ErrorKind::NotFound`](finstack_quant_core::ErrorKind::NotFound), so
/// hosts raise their missing-key error (`KeyError` / `not_found`).
fn not_found(kind: &str, id: &str) -> Error {
    InputError::NotFound {
        id: format!("credit assumptions registry {kind} '{id}'"),
    }
    .into()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SeniorityCalibrationRecord {
    id: String,
    source: String,
    recovery_basis: String,
    population: String,
    classes: Vec<SeniorityClassRecord>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SeniorityClassRecord {
    seniority: SeniorityClass,
    mean: f64,
    std_dev: f64,
}

#[cfg(test)]
mod tests {
    #[test]
    fn restoration_requires_valid_registry_identity() {
        let mut document = super::embedded_registry()
            .expect("embedded")
            .document
            .clone();
        document.schema = "wrong/1".to_owned();
        assert!(super::CreditAssumptionRegistry::build(document).is_err());
    }

    use super::*;

    #[test]
    fn registry_ids_are_exact_and_do_not_accept_provider_aliases() {
        let registry = embedded_registry().expect("embedded registry");
        for rejected in [
            "moodys",
            "moody",
            "moody_s",
            "sp",
            "s_p",
            "standard_and_poors",
            "standardandpoors",
            "S&P",
            "sp_recovery_historical",
            "moodys_recovery_1982_2023",
            "ILLUSTRATIVE_RECOVERY_B_V1",
            "illustrative_recovery_b_v1 ",
        ] {
            assert!(matches!(
                registry.seniority_calibration(rejected),
                Err(Error::Input(InputError::NotFound { .. }))
            ));
        }
    }

    #[test]
    fn illustrative_recovery_is_explicit() {
        let registry = embedded_registry().unwrap();
        let seniority = registry
            .seniority_calibration("illustrative_recovery_b_v1")
            .expect("illustrative recovery table should exist");
        let senior_secured = seniority
            .get(SeniorityClass::SeniorSecured)
            .expect("senior secured class");
        assert!((senior_secured.mean() - 0.53).abs() < 1e-12);
    }
}
