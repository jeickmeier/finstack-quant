# MODELS-MONTE-CARLO-28: Captured-path diagnostics and public process/scheme dispatch

- Decision status: **Accepted — full package on 2026-11-11**.
- Capture amendment, 2026-12-12. The shared pricing contract covers physical legs, typed product cashflows and bounded full export in Rust, Python and WASM.
- Implementation status: Checked raw dispatch and replay are implemented alongside [pricing capture](../../../PRICING_CAPTURE.md).
- Validation status: Selected native and cross-host tests passed. Broader product qualification remains separate.
- Audit date: 2026-11-05. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope and coverage: [slice inventory](README.md), [file ledger](coverage.json).

## Accepted decision for checked path capture and raw simulation

1. **Keep capture explicit and separate from inference.** Select
   off, all, or a fixed count with an explicit capture seed on
   a capture-capable pricing route. The population is the
   entire declared fixed run, with zero-based physical trajectory
   IDs. Unpaired Philox uses its pricing group IDs. A paired
   run with `G` groups has `N=2G` trajectories. Group `g` owns
   primary ID `2g` and reflected ID `2g+1`. A sample may contain
   just one leg of a pair. Record both its group and partner ID.
   Sobol uses replicate-major IDs `r*M+j` for `R*M` physical
   points, preserving each replicate and point index. Observe
   the actual owner grid, draw schedule and payoff decisions in
   the base valuation. A separate simulation with the same seed
   cannot substitute for those observations. Price and uncertainty
   use the owning full-run observations.
   Remove generic width stopping and any subset-based stopping
   or convergence inference.
   [Accepted engine](01-engine-and-estimation.md#accepted-decision-for-checked-monte-carlo-execution-and-estimation),
   [accepted Sobol pricing](03-randomized-qmc.md#accepted-decision-for-whole-path-sobol-pricing-and-replicate-diagnostics).

2. **Retain exactly the selected count.** For population `N`,
   fixed-size capture admits `1 <= k <= min(N,100000)`.
   An in-memory all-path result requires `N <= 100000`.
   Streaming an all-path result permits the full population
   admitted by its pricing owner. For a sample, rank IDs before simulation by the
   existing integer score and then by ID. Use unsigned 64-bit
   wrapping arithmetic and logical shifts. With
   `m=0x9e3779b97f4a7c15`, start with
   `h=((id*m) xor capture_seed)*m`. In order, XOR with
   `h>>16`, multiply by `0x85ebca6b`, XOR with `h>>13`,
   multiply by `0xc2b2ae35`, and XOR with `h>>16`.
   Retain the lowest `k` keys with storage bounded by `k`.
   Return paths in ascending ID order. Keep capture and pricing
   seed roles independent. Do not consume simulation draws for
   selection. Completeness follows validated membership and
   count, including a fixed-size request with `k=N`. The
   pinned ranking selects a deterministic diagnostic subset.
   It gives no probability-sampling or risk-coverage guarantee.

3. **Bound actual retained diagnostic storage.** Preflight
   fixed shapes, selection state and layout before draws.
   Limit capture-owned retained storage to 512,000,000 bytes,
   the byte equivalent of the existing 64-million binary64
   storage budget. Charge the actual path and node records,
   indices, coordinate buffers and diagnostic capacities,
   including snapshot and cashflow payloads. Count shared
   storage once and check temporary layouts separately.
   Use checked size arithmetic and fallible reservations.
   Account for variable emissions before retaining them.
   An invalid capture request fails admission. A diagnostic
   failure during a valid run is reported separately from
   the price, with no incomplete dataset published.

   For full export, install a synchronous chunk consumer around
   the pricing call and select all paths. Bound live export storage,
   including worker and merge buffers and each individual record.
   Deliver complete paths in ascending original ID order. Preserve
   the population size, selection and global start of each chunk.
   Return the delivered count separately from in-memory data.
   An export succeeds only after both pricing and delivery succeed
   and the count matches the request. Consumers must discard staged
   chunks if either fails. Never shrink the population, change
   pricing chunk boundaries or rerun pricing to fill an export.

4. **Use one event loop and complete-only settlement.** Use
   the same draws, actual knots, path and payoff resets,
   callbacks, cash-emission lifetime, errors and reduction
   with capture on or off. Read terminal settlement once per
   complete trajectory and save the same checked discounted
   Money PV used for pricing. Optional payoff or state
   snapshots are read-only diagnostic projections with an
   explicit meaning and units. Availability can begin after
   an observation or at completion. Distinguish absent
   diagnostics, literal zero and diagnostic computation
   failure. Do not call final payoff evaluation at origin
   or at an incomplete node to produce a snapshot. Keep
   capture state and errors outside payoff-owned state. Preserve
   exercise, barrier and redemption events at their model times
   where defined. A sampled bridge hit may precede its receiving
   grid time. Keep LSMC training diagnostics separate from the
   held-out paths. For a control variate, retain the target and
   control PV from the same pricing leg.
   [Accepted terminal and Asian payoff](17-vanilla-and-asian.md#accepted-decision-for-checked-terminal-and-asian-payoffs),
   [accepted lookback diagnostics](19-lookback-monitoring.md#accepted-decision-for-checked-monte-carlo-lookback-extrema).

5. **Preserve timed, typed diagnostic cashflows.** Record
   the actual emitting knot, the separate owner-supplied
   payment time or date, and checked signed cash and currency
   with its component identity. Preserve emission order,
   zero cash and tied payments. Payment can be later than
   the emitting knot or the end of simulation. Treat event
   emissions as diagnostic-only, with the same post-event
   drain or discard on every path. Validate an emission
   independently of capture. Keep any economic cash
   state with the payoff. Generic capture applies no
   implicit discount, time conversion, sorting by payment,
   netting or inferred investment cash. Where a product supplies
   a typed path schedule, preserve the full schedule and its
   metadata alongside the cashflow projection. Keep mark-to-market
   in noncash diagnostics. Remove automatic periodic IRR
   and amount-only return extraction. An owner can compute
   XIRR only from its own complete qualified dated stream,
   including actual initial and terminal investment amounts.
   [Accepted return conventions](../core-conventions/017-irr.md#accepted-decision-irr-and-xirr-timing-eligibility-and-numerical-acceptance).

6. **Report descriptive retained-path statistics.** Use the
   retained complete discounted PVs for minimum, R7 lower
   quartile, median, upper quartile and maximum. Validate all
   values and use the checked core interpolation. A singleton
   returns that value for all five measures. No capture gives
   unavailable subset statistics. Label the subset population,
   actual count, currency and sampling policy. Keep the values
   in the diagnostics, without substituting them for full-run
   estimates, population risk or QMC replicate spread. The
   likelihood-ratio price distribution uses the full set of
   independent group values, including pair means. It has a
   different population from a retained physical-leg distribution.
   Chunk quartiles cannot be averaged into whole-run quartiles.
   [Accepted statistics](../core-numerics/sample-statistics.md#accepted-decision-checked-sums-moments-quantiles-and-mean-uncertainty),
   [Hyndman and Fan](../../../REFERENCES.md#hyndman-fan-1996-quantiles).

7. **Use the accepted price-result and uncertainty boundary.**
   Keep Money price, any admitted confidence bounds, estimator
   count, physical count and retained count distinct. Relative
   standard error is checked `SE/abs(mean)` at nonzero mean,
   unavailable at exact zero or when sampling uncertainty is
   unavailable. Remove the small-mean floor and infinity
   sentinel. Keep QMC spread descriptive. Same-seed runs
   across budgets can be coupled, and realized standard error
   need not decrease. Model and grid convergence remain
   separate from sampling and from capture.
   [Accepted estimation](01-engine-and-estimation.md#accepted-decision-for-checked-monte-carlo-execution-and-estimation).

8. **Select the raw model and admitted scheme explicitly.**
   Use the existing typed process request and one accepted
   scheme selection. Reuse exact GBM, dividend GBM, additive
   Brownian and multi-OU, Hull–White and Schwartz–Smith
   transitions. Use typed left-node log-Euler for local
   volatility, QE for CIR/CIR++, QE-M for Heston and the
   accepted dedicated LMM and rough-model schemes. Remove
   the generic Default switch, obsolete model Euler overrides,
   generic log-Euler/Milstein and generic fBM overrides.
   Keep checked diagonal Euler only for its own qualified
   Rust callers and standalone fBM with its own route.
   Reject incompatible combinations. Piecewise GBM, credit
   lines and other product-private paths keep their owners.
   [Accepted stepper contracts](05-generic-steppers.md#accepted-decision-for-checked-coordinatewise-euler-and-exact-gaussian-steps),
   [accepted fractional drivers](13-fractional-noise.md#accepted-decision-for-checked-fractional-noise-and-volterra-drivers).

9. **Return the owner-declared coordinates on exact knots.**
   Raw `simulate_paths` returns trajectory rows in
   `[path][knot][coordinate]` order, including origin,
   with no payoff, price or discount. Use exact stored
   receiving knots, never `t+dt` reconstruction. Admit
   the canonical origin-only grid when the model allows
   it, validate the full request and consume no draws.
   Keep each model's initial state in one canonical source
   and distinguish reported coordinates from innovation
   layout and named observables. CIR++ takes the unshifted
   initial factor and publishes checked signed shifted rate.
   Heston and rough Heston take spot with the model's
   initial variance. LMM takes its initial forwards once.
   Hull–White reports short rate. Schwartz–Smith and
   Cheyette expose their respective `x,y` states.
   [Accepted time grid](../core-numerics/time-grids.md#accepted-decision-checked-simulation-grids-and-exact-event-knots),
   [accepted CIR++ projection](08-cir-qe.md#accepted-decision-for-checked-cir-and-cir-quadratic-exponential-paths).

10. **Bound and order raw execution.** Require explicit
    seed, pairing and serial or native parallel execution.
    Current WASM rejects parallel. Use 1 through 100,000
    base groups, with one trajectory or the adjacent
    primary/reflected pair per group. Check
    `(physical_paths*dim+3)*stored_knots <= 64000000`
    for flat output and shared grid storage. Check actual
    preparation, scratch, draw and byte bounds separately,
    including the actual host transport where applicable.
    Apply the declared correlation law once in its
    innovation order, with strict admission and checked
    state at each knot. Return errors in canonical group,
    leg and operation/node order. Publish no partial
    result. Same-target replay follows the accepted
    profile and execution conditions.
    [Accepted Philox](02-random-streams.md#accepted-decision-for-checked-philox-streams-and-seed-derivation).

11. **Bind and validate replay provenance.** Built-in runs
    retain canonical effective model inputs and grid,
    scheme, state and draw layouts, correlation owner,
    seed/profile, execution, pairing and actual counts.
    Captured results also record the price/settlement basis,
    capture policy and physical IDs. Generic Rust inputs
    whose full identity cannot be recorded have explicitly
    unavailable replay provenance. A seed and descriptive
    parameter map alone cannot certify replay. Restore
    through checked Rust state. Validate exact shapes,
    finite domain-valid coordinates, canonical labels,
    order, count relations, capture membership and pricing
    currency and uncertainty consistency before returning
    results. Preserve exact host seeds and reject malformed
    or obsolete wire state.

12. **Reconcile actual callers and qualify the contracts.**
    Rust owns simulation, pricing, path selection and event
    decisions. Python and WASM expose the same request and
    result data and may consume ordered export chunks.
    Keep standalone simulation available independently.
    Use a single capture contract across the registry and direct
    pricers, with each product responsible for the meaning of
    its factors, events, monetary outcomes and schedules.
    Verify exact selection, resource
    boundaries, diagnostic transparency and failure
    behavior, timed export, seed and shape restoration,
    exact knots, model admission, origin-only execution
    and native/host parity. Qualify model transition moments
    and product convergence on independent references.

## Implementation reconciliation, 2026-12-30

Raw simulation requires explicit scheme, pairing and execution controls.
The admitted request travels with the returned paths. Restoration rebuilds
the admitted layout without drawing, checks counts, labels, exact times,
initial projections and state domains, and rejects unsupported combinations.
It does not rerun the simulated trajectories or establish authenticity.
Pricing capture retains the exact settlement amount and currency, numeric
PV and projections, physical membership and the original execution grid.
The outcomes table projects settlement to binary64. The direct GBM
European and Asian and Heston QE-M European routes retain typed market
and contract inputs alongside the reported grid, seed, currency and
sampling design. Checked restoration reconciles the model, labels,
opening coordinates and discount with any retained dataset. Callback
contracts outside those routes carry the explicit `unavailable` tag.

The Rust tests `gbm_exact_paths_match_independent_reflected_box_muller_draws`,
`restored_paths_require_admitted_replay_layout_and_coordinates`,
`workload_is_bounded_before_allocation` and
`streamed_all_preserves_each_antithetic_leg_above_the_retained_limit`
passed. They cover independently tabulated GBM paths, malformed replay,
allocation admission and bounded full export. The native pricing tests
`gbm_capture_reconciles_each_settlement_before_export_and_on_restore`,
`captured_heston_retains_both_coordinates_and_correlation`,
`explicit_asian_schedule_keeps_history_ties_and_non_fixing_grid_nodes` and
`capture_preserves_coupon_memory_payment_dates_and_stops_at_call` also
passed. They exercise the distinct direct contracts and an event-driven
payoff with dated cashflows. Pricing equivalence remains
a per-product qualification, including the treatment of dated cashflows.

The [Python parity suite](../../../../finstack-quant-py/tests/test_models_wasm_parity.py)
and [WASM facade suite](../../../../finstack-quant-wasm/tests/facade/models_parity.test.mjs)
passed the selected raw simulation, GBM capture and inventory checks.
The seven raw cases cover GBM, local volatility, Hull–White, multi-asset
GBM, CIR++, Heston and rough Bergomi. Each checks the explicit replay
request alongside the simulated output. The capture case includes the
actual grid and currency-bearing settlement. These checks establish
agreement on those inputs and leave other model and payoff combinations
to their respective qualification suites.

The observations below describe the audited source revision.

## Capture and standalone simulation

The [shared contract](../../../../finstack-quant/models/src/capture/mod.rs)
separates retained paths, streamed path count, lattice data and a
diagnostic failure. The [event loop](../../../../finstack-quant/models/src/monte_carlo/engine/simulation.rs)
owns settlement timing. [DistributionSummary](../../../../finstack-quant/models/src/capture/distribution.rs)
identifies the population used for the five-number summary.
The [raw dispatcher](../../../../finstack-quant/models/src/monte_carlo/simulate/runner.rs)
returns the requested process states independently of any contract.
Its process and scheme admission rules remain independent of the
capture policy. A complete export means every physical path on the
owner's reported grid. It cannot add states the model never evaluated.

Each pricing scope owns its observations and any synchronous export.
A nested independent valuation cannot deliver to the caller's consumer.
When exercise settles the price before simulation, retain the aggregate
decision and count zero physical pricing legs. For randomized Sobol the
replicate identifies the estimator group. Record each point's identity
within that replicate. Keep contractual observations separate from a
finer simulation grid when the product uses both. Preserve the actual
discount applied to each payment, including payments between model knots.
Validate datasets on serialization and restoration, and reconcile known
population counts with the enclosing result.

## Independent review evidence

| Example | Expected outcome under the accepted contract |
| --- | --- |
| Ten paths, capture count three, capture seed 17 | Pinned ranking retains sorted IDs `[2,3,5]`. With pairing these belong to groups `[1,1,2]`. |
| One million paths, requested capture count 100,000, capture seed 42 | The pinned ranking retains exactly 100,000, subject to retained bytes. |
| 50,001 paired groups, all paths | There are 100,002 physical legs. Stream every ID from 0 through 100,001. The in-memory all-path budget is insufficient. |
| Full PVs `[0,10,20,30,40]`, captured PVs `[10,40]` | Price mean remains `20`. Subset min, Q25, median, Q75 and max are `10,17.5,25,32.5,40`. |
| Adjacent knots `0.2,0.9` | Publishing the stored receiving knot gives `0.9`. Reconstructing it as `t+(next-t)` gives `0.8999999999999999`. |
| 100,000 antithetic base groups, two coordinates, 159 stored knots | Raw output has 200,000 trajectories and uses `63,600,477` values under the storage check. With 160 knots it uses `64,000,480` and fails. |
| Investment example `-100` on 2025-01-01, then `+75` interest and `+46` principal on 2027-01-01 | Preserve both timed receipts. A qualified owner would find a 10% ACT/365F XIRR. Flattened periodic amounts yield 15% per synthetic period, so generic capture supplies no IRR. |

Existing source tests cover path selection, subset quantiles,
model steps and serialization. Independent examples check the
chosen diagnostic meanings and resource boundaries. Runtime,
host and financial qualification remain pending.
