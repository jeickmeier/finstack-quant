# Library-wide UI presentation contracts (forms, tables, and charts)

31 December 2026 · **Proposed** · Rust, Python and WASM library surfaces ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
Companion to [AI controllability](AI-CONTROLLABILITY-2026-12-31.md)

This plan adds a thin, Rust-owned, renderer-agnostic presentation contract
layer across all 17 existing domain crates (`analytics`, `attribution`,
`calibration`, `cashflows`, `core`, `covenants`, `curve_fit`, `econ`, `factor`,
`features`, `margin`, `models`, `portfolio`, `scenarios`, `statements`,
`statements-analytics`, and `valuations`) plus the upcoming `backtest` crate.
It lets external UI component libraries construct **input forms**, **result
tables**, and **result charts** across the whole library without duplicating
financial semantics, unit rules, or data-shaping logic in TypeScript.

All new names, profiles, structs, enums, traits, and defaults below are
proposals. Existing [accepted decisions](../../decisions/README.md) and
[workspace contracts](../../CONTRACTS.md) remain authoritative until a slice
is approved and implemented.

## Non-goals

- No UI components, React/Vue/Svelte widgets, CSS themes, or JavaScript
  charting libraries in this repository (preserves
  [AGENTS.md](../../../AGENTS.md) and
  [ADR 0050](../../decisions/standards/0050-charts-on-the-objects-they-draw.md)).
- No hand-authored parallel UI schema files that can drift from Rust serde
  types (preserves
  [ADR 0012](../../decisions/standards/0012-serialized-contracts.md)).
- No backward-compatibility shims, deprecated aliases, or duplicated
  financial/formatting logic in Python or WASM bindings.
- No references from `finstack-quant/`, `finstack-quant-py/`, or
  `finstack-quant-wasm/` to `docs-site/` (enforced by
  `scripts/checks/check_docs_boundary.py`).
- No overloading of [AI controllability](AI-CONTROLLABILITY-2026-12-31.md)'s
  `"skeleton"` profile: `"skeleton"` strips enum lists and bounds for LLM
  token compression, whereas UI forms require full enum choices, defaults,
  bounds, and discriminators.

## Shared AI and UI contract boundary

Semantic metadata (units, reference categories, input widgets, market-factor
categories, and operation descriptors) is defined **once** in Rust so AI agents
and external UI libraries consume the same source of truth with zero
duplication:

| Concern | Shared canonical primitive (defined once) | AI view ([AI controllability](AI-CONTROLLABILITY-2026-12-31.md)) | UI view (this plan) |
| --- | --- | --- | --- |
| Units & scaling | `core/base::QuantityUnit` (replaces `valuations/core::MetricUnit`) + canonical `x-finstack-unit` | Preserved in `"skeleton"`, reused in `S6` summaries and `S7b` `llms.txt` | Preserved in `"form"`, `TableColumnPresentation.unit`, and `ChartAxis.unit` |
| References & widgets | Canonical `x-finstack-ref` (typed with `MarketFactorCategory`) and `x-finstack-widget` on Rust types | Preserved in `"skeleton"` so agents see exact curve/calendar/expression types without verbose prose | Drives typed pickers and domain editors in `"form"` |
| Layout hints | `x-finstack-group`, `x-finstack-order`, `x-finstack-tier` | Stripped from `"skeleton"` to save tokens | Kept in `"form"` for sections, ordering, and progressive disclosure |
| Market-factor categories | `core/base::MarketFactorCategory` (`discount_curve`, `forward_curve`, `hazard_curve`, `inflation_curve`, `price_curve`, `base_correlation`, `vol_surface`, `vol_cube`, `fx_surface`, `credit_index`, `scalar`, `series`, `fx_pair`) | `MissingDependency.category` in `S3` `DependencyAudit` + `MarketContext::inventory()` | `x-finstack-ref` targets + `MarketContext::inventory()` picker catalogs |
| Schema view pipeline | Single `core/schema` visitor engine (`SchemaViewOptions`: `prune_tags`, `omit_fields`, `collapse_unions`, `$defs` GC, `clean_description`) | `"skeleton"` preset (`S1` `prune_tags`, `R5` `omit_fields`, strips examples/layout/titles, collapses large leaf enums) | `"form"` preset (`U1` keeps full enums/bounds/defaults/layout, generates `title`s, optional `collapse_unions`) |
| Tables & summaries | `TableEnvelope` with typed `TableColumnPresentation` (`unit`, `currency_column`, `format`, `aggregation`) | Complements `S6` `.summary()` KPIs with unambiguous unit/currency safety | Drives data-grid formatting, safe rollups, and hierarchy rendering |
| Discovery & operations | `schema.operations()` + `DataSlotSpec` (`U6`) | `S7a` `schema.capabilities()` points to `operations()` after U6. `docs-site/gen/build_llms.py` reads `operations()` + canonical `x-finstack-*` metadata | Discovers multi-argument inputs, option catalogs, table exports, and `chart_views` |

## Measured baseline and gap summary

| Area | Measured baseline | Gap blocking external UI libraries |
| --- | --- | --- |
| Whole-library schema corpus | **1,087** checked-in schemas across 17 domain crates (**513** input, **453** output, **121** component): `econ` **493** (240 in / 253 out), `valuations` **161** (96 / 36 / 29), `models` **128** (66 / 35 / 27), `statements-analytics` **91** (36 / 36 / 19), `portfolio` **61** (28 / 30 / 3), `margin` **28** (11 / 13 / 4), `statements` **23** (13 / 8 / 2), remaining 10 crates **102** (23 / 48 / 31). | Hand-maintaining separate UI schemas for 513 inputs would drift immediately; metadata must be derived from Rust types and shared profiles. |
| Form metadata (85,655 properties audited) | **`0`** `x-*` keywords and **`0 / 85,655`** property `title`s. **`1,996`** descriptions contain raw Rustdoc markup (`` ```rust `` fences, ``[`Type`]`` links, `# Arguments`, `# Standards References` — e.g., [`valuation_result.schema.json`](../../../finstack-quant/valuations/schemas/results/1/valuation_result.schema.json)). Only **`5,932`** (~6.9%) properties carry `default` and **`6,814`** (~8.0%) carry `minimum`/`maximum`. | Forms show raw `snake_case` names, leak Rustdoc prose into tooltips, and cannot distinguish decimal rates vs basis points vs percent of par. `Id` fields (`discount_curve_id`, `credit_curve_id`, `settlement_calendar_id` in [`bond.schema.json`](../../../finstack-quant/valuations/schemas/instruments/1/fixed_income/bond.schema.json)) carry no picker target. |
| Large unions & multi-argument APIs | [`portfolio_spec.schema.json`](../../../finstack-quant/portfolio/schemas/portfolio/1/portfolio_spec.schema.json) (**29,646** lines) and [`financial_model_spec.schema.json`](../../../finstack-quant/statements/schemas/statements/1/financial_model_spec.schema.json) (**12,369** lines) inline the entire 79-variant `InstrumentJson` union. `econ` passes observation arrays/matrices separately from JSON `*Spec` structs. | Form builders choke on 12k–30k-line inline unions and cannot discover non-JSON arguments (series, matrices, `MarketContext`, `as_of`, prior results) from a single input schema. |
| Table metadata & coverage | **`308`** `TableEnvelope::new` calls across Rust (**`221`** WASM `TableEnvelope` references), but only **`101`** `.with_role()` and **`57`** `.with_metadata()` calls. Crates with **`0`** `.with_role()` calls: `valuations` (29), `models` (49), `factor` (17), `scenarios` (9), `attribution` (7), `cashflows` (5), `curve_fit` (5), `calibration` (4), `covenants` (4). `econ` has only **`4`** `TableEnvelope::new` calls across **253** outputs. | [`TableColumn.metadata`](../../../finstack-quant/core/src/table.rs) is untyped and carries no `label`, `unit`, `currency`, `currency_column`, `format`, or `aggregation` contract. Grids cannot prevent summing yields or mixed currencies. Some table projections (e.g., [`tables.forecast_grid`](../../../finstack-quant-py/finstack_quant/reporting/tables.py)) exist only in Python. |
| Chart projections | **`44`** Python chart modules under [`finstack_quant/reporting/plots/`](../../../finstack-quant-py/finstack_quant/reporting/accessors.py) ([ADR 0050](../../decisions/standards/0050-charts-on-the-objects-they-draw.md)) encode data-shaping, tenor/strike ordering, and unit/currency guards (e.g., [`_metrics.py`](../../../finstack-quant-py/finstack_quant/reporting/plots/_metrics.py) blocking mixed currencies/units and distinguishing `decimal` vs `percent`). Only `valuations`' [`MetricMetadata`](../../../finstack-quant/valuations/src/pricer/catalog.rs) lifts coordinate decoding and units into Rust. | External JS/TS chart libraries have no Rust/WASM access to plottable views, canonical series/bucket/waterfall shaping, or currency/unit safety checks, forcing them to reimplement financial rules in TypeScript. |

### Per-domain `TableEnvelope` baseline

| Crate | `TableEnvelope::new` | `.with_role()` | Schema count (in / out / comp) |
| --- | ---: | ---: | --- |
| `analytics` | 12 | 2 | 15 (2 / 5 / 8) |
| `attribution` | 7 | 0 | 7 (4 / 3 / 0) |
| `calibration` | 4 | 0 | 15 (1 / 2 / 12) |
| `cashflows` | 5 | 0 | 15 (2 / 3 / 10) |
| `core` | 21 | 8 | 10 (3 / 7 / 0) |
| `covenants` | 4 | 0 | 10 (4 / 6 / 0) |
| `curve_fit` | 5 | 0 | 4 (2 / 2 / 0) |
| `econ` | 4 | 13 | 493 (240 / 253 / 0) |
| `factor` | 17 | 0 | 14 (3 / 7 / 4) |
| `features` | 1 | 0 | 5 (1 / 1 / 3) |
| `margin` | 24 | 4 | 28 (11 / 13 / 4) |
| `models` | 49 | 0 | 128 (66 / 35 / 27) |
| `portfolio` | 51 | 31 | 61 (28 / 30 / 3) |
| `scenarios` | 9 | 0 | 7 (1 / 6 / 0) |
| `statements` | 18 | 29 | 23 (13 / 8 / 2) |
| `statements-analytics` | 41 | 9 | 91 (36 / 36 / 19) |
| `valuations` | 29 | 0 | 161 (96 / 36 / 29) |
| `arrow-interchange` *(export helper)* | 7 | 5 | — |
| **Total** | **308** | **101** | **1,087 (513 / 453 / 121)** |

## Delivery order and architectural rules

In [Wave 1](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) deliver three
usable increments. [Core](CORE-CRATE-SPLIT-2026-12-31.md) paths below
describe the candidate split. Where extraction is deferred, use the
corresponding existing module. Start U2–U5 in Wave 4 as domains stabilize
and complete them in Wave 5 before U6 and the final AI documentation.

| Slice | Owning crates | Depends on | Primary deliverable |
| --- | --- | --- | --- |
| **U1a** | Core, Valuations Core, bindings | Decisions 1–2 | Units, typed tables, factor categories and inventory on one priced bond |
| **U1b** | Core schema, codec, bindings | U1a, decision 3, schema ownership | Checked semantic annotations and a shared visitor with AI-S1 |
| **U1c** | Core, market data, bindings | U1b, decision 4 | One complete discount-curve table and chart through Rust, Python and WASM |
| **U2** | `core/market-data`, `valuations`, `models`, `cashflows`, `calibration`, `scenarios`, `curve_fit`, bindings | U1c, domain stabilization | Form annotations, `TableColumnRole` + presentation metadata, and `ChartViews` across pricing, market data, models, calibration, and scenarios |
| **U3** | `statements`, `statements-analytics`, `covenants`, bindings | U1c, `STATEMENTS-LLM-WORKFLOW` R3–R4, `AI-CONTROLLABILITY` S6 | Expression/ref/subform annotations, taxonomy/template catalogs, hierarchical & status table contracts, and `ChartViews` |
| **U4** | `portfolio`, `backtest`, `attribution`, `margin`, `factor`, `analytics`, `features`, bindings | U1c, relevant PM, BT and credit results | Subform/ref/unit annotations, currency-safe non-additive table contracts, and `ChartViews` across portfolio, backtest, margin, and factor domains |
| **U5** | `econ/*`, bindings | U1c and affected Econ evidence | `DataSlotSpec` declarations, `to_table()` backfill across output families, `"form"` metadata across 240 input specs, and `ChartViews` |
| **U6** | umbrella (`finstack-quant`), `scripts/checks/`, `finstack-quant-py/finstack_quant/reporting/`, bindings | U2–U5, AI-S7a | Workspace `OperationDescriptor` manifest (`schema.operations()`), CI contract gates, and Python `reporting/plots/` convergence onto Rust `ChartDataset` |

Cross-cutting rules for every slice:

- **Rust single source of truth.** All new contract types derive `Serialize`,
  `Deserialize`, and `schemars::JsonSchema` with `#[serde(deny_unknown_fields)]`
  on inbound structs.
- **Triplet naming.** Keep names short and aligned across Rust (`snake_case`),
  Python (`snake_case`), and WASM (`camelCase`).
- **Dependency direction.** Preserve [ARCHITECTURE.md](../../../ARCHITECTURE.md):
  `core/base` holds pure presentation types with zero dependency on
  `market_data`, `jsonschema`, or domain crates; `docs-site/` reads the engine
  and never the reverse.
- **Determinism & financial honesty.** Never sum mixed currencies or
  non-additive ratios; never silently coerce unavailable `null` cells to `0`;
  sort axes numerically (tenors, strikes, horizons) in Rust rather than by
  string label.
- **Test discipline.** Follow
  [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code):
  invoke production APIs with explicit inputs and verify unmodified outputs
  against fixed, independently justified expectations.

---

## U1 · Core presentation primitives, `"form"` schema profile, and option catalogs

Deliver U1a → U1b → U1c independently. Each increment ships with its
own production examples, bindings, parity entries and verification. Keep
the chart vocabulary limited to the curve pilot until its acceptance
criteria pass. U1a uses typed result metadata only. Wait for codec
support in U1b before annotating canonical schemas. Extend the vocabulary below only with a domain consumer.

**Owning files:**

- Candidate `finstack-quant/core/base/src/units.rs` *(new)*,
  `finstack-quant/core/base/src/table.rs` *(from
  [`core/src/table.rs`](../../../finstack-quant/core/src/table.rs))*,
  `finstack-quant/core/base/src/chart.rs` *(new)*
- Candidate `finstack-quant/core/schema/src/form.rs` *(new)*,
  `finstack-quant/core/schema/src/compact.rs` *(from
  [`core/src/schema/compact.rs`](../../../finstack-quant/core/src/schema/compact.rs))*,
  `finstack-quant/core/schema/src/registry.rs` *(from
  [`core/src/schema/registry.rs`](../../../finstack-quant/core/src/schema/registry.rs))*,
  `finstack-quant/core/schema/src/validator.rs` *(from
  [`core/src/schema/validator.rs`](../../../finstack-quant/core/src/schema/validator.rs))*
- Candidate `finstack-quant/core/market-data/src/context/inventory.rs` *(new,
  beside
  [`core/src/market_data/context/market_context.rs`](../../../finstack-quant/core/src/market_data/context/market_context.rs))*
- [`finstack-quant/valuations/core/src/metrics/ids/unit.rs`](../../../finstack-quant/valuations/core/src/metrics/ids/unit.rs)
  *(replaces local `MetricUnit` with `core/base::QuantityUnit`)*
- [`finstack-quant/src/schema.rs`](../../../finstack-quant/src/schema.rs)
- [`finstack-quant-wasm/codec/schema.mjs`](../../../finstack-quant-wasm/codec/schema.mjs)
  *(verify `x-*` passthrough)*,
  [`finstack-quant-wasm/src/api/schema.rs`](../../../finstack-quant-wasm/src/api/schema.rs),
  [`finstack-quant-wasm/exports/schema.js`](../../../finstack-quant-wasm/exports/schema.js),
  [`finstack-quant-wasm/exports/domainSchema.js`](../../../finstack-quant-wasm/exports/domainSchema.js)
- Corresponding Python bindings and `.pyi` stubs

### Proposed API and contract

1. **`QuantityUnit` and `MarketFactorCategory` in `core/base`.**
   - Promote and generalize
     [`MetricUnit`](../../../finstack-quant/valuations/core/src/metrics/ids/unit.rs)
     into `core/base` so both input schemas and table/chart/summary outputs
     share one unit vocabulary (remove the duplicate enum in `valuations/core`,
     no alias): `Currency`, `Decimal`, `BasisPoints`, `Percent`, `Years`,
     `PricePoints`, `IndexPoints`, `FxRate`, `CurrencyPerUnit`, `Count`,
     `Dimensionless`, `Unknown`.
   - Define one `MarketFactorCategory` enum in `core/base` (`discount_curve`,
     `forward_curve`, `hazard_curve`, `inflation_curve`, `price_curve`,
     `base_correlation`, `vol_surface`, `vol_cube`, `fx_surface`,
     `credit_index`, `scalar`, `series`, `fx_pair`) shared by canonical
     `x-finstack-ref` values, `MarketContext::inventory()`, and
     [AI controllability](AI-CONTROLLABILITY-2026-12-31.md) `S3`
     `DependencyAudit` (eliminating a separate `DependencyCategory` enum).
2. **Typed table presentation contract in `core/base/src/table.rs`.** Add
   optional typed metadata alongside existing `TableColumn.role` and
   `TableEnvelope.metadata` (see Open Decision #1):

   ```rust
   #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
   #[serde(deny_unknown_fields)]
   pub struct TableColumnPresentation {
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub label: Option<String>,
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub unit: Option<QuantityUnit>,
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub currency: Option<String>,
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub currency_column: Option<String>,
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub format: Option<TableFormatHint>, // Money, Percent, Bps, Signed, Date, Integer, PValue, Status, Text
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub aggregation: Option<TableAggregation>, // Sum, None, WeightedAvg
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub sort_key: Option<String>,
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub group: Option<String>,
   }

   #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
   #[serde(deny_unknown_fields)]
   pub struct TableHierarchy {
       pub row_id_column: String,
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub parent_column: Option<String>,
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub indent_column: Option<String>,
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub is_total_column: Option<String>,
   }

   #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
   #[serde(deny_unknown_fields)]
   pub struct TablePresentation {
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub title: Option<String>,
       pub layout: TableLayout, // Flat, Long, Wide, Matrix, Hierarchy
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub hierarchy: Option<TableHierarchy>,
       #[serde(default, skip_serializing_if = "Option::is_none")]
       pub caption: Option<String>,
   }
   ```

3. **Canonical semantic annotations + shared `SchemaViewOptions` pipeline (`"form"` view).**
   - Emit semantic annotations (`x-finstack-unit`, `x-finstack-ref`,
     `x-finstack-widget`) directly from Rust types (`schemars` extensions) onto
     the **canonical** schemas (`"canonical"` and `"bundled"`), not only inside
     `"form"`. That lets AI `"skeleton"` views (`S1`) inherit exact unit/scale
     and reference-category metadata automatically while stripping UI-only
     layout annotations (`x-finstack-group`, `x-finstack-order`,
     `x-finstack-tier`) and generated `title`s.
   - Consolidate `"compact"`, `"skeleton"` (`S1` `prune_tags`, `R5`
     `omit_fields`), and `"form"` (`U1` `collapse_unions`) on **one** Draft
     2020-12 visitor pipeline in `core/schema` (`SchemaViewOptions`, `$defs`
     GC, and shared `clean_description` Rustdoc stripper).
   - For the `"form"` preset (`x-finstack-view: "form-v1"`):
     - Preserve full enum lists, bounds, defaults, patterns, layout hints, and
       `oneOf` discriminators (never collapse leaf enums).
     - Deterministically generate human `title`s from `snake_case` field and
       variant names using a shared financial acronym table (`PV`, `DV01`,
       `CS01`, `OAS`, `IRR`, `EBITDA`, `FX`, `VAR`, `VECM`, `GARCH`, `CDS`,
       `CLO`, `CMBS`, `ABL`, `ISDA`, `SOFR`, `YTM`, `WAL`, `WAM`, `LGD`, `PD`,
       `EAD`, `SIMM`, `FRTB`, `DCF`, `LBO`, `PIK`, `TV`, `FCF`, `NPV`).
     - Run `clean_description` to strip Rustdoc-only markup (`` ```rust ``
       fences, ``[`Type`]`` intra-doc links, `# Arguments`, `# Examples`,
       `# Standards References`) into clean plain-text tooltips.
     - Support optional `collapse_unions` emitting
       `x-finstack-subform: "<domain>/<selector>"` for giant nested unions such
       as `InstrumentJson` (shrinking 12k–30k-line specs into lazy sub-form
       links).
   - Standardize the closed `x-finstack-*` annotation vocabulary in
     [the codec](../../../finstack-quant-wasm/codec/schema.mjs#L97).
     The current closed-union allowlists reject additional keys. Cover
     semantic (`x-finstack-unit`, `x-finstack-ref`, `x-finstack-widget`),
     layout (`x-finstack-group`, `x-finstack-order`, `x-finstack-tier`), and
     composition (`x-finstack-subform`).
   - Reject `"form-v1"` documents inside `ValidatorCache` via
     `compact::check_source` so validation always uses canonical schemas.
4. **Canonical chart dataset primitives in `core/base/src/chart.rs`.** Cover
   all 17 domains with 7 renderer-agnostic primitives:
   - `ChartKind`: `Line`, `Bar`, `Waterfall`, `StackedBar`, `Band`, `Matrix`,
     `Scatter`.
   - `AxisScale`: `Linear`, `Log`, `Date`, `Category`.
   - `ChartAxis`: `label`, `unit: Option<QuantityUnit>`, `currency`, `scale`,
     `format: Option<TableFormatHint>`.
   - `ChartEncoding`: column-name bindings (`x`, `y`, `series`, `lower`, `upper`,
     `value`, `step_kind`, `label`, `error_low`, `error_high`), validated at
     construction to reference existing columns in `data`.
   - `ChartViewDescriptor`: `id`, `title`, `kind`, `description`, `default`,
     optional `options_schema` selector.
   - `ChartDataset`: `view_id`, `title`, `kind`, `data: TableEnvelope`,
     `encoding: ChartEncoding`, `x_axis: ChartAxis`, `y_axis: ChartAxis`,
     `color_axis: Option<ChartAxis>`, `warnings: Vec<String>`.
   - `ChartViews` trait: `chart_views(&self) -> Vec<ChartViewDescriptor>` and
     `chart_dataset(&self, view_id: &str) -> Result<ChartDataset>` (with
     parameterized views taking a typed options struct where needed).
5. **Option-catalog endpoints.**
   - `MarketContext::inventory(&self) -> MarketInventory` returning sorted IDs
     keyed by `MarketFactorCategory` (serving both UI form pickers and
     [AI controllability](AI-CONTROLLABILITY-2026-12-31.md) `S3` market
     discovery).
   - Uniform catalog helpers in Rust, Python, and WASM for closed runtime
     registries: calendars, currencies, day counts, business-day conventions,
     and compounding conventions (reusing existing `valuations` model/metric
     catalogs).

### Design invariants and pitfalls

- U1b must first teach both closed-object and branch allowlists to
  recognize the approved semantic annotations. Verify the unchanged and
  annotated `CalibrationStep` and `ImpairedEclOutcome` unions through
  `createWireCodec`. Require identical valid results and rejection of
  unknown fields, invalid tags and unsupported constraints. Keep all
  canonical assertions intact and reject authoring views as validator
  roots. Only canonical and bundled documents carry validation authority.
- `ChartDataset::new` rejects encodings pointing to nonexistent columns or
  mismatched units/currencies on a shared quantitative axis.
- Use the bundled schema for payload checks. Validate layout and subform
  links separately. Never lower a collapsed view as a complete validator.

### Exit criteria

- U1a reports the same metric units and referenced factor IDs on all hosts.
- U1c exposes the same ordered curve data, units, nulls and axis labels on
  all hosts. Exercise a missing column and incompatible axis units. Verify
  the Python plot consumes the Rust dataset before any further rollout.
- `schema.get("bond.schema.json", "form")` emits clean titles, zero raw
  Rustdoc fences/links, full enum lists, and `ValidatorCache` rejects it.
- `schema.get("portfolio_spec.schema.json", "form")` with `collapse_unions`
  replaces inline `InstrumentJson` with `x-finstack-subform`.
- `QuantityUnit`, `MarketFactorCategory`, `TableColumnPresentation`,
  `TablePresentation`, `ChartDataset`, `ChartViewDescriptor`, and
  `MarketInventory` are registered in `core::schema::ARTIFACTS` with validated
  examples and generated TS types.
- `MarketContext.inventory()` matches every inserted factor across Python and
  WASM.

---

## U2 · Valuation, markets, models, cashflows, calibration, scenarios, and curve-fit adoption

**Depends on:** U1c and stabilization of `valuations`, `models`, and
`scenarios`.

**Owning files:**

- `finstack-quant/core/market-data/src/` (`table_exports.rs`, curves, surfaces)
- `finstack-quant/valuations/` (`core/`, instruments, pricer, results)
- `finstack-quant/models/src/`, `finstack-quant/cashflows/src/`
- `finstack-quant/calibration/src/`, `finstack-quant/scenarios/src/`,
  `finstack-quant/curve_fit/src/`
- Corresponding Python and WASM bindings

### Proposed API and contract

- **Form annotations:** Emit `x-finstack-ref` on curve/surface/calendar/index
  `Id` fields, `x-finstack-unit` on rate/spread/vol/strike/tenor fields, and
  `x-finstack-group` + `x-finstack-tier: "advanced"` on override, MC, PDE, and
  structural-credit blocks.
- **Table contracts:** Populate `TableColumnRole` and
  `TableColumnPresentation` across every `to_table()` in `core/market-data`,
  `cashflows`, `models`, `valuations`, `calibration`, `scenarios`, and
  `curve_fit` (closing the `0` `.with_role()` gap across 113 `TableEnvelope::new`
  call sites).
- **Chart views:** Implement `ChartViews` on:
  - Market curves/surfaces: `DiscountCurve`, `ForwardCurve`, `HazardCurve`,
    `InflationCurve`, `PriceCurve`, `VolSurface`, `VolCube`,
    `FxDeltaVolSurface`, `BaseCorrelationCurve`, `PublishedCurve`.
  - Valuation & cashflows: `ValuationResult` (`key_rate_dv01`, `cs01`,
    `bucketed_cs01`, `theta_carry_bridge`, backed directly by
    [`MetricMetadata`](../../../finstack-quant/valuations/src/pricer/catalog.rs)
    and `MetricCoordinate` with Rust-enforced single-currency/single-unit
    guards), `CashFlowSchedule` (`cashflows_by_kind` stacked timeline),
    `RiskLadder`, `CalibrationResult` (fit residuals), `PricingCapture`
    summaries, and scenario comparison reports.

### Design invariants and pitfalls

- Reuse `MetricMetadata` / `MetricCoordinate` for axis ordering and units;
  never re-parse `"USD-OIS::10y"` strings in chart builders.
- Keep `valuations` free of dependencies on `scenarios` or `calibration`.

### Exit criteria

- Every `TableEnvelope` in these 7 crates sets `TableColumnRole` on all columns
  and `unit`/`format` on all numeric measures.
- `ValuationResult.chart_dataset("key_rate_dv01")` sorts tenors numerically
  and rejects mixed currencies or mixed units.
- Python and WASM expose identical `chartViews()` / `chartDataset()` names.

---

## U3 · Statements, statements-analytics, and covenants adoption

**Depends on:** U1c and [STATEMENTS-LLM-WORKFLOW](STATEMENTS-LLM-WORKFLOW-AND-ROLLFORWARD-2026-12-31.md)
`R3–R4` and [AI controllability](AI-CONTROLLABILITY-2026-12-31.md) `S6`.

**Owning files:**

- `finstack-quant/statements/src/`
- `finstack-quant/statements-analytics/src/`
- `finstack-quant/covenants/src/`
- Corresponding Python and WASM bindings

### Proposed API and contract

- **Form annotations & catalogs:** Emit `x-finstack-widget: "expression"` on
  formula fields, `x-finstack-ref` (`node_id`, `period_id`, `taxonomy_id`,
  `template_id`), and `x-finstack-subform: "valuations/instrument_json"` on
  `capital_structure`. Expose taxonomy and template catalog endpoints in Rust,
  Python, and WASM.
- **Table contracts:** Upgrade `StatementResult`, `VarianceReport`,
  `RollForwardVarianceReport` (`R4`), `CheckReport`, `NormalizationResult`,
  `CorporateValuationResult`, `DcfSensitivityGridResult`,
  `CapitalStructureSummary`, and covenant assessment/forecast/cushion tables
  to `TablePresentation`:
  - `layout: Hierarchy` with `row_id_column`, `indent_column`, and
    `is_total_column` for statement trees.
  - `group` tags distinguishing `actual` vs `forecast` periods.
  - `currency_column` on mixed-currency rows and `format: Status` on
    pass/breach/warning columns.
  - `aggregation: None` on margins, multiples, growth rates, and ratios.
- **Chart views:** Implement `ChartViews` for statement period bars,
  variance & roll-forward waterfall bridges, DCF sensitivity heatmaps,
  capital-structure stacks, and covenant cushion/headroom charts.

### Design invariants and pitfalls

- Statement formulas and totals remain strictly Rust-evaluated; tables never
  recompute subtotals from rounded display strings.
- Keep `statements` independent of `statements-analytics`.

### Exit criteria

- `StatementResult.to_table()` emits `TableLayout::Hierarchy` with actual vs
  forecast column groups and `aggregation: None` on ratio rows.
- `financial_model_spec.schema.json` in `"form"` mode replaces inline
  `capital_structure` instruments with `x-finstack-subform`.
- Covenant cushion/assessment tables expose `format: Status` and pass/breach
  semantics identically in Python and WASM.

---

## U4 · Portfolio, backtest, attribution, margin, factor, analytics, and features adoption

**Depends on** U1c and stabilization of the relevant PM, BT and credit results.

**Owning files:**

- `finstack-quant/portfolio/src/`, `finstack-quant/backtest/src/` *(new in
  [BACKTESTING-ENGINE](BACKTESTING-ENGINE-2026-12-31.md))*
- `finstack-quant/attribution/src/`, `finstack-quant/margin/src/`
- `finstack-quant/factor/src/`, `finstack-quant/analytics/src/`,
  `finstack-quant/features/src/`
- Corresponding Python and WASM bindings

### Proposed API and contract

- **Form annotations:** Emit `x-finstack-subform: "valuations/instrument_json"`
  on portfolio positions/candidates, `x-finstack-ref` (`entity_id`,
  `position_id`, `book_id`, `currency`), `x-finstack-unit`, and
  `x-finstack-tier`.
- **Table contracts:** Populate `TableColumnRole` + `TableColumnPresentation`
  across all 7 crates (closing `0` `.with_role()` gaps in `attribution`,
  `factor`, and `features`, and partial gaps in `margin`, `analytics`, and
  `portfolio`). Set explicit `currency_column` on position/book tables and
  `aggregation: None` on yields, Sharpe/Sortino ratios, spreads, and weights
  where partial sums are misleading.
- **Chart views:** Implement `ChartViews` for `PortfolioResult` (weights,
  exposures, entity/book rollups), attribution & Shapley waterfalls, efficient
  frontier scatter plots, VaR/ES distribution bands, correlation & stress
  heatmaps, backtest NAV/drawdown curves, FRTB/SIMM bucket bars, and factor
  risk decompositions.

### Design invariants and pitfalls

- Mixed-currency book tables never omit `currency_column` or mark native-currency
  amounts as `aggregation: Sum`.
- Keep portfolio hierarchy rollups consistent with `PortfolioResult` totals.

### Exit criteria

- `portfolio_spec.schema.json` in `"form"` mode delegates position instruments
  via `x-finstack-subform`.
- Every `TableEnvelope` across all 7 crates carries complete `role`, `unit`,
  and `aggregation` metadata.
- Backtest NAV/drawdown, attribution waterfall, and efficient frontier chart
  datasets round-trip cleanly through Rust, Python, and WASM.

---

## U5 · Econometrics (`econ/*`) data slots, tables, form metadata, and chart views

**Depends on** U1c, the chosen [Econ owners](ECON-CRATE-SPLIT-2026-12-31.md)
and [validation evidence](ECON-2026-12-31-VALIDATION.md) for affected
methods. Add each table and chart impl in the crate defining the result.

**Owning files:**

- Econ modules or extracted families retained after the pilot
  *(including table renderers derived from
  [`econ/src/reporting/render.rs`](../../../finstack-quant/econ/src/reporting/render.rs))*
- [`finstack-quant-py/finstack_quant/reporting/tables.py`](../../../finstack-quant-py/finstack_quant/reporting/tables.py)
  *(replaces Python-only `forecast_grid` with Rust `to_table()`)*
- Corresponding Python and WASM bindings

### Proposed API and contract

1. **`DataSlotSpec` declarations.** Pair each `econ` `*Spec` schema with
   explicit metadata for its separate non-JSON observation arguments:
   `series_1d`, `paired_series`, `matrix_2d`, `panel`, or `dated_series`,
   carrying shape constraints, chronological/equal-spacing requirements, and
   missing-value rules.
2. **`to_table()` / `toTable()` backfill across output families.** Close the
   `4` / `253` table gap across `econ/*` result types (keeping `null`
   unavailable cells and diagnostic reasons intact):
   - Regression & panel fits (`estimate`, `std_error`, `t_stat`, `p_value`
     with `format: PValue`).
   - Multivariate forecast grids (migrating `tables.forecast_grid` into Rust so
     Python and WASM share one implementation).
   - IRF / FEVD tables, unit-root / cointegration / stability test summaries,
     volatility/regime series, signal studies, and risk-backtest replays.
3. **Automated `"form"` metadata pass.** Apply the shared `"form"` cleanup
   and `x-finstack-unit` annotations across all **240** `econ` input schemas
   via shared newtypes/helpers rather than manual per-file prose edits.
4. **Chart views.** Implement `ChartViews` for regression fit/residuals and
   coefficient error bars, IRF and forecast fan bands, FEVD stacked bars,
   correlogram/spectrum bars, regime probabilities, rolling parameter curves,
   and signal/spread studies.

### Design invariants and pitfalls

- Unavailable test statistics, p-values, and forecasts remain `null` (never
  `0.0`), with diagnostic warnings preserved on both `TableEnvelope` and
  `ChartDataset`.
- Row-major matrices and zero-based indices follow
  [CONTRACTS.md](../../CONTRACTS.md#econometric-inputs-and-results).

### Exit criteria

- All major `econ/*` result families export typed `TableEnvelope`s with
  `TableColumnRole` and `format: PValue` where applicable.
- `tables.forecast_grid` delegates directly to the Rust/WASM `to_table()` /
  `toTable()` output.
- Every `econ` entry point exposes its `DataSlotSpec` requirements for `U6`.

---

## U6 · Workspace Operation Manifest, CI contract gates, and Python `reporting` convergence

**Depends on** U2–U5 and [AI-S7a](AI-CONTROLLABILITY-2026-12-31.md).
Publish the manifest before AI-S7b generates the discovery documents.

**Owning files:**

- [`finstack-quant/src/schema.rs`](../../../finstack-quant/src/schema.rs)
- [`scripts/checks/`](../../../scripts/checks/) *(new presentation-contract
  checker)*
- `finstack-quant-py/finstack_quant/reporting/`
- Corresponding Python and WASM bindings

### Proposed API and contract

1. **Workspace Operation Manifest.** Add schema-backed `OperationDescriptor`
   exposed via `schema.operations(domain?)` and `schema.operation(id)` across
   Rust, Python, and WASM — the single operation catalog consumed by external
   UI libraries, AI agents, and `docs-site/gen/build_llms.py` (`S7b`), while
   `schema.capabilities()` (`S7a`) remains the compact (<2 KB) top-level entry
   pointer. Link each public operation to:
   - `id`, `domain`, `summary`, and triplet names (`rust`, `python`, `wasm`).
   - `input_specs` (schema selectors), `data_slots` (`DataSlotSpec`s),
     `context_inputs` (`market_context`, `as_of`, prior result types), and
     `option_catalogs` (e.g., `applicableMetrics`, `listModelsGrouped`,
     `marketContext.inventory`).
   - `output_schema`, `table_exports`, and `chart_views`.
2. **CI contract gates in `scripts/checks/`.** Enforce:
   - `"form"` views contain no raw Rustdoc fences or intra-doc links.
     Check allowed annotation keys and resolve all subform selectors.
     Run [createWireCodec](../../../finstack-quant-wasm/codec/codec.mjs)
     on the corresponding bundled validation schemas.
   - `TableEnvelope` examples carry `TableColumnRole` on all columns and valid
     `currency_column` references.
   - `ChartDataset` examples pass encoding column-existence and axis-unit
     checks.
3. **Python `reporting/plots/` convergence.** Convert Python's Matplotlib
   helpers (starting with the phased scope decided in Open Decision #5) into
   thin renderers over Rust `ChartDataset`s, keeping Matplotlib strictly in
   Python per [ADR 0050](../../decisions/standards/0050-charts-on-the-objects-they-draw.md).

### Design invariants and pitfalls

- `OperationDescriptor` entries are generated from live registry metadata so
  they cannot drift from `facade-surface.json` or `parity_contract.toml`.
- Keep `scripts/checks/check_docs_boundary.py` passing (zero `docs-site/`
  references from engine or binding crates).

### Exit criteria

- In the full build, `schema.operations()` covers all 17 domains and
  `backtest` once shipped. In each reduced build, expose only enabled
  operations. Resolve all schema selectors and data slots and verify the
  advertised operations through that package's public facade.
- New CI checks run cleanly inside `mise run all`.
- Migrated Python `obj.plot` helpers read Rust `ChartDataset` directly and
  match existing visual/data expectations under ADR 0039.

---

## Open design decisions

Resolve each choice before starting its owning slice:

1. **`TableColumn` typed presentation storage (`U1`).** Choose between:
   - *(a)* A dedicated optional `presentation: Option<TableColumnPresentation>`
     field on `TableColumn` (and `TableEnvelope`) for strict schema/TS typing,
     or
   - *(b)* Reserved structured keys inside existing `metadata: IndexMap<String, Value>`.
2. **`QuantityUnit` cutover (`U1`).** Confirm replacing
   `valuations/core::MetricUnit` directly with `core/base::QuantityUnit` (no
   alias, per repo policy) and finalize the exact shared variant list
   (especially `Count` and any rate/spread bump descriptors).
3. **`collapse_unions` default in `"form"` profile (`U1`).** Decide whether
   `schema.get(selector, "form")` collapses nested unions above a size/variant
   threshold automatically or only when `collapse_unions` is requested.
4. **`ChartViews` binding surface (`U1`–`U5`).** Decide whether every
   plottable result class exposes `chart_views()` / `chart_dataset(view_id, options?)`
   directly (mirroring `obj.plot` in Python) or whether WASM also offers a
   single generic `chartDataset(typeTag, payload, viewId, options?)` dispatcher.
5. **Python `reporting/plots/` migration scope (`U6`).** Choose between a
   full 44-module convergence inside `U6` or migrating the highest-traffic
   domains first (`valuations`, `core`, `statements`, `portfolio`, `econ`)
   while making Rust `ChartDataset` mandatory for all newly added charts.

## Common acceptance and verification gate

For every slice:

1. Implement Rust logic and unit/integration tests following
   [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code).
2. Expose matching Python (`.pyi` stub, `pydoc!`, `__all__`) and WASM
   (`#[wasm_bindgen]`, JSDoc, `exports/*.js`) surfaces with triplet naming
   consistency.
3. Update
   [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml)
   for every added or modified public name.
4. Run `mise run gen-write` after changing any wire type, schema, binding, or
   WASM facade.
5. Run scoped checks during implementation (`mise run rust-lint-crate`,
   `mise run rust-test-crate`, `mise run python-lint`, `mise run wasm-lint`,
   `mise run slice-gate`).
6. Run `mise run all` once at completion of the full batch.
