# COVENANTS-12: Report semantics, metadata and canonical JSON boundaries

**Decision status:** Accepted 2026-11-17 for self-describing reports, factual provenance and checked canonical restoration.

**Implementation status:** Implemented and reconciled on 2026-12-28. Self-describing reports with test date, scope, actual/projected status, effective terms and threshold source, typed values, explicit outcomes, cure state, factual provenance, resolved forecast configuration/sampling metadata, exact canonical JSON preservation, and semantic restoration validation are implemented and reconciled.

**Validation status:** Verified against the reconciled Rust, WASM, and Python suites recorded in the [covenants inventory](README.md#implementation-evidence). All covenant follow-up items for this record are closed.

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. See the [scope inventory and coverage ledger](README.md).

## Accepted decision

1. Record the exact covenant label, test date, scope, actual or projected classification, effective terms and their source, and explicit assessment outcome. Carry typed values, units and applicable absolute and relative headroom. Report cure state independently of the assessment outcome. [Effective terms](02-effective-terms.md) · [Assessment outcomes](03-comparison-and-headroom.md) · [Cure history](05-breach-and-cure.md).
2. Preserve available source or run identity and the precision or rounding actually applied. Record the forecast method and applicable reference date, volatility basis, seed, path and sampling-unit counts, and standard error. Leave unknown facts unrecorded and preserve historical provenance on restoration. [Core metadata contract](../core-numerics/rounding-and-config.md#accepted-decision-explicit-rounding-config-local-tolerances-and-producer-metadata).
3. Check report and forecast consistency before canonicalization. Reject incompatible status and value combinations, misaligned data, probabilities outside `[0,1]` and invalid standard errors. Validate the recorded result without re-running the financial assessment. Reuse [core canonical JSON](../core-numerics/numeric-wire-and-canonical.md), preserve exact Decimal amounts and retain semantic order in arrays.

## Observed result construction and interpretation

Point-in-time evaluations return an insertion-ordered `IndexMap<String, CovenantReport>` keyed by exact `Covenant::label`. Each self-describing `CovenantReport` carries `covenant_id`, `covenant_type`, `as_of`, `scope`, explicit `outcome` (`CovenantOutcome`), optional `is_actual`, `actual_value`, `threshold`, `threshold_source`, `headroom` (relative), `headroom_raw` (absolute), `headroom_overflow`, `indeterminate_reason`, `missing_metric`, `cure_status` (`ReportCureStatus`), `applied_rounding`, `source_id`, `meta` (`Option<ResultsMeta>`), and `details`. Unknown producer metadata remains `None` and is preserved verbatim on round-trip rather than fabricated from defaults. `CovenantReport::passed()` returns `Some(true)` for `Passed`, `Some(false)` for `Breached`, and `None` for all indeterminate or unassessed outcomes.

`CovenantForecast` carries `covenant_id`, `covenant_description`, `effective_descriptions`, `comparator`, `resolved_config` (`CovenantForecastConfig`), optional `sampling_meta` (`MonteCarloSamplingMeta { executed_paths, independent_samples, antithetic }`), strictly increasing `test_dates`, aligned per-date columns (`outcomes`, `projected_values`, `thresholds`, `threshold_sources`, `headroom`, `headroom_raw`, `headroom_overflow`, `indeterminate_reasons`, `missing_metrics`, `breach_probability`, `breach_probability_stderr`, `sampling_endpoint_flags`), `first_breach_date`, and separate relative and absolute minimum-headroom summaries.

## Observed JSON processing stages

All covenant wire types deserialize with `#[serde(deny_unknown_fields)]` through shared strict JSON admission in `src/wire.rs` (built on `finstack_quant_core::contract::{LoadLimits, parse_json_value}`), rejecting duplicate keys, invalid types, and non-finite numbers. `ThresholdSchedule` additionally enforces checked unique-date construction.

`from_json` / `to_json` invoke semantic restoration validation without re-running the financial assessment:

- `CovenantReport::validate()` checks non-blank identifiers, finite numeric fields, `actual_value`/`threshold` domain matching, `applied_rounding` validity before checking `headroom_raw` against `rounding.apply(threshold)`, `headroom_overflow` presence rules (`RelativeOnly` retains `headroom_raw` and omits `headroom`; `AbsoluteAndRelative` omits both), `cure_status` date ordering, and outcome-specific field presence/omission invariants.
- `CovenantForecast::validate()` checks column alignment against `test_dates`, strictly increasing dates on or after `reference_date`, `projected_values`/`thresholds` domain matching, `headroom_overflow` presence rules, finite `[0, 1]` `breach_probability` with non-negative `breach_probability_stderr` (absent when probability is `None`), outcome-specific field presence/omission parity with `CovenantReport`, and paired min-headroom summary fields.
- `CovenantBreach::validate()` checks identifiers, numeric finiteness, `applied_rounding`, `CureRule` and `CureRecord` invariants (including `CureBasis::NumericalRecovery` domain/rounding/bound checks), single-target `instrument_id` consistency, non-decreasing `consequence_applications` dates, `applied_date <= cured_date`, and contractual prefix order.

Core `to_canonical_bytes` sorts object keys recursively, preserves semantic array order, preserves exact `Decimal` amounts, and omits insignificant whitespace. `HashMapMetricSource::from_json` shares the same strict duplicate-key-rejecting admission path, rejecting blank keys, non-objects, booleans, and non-finite numbers.

## Rationale, alternatives

Shared Rust validators across host bindings ensure deterministic admission and reject internally inconsistent results before publication or restoration. Keeping missing, indeterminate, and unassessed outcomes distinct preserves [ADR 0009](../conventions/0009-missing-and-invalid-data.md), and preserving `meta: None` avoids fabricating provenance that the caller never supplied.

Owning [reports](../../../../finstack-quant/covenants/src/report.rs), [schema registry](../../../../finstack-quant/covenants/src/schema.rs), [forecast contracts](../../../../finstack-quant/covenants/src/forward/types.rs), [strict wire helpers](../../../../finstack-quant/covenants/src/wire.rs), [consequence/breach validation](../../../../finstack-quant/covenants/src/engine/consequences.rs), and [core canonical serializer](../../../../finstack-quant/core/src/canonical/digest.rs) / [metadata](../../../../finstack-quant/core/src/config.rs). Evidence includes [serialization tests](../../../../finstack-quant/covenants/tests/covenants/serialization.rs) (canonical key order, exact `Decimal` preservation, strict restoration, and cross-field rejection across `CovenantReport`, `CovenantForecast`, and `CovenantBreach`), [contract qualification tests](../../../../finstack-quant/covenants/tests/covenants/contract_qualification.rs) (rounded scalar reports, Arrow table export, and cure/target validation), and [schema contract tests](../../../../finstack-quant/covenants/tests/covenants/schema_contract.rs).

## Follow-up tracking

Closed on 2026-12-28 after implementation, cross-host reconciliation, and verification. See the [covenants inventory](README.md#implementation-evidence) for verified suites and the [coverage ledger](coverage.json) for current source fingerprints.
