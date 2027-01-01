# Split finstack-quant-core into domain sub-crates and promote shared math

**Status:** Proposed. Written on 31 December 2026 against `master` at
`dbe32867c3`.

This plan proposes splitting `finstack-quant-core` into four cohesive sub-crates
behind a thin umbrella — mirroring `finstack-quant/valuations/` — isolating
runtime `jsonschema` validation, and promoting two shared numerical primitives
from `econ` into `core/math`. It does not change engine code or manifests.

[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
[Architecture](../../../ARCHITECTURE.md) ·
[Code standards](../../../.agents/rules/rust/code-standards.md) ·
[Feature flags plan](FEATURE-FLAGS-2026-12-31.md) ·
[Econ crate split plan](ECON-CRATE-SPLIT-2026-12-31.md) ·
[Build feature alignment test](../../../scripts/tests/test_build_feature_alignment.py)

## Summary and motivation

`finstack-quant-core` holds ~109k lines of non-test Rust across 24 top-level
modules. Roughly 72% sits in three subtrees (`math` 35.9k, `market_data` 28.0k,
`dates` 14.4k). Because every crate in the workspace depends on
`finstack-quant-core`, three structural costs compound:

1. **Unnecessary downstream rebuilds.** Editing a curve or surface in
   [`finstack-quant/core/src/market_data`](../../../finstack-quant/core/src/market_data)
   rebuilds `econ` (~180k LOC), `analytics`, `features`, `curve_fit`,
   `covenants`, and `arrow-interchange` even though none of them use
   `market_data` or `core::cashflow`.
2. **Sequential compilation of `math`.** `core/src/math` (~36k LOC, owning
   `nalgebra`, `num-bigint`, `num-rational`, and `libm`) compiles inside the
   same crate as `dates`, `money`, and `market_data`.
3. **Workspace-wide `jsonschema` dependency.**
   [`finstack-quant/core/src/schema`](../../../finstack-quant/core/src/schema)
   (2,958 LOC) is the only non-test consumer of `jsonschema` in `core`
   (`core/src/wire/tests.rs` uses it only in tests), pulling `jsonschema` (and
   its `ahash`/`getrandom` WASM plumbing) into the base of the entire workspace.

Measured non-test LOC and consumer count across the 25 library crates:

| Module | Non-test LOC | Share | Library consumers | Notes |
| --- | ---: | ---: | --- | --- |
| `math` | 35,924 | 33% | 24 / 25 | All except `arrow-interchange` |
| `market_data` | 28,019 | 26% | 19 / 25 | Unused by `econ`, `analytics`, `features`, `curve_fit`, `covenants`, `arrow-interchange` |
| `dates` | 14,415 | 13% | 25 / 25 | Shared across every crate |
| `money` | 4,459 | 4% | 19 / 25 | Unused by `econ`, `analytics`, `features`, `curve_fit`, `factor`, `arrow-interchange` |
| `cashflow` | 3,890 | 4% | 16 / 25 | Pricing, cashflow, and statements stack only |
| `schema` | 2,958 | 3% | — | Only non-test consumer of `jsonschema` in `core` |
| `expr` | 1,688 | 1.5% | 3 / 25 | `statements`, `statements-analytics`, `valuations/composite` |
| `rating_scales` | 782 | 0.7% | 1 / 25 | Retained in `core/base` for future credit-rating / WARF reuse |
| Shared plumbing | ~16,900 | 15% | — | `types`, `generated`, `wire`, `contract`, `error`, `canonical`, `config`, `table`, `decimal`, `currency`, `validation`, `explain`, `parallel`, `embedded_registry`, `serde_guard` |

### Proposed ownership

- **Umbrella pattern like `valuations/`.** Keep `finstack-quant-core`
  re-exporting `math`, `market_data`, `cashflow`, and `schema` at unchanged
  `finstack_quant_core::*` paths while non-market-data crates depend directly on
  `core/base` (+ `core/math`).
- **Isolate runtime `jsonschema`.** Keep metadata-only `SchemaArtifact` types
  in `core/base` and move `ValidatorCache` and `jsonschema` into `core/schema`.
- **Keep `core::cashflow` with `core/market-data` and keep `core::rating_scales`
  in `core/base`.** `core::cashflow` belongs next to `market_data::scalars`;
  `core::rating_scales` stays in `core/base` so future credit-rating and WARF
  calculations can reuse it across crates.

## Target `core/` sub-crate map

The target is conditional on the pilot. Most consumers share dates,
money, errors and wire types. Keep those together and measure each
additional boundary against the simpler layout.

| Package / path | Approx. LOC | Modules owned | Workspace and notable third-party deps |
| --- | ---: | --- | --- |
| `finstack-quant-core-base` (`core/base`) | ~38k | `error`, `currency`, `decimal`, `dates`, `money`, `types`, `contract`, `wire`, `canonical`, `config`, `table`, `validation`, `explain`, `parallel`, `embedded_registry`, `serde_guard`, `generated`, `rating_scales`, and metadata-only schema types (`SchemaArtifact`, `SchemaKind`, `SerdeSchema`, `JSON_SCHEMA_DIALECT`, `example*`, `find_schema_artifact`) | `serde`, `serde_json`, `schemars`, `time`, `rust_decimal`, `sha2`, `indexmap`, `smallvec`, `phf`, `lru`, `rustc-hash`, `thiserror`, `tracing`, native `rayon` (**no `nalgebra`, no `jsonschema`**) |
| `finstack-quant-core-math` (`core/math`) | ~37k | `math/*` (stats, linalg, special functions, interp, integration, distributions, random, solver, solver_multi + BFGS, summation, scaled + power-of-two scaling, compounding, growth, probability, time_grid, piecewise, units) | `core/base`, `nalgebra`, `num-bigint`, `num-rational`, `num-traits`, `libm`, `smallvec` |
| `finstack-quant-core-market-data` (`core/market-data`) | ~32k | `market_data/*`, `cashflow/*` (`primitives`, `discounting`, `xirr`), and the `market_data` `to_table()` impls from `table_exports.rs` | `core/base`, `core/math` |
| `finstack-quant-core-schema` (`core/schema`) | ~3k | `ValidatorCache`, `bundle`, `compact_schema`, `generator` (`run_schema_generator`, `run_schema_publication`, `build_schema_index`, `sync_generated_files`), and `core::schema::ARTIFACTS` | `core/base`, `core/math`, `core/market-data`, `jsonschema` (**isolates `jsonschema`**) |
| `finstack-quant-core` (`core` umbrella) | ~2k | `expr` (1,688 LOC) + flat re-exports of all four sub-crates at unchanged `finstack_quant_core::*` paths | All 4 sub-crates |

## Proposed dependency graph and code seams

```text
Level 0:  core/base         (~38k LOC: primitives, dates, money, wire, table, rating_scales, schema metadata)
Level 1:  core/math         (~37k LOC: math/* and approved promotions; owns nalgebra, num-*, libm)
Level 2:  core/market-data  (~32k LOC: market_data/*, cashflow/*, market_data table_exports)
Level 3:  core/schema       (~3k LOC: ValidatorCache, bundle, compact, generator, ARTIFACTS; owns jsonschema)
Umbrella: finstack-quant-core (expr + unchanged finstack_quant_core::* re-exports)
```

Verify these boundaries at each extraction.

1. **[`types/rates.rs`](../../../finstack-quant/core/src/types/rates.rs) line 36**
   imports a single constant from `math`: `BASIS_POINTS_PER_UNIT`. Define it in
   `core/base` (and re-export it in `core/math::units`) so `core/base` has zero
   dependency on `core/math`.
2. **`core/src/math` is already clean at the base.** It has zero dependency on
   `dates`, `money`, `currency`, `market_data`, `cashflow`, `expr`, `config`,
   `canonical`, or `schema`; it imports only `Error`/`InputError`/
   `NonFiniteKind`/`ErrorKind`, `validation::validate_f64_positive`, and
   `wire::serde_parse` from `core/base`.
3. **`core/src/wire` is clean in production code.** It does not import
   `market_data` or `jsonschema` outside `#[cfg(test)]` (`wire/tests.rs` uses
   `jsonschema` only for tests).
4. Move each inherent method with its type. In
   [table exports](../../../finstack-quant/core/src/table_exports.rs),
   `Schedule`, `PeriodPlan`, `FxRateResult` and `FxMatrix` belong in base.
   `ConvertedMoney` and market-data methods follow their market owners.
5. [SchemaArtifact::generate](../../../finstack-quant/core/src/schema/registry.rs#L260)
   builds a validator and checks examples. Metadata validation uses both
   `validate_relative_path` and `jsonschema::Uri`. Keep metadata and typed
   render callbacks below validation. The umbrella owns validated rendering
   until Slice 3. Base must never depend on the validator.

### Downstream consumer slimming

| Workspace crates | New core dependency | What gets dropped from normal builds |
| --- | --- | --- |
| `arrow-interchange` | `core/base` | `math`, `market_data`, `cashflow`, `jsonschema` |
| `econ` (and future `econ/*`), `analytics`, `features`, `curve_fit`, `covenants` | `core/base` + `core/math` | ~32k LOC of `market_data` + `cashflow`, plus `jsonschema` (validation tooling and dev-tests only) |
| Pricing, valuations, statements, portfolio, bindings | `finstack-quant-core` umbrella | Unchanged paths; `core/schema` can be dropped from leaf pricing crates later if desired |

## Shared math promotions from `econ` to `core/math`

### Promote

1. **Dense unconstrained inverse-BFGS minimizer.** Move
   [`finstack-quant/econ/src/optimize.rs`](../../../finstack-quant/econ/src/optimize.rs)
   (576 LOC) into `core/math/src/solver_multi/` alongside
   `LevenbergMarquardtSolver`. Today `core/math::solver_multi` covers only
   sum-of-squares residuals; `econ`'s implementation is a deterministic,
   Armijo-backtracking, scale-separated dense inverse-BFGS solver on `nalgebra`
   with identical native/WASM behavior and zero new dependencies.
2. **Power-of-two array and series scaling.** Move
   [`finstack-quant/econ/src/scale.rs`](../../../finstack-quant/econ/src/scale.rs)
   (356 LOC: `power_of_two_scale`, `midpoint_power_of_two_scale`, and
   subnormal-safe `frexp`/`scalbn` level scaling) into `core/math/src/scaled.rs`
   next to `ScaledFloat`.
3. **Optional deduplication candidate: B-spline basis evaluator.** Both
   [`finstack-quant/econ/src/smooth/spline.rs`](../../../finstack-quant/econ/src/smooth/spline.rs)
   (`basis_at`) and
   [`finstack-quant/curve_fit/src/design.rs`](../../../finstack-quant/curve_fit/src/design.rs)
   (`SplineState`) compute spline bases independently. Unify them into
   `core/math/src/interp/` only after auditing knot and boundary conventions
   (see [D3](#open-decisions)).

### Keep in `econ` / `econ/core`

- All econometric estimators, specifications, and inference policies (`linear`,
  `logit`, `quantile`, `garch`, `kalman`, `pca`, `var`, `vecm`, `survival`,
  etc.).
- Any routine needing `clarabel`, `calamine`, `zip`, or `csv`.
- Econometrics-specific helpers (`HacKernel`/`long_run_sum`,
  `exact_period_pairs`, `critical_value`, `require_score_overlap`), which belong
  in `econ/core` per [ECON-CRATE-SPLIT-2026-12-31.md](ECON-CRATE-SPLIT-2026-12-31.md).

## Measurement and stop rule

In Wave 0 record revision, hardware, toolchain, jobs, target, build profile,
cache state and enabled features. Use at least three matched trials per
configuration. Record median and range for clean builds, incremental
market-data, regression and schema edits, peak memory, crates rebuilt,
`mise run python-build` and the same optimized WASM package (raw and gzip
bytes). Isolate cold runs. Repeat after each pilot with unrelated changes
held constant.

Declare the workload that must improve and acceptable regressions before
measuring. Proceed only for repeatable gains beyond observed noise within
those limits and unchanged numerical, schema and host behavior. Otherwise
retain the smaller proven layout. Domain work proceeds on retained owners.

## Delivery slices

Pilot Slice 1 in Wave 1. Settle schema ownership before AI and UI work.
In Wave 2 apply justified Slices 2–4 in order. Evaluate Slice 5 after
[EV-S2](ECON-2026-12-31-VALIDATION.md) and before moving its consumers
in the [Econ split](ECON-CRATE-SPLIT-2026-12-31.md). IO is independent.

### Slice 1 · Extract `core/base` and `core/math`

**Edit and create**

- Move `BASIS_POINTS_PER_UNIT` into `core/base` and re-export it in
  `core/math::units`.
- Create `finstack-quant/core/base` (`finstack-quant-core-base`) and
  `finstack-quant/core/math` (`finstack-quant-core-math`).
- Register both in root [`Cargo.toml`](../../../Cargo.toml) (`members` and
  `default-members`) and re-export from
  [`finstack-quant/core/src/lib.rs`](../../../finstack-quant/core/src/lib.rs).

Move the date and FX table methods with their owners. Keep cross-owner
tests at the umbrella. Move schema metadata into base in this slice.
Since an inherent method must live with its type, replace the validated
`SchemaArtifact::generate()` here with a schema function in the umbrella
and change all callers together. Check invalid IDs, documents and examples
before moving on. Build a base/math consumer without market data or
`jsonschema`.

**Done when** scoped lint and tests pass for base, math, the umbrella and
the pilot consumer, the slice gate passes and the comparison is recorded.

### Slice 2 · Extract `core/market-data`

**Edit and create**

- Create `finstack-quant/core/market-data` (`finstack-quant-core-market-data`)
  containing `market_data/*`, `cashflow/*`, and the `market_data` impls from
  `table_exports.rs`.
- Re-export `market_data` and `cashflow` from `finstack-quant-core` so all
  public paths stay unchanged.

**Done when** scoped lint/tests and `mise run slice-gate` pass.

### Slice 3 · Extract `core/schema` (`jsonschema` isolation)

**Edit and create**

- Keep `SchemaArtifact` data, `SchemaKind`, `SerdeSchema`, example helpers,
  `find_schema_artifact` and typed schema construction in base.
- Move the validated function from Slice 1 with the registry. Keep
  `ValidatorCache`, `compact::check_source`, path
  checks, bundling, publication, `ARTIFACTS` and `jsonschema::Uri::parse`
  in `core/schema`. Ensure all public rendering and publication paths
  validate IDs, documents and examples.
- Prove rejection of malformed IDs, invalid paths, authoring views and
  invalid examples. Compare the canonical corpus before and after.

**Done when** `cargo tree -e normal` for base, math and market data shows
no validator dependency, `mise run gen-check` passes and all registration
and publication tests still reject invalid documents.

### Slice 4 · Switch non-market-data workspace crates to lean `core` sub-crates

**Edit**

- Point `arrow-interchange` at `finstack-quant-core-base`.
- Point `econ` (or `econ/*`), `analytics`, `features`, `curve_fit`, and
  `covenants` at `finstack-quant-core-base` and `finstack-quant-core-math`
  (put generators requiring validation in a separate tooling package
  outside the normal consumer dependency graph).
- Verify [`scripts/tests/test_build_feature_alignment.py`](../../../scripts/tests/test_build_feature_alignment.py)
  remains green, and confirm editing `core/market-data` no longer recompiles
  `econ`, `analytics`, `features`, `curve_fit`, or `covenants`.

**Done when** affected consumers pass scoped checks and build isolation is verified.

### Slice 5 · Promote BFGS and power-of-two scaling from `econ` and update docs

**Edit**

- Promote only reusable inverse-BFGS and power-of-two primitives.
  [Scaling](../../../finstack-quant/econ/src/scale.rs) calls Econ checks
  and `map_core_numeric`. Keep estimator-specific checks and error mapping
  in Econ. Preserve solver limits and failure behavior. Without a second
  consumer, leave the helpers with their Econ owner.
  to `core/math/src/scaled.rs`; switch `econ` to call the `core/math` APIs.
- Evaluate B-spline basis deduplication (`econ/src/smooth/spline.rs` vs
  `curve_fit/src/design.rs`) per [D3](#open-decisions).
- Update [`ARCHITECTURE.md`](../../../ARCHITECTURE.md) (crate map, dependency
  direction, and calculation index) and
  [`.agents/rules/selective-test-running.mdc`](../../../.agents/rules/selective-test-running.mdc).

**Done when** `mise run all --full` passes with unchanged numerical results
across Rust, Python, WASM, and goldens.

## Open decisions

| ID | Decision | Recommendation | Alternative |
| --- | --- | --- | --- |
| D1 | Placement of `core::expr` (1,688 LOC) | Keep in the `finstack-quant-core` umbrella; only `statements`, `statements-analytics`, and `valuations/composite` use it. | Move into `core/base`. |
| D2 | Placement of `core::cashflow` (3,890 LOC) | Keep inside `core/market-data`, preserving `finstack_quant_core::cashflow` and its `market_data::scalars` dependency. | Fold into `finstack-quant-cashflows` (breaking path move). |
| D3 | B-spline basis deduplication (`econ` vs `curve_fit`) | Audit knot/boundary conventions in Slice 5 and unify only if they match exactly. | Defer to a separate follow-up plan. |
