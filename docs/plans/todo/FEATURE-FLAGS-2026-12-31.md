# Minimal feature flags by finance practitioner workflow

**Status:** Parked on 1 January 2027. No slice is scheduled. Written on
31 December 2026 against `master` at `dbe32867c3`.

This plan describes optional Cargo features on the assembly crates, so that a
caller can build part of Finstack Quant. Nobody has asked for a partial build
yet, and most of the proposed profiles would save little.

[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
[Core crate plan](CORE-CRATE-SPLIT-2026-12-31.md) ·
[Econ crate plan](ECON-CRATE-SPLIT-2026-12-31.md) ·
[Architecture](../../../ARCHITECTURE.md) ·
[Code standards](../../../.agents/rules/rust/code-standards.md) ·
[Build feature alignment test](../../../scripts/tests/test_build_feature_alignment.py)

## Resume condition and first scope

Resume when a named Rust or WASM consumer needs a smaller build and states the
size or build time it must reach. Until then, callers who want one domain can
depend on its crate directly.

These are the crates and lines each profile pulls in once its dependencies are
counted:

| Profile | Crates | Lines | Share of `full` |
| --- | ---: | ---: | ---: |
| `analytics` | 5 | 160k | 14% |
| `econ` | 2 | 288k | 25% |
| `pricing` | 15 | 718k | 62% |
| `corporate` | 17 | 785k | 68% |
| `portfolio` | 22 | 947k | 82% |
| `full` | 26 | 1,150k | 100% |

Only `analytics` and `econ` are much smaller than `full`. On resuming, build
those two and `full`, measure them for the named consumer, and stop if they
miss its target. Everything else below is reference material: the `pricing`,
`corporate` and `portfolio` profiles, the valuations families in Slice 2 and
the `arrow` feature each need their own consumer.

## Summary and motivation

The workspace already separates 27 library crates (~1.1M lines of non-test Rust)
and has deliberately stayed almost feature-free: the only feature across the
workspace today is `finstack-quant-py`'s `extension-module`. That discipline
prevents `#[cfg]` sprawl and feature-matrix drift, so feature flags should be
introduced only where coarse-grained assembly points force consumers to compile
or ship large subtrees they never use.

Four possible benefits, to be checked against a real consumer:

1. **WASM bundle size and cold start.** `finstack-quant-wasm` links all 17
   domain crates plus the full JSON Schema corpus. The
   [0.9.0 release](../../../changelog/0.9.0.md) measured the optimized package
   at 36.8 MB, or 6.07 MB with Brotli. The ~234 MB `.wasm` file is a
   development build that nobody ships. `#[wasm_bindgen]` exports, `STANDARD`
   and
   [`finstack-quant/src/schema.rs`](../../../finstack-quant/src/schema.rs)
   retain symbols across every domain.
2. **Rust umbrella compile time.** Depending on `finstack-quant` unconditionally
   compiles ~1.1M LOC, including `econ` (180k LOC), all seven `valuations/*`
   families (~335k LOC total with framework and umbrella),
   `statements` + `statements-analytics` + `covenants` (~99k LOC),
   `portfolio` + `attribution` + `scenarios` (~89k LOC), `good_lp`/`microlp`,
   `nom`, and `jsonschema`.
3. **Single-desk and regulated SBOM footprint.** Desks and model-risk teams
   prefer minimal compiled scope: a rates or fixed-income desk does not need
   `good_lp`, `nom` statement parsers, or structured-credit waterfalls, and a
   systematic equity or macro team does not need derivative pricers.
4. **Opt-in heavy integrations.** `finstack-quant-arrow` currently sits outside
   the umbrella crate because `arrow` is heavy. Runtime `jsonschema` validation
   is also compiled unconditionally into `core`, `valuations`, and the umbrella
   even for native Rust callers that construct typed structs directly.

Non-test Rust LOC under `finstack-quant/` (excluding `tests/` and `benches/`):

| Domain group | Crates | Approx. LOC |
| --- | --- | ---: |
| Core | `core` | 110,170 |
| Econometrics | `econ` | 180,011 |
| Model kernels | `models` | 132,407 |
| Valuations | `valuations/{core,rates,fixed-income,credit,equity,fx,exotics,structured-credit}` + umbrella | 335,338 |
| Corporate & credit modeling | `statements`, `statements-analytics`, `covenants` | 99,344 |
| Portfolio & attribution | `portfolio`, `attribution`, `scenarios` | 88,944 |
| Analytics & factors | `analytics`, `features`, `curve_fit`, `factor` | 47,708 |
| Calibration | `calibration` | 40,457 |
| Margin & regulatory capital | `margin` | 35,007 |
| Cashflows | `cashflows` | 21,586 |

## Relationship to sibling plans

[Core](CORE-CRATE-SPLIT-2026-12-31.md) and
[Econ](ECON-CRATE-SPLIT-2026-12-31.md) stay whole, so features would gate
today's crates. `full` remains the reference build. No other plan depends on
this one. If the work resumes, register
[backtest](BACKTESTING-ENGINE-2026-12-31.md) with the portfolio and full
profiles once BT1 lands, and recheck the pricing and credit profiles once
[SC-S1.3](STRUCTURED-CREDIT-DESK-2026-12-30.md) adds covenants.

## Design rules and explicit non-goals

### Rules

- **Gate only at assembly boundaries.** Put Cargo features on
  `finstack-quant` (umbrella), optionally `finstack-quant-valuations`, and
  `finstack-quant-wasm`. Keep leaf domain crates (`core`, `models`, `econ`,
  `margin`, `cashflows`, etc.) feature-free so `core` feature hashes stay
  unified across workspace, Python, and WASM builds (enforced by
  [`scripts/tests/test_build_feature_alignment.py`](../../../scripts/tests/test_build_feature_alignment.py)).
- **Batteries-included defaults.** Keep `default = ["full"]` on
  `finstack-quant` and `finstack-quant-wasm` (and `default = ["all-families"]`
  on `finstack-quant-valuations`). Existing consumers, notebooks, Python/WASM
  parity checks, and `mise run all` continue to work unchanged; slim callers opt
  in with `default-features = false`.
- **Schema closure.** Register each enabled domain and every referenced
  artifact. Resolve every bundled reference in each profile. Compilation
  alone cannot demonstrate that an artifact was registered.

### Explicit non-goals

- **No `parallel`, `rayon`, or `std` features.** Platform differences are
  already handled with `cfg(target_arch = "wasm32")`.
- **No model-kernel features (`mc`, `pde`, `sabr`, `decimal128`).** Gating
  individual numerical engines creates API holes and fragments reproducibility
  and golden verification guarantees.
- **No per-struct `#[cfg_attr(..., derive(JsonSchema))]` gating.** Do not
  sprinkle schema cfg-attributes across 1M LOC of domain types.
- **No fragmented default Python wheels.** PyPI users expect a single
  batteries-included `finstack-quant` wheel.
- **No exponential powerset CI.** Only check `--no-default-features`, each named
  profile, a small fixed set of desk subsets, and `--all-features`.

## Minimal feature structure

### Layer 1: `finstack-quant` umbrella crate

`core` is always enabled. Five practitioner profiles cover the existing crate
DAG without exposing 17 one-to-one crate toggles (Rust callers wanting a single
leaf crate such as `finstack-quant-margin` or `finstack-quant-cashflows` already
depend on that workspace crate directly).

| Feature | Crates enabled | Practitioner persona | Why this boundary fits the DAG |
| --- | --- | --- | --- |
| `analytics` | `analytics`, `features`, `curve_fit`, `factor` (~48k LOC) | Quant PM, systematic research, performance analytics | Depends only on `core`; zero pricing, cashflow, or statement weight. |
| `econ` | `econ` (~180k LOC) | Macro and econometric research (VAR/VECM, GMM, panel, GARCH, event studies) | Depends only on `core`, but is ~4× larger than `analytics`; keeping it separate avoids a 180k LOC tax on factor/performance users. |
| `pricing` | `cashflows`, `models`, `valuations`, `calibration`, `margin` (~565k LOC) | Sell-side, derivatives, fixed income, treasury, XVA desk | Self-contained pricing, curve-bootstrapping, Greeks, and CSA/SIMM/FRTB/SA-CCR stack without `econ`, `statements`, or `portfolio`. |
| `corporate` | `cashflows`, `covenants`, `statements`, `statements_analytics`, `valuations` | Corporate finance, private credit, IB, PE, FP&A | Three-statement models, corkscrews, DCF, covenant breach forecasting, and CECL/ECL without the public Econ, Margin, Calibration or Portfolio namespaces. Valuations Core still depends on Margin internally. |
| `portfolio` | `pricing`, `corporate`, `factor`, `attribution`, `scenarios`, `portfolio` | Buy-side multi-asset PM, risk, and attribution | Sits at the top of the DAG; implies `corporate` today because `scenarios` depends on `statements`. |
| `full` *(default)* | All five profiles above | Full-suite apps, notebooks, docs, parity suites | Preserves today's umbrella surface. |
| `arrow` *(opt-in)* | `finstack-quant-arrow` | Data engineering, PyArrow, DuckDB, Polars pipelines | Exposes `TableEnvelope` → Arrow `RecordBatch` without taxing default builds. |

### Layer 2: `finstack-quant-valuations` asset-class families

Because [`finstack-quant/valuations/Cargo.toml`](../../../finstack-quant/valuations/Cargo.toml)
already isolates the seven instrument families into separate crates behind
`Family`, asset-class features map cleanly onto desk workflows:

- `rates` (41k LOC)
- `fixed-income` (83k LOC)
- `credit` (33k LOC)
- `equity` (26k LOC)
- `fx` (19k LOC)
- `exotics` (19k LOC)
- `structured-credit` (50k LOC; implies `fixed-income` and `rates`)
- `all-families` *(default)* — enables all seven families

Typical desk combinations:

| Desk / workflow | Features (`default-features = false`) |
| --- | --- |
| Fixed income / treasury | `rates`, `fixed-income` |
| Credit / CLO | `rates`, `fixed-income`, `credit`, `structured-credit` |
| Equity / multi-asset derivatives | `rates`, `equity`, `fx`, `exotics` |
| Corporate finance (`corporate`) | `fixed-income`, `rates`, `equity` (pending Slice 2 narrowing) |

### Layer 3: `finstack-quant-wasm` targeted web profiles

Mirror the five umbrella profiles plus `full` *(default)* so browser and edge
consumers can build size-budgeted bundles (for example,
`wasm-pack build --no-default-features --features pricing`). Keep
`mise run gen-write`, [`finstack-quant-py/parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml),
`index.d.ts`, and `mise run wasm-test` anchored on `full`.

## Delivery slices

None is scheduled. On resuming, run Slice 1 and Slice 3 for `analytics`, `econ`
and `full` only, then the matching checks in Slice 4.

### Slice 1 · Umbrella crate practitioner profiles and schema gating

**Edit**

- [`finstack-quant/Cargo.toml`](../../../finstack-quant/Cargo.toml): mark the 16
  non-core workspace dependencies `optional = true`, add `finstack-quant-arrow`
  as an optional dependency, and define `[features]` with `default = ["full"]`,
  `full`, `analytics`, `econ`, `pricing`, `corporate`, `portfolio`, and `arrow`.
- [`finstack-quant/src/lib.rs`](../../../finstack-quant/src/lib.rs): gate crate
  re-exports with `#[cfg(feature = "...")]`. Guard `pub mod models` so
  `models::factor` compiles when `analytics` or `portfolio` is active while
  `finstack_quant_models::*` compiles when `pricing` is active (keeping `models`
  present whenever either `finstack_quant_models` or `finstack_quant_factor` is
  enabled).
- [`finstack-quant/src/schema.rs`](../../../finstack-quant/src/schema.rs):
  change `domain_registries()` from the fixed
  `[(&'static str, &'static [SchemaArtifact]); 17]` array to a
  `Vec<(&'static str, &'static [SchemaArtifact])>` built with per-domain
  `#[cfg(feature = "...")]` pushes. Gate `instrument_types()` on `valuations`.
  Gate full-corpus tests on `full`, and add a subset smoke test verifying
  `index()`, `domains()`, `find()`, `render_profile(..., "bundled")`, and
  `validate()` under `--no-default-features` and individual profiles.
- [`scripts/tests/test_build_feature_alignment.py`](../../../scripts/tests/test_build_feature_alignment.py):
  update or scope `test_rust_lint_matches_test_build`
  (`--workspace --all-features` vs default-feature `rust-test`) so opt-in
  `arrow` outside `default` does not cause false drift failures or double
  compilation.
- [`.agents/rules/rust/code-standards.md`](../../../.agents/rules/rust/code-standards.md)
  (Feature Flags table) and [`ARCHITECTURE.md`](../../../ARCHITECTURE.md):
  document the new assembly-boundary features.

**Done when** `finstack-quant` builds cleanly under `--no-default-features`,
each of the five practitioner profiles, `full`, and `--all-features`, the
subset schema tests pass, and `mise run all` passes.

### Slice 2 · `finstack-quant-valuations` asset-class family features

**Edit**

- [`finstack-quant/valuations/Cargo.toml`](../../../finstack-quant/valuations/Cargo.toml):
  mark the seven family crates `optional = true` and add the seven family
  features (`structured-credit` enabling `fixed-income` and `rates`) plus
  `all-families` *(default)*.
- [`finstack-quant/valuations/src/pricer/standard.rs`](../../../finstack-quant/valuations/src/pricer/standard.rs):
  assemble `FAMILIES` via `#[cfg]`-gated entries (or a slice/vec helper). Gate
  `LeveredRealEstateEquity` and its metrics registration on `feature = "equity"`,
  since `valuations/src/instruments/levered_real_estate/` depends on
  `finstack_quant_valuations_equity::real_estate`.
- [`finstack-quant/valuations/src/instruments/mod.rs`](../../../finstack-quant/valuations/src/instruments/mod.rs):
  gate per-family re-export modules and `levered_real_estate`.
- [`finstack-quant/valuations/src/instruments/json_loader.rs`](../../../finstack-quant/valuations/src/instruments/json_loader.rs):
  gate family variants inside `with_instrument_json_registry!` and
  `InstrumentJson`.
- [`finstack-quant/valuations/src/results/mod.rs`](../../../finstack-quant/valuations/src/results/mod.rs):
  gate `pub use finstack_quant_valuations_structured_credit::field_units::*` on
  `feature = "structured-credit"`.
- `finstack-quant/valuations/src/schema/`
  ([`registry.rs`](../../../finstack-quant/valuations/src/schema/registry.rs),
  [`examples.rs`](../../../finstack-quant/valuations/src/schema/examples.rs),
  [`instrument_types.rs`](../../../finstack-quant/valuations/src/schema/instrument_types.rs),
  [`tests.rs`](../../../finstack-quant/valuations/src/schema/tests.rs)): gate
  family schema entries, examples, and tests.

**Downstream workspace seams verified today**

- [`finstack-quant/statements/Cargo.toml`](../../../finstack-quant/statements/Cargo.toml)
  only uses `fixed-income` types (`Bond`, `TermLoan`, `RevolvingCredit`,
  `loan_terms`, `loan_quotes`) plus `Instrument` and `InstrumentJson`
  ([`integration.rs`](../../../finstack-quant/statements/src/capital_structure/integration.rs)).
- [`finstack-quant/statements-analytics/Cargo.toml`](../../../finstack-quant/statements-analytics/Cargo.toml)
  only uses `fixed-income`, `rates` (`cap_floor::RateOptionType`), `equity`
  (`dcf_equity::TerminalValueSpec`, `ValuationDiscounts`), and `InstrumentJson`
  ([`capital_structure.rs`](../../../finstack-quant/statements-analytics/src/analysis/credit/capital_structure.rs)).
- [`finstack-quant/scenarios/Cargo.toml`](../../../finstack-quant/scenarios/Cargo.toml)
  depends on `statements` via
  [`scenarios/src/adapters/statements.rs`](../../../finstack-quant/scenarios/src/adapters/statements.rs),
  [`scenarios/src/engine/statements.rs`](../../../finstack-quant/scenarios/src/engine/statements.rs),
  and [`scenarios/src/error.rs`](../../../finstack-quant/scenarios/src/error.rs).
  Keep `portfolio` implying `corporate` initially; only decouple statement
  shocks in `scenarios` as a separate follow-up if a market-only `portfolio`
  build is required.

**Done when** `finstack-quant-valuations` compiles with `--no-default-features`
and each desk combination above, `statements` and `statements-analytics` compile
against narrowed family subsets (per [D3](#open-decisions)), and `mise run all`
passes.

### Slice 3 · `finstack-quant-wasm` profile builds and size measurement

**Edit**

- [`finstack-quant-wasm/Cargo.toml`](../../../finstack-quant-wasm/Cargo.toml):
  mark domain crates `optional = true` and mirror the five umbrella profiles
  plus `full` *(default)*.
- [`finstack-quant-wasm/src/api/mod.rs`](../../../finstack-quant-wasm/src/api/mod.rs)
  and [`finstack-quant-wasm/src/api/schema.rs`](../../../finstack-quant-wasm/src/api/schema.rs):
  gate domain API modules and schema endpoints per feature.
- [`finstack-quant-wasm/scripts/build-web.mjs`](../../../finstack-quant-wasm/scripts/build-web.mjs):
  accept an optional feature profile argument and emit `size-report.json` via
  [`finstack-quant-wasm/scripts/measure-web.mjs`](../../../finstack-quant-wasm/scripts/measure-web.mjs)
  to record before/after raw, `wasm-opt -Oz`, and compressed sizes per profile.

- Disable default features on the [WASM umbrella dependency](../../../finstack-quant-wasm/Cargo.toml#L35)
  and forward the selected profile explicitly. Inspect the resolved normal
  dependency tree for unintended activation via another dependency.
- Build each profile in a separate output directory. Generate its public
  [facade](../../../finstack-quant-wasm/index.js), declarations, contract
  types, surface inventory and schema index from the enabled exports.
  Reuse [the declaration generator](../../../finstack-quant-wasm/scripts/gen-facade-dts.mjs).
  Keep checked-in full artifacts and parity checks on the full build.
- Import each packaged facade in Node and a browser. Type-check and run
  a public example per enabled namespace, verify omitted namespaces are
  absent at runtime and rejected by TypeScript, and exercise bundled
  schema lookup and codec round-trips. Compare runtime keys to declarations.

**Done when** every offered package passes these checks in isolation,
full parity stays green, and matched timing and size reports show the
predeclared benefit. Withhold profiles with missing exports or unproven gains.

### Slice 4 · Bounded CI feature checks and user-facing docs

**Edit**

- [`mise-tasks.toml`](../../../mise-tasks.toml): add a fast
  `rust-check-features` task running `cargo check` across a fixed matrix:
  - `finstack-quant`: `--no-default-features`, each of `analytics`, `econ`,
    `pricing`, `corporate`, `portfolio`, and `--all-features`.
  - `finstack-quant-valuations` (after Slice 2): `rates,fixed-income`;
    `rates,fixed-income,credit,structured-credit`; and
    `rates,equity,fx,exotics`.
- Include the isolated package checks from Slice 3 in the bounded matrix
  for every published WASM profile.
- [`README.md`](../../../README.md), [`ARCHITECTURE.md`](../../../ARCHITECTURE.md),
  and [`.agents/rules/rust/code-standards.md`](../../../.agents/rules/rust/code-standards.md):
  document how Rust and WASM consumers select practitioner profiles.

**Done when** `mise run rust-check-features` and `mise run all` pass.

## Open decisions

| ID | Decision | Recommendation | Alternative |
| --- | --- | --- | --- |
| D1 | Default feature set on `finstack-quant` | Keep `default = ["full"]` for zero-friction onboarding and backwards-matching docs/tests. | Set `default = []` (`core` only) and require explicit profile opt-in. |
| D2 | How to expose `arrow` | Keep `arrow` opt-in outside `full` and update `test_rust_lint_matches_test_build` in `scripts/tests/test_build_feature_alignment.py` (or exclude `finstack-quant` from the `--all-features` drift check). | Leave `finstack-quant-arrow` standalone outside the umbrella crate. |
| D3 | Narrow `statements` and `statements-analytics` onto `valuations` families | Narrow both inside Slice 2 (`fixed-income` for `statements`; `fixed-income,rates,equity` for `statements-analytics`) to make `corporate` significantly leaner. | Keep both on full `valuations` until after Slice 1 and Slice 3 measurements. |
| D4 | Opt-out `schema` feature to drop `jsonschema` from native builds | Defer until after Slices 1–3 measure real compile-time and WASM bundle savings. | Add an opt-out `schema` feature on `core`, `valuations`, and the umbrella now. |
