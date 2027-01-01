# UI contract layer: units, references, forms and tables

31 December 2026, revised 1 January 2027 · **Proposed** ·
Rust, Python and WASM library surfaces ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
Companion to [AI controllability](AI-CONTROLLABILITY-2026-12-31.md)

This plan adds the facts an application cannot work out for itself: the unit of
each number, which market object an identifier refers to, how to lay out a form,
and how to format and total a table. Rust defines each fact once. AI agents and
user interfaces then read the same definitions.

**The main consumer is the existing React application, which prices through
Python on its server.** It needs the same facts in Python and WASM.

The work starts with units and references on one bond, proves forms and tables on
one example each, and only then rolls out to every domain.

All new names below are proposals. Existing
[accepted decisions](../../decisions/README.md) and
[workspace contracts](../../CONTRACTS.md) stay in force until a slice is
approved and delivered.

## Non-goals

- No UI components, widgets, themes or charting libraries in this repository,
  as [AGENTS.md](../../../AGENTS.md) requires.
- No plotting in Rust or WASM, and no chart data type there either. The owner
  confirmed on 1 January 2027 that
  [ADR 0050](../../decisions/standards/0050-charts-on-the-objects-they-draw.md)
  stands. Python draws its charts through `obj.plot`. The application draws its
  own from the tables, using the column units and roles that this plan adds.
- No separate UI schema files. Everything comes from the Rust types, following
  [ADR 0012](../../decisions/standards/0012-serialized-contracts.md).
- No aliases or compatibility layers.

## Shared with the AI plan

| Fact | Defined once as | Used by the AI plan | Used by the application |
| --- | --- | --- | --- |
| Unit and scale | `QuantityUnit` in core, and `x-finstack-unit` in schemas | Kept in the `"skeleton"` profile (S1) and in summaries (S6) | Labels and number formats |
| Market reference | `x-finstack-ref` in schemas | Kept in `"skeleton"`, so an agent sees which fields name a curve | Curve, surface and calendar pickers |
| Market object kind | The kinds of `MarketDataTarget` | Missing-dependency reports (S3) | Picker groups |
| Loaded market objects | `MarketContext::inventory()` | Market discovery (S3) | Picker choices |

The schema view code belongs to
[AI-S1](AI-CONTROLLABILITY-2026-12-31.md). It lives in
[`core/src/schema`](../../../finstack-quant/core/src/schema). This plan adds
annotations for it to carry and no second view pipeline.

## What was measured

- The workspace has **1,087** checked-in schemas: 513 input, 453 output and 121
  component.
- None of the **85,655** properties audited carries an `x-*` keyword. A reader
  cannot tell a decimal rate from basis points or percent of par except by
  reading the description.
- Fields such as `discount_curve_id` and `settlement_calendar_id` in
  [`bond.schema.json`](../../../finstack-quant/valuations/schemas/instruments/1/fixed_income/bond.schema.json)
  do not say what kind of object they name.
- **Econ tables are not the gap the first version described.** It counted 4
  calls to `TableEnvelope::new` against 253 output schemas. That counts one
  constructor. [`econ/src/tables.rs`](../../../finstack-quant/econ/src/tables.rs)
  already has 41 public table methods, including `to_fevd_table`.

## Delivery order

| Slice | Owning crates | Depends on | Deliverable |
| --- | --- | --- | --- |
| **U1a** | `core`, `valuations/core`, bindings | Decisions 1 and 2 | One unit type, one set of market kinds, and an inventory of loaded market objects |
| **U1b** | `core` schema, WASM codec, bindings | U1a | Unit and reference annotations on canonical schemas, accepted by the codec |
| **U1c** | `core`, umbrella, bindings | U1b, AI-S1, decisions 3 and 4 | `"form"` schema profile, typed table columns and lists of fixed choices |
| **U2** | Market data, valuation, models, calibration, scenarios | U1c | Forms and tables for pricing |
| **U3** | Statements and covenants | U1c, ST-R4, AI-S6 | The same for statements |
| **U4** | Portfolio, backtest, margin, factor, analytics | U1c and each crate's delivered results | The same for portfolios |
| **U5** | `econ` | U1c and Econ evidence | The same for econometrics, plus data inputs |
| **U6** | Umbrella, CI checks | U2–U5, AI-S7a | Operation list and contract checks |

Deliver U1a first. Deliver U1b with AI-S1, because S1 is its first reader.

## U1a · Units, market kinds and inventory

**Files**

- [`valuations/core/src/metrics/ids/unit.rs`](../../../finstack-quant/valuations/core/src/metrics/ids/unit.rs)
- [`core/src/market_data/bumps.rs`](../../../finstack-quant/core/src/market_data/bumps.rs)
- [`core/src/market_data/context/`](../../../finstack-quant/core/src/market_data/context)
- Python and WASM bindings

**Work**

1. **Move `MetricUnit` into core and name it `QuantityUnit`.** Keep its
   variants. Change every caller and leave no alias. Add a variant only when a
   field needs it.
2. **Reuse the market kinds that exist.** Three types already name them:
   - `MarketDataTarget` in `core/src/market_data/bumps.rs` covers curves,
     surfaces, scalars and series;
   - `MarketFactorKey` in
     [`portfolio/src/dependencies.rs`](../../../finstack-quant/portfolio/src/dependencies.rs)
     adds credit indices and FX pairs;
   - `RatesCurveKind` covers curve roles in valuations.

   Extend `MarketDataTarget` with the stores it lacks: volatility cubes, FX
   surfaces, credit indices and FX pairs. Use its `kind` names everywhere a
   category is needed. Do not add a fourth list. Check whether
   `MarketFactorKey` can then use it too.
3. **Add `MarketContext::inventory()`.** It returns the identifiers of every
   loaded object, sorted and grouped by kind. It calculates nothing.

**Done when**

- one priced bond reports the same metric units and the same referenced market
  identifiers in Rust, Python and WASM;
- `inventory()` lists every object inserted into a market that holds one of each
  kind, on all three hosts;
- no second unit type or list of market kinds remains.

## U1b · Annotations and codec support

**Files**

- Rust types in the annotated domains
- [`finstack-quant-wasm/codec/schema.mjs`](../../../finstack-quant-wasm/codec/schema.mjs)
- Python and WASM bindings

**Work**

1. **Teach the codec first.** The
   [closed-union check](../../../finstack-quant-wasm/codec/schema.mjs#L97)
   rejects keys it does not know. Allow exactly `x-finstack-unit` and
   `x-finstack-ref`.
2. **Annotate from the Rust types.** Write both keys onto the canonical and
   bundled schemas through `schemars`. Prefer one annotation on a shared type,
   such as `CurveId`, over one on each field.
   - `x-finstack-unit` holds a `QuantityUnit`.
   - `x-finstack-ref` holds a market kind, or `calendar`.
3. **Start with the bond** and its market references. U2–U5 annotate the other
   instruments and domains.

**Rules**

- Annotations never change what a schema accepts. The codec and validator give
  the same results with and without them.
- A field whose unit depends on another field says so in its description and
  takes no unit annotation.

**Done when**

- annotated and unannotated versions of the `CalibrationStep` and
  `ImpairedEclOutcome` unions pass and fail the same inputs through
  `createWireCodec`, including unknown fields and invalid tags;
- every unit and reference field on `bond.schema.json` is annotated;
- `mise run gen-check` is clean and generated TypeScript types are unchanged
  apart from comments.

## U1c · Form profile and table metadata

**Files**

- [`core/src/schema`](../../../finstack-quant/core/src/schema), beside the
  AI-S1 view code
- [`core/src/table.rs`](../../../finstack-quant/core/src/table.rs)
- [`finstack-quant/src/schema.rs`](../../../finstack-quant/src/schema.rs),
  Python and WASM bindings

**Work**

1. **Add a `"form"` schema profile** to the view pipeline that AI-S1 builds. It
   keeps every enum list, bound, default and discriminator, which `"skeleton"`
   removes. It adds:
   - a readable title for each field and variant, built from the Rust name and
     one shared list of financial acronyms;
   - descriptions without Rustdoc fences, links or section headings;
   - layout hints: `x-finstack-group`, `x-finstack-order`, `x-finstack-tier`, and
     `x-finstack-widget` where a plain input is not enough, such as a formula.

   Declare the hints on the Rust types. The generator leaves them out of the
   canonical and bundled schemas and adds them only to this view. The codec never
   reads a form view, so its two allowed keys from U1b stay as they are.
2. **Link large unions instead of inlining them.** The
   [portfolio](../../../finstack-quant/portfolio/schemas/portfolio/1/portfolio_spec.schema.json)
   and
   [statement model](../../../finstack-quant/statements/schemas/statements/1/financial_model_spec.schema.json)
   schemas are 29,646 and 12,369 lines because they inline every instrument.
   On request, replace such a union with `x-finstack-subform`, which names the
   schema to load when the user picks a type.
3. **Describe table columns.** `TableColumn` has a name, a role and untyped
   metadata. Add one optional typed field with label, `QuantityUnit`, currency
   or currency column, format, and whether the column may be summed. Add an
   optional table hierarchy: row identifier, parent, indent and total columns.
4. **List the fixed choices.** Expose calendars, currencies, day counts,
   business-day rules and compounding through one catalogue call per kind.

**Rules**

- A form view is for building a form. Validation always uses the canonical
  schema, and the validator rejects a form view.
- Never mark mixed currencies, yields, ratios or weights as summable.
- A missing value stays `null`. It never becomes zero.

**Done when**

- the bond form view has a title on every field, all enum choices and no
  Rustdoc markup;
- the portfolio form view links its instruments instead of inlining them;
- one discount-curve table and one priced-bond table carry the same column
  metadata in Rust, Python and WASM.

## U2–U5 · Roll out by domain

Each slice does the same two things for its crates: annotate the input fields and
add column metadata to every table. Ten crates set no column role today:
`attribution`, `calibration`, `cashflows`, `covenants`, `curve_fit`, `factor`,
`features`, `models`, `scenarios` and `valuations`.

| Slice | Crates | Inputs and tables |
| --- | --- | --- |
| **U2** | `core` market data, `valuations`, `models`, `cashflows`, `calibration`, `scenarios`, `curve_fit` | Curve, surface, calendar and index references. Units on rates, spreads, volatilities, strikes and tenors. Overrides and model settings in an advanced tier. |
| **U3** | `statements`, `statements-analytics`, `covenants` | Formula fields, node and period references, taxonomy and template lists. Statement hierarchy, actual and forecast groups, pass or breach status. |
| **U4** | `portfolio`, `backtest`, `attribution`, `margin`, `factor`, `analytics`, `features` | Position instruments as subforms. Entity, book and currency references. A currency column on every mixed-currency table. |
| **U5** | `econ` | The observation arrays each method takes beside its JSON options: series, pair, matrix, panel or dated series, with shape, ordering and missing-value rules. P-value formats. |

**Notes for the work**

- **U2.** Take axis order and units from
  [`MetricMetadata` and `MetricCoordinate`](../../../finstack-quant/valuations/src/pricer/catalog.rs).
  Never parse a key such as `USD-OIS::10y`. Keep `valuations` free of
  `scenarios` and `calibration`.
- **U3.** Follows ST-R4 and AI-S6, whose results it describes. Tables never
  recompute a subtotal from rounded text.
- **U4.** Annotate each crate after its portfolio, backtest or credit results
  are delivered.
- **U5.** Start by listing the `econ` results that still have no table. Most of
  the work may be done, because 41 table methods exist. Move the Python-only
  [`forecast_grid`](../../../finstack-quant-py/finstack_quant/reporting/tables.py)
  into Rust. Annotate shared types, not 240 input files by hand. Cover a method
  once its [validation evidence](ECON-2026-12-31-VALIDATION.md) passes.

**Each slice is done when** every table in its crates has a role on each column
and a unit and format on each number, every annotated reference names a market
kind or catalogue, and one form and one table per crate match on all three
hosts.

## U6 · Operation list and checks

Follows U2–U5 and [AI-S7a](AI-CONTROLLABILITY-2026-12-31.md).

1. **List the operations.** `schema.operations()` returns, for each public
   calculation, its names in the three languages, input schemas, separate data
   inputs, output schema and tables. Generate it from the live registry.
   [AI-S7b](AI-CONTROLLABILITY-2026-12-31.md) does not wait for it, and reads it
   once it exists.
2. **Check the contracts in CI.** Fail the build on Rustdoc markup in a form
   view, a layout hint in a canonical schema, an unknown annotation key, a
   subform that does not resolve, or a table column without a role.

**Done when** the operation list covers every domain in the build, each schema
it names resolves, and the new checks run in `mise run all`.

## Open decisions

1. **Market kinds.** Extend `MarketDataTarget` (recommended), or define a new
   enum in core and change all three existing types to use it.
2. **`QuantityUnit` name.** Confirm the move out of `valuations/core` and the
   new name. Every use changes in one slice.
3. **Table column metadata.** Add a typed optional field to `TableColumn`
   (recommended), or reserve keys in its existing untyped metadata.
4. **Large unions in forms.** Link them only when the caller asks (recommended),
   or automatically above a size.

## Checks for each slice

1. Implement in Rust, with tests that follow
   [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code).
2. Update the Python stubs, the WASM exports and the
   [parity ledger](../../../finstack-quant-py/parity_contract.toml) in the same
   change, then run `mise run gen-write`.
3. Run scoped checks while working, `mise run slice-gate` before the commit, and
   `mise run all` once at the end.
