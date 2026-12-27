# Test-suite remediation: remaining work

**Status:** Open. The [closeouts](../complete/CI-AND-TEST-SUITE-CLOSEOUTS.md)
record the landed runner, assertion and suite changes and the retired
lesson generator.
Use the [original audit plan](../partial/TEST-SUITE-2026-12-15-REMEDIATION.md)
for the exact case IDs, assertions and historical measurements, not as a
second implementation queue. Re-baseline against the current tree before
crediting a cleanup or dropping a test.

Checked 2026-12-27: every row below is still open. Items 03 and 23 are closed.
Items 02, 04–09, 12–14, 21 and 22 are closed only for the specific changes in
the closeouts. The audit's file and line links are anchored to the tree at
`78b7eb9926^` (`git show 78b7eb9926^:<path>`) and have since drifted. For
example, A10's survivor `recovery/constant.rs` was deleted in `b41883df00`, and
its constant-recovery check now lives in
`models/src/correlation/recovery/tests.rs`. Resolve each case at that commit
and then by name in the current tree; do not follow the line numbers.

| Original items | Open work and exit evidence |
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
[Tier 3 closeout](../complete/CI-SPEEDUP-TIER3-REMAINDER.md).
