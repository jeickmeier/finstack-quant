//! Checked application snapshots and elective, same-build replay.

use crate::report::application::ApplicationReport;
use crate::{Error, ScenarioOptions, ScenarioSpec};
use finstack_quant_core::canonical::{CANONICAL_VERSION, content_hash};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::contract::{ContractError, LoadLimits, ValidationReport};
use finstack_quant_core::dates::{Date, available_calendars, calendar_by_id_strict};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::wire::{DateWire, SchemaVersion};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::json_loader::{
    InstrumentEnvelope, instrument_envelopes,
};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

pub(super) fn invalid(error: impl std::fmt::Display) -> Error {
    Error::Validation(format!("scenario application: {error}"))
}

pub(super) fn replay_error(error: impl std::fmt::Display) -> Error {
    Error::Replay(error.to_string())
}

// Omission and an empty array carry different commitments. A JSON null is
// neither and must not disappear when the checked artifact is reserialized.
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

/// Versioned snapshot admitted by the same bounded loader as
/// [`ApplicationResult::from_json`]. Executable inputs are optional.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct ApplicationEnvelope(pub(super) Snapshot);

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline, rename = "ApplicationEnvelope")]
pub(super) struct Snapshot {
    schema_version: SchemaVersion,
    #[schemars(extend("const" = "c2"))]
    pub(super) canonical_version: String,
    #[serde(deserialize_with = "ScenarioSpec::in_document")]
    pub(super) scenario: ScenarioSpec,
    pub(super) specification_id: String,
    pub(super) requested_as_of: DateWire,
    pub(super) effective_as_of: DateWire,
    pub(super) market: MarketContextState,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "FinancialModelSpec")]
    pub(super) model: Option<FinancialModelSpec>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Vec<InstrumentEnvelope>")]
    pub(super) instruments: Option<Vec<InstrumentEnvelope>>,
    #[serde(deserialize_with = "ApplicationReport::in_document")]
    pub(super) report: ApplicationReport,
    pub(super) application_id: String,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "String")]
    pub(super) replay_id: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "ReplayInputs")]
    pub(super) replay: Option<ReplayInputs>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ReplayGuarantee {
    /// Exact c2 financial output on this target and immutable build, excluding evaluation timing.
    SameBuildExactC2,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReplayInputs {
    guarantee: ReplayGuarantee,
    pub(super) package_version: String,
    pub(super) target: String,
    pub(super) provider: String,
    calendar_editions: Vec<String>,
    pub(super) options: ScenarioOptions,
    pub(super) config: FinstackConfig,
    pub(super) market: MarketContextState,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "FinancialModelSpec")]
    pub(super) model: Option<FinancialModelSpec>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Vec<InstrumentEnvelope>")]
    pub(super) instruments: Option<Vec<InstrumentEnvelope>>,
}

// Object key order is intentionally absent from c2. Carry execution order
// separately, including that of the financial model's ordered node map.
pub(super) fn declaration_order(model: &Option<FinancialModelSpec>) -> Vec<&str> {
    model
        .iter()
        .flat_map(FinancialModelSpec::node_ids)
        .collect()
}

fn target() -> String {
    format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS)
}

// Calendar dependencies can be implicit in instrument schedules, linked
// calibration conventions and joint calendars. The immutable build binds the
// rule implementations. Pin the edition of every registered component so
// replay cannot silently miss a dependency hidden behind a product owner.
fn calendar_editions() -> crate::Result<Vec<String>> {
    available_calendars()
        .iter()
        .map(|id| {
            let metadata = calendar_by_id_strict(id)?
                .metadata()
                .ok_or_else(|| replay_error(format!("missing calendar edition for {id}")))?;
            Ok(content_hash(&metadata)?)
        })
        .collect()
}

pub(super) const PROVIDER: &str = "finstack_quant.default_recalibration/1";

impl ReplayInputs {
    pub(crate) fn capture(
        options: &ScenarioOptions,
        config: &FinstackConfig,
        market: &mut MarketContext,
        model: Option<&FinancialModelSpec>,
        inventory: Option<&[Box<dyn Instrument>]>,
    ) -> crate::Result<Option<Self>> {
        let Some(build) = &options.replay_build_id else {
            return Ok(None);
        };
        if build.trim().is_empty() || build != build.trim() {
            return Err(replay_error(
                "expected an exact immutable producing build ID",
            ));
        }
        let state = MarketContextState::try_from(&*market).map_err(replay_error)?;
        // Execute on the captured quotes so a concurrent provider revision
        // can never separate the actual inputs from the archived ones.
        *market = MarketContext::try_from(state.clone()).map_err(replay_error)?;
        Ok(Some(Self {
            guarantee: ReplayGuarantee::SameBuildExactC2,
            package_version: env!("CARGO_PKG_VERSION").to_owned(),
            target: target(),
            provider: PROVIDER.to_owned(),
            calendar_editions: calendar_editions().map_err(replay_error)?,
            options: options.clone(),
            config: config.clone(),
            market: state,
            model: model.cloned(),
            instruments: inventory
                .map(instrument_envelopes)
                .transpose()
                .map_err(replay_error)?,
        }))
    }
}

impl ScenarioSpec {
    /// Versioned c2 identity of the validated instructions, independent of any market.
    ///
    /// # Errors
    ///
    /// Returns a validation or encoding error for inadmissible instructions.
    pub fn specification_id(&self) -> crate::Result<String> {
        self.validate()?;
        Ok(content_hash(&("finstack_quant.scenario/1", self))?)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Admission {
    Publication,
    Restoration,
}

impl Snapshot {
    // Compatible local editions permit owner checks on captured inputs.
    // Exact replay separately requires the archive's build attestation.
    pub(super) fn matches_runtime(&self, inputs: &ReplayInputs) -> crate::Result<bool> {
        Ok(inputs.package_version == env!("CARGO_PKG_VERSION")
            && self.report.meta.as_ref() == Some(&finstack_quant_core::config::results_meta())
            && inputs.target == target()
            && inputs.provider == PROVIDER
            && inputs.calendar_editions == calendar_editions().map_err(replay_error)?)
    }

    pub(super) fn replay_identity(&self) -> crate::Result<Option<String>> {
        self.replay
            .as_ref()
            .map(|inputs| {
                Ok(content_hash(&(
                    "finstack_quant.scenario_replay/1",
                    &self.specification_id,
                    self.requested_as_of,
                    self.effective_as_of,
                    inputs,
                    declaration_order(&inputs.model),
                ))?)
            })
            .transpose()
    }

    pub(super) fn application_identity(&self, report: &ApplicationReport) -> crate::Result<String> {
        Ok(content_hash(&(
            "finstack_quant.scenario_application/1",
            &self.specification_id,
            self.requested_as_of,
            self.effective_as_of,
            &self.market,
            &self.model,
            declaration_order(&self.model),
            &self.instruments,
            report,
        ))?)
    }

    fn financial_identity(&self) -> crate::Result<String> {
        if self.report.statements.is_none() {
            return Ok(self.application_id.clone());
        }
        let mut financial = self.report.clone();
        if let Some(statement) = &mut financial.statements {
            statement.result.meta.eval_time_ms = None;
        }
        self.application_identity(&financial)
    }
}

impl<'de> Deserialize<'de> for ApplicationEnvelope {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let json = Box::<RawValue>::deserialize(deserializer)?;
        ApplicationResult::from_json(json.get())
            .map(|result| result.envelope)
            .map_err(serde::de::Error::custom)
    }
}

/// Owned result of the checked, serializable [`crate::apply_scenario`] route.
/// Public fields are working copies. The admitted snapshot stays immutable.
pub struct ApplicationResult {
    /// Resulting market context.
    pub market: MarketContext,
    /// Validated financial model, if supplied.
    pub model: Option<FinancialModelSpec>,
    /// Applied instrument inventory in input order, if supplied.
    pub instruments: Option<Vec<Box<dyn Instrument>>>,
    /// Application counters, changes, warnings, and policy stamp.
    pub report: ApplicationReport,
    envelope: ApplicationEnvelope,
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
    /// The snapshot or its executable input manifest failed verification.
    #[error(transparent)]
    Evidence(#[from] Error),
}

fn json_error(error: impl std::fmt::Display) -> ApplicationEnvelopeError {
    ApplicationEnvelopeError::Json(<serde_json::Error as serde::de::Error>::custom(error))
}

#[derive(Deserialize)]
struct ModelBytes<'a> {
    #[serde(borrow)]
    model: Option<&'a RawValue>,
    #[serde(borrow)]
    replay: Option<&'a RawValue>,
}

pub(super) fn inventory(
    instruments: Option<Vec<InstrumentEnvelope>>,
) -> finstack_quant_core::Result<Option<Vec<Box<dyn Instrument>>>> {
    instruments
        .map(|items| {
            items
                .into_iter()
                .map(InstrumentEnvelope::into_boxed)
                .collect()
        })
        .transpose()
}

impl ApplicationResult {
    pub(crate) fn admit(
        scenario: &ScenarioSpec,
        as_of: Date,
        market: MarketContext,
        model: Option<FinancialModelSpec>,
        instruments: Option<Vec<Box<dyn Instrument>>>,
        report: ApplicationReport,
        mut replay: Option<ReplayInputs>,
    ) -> crate::Result<Self> {
        // The Statements owner materializes inferred units during admission.
        // Hash those admitted inputs even for a market-only scenario.
        let mut model = model;
        if let Some(model) = &mut model {
            model.validate_semantics()?;
        }
        if let Some(model) = replay.as_mut().and_then(|inputs| inputs.model.as_mut()) {
            model.validate_semantics().map_err(replay_error)?;
        }
        let mut snapshot = Snapshot {
            schema_version: SchemaVersion::CURRENT,
            canonical_version: CANONICAL_VERSION.to_owned(),
            scenario: scenario.clone(),
            specification_id: scenario.specification_id()?,
            requested_as_of: DateWire(as_of),
            effective_as_of: DateWire(report.effective_as_of(as_of)),
            market: MarketContextState::try_from(&market)?,
            model,
            instruments: instruments
                .as_deref()
                .map(instrument_envelopes)
                .transpose()
                .map_err(invalid)?,
            report,
            application_id: String::new(),
            replay_id: None,
            replay,
        };
        snapshot.application_id = snapshot.application_identity(&snapshot.report)?;
        snapshot.replay_id = snapshot.replay_identity()?;
        // Publish only what the bounded reader can independently admit.
        let json = serde_json::to_string(&snapshot).map_err(invalid)?;
        Self::decode(&json, Admission::Publication).map_err(|err| match err {
            ApplicationEnvelopeError::Evidence(error) => error,
            other => invalid(other),
        })
    }

    /// Return the immutable snapshot admitted at execution or restoration.
    /// Edits to public working copies are not applied scenario results.
    pub fn to_envelope(&self) -> &ApplicationEnvelope {
        &self.envelope
    }

    /// Replay with the captured opening inputs and require the same financial result.
    ///
    /// The comparison requires exact c2 equality on the producing target and
    /// build. Evaluation timing is retained in each snapshot but is not part of
    /// the financial comparison. A digest does not authenticate a caller's ID.
    ///
    /// # Arguments
    ///
    /// * `build_id` - Current immutable deployment identity from an independent
    ///   trusted archive. It must identify the executable, dependency versions,
    ///   enabled features, execution settings and data editions. A mutable
    ///   release label or an ID copied from this snapshot is insufficient.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Replay`] when evidence is missing, mismatched, cannot
    /// execute, or does not reproduce the admitted financial result.
    pub fn replay(&self, build_id: &str) -> crate::Result<Self> {
        let saved = &self.envelope.0;
        let inputs = saved
            .replay
            .as_ref()
            .ok_or_else(|| replay_error("opening inputs not captured"))?;
        if inputs.options.replay_build_id.as_deref() != Some(build_id)
            || !saved.matches_runtime(inputs)?
        {
            return Err(replay_error(
                "build, execution metadata, target, provider or calendar edition differs",
            ));
        }
        let result = crate::apply_scenario(
            &saved.scenario,
            MarketContext::try_from(inputs.market.clone()).map_err(replay_error)?,
            saved.requested_as_of.0,
            inputs.model.clone(),
            inventory(inputs.instruments.clone()).map_err(replay_error)?,
            Some(inputs.config.clone()),
            Some(inputs.options.clone()),
        )
        .map_err(replay_error)?;
        let rerun = &result.envelope.0;
        if saved.replay_id != rerun.replay_id
            || saved.financial_identity()? != rerun.financial_identity()?
        {
            return Err(replay_error(
                "replayed evidence differs from the applied snapshot",
            ));
        }
        Ok(result)
    }

    /// Load the market, validated model, and inventory from scenario result JSON.
    /// An omitted inventory stays absent and an empty inventory stays present.
    /// Restoration rechecks measured carry against captured opening inputs
    /// when local runtime editions match. Historical or uncaptured snapshots
    /// retain structural checks. Only [`Self::replay`] checks a supplied build ID.
    ///
    /// # Arguments
    ///
    /// * `json` - Versioned application envelope, including the admitted report
    ///   and optional executable manifest.
    ///
    /// # Errors
    ///
    /// Returns [`ApplicationEnvelopeError`] on excess resource use, duplicate
    /// fields, inadmissible states, inconsistent reports or mismatched identities.
    pub fn from_json(json: &str) -> Result<Self, ApplicationEnvelopeError> {
        let restored = Self::decode(json, Admission::Restoration)?;
        // The local producer already has the evaluator output. Only a
        // restored result needs an independent owner evaluation.
        if let Some(statement) = &restored.report.statements {
            let model = restored
                .model
                .as_ref()
                .ok_or_else(|| invalid("missing statement model"))?;
            statement.verify_evaluation(
                model,
                &restored.market,
                restored.envelope.0.effective_as_of.0,
            )?;
        }
        Ok(restored)
    }

    fn decode(json: &str, admission: Admission) -> Result<Self, ApplicationEnvelopeError> {
        let limits = LoadLimits::default();
        finstack_quant_core::contract::check_json_collections(
            json.as_bytes(),
            &limits,
            &[
                ("/instruments", "artifacts", limits.max_artifacts),
                ("/replay/instruments", "artifacts", limits.max_artifacts),
                ("/scenario/operations", "operations", limits.max_artifacts),
                ("/report/actions", "actions", limits.max_artifacts),
                (
                    "/report/applied_shocks",
                    "applied shocks",
                    limits.max_artifacts,
                ),
                (
                    "/report/hierarchy_selections",
                    "hierarchy selections",
                    limits.max_artifacts,
                ),
                (
                    "/report/statements/actions",
                    "statement actions",
                    limits.max_artifacts,
                ),
                (
                    "/replay/options/statements/bindings",
                    "statement bindings",
                    limits.max_artifacts,
                ),
                (
                    "/report/time_roll/coverage/rows",
                    "carry rows",
                    limits.max_artifacts,
                ),
            ],
        )
        .map_err(|error| {
            if let ContractError::Report(report) = &error
                && let [finding] = report.get_diagnostics()
                && let Some(pointer) = finding.pointer.as_deref().and_then(|p| {
                    p.strip_prefix("/model/")
                        .or_else(|| p.strip_prefix("/replay/model/"))
                })
            {
                let mut model = ValidationReport::new(&limits);
                model.push(finding.clone().with_pointer(format!("/{pointer}")));
                return ApplicationEnvelopeError::Model(model.into_error());
            }
            json_error(error)
        })?;
        let raw: ModelBytes<'_> = serde_json::from_str(json)?;
        let model = raw
            .model
            .map(|m| FinancialModelSpec::from_json(m.get()))
            .transpose()?;
        let opening = raw
            .replay
            .map(|r| serde_json::from_str::<ModelBytes<'_>>(r.get()))
            .transpose()?
            .and_then(|r| r.model)
            .map(|m| FinancialModelSpec::from_json(m.get()))
            .transpose()?;
        let mut snapshot: Snapshot = serde_json::from_str(json).map_err(|error| {
            if let Some(replay) = raw.replay
                && let Err(cause) = serde_json::from_str::<ReplayInputs>(replay.get())
            {
                return ApplicationEnvelopeError::Evidence(replay_error(cause));
            }
            ApplicationEnvelopeError::Json(error)
        })?;
        snapshot.model = model;
        if let Some(inputs) = &mut snapshot.replay {
            inputs.model = opening;
        }
        let market = MarketContext::try_from(snapshot.market.clone()).map_err(json_error)?;
        let instruments = inventory(snapshot.instruments.clone())?;
        snapshot.verify(
            &market,
            instruments.as_deref().unwrap_or_default(),
            admission,
        )?;
        if let Some(roll) = &snapshot.report.time_roll
            && matches!(
                roll.coverage.status,
                crate::CarryStatus::Complete | crate::CarryStatus::Incomplete
            )
        {
            let slots = instruments
                .as_ref()
                .ok_or_else(|| invalid("missing measured inventory"))?;
            if slots.len() != roll.coverage.requested
                || slots
                    .iter()
                    .zip(&roll.coverage.rows)
                    .any(|(instrument, row)| {
                        row.instrument_id != instrument.id() || row.position.is_some()
                    })
            {
                return Err(invalid("mismatched carry inventory").into());
            }
        }
        Ok(Self {
            market,
            model: snapshot.model.clone(),
            instruments,
            report: snapshot.report.clone(),
            envelope: ApplicationEnvelope(snapshot),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn applied(inventory: Option<Vec<Box<dyn Instrument>>>) -> ApplicationResult {
        crate::apply_scenario(
            &crate::compose_scenarios("identity", Vec::new()).expect("named reference"),
            MarketContext::new(),
            time::macros::date!(2025 - 01 - 01),
            None,
            inventory,
            None,
            None,
        )
        .expect("valid identity application")
    }

    #[test]
    fn application_envelope_preserves_inventory_presence() {
        for (inventory, expected_length) in [(None, None), (Some(Vec::new()), Some(0))] {
            let result = applied(inventory);
            let envelope = result.to_envelope();
            let json = serde_json::to_string(envelope).expect("serializable envelope");
            let state = ApplicationResult::from_json(&json).expect("valid context");
            assert_eq!(state.instruments.as_ref().map(Vec::len), expected_length);
            assert!(state.model.is_none());
            let mut null_inventory = serde_json::to_value(envelope).expect("archive");
            null_inventory["instruments"] = serde_json::Value::Null;
            assert!(ApplicationResult::from_json(&null_inventory.to_string()).is_err());
        }
    }

    #[test]
    fn application_envelope_preserves_the_statement_contract_error() {
        let result = applied(None);
        let envelope = result.to_envelope();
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
        let report_json =
            serde_json::to_string(&applied(None).report).expect("serializable report");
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

    #[test]
    fn hierarchy_replay_rejects_changes_outside_the_selected_family() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;

        let case: serde_json::Value =
            serde_json::from_str(include_str!("../../../tests/data/hierarchy_overlap.json"))
                .unwrap();
        let scenario = ScenarioSpec::from_json(&case["scenario"].to_string()).unwrap();
        let base = time::macros::date!(2025 - 01 - 15);
        let mut market = MarketContext::new()
            .insert(DiscountCurve::flat("A", base, 0.04, DayCount::Act365F).unwrap())
            .unwrap()
            .insert(DiscountCurve::flat("B", base, 0.04, DayCount::Act365F).unwrap())
            .unwrap();
        market.set_hierarchy(serde_json::from_value(case["hierarchy"].clone()).unwrap());
        let applied = crate::apply_scenario(
            &scenario,
            market,
            base,
            None,
            None,
            None,
            Some(ScenarioOptions {
                replay_build_id: Some("release-a".into()),
                ..Default::default()
            }),
        )
        .expect("capture typed selections");
        let replayed = applied
            .replay("release-a")
            .expect("replay ordered selection");
        // Offline factors and absolute error budget in hierarchy_overlap.json.
        let factor_a = "0.9559974818330999".parse::<f64>().unwrap();
        for result in [&applied, &replayed] {
            assert_eq!(
                serde_json::to_value(&result.report.hierarchy_selections).unwrap(),
                case["selections"]
            );
            assert!(
                (result.market.get_discount("A").unwrap().df(1.0).unwrap() - factor_a).abs()
                    < 1e-14
            );
            assert!(
                (result.market.get_discount("B").unwrap().df(1.0).unwrap() - 0.958390465520947)
                    .abs()
                    < 1e-14
            );
        }
        // Only change the unrelated volatility association. All discount
        // selections, action counts and both archive digests remain valid.
        let mut altered = case["hierarchy"].clone();
        altered["roots"][0]["node"]["children"][0]["node"]["targets"][1]["id"] =
            serde_json::json!("OTHER");
        let mut archive = applied.to_envelope().0.clone();
        archive.replay.as_mut().unwrap().market.hierarchy =
            Some(serde_json::from_value(altered).unwrap());
        archive.replay_id = archive.replay_identity().unwrap();
        let invalid = serde_json::to_string(&archive).unwrap();
        assert!(matches!(
            ApplicationResult::from_json(&invalid),
            Err(ApplicationEnvelopeError::Evidence(Error::Replay(reason)))
                if reason.contains("hierarchy changed")
        ));
    }

    #[test]
    fn application_envelope_replays_only_verified_inputs_on_the_producing_build() {
        use finstack_quant_core::{
            currency::Currency, market_data::scalars::MarketScalar, money::Money,
        };

        let scenario = ScenarioSpec::from_json(
            r#"{"id":"replay","operations":[{"kind":"equity_price_pct","ids":["SPX"],"pct":10.0}]}"#,
        ).expect("valid scenario");
        // shasum -a 256 of ASCII finstack-canon/c2, NUL and the following literal bytes:
        // ["finstack_quant.scenario/1",{"description":null,"id":"replay","name":null,"operations":[{"ids":["SPX"],"kind":"equity_price_pct","pct":10.0}],"priority":0,"resolution_mode":"most_specific_wins"}]
        assert_eq!(
            scenario.specification_id().expect("identity"),
            "sha256:5893189ed7a449a2ba2fa319fc5233816bb1e77ed94c0959165e47485be3df41",
        );
        let market = MarketContext::new().insert_price(
            "SPX",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        );
        let applied = crate::apply_scenario(
            &scenario,
            market,
            time::macros::date!(2025 - 01 - 15),
            None,
            None,
            None,
            Some(ScenarioOptions {
                replay_build_id: Some("release-a".into()),
                ..Default::default()
            }),
        )
        .expect("apply and capture");
        let envelope = applied.to_envelope();
        let json = serde_json::to_string(envelope).expect("archive");
        let restored = ApplicationResult::from_json(&json).expect("restore");
        assert!(matches!(
            restored.replay("release-b"),
            Err(Error::Replay(_))
        ));
        let replayed = restored.replay("release-a").expect("verified replay");
        // SCENARIOS-017 independent example. USD 100 increased by 10% is exactly USD 110.
        for result in [&applied, &restored, &replayed] {
            assert_eq!(
                result.market.get_price("SPX").expect("quote").get_price(),
                Some(Money::from((110_i64, Currency::USD))),
            );
        }
        for (pointer, replacement) in [
            ("/schema_version", serde_json::json!(2)),
            ("/canonical_version", serde_json::json!("c1")),
            ("/scenario/operations/0/pct", serde_json::json!(12.0)),
            ("/effective_as_of", serde_json::json!("2025-01-16")),
            ("/report/changed_actions", serde_json::json!(0)),
            ("/market/prices/SPX/price/amount", serde_json::json!("111")),
            (
                "/replay/market/prices/SPX/price/amount",
                serde_json::json!("101"),
            ),
            ("/replay/provider", serde_json::json!("unregistered")),
        ] {
            let mut changed = serde_json::to_value(envelope).expect("archive");
            *changed.pointer_mut(pointer).expect("existing field") = replacement;
            assert!(
                ApplicationResult::from_json(&changed.to_string()).is_err(),
                "{pointer}"
            );
        }
        // A snapshot from a different calendar registry remains inspectable.
        // Recomputing the digest must not authorize execution.
        let mut stale = envelope.0.clone();
        let editions = &mut stale.replay.as_mut().unwrap().calendar_editions;
        assert_eq!(editions.len(), available_calendars().len());
        editions.pop().expect("registry component");
        stale.replay_id = stale.replay_identity().unwrap();
        let changed = ApplicationResult::from_json(&serde_json::to_string(&stale).unwrap())
            .expect("inspect historical registry");
        assert!(matches!(
            changed.replay("release-a"),
            Err(Error::Replay(reason)) if reason.contains("calendar edition")
        ));
        let mut missing_authority = serde_json::to_value(envelope).expect("archive");
        assert_eq!(
            missing_authority["replay"]["guarantee"],
            "same_build_exact_c2"
        );
        missing_authority["replay"]
            .as_object_mut()
            .expect("manifest")
            .remove("provider");
        assert!(matches!(
            ApplicationResult::from_json(&missing_authority.to_string()),
            Err(ApplicationEnvelopeError::Evidence(Error::Replay(_)))
        ));
        let mut unstamped = envelope.0.clone();
        unstamped.report.meta = None;
        unstamped.application_id = unstamped
            .application_identity(&unstamped.report)
            .expect("digest");
        let altered = serde_json::to_string(&unstamped).expect("archive");
        assert!(matches!(ApplicationResult::from_json(&altered),
            Err(ApplicationEnvelopeError::Evidence(Error::Validation(reason))) if reason.contains("metadata")));
        let mut forgery = envelope.0.clone();
        forgery.report.changes.market_targets.clear();
        forgery.application_id = forgery
            .application_identity(&forgery.report)
            .expect("digest");
        let altered = serde_json::to_string(&forgery).expect("archive");
        assert!(ApplicationResult::from_json(&altered).is_err());
        let mut missing = serde_json::to_value(envelope).expect("archive");
        missing.as_object_mut().expect("object").remove("replay");
        assert!(matches!(
            ApplicationResult::from_json(&missing.to_string()),
            Err(ApplicationEnvelopeError::Evidence(Error::Replay(_)))
        ));
    }

    #[test]
    fn application_envelope_differentiates_executable_inputs_from_authored_instructions() {
        use finstack_quant_core::{
            currency::Currency, market_data::scalars::MarketScalar, money::Money,
        };
        let mut identities = Vec::new();
        // Two different opening quotes from the SCENARIOS-017 example.
        for (opening, expected) in [(100_i64, 110_i64), (110_i64, 121_i64)] {
            let scenario = ScenarioSpec::from_json(
                r#"{"operations":[{"pct":10.0,"ids":["SPX"],"kind":"equity_price_pct"}],"id":"replay"}"#,
            ).expect("valid reordered fields");
            assert_eq!(
                scenario.specification_id().expect("identity"),
                "sha256:5893189ed7a449a2ba2fa319fc5233816bb1e77ed94c0959165e47485be3df41"
            );
            let market = MarketContext::new().insert_price(
                "SPX",
                MarketScalar::price(Money::from((opening, Currency::USD))),
            );
            let applied = crate::apply_scenario(
                &scenario,
                market,
                time::macros::date!(2025 - 01 - 15),
                None,
                None,
                None,
                Some(ScenarioOptions {
                    replay_build_id: Some("release-a".into()),
                    ..Default::default()
                }),
            )
            .expect("apply and capture");
            let snapshot = &applied.to_envelope().0;
            identities.push((
                snapshot.replay_id.clone().expect("input identity"),
                snapshot.application_id.clone(),
            ));
            assert_eq!(
                applied
                    .replay("release-a")
                    .expect("replay")
                    .market
                    .get_price("SPX")
                    .expect("quote")
                    .get_price(),
                Some(Money::from((expected, Currency::USD)))
            );
        }
        assert_ne!(identities[0].0, identities[1].0);
        assert_ne!(identities[0].1, identities[1].1);
    }

    #[test]
    fn application_envelope_checks_override_occurrences_against_held_definitions() {
        use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
        let spec = ScenarioSpec::from_json(
            r#"{"id":"bond","operations":[{"kind":"instrument_price_pct_by_type","instrument_types":["bond"],"pct":-5.0}]}"#,
        ).expect("bond selection");
        let applied = crate::apply_scenario(
            &spec,
            MarketContext::new(),
            time::macros::date!(2025 - 01 - 15),
            None,
            Some(vec![Box::new(Bond::example().expect("bond"))]),
            None,
            Some(ScenarioOptions {
                replay_build_id: Some("release-a".into()),
                ..Default::default()
            }),
        )
        .expect("capture");
        let replayed = applied.replay("release-a").expect("verified input replay");
        let instrument = &replayed.instruments.as_ref().expect("inventory")[0];
        // An absolute -5 percent on the untouched price override sets -0.05 in decimal units.
        assert_eq!(
            instrument
                .get_scenario_pricing_overrides()
                .expect("overrides")
                .scenario_price_shock_decimal,
            Some(-0.05)
        );
        // A valid content digest cannot substitute for checking held paths.
        let mut archive = applied.to_envelope().0.clone();
        let crate::AppliedShockTarget::Instruments { overrides, .. } =
            &mut archive.report.applied_shocks[0].applies_to
        else {
            panic!("instrument delivery required");
        };
        overrides[0].leg_path.push("missing".to_owned());
        archive.application_id = archive
            .application_identity(&archive.report)
            .expect("digest");
        let json = serde_json::to_string(&archive).expect("archive");
        assert!(matches!(
            ApplicationResult::from_json(&json),
            Err(ApplicationEnvelopeError::Evidence(_))
        ));
    }

    #[test]
    fn application_envelope_without_opening_inputs_is_inspectable_only() {
        let saved = applied(None);
        assert!(matches!(saved.replay("release-a"), Err(Error::Replay(_))));
        let json = serde_json::to_string(saved.to_envelope()).expect("archive");
        let restored = ApplicationResult::from_json(&json).expect("inspect");
        assert!(matches!(
            restored.replay("release-a"),
            Err(Error::Replay(_))
        ));
        assert_eq!(restored.report.user_operations, 0);
    }
    #[test]
    fn external_statement_restore_verifies_actuals_derived_values_and_completed_checks() {
        use finstack_quant_statements::{
            checks::CheckOutcome,
            evaluator::CellSource,
            types::{AmountOrScalar, NodeSpec, NodeType},
        };
        use indexmap::IndexMap;
        let plan = finstack_quant_core::dates::build_periods("2025Q1..Q2", Some("2025Q1"))
            .expect("timeline");
        let q1 = plan[0].get_id();
        let q2 = plan[1].get_id();
        let mut model = FinancialModelSpec::new("sales", plan);
        model.nodes.insert(
            "Sales".into(),
            NodeSpec::new("Sales", NodeType::Value)
                .with_values(IndexMap::from([(q1, 100.0.into()), (q2, 200.0.into())])),
        );
        model.nodes.insert(
            "Reported".into(),
            NodeSpec::new("Reported", NodeType::Calculated).with_formula("Sales"),
        );
        let spec = ScenarioSpec {
            id: "sales".into(),
            operations: vec![crate::OperationSpec::StmtForecastPercent {
                node_id: "Sales".into(),
                pct: -10.0,
            }],
            ..Default::default()
        };
        let applied=crate::apply_scenario(&spec,MarketContext::new(),time::macros::date!(2025-04-25),Some(model),None,None,
            Some(ScenarioOptions {
                statements:Some(crate::StatementConfig {
                    checks:Some(serde_json::from_str(r#"{"name":"coverage","builtin_checks":[{"type":"non_finite","nodes":"all"}]}"#).expect("checks")),
                    ..crate::StatementConfig::full_snapshot()
                }),
                ..Default::default()
            })
        ).expect("apply");
        let json = serde_json::to_string(applied.to_envelope()).expect("archive");
        let restored = ApplicationResult::from_json(&json).expect("admit original evidence");
        // Q1 is actual, Q2 is 90% of 200. The identity formula selects Sales.
        for observed in [&applied, &restored] {
            let result = &observed
                .report
                .statements
                .as_ref()
                .expect("evaluated")
                .result;
            assert_eq!(result.get("Sales", &q1), Some(100.0));
            assert_eq!(result.get("Sales", &q2), Some(180.0));
            assert_eq!(result.get("Reported", &q2), Some(180.0));
            assert_eq!(
                result.cells["Reported"][&q2].source,
                Some(CellSource::Formula)
            );
            let checks = result.check_report.as_ref().expect("completed checks");
            assert_eq!(checks.outcome, CheckOutcome::Pass);
            assert_eq!(checks.results[0].evaluated, 4);
        }
        // Keep every original identifier and input, and recompute the
        // outer digest using the production owner after each substitution.
        for change in ["actual", "formula", "checks"] {
            let mut archive = applied.to_envelope().0.clone();
            let result = &mut archive
                .report
                .statements
                .as_mut()
                .expect("evaluation")
                .result;
            match change {
                "actual" => result.cells["Sales"][&q1].value = Some(AmountOrScalar::Scalar(999.0)),
                "formula" => {
                    result.cells["Reported"][&q2].value = Some(AmountOrScalar::Scalar(999.0))
                }
                _ => result.check_report.as_mut().expect("checks").results[0].evaluated = 3,
            }
            archive.application_id = archive
                .application_identity(&archive.report)
                .expect("digest");
            let altered = serde_json::to_string(&archive).expect("tampered archive");
            assert!(
                matches!(ApplicationResult::from_json(&altered),
                    Err(ApplicationEnvelopeError::Evidence(Error::Validation(reason))) if reason.contains("Statement evaluation disagrees")
                ),
                "accepted substituted {change}"
            );
        }
    }
}
