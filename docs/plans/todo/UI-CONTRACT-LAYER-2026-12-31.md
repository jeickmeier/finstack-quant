# UI contract layer: units, market references and codec support

31 December 2026, revised 1 January 2027 · **Proposed** ·
Rust, Python and WASM library surfaces ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
Companion to [AI controllability](AI-CONTROLLABILITY-2026-12-31.md)

This plan adds the few facts an application cannot work out for itself: the
unit of each number, which market object an identifier refers to, and which
market objects are loaded. Rust defines each fact once. AI agents and user
interfaces then read the same definitions.

**The consumer is the existing React application, which prices through Python
on its server.** A slice starts only when that application, or the AI plan, has
a use for it.

The first version also planned a form profile, layout hints, table layouts,
chart datasets and an operation manifest for all 17 domains. Those are
[on hold](#on-hold), because nothing uses them yet.

All new names below are proposals. Existing
[accepted decisions](../../decisions/README.md) and
[workspace contracts](../../CONTRACTS.md) stay in force until a slice is
approved and delivered.

## Non-goals

- No UI components, widgets, themes or charting libraries in this repository,
  as [AGENTS.md](../../../AGENTS.md) requires.
- No charts or chart data in Rust or WASM. [ADR 0050](../../decisions/standards/0050-charts-on-the-objects-they-draw.md)
  keeps Rust free of charts and makes them Python only. Changing that needs a
  new decision that replaces it, not a plan.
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
3. **Start with the fields the application uses.** Begin with the bond and its
   market references. Add other instruments when they are needed.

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

## On hold

These return only when the application needs one for a named screen. Take the
smallest part that serves the screen and plan it then. The full earlier designs
are in this file at revision `32c3b4bc90`.

| Item | What would bring it back |
| --- | --- |
| `"form"` schema profile, generated titles and layout hints | A screen that builds an input form from a schema |
| Subform links for large unions such as `InstrumentJson` | The same, for a portfolio or a statement model |
| Column units, currencies, formats and table hierarchy on `TableEnvelope` | A grid in the application that cannot format or total a column safely |
| Domain rollout (the former U2–U5) | A named screen in that domain |
| Operation manifest (the former U6) | A caller that must discover operations at run time. [AI-S7a](AI-CONTROLLABILITY-2026-12-31.md) already lists domains and entry points. |
| Chart datasets (the former U1c and `ChartViews`) | A new decision that replaces ADR 0050 |

## Open decisions

1. **Market kinds.** Extend `MarketDataTarget` (recommended), or define a new
   enum in core and change all three existing types to use it.
2. **`QuantityUnit` name.** Confirm the move out of `valuations/core` and the
   new name. Every use changes in one slice.

## Checks for each slice

1. Implement in Rust, with tests that follow
   [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code).
2. Update the Python stubs, the WASM exports and the
   [parity ledger](../../../finstack-quant-py/parity_contract.toml) in the same
   change, then run `mise run gen-write`.
3. Run scoped checks while working, `mise run slice-gate` before the commit, and
   `mise run all` once at the end.
