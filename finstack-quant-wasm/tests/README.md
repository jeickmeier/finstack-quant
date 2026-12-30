# finstack-quant-wasm tests

Four independent test layers guard the WASM bindings, because the published
surface is assembled from four different artifacts: Rust bindings, the
wasm-pack output in `pkg/` and `pkg-node/` (including the TypeScript
declarations the bindings' attributes and Rustdoc produce), the hand-written JS
facade (`../index.js` + `../exports/*.js`), and the facade declarations
generated over them (`../index.d.ts`). A bug can live in the seam between any
two of them, and only one layer sees each seam.

## Layout

```
tests/
  wasm/main.rs           Cargo entry point for the wasm integration suite
  wasm/wasm_*.rs         wasm-bindgen-test modules (run on wasm32 under Node)
  wasm/return_shapes.rs  host test: serializer and facade-parsing bans in the sources
  wasm/boundary_signatures.rs  host test: exports take host values as JsValue
  facade/*.test.mjs      Node tests against the built package and its declarations
  browser/econ.html      Shared Econ facade checks in a browser
  typescript/            tsc compile checks of the declarations and the generated types
  scripts/               schema preparation, benchmark harness, docs and exports checks
```

## Layer 1 — `wasm_*.rs` (wasm-bindgen-test, wasm32)

One suite per binding domain (every `wasm_*.rs` file), compiled as modules of
`tests/wasm/main.rs`.
Each is gated with `#![cfg(target_arch = "wasm32")]` and written with
`#[wasm_bindgen_test]`. They
call the Rust binding types directly (`finstack_quant_wasm::api::…`) and inspect
the returned `JsValue` with `js_sys`, which is the only place the `JsValue`
contract can be exercised at all. Native `#[test]` functions cannot build a
`JsValue`, so a binding test that has to pass one (every exported function
takes its host arguments as `JsValue`) lives here; native unit tests next to
the bindings exercise the typed Rust helpers instead.

| Suite                             | Surface                                                                      |
| --------------------------------- | ---------------------------------------------------------------------------- |
| `wasm_analytics.rs`               | the `Performance` panel facade — the whole analytics surface                 |
| `wasm_attribution.rs`             | `attributePnl` / `attributePnlJson` and the schema gate                      |
| `wasm_cashflows.rs`               | `api::cashflows` build/validate/flows/accrual                                |
| `wasm_core_market_data.rs`        | market-data and date bindings                                                |
| `wasm_core_primitives.rs`         | `Currency`, `DayCount`/`DayCountContext`, `Money` and epoch-day helpers      |
| `wasm_credit_factor_hierarchy.rs` | `CreditFactorModel` round-trip and calibrate → decompose                     |
| `wasm_econ.rs`                    | numeric buffer transport, regression inference and typed failure checks      |
| `wasm_features.rs`                | panel feature transforms                                                     |
| `wasm_fixed_income.rs`            | the typed `Bond` / `TermLoan` classes                                        |
| `wasm_implied_vol.rs`             | implied-volatility adapters                                                  |
| `src/api/margin/tests.rs`         | `VmCalculator` and canonical CSA roundtrips                                  |
| `wasm_math.rs`                    | linear algebra, statistics, summation wrappers                               |
| `wasm_metric_keys.rs`             | canonical valuation metric-key validation                                    |
| `wasm_models_closed_form.rs`      | closed-form and COS option kernels                                           |
| `wasm_models_correlation.rs`      | correlation-matrix validation and repair                                     |
| `wasm_models_credit.rs`           | Merton, recovery, endogenous hazard and toggle-exercise models               |
| `wasm_models_liquidity.rs`        | liquidity estimators                                                         |
| `wasm_models_volatility.rs`       | SABR / SVI parameters, smile and surface helpers                             |
| `wasm_portfolio.rs`               | every portfolio computation result, asserted to be a plain structured object |
| `wasm_scenarios.rs`               | template listing and `apply_scenario` with or without a model                |
| `wasm_statements.rs`              | node enumeration, evaluator, validator, DSL                                  |
| `wasm_statements_analytics.rs`    | `goal_seek`, `backtest_forecast`, `pl_summary_report_text`                   |
| `wasm_valuations.rs`              | `list_standard_metrics`, `price_instrument` and the FX classes               |

Two suites — `wasm_analytics.rs` and `wasm_credit_factor_hierarchy.rs` —
`include_str!` a fixture straight out of the corresponding Rust crate's test
data (`wasm_analytics.rs` reads
`finstack-quant/analytics/tests/data/api_invariants_data.json`) so the WASM
numbers are compared against the same inputs the native tests use.

Run:

```bash
npm --prefix finstack-quant-wasm run test     # wasm-pack test --node (dev profile)
```

## Layer 2 — host tests (`return_shapes.rs`, `boundary_signatures.rs`)

Ordinary `#[test]` functions compiled for the host. They read the binding
sources and the facade as text, so they need no build.

- **`return_shapes.rs`** rejects a binding that bypasses the JSON-compatible
  serializer and a facade file that parses JSON itself. The serializer guard
  runs in Rust-only test selections even when `wasm-lint` is omitted.
- **`boundary_signatures.rs`** parses every `#[wasm_bindgen]` export under
  `src/api` with `syn` and rejects `&str`, `String`, `bool`, integer and `Vec<String>`
  parameters: their generated glue traps the instance or coerces silently
  (`ToInt32`, truthiness). Exports take `JsValue` and convert through
  `src/utils/input.rs`.

[`facade/return_shapes.test.mjs`](facade/return_shapes.test.mjs) checks published
TypeScript declarations for Json/Text suffixes, structured results and
`Float64Array` vectors. Keep those contracts aligned with the
[Python return-shape checks](../../finstack-quant-py/tests/parity/test_return_shapes.py)
and the domain tests that call the Python wrappers and inspect returned values.

Run:

```bash
# `mise run rust-test` runs the consolidated `wasm` binary, whose only
# host-runnable modules are return_shapes and boundary_signatures (the wasm_*
# modules are wasm32-gated).
mise run rust-test-filter -- finstack-quant-wasm return_shapes --integration wasm
```

## Layer 3 — `facade/` (Node, built package)

Node test-runner suites that import the **public** entrypoint
[`../index.js`](../index.js) and therefore catch the failure mode the Rust tests
structurally cannot: a `js_name` rename or a missing key in `../exports/*.js`
silently exporting `undefined`. `plain_object_returns.test.mjs` is the one
exception — it imports the generated Node module directly, because the bug it
hunts lives below the facade (see below).

The table lists representative suites, not every file: each namespace also has
`<namespace>_parity.test.mjs` (goldens under `golden/`, shared with the Python
twin test), and the `*_audit` / `*_rust_owned` suites pin individual audit
regressions. `ls facade/` is the full list.

| File                                                       | Asserts                                                                                                                                                                   |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `core_namespace.test.mjs`                                  | `Currency`, `Money` (including the lossless `amountDecimal` getter), `FxDeltaVolSurface`, `FxMatrix`, `FxRateResult` getters                                              |
| `cashflows.test.mjs`                                       | every exported key is a live function or class, plus an end-to-end build/validate/flows/accrual round trip                                                                |
| `covenants.test.mjs`                                       | the covenants namespace                                                                                                                                                   |
| `cashflows_parity.test.mjs`, `covenants_parity.test.mjs`   | every typed cashflows / covenants entry point, pinned to `golden/*_parity.json`; the Python twins are asserted against the same files                                     |
| `statements.test.mjs`                                      | statements / statements-analytics results come back as structured objects, matching the Python twins                                                                      |
| `portfolio.test.mjs`, `portfolio_materialization.test.mjs` | portfolio runtime contract and the materialization API                                                                                                                    |
| `valuations_instruments.test.mjs`                          | typed `Bond` / `TermLoan`                                                                                                                                                 |
| `margin_xva.test.mjs`                                      | `computeBilateralXva` through `core.HazardCurve`, against a fixture byte-equivalent to the Rust integration test                                                          |
| `return_floor.test.mjs`                                    | `moic` / `moic_to_worst` / `xirr` / `xirr_to_worst` through the JSON-native Bond path                                                                                     |
| `analytics_period_stats.test.mjs`                          | non-finite ratio round-tripping in `Performance.periodStats`                                                                                                              |
| `plain_object_returns.test.mjs`                            | map-returning functions produce plain objects, not ES2015 `Map`s                                                                                                          |
| `boundary_input.test.mjs`                                  | wrong argument types throw `TypeError` (`kind: "invalid_type"`) without trapping or leaking; JSON inputs accept objects with unknown-field checks                         |
| `core_members.test.mjs`                                    | S20 handle members and JSON round-trips (Rate/Bps, DayCount, Tenor, curves, surfaces, FxRateResult, realized variance); goldens shared with `test_core_members_parity.py` |
| `core_rust_owned.test.mjs`                                 | core currency/money/date/curve behaviour owned by Rust; asserts the same values and messages as `finstack-quant-py/tests/test_core_rust_owned.py`                         |
| `contract_types.test.mjs`                                  | runtime calibration, materialization and valuation outputs type-check against the schema-generated TypeScript types under NodeNext                                        |
| `statements_parity.test.mjs`                               | `Evaluator`, `ModelBuilder`, `Registry` and the statements free-function twins; goldens shared with `test_statements_wasm_parity.py`                                      |
| `surface.test.mjs`                                         | the facade export surface equals the checked-in `../facade-surface.json`, and `index.d.ts` (read with the TypeScript checker) declares exactly that surface               |
| `return_shapes.test.mjs`                                   | declared return shapes for Json/Text suffixes, structured results and `Float64Array` vectors                                                                              |
| `typed_declarations.test.mjs`                              | the published declarations contain no `any`: every `JsValue` carries an `unchecked_*_type` attribute                                                                      |
| `statements_analytics_parity.test.mjs`                     | `DependencyTracer`, extensions, templates, ECL, DCF and twins; goldens shared with `test_statements_wasm_parity.py`                                                       |

The hand-written export checks in `portfolio`, `cashflows`, `core_namespace`,
`covenants`, `margin_xva` and `valuations_instruments` pin names and callable
kinds independently of the generated snapshot. They catch accidental removals
even after snapshot regeneration. Behavioral tests call the exports and check
the results. For example, `layer4c_bindings.test.mjs` changes loan compounding
and reads it back from the rebuilt instrument.

**These need a build.** All of them except `plain_object_returns.test.mjs` load
the web target from `pkg/finstack_quant_wasm_bg.wasm` (Node has no fetchable
URL, so the bytes are read and passed to `init`); `plain_object_returns.test.mjs`
imports the Node target from `pkg-node/`. Each throws a build-me message if its
artifact is missing.

```bash
npm --prefix finstack-quant-wasm run build         # -> pkg/      (web)
npm --prefix finstack-quant-wasm run build:node    # -> pkg-node/ (node)
npm --prefix finstack-quant-wasm run test:facade   # node --test tests/facade/**/*.test.mjs
```

`docs/doc_examples.test.mjs` executes every runnable `@example` in the
published declarations and every `js`/`ts` block in `../README.md`,
`../../README.md` and `.agents/rules/wasm/javascript-usage-standards.md` against
the web build. It
sits outside `facade/` so `mise run wasm-test` stays a fast test run;
`mise run wasm-test --doctest` (`npm run test:doc-examples`) runs it.

`pkg/` and `pkg-node/` are gitignored build output. Never edit anything inside
them, and never treat a file in there as source.

### Why `plain_object_returns.test.mjs` exists

`serde_wasm_bindgen::to_value` serializes Rust maps as ES2015 `Map`s. Property
reads on a `Map` yield `undefined` and `JSON.stringify` drops the contents — a
silent, total data loss that no type check catches. Bindings must route through
`crate::utils::to_js_value` instead; `scripts/checks/check_wasm_boundary.py` scans for
the ban, `return_shapes.rs` asserts it, and this file proves it at runtime.

### Econ browser checks

After `mise run wasm-build`, serve the repository root over loopback and
open `/finstack-quant-wasm/tests/browser/econ.html`. The page runs the [vintage study](facade/econ_vintages.mjs)
and [New Keynesian policy study](facade/econ_monetary.mjs) in one module
worker and then in two concurrent workers. Each worker solves both rules,
checks binding and slack rate floors, estimates the rule from synthetic
observations and uses the fitted policy graph for a counterfactual. The page
compares raw policy paths, likelihoods, particle results and vintage summaries.
It reports the first worker's elapsed time and WASM memory capacity.
Both this page and the [Node worker test](facade/econ_workers.test.mjs)
check that an oversized dynamics request leaves memory capacity unchanged.
Node also checks an oversized draw request.

The page then runs the same numeric and failure
cases as [the Node suite](facade/econ.test.mjs) through the public JS
facade. The [input-output study](facade/econ_io.mjs) fetches synthetic ZIP,
XLSX and XLS files from `finstack-quant/econ/tests/golden/`. It checks each
file's SHA-256 and follows the same table through trade, emissions and
a productivity shock. The [structural cases](facade/econ_structural.mjs)
exercise the model solvers with the same fixed controls in Node, the
browser and the [Python replay export](facade/econ_export.mjs).
The [study workflow](facade/econ_workflow.mjs) checks dense typed inputs,
nullable release tables, restoration, reporting, numerical policies, synthetic
data, reference attribution, archive replay and publication coordinates.
A browser runner can wait for `#results` to change its `data-status`
from `running` to `passed` or `failed`. The page identifies the failing case
and prints its stack trace.

Three other studies read shared fixtures outside the WASM directory.
All use the same status convention.

| Path under `/finstack-quant-wasm/tests/browser/`           | Check                                                                          |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------ |
| [credit-review.html](browser/credit-review.html)           | Reconcile the borrower and portfolio review.                                   |
| [vintage-forecast.html](browser/vintage-forecast.html)     | Check the monthly forecast worker.                                             |
| [quarterly-borrower.html](browser/quarterly-borrower.html) | Run Juniper's short forecast in a worker. Append `?full` for all 35 decisions. |

## Layer 4 — `typescript/` and `scripts/`

- **`typescript/`** type-checks small consumer programs against
  `../index.d.ts` with `tsc -p` and `noEmit`, under different `lib`
  settings: `es2020.ts` / `tsconfig.libcheck.json` (ES2020 + DOM with
  `skipLibCheck: false`) exercises the ordinary typed surface and ensures the
  package declarations themselves compile under ES2020, and
  `esnext-disposable.ts` / `tsconfig.esnext-disposable.json` (ES2022 +
  `ESNext.Disposable`) exercises the `[Symbol.dispose]()` handle contract.
  `es2020.ts` also probes, with `@ts-expect-error`, that a pricing result and
  the facade's `CashFlowBuilder.build` are typed, not `any`. All run under
  `strict: true`. `nodenext.ts` / `tsconfig.nodenext.json` is the consumer view:
  it imports `finstack-quant-wasm` and `finstack-quant-wasm/types` by package
  name under `module`/`moduleResolution` `NodeNext` with `skipLibCheck: false`,
  compiles every schema-generated module under `../types/generated/`, and pins
  the serde wire shapes with `@ts-expect-error` negatives (a type that degrades
  to `any` fails the gate). `facade/contract_types.test.mjs` extends this to
  runtime values: it type-checks real `calibrate`, `dryRun`, canonical-envelope,
  materialization and valuation outputs against the generated types.
- **`mise run gen-check-contracts-ts`** runs `scripts/prepare_schema.test.mjs`
  and the eight harness tests in `scripts/ccm_benchmarks.test.mjs` on the PR
  path. The latter check selection, sampling, timing and cleanup without
  running the benchmarks.
- **`npm run test:docs-tools`** runs `scripts/exports_boundary.test.mjs` and
  `scripts/typescript_docs.test.mjs`. The latter tests `../scripts/check-typescript-docs.mjs`
  against the fixtures in `scripts/fixtures/typescript-docs/`
  (`checker.valid.d.ts`, `checker.legacy.d.ts`) and against temporary
  declarations it writes.

- **`../scripts/check-typescript-examples.mjs`** type-checks every code sample
  a consumer can copy — each `@example` in the published declarations and each
  `js`/`ts` block in `../README.md`, `../../README.md` and
  `.agents/rules/wasm/javascript-usage-standards.md` — with `tsc` under `strict`
  against `../index.d.ts`. It reads the built declarations.
  `docs/doc_examples.test.mjs` (`mise run wasm-test --doctest`) executes the same
  blocks against the built package. A block with no `import` continues from the standard setup
  (every namespace imported, `await init()` done); a fence tagged `no-run` is
  skipped by both and is reserved for a sample of what not to write.

`mise run wasm-test` runs all three `test:dts` configurations. Standalone
`npm run docs:check`, `mise run wasm-doc` and `mise run all-doc` run them too.
In a local `mise run all --full` or `--release`, the docs stage runs
`docs:lint` alone if the same invocation already passed `test:dts` on the
unchanged package. Resuming after the WASM stage or rebuilding the package
requires a fresh declaration check.

```bash
npm --prefix finstack-quant-wasm run test:dts          # tsc, every tsconfig
npm --prefix finstack-quant-wasm run test:docs-tools   # doc tooling
npm --prefix finstack-quant-wasm run docs:check        # all three, plus the doc checkers
```

## Running everything

```bash
mise run wasm-test    # wasm-bindgen tests, web + node builds, facade and declaration tests
mise run gen-check-contracts-ts  # schema preparation and benchmark harness tests, contract types
mise run wasm-doc     # doc checkers, tsc declaration checks, doc-tooling tests
mise run rust-test    # workspace nextest, including this crate's host tests
mise run wasm-lint    # prettier + eslint + the to_js_value serializer check
```

`mise run all` runs `wasm-lint` (through pre-commit), `rust-test` and `wasm-test`;
CI runs them as separate jobs, and `wasm-doc` in the nightly tier.

## See also

- [`../README.md`](../README.md) — the WASM package overview
- [`../index.d.ts`](../index.d.ts) — the generated facade declarations these
  tests police, over `../pkg/finstack_quant_wasm.d.ts`
- [`../../.agents/rules/wasm/code-standards.md`](../../.agents/rules/wasm/code-standards.md)
- [`../../.agents/rules/wasm/javascript-usage-standards.md`](../../.agents/rules/wasm/javascript-usage-standards.md)
- [`../../finstack-quant-py/tests/parity/`](../../finstack-quant-py/tests/parity) —
  the Python side of the parity contract
