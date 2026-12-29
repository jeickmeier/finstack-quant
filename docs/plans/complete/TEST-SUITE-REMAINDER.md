# Test-suite remediation closeout

**Status:** Complete as of 29 December 2026.

The [qualification report](../../qualification/test-suite/README.md) records
the runner results, [golden comparisons](../../qualification/test-suite/goldens.csv),
[keyword coverage](../../qualification/test-suite/keywords.csv) and
[74 removal decisions](../../qualification/test-suite/removals.md).
All 742 golden comparisons matched across the measured runs. The 135
documented discrepancies remain unresolved. Both release profiles remain in place.

**Verification limits.** OSV connectivity blocked the full gate. Jupyter IPC
restrictions blocked ten Python tests and one documentation-site test.
See the [gate results](../../qualification/test-suite/README.md#gate-status-and-remaining-limits)
for the standalone checks and rerun requirements.

## Original scope

The table preserves the acceptance criteria from the
[original audit plan](../partial/TEST-SUITE-2026-12-15-REMEDIATION.md)
at `78b7eb9926^`. The [earlier closeouts](CI-AND-TEST-SUITE-CLOSEOUTS.md)
cover items 03 and 23 and the first implementation changes.

| Original items | Acceptance criteria |
| --- | --- |
| 01, 02 · comparable inventory and runner wiring evidence | Pin build and runner identities, commands, selectors and required hook coverage. Reconcile per-runner collected IDs, tier, time and failures; confirm the delivered pydoc and CCM harnesses propagate failures on the relevant paths. Do not resurrect removed lessons. |
| 04–05 · golden coverage evidence | Compare actual collected paths, tiers, metric keys and warning dispositions under full, focused, parallel and marker-filtered selections. Use the landed inventory and one pricing driver; verify negative controls and match the original scope, not the historical file count. Measure elapsed time at equivalent work. |
| 06–08 · binding coverage reconciliation | Reconcile the landed keyword and typed-return cases against the original inventory. Map nonempty list results, mutation and error behavior to their owners, document any signature-only limits and retain the independent namespace and WASM inventories where no independent replacement is proven. |
| 09–13 · Rust and repository evidence | Map the validation, cache, independent numerical, ordering and schema/fixture cases to surviving tests. Reuse the worker, parent and fixture checker controls that landed. Add controls only for confirmed gaps, including calculator admission or wire paths not reached by another test. |
| 14–16 · expensive test setup | Reconcile fixed-income, Factor, WASM, scenario, covenant, lockout and CECL cases against their original assertions. Prove retained outputs, seeds and tolerances before merging any still-repeated calculations. Measure actual work after the landed consolidations. |
| 17–20 · proposed removals | Disposition every row in the [A–E removal inventory](../partial/TEST-SUITE-2026-12-15-REMEDIATION.md#removal-list). Keep a named survivor and distinct branches or retain the original. Audit coverage before deletion; the old candidate count is not a quota. |
| 21–22 · examples and manual diagnostics evidence | Reconcile the remaining tooling selectors with their retained branches. Run the repaired helper and stub doctests, verify runtime docs match the stubs, and exercise the moved Criterion benchmark and manual example. Confirm the two diagnostics are not collected as native correctness tests and that the distinct regressions still run. |
| 24 · release policy | Keep independent checks and both profiles until separately authorized. Require evidence of equal selection, artifacts, instrumentation, ownership and job requirements; do not trigger publication to test the change. |
| 25 · closure | Publish before/after inventories, dispositions, retained branch evidence, unchanged golden comparisons, negative results where expected and measured work/time under matched workloads. Run the separate roots and `mise run all --full`; record failures and unverified areas. |

Follow [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md)
for every test and fixture. Keep CI infrastructure measurements in the
[Tier 3 closeout](CI-SPEEDUP-TIER3-REMAINDER.md).
