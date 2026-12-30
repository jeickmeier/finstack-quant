# Goldens consolidation: spec and implementation plan

**Proposed · 2026-12-29 · Inventoried on `master` at `deef834901` · Implementation has not started.**

Keep every test fixture and reconciliation that checks the engine against an
external source in one top-level directory, `goldens/`. That covers vendor
screens, third-party library runs and cited formulas. Crate-local inputs and
regression pins stay with the crate that owns them. Test code stays in the
crate or host that compiles it; only data, reference generators and
reconciliation write-ups move.

[Spec](#spec) · [Inventory](#inventory) · [Slices](#implementation-slices) · [Verification](#verification) · [Risks](#risks) · [Open decisions](#open-decisions)

## Spec

### Problem

The 236 data files compared against external sources are spread across
[86 test directories](#inventory) in eight crates. Their generators are in
two places: [scripts/golden/](../../../scripts/golden/) and 33 scripts beside
the data they write. Bloomberg screenshots and `RECONCILIATION.md` notes sit
inside the valuations test tree. The reconciliation write-ups are in
[docs/vendor-reconciliation/](../../vendor-reconciliation/), and the open
mismatch list is in
[known_benchmark_discrepancies.json](../../../finstack-quant/valuations/tests/golden/known_benchmark_discrepancies.json).
The Python and WASM suites reach into `finstack-quant/valuations/tests/golden/data`
and `finstack-quant/econ/tests/golden` by relative path. Nothing answers "what
do we check against the outside world, and where is the evidence?" in one place.

[ADR 0048](../../decisions/project/0048-reference-provenance-and-version-pinning.md)
rejected "a single central fixture directory" because of the moves it would
need. This plan replaces that location rule. It keeps all of ADR 0048's
provenance, citation and version-pinning requirements.

### Definitions

The origin ledger keeps its six categories. One definition changes:

| Category | Meaning | Location after this plan |
| --- | --- | --- |
| `vendor` | Values copied from a vendor screen, API or published table (Bloomberg, ISO 4217, holiday calendars, Joe-Kuo Sobol directions, Hull-White 2004 tables) | `goldens/` |
| `external_generator.<name>` | An in-tree script that calls an **independent third-party library** (QuantLib, R packages, SciPy, statsmodels, arch, linearmodels, Julia packages). The clause "or a declared non-financial schema/registry snapshot generator" is **removed**. | `goldens/` |
| `cited_formula.<name>` | A short script implementing a formula from a cited paper or textbook | `goldens/` |
| `inputs` | Input data with no expected values | crate |
| `regression_pin` | Internal regression, determinism, cross-host parity and snapshot fixtures | crate |
| `earlier` | Archived historical baselines | crate |

"External-source golden" means a file in the first three categories.

### Target layout

```text
goldens/
  README.md                   entry point: categories, layout, regeneration commands, how to add a golden
  fixtures.toml               repository-wide origin ledger (from scripts/golden/)
  __init__.py                 makes `goldens.generators.*` runnable with `python -m`
  pricing/                    golden-schema fixtures walked by the Rust, Python and WASM pricing runners
    known_discrepancies.json  from valuations/tests/golden/known_benchmark_discrepancies.json
    bloomberg/<instrument>/   JSON, screenshots, RECONCILIATION.md
    quantlib/<instrument>/
    published/<instrument>/   the 16 external fixtures now under regression_goldens/
  market_data/sabr/           from models/tests/data/market_data/sabr/
  core/                       core golden data, date and money fixtures, Sobol tables, QuantLib generators
  curve_fit/                  R reference data and generate.R
  econ/                       R, Python and Julia reference scripts, their JSON and the evidence notes
  models/                     QuantLib implied-vol reference
  valuations/                 single-file references from valuations, credit, exotics and fx
  generators/
    quantlib/                 from scripts/golden/quantlib (Python package and cpp/)
    bloomberg/                from scripts/golden/bloomberg
    academic/                 from scripts/golden/academic (cited_formula scripts)
  reconciliation/             from docs/vendor-reconciliation/
```

Rules:

1. A domain folder holds that domain's data, any reference script whose output
   stays in that folder, and its provenance notes. `generators/` holds suites
   that write into more than one folder.
2. Under `pricing/`, the first path segment names the source, which is how the
   runners shard and validate `metadata.source`.
3. Every data file under `goldens/` is ledgered as `vendor`,
   `external_generator` or `cited_formula`. Every file in those three
   categories is under `goldens/`. Crate-local categories are banned there.
4. `cited_formula` scripts live under `goldens/generators/academic/`. That is
   the existing rule with the new path.
5. Test code does not move. The golden runner, schema and tolerance code in
   [valuations/tests/golden/](../../../finstack-quant/valuations/tests/golden/)
   and the host suites stay where they are and read from `goldens/`.

### How tests find `goldens/`

- **Rust:** `.cargo/config.toml` sets
  `[env] FINSTACK_GOLDENS = { value = "goldens", relative = true }`. Cargo
  passes it as an absolute path to every `rustc` invocation in the workspace.
  Compile-time loads use
  `include_str!(concat!(env!("FINSTACK_GOLDENS"), "/econ/quantile.json"))`,
  and runtime loads use `Path::new(env!("FINSTACK_GOLDENS"))`. The same form
  works at every crate depth and needs no new dependency. Unit tests in `src/`,
  benches and examples use it too.
- **Python:** one `GOLDENS = WORKSPACE_ROOT / "goldens"` constant in the
  shared test support of `finstack-quant-py/tests`. It replaces the
  `DATA_ROOTS` paths in
  [golden/conftest.py](../../../finstack-quant-py/tests/golden/conftest.py)
  and every ad hoc path.
- **WASM:** one `finstack-quant-wasm/tests/facade/goldens.mjs` helper exporting
  the root URL and a JSON reader. It replaces the `'../../../finstack-quant/...'`
  literals in 13 test files and the browser page
  `tests/browser/vintage-forecast.html`.
- **Generators:** each one computes output paths from the repository root,
  never from its own location. The QuantLib package becomes
  `python -m goldens.generators.quantlib.generate`.

### Enforcement

[check_fixture_origins.py](../../../scripts/checks/check_fixture_origins.py) gains:

- `LEDGER = "goldens/fixtures.toml"` and `ACADEMIC_DIR = "goldens/generators/academic/"`.
- The narrowed `external_generator` definition in its docstring.
- A location rule. Files in the three external-source categories must start with
  `goldens/`, and `inputs`, `regression_pin` and `earlier` files must not.
  Every data file under `goldens/` must be ledgered. The existing recursive
  scan of ledgered directories already provides this once `goldens/` holds a
  listed file.

[slice_gate.py](../../../scripts/ci/slice_gate.py) gains two prefix rules
ahead of `scripts/`:

- `goldens/generators/` selects lint and python-test.
- `goldens/` selects lint, rust-test, wasm-test and python-test, with `.md`
  files there selecting lint only.

The `fixture-origins` hook pattern in `.pre-commit-config.yaml` changes from
`^scripts/golden/` to `^goldens/`.

### Consequences

- Python and WASM tests stop depending on the valuations crate's test tree.
- Rust tests that read `goldens/` need the workspace checkout. A crate unpacked
  from crates.io cannot run them. That is already true for tests that read
  other crates' fixtures, and no library target reads test data. `cargo package`
  verification compiles library targets only, so a `#[cfg(test)]`
  `include_str!` pointing outside the crate does not affect publishing.
- Moved files keep identical content. Git records the moves as 100% renames,
  so `git log --follow` keeps their history.
- Dated qualification records, completed plans and released changelogs keep
  their old paths. They describe the repository at a past revision. That
  includes [goldens.csv](../../qualification/test-suite/goldens.csv) and the
  other files under `docs/qualification/`.

### Out of scope

- Changing any expected value, tolerance, schema or runner behavior.
- Moving `inputs`, `regression_pin` or `earlier` fixtures (565 files).
- Merging the Rust, Python and WASM golden runners.
- Splitting the econ evidence notes or rewriting their content beyond links.

## Inventory

Counts are from [fixtures.toml](../../../scripts/golden/fixtures.toml) at
`deef834901`. Slice 1 re-derives them before moving anything.

| From | Files | To |
| --- | ---: | --- |
| `valuations/tests/golden/data/pricing/bloomberg/**` | 43 JSON, 118 PNG, 7 `RECONCILIATION.md` | `pricing/bloomberg/` |
| `valuations/tests/golden/data/pricing/quantlib/**` | 104 | `pricing/quantlib/` |
| `valuations/tests/golden/data/pricing/regression_goldens/**` (external only: Hull-White 2004 tranches 8, QuantLib convertibles 6, Hagan CMS floorlet 1, degenerate barrier 1) | 16 | `pricing/published/` (28 pins stay) |
| `valuations/tests/golden/known_benchmark_discrepancies.json` | 1 | `pricing/known_discrepancies.json` (every entry is a Bloomberg fixture) |
| `models/tests/data/market_data/sabr/` | 3 | `market_data/sabr/` |
| `core/tests/golden/data/`, `core/tests/dates/fixtures/`, `core/tests/money/fixtures/`, two Sobol tables in `core/tests/data/` | 30 + 7 generators + 2 extractors | `core/` |
| `curve_fit/tests/data/reference/` | 6 + `generate.R` + README | `curve_fit/` |
| `econ/tests/golden/` (except the investment study and its inputs) | 24 JSON, about 40 R/Python scripts, `julia/`, evidence notes | `econ/` |
| `models/tests/fixtures/quantlib_implied_vol.json` | 1 | `models/` |
| `valuations/tests/{data/quantlib_parity,fixtures}`, `credit/tests/fixtures`, `exotics` and `fx` barrier boundaries | 8 + 2 generators | `valuations/` |
| `scripts/golden/{quantlib,bloomberg,academic}/`, `fixtures.toml` | 68 Python and C++ sources | `generators/`, root |
| `docs/vendor-reconciliation/` | 9 | `reconciliation/` |

Retagged in place, not moved:

- `valuations/tests/data/registry_snapshot.json` and
  `finstack-quant-wasm/tests/facade/schema_parity.golden.json` change from
  `external_generator` to `regression_pin`.
- `econ/tests/golden/investment_cases.json` changes to `regression_pin` and
  moves with the investment study to `econ/tests/data/investment/`. That
  study's `investment.py`, `quarterly_borrower.py`, `investment_cases.py`,
  `host_check.py`, `INVESTMENT.md`, `investment_methods.json` and
  `host_rejections.json` go there too, as does `crossed_medians.json`
  (`earlier`). Slice 5 confirms each file against its readers.
- `models/tests/fixtures/entity_recovery.json`: see [open decisions](#open-decisions).

About 230 live files name a moving path; the 581-file upper bound counts
coincidental name matches. They are, by group:

- 105 econ tests and 22 econ `src` unit-test modules.
- 81 valuations tests.
- 48 core tests.
- 24 Python and 18 WASM test files.
- About 40 scripts.
- About 90 decision records and READMEs.
- Benches and examples in core, econ, calibration and valuations.

## Implementation slices

Each slice leaves the product working and passes `mise run slice-gate` before
commit. Moves use `git mv` and contain no content edits to the moved data, so
review can treat them as renames. Slices 3–6 touch disjoint crates and can run
in any order after slice 2. Do not start slice 5 while uncommitted econ work is
open; `deef834901` has econ binding changes in progress.

### 1 · Decision, definitions and retagging

**After** none · no moves

- Write `docs/decisions/project/0051-external-golden-location.md`. It adopts
  [the spec](#spec), supersedes ADR 0048 clause 2's location sentence and the
  rationale paragraph rejecting a central directory, and keeps every other
  ADR 0048 clause.
- Mark the superseded text in ADR 0048. Update
  [INVARIANTS.md §6](../../../INVARIANTS.md#6-test-discipline), its table row
  and bullet, and the T-clauses in
  [INVARIANT_MAP.md](../../decisions/INVARIANT_MAP.md#6-test-discipline).
- Narrow the `external_generator` definition in
  [check_fixture_origins.py](../../../scripts/checks/check_fixture_origins.py)
  and the `fixtures.toml` header. Retag `registry_snapshot`,
  `wasm_facade_snapshots` and `econ_investment_cases` as `regression_pin`.
  Resolve `entity_recovery` per the open decision.
- Add a case to
  [test_check_fixture_origins.py](../../../scripts/tests/test_check_fixture_origins.py)
  only where the checker's behavior changes. The definition change is prose,
  so this slice probably needs none.

**Accept when** the fixture-origins hook and `scripts/tests` pass, and no
`external_generator` entry names an in-repository engine or snapshot binary.

### 2 · Create `goldens/` and move the shared generators and ledger

**After** 1

- `git mv scripts/golden/{fixtures.toml,quantlib,bloomberg,academic,__init__.py}`
  into `goldens/` and `goldens/generators/`. Add `goldens/__init__.py` and
  `goldens/generators/__init__.py`.
- Rewrite `scripts.golden.` → `goldens.generators.` in module strings,
  docstrings and `MODULE` constants, for example
  [irr_reference.py](../../../scripts/golden/academic/irr_reference.py).
  Rewrite each generator's output root to stay at the current crate path;
  later slices change those roots as their data moves.
- Update `LEDGER`, `ACADEMIC_DIR` and every `script =` path in the ledger.
  Update the pre-commit `fixture-origins` pattern and the two `slice_gate.py`
  rules with a case in
  [test_slice_gate.py](../../../scripts/tests/test_slice_gate.py). Update the
  `scripts/tests` that name `scripts/golden`.
- Add `.cargo/config.toml` `[env] FINSTACK_GOLDENS`. Prove the mechanism on
  one integration test and one `src` unit test, then revert that probe. The
  real conversions land with their data. Confirm that a clean `rust-test`
  build and `mise run python-build` cause no extra rebuild, since maturin
  matches the config flags. Also confirm rust-analyzer resolves the path.
- Write `goldens/README.md` from the golden sections of
  [scripts/README.md](../../../scripts/README.md), and leave a one-line pointer
  there.

**Accept when** `uv run --no-sync python -m goldens.generators.quantlib.generate --family pricing --product all --check`
reports no drift where QuantLib is installed, and the fixture-origins hook,
`scripts/tests` and `mise run slice-gate` pass.

### 3 · Pricing goldens and SABR market data

**After** 2 · valuations, Python, WASM

- Move `bloomberg/` and `quantlib/` with their screenshots and
  `RECONCILIATION.md` files, the 16 external `regression_goldens` fixtures to
  `pricing/published/`, the discrepancy list and `market_data/sabr/`.
- Rust runner ([walk.rs](../../../finstack-quant/valuations/tests/golden/walk.rs),
  [pricing.rs](../../../finstack-quant/valuations/tests/golden/pricing.rs),
  [runner.rs](../../../finstack-quant/valuations/tests/golden/runner.rs)):
  - Walk two roots, `goldens/pricing` and the crate's remaining `regression_goldens`.
  - Key the comparison report and the discrepancy list by repository-relative
    path so that keys from the two roots cannot collide.
  - Add a `golden_pricing_fixtures_published` shard, and restrict the
    `regression` shard to the crate root.
  - Convert the `include_str!` loads in `pricing.rs` and `pricing_common.rs`.
- Other valuations readers: `canonical_contracts.rs`, `vendor_bond.rs`,
  `test_quantlib_external_parity.rs`, `cds_index/metrics_risk.rs`, the
  valuations benches, and the rates, fixed-income and equity tests that name
  moved files.
- Python: `DATA_ROOTS`, `KNOWN_NON_EXECUTABLE_PATH` and `is_git_tracked` in
  [golden/conftest.py](../../../finstack-quant-py/tests/golden/conftest.py),
  plus the other Python tests that name pricing fixture paths
  (`rg -l 'golden/data' finstack-quant-py/tests`).
- WASM: add `goldens.mjs`, then convert `vendor_reconciliation.test.mjs` and
  the facade tests listed by
  `rg -l 'valuations/tests/golden/data' finstack-quant-wasm/tests`.
- Point the QuantLib, Bloomberg and academic generators at `goldens/pricing/`.

**Accept when** `mise run rust-test-integration -- finstack-quant-valuations valuations`
passes, including the four pricing shards with `--slow`. The Python golden
suite and `mise run wasm-test` must also pass. The report CSV lists the same
fixtures and outcomes as before the move, with only the path column changed.

### 4 · Core, curve fitting and models

**After** 2

- Move the core golden, date, money and Sobol files with their 7 QuantLib
  generators and 2 extractors. Move `curve_fit/tests/data/reference/` with
  `generate.R`, and `quantlib_implied_vol.json`.
- Convert `src` unit-test loads in
  [sobol.rs](../../../finstack-quant/core/src/math/random/sobol.rs),
  [thirty360.rs](../../../finstack-quant/core/src/dates/daycount/thirty360.rs)
  and `dates/calendar/tests/rule.rs`. Then convert the
  [core golden tests](../../../finstack-quant/core/tests/golden/), the date and
  money tests, the curve-fit tests and the models tests that read these files.

**Accept when** `mise run rust-test-crate` passes for core, curve_fit and
models, along with the Python and WASM curve-fit and SABR tests.

### 5 · Econ

**After** 2 · requires no open econ work

- Move the econ reference scripts, their JSON, `julia/` and the evidence notes
  (`EVIDENCE.md`, `INVENTORY.md`, `REMEDIATION.md`, `finance.md`, dated notes)
  to `goldens/econ/`. Move the investment study to `econ/tests/data/investment/`.
- Convert the `include_str!` loads in about 40 econ test, `src`, bench and
  example files. Update the `tests/golden/<name>.R` comments in `src/`.
- Remove the `exclude` patterns for `tests/golden/` from
  [econ/Cargo.toml](../../../finstack-quant/econ/Cargo.toml).
- Update the Python and WASM econ tests, `econ_cases.mjs`, the
  `vintage-forecast` browser page and the investment example scripts.
- Fix the relative links in the moved notes, such as
  `../../../../docs/plans/...` in `INVENTORY.md`.

**Accept when** `mise run rust-test-crate -- finstack-quant-econ` passes, and
the econ benches and examples compile under `rust-lint-crate`. The Python and
WASM econ tests must also pass, and every R, Julia and Python reference script
must still find its output from the documented command.

### 6 · Remaining valuations single files

**After** 2

- Move `quantlib_parity/`, `vendor_swaption.json`,
  `spx_variance_intervals.csv`, `production_tranche_loss_reference.json` and
  the exotics and fx barrier-boundary data with their generators to
  `goldens/valuations/`.
- Convert their readers, including the `src` unit test in
  `credit/src/cds_tranche/pricing/tests.rs`.

**Accept when** `rust-test-crate` passes for valuations, credit, exotics and fx.

### 7 · Reconciliation write-ups

**After** 3

- `git mv docs/vendor-reconciliation goldens/reconciliation`. Rewrite its links
  and the links into it from the moved `RECONCILIATION.md` files, decision
  records and READMEs.

**Accept when** a link sweep finds no reference to `docs/vendor-reconciliation`
outside historical records.

### 8 · Enforce and close

**After** 3–7

- Add the location rule to the checker, with one failing case for each
  direction in `test_check_fixture_origins.py`.
- Sweep live files for the retired prefixes: `scripts/golden`,
  `tests/golden/data`, `econ/tests/golden`, `tests/dates/fixtures`,
  `money/fixtures`, `data/reference`, `market_data/sabr`,
  `known_benchmark_discrepancies` and `vendor-reconciliation`.
- Update what matches. That includes about 90 decision records, the crate
  READMEs, [ARCHITECTURE.md](../../../ARCHITECTURE.md),
  [CONTRIBUTING.md](../../../CONTRIBUTING.md),
  [scripts/README.md](../../../scripts/README.md), `pyproject.toml` per-file
  ignores and the test-utils loader examples.
- Leave `docs/qualification/`, `docs/plans/complete/` and released changelogs
  unchanged. Add an `unreleased.md` entry.
- Run `mise run gen-write`, then `mise run all --full`.

**Accept when** the full gate passes and the sweep lists only historical records.

## Verification

- **Content identity.** For each move slice,
  `git diff --cached -M --diff-filter=M --name-only -- goldens` is empty, and
  `git diff --cached -M --stat` shows every moved data file as a 100% rename.
- **Ledger completeness.** The fixture-origins hook passes after each slice.
  After slice 8, it also enforces the location rule.
- **Same tests, same outcomes.** Before slice 3, record the golden comparison
  report and test counts for
  `mise run rust-test-integration -- finstack-quant-valuations valuations`
  with `--slow`, the Python golden suite and the WASM facade suite. The
  post-move runs must execute the same fixtures with the same outcomes. A
  fixture the runner no longer finds is a failure, not a pass.
- **Generators.** Each moved generator's documented `--check` or rerun
  reproduces its output byte-for-byte where its toolchain is available
  (QuantLib, R, Julia). Report a toolchain that is not installed instead of
  claiming the check.

## Risks

| Risk | Mitigation |
| --- | --- |
| Cargo `[env]` changes rebuild everything, or maturin builds differ | Slice 2 measures one clean build of each before converting tests. `[env]` is outside the `rustflags` block maturin matches. |
| A shard silently stops discovering fixtures after the split | The before/after fixture counts and report rows in [verification](#verification). |
| Discrepancy keys change meaning | All 24 entries are Bloomberg fixtures. Rewrite their keys in the same commit as the runner. |
| Conflicts with in-flight econ and binding work | Slices are independent after 2. Schedule slice 5 after the open econ changes land. |
| Decision records lose links | The slice 8 sweep, plus review of every edited link target. |

## Open decisions

1. **`entity_recovery.json`.** Its generator reimplements "published rules" in
   pure Python and has no third-party library or citation. The default is to
   add the bibliographic citation for those rules and retag it as
   `cited_formula`, moving the script to `goldens/generators/academic/` and
   the data to `goldens/models/`. The alternative is `regression_pin`, staying
   in models, if no citable source exists.
2. **Directory name.** `goldens/` matches the existing "golden" vocabulary. An
   alternative is `references/`, which covers reconciliation write-ups as well.
3. **Where to record ADR 0051.** The default is `docs/decisions/project/`,
   beside ADR 0048.
