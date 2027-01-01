# Statements LLM ingestion, forecast handoff, and quarterly roll-forward

31 December 2026 · **Proposed** · Rust, Python and WASM library surfaces ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
Companion to [AI controllability](AI-CONTROLLABILITY-2026-12-31.md) ·
Builds on [Statements line-item mapping](../complete/STATEMENTS-LINE-ITEM-MAPPING-PLAN.md)

This plan closes the gaps between `finstack-quant`'s existing statement-mapping
foundation and two end-to-end LLM workflows:

1. **Initial build → forecast overlay.** Given a parsed financial document,
   compact schemas, and a standard taxonomy, an LLM produces a
   `SourceMapping` (or `RowDecision` map), the library deterministically builds
   a tied-out `FinancialModelSpec`, and the caller appends forecast periods,
   layers forecasts, templates, and capital structure, and runs
   `statements-analytics`.
2. **Next-quarter roll-forward → variance & updated analysis.** Given a
   previous `FinancialModelSpec`, its saved `SourceMapping`, and a new parsed
   filing, `SourceMapping::diff` isolates the delta for the LLM, and the
   library rolls the model forward with restatement checks, row-rename
   continuity, optional YTD-to-discrete quarterly de-cumulation, forecast
   re-anchoring, actual-vs-prior-forecast variance, forward-outlook shift, and
   ready-to-run covenant, credit, and DCF analysis.

All new names, structs, enums, policies, and defaults below are proposals.
Existing [accepted decisions](../../decisions/README.md) and
[workspace contracts](../../CONTRACTS.md) remain authoritative until a slice
is approved and implemented.

## Non-goals

- No LLM calls, prompt orchestration, or external PDF/OCR parsers inside the
  library (preserves D7 of
  [STATEMENTS-LINE-ITEM-MAPPING-PLAN.md](../complete/STATEMENTS-LINE-ITEM-MAPPING-PLAN.md)).
- No silent overwriting of historical actuals on comparative-column overlaps,
  and no silent partial sums when a source row is missing in a period.
- No silent re-indexing or silent mutation of pinned forecast anchors
  (`start`), positional growth curves, inline forecast histories, or past
  refinancings.
- No backward-compatibility shims, deprecated aliases, or duplicated financial
  logic in Python or WASM bindings.
- No references from `finstack-quant/`, `finstack-quant-py/`, or
  `finstack-quant-wasm/` to `docs-site/` (enforced by
  `scripts/checks/check_docs_boundary.py`).

## Architectural decision: canonical LLM contract

Two candidate wire contracts exist when asking an LLM to build a statement
model from a parsed document:

| Property | **Path A (canonical):** `SourceMapping` / `RowDecision` → Rust builds model | **Path B (secondary):** direct `FinancialModelSpec` authoring |
| --- | --- | --- |
| Number fidelity | LLM never transcribes figures; Rust parses cells strictly with `number_format`, `scale`, and `sign` | LLM transcribes every cell; silent digit, sign, and scale hallucinations cannot be caught without external tie-outs |
| Schema size | [`source_mapping.schema.json`](../../../finstack-quant/statements/schemas/statements/1/source_mapping.schema.json): **34 KB** (23 KB compact, 11 `$defs`; ~12 KB after `AI-CONTROLLABILITY` S1 collapses `Currency`); [`row_decision.schema.json`](../../../finstack-quant/statements/schemas/statements/1/row_decision.schema.json): **3.9 KB** | [`financial_model_spec.schema.json`](../../../finstack-quant/statements/schemas/statements/1/financial_model_spec.schema.json): **504 KB** (391 KB compact, 249 `$defs`) |
| Timeline bounds | Mapping names period IDs (`"2025Q3"`); Rust generates canonical `[start, end)` calendar bounds | LLM must hand-author exact exclusive `[start, end)` bounds for every `Period` to pass `PeriodPlan::validate_canonical` |
| Audit & tie-outs | Preserves `src.*` nodes, `meta["source"]`, `coalesce` derivations, and `taxonomy_checks` tie-outs automatically | Loses `src.*` provenance and automatic `total_of` / cumulative tie-out checks |
| Best fit | Real filings (10-K, 10-Q, PDF/markdown tables, quarterly roll-forwards) | Synthetic models, unit fixtures, or non-tabular prose descriptions |

**Path A** is the canonical ingestion and roll-forward contract. **Path B**
remains supported for synthetic and non-tabular models, made token-efficient in
`R5` by optional-property pruning on `AI-CONTROLLABILITY` S1's `"skeleton"`
profile (omitting optional `capital_structure`).

## Measured baseline and gap summary

| Area | Existing baseline | Gap blocking LLM build & roll-forward |
| --- | --- | --- |
| Mapping foundation | [`SourceTable::from_markdown`](../../../finstack-quant/statements/src/source/markdown.rs), `Taxonomy::load("corporate")`, [`Taxonomy::suggest`](../../../finstack-quant/statements/src/source/suggest.rs), `SourceMapping::from_suggestions`, [`SourceMapping::diff`](../../../finstack-quant/statements/src/source/diff.rs), [`ModelBuilder::import_mapped`](../../../finstack-quant/statements/src/builder/mapped.rs), `MappingReport`, [`taxonomy_checks`](../../../finstack-quant/statements/src/checks/tie_out.rs). | End-to-end single-snapshot import works (see [source_to_standard.ipynb](../../../finstack-quant-py/examples/notebooks/04_statement_modeling/source_to_standard.ipynb)), but stops at a static built model. |
| Timeline evolution | [`PeriodPlan`](../../../finstack-quant/core/src/dates/periods/plan.rs) retains its `PeriodCalendar` and validates canonical contiguity; [`ModelEdit`](../../../finstack-quant/statements/src/types/edit.rs) supports node, observation, formula, forecast, and `where` edits. | [`ModelBuilder::periods`](../../../finstack-quant/statements/src/builder/model_builder.rs) rejects a second call; `ModelBuilder::from_spec` freezes `spec.periods`; `PeriodPlan` has no `extend_*` or `advance_actuals`; `ModelEdit` has no timeline variants. |
| Taxonomy & template handoff | `ModelEdit::SetForecast` upgrades `Value`/`Calculated` nodes to `Mixed` while preserving `formula_text`. Templates exist in [`working_capital.rs`](../../../finstack-quant/statements-analytics/src/templates/working_capital.rs), [`roll_forward.rs`](../../../finstack-quant/statements-analytics/src/templates/roll_forward.rs), and [`cash_tax.rs`](../../../finstack-quant/statements-analytics/src/templates/cash_tax.rs). | [`FinancialModelSpec`](../../../finstack-quant/statements/src/types/model/spec.rs) does not persist its taxonomy id; `ModelBuilder::from_spec` resets `taxonomy: None` and `mapped_items`. Templates insert fresh nodes and collide on duplicate node IDs (`accounts_receivable`, `inventory`, `accounts_payable`, `cash_taxes`) on imported balance sheets. |
| Diagnostics & preflight | `AI-CONTROLLABILITY` S2/S3 add `ErrorDetails` and preflight to `core`, `valuations`, `portfolio`, and `scenarios`. | S2/S3 do not cover `statements`. [`statements::Error`](../../../finstack-quant/statements/src/error.rs) flattens most variants (`Build`, `FormulaParse`, `Eval`, `Period`, `Forecast`) into `core::Error::Validation(String)`. `import_mapped` joins `problems: Vec<String>` with `"; "`. `FinancialModelSpec::from_slice_strict` stops at the first semantic error (`validate_located`). No `preflight_import` or `preflight_model` exists. |
| Incremental merge & row continuity | `SourceMapping::diff` reports `new_rows`, `gone_rows`, `new_columns`, `gone_columns`, and `gone_sections`. | `import_mapped` rejects existing `src.*` nodes and already-mapped taxonomy items. Multi-row sums (`a + b`) become unavailable whenever one row is missing, so renaming or adding a row in Q3 wipes out Q1–Q2 or Q3 unless filing epochs are handled explicitly. |
| Comparative overlaps & YTD-only quarters | Cumulative columns import as sibling `src.*.ytd` / `src.*.ltm` nodes with `tie_out.ytd.*` / `tie_out.ltm.*` checks. | D12 restatement policy is unimplemented. YTD-only filings (common in 10-Q cash flow statements) leave discrete quarterly nodes empty, blocking `cfo`, `capex`, and `free_cash_flow` roll-forward. |
| Forecast/capital-structure roll-forward hazards & variance | [`precedence.rs`](../../../finstack-quant/statements/src/evaluator/precedence.rs) skips forecasts in actual periods; [`forecast_eval.rs`](../../../finstack-quant/statements/src/evaluator/forecast_eval.rs) re-anchors on the slot before the forecast suffix. [`run_variance`](../../../finstack-quant/statements-analytics/src/analysis/scenarios/variance.rs), `variance_bridge`, and [`backtest_forecast`](../../../finstack-quant/statements-analytics/src/analysis/backtesting.rs) exist. | [`ForecastSpec::start()`](../../../finstack-quant/statements/src/types/forecast_params.rs) overrides re-anchoring; `CurvePct.curve` is positional from the forecast opening; `TimeSeries`/`Seasonal`/`Bootstrap` hold inline `history`; `Override` keys can fall into newly actual periods; `validate_refinancing_date` in [`spec.rs`](../../../finstack-quant/statements/src/types/model/spec.rs) rejects any `RefinancingSpec` with `issue_date < forecast_start`. No unified two-part variance report (`actual_vs_forecast` + `outlook_shift` + `restatement_impact` + covenant/DCF deltas) exists. |
| Path B schema footprint & parser captions | [`compact.rs`](../../../finstack-quant/core/src/schema/compact.rs) truncates descriptions; [`SourceSection`](../../../finstack-quant/statements/src/source/table.rs) stores `id`, `headers`, and `rows`. | Optional `capital_structure` pulls in 7 instrument schemas (`RevolvingCredit`, `TermLoan`, `Bond`, `ConvertibleBond`, `InterestRateSwap`, `CapFloor`, `Swaption`), `WaterfallSpec`, `AmortizationSpec`, and `CovenantType` — unpruned by S1's `prune_tags`. `SourceTable::from_markdown` discards unit captions like `($ in thousands)` between the heading and the table. |

## Delivery order and architectural rules

In [Wave 1](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md), coordinate
R1 taxonomy work with M2.1 and deliver R2 after AI-S2. In Wave 2,
R3 requires [PC-C1.2](PRACTITIONER-CREDIT-2026-12-30-GROUP6-LEVERAGED-CREDIT-DISTRESSED.md)
and precedes R4. R5 follows R4, before AI-S7b.

| Slice | Owning crates | Depends on | Primary deliverable |
| --- | --- | --- | --- |
| **R1** | `core`, `statements`, `statements-analytics`, bindings | — | `PeriodPlan` extend/advance, `ModelEdit` timeline variants, persisted taxonomy identity, `is_actual()` DSL fn, forecast-overlay templates |
| **R2** | `statements`, bindings | `AI-CONTROLLABILITY` S2 | Structured `ErrorDetails` on `statements::Error`, multi-diagnostic `import_mapped` / `validate_semantics`, one-shot `preflight_import` & `preflight_model` |
| **R3** | `statements`, bindings | R1, R2, PC-C1.2 | `roll_forward_mapped`, row continuity across epochs, `RestatementReport` & policy, optional YTD-to-discrete de-cumulation, forecast & refinancing roll-forward audit |
| **R4** | `statements-analytics`, bindings | R3 | `roll_forward_variance` two-part report (`actual_vs_forecast`, `outlook_shift`, `restatement_impact`, covenant & DCF shift) + tabular exports |
| **R5** | `core`, `statements`, docs/notebooks | `AI-CONTROLLABILITY` S1, R3, R4 | `skeleton` `omit_fields` pruning for Path B, `SourceSection` caption/page metadata, end-to-end notebook, `AI-SKILLS` tasks `T11`–`T12` |

Cross-cutting rules for every slice:

- **Rust single source of truth.** New wire types derive `Serialize`,
  `Deserialize`, and `schemars::JsonSchema` with `#[serde(deny_unknown_fields)]`
  on inbound structs.
- **Triplet naming.** Keep names short and aligned across Rust (`snake_case`),
  Python (`snake_case`), and WASM (`camelCase`).
- **Dependency direction.** Preserve [ARCHITECTURE.md](../../../ARCHITECTURE.md):
  `statements` never depends on `statements-analytics`; `statements-analytics`
  consumes `statements` and `valuations`; `docs-site/` reads the engine and
  never the reverse.
- **Determinism & honesty.** Every roll-forward transformation, restatement
  decision, YTD de-cumulation, and epoch combination must be deterministic and
  explicitly recorded; incomplete windows stay unavailable, never silently
  estimated.
- **Test discipline.** Follow
  [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code):
  invoke production APIs with explicit inputs and compare against fixed,
  independently justified expectations.

---

## R1 · Timeline evolution, taxonomy persistence, and forecast-overlay templates

R1 can start independently in Wave 1. Coordinate taxonomy changes with M2.1.

**Owning files:**

- [finstack-quant/core/src/dates/periods/plan.rs](../../../finstack-quant/core/src/dates/periods/plan.rs)
- [finstack-quant/core/src/dates/periods/calendar.rs](../../../finstack-quant/core/src/dates/periods/calendar.rs)
- [finstack-quant/statements/src/types/edit.rs](../../../finstack-quant/statements/src/types/edit.rs)
- [finstack-quant/statements/src/types/model/spec.rs](../../../finstack-quant/statements/src/types/model/spec.rs)
- [finstack-quant/statements/src/builder/model_builder.rs](../../../finstack-quant/statements/src/builder/model_builder.rs)
- [finstack-quant/statements/src/dsl/mod.rs](../../../finstack-quant/statements/src/dsl/mod.rs) (plus `signatures.rs`, `compiler.rs`, and evaluator dispatch)
- [finstack-quant/statements-analytics/src/templates/mod.rs](../../../finstack-quant/statements-analytics/src/templates/mod.rs),
  [working_capital.rs](../../../finstack-quant/statements-analytics/src/templates/working_capital.rs),
  [roll_forward.rs](../../../finstack-quant/statements-analytics/src/templates/roll_forward.rs),
  [cash_tax.rs](../../../finstack-quant/statements-analytics/src/templates/cash_tax.rs)
- [finstack-quant-py/src/bindings/statements/builder.rs](../../../finstack-quant-py/src/bindings/statements/builder.rs),
  [types/model.rs](../../../finstack-quant-py/src/bindings/statements/types/model.rs)
- [finstack-quant-wasm/src/api/statements/builder.rs](../../../finstack-quant-wasm/src/api/statements/builder.rs),
  [validation.rs](../../../finstack-quant-wasm/src/api/statements/validation.rs)

### Proposed API and contract

| Rust | Python | WASM | Behavior |
| --- | --- | --- | --- |
| `PeriodPlan::extend_by(&self, count: usize)` | `PeriodPlan.extend_by(count)` | `periodPlanExtendBy(plan, count)` | Append `count` contiguous forecast periods using `self.calendar` |
| `PeriodPlan::extend_to(&self, end: PeriodId)` | `PeriodPlan.extend_to(end)` | `periodPlanExtendTo(plan, end)` | Append contiguous forecast periods through inclusive `end` |
| `PeriodPlan::advance_actuals(&self, until: PeriodId)` | `PeriodPlan.advance_actuals(until)` | `periodPlanAdvanceActuals(plan, until)` | Mark periods `<= until` as `is_actual = true`; reject moving backward or leaving the plan |
| `FinancialModelSpec::extend_periods` / `ModelBuilder::extend_periods` | `extend_periods(count_or_end)` | `financialModelExtendPeriods` | Extend model timeline with forecast periods while preserving observations, metadata, and capital structure |
| `FinancialModelSpec::advance_actuals` / `ModelBuilder::advance_actuals` | `advance_actuals(until)` | `financialModelAdvanceActuals` | Advance the actuals prefix boundary and re-validate model semantics |
| `ModelEdit::ExtendPeriods` / `ModelEdit::AdvanceActuals` | via `apply_edits([...])` | via `applyEdits(...)` | Atomic JSON-addressable timeline edits |
| DSL `is_actual()` | formula string | formula string | 0-arg Boolean predicate returning `is_actual_period` |

```rust
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TemplateOverlayMode {
    /// Fail with a build error if any output node already exists (current behavior).
    #[default]
    CreateOnly,
    /// Preserve existing historical formulas/values in actual periods and apply
    /// the template formula in forecast periods via `if(is_actual(), <existing>, <template>)`.
    OverlayForecasts,
}
```

1. **Calendar-safe timeline extension.** Implement `extend_by`, `extend_to`,
   and `advance_actuals` on `PeriodPlan` delegating directly to
   `PeriodCalendar::bounds` and `PeriodCalendar::max_index` in
   [calendar.rs](../../../finstack-quant/core/src/dates/periods/calendar.rs) so
   Gregorian and Fiscal calendars (including leap years, ISO weeks, and
   non-January fiscal starts) share one implementation. New appended periods
   always have `is_actual: false`.
2. **Atomic `ModelEdit` variants.** Extend
   [`ModelEdit`](../../../finstack-quant/statements/src/types/edit.rs):
   - `ExtendPeriods { count: Option<usize>, end: Option<PeriodId> }` (exactly
     one set).
   - `AdvanceActuals { actuals_until: PeriodId }`.
   Both run inside `FinancialModelSpec::apply_edits`, validating the complete
   post-edit model (including `validate_period_timeline` and
   `validate_refinancing_date`) before committing.
3. **Persisted taxonomy identity.** Persist the model's taxonomy id (top-level
   optional `taxonomy: Option<String>` or `meta["taxonomy"]`; see Open
   Decisions) and restore it in `ModelBuilder::from_spec` so adding new
   forecast drivers after an import re-resolves newly unblocked taxonomy
   derivations and `add_available_metrics` on `build()`.
4. **0-arg `is_actual()` DSL predicate & forecast-overlay templates.**
   Add `is_actual()` (zero arguments, Boolean dimension) returning the active
   slot's `is_actual_period` flag. Add `overlay: TemplateOverlayMode` on
   `WorkingCapitalSpec`, `LeveragedTaxSpec`, and an options variant for
   `add_roll_forward`. Under `OverlayForecasts`, when an output node already
   exists on an imported model:
   - Keep existing historical `values` and `availability_dates` untouched.
   - Wrap an existing `formula_text` as
     `if(is_actual(), <existing_formula>, <template_formula>)` (or flip a
     `Value` node to `Mixed` with `formula_text = <template_formula>` guarded
     for forecast periods only).
   - Never use `coalesce(existing, template)` as the default overlay, because
     that would silently fill genuinely missing historical actuals with a
     forecast formula.

### Design invariants and pitfalls

- `advance_actuals` never moves `actuals_until` backward and never creates a
  gap or interleaves actual and forecast periods.
- `extend_by(0)` is rejected (or documented as a no-op; reject with
  `InvalidInput` for consistency with `PeriodPlan` validation).
- `is_actual()` is pure and depends only on the slot flag in `PeriodPlan`, so
  point-in-time evaluation and Monte Carlo remain deterministic.
- `TemplateOverlayMode::CreateOnly` remains the default so existing template
  callers see zero surprise overwrites.

### Exit criteria

- An actuals-only model built for `2023..2025` extends to `2023..2028` (both
  Gregorian and Fiscal) via `ModelBuilder::extend_periods` and via
  `ModelEdit::ExtendPeriods`, preserving every existing observation and
  availability date.
- `ModelBuilder::from_spec` restores the taxonomy id so adding `cogs` to a
  forecasted model automatically derives `gross_profit` and unblocks
  `fin.gross_margin`.
- `add_working_capital_schedule` with `OverlayForecasts` runs cleanly on an
  imported balance sheet with existing `accounts_receivable`, `inventory`, and
  `accounts_payable`, preserving historical actuals (including missing cells)
  and projecting DSO/DIO/DPO formulas in forecast periods only.

---

## R2 · Structured statements diagnostics and one-shot preflight

**Depends on:** [AI-CONTROLLABILITY](AI-CONTROLLABILITY-2026-12-31.md) S2
(`ErrorDetails` type and host attachment).

**Owning files:**

- [finstack-quant/statements/src/error.rs](../../../finstack-quant/statements/src/error.rs)
- [finstack-quant/statements/src/builder/mapped.rs](../../../finstack-quant/statements/src/builder/mapped.rs)
- [finstack-quant/statements/src/types/model/spec.rs](../../../finstack-quant/statements/src/types/model/spec.rs)
- [finstack-quant/statements/src/source/mapping.rs](../../../finstack-quant/statements/src/source/mapping.rs)
- [finstack-quant/statements/src/schema.rs](../../../finstack-quant/statements/src/schema.rs)
- New: `finstack-quant/statements/src/preflight.rs`
- [finstack-quant-py/src/bindings/statements/](../../../finstack-quant-py/src/bindings/statements/)
- [finstack-quant-wasm/src/api/statements/](../../../finstack-quant-wasm/src/api/statements/)

### Proposed API and contract

| Rust (`finstack_quant_statements`) | Python (`statements.*`) | WASM (`statements.*`) | Return |
| --- | --- | --- | --- |
| `Error::details(&self)` | exception `.code` & `.details` | `error.code` & `error.details` | `ErrorDetails` |
| `preflight_import(source, mapping, taxonomy, timeline, registry)` | `preflight_import(...)` | `preflightImport(...)` | `ImportPreflightReport` |
| `preflight_model(spec_json, registry)` | `preflight_model(spec_json, registry=None)` | `preflightModel(specJson, opts?)` | `ModelPreflightReport` |

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportDiagnostic {
    pub code: String,          // e.g. "unmapped_row", "unmapped_column", "dash_ambiguous", "unreadable_cell", "unknown_item", "double_count", "period_outside_timeline"
    pub severity: Severity,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_header: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportPreflightReport {
    pub ready: bool,
    pub diagnostics: Vec<ImportDiagnostic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<MappingReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tie_outs: Option<CheckReport>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelPreflightReport {
    pub ready: bool,
    pub schema_diagnostics: ValidationReport,
    pub semantic_diagnostics: Vec<Diagnostic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<MappingReport>,
}
```

1. **Structured `statements::Error::details()`.** Map every variant of
   [`statements::Error`](../../../finstack-quant/statements/src/error.rs) to
   `ErrorDetails` preserving `code()` (`build`, `formula_parse`, `eval`,
   `node_not_found`, `circular_dependency`, `currency_mismatch`, `period`,
   `missing_data`, `invalid_input`, `forecast`, `registry`,
   `registry_not_found`, `capital_structure`, `serde`), `missing_id`,
   `expected`/`actual` ISO codes for `CurrencyMismatch`, and bounded fuzzy
   suggestions (reusing `core::error::fuzzy_suggestions`) for unknown node IDs
   and unknown taxonomy item IDs.
2. **Accumulate all diagnostics instead of failing on the first.**
   - Refactor `import_mapped` in
     [builder/mapped.rs](../../../finstack-quant/statements/src/builder/mapped.rs)
     to construct `Vec<ImportDiagnostic>` directly (replacing the flat
     `problems: Vec<String>` joined by `"; "`), attaching exact section, row,
     column, and taxonomy suggestions for every problem.
   - Add a multi-error semantic collection pass in
     [types/model/spec.rs](../../../finstack-quant/statements/src/types/model/spec.rs)
     so `preflight_model` reports every bad node type, unknown formula
     reference, unit mismatch, invalid forecast, and refinancing date error in
     one call (capped by `LoadLimits::max_diagnostics`).
3. **One-shot `preflight_import`.** Validates `SourceTable`, `SourceMapping`,
   and `Taxonomy`, collects all `ImportDiagnostic`s, and — when structural
   import succeeds — builds the candidate model in memory, attaches
   `MappingReport` (`coverage`), and runs `taxonomy_checks` (`tie_outs`) so an
   LLM can detect and repair missing rows, dash rules, bad scales, sign flips,
   and misread digits in a single tool turn.

### Design invariants and pitfalls

- `import_mapped` keeps its exact atomic behavior: any error diagnostic leaves
  the builder unchanged.
- `preflight_import` and `preflight_model` never write files or mutate caller
  inputs; tie-outs run only when the candidate model builds cleanly (never
  masking build errors behind spurious check failures).
- Register `ImportDiagnostic`, `ImportPreflightReport`, and
  `ModelPreflightReport` in
  [statements/src/schema.rs](../../../finstack-quant/statements/src/schema.rs)
  with validated examples.

### Exit criteria

- A table with an unmapped row, an ambiguous dash, a bad `to` typo (`"ebitd"`),
  and a period outside the timeline returns all four structured diagnostics in
  one `preflight_import` call, including `suggestions: ["ebitda"]`.
- A valid mapping with a deliberate sign flip on `cogs` returns `ready: false`
  (or warning-flagged tie-out findings matching `taxonomy_checks` severity)
  with the exact failing row and period in `tie_outs`.
- Python `statements_to_py` and WASM `to_js_err` expose `.code` and `.details`
  for `NodeNotFound`, `CurrencyMismatch`, `CircularDependency`, and import
  failures.

---

## R3 · Incremental quarterly roll-forward, row continuity, restatements, and YTD de-cumulation

**Depends on** R1, R2 and PC-C1.2.

**Owning files:**

- New: `finstack-quant/statements/src/source/roll_forward.rs`
- New: `finstack-quant/statements/src/builder/roll_forward.rs`
- [finstack-quant/statements/src/source/mapping.rs](../../../finstack-quant/statements/src/source/mapping.rs) (optional `replaces` lineage on `MappedRow`)
- [finstack-quant/statements/src/source/mod.rs](../../../finstack-quant/statements/src/source/mod.rs)
- [finstack-quant/statements/src/checks/tie_out.rs](../../../finstack-quant/statements/src/checks/tie_out.rs)
- [finstack-quant/statements/src/schema.rs](../../../finstack-quant/statements/src/schema.rs)
- Python & WASM `statements` bindings + `parity_contract.toml`

### Proposed API and contract

| Rust (`finstack_quant_statements::source`) | Python (`statements.*`) | WASM (`statements.*`) | Return |
| --- | --- | --- | --- |
| `roll_forward_mapped(prev_model, prev_mapping, new_source, updated_mapping, config)` | `roll_forward_mapped(...)` | `rollForwardMapped(...)` | `RollForwardResult` |

```rust
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RestatementPolicy {
    /// Reject the roll-forward if any overlapping cell differs beyond tolerance.
    #[default]
    Reject,
    /// Retain the prior model's figure and record the difference in `restatements`.
    KeepPrior,
    /// Overwrite with the new filing's figure, update its `availability_date`
    /// to the new filing date, and record the difference in `restatements`.
    AcceptLatest,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum YtdPolicy {
    /// Keep YTD figures on sibling `.ytd` nodes only (current behavior).
    #[default]
    KeepSeparate,
    /// For each period of a flow row that has a `.ytd` figure and no discrete
    /// figure, derive the discrete figure within the same calendar/fiscal year
    /// when prior YTD or prior discrete periods are complete. Record `meta["source"]["derived_from_ytd"] = true`.
    DeriveDiscrete,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CurvePctRollPolicy {
    /// Reject if a `CurvePct` node crosses into a new forecast start without an explicit decision.
    #[default]
    Reject,
    /// Drop the `k` leading curve entries consumed by the newly closed actual periods.
    TrimLeading,
    /// Keep `curve` unchanged starting from the new forecast opening.
    KeepAsIs,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RefinancingRollPolicy {
    /// Reject unresolved groups effective before the new forecast start.
    #[default]
    Reject,
    /// Remove only confirmed unexecuted groups, recording their IDs.
    DropUnexecutedWithWarning,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RollForwardConfig {
    /// Inclusive cutoff marking the newly closed actual period(s), e.g. `"2025Q3"`.
    #[schemars(with = "String")]
    pub new_actuals_until: PeriodId,
    /// Optional number of forecast periods to append to preserve horizon length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extend_forecast_by: Option<usize>,
    /// Optional inclusive target end period (mutually exclusive with `extend_forecast_by`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub target_end: Option<PeriodId>,
    /// Snapshot identifier stamped on the rolled-forward model.
    pub source_snapshot: String,
    #[serde(default)]
    pub restatement_policy: RestatementPolicy,
    /// Optional absolute override for overlap equality; defaults to the row's tie-out tolerance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restatement_tolerance: Option<f64>,
    #[serde(default)]
    pub ytd_policy: YtdPolicy,
    #[serde(default)]
    pub curve_pct_policy: CurvePctRollPolicy,
    #[serde(default)]
    pub reanchor_pinned_starts: bool,
    #[serde(default)]
    pub refinancing_policy: RefinancingRollPolicy,
}
```

`RollForwardResult` returns:

- `model: FinancialModelSpec` (validated, runnable, ready for downstream analysis)
- `mapping: SourceMapping` (the updated saved mapping for the next quarter)
- `diff: MappingDiff` (structural diff between `prev_mapping` and `new_source`)
- `closed_periods: Vec<PeriodId>` (periods flipped from forecast to actual)
- `appended_periods: Vec<PeriodId>` (newly appended forecast periods)
- `remaining_forecast_periods: Vec<PeriodId>` (forecast periods overlapping `prev_model`)
- `restatements: RestatementReport` (per-cell `node_id`, `item_id`, `period`, `prior_value`, `new_value`, `delta`, `within_tolerance`, `action_taken`, `prior_snapshot`, `new_snapshot`)
- `coverage: MappingReport`
- `tie_outs: CheckReport`
- `warnings: Vec<RollForwardWarning>` (structured codes for `explicit_start_pinned`, `curve_pct_shifted`, `static_history_not_refreshed`, `stale_overrides`, `ytd_incomplete_window`, `refinancing_dropped`, `row_epoch_split`)

Key behavioral contracts:

1. **Atomic incremental merge.** Preserve all untouched historical `src.*`
   observations, their original `availability_dates` (essential for
   point-in-time replay), custom user formulas, attached `ForecastSpec`s,
   `where` clauses, and `CapitalStructureSpec`. Merge only new-period
   observations and policy-approved restatements; stamp new/restated cells
   with the new filing's `available_on`. Derived quarterly data becomes
   available only when all its inputs are available. Reject incompatible
   fiscal windows or restatement bases.

   **Old vintages.** A node holds
   [one value and one availability date per period](../../../finstack-quant/statements/src/types/node.rs),
   so `AcceptLatest` replaces the earlier figure in the new model. The earlier
   figure lives on in the prior model and mapping, which the roll-forward
   never changes. The caller keeps those two JSON documents, named by their
   source IDs. The engine stores nothing. `RestatementReport` records the
   effective period, both availability dates and both source IDs for each
   changed cell, which tells the caller which model to open. To replay a date
   before the restatement was published, evaluate the prior model.
2. **Row continuity across filing epochs (solves the missing-cell sum trap).**
   Today, if multiple `src.*` rows sum into one item (`cogs = -src.a - src.b`),
   a missing cell in *either* row makes the entire item unavailable for that
   period. When a borrower changes presentation between filings:
   - **Disjoint rename / split / merge** (declared via optional
     `MappedRow::replaces` or detected as a gone-row/new-row epoch switch):
     keep historical `src.*` nodes intact and combine epochs with
     `coalesce(<epoch_k_sum>, ..., <epoch_1_sum>, <derivation>)`. Neither
     historical periods nor newly reported periods suffer partial sums, and
     `explain_formula` / `DependencyTracer` preserve full filing provenance.
   - **Additive new row alongside a continuing row** (e.g., `opex` adds
     `src.income.restructuring` in `2025Q3` while `src.income.sga` continues in
     `2025Q1..Q3`): must never silently turn `2025Q1..Q2` unavailable or treat
     genuinely missing cells as zero. Handled via epoch-scoped expressions
     (see Open Design Decisions for `period_ge` vs. epoch-aware evaluation).
3. **YTD-to-discrete quarterly de-cumulation (`YtdPolicy::DeriveDiscrete`).**
   Decide period by period, not row by row. Many filers report discrete
   quarters in their first three reports and only the full year in the annual
   report, so one row can need this for the fourth quarter alone. Within the
   model's `PeriodCalendar`, for each flow period that has a `.ytd` figure and
   no discrete figure:
   - First period of the fiscal year: `discrete[P1] = ytd[P1]`.
   - Later period `Pk` of the same fiscal year:
     `discrete[Pk] = ytd[Pk] - ytd[P{k-1}]` (or
     `ytd[Pk] - sum(discrete[P1..P{k-1}])` when prior quarters are discrete).
   - If the prior YTD / prior discrete quarters are incomplete, leave
     `discrete[Pk]` unavailable and emit `RollForwardWarning::YtdIncompleteWindow`
     — never infer an annual average or split.
   - Record `meta["source"]["derived_from_ytd"] = true`. Do not count
     `tie_out.ytd.*` as proof of a derived quarter. That quarter was calculated
     from the same year-to-date figure, so the check always passes. Report the
     check for that period as not checkable, the state the tie-out already uses
     for an incomplete period. Later periods that report their own quarter stay
     checkable.
   - Check a derived quarter against a figure it was not built from, where the
     filing has one: `tie_out.cash_roll_forward`, a row marked `total_of`, or the
     discrete quarter in a later filing.
4. **Forecast & capital-structure roll-forward audit.** Inspect every
   `ForecastSpec` and `RefinancingGroupSpec` against the new `forecast_start`:
   - `ExplicitStartPinned`: warn when `forecast.start().is_some()`; clear
     `start` only when `reanchor_pinned_starts: true`.
   - `CurvePctShifted`: apply `curve_pct_policy` when `CurvePct.curve` is
     affected by `closed_periods.len()`.
   - `StaticHistoryNotRefreshed`: warn on `TimeSeries`, `Seasonal`, and
     `Bootstrap` nodes whose inline `history` array was not updated.
   - `StaleOverrides`: warn on `Override` keys whose periods are now actuals.
   - Resolve each group's effective date against the new forecast start.
     Keep future groups. Reconcile executed groups to observed debt, fees,
     proceeds and retired balances exactly once before removing the forecast.
     Reject partial, conflicting or unknown outcomes atomically. The optional
     warning policy can drop only confirmed unexecuted groups. Revalidate
     every retained group against the rolled capital structure.

### Design invariants and pitfalls

- Unchanged overlapping comparative cells MUST keep their original
  `availability_date` (otherwise rolling forward silently alters historical
  point-in-time backtests).
- `RestatementPolicy::Reject` is the default so restatements never silently
  rewrite actuals.
- Roll-forward preserves the exact `PeriodCalendar` (Gregorian vs. Fiscal) and
  currency of `prev_model`.
- `tie_outs` run on the rolled model covering both the newly closed periods
  and restated historical periods.

### Exit criteria

- Rolling a `2024Q1..2026Q2` (`actuals_until = 2025Q2`) model forward with a
  `2025Q3` filing + `extend_forecast_by: Some(1)` yields a valid
  `2024Q1..2026Q3` (`actuals_until = 2025Q3`) model with forecasts re-anchored
  on actual `2025Q3`.
- A comparative restatement fails under `Reject`, preserves the prior value
  and logs `RestatementCell` under `KeepPrior`, and updates value +
  `availability_date` under `AcceptLatest`.
- A renamed row (`"Product costs"` → `"Cost of products"`) preserves both
  `2025Q1..Q2` and `2025Q3` `cogs` with intact `src.*` lineage and passing
  tie-outs.
- A 9M YTD-only cash flow column derives `2025Q3` discrete `cfo` and `capex`
  under `DeriveDiscrete` and leaves `2025Q3` empty with a warning when `2025Q2`
  YTD/discrete is absent. The `2025Q3` year-to-date check on those rows reads
  not checkable, never passed.
- Revenue with reported discrete figures for `2025Q1..Q3` and only a full-year
  figure for 2025 derives `2025Q4` and leaves the three reported quarters
  unchanged. Its availability date is that of the annual report.
- Cover pinned starts and curve shifts, plus a two-retirement, two-issue
  group immediately before, on and after the new forecast start. Verify
  an executed group cannot fund twice, and an unresolved group leaves the
  prior snapshot intact. Replay both sides of a restatement publication,
  using the kept prior model before it and the rolled model after it. Verify
  unchanged pre-publication values and missingness.

---

## R4 · Roll-forward variance, outlook-shift attribution, and downstream analytics handoff

**Depends on:** R3.

**Owning files:**

- New: `finstack-quant/statements-analytics/src/analysis/scenarios/roll_forward_variance.rs`
- [finstack-quant/statements-analytics/src/analysis/scenarios/variance.rs](../../../finstack-quant/statements-analytics/src/analysis/scenarios/variance.rs) (reuse `run_variance`, `variance_bridge`)
- [finstack-quant/statements-analytics/src/analysis/backtesting.rs](../../../finstack-quant/statements-analytics/src/analysis/backtesting.rs) (reuse `backtest_forecast`)
- [finstack-quant/statements-analytics/src/analysis/credit/verified_covenants.rs](../../../finstack-quant/statements-analytics/src/analysis/credit/verified_covenants.rs)
- [finstack-quant/statements-analytics/src/analysis/valuation/orchestrator.rs](../../../finstack-quant/statements-analytics/src/analysis/valuation/orchestrator.rs)
- [finstack-quant/statements-analytics/src/analysis/mod.rs](../../../finstack-quant/statements-analytics/src/analysis/mod.rs)
- [finstack-quant/statements-analytics/src/schema/registry.rs](../../../finstack-quant/statements-analytics/src/schema/registry.rs)
- Python & WASM `statements_analytics` bindings + `parity_contract.toml`

### Proposed API and contract

| Rust (`finstack_quant_statements_analytics::analysis`) | Python (`statements_analytics.*`) | WASM (`statements_analytics.*`) | Return |
| --- | --- | --- | --- |
| `roll_forward_variance(prior_model, rolled_result, spec)` | `roll_forward_variance(...)` | `rollForwardVariance(...)` | `RollForwardVarianceReport` |

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RollForwardVarianceSpec {
    /// Metrics/nodes to compare. When empty, defaults to all taxonomy items
    /// and `fin.*` metrics present in both models.
    #[serde(default)]
    pub metrics: Vec<String>,
    /// Newly closed periods (actual vs. prior forecast). When empty, inferred
    /// as periods that are forecast in `prior_model` and actual in `rolled_model`.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub closed_periods: Vec<PeriodId>,
    /// Remaining forecast periods overlapping both models (outlook shift).
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub forecast_periods: Vec<PeriodId>,
    /// Optional covenant specifications compared on prior vs. rolled results.
    #[serde(default)]
    pub covenants: Vec<StatementCovenantSpec>,
    /// Optional DCF requests evaluated on prior vs. rolled models.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prior_dcf: Option<CorporateDcfRequest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rolled_dcf: Option<CorporateDcfRequest>,
    /// Optional driver IDs for `variance_bridge` decomposition on a target metric.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bridge_target: Option<String>,
    #[serde(default)]
    pub bridge_drivers: Vec<String>,
}
```

`RollForwardVarianceReport` exposes:

- `actual_vs_forecast: VarianceReport` (actual in rolled minus prior forecast
  on `closed_periods`, with exact `abs_var` and `variance_fraction`).
- `outlook_shift: VarianceReport` (re-anchored forecast in rolled minus prior
  forecast on `forecast_periods`).
- `restatement_impact: Option<VarianceReport>` (when `AcceptLatest` modified
  prior actual periods).
- `forecast_accuracy: IndexMap<String, ForecastMetrics>` (when multiple closed
  periods are evaluated, delegating directly to `backtest_forecast`).
- `bridge: Option<BridgeChart>` (delegating directly to `variance_bridge` when
  `bridge_target` is set).
- `covenant_shift: Option<Vec<CovenantShiftRow>>` (prior vs. rolled headroom,
  breach status, and first-breach period per covenant).
- `valuation_shift: Option<ValuationShiftSummary>` (prior vs. rolled enterprise
  value, equity value, and implied share price).
- Tabular exports (`to_actual_vs_forecast_table`, `to_outlook_shift_table`,
  `to_restatements_table`) following the unified Arrow/pandas/polars Python
  contract and plain JS objects in WASM.

### Design invariants and pitfalls

- Zero duplicated variance, error-metric, covenant, or DCF formulas: delegate
  directly to `run_variance`, `variance_bridge`, `backtest_forecast`,
  `forecast_statement_covenants`, and `evaluate_dcf_from_results`.
- Compare only periods present in both models; newly appended periods appear
  only in the rolled model's evaluation, never as zero-baseline variance rows.
- Preserve currency/unit safety: never mix differing currencies when computing
  `abs_var` or `valuation_shift`.

### Exit criteria

- On a fixed `2025Q2 → 2025Q3` roll-forward fixture, `actual_vs_forecast`
  matches independent `run_variance` output exactly on `2025Q3`,
  `outlook_shift` matches on `2025Q4..2026Q2`, and `covenant_shift` correctly
  reports an earlier or cleared breach when actual EBITDA misses or beats
  prior forecast.
- `valuation_shift` matches independent `evaluate_dcf_from_results` calls on
  both models to within exact equality.

---

## R5 · Authoring ergonomics, parser-caption metadata, and end-to-end validation

**Depends on:** [AI-CONTROLLABILITY](AI-CONTROLLABILITY-2026-12-31.md) S1, R3, R4.

**Owning files:**

- [finstack-quant/core/src/schema/compact.rs](../../../finstack-quant/core/src/schema/compact.rs) (and S1 `skeleton.rs`)
- [finstack-quant/statements/src/source/table.rs](../../../finstack-quant/statements/src/source/table.rs)
- [finstack-quant/statements/src/source/markdown.rs](../../../finstack-quant/statements/src/source/markdown.rs)
- New notebook under `finstack-quant-py/examples/notebooks/04_statement_modeling/`
- [AI-SKILLS-2026-12-31.md](AI-SKILLS-2026-12-31.md) (`T11`–`T12` task additions when R5 runs)

### Proposed API and contract

1. **Optional-property pruning (`omit_fields`) on `"skeleton"`.** Plug
   `omit_fields: Option<&[&str]>` into the `SchemaViewOptions` pipeline that
   [AI-CONTROLLABILITY](AI-CONTROLLABILITY-2026-12-31.md) `S1` builds in
   `core/src/schema`, reusing its `$defs` GC and tree walker, so callers using Path B
   (direct `FinancialModelSpec` authoring without debt schedules) can request
   `schema.get("financial_model_spec.schema.json", profile="skeleton", omit_fields=["capital_structure"])`
   and drop the debt definitions from a **504 KB** schema (249 `$defs`). Set the
   target size from the S1 prototype.
2. **Parser caption & page metadata on `SourceSection`.** Add optional,
   informational-only fields on
   [`SourceSection`](../../../finstack-quant/statements/src/source/table.rs):
   - `caption: Option<String>` (e.g., `"($ in thousands)"`, populated by
     `SourceTable::from_markdown` from non-heading prose lines between the
     section heading and its table header).
   - `page: Option<u32>` (optional 1-based page number passed by external PDF
     parsers via JSON).
   Rust never auto-infers `scale`, `currency`, or `number_format` from
   `caption`; the field exists purely so an LLM reading `SourceTable` JSON
   sees the unit note beside the table headers.
3. **End-to-end runnable notebook.** Add a notebook covering the full lifecycle:
   parsed markdown initial report → `preflight_import` → `import_mapped` →
   `extend_periods` + `OverlayForecasts` `working_capital` template +
   `SetForecast` → Q3 filing with renamed row, comparative restatement, and 9M
   YTD-only cash flows → `roll_forward_mapped` → `roll_forward_variance` +
   updated covenant and DCF analysis.
4. **Agent-evaluation benchmarks (`T11`–`T12`).** Extend
   [AI-SKILLS-2026-12-31.md](AI-SKILLS-2026-12-31.md) with two end-to-end
   statement tasks measuring LLM reliability before and after R1–R4:
   - `T11`: Build a corporate statement model from parsed markdown + layer
     forecasts and report projected leverage and DCF equity value.
   - `T12`: Roll a prior model forward one quarter from a new filing (including
     one renamed row and one restatement), report actual-vs-prior-forecast
     variance, outlook shift, and updated covenant breach status.

### Design invariants and pitfalls

- `omit_fields` may remove only **optional** properties (not in `required`);
  reject attempts to omit required fields so skeleton views never mislead
  authors about mandatory keys.
- `SourceSection.caption` and `page` use `#[serde(default, skip_serializing_if = "Option::is_none")]`
  so existing `SourceTable` JSON documents stay valid without modification.

### Exit criteria

- `financial_model_spec.schema.json` rendered with `profile = "skeleton"` and
  `omit_fields = ["capital_structure"]` meets the size set from the AI-S1
  prototype and is rejected by `ValidatorCache` as a validation root.
- `SourceTable::from_markdown` captures `($ in thousands)` on `caption` in
  [source_to_standard.ipynb](../../../finstack-quant-py/examples/notebooks/04_statement_modeling/source_to_standard.ipynb)'s
  fixture without altering any parsed cell or mapping behavior.
- The new end-to-end notebook passes `run_all_notebooks.py`.

---

## Open design decisions

Resolve each choice before starting the owning slice:

1. **Persisted taxonomy identity on `FinancialModelSpec` (R1).** Choose between:
   - *(a)* A dedicated optional top-level `taxonomy: Option<String>` field
     (validated against schema and included in `content_hash`), or
   - *(b)* Storing the taxonomy id inside `meta["taxonomy"]` (no top-level
     field change, looser validation).
2. **Template forecast overlay mechanism (R1).** Choose between:
   - *(a)* Adding the 0-arg `is_actual()` DSL predicate and wrapping overlaid
     nodes as `if(is_actual(), <existing>, <template>)` (recommended — keeps
     genuinely missing historical actuals missing), or
   - *(b)* Using `coalesce(<existing>, <template>)` (zero DSL change, but
     silently fills missing actuals with the forecast formula).
3. **Additive new row across filing epochs (R3).** When a new filing adds an
   extra row that sums into an existing item alongside a continuing row (e.g.,
   `src.income.restructuring` joining `src.income.sga` inside `opex` starting
   in `2025Q3`), choose between:
   - *(a)* A DSL period-bound predicate (e.g., `period_ge("2025Q3")`) so the
     formula evaluates `src.sga + if(period_ge("2025Q3"), src.restructuring, 0)`
     without hiding missing cells before `2025Q3` or after,
   - *(b)* Explicit epoch-scoped evaluation metadata on `NodeSpec`, or
   - *(c)* Requiring the updated mapping to state explicit zeros or a separate
     item id for the new line.
4. **Default `CurvePctRollPolicy` (R3).** Choose between `Reject` (default
   proposed above — zero silent shifts) vs. `TrimLeading` with a warning.
5. **Grouped refinancing at the R3 cutoff.** Review mandatory
   reconciliation of executed groups and rejection of unknown outcomes.
   Decide whether to permit `DropUnexecutedWithWarning` for a documented
   non-execution. Default to rejection pending approval.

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
