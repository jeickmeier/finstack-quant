# FACTOR-019: Credit artifact semantic boundary, provenance, and schemas

**Decision status:** Accepted 2026-11-17 for financial state authority, semantic checks, and replay provenance. [ADR 0047](../../architecture/0047-credit-factor-wire-and-validation-contract.md) owns the accepted wire and loader boundary.

**Implementation status:** The owning model validates the current financial state and replays calibrated evidence. Structural decoding remains available through `CreditModelData`.

**Validation status:** See the [2027-01-01 qualification results and limits](verification.md#verification-and-limits).

**Audit date:** 2026-11-05. **Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision

1. Use the calibrated issuer table as the authoritative source of issuer rows and derive the matching view from it. Use stored covariance for systematic risk and validated issuer residual variance for residual risk. Reject contradictory state at financial handoff. [Covariance authority](credit-covariance.md) · [Forecast horizon](credit-horizons.md).
2. Validate the current state before financial use and after relevant mutation under ADR 0047. Check the calibration window and anchor, ordered factor axes, issuer tags and loadings, operative folds, residual state, and any supplied histories. Apply the relevant checks before matching, decomposition, and forecasting. [Bucket folds](credit-buckets.md) · [Snapshot basis](credit-snapshots.md).
3. Preserve effective calibration settings, method version, and immutable identities for input data and the observation calendar so replay can resolve the same inputs and choices. Verify deterministic schema and canonical bytes separately from independent replay and financial qualification. [Replay evidence guidance](../../project/0048-reference-provenance-and-version-pinning.md).

## Current implementation and evidence

Under the approved [ADR 0047 amendment](../../architecture/0047-credit-factor-wire-and-validation-contract.md),
[owning model construction](../../../../finstack-quant/factor/src/credit/hierarchy/model.rs)
checks financial state even inside another payload. Mutable access clears
cached validation. [Calibration](../../../../finstack-quant/factor/src/credit/calibration/assemble.rs)
derives matching from the authoritative issuer rows. Contradictory copies
fail validation. A `calibrated_v1` source embeds effective settings and
decimal inputs. The `input_id` hashes both, while `calendar_id` hashes the
frequency, calendar, observation cut and exact dates. Restoration or
mutation requires replay of calibration evidence, including any retained
histories. A supplied model cannot claim calibrated diagnostics.

The [canonical artifact](../../../../finstack-quant/factor/tests/data/canonical/credit_factor_model.json)
and [digest](../../../../finstack-quant/factor/tests/data/canonical/credit_factor_model.sha256)
record the approved wire update with explicit choices, annual horizon,
ordered credit spread covariance coordinates and strict coverage.
The [annual variance evidence](credit-variance.md) records the subsequent
three one-step numerical corrections and verifies the resulting digest.
A forecast preserves its own year fraction on extraction and restoration.
The [forecast controls](../../../../finstack-quant/factor/src/credit/forecast.rs)
reject a relabelled quarterly covariance even when both sides of the
requested basis declare the same incorrect coordinate. The [schema](../../../../finstack-quant/factor/tests/factor/schema_contract.rs)
and [canonical tests](../../../../finstack-quant/factor/tests/factor/canonical_contract.rs)
control structure and bytes. [Tamper cases](../../../../finstack-quant/factor/src/credit/hierarchy/tests.rs)
exercise altered identities, financial state, histories and folds.

The [cross-host reference](../../../../goldens/data/models/README.md#credit_factorjson--independent-replay-of-a-calibrated-credit-artifact)
uses NumPy least squares on the 23 original monthly changes for six issuers.
Its [fixed controls](../../../../goldens/data/models/credit_factor.json)
cover 18 loadings, nine anchor levels and the 9 × 9 quarterly covariance.
The [Rust](../../../../goldens/rust/tests/factor/credit_levels.rs),
[Python](../../../../goldens/python/test_factor.py) and
[WASM](../../../../goldens/wasm/factor.test.mjs) suites also challenge replay
with a finite edited history. The [sovereign study](sovereign-study.md#method-provenance-and-controls)
records separate R estimates and held-out evidence. Its retrospective
monthly panel limits inference about other populations.

## Historical audit

The following observations and test results describe earlier revisions
through December 2026. The current implementation and qualification status
appear above and in the [factor inventory](README.md).

**Historical implementation status:** Implemented; compared with the code on 2026-12-27. Every way to obtain a model checks the wire marker and the financial state, and the four consumers check the current state again before use. Rust rejects a matching view that disagrees with the issuer table instead of deriving one from it.

**Historical validation status:** Tests in the factor crate reject malformed markers, unknown root fields, edited state after loading and missing calibration evidence. Independent replay across hosts still requires qualification.

### Observed choice and rationale

Accepted [ADR 0047](../../architecture/0047-credit-factor-wire-and-validation-contract.md) requires the exact namespaced v1 wire marker and explicit semantic validation. The code goes further than the structural decoding that ADR describes. `CreditFactorModel` has its own `Deserialize`, which decodes the data, checks the marker and calls `CreditFactorModel::validate()`, also for a model nested in an attribution payload. `CreditFactorModel::try_from`, `Serialize` and `to_json` call it too. The result is reused until a mutable borrow discards it. Snapshot decomposition, forecasts, attribution and the portfolio credit volatility report call `validate()` on the current state before they use it.

### Input domain and conventions

The credit root is closed and requires typed `schema=finstack_quant.credit_factor_model/1`, identified by `CreditFactorModelSchema::CURRENT`; missing, malformed and unsupported markers fail during deserialization, without a first-error-ordering promise. No `schema_version` alias is retained. `CreditCalibrationDiagnostics` is explicitly open: unknown keys are accepted and discarded, while known fields retain their requiredness and meaning. In particular, `fold_ups` is computational state; a diagnostic addition that changes computation requires a coordinated semantic contract change. Model metadata includes dates/window, policy, generic series identity, hierarchy, frequency, panel space, weighting, config, issuer rows, anchor, correlation, vol state, optional histories and diagnostics.

### Algorithm stages

1. Check the calibration window (ordered and ending at `as_of`), the generic factor's name and series, and the finite generic anchor. The configured factors may hold the generic factor under one identity at most. Level anchors, when present, need one entry per hierarchy level with finite values and bucket paths of the right depth.
2. Check each `diagnostics.fold_ups` record: the level exists, the issuer and level appear once, the reason is not blank, the issuer is in the table, and the original bucket and its parent match that issuer's tags.
3. Reject duplicate or invalid hierarchy keys (including built-in/custom collisions) and issuer rows that are repeated, unsorted or blank. For each row require valid tags, finite loadings that agree with its folds, an anchor value at every level that is not folded when the model has level anchors, and a finite residual and duration (positive duration under DTS weighting). A supplied BucketOnly row needs loadings of exactly 1, or 0 at a folded level, and a supplied row cannot claim a fit.
4. Check static-correlation unique axes, square finite shape, diagonal within 1e-9 of 1 and off-diagonals within 1+1e-10. Its factor order must equal the covariance's, and each entry must be within 1e-9 of the correlation that the covariance implies.
5. Validate the embedded FactorModelConfig. Require the matching view to hold the model's own issuer rows and hierarchy on an annual horizon, each issuer variance to equal the one implied by its row, and each factor variance to equal the covariance diagonal.
6. Check factor histories, when present: finite values, equal lengths, the declared factors, and increasing dates inside the calibration window that end at `as_of`.
7. For a restored or edited calibrated model, replay the recorded panel with the recorded settings and compare every estimate. A fresh calibration skips the replay.
8. Calibration builds sorted issuer rows and generic-first/lexical factor order, stores panel-space histories, and forms mode counts, all-member bucket counts, folds, taxonomy, and a generic-fit R² histogram. Negative/>1 R² is clamped into [0,1] for the histogram, while raw quality remains in rows.
9. Schema registration exposes calibration/config/credit artifacts and risk/decomposition contracts, all in the `factor_model` domain. Credit examples run the actual calibrator, then iterate canonical serialization/reload up to eight times until JSON bytes reach a floating-point fixed point; failure errors.

### Selection and controls

`CreditFactorModel::from_json` uses the checked `Deserialize`. (The resource-limited `from_slice_strict` loader was removed 2026-12-10: no host or consumer called it.) `CreditModelData`, the plain data behind the model, serializes unchecked; it becomes a model only through `CreditFactorModel::try_from`. The factor crate owns the checked-in schemas in `finstack-quant/factor/schemas/factor_model/1/`, published under the `factor_model/1` URI that ADR 0047 fixes. Authorized development changes replace v1 in place and propagate to all in-workspace consumers and generated artifacts; no compatibility branch is retained. No schema regeneration occurred in this audit.

### Limitations, failures, and fallbacks

A supplied model has no panel to replay, so only its internal consistency is checked. It may also leave out the level anchors, the generic factor or both; without level anchors, the carry split gives every level zero, and the generic and residual parts hold the whole credit total. A calibrated model must match its replay, including its anchors and factors. Replay on the host that loads the model shows that the artifact matches its own inputs and settings; it is not an independent check of the method. Unknown diagnostic keys are discarded during typed decoding. Schema shape and canonical hashes do not prove model correctness.

### Alternatives and tradeoffs

Making the model immutable would remove the need to check again after an edit. Keeping the issuer rows a second time in the matching view lets the generic configuration stand alone, at the price of the equality check in stage 5.

### Implementation and evidence

- [src/credit/hierarchy/](../../../../finstack-quant/factor/src/credit/hierarchy/mod.rs) — inspected implementation.
- [src/envelope.rs](../../../../finstack-quant/factor/src/envelope.rs) — inspected implementation.
- [src/schema.rs](../../../../finstack-quant/factor/src/schema.rs) — inspected implementation.
- [src/credit/calibration/assemble.rs](../../../../finstack-quant/factor/src/credit/calibration/assemble.rs) — inspected implementation.
- [src/credit/calibration/calibrator.rs](../../../../finstack-quant/factor/src/credit/calibration/calibrator.rs) — inspected implementation.

[src/credit/hierarchy/tests.rs](../../../../finstack-quant/factor/src/credit/hierarchy/tests.rs) locates strict/from_json validation, wrong-marker/unknown-root rejection during decoding, open diagnostics, factor-universe checks, BucketOnly conventions, edits after loading (including a false fold record) and missing calibration evidence. [tests/factor/schema_contract.rs](../../../../finstack-quant/factor/tests/factor/schema_contract.rs) and [tests/factor/canonical_contract.rs](../../../../finstack-quant/factor/tests/factor/canonical_contract.rs) locate schema parity and exact-byte/hash fixtures. Generated examples and same-source golden artifacts are contract evidence; they are not independent financial validation.
