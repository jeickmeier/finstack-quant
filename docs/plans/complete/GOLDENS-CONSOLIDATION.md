# Goldens harness: spec and implementation plan

**Status:** Complete. All nine slices were implemented on 29 and 30 December
2026 and merged in `0b383b31a6`. Every stage of `mise run all --full` passed on
the merged tree. The harness rules are in
[goldens/README.md](../../../goldens/README.md) and
[ADR 0051](../../decisions/project/0051-goldens-harness.md).

The slow pricing goldens later failed after the model contract changes of
30 December. Follow-up commits fixed them on 31 December:

- `cd9de3d0fb`: the Hull-White tranche DV01s now have an independent reference.
- `6ebc551077`: the Bermudan Monte Carlo golden runs on 400,000 paths.
- `021adaebc8`: the SPX call PDE tolerance follows the current solver's grid
  error. The maintainer approved the wider tolerance.
- `7155615a3d`: the cliquet surface has a one-month quote, so its one-day and
  one-month theta rolls stay inside the quoted range.

One question is still open and does not affect the harness: the
[theta decision](../../decisions/financial/valuations-framework/carry-theta-breakeven.md)
and the [cliquet decision](../../decisions/financial/models-monte-carlo/21-cliquet.md)
disagree on how volatility quotes move when the valuation date rolls.

The original plan follows. It names files at the locations they had before the
move. It was inventoried on `master` at `7ce6581067` and revised on 29 December
2026 after review.

A golden is a test that runs the engine's public API and compares the result
with values produced outside this repository: vendor screens, third-party
library runs or cited formulas. Every golden, its reference data, its generator
and its reconciliation write-up lives in one top-level harness, `goldens/`.
Crate tests keep behavior tests, regression pins, inputs and unit checks of
internals. Benches move to synthetic data under a separate plan,
[SYNTHETIC-BENCHES.md](SYNTHETIC-BENCHES.md).

[Spec](#spec) · [Inventory](#inventory) · [Slices](#implementation-slices) · [Verification](#verification) · [Risks](#risks) · [Decisions](#decisions)

## Spec

### Problem

External-source fixtures and their readers are spread across crate test trees,
`src/` unit tests, and the Python and WASM suites. Generators live in
[scripts/golden/](../../../goldens/generators/) and beside their data. Write-ups
live in [docs/vendor-reconciliation/](../../../goldens/reconciliation/). The Python
and WASM suites reach into crate test trees by relative path.

Four practices blur what a golden is:

- **Unit tests check internals against golden files.** Examples are the
  `pub(super)` 30/360 functions in
  [thirty360.rs](../../../finstack-quant/core/src/dates/daycount/thirty360.rs)
  and the private quantile solver in
  [quantile.rs](../../../finstack-quant/econ/src/regression/quantile.rs).
- **Ordinary tests borrow goldens as input.** Boundary, type and theta tests
  load a golden for its market and instrument and never compare its expected
  values.
- **Regression pins share the golden runner.** 28 pins in `regression_goldens/`
  are walked as goldens by the Rust and Python suites.
- **External evidence is ledgered as something else.** For example,
  `vol_models_quantlib.json` has an in-tree QuantLib generator but is tagged
  `earlier`.

[ADR 0048](../../decisions/project/0048-reference-provenance-and-version-pinning.md)
rejected a central fixture directory. This plan replaces its location rule and
keeps every provenance, citation and version-pinning requirement.

### Definitions

| Term | Meaning |
| --- | --- |
| Golden | A `goldens/` test that calls the public API of an engine crate or binding and asserts its output against an external-source fixture, within a declared tolerance |
| External-source fixture | A data file ledgered as `vendor`, `external_generator` or `cited_formula` |
| `vendor` | Values copied from a vendor screen, API or published table |
| `external_generator.<name>` | An in-tree script that calls an independent third-party library. The clause "or a declared non-financial schema/registry snapshot generator" is removed. |
| `cited_formula.<name>` | A short in-tree script implementing a formula from a cited source |
| `inputs`, `regression_pin`, `earlier` | Crate-local categories, unchanged |
| Unit test with cited constants | A crate unit test of a private item that holds external constants inline and cites their source. It is not a golden and is never named one: `golden` does not appear in its name, module, comments or helpers. |
| Fixture sweep | A harness test that runs over every pricing golden to check an invariant, such as a finite theta. It asserts no external value. |

A value prepared offline without an in-tree generator is not evidence the
harness can regenerate. It gets a reproducing generator, or it is deleted. See
[decision 1](#decisions).

### Target layout

```text
goldens/
  README.md                  entry point: definitions, layout, commands, how to add a golden
  fixtures.toml              repository-wide origin ledger (from scripts/golden/)
  known_discrepancies.json   unresolved-metric list read by the runners, ledgered `inputs`
  __init__.py                makes goldens.generators.* and goldens.python.* importable
  data/                      external-source fixtures only
    pricing/                 golden-schema fixtures walked by the Rust and Python runners
      bloomberg/<instrument>/   JSON, CSV, screenshots, RECONCILIATION.md
      quantlib/<instrument>/
      published/<instrument>/   the 16 external fixtures from regression_goldens/
    core/  curve_fit/  econ/  models/  valuations/
  generators/
    quantlib/  bloomberg/  academic/   multi-folder suites (from scripts/golden/)
  reconciliation/            from docs/vendor-reconciliation/
  rust/                      crate finstack-quant-goldens, publish = false
    src/lib.rs               shared fixture schema, tolerance, walker and report
    tests/pricing.rs         golden-schema walk, sharded by source, and fixture sweeps
    tests/{core,curve_fit,econ,models,valuations}.rs
  python/                    pytest package: conftest, schema, tolerance, runners, tests
  wasm/                      node --test suite and goldens.mjs path helper
```

Rules:

1. Every data file under `goldens/data/` is ledgered in an external-source
   category, and every external-source file is under `goldens/data/`. The only
   exceptions are the two Joe–Kuo Sobol tables, which check a private table and
   stay in `core/tests/data/` ([decision 5](#decisions)).
2. A generator that writes one domain sits beside its data. `generators/` holds
   suites that write several folders.
3. Under `data/pricing/`, the first path segment names the source. The runners
   shard on it and validate `metadata.source` against it.
4. Golden tests use only public API: published crate items, the
   `finstack_quant` package and the WASM facade.
5. Only `goldens/` reads `goldens/data`. A test elsewhere that needs a market or
   instrument owns an `inputs` fixture without expected values.
6. Regression pins are ordinary crate tests. No walker discovers them.
7. [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md)
   applies throughout.

### Tests that move and tests that stay

| Test | Where it goes |
| --- | --- |
| Compares public API output with a fixture's external values | `goldens/` |
| Borrows a golden's market or instrument and asserts something else | Stays. It gets its own `inputs` fixture holding only what it uses. |
| Checks a private item against external constants | Stays as a unit test with cited constants, without `golden` in its name |
| Mixes these | Split. The golden part moves with its assertions unchanged. |
| Sweeps every pricing golden for an invariant | `goldens/rust` as a fixture sweep |

### Moving data without losing identity

External fixtures embed the path or module of their generator. A scan matched
such a string in 196 of 245 files, and
[common.py](../../../goldens/generators/quantlib/common.py) writes `regen_command`
into every QuantLib pricing fixture. A pure rename would therefore leave
generators that no longer reproduce their output. Each slice that moves data or
renames a generator module does two steps, each its own commit:

1. **Move.** `git mv` the data, and update readers, ledger and generator paths.
   Data files are 100% renames.
2. **Refresh provenance.** Update the embedded paths, module names and commands
   by running the generator, or by editing only those fields where a file is
   transcribed or its toolchain is missing. Compare old and new files as parsed
   data: only provenance fields may differ. A changed input, expected value or
   tolerance stops the slice.

`sifma_settlement_search.json` stores the path and hash of
`sifma_settlement_source.json`, so refresh the source file first.
[valuation_tranche_reference.py](../../../goldens/generators/academic/valuation_tranche_reference.py)
has its hash recorded in a sealed fixture. Before changing it, check whether
that hash is still live; a recorded historical hash is not rewritten.

### How each host finds its data

- **Rust:** `concat!(env!("CARGO_MANIFEST_DIR"), "/../data/...")` with
  `include_str!`. The pricing walker uses the same root at run time.
- **Python:** `goldens/python/conftest.py` defines
  `DATA = Path(__file__).parents[1] / "data"`. Every folder is a package, so
  module names cannot collide with `finstack-quant-py/tests`.
- **WASM:** `goldens/wasm/goldens.mjs` exports the data root and a JSON reader.
  Tests import the facade from `../../finstack-quant-wasm/index.js`.
- **Generators:** each resolves output paths from the repository root. The
  QuantLib suite runs as `python -m goldens.generators.quantlib.generate`.

### Running goldens

Goldens run inside the existing host stages. There is no new gate stage, so
`mise run all`, `checks.yml` and `slice_gate.STAGES` keep the stage set that
[test_gate_parity.py](../../../scripts/tests/test_gate_parity.py) compares.

| Host | How the existing stage picks goldens up |
| --- | --- |
| Rust | `finstack-quant-goldens` is a workspace member, so `rust-test` runs it |
| Python | `goldens/python` joins `testpaths`, so `python-test` runs it |
| WASM | [run-facade-tests.mjs](../../../finstack-quant-wasm/scripts/run-facade-tests.mjs) discovers `goldens/wasm` beside `tests/facade`, so `wasm-test` and `wasm-test-built` run it |

- **Slow goldens keep their tier.** The pricing shards and long theta sweeps
  stay `#[ignore]` and run under `rust-test --slow` in the nightly tier.
- **`mise run goldens`** is a convenience command that runs only the harness in
  all three hosts against existing builds. It takes `--rust`, `--python`,
  `--wasm`, `--slow` and `--filter <pattern>`.
- **[slice_gate.py](../../../scripts/ci/slice_gate.py)** gains path rules:

  | Changed path | Stages |
  | --- | --- |
  | `goldens/**/*.md` | lint |
  | `goldens/rust/` | lint, rust-test |
  | `goldens/python/` | lint, python-test |
  | `goldens/wasm/` | lint, wasm-test |
  | `goldens/generators/` | lint, python-test |
  | `goldens/data/`, `fixtures.toml`, `known_discrepancies.json` | lint, rust-test, wasm-test, python-test |

- `mise run rust-test-crate -- <package>` no longer runs that crate's goldens.
  Use `mise run goldens --rust --filter <domain>` with it.

### Enforcement

[check_fixture_origins.py](../../../scripts/checks/check_fixture_origins.py)
gains these rules in slice 2, before any bulk move:

- **Paths:** `LEDGER = "goldens/fixtures.toml"` and
  `ACADEMIC_DIR = "goldens/generators/academic/"`.
- **Location:** external-source entries are under `goldens/data/`, and all
  other entries are not.
- **Readers:** no code file under `finstack-quant/`, `finstack-quant-py/`,
  `finstack-quant-wasm/` or `scripts/` names `goldens/data`. The checker,
  `slice_gate.py` and their tests are exempt. Docs may link to it.
- **Pending list:** external files still at their old location are listed in
  the checker. An entry that no longer applies is an error, so the list only
  shrinks, and a new external file must go straight into the harness. Slice 9
  deletes the list.
- **Permanent exceptions:** the two Sobol tables, each with its reason.

The `fixture-origins` hook keeps its data-suffix trigger. Its `^scripts/golden/`
part becomes `^goldens/`, and it also fires on `.rs`, `.py`, `.js`, `.mjs`,
`.ts` and `.html` so the reader rule runs. Tests in
[test_check_fixture_origins.py](../../../scripts/tests/test_check_fixture_origins.py)
cover each rule in both directions.

For Rust, the separate harness crate means the compiler enforces public API.

### Consequences

- Engine crates carry no golden files. They keep invariants, behavior tests,
  pins and unit tests with cited constants.
- The credit crate gains a public finite-pool loss API, with Python and WASM
  bindings (slice 5).
- The harness crate depends on most engine crates. It compiles in every
  workspace test build and in clippy.
- Moved golden tests keep their names, assertions, fixed values and tolerances.
- The Python walk stops running the 28 pins. Rust crate tests keep them. WASM
  has no fixture walk.
- Historical records keep their old paths: `docs/qualification/`,
  `docs/plans/complete/` and released changelogs.

### Out of scope

- Changing any expected value, tolerance or comparison schema.
- Merging the host runners into one, or adding a WASM fixture walk.
- New external references beyond those needed to keep existing checks, except
  the loss-distribution reference for slice 5's new API.
- Turning unit tests with cited constants into goldens.
- Benches, except the econ benches that read goldens today (slice 7).

## Inventory

Counts come from the committed ledger and tree at `7ce6581067`. Reader lists
come from a scan of path literals. Slice 1 re-derives both, because econ is
still changing.

**Ledger by category (811 files):**

| Category | Files |
| --- | ---: |
| `regression_pin` | 328 |
| `inputs` | 178 |
| `external_generator` | 167 |
| `vendor` | 63 |
| `earlier` | 60 |
| `cited_formula` | 15 |

**Data to move.** Of the 245 external files, slice 1 retags three as pins and
adds three from `earlier`.

| From | To | Slice |
| --- | --- | ---: |
| `valuations/tests/golden/data/pricing/bloomberg/` (41 JSON, 2 CSV, 118 PNG, 7 notes) and `quantlib/` (104 JSON) | `data/pricing/` | 4 |
| 16 external files in `regression_goldens/` | `data/pricing/published/` | 4 |
| `vendor_swaption.json`, `spx_variance_intervals.csv` | `data/valuations/` | 4 |
| `known_benchmark_discrepancies.json` | `goldens/known_discrepancies.json` | 4 |
| `production_tranche_loss_reference.json` | `data/valuations/` | 5 |
| Core `tests/golden/data/`, `dates/fixtures/` and `money/fixtures/` external files, with generators and extractors | `data/core/` | 6 |
| `curve_fit/tests/data/reference/` with `generate.R` | `data/curve_fit/` | 6 |
| Models `market_data/sabr/`, `quantlib_implied_vol`, `production_lr_quantlib`, `entity_recovery`, `vol_models_quantlib`, `merton_reference`, `sabr_derivative_references` | `data/models/` | 6 |
| Econ `tests/golden/` external files with the scripts that write or cross-check them | `data/econ/` | 7 |
| Valuations `quantlib_parity/`, exotics and fx barrier boundaries | `data/valuations/` | 8 |
| `scripts/golden/{quantlib,bloomberg,academic}/`, `fixtures.toml` | `generators/`, root | 2 |
| `docs/vendor-reconciliation/` | `reconciliation/` | 9 |

**Rust test files that read external fixtures: 66, by crate:** econ 30, core 16,
valuations 11, models 4, and one each in attribution, curve_fit, equity, exotics
and fx. One of the 66 reads only `registry_snapshot.json` and stays.

**Host tests by kind:**

| Kind | Python | WASM |
| --- | --- | --- |
| Golden, moves whole | `tests/golden/`, `test_sabr_golden`, `test_econ_choice`, `test_econ_comparisons`, `test_vendor_reconciliation` | `vendor_reconciliation`, `vintage_forecast`, `econ_choice`, `econ_comparisons` |
| Mixed, split | `test_curve_fit_fit`, `test_curve_fit_publish`, `test_econ`, `test_production_audit`, `test_typed_fx_instruments`, `test_typed_swaption_capfloor` | `curve_fit`, `explain_provenance`, `models_volatility`, `valuations_audit_regressions`, `econ_cases.mjs` |
| Borrows input, stays | `test_theta_market_fixings`, `test_theta_observed_state`, `test_calibration_audit_trail`, `test_valuations_pricing` | `boundary_input`, `calibration_parity`, `contract_types`, `theta_market_fixings`, `theta_observed_state`, `valuation_seed` |
| Borrows a pin, repointed in slice 3 | `test_typed_structured_credit_surface`, `test_valuations_pricing` (which also borrows a golden) | `plain_object_returns` |

"Moves whole" is provisional: slice 1 reads each file and splits any with
non-golden tests. `scripts/tests/test_bloomberg_rates_fixtures.py` and
`test_bloomberg_swaption.py` check the engine against Bloomberg fixtures and
move to `goldens/python/`.

**Unit tests in `src/` that read external fixtures:**

| Module | Decision | Slice |
| --- | --- | ---: |
| core `thirty360` | Delete. `daycount_matches_quantlib` checks the same days through `DayCount`. | 6 |
| core `calendar/tests/rule` (Japan) | Delete. `japan_matches_cabinet_office_holidays_1970_through_2027` checks the same list through public calendars. | 6 |
| core `sobol` | Keep. The public API returns only normals, so it cannot show the direction table. | – |
| econ `scoring` | Delete. `forecast_inference.rs` checks the same fixture through public API. | 7 |
| econ `ardl` | Rewrite against `ardl` and `predict_ardl` | 7 |
| econ `scenarios` | Rewrite the dense-R comparison against `conditional_var`. The other tests check invariants and get an `inputs` copy. | 7 |
| econ `quantile` | Keep as a unit test with one 13-row case inline, and rename `clarabel_matches_r_quantreg_golden_fixture`. It covers the Clarabel fallback, which the public call reaches only when Frisch–Newton fails. | 7 |
| credit `cds_tranche/pricing/tests` | Move all 10 finite-pool cases to the new public API | 5 |

Before a unit test is deleted, compare its assertions with the public test. Any
case or bound the public test lacks is added there first.

At least 18 econ source modules also hold inline constants computed by scripts
in `tests/golden/`, for example `bayesian.rs` and `hierarchical.rs`. They
stay as unit tests with cited constants. Their scripts write no ledgered fixture
and move to `econ/tests/reference/`.

**Retagged in place:**

- `registry_snapshot.json` and `schema_parity.golden.json` become
  `regression_pin`.
- `investment_cases.json` becomes `regression_pin` and moves with the investment
  study to `econ/tests/data/investment/`.

**Non-golden folders named `golden`.** `finstack-quant-wasm/tests/facade/golden/`
and `statements-analytics/tests/checks/golden/` hold parity and behavior
fixtures. Slice 9 renames them so the name is unique to the harness.

## Implementation slices

Each slice leaves the product working and passes `mise run slice-gate` before
commit. **Every slice moves a fixture and all its readers together**, including
benches, examples and the host suites. Each borrowing test gets its `inputs`
fixture in the slice that moves the golden it reads.

```text
1 ─ 2 ─┬─ 3 ─ 4 ─┬─ 8 ─┐
       │         └─ 5 ─┤
       ├─ 6 ───────────┼─ 9
       └─ 7 ───────────┘
```

Commit open econ work before slice 1, so the audit sees a stable ledger. No
other econ work should be in flight during slice 7.

### 1 · Decision, definitions and ledger audit

**After** open econ work is committed · no moves

- Write `docs/decisions/project/0051-goldens-harness.md`. It adopts
  [the spec](#spec) and supersedes ADR 0048 clause 2's location sentence and
  its rejection of a central directory. Record the rejected options:
  - external data in `goldens/` with tests in crates, because readers stay
    scattered;
  - goldens in the engine crates' own tests, because unit tests reach internals;
  - a separate `goldens` gate stage, because the host stages would run the same
    tests a second time.
- Update [INVARIANTS.md §6](../../../INVARIANTS.md#6-test-discipline) and
  [INVARIANT_MAP.md](../../decisions/INVARIANT_MAP.md#6-test-discipline).
- Narrow `external_generator` in the checker docstring and ledger header, and
  make the three retags above.
- Reclassify the `earlier` entries with external evidence:
  - `vol_models_quantlib.json` and `merton_reference.json` have QuantLib
    generators and become `external_generator`;
  - `sabr_derivative_references.json` has a Decimal script. It becomes
    `cited_formula` with a citation, or `regression_pin` if none applies.
- Add the citation for `entity_recovery.json` and retag it
  ([decision 2](#decisions)).
- Audit the remaining `earlier` entries and every non-bench `regression_pin`
  whose notes claim an independent basis. These include
  `tranche_distribution.json`, `tranche_performance_reference.json`,
  `vendor_bond.json` and `host_valuation_references.json`. Record each in the
  ADR as *reproduce*, *pin* or *delete* under [decision 1](#decisions).
- Re-derive the reader lists. Assign every reader to a row of
  [tests that move and stay](#tests-that-move-and-tests-that-stay), and split
  the econ scripts into those with a ledgered fixture and those behind unit
  tests.
- Save the baseline used in [Verification](#verification).

**Accept when** the fixture-origins hook and `scripts/tests` pass, and every
external fixture and reader has a recorded destination.

### 2 · Scaffold the harness

**After** 1

- `git mv` `scripts/golden/{fixtures.toml,quantlib,bloomberg,academic,__init__.py}`
  into the harness.
  - Rewrite `scripts.golden.` to `goldens.generators.`, including the imports in
    the models generators.
  - Output paths stay at today's crate locations until their data moves.
  - Refresh the provenance fields that name the old modules, following
    [the move procedure](#moving-data-without-losing-identity).
- Create `goldens/rust` as a workspace member, outside `default-members`, with
  `publish = false` and the workspace lints. Create `goldens/python` and
  `goldens/wasm`.
- Wire the three hosts as described in [Running goldens](#running-goldens). Add
  the convenience task and the slice-gate path rules, with cases in
  [test_slice_gate.py](../../../scripts/tests/test_slice_gate.py).
- Extend repository tooling to the new tree: ruff per-file ignores, ESLint and
  Prettier roots, and the coverage ignore pattern. Check that the version-stamp
  and publish-check scripts handle the new crate.
- Add the [enforcement](#enforcement) rules with the pending list.
- Prove the path end to end with one small core golden that has a test in each
  host. Move its data and all its readers.
- Write `goldens/README.md` from the golden sections of
  [scripts/README.md](../../../scripts/README.md), and leave a pointer there.
  Add the crate to [ARCHITECTURE.md](../../../ARCHITECTURE.md). Update
  [AGENTS.md](../../../AGENTS.md) and
  [selective-test-running.mdc](../../../.agents/rules/selective-test-running.mdc)
  to say that `rust-test-crate` does not run goldens and `mise run goldens`
  does.

**Accept when:**

- the proof golden runs once in each of `rust-test`, `python-test` and
  `wasm-test`, and `mise run goldens` runs all three;
- `test_gate_parity.py` passes unchanged;
- `uv run --no-sync python -m goldens.generators.quantlib.generate --family pricing --product all --check`
  and the `attribution` family report no drift where QuantLib is installed. Run
  the same check before the slice, so existing drift is known;
- the provenance refresh changed only provenance fields.

### 3 · Regression pins become ordinary tests

**After** 2 · valuations, Python, WASM

- `git mv` the 28 pin JSON files to `valuations/tests/data/pins/<instrument>/`.
  They stay ledgered as `regression_pin`.
- Add one named test per pin in the umbrella `valuations` crate. All 28 markets
  are calibration envelopes, and the instrument family crates do not depend on
  calibration. Each test calibrates and prices through public API and compares
  every expected value with its recorded tolerance.
- Keep the other checks that use pins, in `valuations` tests:
  - the structured-credit tests in `pricing_common.rs`;
  - the theta checks for the pinned families and the registry examples, with
    the bond-future entry in `EXPECTED_FAILURES`;
  - the `walk.rs` tests that load a pin, using an external fixture instead.
- Update the theta partition test so it covers the fixtures still walked.
- Repoint `test_typed_structured_credit_surface.py`,
  `test_valuations_pricing.py`, the golden `test_conftest.py` and
  `plain_object_returns.test.mjs`.

**Accept when:**

- every pinned value and tolerance is unchanged and asserted by a Rust test;
- fast and slow `rust-test-crate -- finstack-quant-valuations` pass;
- the Rust and Python walks pass with exactly 28 fewer fixtures;
- the facade tests pass.

### 4 · Pricing goldens

**After** 3 · valuations, Python, WASM, scripts

- Move the pricing data, `vendor_swaption.json`, `spx_variance_intervals.csv`
  and the discrepancy list to the locations in the [inventory](#inventory).
- Move the Rust runner: `schema`, `tolerance`, `walk`, `runner` and
  `pricing_common` into `src/`, and the shards, `variance_strip`,
  `vendor_swaption` and the bloomberg, quantlib and published theta sweeps into
  `tests/pricing.rs`.
  - Shards become `bloomberg`, `bloomberg/swaption`, `quantlib` and `published`,
    and keep their `#[ignore]` attributes.
  - The report path is resolved from the harness crate, so it stays
    `target/golden-reports/golden-comparisons.csv`.
- Move the Python and WASM pricing goldens and the two Bloomberg script tests.
  Split the mixed files.
- Settle the other Rust readers:
  - equity `test_greeks.rs`: the QuantLib rho comparison moves; the unit-parity
    loop stays with its own inputs;
  - `cdx_ig_46.rs`, `test_bloomberg_cdsw_parity.rs` and
    `fx_barrier_option/theta_observed_state.rs` stay with their own inputs.
- Give borrowing tests in all hosts their `inputs` fixtures. The FX barrier
  market is used by six tests across the hosts, so it becomes one shared file
  in `valuations/tests/fixtures/`.
- Delete `valuations/tests/golden/` and `finstack-quant-py/tests/golden/`, and
  repoint the generators.
- Update the globs in
  [source-backed-golden-tests.mdc](../../../.agents/rules/source-backed-golden-tests.mdc).

**Accept when** `mise run goldens --slow` and `mise run goldens` pass, and the
report lists the same fixtures and outcomes as the baseline, apart from the 28
pins and the path column.

### 5 · Public finite-pool loss API

**After** 4 · credit, bindings

The credit crate calculates finite homogeneous-pool losses in the private
[pool.rs](../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/pool.rs).
This slice makes that calculation public in two steps, each its own commit. The
names below follow the naming strategy in `AGENTS.md`.

| Rust and Python | WASM | Returns |
| --- | --- | --- |
| `PoolLossParams` | the schema-generated type | Inputs shared by both functions |
| `expected_pool_loss(params, cap)` | `expectedPoolLoss` | `E[min(L, cap)]` as a fraction of pool notional |
| `pool_loss_distribution(params)` | `poolLossDistribution` | Loss levels for 0 to N defaults, and their probabilities |

`PoolLossParams` holds the number of names (at least 1), default probability and
recovery (decimals in [0, 1]), correlation (a decimal in [0, 1)) and a
`CopulaSpec`. The copula is required, because
[CREDIT-17](../../decisions/financial/models-and-valuations-credit/17-tranche-loss-distribution.md)
does not let a missing copula mean Gaussian. `cap` is a non-negative fraction of
pool notional.

The correlation is the effective one and is used exactly as given. The tranche
pricer smooths correlation near 0.01 and 0.99 before it reaches the pool, and
the docs state that difference. A recovery exposure input is not needed: passing
`1 − recovery` gives the capped recovered amount.

**Step 1 · Expected loss**

- Add `PoolLossParams` and `expected_pool_loss` beside `CdsTranchePricer`.
  Validate every input, then call the existing `HomogeneousPool` calculation.
  The tranche pricer keeps using the same code, so there is one calculation.
- Bind both in Python and WASM beside `CdsTrancheParams`, with the schema,
  stubs, facade, docs and parity-ledger entries. Run `mise run gen-write`.
- Move `production_tranche_loss_reference.json` and
  `tranche_loss_reference.py` into the harness. Assert all 10 cases, including
  the three at 0.99 correlation, through the new function in Rust, Python and
  WASM. Delete the `src/` unit test.
- Keep the existing Python and WASM check of one case through
  `price_instrument`, as a golden.

**Step 2 · Loss distribution**

- Add `pool_loss_distribution`. It averages the existing conditional binomial
  probabilities over the copula factors with the existing integrator. This is
  new behavior, because the engine returns only capped expectations today.
- Extend the SciPy generator to write the default-count probabilities for the
  same 10 cases to a new ledgered fixture. Set the tolerance from the
  integrator's error budget before comparing with the engine.
- Add the matching goldens and bindings.
- Record the public API in CREDIT-17 and add an `unreleased.md` entry.

**Accept when:**

- all 10 expected-loss cases pass at the unchanged 2e-10 bound in all three
  hosts;
- the distribution matches its SciPy reference in all three hosts;
- behavior tests cover each rejected input, and a Student-t, random factor
  loading and two-factor case each return a result;
- tranche prices are unchanged: `rust-test-crate` passes for credit and
  valuations;
- `rust-lint-crate` for credit, `python-lint`, `wasm-doc` and the parity-ledger
  test pass.

### 6 · Core, curve fitting and models

**After** 2

- Move the core, curve_fit and models data with generators, extractors and all
  Rust, Python and WASM readers. The fixed-income `merton_mc_reference.rs` also
  reads `merton_reference.json`.
- Apply the [unit-test decisions](#inventory) for `thirty360` and
  `calendar/tests/rule`. The Sobol tables and pins stay in core.
- Delete `core/tests/golden/` and `models/tests/golden/`, which are then empty.
- Update the transcription path in
  [sifma_settlements.provenance.json](../../../finstack-quant/core/data/sifma_settlements.provenance.json).

**Accept when** `mise run goldens` passes, and `rust-test-crate` passes for
core, curve_fit, models and fixed-income.

### 7 · Econ

**After** 2 · no other econ work in flight

- Move the external econ data to `goldens/data/econ/` with the scripts that
  write it, the `julia/` cross-checks and the evidence notes. Move the scripts
  behind unit tests to `econ/tests/reference/`, and update the source comments
  that name them.
- Move the investment study, its inputs and `crossed_medians.json` to
  `econ/tests/data/investment/`, and repoint the Python and WASM investment
  examples.
- Move the golden parts of the 30 econ integration-test files into
  `goldens/rust/tests/econ.rs`, split into modules. Apply the unit-test
  decisions for `scoring`, `ardl`, `scenarios` and `quantile`.
- Move the Python and WASM econ goldens and the `vintage-forecast` browser page.
- Remove golden reads from non-test code:
  - `benches/econ/estimation.rs`, `benches/econ/empirical.rs` and
    [benchmarks/econ.mjs](../../../finstack-quant-wasm/benchmarks/econ.mjs)
    build synthetic input in code, following
    [SYNTHETIC-BENCHES.md](SYNTHETIC-BENCHES.md);
  - the `vintage_forecast` example gets its own input file.
- Move what remains in `econ/tests/golden/` (six `inputs` files, such as
  `host_rejections.json` and `moments.csv`) to `econ/tests/data/`, then delete
  the folder.
- Update the `exclude` list in
  [econ/Cargo.toml](../../../finstack-quant/econ/Cargo.toml), the Julia manifest
  path in `.gitleaks.toml`, and links in the moved notes.

**Accept when** `mise run goldens` and
`rust-test-crate -- finstack-quant-econ` pass, the changed benches run with
`rust-bench-crate … --test`, and the example runs. Each reference script
reproduces its output where its toolchain exists.

### 8 · Remaining valuations goldens

**After** 4

- Move `quantlib_parity/` with its readers in attribution and valuations, and
  the exotics and fx barrier-boundary data with generators and readers.
- Apply slice 1's audit to the tranche references, `vendor_bond.json` and
  `host_valuation_references.json`: *reproduce* becomes a public-API golden,
  *pin* stays, and *delete* is listed in the commit message.

**Accept when** `mise run goldens` passes, and `rust-test-crate` passes for each
touched crate.

### 9 · Write-ups and close

**After** 5, 6, 7 and 8

- `git mv docs/vendor-reconciliation goldens/reconciliation`, and rewrite links
  into and out of it.
- Delete the pending list from the checker. It must be empty.
- If only the harness uses `finstack-quant-test-utils::golden`, move it into
  `goldens/rust/src`.
- Rename the two non-golden `golden` folders.
- Rename crate unit tests, modules and comments that call themselves golden,
  such as `mod golden` in core `sobol.rs` and
  `test_tail_dependence_golden_values` in models. Names only; assertions do not
  change. Golden-section search, the golden ratio and Golden Week keep theirs.
- Sweep live files for the retired paths: `scripts/golden`, `scripts.golden`,
  `tests/golden`, `regression_goldens`, `known_benchmark_discrepancies`,
  `vendor-reconciliation`, `tests/data/reference` and `market_data/sabr`. Update
  decision records, READMEs, `ARCHITECTURE.md`, `CONTRIBUTING.md`,
  `pyproject.toml` and `docs-site`.
- Add an `unreleased.md` entry. Run `mise run gen-write`, then
  `mise run all --full`.

**Accept when** the full gate passes and the sweep matches only historical
records and this plan.

## Verification

- **Same goldens, same outcomes.** Slice 1 saves the golden test names, fixture
  lists and comparison report from the Rust and Python runners, with slow shards
  included, and the names of the WASM tests that compare external values. At
  slice 9 the harness runs the same set, apart from the 28 pins and the listed
  unit-test decisions. A golden that is no longer discovered is a failure.
- **Content identity.** Move commits show data as 100% renames. Provenance
  commits change only provenance fields.
- **Same assertions.** Review compares every moved, split or rewritten test side
  by side. Values and tolerances do not change.
- **Removed checks.** Each deleted assertion names the test that still covers
  it, or its *delete* entry in the audit.
- **Generators.** Each moved generator reproduces its output where its toolchain
  is installed. Report a missing toolchain rather than claiming the check.

## Risks

| Risk | Mitigation |
| --- | --- |
| A rewritten or deleted unit test checks less | Decisions are listed per module, missing cases move first, and slice 5 keeps all 10 cases at their bound |
| A provenance refresh changes a number | Parsed comparison allows only provenance fields to differ |
| A slice moves data but misses a reader | Slice 1 reader list, the reader rule from slice 2, and slice-gate |
| Harness compile time slows the gate | Measure it in slice 2, and split test binaries by domain |
| New econ work adds files in the old layout | The location rule rejects them from slice 2 |
| Slow goldens break between nightly runs | Slices 3 and 4 run the slow shards, and `mise run goldens --slow` is available for later pricing work |

## Decisions

Settled with the maintainer on 2026-12-29:

1. **Independent controls with no in-tree generator.** These are the bench
   controls and the two tranche references. Each is reproduced by an in-tree
   generator using its documented tool and kept as a golden, or deleted if it
   cannot be reproduced. There is no ledger category for offline worksheets.
   Slice 1 applies the same rule to any other such value its audit finds.
2. **`entity_recovery.json`.** Add the citation for its published rules and
   retag it as `cited_formula`. If slice 1 finds no citable source, it becomes
   a `regression_pin` in models instead.
3. **Memory measurement.** Use `dhat`. This now belongs to
   [SYNTHETIC-BENCHES.md](SYNTHETIC-BENCHES.md).
4. **Public pool-loss API.** The finite-pool calculation becomes public API in
   Rust, Python and WASM, returning the capped expected loss and the loss
   distribution. [Slice 5](#5--public-finite-pool-loss-api) gives its names and
   shape.
5. **Sobol tables stay in core.** They are the one exception to layout rule 1,
   because the public API returns only normals.
6. **Unit tests may hold cited constants.** A unit test of a private item may
   keep external constants inline. It stays a unit test and is not called a
   golden.
7. **No separate `goldens` gate stage.** The host stages run the harness, and
   `mise run goldens` is a convenience command.
8. **Benches have their own plan.** The goldens work can finish without them.
