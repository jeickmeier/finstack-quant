//! Serializable, lossless hazard-curve calibration replay data.

use super::CalibrationOutcome;
use crate::dates::Date;
use serde::Deserialize;
use std::cmp::Ordering;

/// Provenance of a hazard curve's CDS bindings.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum HazardCalibrationOrigin {
    /// Transcribed quotes, with no claim that the source was calibrated to them.
    Benchmark,
    /// Historical fit evidence, requalified on every distinct source request.
    Fit(Box<CalibrationOutcome>),
}

/// One atomic quote binding retained for hazard calibration replay.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HazardCalibrationInput {
    /// Exact serialized typed CDS quote.
    pub quote: serde_json::Value,
    /// Contractual pillar date resolved from the quote and CDS conventions.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub pillar_date: Date,
    /// Frozen year-fraction pillar time used by the original solve.
    pub pillar_time: f64,
}

/// Exact valuation-layer inputs required to replay a hazard-curve calibration.
///
/// The core market-data crate stores these payloads without interpreting them;
/// the calibration crate deserializes them back into its canonical
/// `HazardCurveParams`, typed CDS quotes, and `CalibrationConfig`. Keeping the
/// complete serde payloads avoids replacing date pillars with rounded tenors or
/// silently substituting current defaults for the original solver policy.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "RawHazardCalibrationRecipe")]
#[derive(schemars::JsonSchema)]
#[schemars(!try_from, deny_unknown_fields)]
pub struct HazardCalibrationRecipe {
    /// Origin of the stored quotes and any recorded fit evidence.
    execution: HazardCalibrationOrigin,
    /// Exact serialized `HazardCurveParams` used for the original solve.
    hazard_params: serde_json::Value,
    /// Original par-spread, conventional quoted-spread or upfront inputs.
    calibration_inputs: Vec<HazardCalibrationInput>,
    /// Par-spread-only inputs used for quote-space spread risk.
    spread_risk_inputs: Vec<HazardCalibrationInput>,
    /// Exact serialized `CalibrationConfig`, including solver and validation policy.
    calibration_config: serde_json::Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawHazardCalibrationRecipe {
    execution: HazardCalibrationOrigin,
    hazard_params: serde_json::Value,
    calibration_inputs: Vec<HazardCalibrationInput>,
    spread_risk_inputs: Vec<HazardCalibrationInput>,
    calibration_config: serde_json::Value,
}

impl TryFrom<RawHazardCalibrationRecipe> for HazardCalibrationRecipe {
    type Error = crate::Error;

    fn try_from(raw: RawHazardCalibrationRecipe) -> crate::Result<Self> {
        Self::new(
            raw.execution,
            raw.hazard_params,
            raw.calibration_inputs,
            raw.spread_risk_inputs,
            raw.calibration_config,
        )
    }
}

impl HazardCalibrationRecipe {
    /// Construct a deterministically ordered hazard calibration recipe.
    ///
    /// # Arguments
    ///
    /// * `execution` - Original fit outcome or explicitly transcribed observations.
    /// * `hazard_params` - Exact serialized hazard-curve calibration parameters.
    /// * `calibration_inputs` - Original par-spread, conventional quoted-spread or upfront quote bindings.
    /// * `spread_risk_inputs` - Par-spread quote bindings used for spread shocks.
    /// * `calibration_config` - Exact serialized solver and validation policy.
    ///
    /// # Errors
    ///
    /// Returns a validation error when replay inputs are empty, malformed,
    /// unordered, or inconsistent across calibration and spread-risk views.
    pub fn new(
        execution: HazardCalibrationOrigin,
        hazard_params: serde_json::Value,
        calibration_inputs: Vec<HazardCalibrationInput>,
        spread_risk_inputs: Vec<HazardCalibrationInput>,
        calibration_config: serde_json::Value,
    ) -> crate::Result<Self> {
        let recipe = Self {
            execution,
            hazard_params,
            calibration_inputs,
            spread_risk_inputs,
            calibration_config,
        };
        recipe.validate()?;
        Ok(recipe)
    }

    /// Exact serialized hazard-curve parameters used for the original solve.
    #[inline]
    pub fn hazard_params(&self) -> &serde_json::Value {
        &self.hazard_params
    }

    /// Original fit status and output binding, independent of the current evaluator.
    #[must_use]
    pub fn execution(&self) -> &HazardCalibrationOrigin {
        &self.execution
    }

    /// Original par-spread, conventional quoted-spread or upfront inputs.
    #[inline]
    pub fn calibration_inputs(&self) -> &[HazardCalibrationInput] {
        &self.calibration_inputs
    }

    /// Whether any original pillar was quoted as upfront plus running coupon.
    /// A conventional spread with a fixed coupon is still a spread quote.
    pub fn has_upfront_quotes(&self) -> bool {
        self.calibration_inputs
            .iter()
            .any(|input| input.quote["type"] == "cds_upfront")
    }

    /// Par-spread-only inputs used for quote-space spread risk.
    #[inline]
    pub fn spread_risk_inputs(&self) -> &[HazardCalibrationInput] {
        &self.spread_risk_inputs
    }

    /// Exact serialized `CalibrationConfig`, including solver and validation policy.
    #[inline]
    pub fn calibration_config(&self) -> &serde_json::Value {
        &self.calibration_config
    }

    /// Validate structural invariants required for lossless replay.
    fn validate(&self) -> crate::Result<()> {
        validate_inputs(&self.calibration_inputs, "calibration", false)?;
        validate_inputs(&self.spread_risk_inputs, "spread-risk", true)?;
        if self.calibration_inputs.len() != self.spread_risk_inputs.len() {
            return Err(crate::Error::Validation(format!(
                "hazard replay input counts differ: calibration={}, spread-risk={}",
                self.calibration_inputs.len(),
                self.spread_risk_inputs.len()
            )));
        }
        let mut seen = std::collections::BTreeSet::new();
        for (calibration, risk) in self.calibration_inputs.iter().zip(&self.spread_risk_inputs) {
            let id = quote_id(&calibration.quote);
            if id != quote_id(&risk.quote) || !seen.insert(id) {
                return Err(crate::Error::Validation(format!(
                    "hazard replay quote ID mismatch or duplicate: {id}"
                )));
            }
            if calibration.pillar_date != risk.pillar_date
                || calibration.pillar_time.total_cmp(&risk.pillar_time) != Ordering::Equal
            {
                return Err(crate::Error::Validation(format!(
                    "hazard replay pillar mismatch for '{id}'"
                )));
            }
            for field in ["entity", "convention", "pillar", "recovery_rate"] {
                let original = calibration.quote.get(field);
                if original.is_none_or(serde_json::Value::is_null)
                    || original != risk.quote.get(field)
                {
                    return Err(crate::Error::Validation(format!(
                        "hazard replay contract mismatch or missing {field} for '{id}'"
                    )));
                }
            }
        }
        if !self.hazard_params.is_object() || !self.calibration_config.is_object() {
            return Err(crate::Error::Validation(
                "hazard replay requires parameter and policy objects".into(),
            ));
        }
        if let HazardCalibrationOrigin::Fit(outcome) = &self.execution {
            outcome.validate(seen.into_iter())?;
        }
        Ok(())
    }
}

fn validate_inputs(
    inputs: &[HazardCalibrationInput],
    input_kind: &str,
    require_par_spread: bool,
) -> crate::Result<()> {
    if inputs.is_empty() {
        return Err(crate::Error::Validation(format!(
            "hazard {input_kind} replay inputs must not be empty"
        )));
    }
    for (index, input) in inputs.iter().enumerate() {
        if !input.pillar_time.is_finite() || input.pillar_time <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "hazard {input_kind} replay pillar time at index {index} must be finite and positive"
            )));
        }
        let id = quote_id(&input.quote);
        if id.trim().is_empty() {
            return Err(crate::Error::Validation(format!(
                "hazard {input_kind} replay quote at index {index} must have a nonempty ID"
            )));
        }
        let quote_type = input
            .quote
            .get("type")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if !matches!(
            quote_type,
            "cds_par_spread" | "cds_quoted_spread" | "cds_upfront"
        ) {
            return Err(crate::Error::Validation(format!(
                "hazard {input_kind} replay quote '{id}' has unsupported type '{quote_type}'"
            )));
        }
        if require_par_spread && quote_type != "cds_par_spread" {
            return Err(crate::Error::Validation(format!(
                "hazard spread-risk replay quote '{id}' must be a par-spread (cds_par_spread) quote"
            )));
        }
    }
    for pair in inputs.windows(2) {
        if pair[1].pillar_time <= pair[0].pillar_time || pair[1].pillar_date <= pair[0].pillar_date
        {
            return Err(crate::Error::Validation(format!(
                "hazard {input_kind} replay pillar times must be strictly increasing"
            )));
        }
    }
    Ok(())
}

fn quote_id(quote: &serde_json::Value) -> &str {
    quote
        .get("id")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::{HazardCalibrationInput, HazardCalibrationOrigin, HazardCalibrationRecipe};

    fn input(id: &str, pillar_date: &str, pillar_time: f64) -> HazardCalibrationInput {
        HazardCalibrationInput {
            quote: serde_json::json!({"id": id, "type": "cds_par_spread", "entity":"ACME", "convention":{"currency":"USD","doc_clause":"isda_na"}, "recovery_rate":0.4, "spread_bp":120.0, "pillar":{"date":pillar_date}}),
            pillar_date: crate::dates::parse_iso_date(pillar_date).expect("valid pillar date"),
            pillar_time,
        }
    }

    #[test]
    fn spread_risk_quote_must_reference_the_same_cds_contract() {
        let source = input("ACME", "2030-03-20", 5.0);
        let mut longer = input("ACME", "2035-03-20", 10.0);
        let recipe = |risk| {
            HazardCalibrationRecipe::new(
                HazardCalibrationOrigin::Benchmark,
                serde_json::json!({"curve_id":"ACME-HZD"}),
                vec![source.clone()],
                vec![risk],
                serde_json::json!({}),
            )
        };
        assert!(recipe(source.clone()).is_ok());
        assert!(recipe(longer.clone()).is_err());
        longer.pillar_date = source.pillar_date;
        longer.pillar_time = source.pillar_time;
        assert!(recipe(longer).is_err());
        for (field, value) in [
            ("entity", serde_json::json!("OTHER")),
            ("recovery_rate", serde_json::json!(0.2)),
            (
                "convention",
                serde_json::json!({"currency":"EUR","doc_clause":"isda_na"}),
            ),
        ] {
            let mut risk = source.clone();
            risk.quote[field] = value;
            assert!(recipe(risk).is_err());
        }
    }

    #[test]
    fn hazard_calibration_recipe_rejects_reordering() {
        let one_year = input("CDS-1Y", "2026-03-20", 1.0);
        let five_year = input("CDS-5Y", "2030-03-20", 5.0);
        for mut inputs in [
            vec![one_year.clone(), five_year.clone()],
            vec![five_year.clone(), one_year.clone()],
        ] {
            let original = inputs.clone();
            inputs.reverse();
            assert!(
                HazardCalibrationRecipe::new(
                    HazardCalibrationOrigin::Benchmark,
                    serde_json::json!({"curve_id": "ACME-HZD"}),
                    original,
                    inputs,
                    serde_json::json!({"fail_on_bad_fit": true}),
                )
                .is_err()
            );
        }
        assert!(
            HazardCalibrationRecipe::new(
                HazardCalibrationOrigin::Benchmark,
                serde_json::json!({"curve_id": "ACME-HZD"}),
                vec![five_year.clone(), one_year.clone()],
                vec![five_year, one_year],
                serde_json::json!({"fail_on_bad_fit": true}),
            )
            .is_err()
        );
    }

    #[test]
    fn hazard_calibration_recipe_accepts_strictly_ordered_atomic_inputs() {
        let recipe: HazardCalibrationRecipe = serde_json::from_value(serde_json::json!({
            "execution": "benchmark",
            "hazard_params": {"curve_id": "ACME-HZD"},
            "calibration_inputs": [
                {
                    "quote": {"id": "CDS-1Y-A", "type": "cds_par_spread", "entity":"ACME", "convention":{"currency":"USD","doc_clause":"isda_na"}, "recovery_rate":0.4, "spread_bp":120.0, "pillar":{"date":"2026-03-20"}},
                    "pillar_date": "2026-03-20",
                    "pillar_time": 1.0
                },
                {
                    "quote": {"id": "CDS-5Y", "type": "cds_par_spread", "entity":"ACME", "convention":{"currency":"USD","doc_clause":"isda_na"}, "recovery_rate":0.4, "spread_bp":120.0, "pillar":{"date":"2030-03-20"}},
                    "pillar_date": "2030-03-20",
                    "pillar_time": 5.0
                }
            ],
            "spread_risk_inputs": [
                {
                    "quote": {"id": "CDS-1Y-A", "type": "cds_par_spread", "entity":"ACME", "convention":{"currency":"USD","doc_clause":"isda_na"}, "recovery_rate":0.4, "spread_bp":120.0, "pillar":{"date":"2026-03-20"}},
                    "pillar_date": "2026-03-20",
                    "pillar_time": 1.0
                },
                {
                    "quote": {"id": "CDS-5Y", "type": "cds_par_spread", "entity":"ACME", "convention":{"currency":"USD","doc_clause":"isda_na"}, "recovery_rate":0.4, "spread_bp":120.0, "pillar":{"date":"2030-03-20"}},
                    "pillar_date": "2030-03-20",
                    "pillar_time": 5.0
                }
            ],
            "calibration_config": {"fail_on_bad_fit": true}
        }))
        .expect("new atomic recipe shape should deserialize");

        let serialized = serde_json::to_value(recipe).expect("recipe should serialize");
        let calibration_ids: Vec<_> = serialized["calibration_inputs"]
            .as_array()
            .expect("calibration inputs")
            .iter()
            .map(|input| input["quote"]["id"].as_str().expect("quote id"))
            .collect();
        assert_eq!(calibration_ids, ["CDS-1Y-A", "CDS-5Y"]);

        let risk_ids: Vec<_> = serialized["spread_risk_inputs"]
            .as_array()
            .expect("spread risk inputs")
            .iter()
            .map(|input| input["quote"]["id"].as_str().expect("quote id"))
            .collect();
        assert_eq!(risk_ids, ["CDS-1Y-A", "CDS-5Y"]);
    }

    #[test]
    fn hazard_calibration_recipe_rejects_obsolete_quote_array() {
        let obsolete = serde_json::json!({
            "execution": "benchmark",
            "hazard_params": {"curve_id": "ACME-HZD"},
            "cds_quotes": [{"id": "CDS-5Y", "type": "cds_par_spread"}],
            "calibration_config": {"fail_on_bad_fit": true}
        });

        assert!(
            serde_json::from_value::<HazardCalibrationRecipe>(obsolete).is_err(),
            "legacy cds_quotes recipes must be rejected"
        );
    }

    #[test]
    fn hazard_calibration_recipe_rejects_mismatched_quote_ids() {
        let malformed = serde_json::json!({
            "execution": "benchmark",
            "hazard_params": {"curve_id": "ACME-HZD"},
            "calibration_inputs": [{
                "quote": {
                    "id": "CDS-5Y",
                    "type": "cds_par_spread",
                    "pillar": {"date": "2030-03-20"}
                },
                "pillar_date": "2030-03-20",
                "pillar_time": 5.0
            }],
            "spread_risk_inputs": [{
                "quote": {
                    "id": "CDS-5Y-RISK",
                    "type": "cds_par_spread",
                    "pillar": {"date": "2030-03-20"}
                },
                "pillar_date": "2030-03-20",
                "pillar_time": 5.0
            }],
            "calibration_config": {"fail_on_bad_fit": true}
        });

        assert!(
            serde_json::from_value::<HazardCalibrationRecipe>(malformed).is_err(),
            "serialized recipes must reject mismatched quote IDs"
        );
    }

    #[test]
    fn hazard_calibration_recipe_requires_par_risk_for_fixed_coupon_quotes() {
        let par = input("CDS-5Y", "2030-03-20", 5.0);
        let mut quoted = par.clone();
        quoted.quote["type"] = "cds_quoted_spread".into();
        quoted.quote["coupon_bp"] = 100.0.into();
        let mut upfront = quoted.clone();
        upfront.quote["type"] = "cds_upfront".into();
        upfront
            .quote
            .as_object_mut()
            .expect("quote")
            .remove("spread_bp");
        upfront.quote["upfront_basis"] = "clean".into();
        upfront.quote["upfront_fraction"] = 0.009.into();
        for (source, is_upfront) in [(quoted, false), (upfront, true)] {
            let recipe = |risk: &HazardCalibrationInput| {
                serde_json::from_value::<HazardCalibrationRecipe>(serde_json::json!({
                        "execution": "benchmark",
                "hazard_params": {"curve_id": "ACME-HZD"},
                        "calibration_inputs": [source],
                        "spread_risk_inputs": [risk],
                        "calibration_config": {"fail_on_bad_fit": true}
                    }))
            };
            let valid = recipe(&par).expect("fixed coupon source and par risk");
            assert_eq!(valid.calibration_inputs()[0], source);
            assert_eq!(valid.has_upfront_quotes(), is_upfront);
            let error = recipe(&source).expect_err("fixed coupon risk");
            assert!(error.to_string().contains("must be a par-spread"));
        }
    }
}
