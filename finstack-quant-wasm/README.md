# finstack-quant-wasm

WebAssembly bindings for the Finstack Quant workspace. The Rust crate compiles the
domain crates to `wasm32-unknown-unknown` with `wasm-bindgen`; the npm package wraps
the generated output in a hand-written facade so browser and Node.js callers see the
same namespace tree as the Rust umbrella crate.

Nothing in this package computes. Every export converts arguments, delegates to a
workspace crate, and converts the result back, so behavior questions are answered by
the Rust crate — not here.

## Where it sits

The crate depends on the domain crates under [`../finstack-quant/`](../finstack-quant)
(`core`, `analytics`, `attribution`, `calibration`, `cashflows`, `covenants`,
`curve_fit`, `econ`, `factor`, `features`, `margin`, `models`, `valuations`, `statements`,
`statements-analytics`, `portfolio`, `scenarios`) plus the umbrella crate
`finstack-quant`. No Rust crate depends on this one.

[`finstack-quant-py`](../finstack-quant-py/README.md) is the sibling binding layer;
the two are held to the same result-return contract, and their return-shape tests are
line-for-line mirrors.

The package ships no worker or thread-pool setup, so every call runs on the calling
thread and blocks it. Calibration, Monte Carlo, portfolio revaluation, and factor
sensitivities are CPU-heavy; run them in a Web Worker and behind an
application-level timeout. The facade files flag the specific entry points where
this matters.

## Package layout

| Path                                           | Role                                                                        |
| ---------------------------------------------- | --------------------------------------------------------------------------- |
| [`index.js`](index.js)                         | published entrypoint; default export is the wasm initializer                |
| [`index.d.ts`](index.d.ts)                     | generated TypeScript declaration of the facade (the IntelliSense surface)   |
| [`exports/`](exports)                          | one namespace shim per crate domain, re-exporting raw bindgen names         |
| [`src/api/`](src/api)                          | Rust bindings, one module per crate domain                                  |
| [`src/utils/`](src/utils)                      | shared error, serialization, and date conversion helpers                    |
| [`types/generated/`](types/generated)          | TypeScript types generated from the Rust JSON Schemas, one module per crate |
| [`codec/`](codec)                              | JSON codec that validates against a bundled schema; loads no WebAssembly    |
| [`tests/`](tests)                              | four test layers — see [`tests/README.md`](tests/README.md)                 |
| [`benchmarks/bench.mjs`](benchmarks/bench.mjs) | Node micro-benchmarks against the `pkg-node/` build                         |
| [`scripts/`](scripts)                          | JSDoc / TypeScript documentation checkers and sync tooling                  |
| `pkg/`, `pkg-node/`                            | gitignored `wasm-pack` output (web and Node targets) — never edit           |

`pkg/finstack_quant_wasm.js` is an internal build artifact, not the public API.
Its `README.md` and `.d.ts` are wasm-pack copies; treat nothing in `pkg/` or
`pkg-node/` as source.

## Namespaces

`index.js` exports the initializer plus these 15 namespaces, assembled from
`exports/*.js`:

| Namespace              | Contents                                                                                                                                                                                                                                                                                                                                                                 |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `core`                 | `Currency` (with a static per ISO code), `Money`, `Rate`/`Bps`, `CreditRating`, `FinstackConfig`, `DayCount`, `Tenor`, calendars, periods, schedules and IMM/CDS/SIFMA date rules, every curve and surface handle (`DiscountCurve` … `VolSurface`), `ScalarTimeSeries`, `InflationIndex`, `FxMatrix`, `MarketContext`, the rating-scale registry, and the `math` helpers |
| `analytics`            | `Performance` panel engine, `constrainedLeastSquares`, raw `multiFactorGreeks`, scalar metrics `sharpe`/`sortino`/`volatility`/`maxDrawdown`                                                                                                                                                                                                                             |
| `attribution`          | `attributePnl`, `attributePnlEnvelope` and their `*Json` twins, waterfall/metric defaults, schema validation                                                                                                                                                                                                                                                             |
| `calibration`          | quote ingestion, market construction, plan validation, dependency graphs, and explicit Bermudan LMM base-vol fitting                                                                                                                                                                                                                                                     |
| `cashflows`            | `CashFlowSchedule` / `CashFlowBuilder` / `AccrualIndex` handles, schedule build/validate (typed and `*Json`), accrual, period aggregation, spec constructors and presets, CPR↔SMM and CDR↔MDR conversions                                                                                                                                                                |
| `covenants`            | `CovenantEngine` handle, covenant definitions as plain objects, preset packages (typed and `*Json`), series evaluation and breach forecasting, spec/report/engine validation                                                                                                                                                                                             |
| `curve_fit`            | penalized additive curve fits: the checked `ModelSpec` factory, `fit`, `FittedModel`, and the stored and served `PublishedCurve`                                                                                                                                                                                                                                         |
| `econ`                 | regression and GMM, fixed effects, instruments, policy adoption and score cutoffs, correlograms, VAR and lag selection, ARIMA, Kalman inference, sector accounts and decomposition, linear equilibrium, Bellman solvers and stationarity transforms                                                                                                                      |
| `features`             | signal cleaning, neutralization, weighting, and timeseries / cross-sectional / panel transforms                                                                                                                                                                                                                                                                          |
| `margin`               | CSA / schedule / metric twins over plain objects, VM / SIMM / schedule / haircut IM calculators, FRTB SBA, SA-CCR, bilateral XVA and MVA                                                                                                                                                                                                                                 |
| `models`               | analytical/Fourier/SABR exports plus nested `monteCarlo`, `credit`, `correlation`, `factor`, `rates`, `volatility`, and `liquidity` model engines                                                                                                                                                                                                                        |
| `portfolio`            | `Portfolio` and `InstrumentArtifactCache`, materialization, Brinson / Campisi / grid attribution, TWRR and MWR, valuation and scenario revaluation, VaR and ES decomposition, factor sensitivities                                                                                                                                                                       |
| `scenarios`            | spec parse/compose/validate, builtin templates and components, `applyScenario`, `computeHorizonReturn`                                                                                                                                                                                                                                                                   |
| `schema`               | workspace-wide JSON Schema registry with `index`, `get`, `validate` and `domains`. The `analytics`, `core`, `attribution`, `calibration`, `cashflows`, `econ`, `margin`, `models.factor`, `portfolio`, `scenarios`, `statements` and `valuations` namespaces also expose their own `schema`                                                                              |
| `statements`           | model and check-suite validation, `Evaluator`, `ModelBuilder`, `Registry`, formula parsing                                                                                                                                                                                                                                                                               |
| `statements_analytics` | sensitivity, variance, scenario sets, backtesting, goal seek, DCF, LBO, corporate analysis, WACC, check reports, comps, ECL, model templates, `DependencyTracer`, `CorkscrewExtension`, `CreditScorecardExtension`                                                                                                                                                       |
| `valuations`           | nested `instruments`, `fx`, `composite`, `market`, and `schema`; product-specific coupon helpers (the reusable market handle is `core.MarketContext`)                                                                                                                                                                                                                    |

Hover any namespace member in a TypeScript IDE for its arguments, result shape,
error behavior, and conventions. `index.d.ts` (over `pkg/finstack_quant_wasm.d.ts`)
is the authoritative surface; use its camelCase parameter names.

## Quick start

```javascript
import init, { analytics, calibration, core, models, valuations } from 'finstack-quant-wasm';

await init();

// Currency-tagged amounts. `amount` is the f64 view; `amountDecimal` is exact.
const usd = new core.Currency('USD');
const notional = new core.Money(1_000_000, usd);
notional.amount; // 1000000
notional.amountDecimal; // '1000000'

// Rates are decimals internally; use the factories for quoted units.
core.Rate.fromBp(250).asDecimal; // 0.025

// Panel analytics. Per-ticker results come back as Float64Array.
const perf = new analytics.Performance({
  dates: ['2023-12-31', '2024-01-31', '2024-02-29', '2024-03-31'],
  series: [[0.01, -0.02, 0.03]],
  kind: 'returns',
  ticker_names: ['FUND'],
  frequency: 'monthly',
});
perf.sharpe(0.0); // Float64Array [ 0.917662935482247 ]
perf.free();

// Typed instruments round-trip through the canonical `finstack_quant.instrument/1`
// envelope.
const bond = valuations.instruments.Bond.fixed(
  'BOND-1',
  new core.Money(1_000_000, usd),
  new core.Rate(0.05),
  '2024-01-01',
  '2034-01-01',
  'none',
  'USD-OIS'
);
JSON.parse(bond.toJson()).schema; // 'finstack_quant.instrument/1'

// Every typed instrument has one getter per Rust field, `price`,
// and a fluent builder whose setters map one for one onto the Rust builder.
// `Money`, `Tenor`, `DayCount` and `Currency` are handles; dates are ISO-8601
// strings; nested specs are plain objects.
const swap = valuations.instruments.InterestRateSwap.example();
swap.notional.amount; // 10000000
swap.fixedLeg.rate; // '0.04'
const copy = valuations.instruments.InterestRateSwap.builder()
  .id('IRS-COPY')
  .notional(swap.notional)
  .side(swap.side)
  .fixedLeg(swap.fixedLeg)
  .floatLeg(swap.floatLeg)
  .build();
copy.toDict().id; // 'IRS-COPY'
```

### Pricing against a market

Every pricing entry point takes a market: either canonical MarketContext JSON or,
when pricing many instruments, a `core.MarketContext` handle parsed once. Build one
by inserting curves, or load the `result.final_market` of a calibration.

```javascript
import init, { core, valuations } from 'finstack-quant-wasm';

await init();

const market = new core.MarketContext();
market.insert(core.DiscountCurve.flat('USD-OIS', '2025-06-15', 0.03, 'act_365f'));

const usd = new core.Currency('USD');
const instruments = ['2030-01-01', '2035-01-01'].map((maturity) =>
  valuations.instruments.Bond.fixed(
    `BOND-${maturity}`,
    new core.Money(1_000_000, usd),
    new core.Rate(0.05),
    '2025-01-01',
    maturity,
    'none',
    'USD-OIS'
  ).toJson()
);

for (const instrumentJson of instruments) {
  const instrument = new valuations.instruments.ParsedInstrument(instrumentJson);
  try {
    const result = instrument.price(market, '2025-06-15');
    console.log(result.instrument_id, result.value);
  } finally {
    instrument.free();
  }
}
```

`calibration.calibrate(envelope)` turns a quote envelope into a materialized market:
`core.MarketContext.fromJson(calibrated.result.final_market)` is the handle above.
Always inspect `calibrated.result.step_reports` and `calibrated.result.report` before
using a calibrated market downstream. `calibration.validateCalibration` is the
fast pre-flight that canonicalizes an envelope without solving.

### Initialization: web vs Node

`index.js` re-exports the **web** target from `pkg/`. In a browser or bundler,
`await init()` resolves the `.wasm` itself. Node has no fetchable URL, so read the
bytes and hand them to the initializer:

```javascript
import { readFileSync } from 'node:fs';
import init, { core } from 'finstack-quant-wasm';

await init({
  module_or_path: readFileSync(
    new URL(import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm'))
  ),
});
new core.Currency('USD').numeric; // 840
```

The `pkg-node/` build (`wasm-pack --target nodejs`) is also published and
self-initializes on import, so it needs no `init` call. The package `exports` map
declares no `./pkg-node` subpath, so reach it by file path
(`node_modules/finstack-quant-wasm/pkg-node/finstack_quant_wasm.js`) rather than by
package specifier, and note that it exposes the flat bindgen names, not the
namespaces.

## Econometric inputs and results

Pass predictors to `econ.linear` as rows or one row-major `Float64Array`.
Supply a name per predictor in that order. When `intercept` is true, omit
the constant from the data. The fit reports it first, and `names` labels
both covariance axes. Every observation column uses the same original row
order. For state-space measurements, encode a missing cell as `null`.

```typescript
import init, { econ, type LinearSpec } from 'finstack-quant-wasm';

await init();
const spec: LinearSpec = { names: ['x'], intercept: true, covariance: 'hc0', level: 0.95 };
const fit = econ.linear(new Float64Array([-2, -1, 0, 1, 2]), [0, 0, 2, 3, 5], spec);
const means = econ.predict(fit, [[0], [1]], spec.names);
console.log(means.mean, means.lower, means.upper);
console.log(econ.coefficientTable(fit).columns);
```

Prediction takes the original ordered predictor names and returns pointwise
confidence intervals for the conditional means at the fitted coverage level.
For fixed effects or IV, pass the result’s nested `fit` to `econ.coefficientTable`.

Results are plain objects with snake_case fields. Use `econ.schema` for
the specification and output contracts. See the [policy studies](examples/econ-policy-studies.ts)
for fixed-effects IV, staggered adoption and score cutoffs. With Node 24 or
later and the built web package, run the studies from this directory with
`node examples/run-econ-policy-studies.mjs`.

## Conventions

Read [`../INVARIANTS.md`](../INVARIANTS.md) for the workspace rules. The ones that
bite JavaScript callers specifically:

**Return shapes.** The intended contract is that computation entry points return
structured JavaScript values, `*Json`-suffixed exports return JSON strings,
`*Text`-suffixed exports return prose, and numeric vectors cross as `Float64Array`.
The declaration surface pins each return shape explicitly. Wire entry points use
the `*Json` suffix, including `attributePnlEnvelopeJson` and `transformPanelJson`.
`ParsedInstrument.cashflows` returns a structured cashflow envelope. Read
`index.d.ts` for the authoritative types.

Map-shaped results are plain objects, never ES2015 `Map`s — bindings must serialize
through `crate::utils::to_js_value`, never `serde_wasm_bindgen::to_value`, whose
`Map` output `JSON.stringify` silently drops. The facade itself never calls
`JSON.parse`. `mise run wasm-lint` enforces the serializer rule; the allowlisted
shapes are pinned by `tests/wasm/return_shapes.rs`, a module of the native `wasm` test binary
that `mise run rust-test` runs; run it alone with
`mise run rust-test-filter -- finstack-quant-wasm return_shapes --integration wasm`.

For LSMC valuations, `standard_error` measures pricing-path sampling uncertainty
under the frozen fitted exercise policy and excludes regression approximation,
time-grid discretization, and model error. Monte Carlo valuation details carry
their full-width deterministic `seed` as a decimal string, so a result is plain
JSON data and `JSON.stringify(result)` keeps it exactly.
`valuations.valuationResultToJson(result)` validates it in Rust and writes the
canonical JSON (the same text as Python `ValuationResult.to_json()`).

**Errors.** Exports throw a real `Error` whose `name` is `FinstackError` and whose
`kind` is the Rust error kind: `not_found`, `validation`, or `computation`.
The Python bindings raise `KeyError`, `ValueError`, or `RuntimeError` for the same
failures, so both hosts classify an error identically. A wrong JavaScript argument
type throws a `TypeError` with `kind` `invalid_type` (see below). Where the Rust
error defines a finer `code()`, it is set as `error.code`. The persisted-contract
entry points (`portfolio.Portfolio.fromMaterialization` and
`validateMaterialization`) throw `ContractValidationError` (`kind` `validation`)
for a contract that cannot be loaded: `code` is `report` when structured
diagnostics are available, and `error.report` then carries the serialized
`ValidationReport`; a breached load limit gives `code` `limit_exceeded`. Their
remaining failures are ordinary `FinstackError`s (an unknown entity or missing FX
rate is `not_found`, a failed valuation carries the kind of its cause).
The calibration envelope entry points (`calibrate`, `validateCalibration`,
`dryRun`) throw `CalibrationEnvelopeError`, whose `kind` is the Rust execution
category (`strict_load`, `solver_not_converged`, …) alongside the failing `stage`,
`step_id`, `solver_diagnostics` and strict-load `diagnostics`. No export throws a bare string:
`scripts/checks/check_wasm_boundary.py` (run by `mise run wasm-lint`) rejects any
binding error that bypasses `crate::utils::to_js_err`.

**Money.** `new core.Money(amount, currency)` takes a finite JavaScript `number`,
converts it to a Rust `Decimal`, and does **not** round to the currency's minor
units. Precision already lost in the `number` cannot be recovered. `toString()` and
other formatting do not mutate the stored amount; `amountDecimal` renders the exact
stored `Decimal` as a string. The arithmetic carries the Rust method names:
`checkedAdd` and `checkedSub` refuse to mix currencies, `checkedMulF64` /
`checkedDivF64` scale by a number and `checkedNeg` negates exactly.
`Money.fromDecimalStr(text, currency)` takes a `Currency` handle, like the constructor.

**Rates.** Rates are decimals: `0.05` is 5%. Use `Rate.fromPercent` / `Rate.fromBp`
for quoted units. `Rate.fromBp` is integer-backed and rejects fractional basis points
rather than rounding them.

**Dates.** Two conventions coexist, both matching the Rust API. The `core` date
utilities (`createDate`, `dateFromEpochDays`, `adjust`, the IMM/CDS/SIFMA rules,
`HolidayCalendar`, `Schedule`, `PeriodKind`) speak signed epoch-day integers;
`core.daysSinceEpoch('2025-06-15')` converts an ISO string. Curves, series,
`MarketContext`, instrument and pricing entry points take ISO-8601 date strings
(`'2025-06-15'`). Calendar codes come from `core.availableCalendars()`.

**Argument types are checked, not coerced.** Every string, boolean, number and
number-array argument is validated before Rust runs: a wrong type throws a `TypeError`
with `kind: "invalid_type"` and a message that starts with the argument name
(`"asOf: expected a string, got number"`). Numbers must be JavaScript `number`s:
`null`, `undefined` (for a required argument), numeric strings, booleans, `bigint`s and
`[1]`-style arrays throw instead of going through `ToNumber`. `NaN` and `±Infinity` are
numbers and reach Rust, which rejects them wherever a finite value is required. Number
arrays take a `Float64Array` or an array of `number`s; a string, a plain object or a
non-number item throws. An optional number or number array treats `undefined` and
`null` as omitted. Integers must be whole numbers in range (`1.5`, `-1`, `NaN` and `"5"`
throw rather than truncate or wrap); 64-bit seeds take a safe-integer `number` or a
decimal string such as `"18446744073709551615"`; booleans must be `true` or `false`.
JSON inputs (`*Json` parameters, typed `JsonInput`) take JSON text or the equivalent
plain object/array, and objects get the same unknown-field checks as text;
`NaN`, `Infinity`, `bigint`s, `Map`s, class instances and WASM handles inside them throw.
No value crosses as a `bigint`: a returned 64-bit Monte Carlo seed is a decimal string,
in a result and on a pricer handle alike.

**Determinism.** The Rust registry supplies a fixed seed when callers omit
one, including for `models.monteCarlo.priceHeston`. Reusing the same market,
model, grid, path count and seed reproduces the estimate. Monte Carlo Asian prices and
likelihood-ratio Greeks also require the same averaging convention, fixing
rows and observed history.

**Discrete Asian pricing.** `models.asianOptionPrice(params)` takes observed
levels, projected time-forward pairs and an independent payment time and
discount factor. Supply both arrays even if one is empty. Each entry has equal
weight, including repeated projected times. Use `geometric` for the exact
lognormal price or `arithmetic` for a two-moment approximation to the future
contribution with the observed amount held fixed.

**Serde strictness.** JSON envelopes deny unknown fields and are versioned
(`finstack_quant.instrument/1`, `finstack_quant.calibration/1`, …). See
[`../docs/CONTRACTS.md`](../docs/CONTRACTS.md) and
[`../docs/SERDE_STABILITY.md`](../docs/SERDE_STABILITY.md).

## Type declarations

The Rust bindings are the one source of the published TypeScript. wasm-bindgen
writes `pkg/finstack_quant_wasm.d.ts` from them: each `JsValue` parameter and
return carries its type in an `unchecked_*_type` attribute, each snake_case
parameter a camelCase `js_name`, and the Rustdoc above the export is its JSDoc.
[`index.d.ts`](index.d.ts) is generated over that file by
`scripts/gen-facade-dts.mjs` (`mise run gen-write`): one `*Namespace` interface
per namespace whose members are `typeof wasm.X`, plus declarations of the
JavaScript the facade adds. `tests/facade/surface.test.mjs` checks the declared
surface equals the runtime one, `tests/facade/typed_declarations.test.mjs` that
no `any` is published, and `npm run test:dts` compiles consumers under three
`lib`/module settings; `mise run wasm-test` runs all three.

`types/generated/<crate>/` holds the JSON contract types, generated by
`scripts/generate-contract-types.mjs` from each crate's checked-in JSON Schemas
(`finstack-quant/<crate>/schemas/`). Every crate is one module whose types keep
their Rust names (the schema index's `type_name`); `finstack-quant-wasm/types`
re-exports each crate as a namespace (`import type { calibration } from
'finstack-quant-wasm/types'`, then `calibration.MarketDatum`), because the same
Rust name can appear in several crates. The package root re-exports the envelope
types the facade signatures use (`CalibrationEnvelope`, `MaterializationReport`,
...). Integer fields in these JSON envelopes are `number`. Regenerate with
`mise run gen-write`; verify without mutating the tree with
`mise run gen-check`.
`npm run test:dts` compiles the published types under `NodeNext` with
`skipLibCheck: false`, and `tests/facade/contract_types.test.mjs` type-checks real
runtime outputs against them.

## Presenting server-side results

An application that prices on a server (for example with the Python package)
and renders in the browser does not need to load WebAssembly. It uses three
parts of this package, which is the whole contract between the engine and a
user interface; the repository ships no UI components.

| Part                                  | Import                                                                                                | Loads WASM          |
| ------------------------------------- | ----------------------------------------------------------------------------------------------------- | ------------------- |
| Types generated from the Rust schemas | `import type { valuations } from 'finstack-quant-wasm/types'`                                         | no                  |
| JSON codec that checks a schema       | `import { createWireCodec } from 'finstack-quant-wasm/codec'`                                         | no                  |
| Schemas                               | `schema.get(selector, 'bundled')` here, or `finstack_quant.schema.get(selector, "bundled")` in Python | only when read here |

The `"bundled"` profile is the canonical contract with every referenced
document inlined under `$defs`. The codec takes that form and rejects a
schema that still references another document. Serve the schema from the same
process that prices, so the browser validates against the engine version that
produced the payload:

```python
# server (Python)
from finstack_quant import schema

VALUATION_RESULT_SCHEMA = schema.get("valuation_result.schema.json", "bundled")  # JSON text
payload = result.to_json()  # the canonical JSON of a ValuationResult
```

```ts
import init, { schema } from 'finstack-quant-wasm';
import type { ValuationResult } from 'finstack-quant-wasm';
import { createWireCodec } from 'finstack-quant-wasm/codec';

// This sample reads the schema and a payload from the facade so that it runs
// on its own. A server-priced application fetches both texts from its
// service and needs neither `init` nor `schema`.
await init();
const bundled = schema.get('valuation_result.schema.json', 'bundled');
const payloadText = JSON.stringify((bundled.examples as unknown[])[0]);

const codec = createWireCodec(bundled);
// Throws if the payload breaks the schema.
const result = codec.parse(payloadText) as ValuationResult;
result.value.currency; // 'USD'
// Validates again and writes JSON text.
const text: string = codec.stringify(result);
```

Two rules:

- **Engine JSON is plain JSON.** Every integer written as a number fits the
  safe range, decimal amounts are strings, and a 64-bit random seed is a
  decimal string such as `"18446744073709551615"`. `JSON.parse` and
  `JSON.stringify` therefore carry a payload exactly, and it matches the
  types under `finstack-quant-wasm/types`. The codec adds the check against
  the schema and rejects an integer outside the safe range.
- **Pin one version.** Types, codec and schema describe one engine version.
  Install the npm package at the version of the Python package on the server.

`tests/facade/codec.test.mjs` covers the codec, and
`tests/facade/contract_types.test.mjs` parses engine-written JSON with it and
type-checks the result against `ValuationResult`. `mise run
wasm-consumer-check -- <tarball>` installs a packed tarball into a fresh
project and imports the codec from it.

## WASM Object Disposal

Most functions return plain JavaScript values and need no manual cleanup.
Every class generated by `wasm-bindgen` owns WebAssembly heap memory and
exposes `free()`. Call it when a handle is no longer needed; do not use the
object afterward. When the JavaScript runtime defines `Symbol.dispose`,
`wasm-bindgen` also installs `[Symbol.dispose]` as the same function, so
explicit-resource-management syntax is supported. Each class declares both
`free()` and `[Symbol.dispose]()`; the package declares `Symbol.dispose` itself
(as `@types/node` does), so ES2020 consumers compile without TypeScript's
`esnext.disposable` library.

## Building

From the repository root:

```bash
mise run wasm-build   # development web build (fast dev profile) -> pkg/
mise run wasm-pkg     # web + node targets, release -> pkg/ and pkg-node/
python3 scripts/ci/clean_workspace.py --wasm   # remove wasm-pack output and wasm32 artifacts
```

Package-local equivalents:

```bash
npm run build         # wasm-pack build --target web    --out-dir pkg
npm run build:node    # wasm-pack build --target nodejs  --out-dir pkg-node
npm run bench         # Node micro-benchmarks (requires build:node)
```

`wasm-pack`, `wasm-bindgen` (matching the `wasm-bindgen` crate in
`Cargo.lock`), binaryen's `wasm-opt`, the `wasm32-unknown-unknown` target, and
Node are pinned in [`../mise.toml`](../mise.toml); `mise install` provisions
them, and wasm-pack uses the pinned `wasm-bindgen` and `wasm-opt` instead of
downloading its own.

## Verification

```bash
mise run wasm-test    # wasm-bindgen tests, web + node builds, facade and declaration tests
mise run wasm-lint    # prettier --check, eslint, and the to_js_value serializer check
mise run wasm-doc     # JSDoc completeness and documented-sample type checks
mise run rust-test    # workspace nextest, including this crate's host tests
```

`mise run all` runs `wasm-lint` (through pre-commit) and `wasm-test`; `wasm-doc` runs in
the nightly tier, `mise run all --full`. The four test
layers, what each one catches, and how to run them individually are documented in
[`tests/README.md`](tests/README.md).

Do not run `cargo test` directly in this workspace; use `mise run rust-test` or
`cargo nextest`.

## Adding or changing a binding

Follow [`../.agents/rules/wasm/code-standards.md`](../.agents/rules/wasm/code-standards.md).
The rules that the gates actually enforce:

- Wrapper types are **named** structs with a `pub(crate) inner` field
  (`pub struct JsBond { pub(crate) inner: Bond }`), never tuple structs — tuple
  structs block safe extraction from `JsValue`.
- `src/api/mod.rs` declares `pub mod` per domain and adds no glob re-exports;
  `src/lib.rs` does not `pub use api::*`, which is what keeps the `core` module from
  shadowing `std::core`.
- Serialize with `crate::utils::to_js_value`; map errors with
  `crate::utils::to_js_err`. No `unwrap`, `expect`, or `panic`
  (denied at the crate root).
- Keep validation logic in a private `*_inner` helper returning the domain error and
  make the `#[wasm_bindgen]` function a thin converter, so native tests can assert on
  the error while JS still receives a structured one.
- Every JS-facing callable documents each caller-supplied input with a substantive
  `@param` (by its camelCase name) in the Rust doc comment, placed **before** the
  `#[wasm_bindgen]` attribute (`mise run wasm-doc`).
- Type every `JsValue` parameter and return with `unchecked_param_type`,
  `unchecked_optional_param_type` or `unchecked_return_type`, and give a
  snake_case parameter a camelCase `js_name`.
- Add the new name to the matching `exports/*.js` namespace, run
  `mise run gen-write` (it regenerates `index.d.ts` and `facade-surface.json`),
  then extend the relevant suite under `tests/`.

Cross-language parity is a separate contract; see
[`../finstack-quant-py/README.md`](../finstack-quant-py/README.md) and
[`../.agents/rules/wasm/javascript-usage-standards.md`](../.agents/rules/wasm/javascript-usage-standards.md).

## License

MIT OR Apache-2.0
