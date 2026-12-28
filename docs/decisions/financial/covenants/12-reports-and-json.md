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

Point-in-time results are an insertion-ordered `IndexMap` keyed by exact instance label. Each report includes a static type description, optional ID, pass flag, optional actual/threshold/headroom/detail, and `ResultsMeta`. Inactive/waived/descriptive passes have no numeric assessment; invalid ratios fail with absent actual/headroom. A numeric failure can carry `In cure period` from prior history; the invalid-ratio detail overwrites that text when present. Cure state is not an independent report field. A single report carries no evaluation date; dated wrappers add `as_of`.

`CovenantReport::passed/failed` creates metadata from `FinstackConfig::default()`, not from the supplied metric producer or an effective calculation configuration. Core provides f64 mode, default rounding context, version, no timestamp/FX policy and serial status. Evaluation does not apply that rounding context to comparisons. Public report builders can attach arbitrary values and do no finite or cross-field validation. Forecast results carry no resolved configuration, volatility/seed/reference provenance or `ResultsMeta`; vector alignment and probability ranges are established by producing code, not checked on ordinary deserialization.

## Observed JSON processing stages

`CovenantSpec`, `CovenantEngine`, `CovenantReport`, `CovenantForecast`, and `FutureBreach` deserialize directly via serde (`#[serde(deny_unknown_fields)]`) and expose inherent `validate()` checks invoked by bindings on `from_json` (the former `json.rs` module and `validate_covenant_*_json` helpers were retired). `ThresholdSchedule` deserialization separately routes through its checked constructor. `CovenantReport::validate` checks non-blank identifiers and finite numeric fields; it does not re-evaluate pass/threshold/headroom consistency or invoke a JSON Schema validator.

Core `to_canonical_bytes` serializes through a checked finite-number tree, sorts object keys recursively, preserves array order and omits insignificant whitespace. Thus canonicalization preserves semantically ordered consequence/spec arrays but sorts report/map keys on the wire; typed `IndexMap` evaluation order is not promised by canonical JSON. Missing optional/default fields normalize to the serde representation. Report metadata omitted in input becomes current default metadata, including library version, so canonical output is not invariant across library-version changes for such incomplete input.

`HashMapMetricSource::from_json` parses metric maps through `finstack_quant_core::contract::{LoadLimits, parse_json_value}`, rejecting duplicate keys, non-objects, blank keys, non-numbers, and non-finite numbers. A prebuilt Rust `HashMapMetricSource` rejects non-finite values only when read. Neither tracks breaches or applies consequences.

## Rationale, alternatives

Shared Rust validation entry points align host behavior. Canonical encoding preserves deterministic structure. Explicit statuses, dated terms and factual provenance let readers interpret a stored result, and semantic checks reject internally inconsistent results. Missing and invalid outcomes remain distinct under [ADR 0009](../conventions/0009-missing-and-invalid-data.md).

Owning [reports](../../../../finstack-quant/covenants/src/report.rs), [schema registry](../../../../finstack-quant/covenants/src/schema.rs), [forecast result shapes](../../../../finstack-quant/covenants/src/forward.rs), and inspected [core canonical serializer](../../../../finstack-quant/core/src/canonical.rs) / [metadata](../../../../finstack-quant/core/src/config.rs). Inspected [serialization tests](../../../../finstack-quant/covenants/tests/covenants/serialization.rs) cover canonical key order, nullable projections, default config/metadata and unknown-field rejection; [integration tests](../../../../finstack-quant/covenants/tests/covenants/integration.rs) cover report builders without financial recomputation.

All 24 serialization tests passed against current behavior. Add restoration fixtures for invalid status and value combinations, forecast alignment and ranges, provenance preservation and exact monetary values.

## Follow-up tracking

Closed on 2026-12-28 after implementation, cross-host reconciliation, and verification. See the [covenants inventory](README.md#implementation-evidence) for verified suites and the [coverage ledger](coverage.json) for current source fingerprints.
