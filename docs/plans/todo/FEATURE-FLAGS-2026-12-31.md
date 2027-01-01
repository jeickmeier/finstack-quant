# Smaller WASM builds with feature flags

**Status:** Proposed. Slices 1 and 2 are in Wave 2 and Slices 3 and 4 in Wave 3.
Written on 31 December 2026 against `master` at `dbe32867c3`. Re-scoped on
1 January 2027.

The goal is a smaller WASM download. An application that needs only part of
Finstack Quant should be able to load a build that holds only that part.

**Scope, as the owner decided on 1 January 2027:**

- **WASM** gets the feature flags, to reduce file size.
- **Python** always builds the full project and gets no flags.
- **Rust** gets flags only if they shorten builds, tests or CI. See
  [Rust builds](#rust-builds).

[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
[Architecture](../../../ARCHITECTURE.md) ·
[Code standards](../../../.agents/rules/rust/code-standards.md) ·
[Build feature alignment test](../../../scripts/tests/test_build_feature_alignment.py)

## What makes the file large

The [0.9.0 release](../../../changelog/0.9.0.md) measured the optimized WASM
file at 36.8 MB, or 6.07 MB with Brotli. Adding the schema registries and the
JSON Schema validator took it there from 29.7 MB (5.15 MB with Brotli). Slice 1
measures the current version.

The optimized build already drops any code that nothing reaches. Reading the
source shows three things that keep code in the file. Slice 1 checks for others.

1. **The WASM exports.** Every `#[wasm_bindgen]` function under
   [`finstack-quant-wasm/src/api/`](../../../finstack-quant-wasm/src/api/mod.rs)
   keeps the code it calls.
2. **The schema registry.** `domain_registries()` in
   [`finstack-quant/src/schema.rs`](../../../finstack-quant/src/schema.rs) lists
   all 17 domains. One schema lookup keeps the schema code of every domain.
3. **The instrument registries.** `FAMILIES` and `STANDARD` in
   [`standard.rs`](../../../finstack-quant/valuations/src/pricer/standard.rs),
   and `InstrumentJson`, list all seven instrument families. Any build with
   `valuations` keeps all seven.

Flags therefore go on the exports and on these lists. The domain crates can stay
ordinary dependencies, because unreached code is dropped. Making a dependency
optional shortens compile time, not the file.

## Candidate profiles

Slice 1 decides which of these are worth building. Source lines are only a rough
guide, because they do not convert to bytes.

| Profile | WASM namespaces besides `core` and `schema` | Source lines | Share of `full` |
| --- | --- | ---: | ---: |
| `analytics` | `analytics`, `features`, `curve_fit`, `models.factor` | 160k | 14% |
| `econ` | `econ` | 288k | 25% |
| `pricing` | `cashflows`, `models` (without `factor`), `valuations`, `calibration`, `margin` | 718k | 62% |
| `corporate` | `cashflows`, `covenants`, `statements`, `statements_analytics`, `valuations` | 785k | 68% |
| `portfolio` | `pricing` and `corporate`, plus `models.factor`, `attribution`, `scenarios`, `portfolio` | 947k | 82% |
| `full` (default) | Everything | 1,150k | 100% |

The WASM modules share code, which limits how they can be divided:

- `models` contains both the model kernels and `factor`. Split them so
  `analytics` can take `factor` alone.
- `valuations` uses the `calibration`, `cashflows`, `models` and `margin` code.
  `corporate` therefore carries part of each, even where their namespaces are
  absent.
- `statements_analytics` uses `statements`, `covenants` and `valuations`.
- `scenarios` uses `statements`, `valuations` and `attribution`.
- `portfolio` uses `scenarios`, `attribution`, `models`, `factor` and
  `valuations`.

## Rules

- **The full build stays the default.** Generated files, parity checks and
  `mise run all` keep using it.
- **Every schema reference resolves.** A profile registers each enabled domain
  and every schema those domains refer to.
- **One profile per page.** Two WASM files on a page duplicate shared code and
  cannot pass class instances to each other. An application that needs two
  profiles should load a larger one.
- **Publish a profile only if it meets its size target.** Each one adds a build,
  a test run and a package to maintain.

Out of scope: flags for single numerical engines, flags on individual schema
types, an `arrow` flag, Python wheel variants and testing every combination of
flags.

## Delivery slices

### Slice 1 · Measure the current file

No product code changes.

- Build the release package with `mise run wasm-pkg`. Record the raw, optimized,
  gzip and Brotli sizes from `size-report.json`.
- Build once more with function names kept, and add up bytes by crate. Report
  these separately: each instrument family, the schema registries, the schema
  validator, data, and bytes that cannot be assigned to a crate.
- Choose the profiles to build and a target size for each
  ([D1](#open-decisions)).

**Done when** the parts add up to the measured file and the owner has agreed the
profiles and targets.

### Slice 2 · `analytics` and `econ`

The crates in these two profiles depend only on `core`, so no domain crate has to
change.

- [`finstack-quant-wasm/Cargo.toml`](../../../finstack-quant-wasm/Cargo.toml):
  add `default = ["full"]`, `full`, `analytics` and `econ`. Turn off default
  features on the umbrella dependency and pass the chosen profile through.
- [`src/api/mod.rs`](../../../finstack-quant-wasm/src/api/mod.rs): put each
  domain module behind its feature. Separate `factor` from the rest of `models`.
  Remove any helper that a reduced build leaves unused, or gate it with its
  caller. Do not suppress the warning.
- [`finstack-quant/Cargo.toml`](../../../finstack-quant/Cargo.toml) and
  [`schema.rs`](../../../finstack-quant/src/schema.rs): add matching features
  with `default = ["full"]`, and put each registry row and `instrument_types()`
  behind them. Leave the dependencies and re-exports alone, so Python and Rust
  builds do not change.
- [`build-web.mjs`](../../../finstack-quant-wasm/scripts/build-web.mjs): accept a
  profile, write it to its own directory and record its size with
  [`measure-web.mjs`](../../../finstack-quant-wasm/scripts/measure-web.mjs).
- Give each profile an `index.js` with only its namespaces. Reuse the files in
  `exports/`, except that `analytics` needs its own `models` file with `factor`
  alone. Run
  [`gen-facade-dts.mjs`](../../../finstack-quant-wasm/scripts/gen-facade-dts.mjs)
  on its exports. Ship the contract types and codec unchanged, because they are
  outside the WASM file.
- Import each package in Node and a browser. Run a public example for each
  namespace, resolve every bundled schema, and check that omitted namespaces are
  absent at runtime and rejected by TypeScript.

If a profile is larger than Slice 1 predicted, find what still reaches the
omitted code before adding more flags.

**Done when** both profiles meet their targets and pass these checks, and the
full package's exports, declarations and parity results are unchanged.

### Slice 3 · `pricing`, `corporate` and `portfolio`

Build and measure these first with the Slice 2 method alone. Each still carries
all seven instrument families.

Add family flags only if a profile needs them to reach its target, and only for
families that Slice 1 showed to be large. They reach much further into the
library:

- [`valuations/Cargo.toml`](../../../finstack-quant/valuations/Cargo.toml): add a
  feature for each family, with all seven on by default. `structured-credit`
  needs `fixed-income` and `rates`. Keep the family crates as ordinary
  dependencies unless the timing check below favours making them optional.
- Gate the family entries in
  [`standard.rs`](../../../finstack-quant/valuations/src/pricer/standard.rs),
  [`instruments/mod.rs`](../../../finstack-quant/valuations/src/instruments/mod.rs),
  [`json_loader.rs`](../../../finstack-quant/valuations/src/instruments/json_loader.rs),
  [`results/mod.rs`](../../../finstack-quant/valuations/src/results/mod.rs) and
  the [schema registry](../../../finstack-quant/valuations/src/schema/registry.rs).
  `LeveredRealEstateEquity` needs `equity`.
- Gate the matching WASM pricing exports.
- Six other library crates depend on `valuations`: `attribution`, `calibration`,
  `portfolio`, `scenarios`, `statements` and `statements-analytics`. Each must
  turn off the default families and name those it needs. If one does not, it
  switches all seven back on. The WASM crate selects the rest.
- `portfolio`, `scenarios` and `attribution` publish schemas that hold the whole
  instrument list, and each tests its own schema. Each of them therefore names
  all seven, or a build of that crate alone would generate a different schema.
  So family flags can shrink `pricing` and `corporate` only. The `portfolio`
  profile always carries all seven.
- `calibration` depends on the `credit` and `rates` crates directly, so both stay
  in every profile with `valuations`. `statements` uses `fixed-income` and
  `rates`, and its tests also use `equity`. `statements-analytics` uses all three.
- An instrument type left out of a build must return an error that names the
  type.
- Time the builds before merging family flags, as described under
  [Rust builds](#rust-builds).

**Done when** each profile to be published meets its target and passes the
Slice 2 checks, `mise run all` passes on the full build, and any family flags
leave the gate no slower or the owner has accepted the cost.

### Slice 4 · Nightly checks and documentation

- Build and test each published profile in the nightly tier
  (`mise run all --full`) and at release. Keep them out of `mise run all` and the
  pull request checks, because each is another full optimized WASM build.
- Explain how to choose a profile in the
  [WASM README](../../../finstack-quant-wasm/README.md). Record the flags in
  [`ARCHITECTURE.md`](../../../ARCHITECTURE.md) and the
  [code standards](../../../.agents/rules/rust/code-standards.md).

**Done when** the nightly tier covers every published profile and the pull
request checks take no longer than before.

## Rust builds

Flags for Rust wait for a measured gain in build, test or CI time. Reading the
build tasks suggests most would not bring one. Nothing has been timed yet.

- The gate compiles and lints the whole workspace, so leaving crates out of the
  umbrella crate saves it nothing.
- `mise run rust-test-crate -- <package>` already builds only what that package
  depends on. Tests for `analytics` or `econ` build that crate, `core` and the
  shared test helpers.
- Cargo compiles a crate again for each different set of features. A reduced
  build would add work beside the full one, not replace it.

The case worth timing is the instrument families. Tests for `statements` build
all seven, although they use only three. Family flags would change that, because
`statements` would stop asking for the other four.

Time `mise run rust-test-crate -- finstack-quant-statements` and the full gate
with and without the family flags, both from clean and after a one-file edit. Try
it with the family crates optional too, since that is what skips compiling them.

- If the crate's tests get faster and the gate gets no slower, the flags are
  worth having for Rust as well.
- If the gate gets slower, the owner weighs that against the WASM saving before
  the flags are merged.

## Effect on other plans

- No other plan waits for this one.
- [Backtesting](BACKTESTING-ENGINE-2026-12-31.md) joins `portfolio` and `full`
  when `BT1` adds its WASM module.
- [`SC-S1.3`](STRUCTURED-CREDIT-DESK-2026-12-30.md) adds `covenants` to the
  credit code. Measure `pricing` again after it lands.

## Open decisions

| ID | Decision | Recommendation | Alternative |
| --- | --- | --- | --- |
| D1 | Which profiles to build, and the target size of each | Decide from the Slice 1 measurements, before Slice 2. Set the target on the Brotli size, which is what a browser downloads. | Publish every profile that builds, whatever it saves. |
| D2 | How profiles are distributed | One npm package per profile. Each can reuse nearly all of the `exports/` files and installs only its own WASM file. | Entry points in one package, such as `finstack-quant-wasm/analytics`. There is one package to release, but every install carries every WASM file. |
| D3 | Schema lookup and validation in reduced profiles | Keep both for the enabled domains, so the contract layer works the same in every profile. | Leave them out of a profile if Slice 1 shows they are still a large share of it. |
