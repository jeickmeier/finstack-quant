//! Typed outcome of a scenario application and its JSON envelope.

use super::application::ApplicationReport;
use finstack_quant_core::contract::{ContractError, ValidationReport};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::json_loader::{
    InstrumentEnvelope, instrument_envelopes,
};

/// JSON envelope returned after applying a scenario to market data and,
/// optionally, a financial model. Load a persisted envelope with
/// [`ApplicationResult::from_json`] to validate the nested model.
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplicationEnvelope {
    /// Mutated market context.
    pub market: serde_json::Value,
    /// Mutated financial model in declaration order, when a model was supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<FinancialModelSpec>,
    /// Mutated instruments in input order, encoded as canonical envelopes.
    /// Absent when no inventory was supplied; an empty inventory stays empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instruments: Option<Vec<InstrumentEnvelope>>,
    /// Canonical application counters, change manifest, warnings and policy stamp.
    pub report: ApplicationReport,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ApplicationEnvelopeWire<'a> {
    market: serde_json::Value,
    // Leave the original bytes available to the strict model loader.
    #[serde(borrow)]
    model: Option<&'a serde_json::value::RawValue>,
    instruments: Option<Vec<InstrumentEnvelope>>,
    report: ApplicationReport,
}

fn decode_application_model(
    model: Option<&serde_json::value::RawValue>,
) -> Result<Option<FinancialModelSpec>, ContractError> {
    model
        .map(|model| FinancialModelSpec::from_json(model.get()))
        .transpose()
}

impl<'de> serde::Deserialize<'de> for ApplicationEnvelope {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire: ApplicationEnvelopeWire<'_> = serde::Deserialize::deserialize(deserializer)?;
        let model = decode_application_model(wire.model).map_err(serde::de::Error::custom)?;
        Ok(Self {
            market: wire.market,
            model,
            instruments: wire.instruments,
            report: wire.report,
        })
    }
}

/// Owned, typed outcome of applying a scenario to its input contexts.
///
/// This result holds live instrument objects, including custom implementations.
/// Use [`ApplicationEnvelope`] to serialize a result whose instruments support
/// canonical encoding.
pub struct ApplicationResult {
    /// Mutated market context.
    pub market: MarketContext,
    /// Validated financial model, if supplied with the scenario.
    pub model: Option<FinancialModelSpec>,
    /// Mutated instrument inventory in input order, if supplied.
    pub instruments: Option<Vec<Box<dyn Instrument>>>,
    /// Application counters, changes, warnings, and policy stamp.
    pub report: ApplicationReport,
}

/// Failure reconstructing runtime state from an application envelope.
#[derive(Debug, thiserror::Error)]
pub enum ApplicationEnvelopeError {
    /// The envelope or its market context failed to decode.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// An instrument envelope could not be materialized.
    #[error(transparent)]
    Instrument(#[from] finstack_quant_core::Error),
    /// The statement model failed strict contract validation.
    #[error(transparent)]
    Model(#[from] ContractError),
}

impl ApplicationEnvelope {
    /// Build an envelope from a report and mutated contexts.
    ///
    /// # Errors
    ///
    /// Returns a serialization error if the market cannot be encoded as JSON
    /// or an instrument does not support canonical serialization.
    ///
    /// # Arguments
    ///
    /// * `report` - Application report whose counters, warnings, and change
    ///   manifest are copied into the envelope.
    /// * `market` - Mutated market context.
    /// * `model` - Optional mutated statement model when present.
    /// * `instruments` - Optional mutated inventory in input order. Every
    ///   instrument must support its canonical JSON serializer; unsupported
    ///   custom instruments return a serialization error.
    pub fn from_contexts(
        report: ApplicationReport,
        market: &MarketContext,
        model: Option<&FinancialModelSpec>,
        instruments: Option<&[Box<dyn Instrument>]>,
    ) -> serde_json::Result<Self> {
        Ok(Self {
            market: serde_json::to_value(market)?,
            model: model.cloned(),
            instruments: instruments.map(instrument_envelopes).transpose()?,
            report,
        })
    }
}

impl ApplicationResult {
    /// Load the market, validated model, and inventory from scenario result JSON.
    ///
    /// An omitted inventory stays absent, and an explicitly empty inventory
    /// stays present. Instruments and model nodes retain their original order.
    ///
    /// # Arguments
    ///
    /// * `json` - Canonical scenario application envelope, with optional model
    ///   and instrument inventory objects and the resulting market and report.
    ///
    /// # Errors
    ///
    /// Returns [`ApplicationEnvelopeError`] when the envelope or market is
    /// malformed, exceeds contract load limits, contains duplicate JSON object
    /// keys, an instrument cannot be materialized, or the model fails strict
    /// contract validation.
    pub fn from_json(json: &str) -> Result<Self, ApplicationEnvelopeError> {
        let limits = finstack_quant_core::contract::LoadLimits::default();
        finstack_quant_core::contract::check_json_collections(
            json.as_bytes(),
            &limits,
            &[("/instruments", "artifacts", limits.max_artifacts)],
        )
        .map_err(|error| {
            // The envelope preflight stops at the first duplicate. A finding
            // inside the model belongs to its contract, with a model-relative
            // pointer just like a finding from decode_application_model.
            if let ContractError::Report(report) = &error
                && let [finding] = report.get_diagnostics()
                && let Some(pointer) = finding
                    .pointer
                    .as_deref()
                    .and_then(|p| p.strip_prefix("/model/"))
            {
                let mut model = ValidationReport::new(&limits);
                model.push(finding.clone().with_pointer(format!("/{pointer}")));
                return ApplicationEnvelopeError::Model(model.into_error());
            }
            ApplicationEnvelopeError::Json(<serde_json::Error as serde::de::Error>::custom(error))
        })?;
        let wire: ApplicationEnvelopeWire<'_> = serde_json::from_str(json)?;
        let model = decode_application_model(wire.model)?;
        let instruments = wire
            .instruments
            .map(|items| {
                items
                    .into_iter()
                    .map(InstrumentEnvelope::into_boxed)
                    .collect::<finstack_quant_core::Result<Vec<_>>>()
            })
            .transpose()?;
        let market = serde_json::from_value(wire.market)?;
        Ok(Self {
            market,
            model,
            instruments,
            report: wire.report,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn application_envelope_preserves_inventory_presence() {
        for inventory in [None, Some(&[][..])] {
            let report = ApplicationReport {
                operations_applied: 0,
                user_operations: 0,
                expanded_operations: 0,
                changes: Default::default(),
                applied_shocks: vec![],
                warnings: vec![],
                meta: None,
                time_roll: None,
            };
            let envelope =
                ApplicationEnvelope::from_contexts(report, &MarketContext::new(), None, inventory)
                    .expect("serializable context");
            let json = serde_json::to_string(&envelope).expect("serializable envelope");
            let state = ApplicationResult::from_json(&json).expect("valid context");
            assert_eq!(
                state.instruments.as_ref().map(Vec::len),
                inventory.map(<[_]>::len)
            );
            assert!(state.model.is_none());
        }
    }

    #[test]
    fn application_envelope_preserves_the_statement_contract_error() {
        let report = ApplicationReport {
            operations_applied: 0,
            user_operations: 0,
            expanded_operations: 0,
            changes: Default::default(),
            applied_shocks: vec![],
            warnings: vec![],
            meta: None,
            time_roll: None,
        };
        let envelope =
            ApplicationEnvelope::from_contexts(report, &MarketContext::new(), None, None)
                .expect("serializable context");
        let mut document = serde_json::to_value(envelope).expect("serializable envelope");
        document["model"] = serde_json::json!({});
        let json = document.to_string();

        assert!(matches!(
            ApplicationResult::from_json(&json),
            Err(ApplicationEnvelopeError::Model(ContractError::Report(report)))
                if report.get_diagnostics().iter().any(|diagnostic| {
                    diagnostic.code == "contract/version-missing"
                        && diagnostic.pointer.as_deref() == Some("/schema_version")
                })
        ));
        let error = serde_json::from_str::<ApplicationEnvelope>(&json)
            .expect_err("the envelope decoder also validates its model");
        assert!(
            error.to_string().contains("missing contract version"),
            "{error}"
        );
    }

    #[test]
    fn duplicate_json_keys_are_rejected_by_application_result_from_json() {
        let report_json = serde_json::to_string(&ApplicationReport {
            operations_applied: 0,
            user_operations: 0,
            expanded_operations: 0,
            changes: Default::default(),
            applied_shocks: vec![],
            warnings: vec![],
            meta: None,
            time_roll: None,
        })
        .expect("serializable report");
        let duplicate_model_id = format!(
            r#"{{"market":{{}},"model":{{"id":"one","id":"two"}},"report":{report_json}}}"#
        );
        assert!(matches!(
            ApplicationResult::from_json(&duplicate_model_id),
            Err(ApplicationEnvelopeError::Model(ContractError::Report(report)))
                if report.get_diagnostics().iter().any(|finding| {
                    finding.code == "contract/parse-error" && finding.pointer.as_deref() == Some("/id")
                })
        ));
        for json in [
            format!(r#"{{"market":{{}},"market":{{}},"report":{report_json}}}"#),
            format!(r#"{{"market":{{"prices":{{"SPY":1,"SPY":2}}}},"report":{report_json}}}"#),
        ] {
            let Err(err) = ApplicationResult::from_json(&json) else {
                panic!("duplicate JSON keys must be rejected: {json}");
            };
            assert!(
                matches!(err, ApplicationEnvelopeError::Json(_))
                    && err.to_string().contains("duplicate"),
                "{err}"
            );
        }
    }
}
