# SCENARIOS-009: Volatility bucket selection and post-shock diagnostics

- Decision status: **Accepted 2026-11-15 — complete exact volatility bucket, native sigma shock and separate diagnostics package.**
- Implementation status: **Implemented.** The audited behavior below is historical.
- Validation status: **Scoped controls and independent review completed.** The eleven volatility selection cases and parallel and bucket grid invariants passed. The separately requested fixed-strike diagnostic retains both independent variance controls.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Accepted decision for exact scenario volatility grid shocks

1. **Bind the exact `VolSurface`.** Use one checked Rust path for
   parallel, bucket and retained hierarchy actions. A same-ID
   volatility cube or FX-delta source can coexist without blocking
   the selected surface. Missing and wrong-kind targets fail even
   for a zero shock.
   [Accepted typed market lifecycle](../core-market/context-lifecycle.md#accepted-decision-typed-targets-and-atomic-context-lifecycle) ·
   [Accepted scenario hierarchy](03-hierarchy-resolution.md#accepted-decision-for-typed-scenario-hierarchy-expansion-and-overlap).

2. **Resolve exact typed bucket coordinates.** Admit native expiry
   coordinates or actual dates mapped once on the admitted source
   clock. A tenor first resolves to a date under an explicit origin
   and roll convention. Keep the calibration origin fixed. The
   secondary filter declares `Strike` or `Tenor` and uses its
   exact native coordinates. Take the Cartesian product. `None`
   selects the full axis and an explicit empty list selects none.
   Validate both filters, their axis meaning, and every supplied
   coordinate before any no-effect shortcut. Reject unknown,
   nonfinite or duplicate resolved coordinates.
   [Accepted exact grid selection and source clock](../core-market/volatility-grids-and-shocks.md#accepted-decision-explicit-annual-volatility-sources-and-exact-grid-shocks) ·
   [Accepted tenor arithmetic](../core-conventions/007-tenor-date-arithmetic.md#accepted-decision-tenor-and-date-arithmetic-conventions).

3. **Scale stored annual sigma once and publish the admitted candidate.**
   Require finite relative percent `p ≥ −100` and apply its checked
   factor. Literal `−100` gives zero. Near that boundary use
   `(100+p)/100` to preserve the positive factor. Reject overflow
   and a positive product lost to zero. Preserve unselected quotes,
   existing zero quotes, surface ID, axes, quote convention, source
   clock, interpolation and row displacements. Both interpolation
   modes use the same stored-sigma change. Publish the same checked
   candidate used for effect evidence.
   [Accepted native sigma shocks](../core-market/volatility-grids-and-shocks.md#accepted-decision-explicit-annual-volatility-sources-and-exact-grid-shocks) ·
   [Accepted scenario execution](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution).

4. **Keep diagnostics separately elected.** Retire the automatic
   fixed-strike calendar scan and hardcoded `−50%` warning.
   Explicit diagnostics use the accepted checker on the delivered
   artifact under its supported quote convention, forwards and
   carry assumptions. Preserve typed findings and sampled coverage.
   Publish the admitted shock without repair or recalibration.
   [Accepted surface diagnostics](../models-analytic/surface-arbitrage-diagnostics.md#accepted-decision-for-checked-surface-arbitrage-diagnostics-and-coverage) ·
   [Gatheral and Jacquier on fixed forward moneyness](https://arxiv.org/pdf/1204.0646#page=3).

5. **Report the actual stored-quote effect.** Preserve the authored
   percentage, represented factor, resolved cells and their native
   sigma before and after. Distinguish intentional empty selection,
   unchanged results and failed actions. Keep historical fit
   evidence and require fresh qualification of a changed grid
   before replay. Record 017 owns the report representation.
   [Reporting record 017](17-reports-and-replay.md).

## Independent calculation checks

- On the expiry-major grid `(.20,.30,0,.40)`, a `−100%` shock
  to only the second cell gives `(.20,0,0,.40)`. The original
  zero remains intact. The smallest positive binary64 sigma
  multiplied by `.5` rounds to zero and fails admission.
- At the represented percentage immediately above `−100`,
  `(100+p)/100` gives about `1.4210854715e−16`. Two successive
  `+10%` actions on sigma `.20` give `.242`.
- With forwards `100` and `120`, identical total-variance
  profiles `W=.02+.03 K/F` give `.050` and `.045` at strike
  `100`. At matched forward moneyness `K/F=1`, both values
  are `.050`.

## Implementation evidence, 2027-01-01

The [adapter](../../../../finstack-quant/scenarios/src/adapters/vol.rs)
binds the surface namespace, even when a cube or FX-delta source has
the same ID. The [selectors](../../../../finstack-quant/scenarios/src/spec/coordinates.rs)
accept native `time:0.25`, ISO dates, and unadjusted tenors. A bare
tenor uses the execution date and requires a matching source origin.
An explicitly dated tenor such as `2025-03-01+1M` uses that date as
its origin. Both dated forms resolve on the unchanged source clock.
The `secondary` filter names the exact strike or tenor axis. An
explicit empty selection retains its own typed warning.

The [core kernel](../../../../finstack-quant/core/src/market_data/surfaces/vol_surface.rs)
checks both filters and scales stored quotes once. The
[engine](../../../../finstack-quant/scenarios/src/engine/effects.rs)
publishes that replacement. Its construction snapshot describes the
original source only. A scenario grants no fit qualification to a
modified grid. Reuse as a fitted surface requires fresh qualification.
The [delivery ledger](../../../../finstack-quant/scenarios/src/report/volatility.rs)
checks the authored factor, exact cells including unchanged selections,
native before and after values, ordering and final-market consistency.
[Executable replay](../../../../finstack-quant/scenarios/src/report/envelope/snapshot.rs)
runs the checked scenario again from its captured opening state.

**Diagnostic election approved 2027-01-01.** The owner confirmed §4
supersedes the automatic fixed-strike warning introduced under D2
(`a7218efb08`, `608dab2116`). The example above shows why a fall at
one strike can coexist with unchanged variance at matched forward
moneyness. There is no automatic scan, threshold warning or repair.
The original M7 controls still call the core fixed-strike heuristic
separately on the delivered grid. With 181 ACT/365F days to 6M,
20% sigma raised by 60% gives `0.32² × 181/365 = 0.05077917808219178`.
The unchanged 1Y quote gives `0.22² = 0.0484`. Both original strict
absolute tolerances of `1e-12` and the exact zero case remain in force.

The [integration controls](../../../../finstack-quant/scenarios/tests/shocks/bucket_filtering_test.rs)
separately elect [the models diagnostic](../models-analytic/surface-arbitrage-diagnostics.md#accepted-decision-for-checked-surface-arbitrage-diagnostics-and-coverage)
on a delivered unshifted Black strike grid under deterministic
proportional carry. With forwards 100 and 110 and zero absolute
variance threshold, four common-domain union probes include one
calendar breach of `0.02` at `K/F=10/11`. A second case uses forwards
64 and 128. Each of three fixed strikes shows a 75% drop, while both
matched ratios (1 and 2) preserve variance exactly at 0.015625 and
0.0625. Only the explicit fixed-strike heuristic flags that grid.
Additional controls cover
ACT/360, resolved duplicates, invalid filters paired with an empty
axis, intentional zero, overflow and underflow rollback, displaced
Black replay and a production FX-delta smile sampled onto a same-ID
strike grid. Doubling the three 9% strike quotes preserves the original
9% ATM delta quote and its construction inputs after restoration. The [Python](../../../../finstack-quant-py/tests/test_scenarios_engine_parity.py)
and [WASM](../../../../finstack-quant-wasm/tests/facade/scenarios.test.mjs)
tests select one normal tenor quote on a total-variance grid and
check the delivered quotes, cell evidence and wrong-axis rejection.
The [Criterion scenarios](../../../../finstack-quant/scenarios/benches/scenarios.rs)
check all selected SPX and credit volatilities against fixed decimal
products before timing the parallel and filtered cases.

## Observed choice and rationale at the audit revision

Observed choice: shock stored volatility quotes by a relative percentage while retaining the original surface and quote metadata. Parallel and unfiltered bucket operations deliberately share the same core kernel. The adapter previews the same operation it will execute, rejects nonpositive grid volatility, and records calendar-total-variance warnings without repairing the surface.

## Historical domain, ordering and controls

1. Look up the exact `VolSurface`. A finite percentage is required. Emit a large-negative-shock warning when `pct<=-50`, regardless of whether the filters eventually select a cell.
2. Convert requested tenor strings from scenario as-of using Act365F, the context calendar, and `Unadjusted`. Snap each time to its nearest surface expiry only if the distance is at most `max(0.02,0.02*grid_expiry)` years; otherwise error. The second axis is passed through as `strikes`, even for a surface whose axis represents another coordinate such as rate tenor.
3. Core bucket matching uses `1e-9*max(1,abs(grid_coordinate))` tolerance for expiry and secondary-axis coordinates. `None` selects all; an empty list selects none. Unmatched finite strikes do not interpolate or snap and can produce a no-op with no no-match warning.
4. For selected cells, preview `vol'=max(vol*(1+pct/100),0)` through the core kernel. Overflow/nonfinite input errors. Re-evaluate every native grid cell through the model's surface resolver.
5. Reject any grid volatility `<=0`, including preexisting zero values outside the targeted bucket. For each second-axis coordinate, scan increasing expiries and warn if `vol²*expiry` decreases by more than absolute `1e-8`. Invalid expiry order produces a calendar warning. A successful preview emits the matching `MarketBump::VolBucketPct`; later execution uses the same kernel.

Thus a shock of -100% that hits a positive node becomes zero in the core preview and is rejected by the scenario adapter; a shock with empty/unmatched filters can leave the surface unchanged and still count as an applied effect.

At the later review the kernel already admitted intentional zero and
resolved both axes exactly. The scenario still prechecked other same-ID
source kinds, previewed a separate candidate, and performed a fixed-strike
comparison.

Historical behaviour (scenarios audit 2026-12-06 M7, owner decision D2): the
calendar check lives in core as `VolSurface::calendar_violations()`, a
fixed-grid heuristic comparing `σ²·t` at adjacent stored expiries of each
strike column of an unshifted strike surface (Black or normal); tenor-axis
and shifted Black surfaces have no fixed-strike calendar condition and are
not checked. After every surface shock the scenario adapter maps each violation on
the shocked surface to one `VolSurfaceCalendarArbitrage` warning and still
applies the shock. Exactly -100% is accepted and sets the selected vols to
zero (which falls in total variance after any positive earlier expiry and is
reported as such); below -100% is rejected at validation. Downstream Black
pricers at σ = 0 price at intrinsic forward value.

## Historical limitations and alternatives

The calendar diagnostic is a fixed-grid squared-quote-time check. It does not inspect butterfly convexity, density, forward/strike normalization, moneyness movement, displaced-Black shift changes, or cross-model arbitrage. A `VolSurface` can carry normal, lognormal or shifted quote conventions; the same diagnostic code does not establish a universal no-arbitrage theorem for all of them. No interpolation repair, recalibration of SVI/SABR, or dynamic smile response occurs.

Alternatives are absolute vol-point moves, log-vol moves, calibrated parameter shocks or explicit no-arbitrage projection. They preserve different quantities and can change stress severity. The observed tolerance and -50% threshold are implementation controls, not market-calibrated evidence.

## Evidence at the original audit revision

Owning source: [adapters/vol.rs](../../../../finstack-quant/scenarios/src/adapters/vol.rs); shared [volatility grids/shocks](../core-market/volatility-grids-and-shocks.md). Inspected unit tests compare parallel and unfiltered bucket shocks bit-for-bit, reject zeroing parallel/bucket shocks, flag a post-bump calendar variance decrease, and check invalid expiry order. [Bucket tests](../../../../finstack-quant/scenarios/tests/shocks/bucket_filtering_test.rs) locate snap/filter and preview/execution consistency checks. These are algorithmic invariants, not independent smile-arbitrage certification.

## Relationship to the accepted exact sigma-shock boundary

[CORE-MARKET-14](../core-market/volatility-grids-and-shocks.md#accepted-decision-explicit-annual-volatility-sources-and-exact-grid-shocks)
owns the native sigma source and checked replacement kernel. This
scenario selects relative-percent input and uses the source's
exact stored-coordinate and nonnegative-sigma contract. Actual
pricing methods own their zero-limit and dated pricing support.

## Follow-up tracking

Closed on 2027-01-01 after [scoped verification](README.md#verification-results)
and independent review against the reconciliation baseline. The
[register](../FOLLOW_UPS.md#scenarios) retains product dependencies.
