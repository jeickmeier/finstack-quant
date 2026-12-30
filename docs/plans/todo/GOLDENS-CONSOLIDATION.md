# Goldens harness: spec and implementation plan

**Approved · 2026-12-29 · Inventoried on `master` at `95f6334fbc` · Implementation has not started.**

A golden is a test that runs the engine's public API and compares the result
with values produced outside this repository: vendor screens, third-party
library runs or cited formulas. Every golden lives in one top-level harness,
`goldens/`. The harness holds the reference data, the generators, the
reconciliation write-ups and the Rust, Python and WASM tests that read them.
Nothing outside `goldens/` reads golden data. Crate tests keep regression pins
and inputs. Benches measure speed and memory on synthetic data and assert
nothing.

[Spec](#spec) · [Inventory](#inventory) · [Slices](#implementation-slices) · [Verification](#verification) · [Risks](#risks) · [Decisions](#decisions)

## Spec

### Problem

External-source fixtures and their readers are spread across 86 test
directories in eight crates, 14 `src/` unit-test modules, 9 benches and
examples, 17 Python and 17 WASM test files. Generators live in
[scripts/golden/](../../../scripts/golden/) and in 33 scripts beside their
data. Write-ups live in
[docs/vendor-reconciliation/](../../vendor-reconciliation/). The Python and
WASM suites reach into crate test trees by relative path.

Three practices blur what a golden is:

- **Unit tests check internals against outside references.** Examples are
  `pub(super)` 30/360 variants in
  [thirty360.rs](../../../finstack-quant/core/src/dates/daycount/thirty360.rs),
  `pub(crate)` quantile solver internals in
  [quantile.rs](../../../finstack-quant/econ/src/regression/quantile.rs), and
  the `pub(super)` `HomogeneousPool` in
  [cds_tranche/pricing/tests.rs](../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/tests.rs).
- **Benches assert correctness.** About 130 bench files across 21 bench
  directories check results against about 170 data files before timing.
  Those include QuantLib, NumPy and Decimal "controls" prepared offline, such
  as [models/benches/support](../../../finstack-quant/models/benches/support/README.md)
  and [core/benches/data](../../../finstack-quant/core/benches/data/README.md).
  The ledger tags these controls `regression_pin`, though their stated basis
  is independent.
- **Regression pins share the golden runner.** 28 pins in
  `valuations/tests/golden/data/pricing/regression_goldens/` are walked as
  goldens in all three hosts.

[ADR 0048](../../decisions/project/0048-reference-provenance-and-version-pinning.md)
rejected a central fixture directory. This plan replaces its location rule and
keeps every provenance, citation and version-pinning requirement.

### Definitions

| Term | Meaning |
| --- | --- |
| Golden | A `goldens/` test that calls the public API of a released engine crate or binding and asserts its output against an external-source fixture, within a declared tolerance |
| External-source fixture | A data file ledgered as `vendor`, `external_generator` or `cited_formula` |
| `vendor` | Values copied from a vendor screen, API or published table |
| `external_generator.<name>` | An in-tree script that calls an independent third-party library (QuantLib, R, SciPy, NumPy, statsmodels, arch, Julia packages). The clause "or a declared non-financial schema/registry snapshot generator" is removed. |
| `cited_formula.<name>` | A short in-tree script implementing a formula from a cited source |
| `inputs`, `regression_pin`, `earlier` | Crate-local categories, unchanged |
| Bench | A Criterion target that measures time or memory on deterministic synthetic input. It contains no assertions about results and reads no data files. |

A value prepared offline with an independent tool but without an in-tree
generator is not evidence the harness can regenerate. Under this plan such a
value either gets a reproducing generator and becomes `external_generator`, or
is deleted. See [decision 1](#decisions).

### Target layout

```text
goldens/
  README.md                  entry point: definitions, layout, commands, how to add a golden
  fixtures.toml              repository-wide origin ledger (from scripts/golden/)
  __init__.py                makes goldens.generators.* runnable with `python -m`
  data/
    pricing/                 golden-schema fixtures walked by all three hosts
      known_discrepancies.json
      bloomberg/<instrument>/   JSON, screenshots, RECONCILIATION.md
      quantlib/<instrument>/
      published/<instrument>/   the 16 external fixtures from regression_goldens/
    market_data/sabr/
    core/  curve_fit/  econ/  models/  valuations/  (plus a folder per crate
                             whose bench controls are reproduced in slice 10)
  generators/
    quantlib/  bloomberg/  academic/   multi-folder suites (from scripts/golden/)
  reconciliation/            from docs/vendor-reconciliation/
  rust/                      crate finstack-quant-goldens, publish = false
    Cargo.toml
    src/lib.rs               shared fixture schema, tolerance, walker and report
    tests/pricing.rs         golden-schema walk, sharded by source
    tests/{core,curve_fit,econ,models,valuations}.rs
  python/                    pytest suite: conftest, schema, tolerance, runners, tests
  wasm/                      node --test suite and goldens.mjs path helper
```

Rules:

1. Every data file under `goldens/data/` is ledgered in an external-source
   category, and every external-source file is under `goldens/data/`.
   Domain-local generators sit beside the data they write. `generators/` holds
   suites that write into several folders.
2. Under `data/pricing/`, the first path segment names the source. The runners
   shard on it and validate `metadata.source` against it.
3. Golden tests use only public API: the crates' published items, the
   `finstack_quant` Python package and the WASM facade. A golden that needs an
   internal quantity gets a documented public API for it, or it is not a
   golden.
4. Only `goldens/rust`, `goldens/python`, `goldens/wasm` and generators read
   `goldens/data`.
5. Benches build synthetic input in code, at sizes chosen to expose scaling,
   and contain no result assertions. A bench may check a shape precondition
   (for example, a non-empty result) to stop the optimizer removing work.
6. Regression pins are ordinary crate tests with explicit inputs and pinned
   values. No walker discovers them.
7. ADR 0039 applies throughout. Golden tests call production code and compare
   with fixed fixture values under declared tolerances.

### How each host finds its data

- **Rust:** `goldens/rust` reads `concat!(env!("CARGO_MANIFEST_DIR"), "/../data/...")`
  with `include_str!`, and the pricing walker uses the same root at run time.
  No `.cargo/config.toml` change is needed.
- **Python:** `goldens/python/conftest.py` defines `DATA = Path(__file__).parents[1] / "data"`.
  `pyproject.toml` adds `goldens/python` to `testpaths`.
- **WASM:** `goldens/wasm/goldens.mjs` exports the data root and a JSON
  reader. Tests import the facade from `../../finstack-quant-wasm/index.js`.
  [run-facade-tests.mjs](../../../finstack-quant-wasm/scripts/run-facade-tests.mjs)
  takes a root argument so the same runner serves `tests/facade` and
  `goldens/wasm`.
- **Generators:** each one resolves output paths from the repository root. The
  QuantLib package runs as `python -m goldens.generators.quantlib.generate`.

### Running goldens

- `mise run goldens` runs all three hosts. Flags select one host
  (`--rust`, `--python`, `--wasm`), and `--filter <pattern>` narrows the Rust
  and Python runs. The Python and WASM runs reuse the built extension and
  package, as `python-test-file` and `wasm-test-built` already do.
- `mise run all` gains a `goldens` stage after the host builds. CI follows
  through `mise run all`.
- [slice_gate.py](../../../scripts/ci/slice_gate.py) selects the stage:
  - for any non-doc change under `finstack-quant/`;
  - for binding changes, running the Python or WASM host;
  - for `goldens/rust`, `goldens/python` or `goldens/wasm`, running that host;
  - for `goldens/data` or `goldens/generators`, running all three hosts plus
    lint.
  `.md` files under `goldens/` select lint only.
- `mise run rust-test-crate -- <package>` no longer runs that crate's goldens.
  Use `mise run goldens --rust --filter <domain>` alongside it.

### Enforcement

[check_fixture_origins.py](../../../scripts/checks/check_fixture_origins.py) gains:

- `LEDGER = "goldens/fixtures.toml"` and `ACADEMIC_DIR = "goldens/generators/academic/"`.
- **Location:** external-source entries start with `goldens/data/`, and
  crate-local entries do not.
- **Readers:** no Rust, Python or JavaScript file outside `goldens/` names
  `goldens/data` or a path into it. Docs and the docs site may link to it.
- **Benches:** no ledger entry and no file other than `.rs` or `.md` under any
  `benches/` directory.

Because `goldens/rust` is a separate crate, it cannot reach private items, so
rule 3 is enforced by the compiler for Rust. The Python and WASM suites import
only the public package and facade.

The `fixture-origins` hook pattern in `.pre-commit-config.yaml` becomes
`^goldens/`. A test in
[test_check_fixture_origins.py](../../../scripts/tests/test_check_fixture_origins.py)
covers each new rule in both directions.

### Consequences

- Engine crates no longer carry external evidence. Their tests cover
  invariants, behavior and regression pins.
- The harness crate depends on most engine crates. It compiles only for the
  `goldens` stage and the workspace build, which already compile those
  crates.
- Moved data keeps identical bytes, recorded as 100% renames. Moved test
  functions keep their names, assertions, fixed values and tolerances.
- Python and WASM stop running the 28 regression pins. Rust crate tests keep
  them.
- Benches lose their correctness checks. Each check is kept as a golden
  (reproducible external control), a crate test (useful regression pin) or
  deleted, and the slice records which.
- Historical records keep their old paths: `docs/qualification/`, including
  [goldens.csv](../../qualification/test-suite/goldens.csv),
  `docs/plans/complete/` and released changelogs.

### Out of scope

- Changing any expected value, tolerance or comparison schema.
- Merging the three host runners into one.
- New external references beyond those needed to keep existing checks.

## Inventory

Counts come from [fixtures.toml](../../../scripts/golden/fixtures.toml) at
`95f6334fbc`. Slice 1 re-derives them.

**Ledger by category:**

| Category | Files |
| --- | ---: |
| `regression_pin` | 328 |
| `inputs` | 178 |
| `external_generator` | 167 |
| `vendor` | 63 |
| `earlier` | 60 |
| `cited_formula` | 15 |

**External-source data to move (about 240 files):**

| From | To |
| --- | --- |
| `valuations/tests/golden/data/pricing/{bloomberg,quantlib}/**` (43 + 104 JSON, 118 PNG, 7 `RECONCILIATION.md`) | `data/pricing/` |
| 16 external files in `regression_goldens/` (Hull–White 2004 tranches, QuantLib convertibles, Hagan CMS floorlet, degenerate barrier) | `data/pricing/published/` |
| `valuations/tests/golden/known_benchmark_discrepancies.json` | `data/pricing/known_discrepancies.json` |
| `models/tests/data/market_data/sabr/`, `models/tests/fixtures/{quantlib_implied_vol,entity_recovery}.json` | `data/market_data/sabr/`, `data/models/` |
| Core golden, date, money and Sobol vendor files, with 7 generators and 2 extractors | `data/core/` |
| `curve_fit/tests/data/reference/` with `generate.R` | `data/curve_fit/` |
| Econ `tests/golden/` external files, R, Python and Julia scripts, evidence notes | `data/econ/` |
| Valuations `quantlib_parity/`, `vendor_swaption.json`, `spx_variance_intervals.csv`, `production_tranche_loss_reference.json`, exotics and fx barrier boundaries | `data/valuations/` |
| `scripts/golden/{quantlib,bloomberg,academic}/`, `fixtures.toml` | `generators/`, root |
| `docs/vendor-reconciliation/` (9) | `reconciliation/` |

**Tests to move:**

| From | To |
| --- | --- |
| Rust golden runner and tests in `valuations/tests/golden/`: `walk`, `pricing`, `runner`, `schema`, `tolerance`, `pricing_common`, `theta_horizons`, `variance_strip`, `vendor_swaption` | `goldens/rust` (runner code in `src/`) |
| 76 Rust integration-test files across 13 crates that read external fixtures | `goldens/rust/tests/<domain>.rs`. Files with mixed content are split, and non-golden tests stay. |
| 8 `src/` unit-test modules reading external fixtures: econ `quantile`, `scenarios`, `ardl`, `scoring`; core `sobol`, `calendar/tests/rule`, `thirty360`; `cds_tranche/pricing/tests` (finite pool) | Rewritten against public API in `goldens/rust` |
| `finstack-quant-py/tests/golden/` (13 files) and other Python tests reading external fixtures | `goldens/python/` |
| `vendor_reconciliation.test.mjs` and other WASM facade tests reading external fixtures | `goldens/wasm/` |

The other six `src/` modules my earlier filename search matched read only
inputs or examples, so they stay: `correlation`, `hierarchical`, `bayesian`,
`year_cache`, and `recalibration/tests/hazard`.

**Not golden today, retagged in place:**

- `valuations/tests/data/registry_snapshot.json` and
  `finstack-quant-wasm/tests/facade/schema_parity.golden.json` become
  `regression_pin`.
- `econ/tests/golden/investment_cases.json` becomes `regression_pin`. It moves
  with the investment study to `econ/tests/data/investment/`.

**Benches:**

- 21 bench directories, 146 Rust files and about 170 data files (excluding READMEs).
- Data files by crate: factor 55, core 34, cashflows 31, features 15,
  models 14, analytics 13, valuations 2, curve_fit 2, calibration 1.
- The ledger tags 140 of them `regression_pin` and 18 `inputs`; the rest are
  unledgered.
- Benches also read golden fixtures directly:
  - econ `var.json` and `kalman.json`;
  - valuations bucketed risk;
  - calibration credit;
  - econ examples `vintage_forecast` and `investment`.

## Implementation slices

Each slice leaves the product working and passes `mise run slice-gate` before
commit. Data moves use `git mv` with no content edits. Slices 4–9 touch
disjoint domains and can run in any order after slice 3, except that slice 6
needs slice 5. Slice 7 waits until any open econ work lands. Slice 10 can
start after slice 2.

### 1 · Decision, definitions and ledger audit

**After** none · no moves

- Write `docs/decisions/project/0051-goldens-harness.md`. It adopts
  [the spec](#spec): the golden definition, the harness, public-API-only
  goldens, assertion-free synthetic benches and pins as ordinary tests. It
  supersedes ADR 0048 clause 2's location sentence and its rejection of a
  central directory. Also record the rejected options:
  - external data in `goldens/` with tests in crates, rejected because readers
    stay scattered;
  - goldens in the engine crates' own tests, rejected because unit tests
    reach internals.
- Update [INVARIANTS.md §6](../../../INVARIANTS.md#6-test-discipline), its
  table row and the T-clauses in
  [INVARIANT_MAP.md](../../decisions/INVARIANT_MAP.md#6-test-discipline).
  Add a bench clause: no assertions, no data files, synthetic input.
- Narrow `external_generator` in the checker docstring and ledger header.
  Retag `registry_snapshot`, `wasm_facade_snapshots` and
  `econ_investment_cases` as `regression_pin`.
- Add the bibliographic citation for the published rules behind
  `entity_recovery.json` and retag it as `cited_formula`, moving its script to
  `goldens/generators/academic/` ([decision 2](#decisions)). The data moves to
  `goldens/data/models/` in slice 6.
- Audit `regression_pin` entries whose provenance notes claim an independent
  basis: the bench controls, `tranche_distribution.json` and
  `tranche_performance_reference.json`. Record each in a table in the ADR as
  *reproduce* (an in-tree generator with the documented tool recomputes it) or
  *delete* (it cannot be reproduced), per [decision 1](#decisions). Checks with
  no independent basis are recorded as *pin*.

**Accept when** the fixture-origins hook and `scripts/tests` pass.

### 2 · Scaffold the harness

**After** 1

- `git mv` `scripts/golden/{fixtures.toml,quantlib,bloomberg,academic,__init__.py}`
  into `goldens/` and `goldens/generators/`.
  - Rewrite `scripts.golden.` to `goldens.generators.` in module strings and
    `MODULE` constants.
  - Point the checker, ledger `script =` paths, pre-commit pattern and
    `scripts/tests` at the new locations.
  - Generator output roots stay at today's crate paths until their data moves.
- Create `goldens/rust` (workspace member and default member,
  `publish = false`, workspace lints), `goldens/python` with its conftest, and
  `goldens/wasm` with `goldens.mjs`.
- Add a root argument to `run-facade-tests.mjs`. Add `goldens/python` to
  `testpaths`.
- Add the `mise run goldens` task and the `goldens` stage of `mise run all`.
  Add the `slice_gate.py` rules, with cases in
  [test_slice_gate.py](../../../scripts/tests/test_slice_gate.py).
- Prove the path end to end with one small core vendor golden per host. Move
  its data to `goldens/data/core/` and its tests into the three host suites,
  and delete the old copies.
- Write `goldens/README.md` from the golden sections of
  [scripts/README.md](../../../scripts/README.md), leaving a pointer there. Add
  the harness crate to the crate map in
  [ARCHITECTURE.md](../../../ARCHITECTURE.md).

**Accept when:**
- `mise run goldens` passes in all three hosts.
- `uv run --no-sync python -m goldens.generators.quantlib.generate --family pricing --product all --check`
  reports no drift where QuantLib is installed.
- `mise run slice-gate` passes.

### 3 · Regression pins become ordinary tests

**After** 2 · valuations family

- For each of the 28 pins in `regression_goldens/`, write an integration test
  in the owning instrument crate's tests. It takes the fixture's explicit
  inputs and asserts the pinned values with the fixture's tolerance. Group
  pins by instrument, one test file per instrument family.
- Delete the pin JSON files and their ledger entries. The 16 external files
  stay in place until slice 4.

**Accept when:**
- every pinned value and tolerance appears unchanged in a Rust test;
- `rust-test-crate` passes for the touched crates;
- the Python and WASM golden walks still pass, with exactly 28 fewer fixtures.

### 4 · Pricing goldens

**After** 3 · valuations, Python, WASM

- Move `bloomberg/`, `quantlib/`, the 16 published files, screenshots,
  `RECONCILIATION.md` notes and the discrepancy list into `goldens/data/pricing/`.
- Move the Rust runner into `goldens/rust`:
  - the shared code (`schema`, `tolerance`, `walk`, `runner`,
    `pricing_common`) into `src/`;
  - the shards and the `theta_horizons`, `variance_strip` and
    `vendor_swaption` tests into `tests/pricing.rs`.
  - Shards become `bloomberg`, `bloomberg/swaption`, `quantlib` and
    `published`.
  - The report moves to `target/golden-reports/` under the same file name,
    keyed by path relative to `goldens/data`.
- Move `finstack-quant-py/tests/golden/` to `goldens/python/pricing/`, and
  convert other Python readers of pricing fixtures.
- Move `vendor_reconciliation.test.mjs` and the other facade tests that read
  pricing fixtures into `goldens/wasm/`.
- Delete `valuations/tests/golden/` and its module declaration. Repoint the
  QuantLib, Bloomberg and academic generators at `goldens/data/pricing/`.

**Accept when** `mise run goldens` passes, including the slow shards. The
report lists the same fixtures and outcomes as before the move, apart from the
28 pins and the path column.

### 5 · Public finite-pool loss distribution

**After** 2 · credit, bindings

- Promote the finite homogeneous-pool calculation in
  [pool.rs](../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/pool.rs)
  to a documented public API.
  - Inputs: pool size, default probability, recovery, effective correlation,
    loss cap and exposure.
  - Outputs: the loss distribution and capped expected loss.
  - A params struct carries the inputs, so the signature stays within the
    seven-argument limit.
  - The public type wraps the existing implementation; there is no second code
    path. The internal callers in the pricer use the same public type.
- Add Rust docs with `# Arguments`, units and conventions: decimal probability
  and recovery, correlation in [0, 1), and cap as a fraction of notional.
  Expose the API in Python and WASM, with stubs, facade, docs and the parity
  ledger entry. Run `mise run gen-write`.
- Move `production_tranche_loss_reference.json` and its generator to
  `goldens/data/valuations/`. Move the test into `goldens/rust/tests/valuations.rs`
  against the public API, and add the matching Python and WASM goldens. Delete
  the `src/` unit test.

**Accept when:**
- the moved test asserts the same 10 cases with the same 2e-10 bound;
- `mise run rust-lint-crate` passes for credit, and `mise run python-lint`
  and `mise run wasm-doc` pass;
- the parity ledger test passes.

### 6 · Core, curve fitting and models

**After** 2

- Move the core golden, date, money and Sobol vendor data with their
  generators, `curve_fit` reference data with `generate.R`, the SABR market
  data, `quantlib_implied_vol.json` and `entity_recovery.json`.
- Move the integration tests that read them into `goldens/rust/tests/{core,curve_fit,models}.rs`
  and the matching Python and WASM tests into the harness.
- Rewrite these unit tests against public API:
  - `sobol` uses `SobolRng` with the Joe–Kuo direction table.
  - `thirty360` uses the public 30/360 `DayCount` variants.
  - `calendar/tests/rule` uses the public calendar API with the Japan holiday
    list.
  - Each keeps its fixed values and bounds. If an internal quantity has no
    public equivalent, stop and raise it; do not widen visibility without a
    decision.
- Sobol regression pins (`sobol_raw_*`, `sobol_states_*`, …) stay in core.

**Accept when** `mise run goldens` and `rust-test-crate` pass for core,
curve_fit and models.

### 7 · Econ

**After** 2 · requires no open econ work

- Move the external econ data, scripts, `julia/` and evidence notes to
  `goldens/data/econ/`. Move the investment study, its inputs and
  `crossed_medians.json` to `econ/tests/data/investment/`.
- Move about 25 econ integration-test files into `goldens/rust/tests/econ.rs`
  (split into modules if large). Rewrite the `quantile`, `scenarios`, `ardl`
  and `scoring` unit tests against the public econ API.
- Remove the `tests/golden` exclusions from
  [econ/Cargo.toml](../../../finstack-quant/econ/Cargo.toml). Move the Python
  and WASM econ goldens, `econ_cases.mjs` and the `vintage-forecast` browser
  page reader into the harness.
- Fix the relative links in the moved notes.

**Accept when** `mise run goldens` and `rust-test-crate -- finstack-quant-econ`
pass. Each R, Julia and Python reference script must reproduce its output from
the documented command where its toolchain exists.

### 8 · Remaining valuations goldens

**After** 4

- Move `quantlib_parity/`, `vendor_swaption.json`,
  `spx_variance_intervals.csv` and the exotics and fx barrier-boundary data
  with generators. Move their readers from the valuations, exotics, fx,
  fixed-income, equity, scenarios and attribution test trees into
  `goldens/rust/tests/valuations.rs`.
- Apply slice 1's audit to `tranche_distribution.json` and
  `tranche_performance_reference.json`. Reproduce each into
  `goldens/data/valuations/` as a public-API golden, or keep it as a
  `regression_pin` crate test if it only guards the engine against itself.

**Accept when** `mise run goldens` and `rust-test-crate` pass for each
touched crate.

### 9 · Reconciliation write-ups

**After** 4

- `git mv docs/vendor-reconciliation goldens/reconciliation`, and rewrite the
  links into and out of it.

**Accept when** no live file links to `docs/vendor-reconciliation`.

### 10 · Synthetic benches

**After** 2 · four sub-slices, one crate group each

Groups:

- **10a:** core, curve_fit.
- **10b:** cashflows, analytics, features, factor.
- **10c:** models, calibration, econ.
- **10d:** the valuations family, portfolio, scenarios, statements,
  attribution.

For every bench in the group:

1. Replace file-loaded inputs with deterministic synthetic builders in
   `benches/support/` (fixed seeds, closed-form curves and panels). Use a
   small, a medium and a large size, so time per element exposes super-linear
   cost. Keep existing Criterion ids where the workload is unchanged.
2. Remove result assertions and control comparisons. Decide each removed check
   per slice 1's audit:
   - **Reproduce:** add an in-tree generator that recomputes the control with
     the stated tool, commit the data under `goldens/data/<domain>/` as
     `external_generator`, and add a golden test with the same bound.
   - **Pin:** if it guards behavior with no independent basis, add an
     ordinary crate test.
   - **Delete:** if neither applies, delete it and list it in the commit
     message.
3. Delete the data files, ledger entries and data READMEs. Rewrite the bench
   README to describe workloads and sizes.

Also move realistic inputs used by examples (econ `vintage_forecast` and
`investment`) into the example's own data, or make them synthetic, so no
example reads golden data.

**Accept when:**
- each group's benches compile under `rust-lint-crate` and run once with
  `mise run rust-bench-crate -- <package> <bench> -- --test`;
- the crate has no `benches/` data files;
- every removed check is accounted for in the commit message.

### 11 · Memory measurement

**After** 10

- Add heap measurement for the large synthetic cases with the library chosen
  in [decision 3](#decisions), `dhat`. Make it a separate bench target per
  crate so the allocator swap does not affect Criterion timings.
- Report peak bytes and allocation count per case. Document how to compare two
  runs in each bench README.

**Accept when** one target per crate group runs and reports peak heap for its
large cases.

### 12 · Enforce and close

**After** 3–11

- Add the location, reader and bench rules to the checker, with tests.
- If only the harness uses `finstack-quant-test-utils::golden` (loader,
  compare, types), move it into `goldens/rust/src` and delete it from
  test-utils.
- Sweep live files for the retired paths and update what matches:
  `scripts/golden`, `tests/golden`, `econ/tests/golden`,
  `tests/dates/fixtures`, `money/fixtures`, `data/reference`,
  `market_data/sabr`, `known_benchmark_discrepancies`,
  `vendor-reconciliation`, `benches/data` and `benches/support/*.json`.
  Update about 90 decision records, crate READMEs, ARCHITECTURE.md,
  CONTRIBUTING.md, `scripts/README.md`, `pyproject.toml` per-file ignores
  and `docs-site` reference pages.
- Add an `unreleased.md` entry. Run `mise run gen-write`, then
  `mise run all --full`.

**Accept when** the full gate passes and the sweep matches only historical
records.

## Verification

- **Content identity.** Each move slice shows moved data as 100% renames, and
  `git diff -M --diff-filter=M -- goldens/data` is empty.
- **Same goldens, same outcomes.** Before slice 3, record the test names,
  fixture lists and comparison report of every golden in all three hosts.
  After slice 8, the harness runs the same set minus the 28 pins, with the
  same outcomes. A golden that is no longer discovered is a failure.
- **Same assertions.** Every moved or rewritten golden keeps its fixed values
  and tolerances. Review compares them side by side, and this matters most for
  the unit tests rewritten against public API.
- **Removed checks.** Slices 3 and 10 account for every deleted assertion as
  reproduced, pinned or deleted.
- **Generators.** Each moved or new generator reproduces its output where its
  toolchain is installed. Report a missing toolchain rather than claiming the
  check.

## Risks

| Risk | Mitigation |
| --- | --- |
| A rewritten unit test checks less through the public API | Same values and bounds, side-by-side review, stop-and-raise rule in slice 6 |
| A bench control cannot be reproduced and evidence is lost | Slice 1 audit decides each one up front; deletions are listed |
| Harness compile time slows the gate | It builds once per `goldens` stage; measure it in slice 2 and shard test binaries by domain |
| Python test module names collide with `finstack-quant-py/tests` | Package `goldens/python` subfolders or use `--import-mode=importlib` |
| Engine changes skip goldens during scoped work | `slice-gate` runs the `goldens` stage for any engine change |
| Conflicts with in-flight econ and binding work | Domain slices are independent; slice 7 waits for open econ work |

## Decisions

Settled with the maintainer on 2026-12-29.

1. **Independent controls with no in-tree generator.** These are the bench
   controls and the two tranche references. Each is reproduced by an in-tree
   generator using its documented tool and kept as a golden, or deleted if it
   cannot be reproduced. There is no ledger category for offline worksheets.
2. **`entity_recovery.json`.** Add the citation for its published rules and
   retag it as `cited_formula`. If slice 1 finds no citable source, it becomes
   a `regression_pin` in models instead.
3. **Memory measurement.** Use [`dhat`](https://docs.rs/dhat) heap statistics
   in dedicated bench targets, reporting peak bytes and allocation counts.
4. **Public pool-loss API.** Slice 5 settles its name and shape under the
   naming strategy in `AGENTS.md`, with Rust, Python and WASM names kept
   consistent.
