# Valuations and bindings remainder

## Status

**Implementation and review complete on 29 December 2026.** Full gate
verification remains blocked by the environment. The
[closeout report](VALUATIONS-BINDINGS-CLOSEOUT.md) links each finding to
its owner decision and regression tests. The
[financial follow-up register](../../decisions/financial/FOLLOW_UPS.md)
governs further changes to financial behavior.

## Completed work

1. Removed `MarketHistory.window_days` from Rust, Python, WASM, schemas
   and examples. Historical risk uses the full supplied sample.
2. Made the measure and convention maps private. `ValuationResult`
   rejects non-finite measures on publication and restoration. Portfolio
   reports still identify incomplete risk batches.
3. Preserved standalone cashflow export errors. An optional explanation
   retains the price and reports `unavailable_reason` even when the entry
   limit is zero. Successful explanations include the full row count.
4. Verified bucketed DV01 and CS01 replay, missing curves, same-day cash,
   bounded WASM market loading and facade parity. Clarified the units in
   `CoverageRules` and tested borrowing-base serialization.

## Reproduction results

The reviewed basket NAV and mark sensitivities, composite metrics,
sub-cent finite differences, historical VaR, option Greeks and OIS/CDS
boundaries matched their owner decisions in the tested cases. No pricing
convention changed.

## Verification

Workspace lint, Rust tests, benchmark compilation, WASM tests, generated
artifact checks and focused Python tests passed. Both `mise run slice-gate`
and `mise run all` stopped at the dependency audit. Cargo Deny passed
with a writable database copy, but the OSV service could not be reached.

The sandbox blocked Jupyter kernel sockets in ten Python tests and the
standard notebook run. All three changed notebooks ran directly in IPython.
See the [verification results](VALUATIONS-BINDINGS-CLOSEOUT.md#verification-on-29-december)
for counts and limitations.
