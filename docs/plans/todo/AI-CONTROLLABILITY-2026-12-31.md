# Library-level AI controllability

31 December 2026 · **Proposed** · Rust, Python and WASM library surfaces ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
Companion to [UI contract layer](UI-CONTRACT-LAYER-2026-12-31.md)

This plan strengthens `finstack-quant` so AI agents can control the library
reliably directly through its Rust, Python, and WASM APIs and JSON contracts.
It targets six library properties: token-efficient schema discovery,
machine-readable error self-correction, one-shot preflight and market-dependency
audits, deterministic execution budgets, compact result summaries with uniform
provenance receipts, and generated `llms.txt` documentation. It also adds JSON
twins for entry points that accept only a callback (S4).

All new names, profiles, structs, and defaults below are proposals. Existing
[accepted decisions](../../decisions/README.md) and
[workspace contracts](../../CONTRACTS.md) remain authoritative until a slice
is approved and implemented.

## Non-goals

- No MCP server, CLI binary, RPC daemon, or server-side session/object-handle
  store.
- No backward-compatibility shims, deprecated aliases, or fallback branches.
- No duplicated financial logic in Python or WASM bindings; all computation,
  validation, projection, and diagnostics stay in Rust.
- No references from `finstack-quant/`, `finstack-quant-py/`, or
  `finstack-quant-wasm/` to `docs-site/` (enforced by
  `scripts/checks/check_docs_boundary.py`).
- No silent truncation or approximation to satisfy execution budgets.

## Measured baseline and gap summary

| Area | Measured baseline | Gap blocking autonomous control |
| --- | --- | --- |
| Public surface | 17 domain crates exposed across Python and WASM; [facade-surface.json](../../../finstack-quant-wasm/facade-surface.json) has **52 namespaces**, **275 classes**, and **1,239 functions**. [parity_contract.toml](../../../finstack-quant-py/parity_contract.toml) tracks **76 namespaces**, **865** JS mappings, **583** type mappings, and **191** non-literal exclusions (181 pure-Python `reporting`, 8 Arrow, `__version__`, `revalue_affected`). | Near-complete parity exists, but high-utility discovery/preflight helpers remain Rust-only or missing. |
| Schema & type footprint | **1,087** indexed schemas across 17 crates (`513` input, `453` output, `121` component; **1,087 / 1,087** carry CI-validated `examples`), totaling **44.1 MB (~11.0M tokens)**. Median per-instrument schema is **103 KB** (`equity.schema.json`: 77 KB; `bond.schema.json`: 244 KB; `structured_credit.schema.json`: 564 KB; `instrument.schema.json`, `portfolio_spec.schema.json`, `attribution.schema.json`: **1.18–1.39 MB**). Python `.pyi` stubs total **12.6 MB** (400 files); WASM `index.d.ts` totals **1.33 MB**. | [compact.rs](../../../finstack-quant/core/src/schema/compact.rs) only truncates `description` fields to 240 Unicode scalars; it does not collapse large shared `$defs` (`DayCount` 15.7 KB, `ModelConfig` 13.2 KB, `Currency` 11.8 KB, `CFKind` 9.4 KB) or prune the 79-variant `InstrumentJson` union. No `schema.example(selector)` or `schema.search(...)` exists. |
| Schema validation pointers | [codec.mjs](../../../finstack-quant-wasm/codec/codec.mjs) narrows tagged-union failures to the selected branch path. | [validator.rs](../../../finstack-quant/core/src/schema/validator.rs) reports `/instrument` on nested tagged-union errors instead of the leaf RFC 6901 JSON Pointer. |
| Envelope versioning | [CONTRACTS.md](../../CONTRACTS.md) mixes three header conventions: `schema: "finstack_quant.<contract>/1"`, numeric `schema_version: 1`, and bare unversioned specs. | `SchemaIndex` rows do not expose the required envelope marker, forcing agents to guess headers or load full schemas. |
| Error payloads | [`core::Error`](../../../finstack-quant/core/src/error/types.rs) and [`InputError`](../../../finstack-quant/core/src/error/inputs.rs) derive `serde::Serialize` and hold structured context (`CurrencyMismatch`, `UnknownMetric`, `MetricNotApplicable`, `CalendarNotFound`, `MissingCurve`). [suggestions.rs](../../../finstack-quant/core/src/error/suggestions.rs) provides bounded Levenshtein matching. | [`core_to_py`](../../../finstack-quant-py/src/errors.rs) and [`to_js_err`](../../../finstack-quant-wasm/src/utils/error.rs) flatten almost all errors into prose strings plus 3-way `kind`. Only `CalibrationEnvelopeError` and `ContractValidationError` preserve structured fields. Curve lookups already suggest close matches, but [`PricingError::from_core`](../../../finstack-quant/valuations/core/src/pricer/errors.rs) drops them, so a pricing call never shows them. |
| Preflight & dependencies | All 77 concrete instrument classes expose `marketDependencies()` and `example()`. [`portfolio::dependencies`](../../../finstack-quant/portfolio/src/dependencies.rs) builds `DependencyIndex` internally. [`calibration::dry_run`](../../../finstack-quant/calibration/src/api/validate.rs) provides preflight validation. | [`ParsedInstrument`](../../../finstack-quant-wasm/src/api/valuations/pricing/prepared.rs) lacks `marketDependencies()` and metadata accessors. `Portfolio` exposes no dependency audit. Pricing, portfolio, and scenario calls fail on the first missing market input instead of listing every gap. |
| Callback-only APIs | [`risk_ladder`](../../../finstack-quant/valuations/src/pricer/ladder.rs), [`econ::metric_test`](../../../finstack-quant/econ/src/series/metric.rs), and [`econ::joint_metric_test`](../../../finstack-quant/econ/src/joint.rs) accept synchronous closures. | Pure-JSON callers cannot invoke single-factor risk ladders or custom-metric resampling tests without host callbacks. |
| Execution guardrails | [`LoadLimits`](../../../finstack-quant/core/src/contract/limits.rs) bounds bytes (64 MiB), nesting depth (96), positions (1M), and diagnostics (256). [`MAX_WORKSPACE_BYTES`](../../../finstack-quant/core/src/math/limits.rs) caps numerical scratch bytes (512 MB). | No unified per-call `ExecutionBudget` exists for MC paths, PDE grid nodes, reprice evaluations, or cooperative wall-clock aborts. Schema validation work is explicitly uncapped. |
| Summaries & receipts | [`content_hash`](../../../finstack-quant/core/src/canonical/digest.rs) (`c2` SHA-256) is exposed on calibration envelopes and financial model specs. [`ValuationProvenance`](../../../finstack-quant/valuations/core/src/results/provenance.rs) records model, date, dependencies, and bumps. | Large results (`ValuationResult`, `PortfolioResult`, `CashFlowSchedule`, `CalibrationResult`, `StatementResult`) lack compact summary views, and provenance/hashing is not exposed through a uniform receipt contract across domains. |

## Delivery order and architectural rules

In the [master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md),
start with S1, S2, S3 and S7a. Pair S1 with
[UI-U1b](UI-CONTRACT-LAYER-2026-12-31.md). S3 uses S2 and UI-U1a. Deliver S7a
before the [skills evaluation](AI-SKILLS-2026-12-31.md). S5 follows in Wave 2,
and S4, S6 and S7b in Wave 3.

Schema code stays in [`core/src/schema`](../../../finstack-quant/core/src/schema),
because [core remains one crate](CORE-CRATE-SPLIT-2026-12-31.md). No slice
waits for a layout decision.

| Slice | Owning crates | Depends on | Primary deliverable |
| --- | --- | --- | --- |
| **S1** | `core`, umbrella (`finstack-quant`), bindings | UI-U1b codec checks | `schema.example`/`examples`, `"skeleton"` profile with `prune_tags`, `schema.search`, `envelope_marker`, union pointer narrowing |
| **S2** | `core`, `valuations/core`, `valuations`, bindings | — | Canonical `ErrorDetails` + structured `code`/`details` on Python & WASM errors + expanded fuzzy suggestions |
| **S3** | `valuations/core`, `valuations`, `portfolio`, `scenarios`, bindings | S2, UI-U1a | `ParsedInstrument` metadata/deps, `DependencyAudit`, `Portfolio` deps, one-shot `preflight_*` entry points |
| **S4** | `valuations`, `econ`, bindings | — | `RiskLadderSpec` / `risk_ladder_from_spec` and `NamedMetric` declarative variants for `metric_test` / `joint_metric_test` |
| **S5** | `core`, `models`, `valuations/core`, `valuations`, `calibration`, `portfolio`, `scenarios`, bindings | S2 | Serializable `ExecutionBudget` with preflight work checks and cooperative abort-only limits |
| **S6** | `core`, `cashflows`, `valuations/core`, `calibration`, `statements`, `scenarios`, `portfolio`, bindings | S5 (optional receipt field) | Compact `.summary()` views and uniform `ExecutionReceipt` built on `content_hash` |
| **S7a** | umbrella (`finstack-quant`) and bindings | S1, S3 | Live `schema.conventions()` and `schema.capabilities()` |
| **S7b** | `docs-site` | S7a, ST-R5 | Generated `llms.txt` and per-domain reference pages |

Cross-cutting rules for every slice:

- **Rust single source of truth.** New wire types derive `Serialize`,
  `Deserialize`, and `schemars::JsonSchema` with `#[serde(deny_unknown_fields)]`
  on inbound structs.
- **Triplet naming.** Keep names short and aligned across Rust (`snake_case`),
  Python (`snake_case`), and WASM (`camelCase`).
- **Dependency direction.** Preserve [ARCHITECTURE.md](../../../ARCHITECTURE.md):
  `valuations` never depends on `scenarios` or `calibration`; `docs-site/`
  reads the engine and never the reverse.
- **Determinism.** Work-count and byte-cap checks must be deterministic across
  platforms and serial/parallel execution. Wall-clock aborts fail explicitly
  and never substitute partial numerical outputs.
- **Test discipline.** Follow
  [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code):
  invoke production APIs with explicit inputs and compare against fixed,
  independently justified expectations.

---

## S1 · Low-token schema views, example extraction, search, envelope markers, and pointer narrowing

**Depends on** the UI-U1b codec checks. Build the schema visitor here, once.
U1b supplies the annotations it carries.

**Owning files:**

- [finstack-quant/core/src/schema/compact.rs](../../../finstack-quant/core/src/schema/compact.rs)
- [finstack-quant/core/src/schema/registry.rs](../../../finstack-quant/core/src/schema/registry.rs)
- [finstack-quant/core/src/schema/validator.rs](../../../finstack-quant/core/src/schema/validator.rs)
- [finstack-quant/core/src/schema/mod.rs](../../../finstack-quant/core/src/schema/mod.rs)
- New: `finstack-quant/core/src/schema/skeleton.rs`
- [finstack-quant/src/schema.rs](../../../finstack-quant/src/schema.rs)
- [finstack-quant-py/src/bindings/schema.rs](../../../finstack-quant-py/src/bindings/schema.rs),
  [finstack-quant-py/src/bindings/schema_registry.rs](../../../finstack-quant-py/src/bindings/schema_registry.rs),
  and corresponding `.pyi` stubs
- [finstack-quant-wasm/src/api/schema.rs](../../../finstack-quant-wasm/src/api/schema.rs),
  [finstack-quant-wasm/exports/schema.js](../../../finstack-quant-wasm/exports/schema.js),
  [finstack-quant-wasm/exports/domainSchema.js](../../../finstack-quant-wasm/exports/domainSchema.js)

### Proposed API and contract

| Rust (`finstack_quant::schema`) | Python (`schema.*` / `<domain>.schema.*`) | WASM (`schema.*` / `<domain>.schema.*`) | Return |
| --- | --- | --- | --- |
| `example(artifact)` | `example(selector)` | `example(selector)` | First validated example payload (`examples[0]`, typically 0.5–2 KB) without returning the surrounding schema |
| `examples(artifact)` | `examples(selector)` | `examples(selector)` | All validated example payloads for the artifact |
| `render_profile(artifact, "skeleton")` / `render_skeleton(artifact, opts)` | `get(selector, profile="skeleton")` (or `skeleton(...)`; see Open Decisions) | `get(selector, "skeleton")` (or `skeleton(...)`) | Labelled authoring view stamped with `x-finstack-view: "skeleton-v1"` and `x-finstack-canonical-id` |
| `search(query, domain, kind, limit)` | `search(query, domain=None, kind=None, limit=20)` | `search(query, opts?)` | Ranked subset of `SchemaIndex` rows matching title, summary, type name, path, or domain |

1. **`"skeleton"` profile.** Built on one view pipeline in `core/src/schema`
   (`SchemaViewOptions`, `$defs` GC, and `clean_description` Rustdoc stripper).
   [STATEMENTS-LLM-WORKFLOW](STATEMENTS-LLM-WORKFLOW-AND-ROLLFORWARD-2026-12-31.md)
   `R5` later adds `omit_fields` to it:
   - Strip embedded `examples` arrays (callers retrieve them via `example()`).
   - Run `clean_description` and truncate `description` strings to concise hints
     (e.g., 120 Unicode scalars).
   - **Preserve** the semantic annotations `x-finstack-unit` and
     `x-finstack-ref` from
     [UI-U1b](UI-CONTRACT-LAYER-2026-12-31.md), so agents see the unit and the
     referenced market kind of a field in few tokens. Strip titles.
   - Collapse allowlisted large shared `$defs` enums (`Currency`, `DayCount`,
     `CFKind`, `BusinessDayConvention`, `StubKind`, and similar closed leaf
     enums) into compact semantic descriptors (type, short pattern or example
     list, and reference note).
   - Support optional `prune_tags: Option<&[&str]>` for tagged-union schemas
     (`InstrumentJson`, `portfolio_spec`, `attribution`), keeping only matching
     `oneOf`/`anyOf` branches and garbage-collecting unreferenced `$defs`.
   - **Set the size targets from a prototype.** Removing descriptions,
     examples, titles and defaults takes compact `bond.schema.json` from about
     181 KB to 47 KB, with 95 `$defs` left. Ten times smaller than the 244 KB
     file means 24 KB. Collapsing enums has not been measured, so that target is
     unproven. Measure the bond, equity and instrument schemas before fixing a
     number.
   - Reuse the `x-finstack-view` / `x-finstack-canonical-id` rejection check in
     `compact::check_source` so `ValidatorCache` can never validate against a
     skeleton view.
2. **`envelope_marker` in `SchemaIndex`.** No schema holds its marker as a
   direct `const`, so follow the reference first. In `schema_index_row`, look at
   the rendered canonical root, then at its `schema` property, then at
   `schema_version`. Resolve each `$ref` into `$defs` and read the single
   allowed value from either form in use:
   - a `oneOf` with one `const` branch, which 89 schemas use for `schema`:
     emit `{"field": "schema", "value": "<const>"}`;
   - an integer whose `minimum` and `maximum` are equal, which 8 schemas use for
     `schema_version`: emit `{"field": "schema_version", "value": <int>}`.

   When the root is a union, emit a marker only if every branch requires the
   same one. `margin.schema.json` is the one such case. Emit `null` for the
   other 989 schemas, which carry no marker. Fail generation if a marker
   property exists and does not resolve to one value.
   Keep `schema_index_version` consistent with the repo's schema-index contract.
3. **Deterministic `search`.** Score cached `SchemaIndex` rows by exact
   filename/type-name match, prefix match, token match across `title`/`summary`/
   `path`, and break ties deterministically by `(domain, path)`. Bound `limit`
   (e.g., default 20, max 100).
4. **Tagged-union pointer narrowing in Rust validation.** Mirror the branch
   matching logic in [codec.mjs](../../../finstack-quant-wasm/codec/codec.mjs)
   inside [validator.rs](../../../finstack-quant/core/src/schema/validator.rs):
   when a `oneOf`/`anyOf` union fails and the instance matches the `const` tag
   of exactly one branch, recurse into that branch's diagnostics so
   `Diagnostic.pointer` points to the exact leaf field (e.g.,
   `/instrument/spec/cashflow_spec/fixed/day_count`) instead of `/instrument`.
   Preserve root-validator evaluation semantics and update the existing
   `/instrument` assertion in
   [finstack-quant/src/schema.rs](../../../finstack-quant/src/schema.rs).

### Design invariants and pitfalls

- Keep canonical validation behavior intact. Project `"skeleton"` from
  the canonical source without mutating it. U1b owns semantic annotations.
- Keep all `schema_index_row` enrichment derived from the rendered Rust schema
  so no second metadata list can drift.
- Reject blank/oversized search queries cleanly and ensure `example()` fails
  with `ErrorKind::NotFound` if a future artifact omits examples (currently
  1,087 / 1,087 include them).

### Exit criteria

- `schema.example("bond.schema.json")` returns the validated bond JSON (~780 B)
  and round-trips cleanly through `schema.validate`.
- `skeleton` of `bond.schema.json` and `equity.schema.json`, and
  `instrument.schema.json` with `prune_tags: ["bond"]`, meet the sizes set from
  the prototype. An agent builds a valid bond from the skeleton alone.
- `ValidatorCache` rejects skeleton documents as validation roots.
- `SchemaIndex` reports 90 `schema` markers, 8 `schema_version` markers and 989
  nulls for today's 1,087 schemas, matching [CONTRACTS.md](../../CONTRACTS.md).
- Nested invalid-field test in `finstack-quant/src/schema.rs` reports the leaf
  RFC 6901 pointer.
- Python and WASM `schema` parity entries updated in `parity_contract.toml`.

---

## S2 · Structured error payloads and expanded fuzzy suggestions

**Depends on:** none.

**Owning files:**

- [finstack-quant/core/src/error/types.rs](../../../finstack-quant/core/src/error/types.rs)
- [finstack-quant/core/src/error/inputs.rs](../../../finstack-quant/core/src/error/inputs.rs)
- [finstack-quant/core/src/error/suggestions.rs](../../../finstack-quant/core/src/error/suggestions.rs)
- [finstack-quant/core/src/error/mod.rs](../../../finstack-quant/core/src/error/mod.rs)
- New: `finstack-quant/core/src/error/details.rs`
- [finstack-quant/core/src/market_data/context/getters.rs](../../../finstack-quant/core/src/market_data/context/getters.rs)
- [finstack-quant/valuations/core/src/pricer/errors.rs](../../../finstack-quant/valuations/core/src/pricer/errors.rs)
- `finstack-quant/valuations/src/pricer/` (unknown instrument type / model key)
- [finstack-quant-py/src/errors.rs](../../../finstack-quant-py/src/errors.rs)
- [finstack-quant-wasm/src/utils/error.rs](../../../finstack-quant-wasm/src/utils/error.rs)

### Proposed API and contract

Define a canonical, schema-backed `ErrorDetails` struct in
`finstack_quant_core::error::details`:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ErrorDetails {
    pub kind: ErrorKind,
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metric_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instrument_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub available: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
}
```

1. **Pure variant-based projection.** Implement `Error::code(&self) -> &'static str`
   and `Error::details(&self) -> ErrorDetails` directly by matching on `Error`
   and `InputError` variants — never by parsing error message prose. Preserve
   source chains recursively for `MetricCalculationFailed`.
   - `CurrencyMismatch { expected, actual }` → `code: "currency_mismatch"`,
     `expected`/`actual` ISO codes.
   - `UnknownMetric { metric_id, available }` → `code: "unknown_metric"`,
     `metric_id`, bounded `suggestions` (via `fuzzy_suggestions`) and capped
     `available` list.
   - `MetricNotApplicable { metric_id, instrument_type }` →
     `code: "metric_not_applicable"`, `metric_id`, `instrument_type`.
   - `CalendarNotFound { requested, suggestions }` →
     `code: "calendar_not_found"`, `missing_id`, `suggestions`.
   - `MissingCurve` / `NotFound` → `code: "missing_curve"` / `"not_found"`,
     `missing_id`, `suggestions`.
   - Reuse existing `ContractError::code()` values for persisted-contract errors.
2. **Host attachment.**
   - **WASM:** Extend `IntoJsError` in
     [error.rs](../../../finstack-quant-wasm/src/utils/error.rs) to emit
     `js_code()` and `js_details()` on every `FinstackError` (`error.code`,
     `error.details`), alongside existing `error.kind` and `error.report`.
   - **Python:** Attach `code` and `details` (`dict`) on library exceptions
     while preserving the `KeyError` / `ValueError` / `RuntimeError` contract
     verified by [test_error_kinds.py](../../../finstack-quant-py/tests/test_error_kinds.py)
     (see Open Decisions for subclass vs attribute choice).
3. **Stop pricing from losing the error.**
   [`PricingError::from_core`](../../../finstack-quant/valuations/core/src/pricer/errors.rs)
   keeps only the missing identifier. It drops the suggestions, turns a wrong
   curve type into plain text, and puts the whole message in `missing_id` for a
   lookup failure inside a metric. Converting back to `core::Error` then returns
   `NotFound` instead of `MissingCurve`, so the code would be wrong too. Keep
   the original core error inside `PricingError`, take `code` and `details` from
   it, and convert back to that same error. Keep the pricing context beside it.
4. **Expanded fuzzy suggestions.** Curve lookups already return suggestions
   through `missing_curve_with_suggestions`. Reuse
   [`fuzzy_suggestions`](../../../finstack-quant/core/src/error/suggestions.rs)
   (keeping its 1,000,000 DP-cell bound and max-3 cap) where they are missing:
   - `MarketContext` getters that return a bare `NotFound` (`get_price`,
     `get_surface`, `get_vol_cube`, `get_series`, `get_credit_index`), against
     available keys of the same kind.
   - `InstrumentType::from_str` and `ModelKey` dispatch against registered
     tags/keys.
   - Unknown-field diagnostics emitted during strict `serde(deny_unknown_fields)`
     loading where the target struct's field list is available from its schema.

### Design invariants and pitfalls

- `ErrorKind` classification stays strictly type-driven (`NotFound` /
  `Validation` / `Computation`).
- Bound `available` and `suggestions` sizes so a large `MarketContext` or
  registry cannot inflate error payloads into megabytes.
- Keep `Error::Display` messages readable and unchanged where tests check
  substrings; structured fields supplement prose rather than breaking it.

### Exit criteria

- `ErrorDetails` is registered in `core::schema::ARTIFACTS` with a validated
  example and generated TypeScript type.
- Missing curve, currency mismatch, unknown metric, inapplicable metric, unknown
  calendar, unknown instrument tag, and unknown model key all expose structured
  `code` + `details` + `suggestions` (where applicable) in Rust, Python, and WASM.
- Pricing a bond with a misspelled curve returns `missing_curve`, the identifier
  and the suggested curve on all three hosts, through both the pricing and the
  metric route. A wrong curve type keeps its identifier and both types.
- [test_error_kinds.py](../../../finstack-quant-py/tests/test_error_kinds.py)
  and WASM `error_kinds.test.mjs` pass with additional assertions for `code` and
  `details`.

---

## S3 · One-shot preflight and market-dependency audits

**Depends on** S2 and UI-U1a for diagnostics and factor inventory.

**Owning files:**

- [finstack-quant/valuations/core/src/instruments/dependencies.rs](../../../finstack-quant/valuations/core/src/instruments/dependencies.rs)
- [finstack-quant/valuations/src/pricer/json/dispatch.rs](../../../finstack-quant/valuations/src/pricer/json/dispatch.rs)
- [finstack-quant/valuations/src/pricer/catalog.rs](../../../finstack-quant/valuations/src/pricer/catalog.rs)
- [finstack-quant/portfolio/src/dependencies.rs](../../../finstack-quant/portfolio/src/dependencies.rs)
- `finstack-quant/scenarios/src/` (new preflight helper beside engine dispatch)
- [finstack-quant-py/src/bindings/valuations/](../../../finstack-quant-py/src/bindings/valuations/),
  [finstack-quant-py/src/bindings/portfolio/](../../../finstack-quant-py/src/bindings/portfolio/),
  [finstack-quant-py/src/bindings/scenarios/](../../../finstack-quant-py/src/bindings/scenarios/)
- [finstack-quant-wasm/src/api/valuations/pricing/prepared.rs](../../../finstack-quant-wasm/src/api/valuations/pricing/prepared.rs),
  `finstack-quant-wasm/src/api/portfolio/`,
  `finstack-quant-wasm/src/api/scenarios/`

### Proposed API and contract

1. **`ParsedInstrument` introspection.** Add read-only accessors matching
   concrete instrument classes:
   - `id` (getter)
   - `instrument_type` / `instrumentType` (getter returning canonical tag)
   - `default_model` / `defaultModel` (getter)
   - `market_dependencies()` / `marketDependencies()` → `MarketDependencies`
   - `applicable_metrics()` / `applicableMetrics()` → grouped metric map via
     `metrics_for_instrument(self.instrument_type)`
2. **`DependencyAudit` schema-backed report.** Add:

   ```rust
   #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
   #[serde(deny_unknown_fields)]
   pub struct MissingDependency {
       pub target: MarketDataTarget, // kind and id, extended by UI-U1a
       #[serde(default, skip_serializing_if = "Vec::is_empty")]
       pub suggestions: Vec<String>,
       #[serde(default, skip_serializing_if = "Vec::is_empty")]
       pub position_ids: Vec<String>,
   }

   #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
   #[serde(deny_unknown_fields)]
   pub struct DependencyAudit {
       pub satisfied: bool,
       pub missing: Vec<MissingDependency>,
   }
   ```

   Reuse [`MarketDataTarget`](../../../finstack-quant/core/src/market_data/bumps.rs)
   as [UI-U1a](UI-CONTRACT-LAYER-2026-12-31.md) extends it, and pair this audit
   with `MarketContext::inventory()` for read-only listing of loaded factors. Expose `check_market_dependencies(deps, market, as_of) -> DependencyAudit`
   returning **every** missing dependency in deterministic order with category-
   scoped fuzzy suggestions from `MarketContext`.
3. **`Portfolio` dependency surface.** Build on the existing
   `DependencyIndex` in
   [finstack-quant/portfolio/src/dependencies.rs](../../../finstack-quant/portfolio/src/dependencies.rs):
   - `Portfolio::market_dependencies(&self) -> Result<MarketDependencies>`
   - `Portfolio::check_market_dependencies(&self, market: &MarketContext) -> Result<DependencyAudit>`
     (recording which `position_ids` reference each missing factor so an agent
     can patch the market or isolate offending positions in one turn).
4. **One-shot preflight entry points.** Mirror
   [`calibration::dry_run`](../../../finstack-quant/calibration/src/api/validate.rs):
   - `valuations::pricer::preflight_price(instrument_json, market, as_of, model, metrics, extras) -> PreflightReport`
   - `portfolio::preflight_valuation(portfolio, market, as_of, metrics, config) -> PreflightReport`
   - `scenarios::preflight_scenario(spec, market, as_of, portfolio_opt) -> PreflightReport`

   Each `PreflightReport` carries `ready: bool`, `schema_diagnostics`
   (reusing `ValidationReport`), `model_valid: bool`, `inapplicable_metrics`
   (with suggestions), `dependencies: DependencyAudit`, and `estimated_work`
   (optional, populated once S5 lands). No pricing calculation runs during
   preflight.

### Design invariants and pitfalls

- Preflight checks all categories and accumulates all issues; it never stops at
  the first missing curve or bad metric.
- FX dependency checks must respect `MarketContext` direct, reciprocal, and
  single-pivot rules from `INVARIANTS.md` §1.3 without mutating the context.
- Keep `DependencyAudit` deterministic (sorted by kind, then id, and
  `position_ids`).

### Exit criteria

- An instrument missing a discount curve, a hazard curve, and a vol surface,
  plus requesting an inapplicable metric, returns all four issues in a single
  `preflight_price` call with fuzzy curve suggestions.
- `Portfolio::check_market_dependencies` lists every missing market input mapped
  to the affected `position_ids`.
- `ParsedInstrument` exposes `id`, `instrument_type`, `default_model`,
  `market_dependencies()`, and `applicable_metrics()` in both Python and WASM.

---

## S4 · Declarative JSON twins for callback-only APIs

**Depends on:** none. It serves callers that hold only JSON, such as an agent's
tool call or a stored job. Python and JavaScript callers can keep passing a
function.

**Owning files:**

- [finstack-quant/valuations/src/pricer/ladder.rs](../../../finstack-quant/valuations/src/pricer/ladder.rs)
- [finstack-quant/econ/src/series/metric.rs](../../../finstack-quant/econ/src/series/metric.rs)
- [finstack-quant/econ/src/joint.rs](../../../finstack-quant/econ/src/joint.rs)
- `finstack-quant/econ/src/schema/`
- Corresponding Python and WASM bindings + schemas

### Proposed API and contract

1. **Declarative `RiskLadderSpec` / `risk_ladder_from_spec` in `valuations`.**
   Preserve the crate dependency rule in [ARCHITECTURE.md](../../../ARCHITECTURE.md):
   `valuations` must NOT depend on `scenarios`. Apply shocks using
   `finstack_quant_core::market_data::context::MarketContext` bump/replacement
   primitives (in `ops_bump.rs` / `insert.rs`) directly, then delegate to the
   existing [`risk_ladder`](../../../finstack-quant/valuations/src/pricer/ladder.rs)
   kernel so derivative math and validation have one implementation.
   - `RiskLadderTarget`: closed tagged enum covering `spot { id }`,
     `parallel_rate_bp { curve_id }`, `parallel_credit_bp { curve_id }`,
     `parallel_vol { surface_id }`, and `fx_spot { pair }`.
   - `RiskLadderSpec`: `instrument`, `market`, `as_of`, `model`, `target`,
     optional `shocks`, optional `step`, optional `extras`.
   - Entry point: `risk_ladder_from_spec` (Rust/Python) / `riskLadderFromSpec`
     (WASM), returning the existing `RiskLadder` struct. Keep callback
     `risk_ladder` intact.
2. **Declarative named metrics for `econ::metric_test` and `econ::joint_metric_test`.**
   Add a closed `NamedMetric` enum backed directly by existing `core::math::stats`
   and `analytics` kernels (no duplicated formulas):
   - `mean`, `std_dev`, `sharpe`, `sortino`, `cagr`, `max_drawdown`, `calmar`,
     `skewness`, `excess_kurtosis`, `quantile { p }`,
     `expected_shortfall { confidence }`.
   - Add `metric_test_named(spec, metric)` / `joint_metric_test_named(spec, metrics)`
     (or accept a tagged `MetricFn` enum in a dedicated JSON spec) so pure-JSON
     callers can execute resampling tests without passing Python/JS closures.
   - Validate required parameters (`annualization`, `risk_free_rate`, `p`,
     `confidence`) explicitly; reject missing or out-of-range parameters with
     structured errors (no hidden defaults).

### Design invariants and pitfalls

- Use common random numbers when repricing stochastic instruments inside
  `risk_ladder_from_spec` (document and enforce explicit seeds).
- Never duplicate shock math or statistical estimators; delegate directly to
  `core`, `analytics`, and `risk_ladder`.
- Verify `valuations/Cargo.toml` gains no dependency on `scenarios`.

### Exit criteria

- `risk_ladder_from_spec` matches callback `risk_ladder` bit-for-bit on fixed
  equity-spot and bond parallel-rate fixtures in Rust, Python, and WASM.
- `metric_test_named` and `joint_metric_test_named` produce identical results
  to equivalent callback invocations with the same seed.
- Both new specs publish JSON Schemas with validated examples and TypeScript
  contract types.

---

## S5 · Unified execution budgets and cost guardrails

**Depends on:** S2 (for structured `execution_budget_exceeded` payloads).

**Owning files:**

- [finstack-quant/core/src/math/limits.rs](../../../finstack-quant/core/src/math/limits.rs)
- [finstack-quant/core/src/schema/validator.rs](../../../finstack-quant/core/src/schema/validator.rs)
- [finstack-quant/valuations/core/src/instruments/traits/pricing_options.rs](../../../finstack-quant/valuations/core/src/instruments/traits/pricing_options.rs)
- [finstack-quant/valuations/src/pricer/json/dispatch.rs](../../../finstack-quant/valuations/src/pricer/json/dispatch.rs)
- `finstack-quant/models/src/monte_carlo/`
- `finstack-quant/calibration/src/`
- `finstack-quant/portfolio/src/`
- `finstack-quant/scenarios/src/`
- Python and WASM bindings

### Proposed API and contract

```rust
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExecutionBudget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_mc_paths: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_grid_nodes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_reprice_evals: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_workspace_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_wall_ms: Option<u64>,
}
```

Core owns deterministic work accounting shared with scenario grids,
backtests and Shapley evaluation. Charge nested work against the same
request limit. Record estimates and actual work separately. Wall-clock
interruptions are environment-dependent and cannot certify replay.

1. **Preflight before allocation.** Check `max_mc_paths`, `max_grid_nodes`,
   `max_reprice_evals`, and `max_workspace_bytes` (always clamped to
   `min(requested, MAX_WORKSPACE_BYTES)`) before allocating simulation buffers,
   PDE grids, or scenario sweeps.
2. **Cooperative abort checks.** Check an internal counter/budget guard inside
   Monte Carlo batch loops, PDE time-step loops, calibration iterations,
   portfolio position loops, and scenario shock sweeps. Check `max_wall_ms`
   periodically (e.g., per batch/iteration, never per inner sample) so hot
   loops incur negligible overhead.
3. **Wire integration.** Add optional `budget: Option<ExecutionBudget>` to
   `PricingOptions`, `PriceExtras`, calibration request options, portfolio
   valuation options, and scenario run options.
4. **Structured failure.** Return `ErrorKind::Computation` with
   `code: "execution_budget_exceeded"`, `expected` set to the configured cap
   (with unit, e.g., `"mc_paths: 10000"`), and `actual` set to the estimated or
   elapsed amount.
5. **Validator cost bound.** Document and enforce a bounded check (or explicit
   node-visit counter) in `ValidatorCache::validate_with_limits` where supported
   without modifying `jsonschema`'s Draft 2020-12 semantics.

### Design invariants and pitfalls

- **Determinism:** Count and byte budgets are strictly deterministic across
  platforms and serial/parallel runs.
- **No silent downgrade:** Never reduce `num_paths`, loosen tolerances, or drop
  metrics when a budget is hit — abort with an error.
- **WASM wall-clock:** Document explicitly how `max_wall_ms` behaves on
  `wasm32` (no `std::time::Instant` in bare `wasm32-unknown-unknown`; see Open
  Decisions).

### Exit criteria

- Exceeding `max_mc_paths`, `max_grid_nodes`, `max_reprice_evals`, or
  `max_workspace_bytes` fails before allocation with
  `code: "execution_budget_exceeded"` and exact limit/estimate metadata.
- Passing a generous budget yields results bit-for-bit identical to running
  without a budget.
- Schema validation and `ExecutionBudget` round-trip tests pass on Rust, Python,
  and WASM.

---

## S6 · Compact result summaries and uniform reproducibility receipts

**Depends on:** optional alignment with S5 (`ExecutionBudget` metadata).

**Owning files:**

- [finstack-quant/core/src/canonical/digest.rs](../../../finstack-quant/core/src/canonical/digest.rs)
- [finstack-quant/valuations/core/src/results/valuation_result.rs](../../../finstack-quant/valuations/core/src/results/valuation_result.rs)
- [finstack-quant/valuations/core/src/results/provenance.rs](../../../finstack-quant/valuations/core/src/results/provenance.rs)
- `finstack-quant/cashflows/src/`, `finstack-quant/portfolio/src/`,
  `finstack-quant/calibration/src/`, `finstack-quant/statements/src/`,
  `finstack-quant/scenarios/src/`
- Python and WASM bindings

### Proposed API and contract

1. **Bounded `.summary()` views.** Add schema-backed summary structs and
   `summary()` methods so agents inspect headline numbers, counts, and warnings
   before pulling full schedules or position tables:
   - `ValuationResult::summary()` → `instrument_id`, `as_of`, `value`, `model`,
     `measure_count`, scalar measures (optional `max_measures`),
     `has_explanation`, `has_capture`, `metric_failure`.
   - `PortfolioResult::summary(top_n)` → `as_of`, `base_currency`, `total_value`,
     `position_count`, `failed_count`, `warnings_count`, top-`n` positions by
     absolute value, and book totals.
   - `CashFlowSchedule::summary()` → `row_count`, `first_date`, `last_date`,
     currency-keyed totals by `CFKind`, and zero-net/sign flags.
   - `CalibrationResult::summary()` → `content_hash`, `step_count`,
     `all_converged`, worst residual per step, and warning count.
   - `StatementResult::summary(top_nodes)` → `period_count`, `node_count`,
     `check_passed`, `error_count`, `warning_count`, and requested headline
     nodes.
2. **Uniform `ExecutionReceipt`.** Standardize a single schema-backed receipt
   built on [`content_hash`](../../../finstack-quant/core/src/canonical/digest.rs)
   (`CANONICAL_VERSION = "c2"` SHA-256):
   - `engine_version` (`CARGO_PKG_VERSION`)
   - `canonical_version` (`"c2"`)
   - `operation` (e.g., `"price_instrument"`, `"portfolio_valuation"`,
     `"calibrate"`, `"apply_scenario"`, `"evaluate_statements"`)
   - `input_hashes` (sorted map: role → `"sha256:<64-hex>"`, e.g., `instrument`,
     `market`, `config`, `scenario`)
   - `output_hash` (`"sha256:<64-hex>"` over the canonical result payload)
   - `model`, `as_of`, `seed` (decimal string), `rounding_mode`, `fx_policy`,
     `warnings_count`.
   Expose via `.receipt()` (or opt-in flag — see Open Decisions) on
   `ValuationResult`, `PortfolioResult`, `CalibrationResult`,
   `ApplicationReport`, and `StatementResult`.

### Design invariants and pitfalls

- `summary()` must never recompute prices or drop warnings/failures.
- `output_hash` must exclude transient or nondeterministic metadata (such as
  wall-clock duration) so identical inputs produce identical receipts.
- Respect `core::table` and result-return conventions (typed wrappers in
  Python, plain JS objects in WASM, `to_json`/`from_json` round-trip).
- Use core's `QuantityUnit` from
  [UI-U1a](UI-CONTRACT-LAYER-2026-12-31.md) for any unit declared on a summary.

### Exit criteria

- Re-running the same calculation produces identical `input_hashes` and
  `output_hash` across Rust, Python, and WASM.
- Summary sizes stay bounded regardless of portfolio size or cashflow count.
- All summary and receipt schemas are indexed with validated examples.

---

## S7 · Self-describing capability metadata and generated `llms.txt` docs

**S7a** follows S1 and S3. Report only operations available in the built
package. **S7b** follows S7a and
[ST-R5](STATEMENTS-LLM-WORKFLOW-AND-ROLLFORWARD-2026-12-31.md). It reads the
schema index and the checked-in surface inventory. It needs no operation
manifest.

**Owning files:**

- [finstack-quant/src/schema.rs](../../../finstack-quant/src/schema.rs)
  (engine-only metadata; zero `docs-site` references)
- `docs-site/gen/` (new generator script, e.g., `build_llms.py`, wired into
  [build_site.py](../../../docs-site/gen/build_site.py))
- Output: `docs-site/public/llms.txt` and `docs-site/public/llms/<domain>.txt`

### Proposed API and contract

1. **Engine-side `schema.capabilities()` / `schema.conventions()`.** Return a
   compact (<2 KB) JSON document derived directly from the live registry:
   - Registered domains and schema counts by kind (`input`, `output`, `component`).
   - Registered instrument type count and model count.
   - Canonical wire conventions: ISO-8601 `YYYY-MM-DD` dates, exact string
     decimals, decimal rates vs bp vs percent indicators, snake_case tags,
     `deny_unknown_fields`, and the three envelope markers.
   - Names of available discovery and preflight entry points
     (`schema.search`, `schema.example`, `schema.get(..., "skeleton")`,
     `MarketContext.inventory`, `listModelsGrouped`, `metricsForInstrument`,
     `metricMetadata`, `preflight_*`).
2. **Generated `llms.txt` corpus in `docs-site`.** Reading strictly from
   engine artifacts (`SchemaIndex`, the `x-finstack-unit` and
   `x-finstack-ref` annotations from UI-U1b, `facade-surface.json`, `docs/CONTRACTS.md`,
   `docs/INSTRUMENT_METRICS.md`, `parity_contract.toml`) so `llms.txt` never
   duplicates hand-written unit or input-slot tables:
   - `docs-site/public/llms.txt`: concise master index covering architecture,
     envelope/unit rules, discovery workflow, error self-healing loop, and links
     to per-domain files.
   - `docs-site/public/llms/<domain>.txt`: per-domain quick reference listing
     key types/functions, required envelope markers, unit conventions, and
     minimal runnable Python + TypeScript examples.

### Design invariants and pitfalls

- Strictly obey `scripts/checks/check_docs_boundary.py`: engine crates never
  mention or read `docs-site/`.
- `docs-site/gen/build_llms.py` must be deterministic (sorted outputs, no
  timestamps) and never hand-edit generated files.

### Exit criteria

- `schema.capabilities()` stays under 2 KB and matches `schema.domains()`,
  `schema.index()`, and `valuations.schema.instrument_types()` dynamically.
- `docs-site` build generates valid `llms.txt` and per-domain files with zero
  broken links (`docs-site/gen/check_links.py`).

---

## Open design decisions

Resolve each choice before starting the owning slice:

1. **Python structured error attachment (S2).** Choose between:
   - *(a)* Typed subclasses preserving existing bases
     (`FinstackNotFoundError(KeyError, FinstackError)`,
     `FinstackComputationError(RuntimeError, FinstackError)`) with `.code` and
     `.details`, or
   - *(b)* Attaching `.code` and `.details` directly onto raised `KeyError` /
     `ValueError` / `RuntimeError` instances (requires verifying Python C-API
     attribute mutability on builtins and `test_error_kinds.py` expectations).
2. **`"skeleton"` schema surface (S1).** Decide the exact allowlist of `$defs`
   collapsed by `"skeleton"` and whether `prune_tags` is an optional parameter
   on `schema.get(selector, profile=..., prune_tags=...)` or a dedicated
   `schema.skeleton(selector, prune_tags=...)`.
3. **`ExecutionBudget` defaults and `wasm32` clock (S5).** Decide whether
   `ExecutionBudget::default()` leaves limits unlimited (opt-in) or sets
   conservative caps for MC paths / reprice evals, and whether `max_wall_ms` on
   `wasm32` uses `js_sys::Date::now()` / `performance.now()` (or rejects
   `max_wall_ms` cleanly on targets without a monotonic clock).
4. **`ExecutionReceipt` computation timing (S6).** Decide whether receipts are
   computed lazily via `.receipt()` (zero overhead on hot pricing loops) or
   opt-in at call time via `receipt: bool` on `PricingOptions` / `PriceExtras`
   (necessary if `input_hashes` must reflect the exact un-normalized caller
   payload).

## Common acceptance and verification gate

For every slice:

1. Implement Rust logic and unit/integration tests following
   [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code).
2. Expose matching Python (`.pyi` stub, `pydoc!`, `__all__`) and WASM
   (`#[wasm_bindgen]`, JSDoc, `exports/*.js`) surfaces with triplet naming
   consistency.
3. Update [parity_contract.toml](../../../finstack-quant-py/parity_contract.toml)
   for every added or modified public name.
4. Run `mise run gen-write` after changing any wire type, schema, binding, or
   WASM facade.
5. Run scoped checks during implementation (`mise run rust-lint-crate`,
   `mise run rust-test-crate`, `mise run python-lint`, `mise run wasm-lint`,
   `mise run slice-gate`).
6. Run `mise run all` once at completion of the full batch.
