# ADR 0051: One harness for external-source goldens

**Status:** Accepted

**Decision date:** 2026-12-29

**Category:** Project policy

## Decision

A golden is a test that calls the public API of an engine crate, the Python
package or the WASM facade, and compares the result with values produced
outside this repository. Every golden, its reference data, its generator and
its reconciliation write-up lives in the top-level `goldens/` directory.

This record supersedes the location rule in clause 2 of
[ADR 0048](0048-reference-provenance-and-version-pinning.md) and that record's
rejection of a central directory. Its provenance, citation and
version-pinning requirements stay in force, and so do
[ADR 0014](0014-financial-reference-evidence.md) and
[ADR 0039](../standards/0039-behavior-and-invariant-tests.md).

## Requirements

1. **External data has one home.** Files in the `vendor`,
   `external_generator` and `cited_formula` categories of the origin ledger live
   under `goldens/data/`, and nothing else does. Only code under `goldens/`
   reads them.
2. **An external generator calls an independent library.** A script that
   snapshots this repository's own schemas or registries is not one. Its output
   is a `regression_pin`.
3. **Goldens use public API only.** The Rust goldens are a separate crate, so
   the compiler enforces this.
4. **Unit tests may hold cited constants.** A unit test of a private item may
   compare with external constants. It keeps them inline and cites the source.
   A panel too large to inline is a data file in the crate, ledgered as
   `regression_pin` with its basis recorded. These tests are not goldens and do
   not use that name.
5. **Pins are ordinary tests.** A regression pin is asserted by a named test in
   the crate it protects. No golden runner discovers it.
6. **A borrowed input is not a golden.** A test that needs only a market or an
   instrument owns an `inputs` fixture without expected values.
7. **An independent value has a generator in the tree.** A public-API reference
   prepared offline is reproduced by an in-tree generator that uses its
   documented tool, or it is deleted. The ledger has no category for offline
   worksheets. A script that replays an engine random stream is not
   independent, so its output is a pin.
8. **Goldens run in the existing gate stages.** `rust-test`, `python-test` and
   `wasm-test` run them. `mise run goldens` runs the harness alone.
9. **A bench measures speed or memory only.** Criterion targets measure time. A
   `memory` target per crate with large cases measures peak heap, apart from them
   because its allocator is slow. A bench runs on deterministic input built in
   code, at sizes chosen to expose scaling. It makes
   no assertion about results. It may check a shape precondition, such as a
   non-empty result, so that a failed setup is not timed as work. It reads no data
   file, and a `benches/` directory holds only `.rs` and `.md` files. A correctness
   check belongs in a golden or a crate test.

Two files are a permanent exception to clause 1. The Joe–Kuo Sobol tables check
a private direction table, because the public generator returns only normals.
They stay in `core/tests/data/` as `vendor` files.

## Rejected alternatives

- **Data in `goldens/`, tests in the crates.** The readers stay scattered, and
  Python and WASM still reach across trees.
- **Goldens in each crate's own tests.** Nothing stops a golden from testing an
  internal function.
- **A separate `goldens` gate stage.** The host stages would run the same tests
  a second time.
- **A public accessor for Sobol direction numbers.** Only a test would use it.

## Audit of 2026-12-29

The audit covered every `earlier` entry, and every `regression_pin` outside
`benches/` whose notes claim an independent basis. Entries it does not name keep
their category.

**Retagged now:**

| File | Category | Reason |
| --- | --- | --- |
| `registry_snapshot.json`, `schema_parity.json` | `regression_pin` | Snapshots of this repository's own registries |
| `econ/tests/data/investment/investment_cases.json` | `regression_pin` | Study output, not an independent reference |
| `vol_models_quantlib.json`, `merton_reference.json` | `external_generator` | In-tree QuantLib generators |
| `entity_recovery.json` | `cited_formula` | Its script implements the cited rules |
| `sabr_derivative_references.json` | `regression_pin` | High-precision data for a unit test of private items |

**Reproduced as goldens later in this change:** these compare public API output
with independent values, but no generator is in the tree.

- Valuations: `host_valuation_references.json` (except its `merton` and
  `clo.per_name` sections), `vendor_bond.json` and
  `variance_observations_host.json`.
- Cashflows: `cashflows_independent.json`, `sculpting_references.json`,
  `step_bond.in` and `mortgage_pool.in`.
- Portfolio and factor: `book_rollup.json`,
  `risk_budget_from_decomposition.json` and `credit_factor_references.json`.
- Models, curve fitting, econ and calibration: `models_independent.json`,
  `models_credit_independent.json`, `curve_fit_controls.json`,
  `quarterly_borrower_inputs.json` and `calibration_risk_references.json`.

**Unit-test data that stays in the credit crate:** `tranche_distribution.json`,
`tranche_count_reference.json` and `tranche_recovery_dispersion_reference.json`
check private calculations. `tranche_distribution.json` gains a generator beside
it.

**Pins:** `tranche_performance_reference.json` and `ois_reference.json` record
engine behavior. `monte_carlo_references.json`, `analyst_barrier.json` and the
two sections above, now in `random_path_pins.json`, replay the engine's random
streams. `models_pins.json` holds the sections of the two models files that do
the same (`monte_carlo.*`, `merton.simulate_paths`, `lgd.beta_recovery_samples`,
`migration.simulate` and `correlation.simulate_portfolio_loss`), and their values
that restate a registry or a named preset of this repository.
`cds_quote_replay_pin.json` holds the CDS DV01 of
`calibration_risk_references.json`. It reproduces only on the pricer's own
integration mesh, which
[the CDS leg decision](../financial/models-and-valuations-credit/12-cds-legs.md)
retires.

**Econ files added after the audit:** `2026-12-30-coverage.csv`, `bubbles.json`,
`factor_var.json`, `julia/shared-cases.tsv`, `projections.json` and
`reduced.json` hold values from external programs and moved with the other econ
goldens. `conditional_covariance.json` and `conditional_variance_returns.txt`
hold no expected values and became `inputs`. So did
`quarterly_borrower_inputs.json`: its values are reproduced in
`goldens/data/econ/quarterly_borrower.json`, and the crate copy only feeds other
tests. `ardl.json` was removed because its remaining cases check private code,
and those unit tests keep their R constants inline. The depth-one scoring case
is a unit test for the same reason. The scenario goldens call the public
`conditional_var`; the unit tests of its private parts read
`conditional_history.json`, an `inputs` file.

## Verification

[check_fixture_origins.py](../../../scripts/checks/check_fixture_origins.py)
enforces the ledger categories, the location of external data, the reader rule
and the file rules of clause 9. Reviewers check that a moved test keeps its fixed
values and tolerances.
