# SCENARIOS-006: Tenor matching and linear shock-curve node delivery

- Decision status: **Accepted 2026-11-15 — complete exact tenor matching and checked simultaneous node delivery package; evaluated delivery (items 3 and 4, the inverse solve of item 5, item 6's per-row delivery residuals and item 2's rejection of extrapolated evaluated delivery) superseded by the owner decision of 2026-12-20 ([amendment](#amendment-2026-12-20-linear-shock-curve)).**
- Implementation status: **Evaluated delivery reconciled to the 2026-12-20 amendment** (`resolve_bump_targets` in [adapters/curves.rs](../../../../finstack-quant/scenarios/src/adapters/curves.rs)); exact coordinate resolution (item 1) and the exact-mode items remain observed, with reconciliation pending.
- Validation status: **Independent date mapping, exact-width geometry and simultaneous linear and log-linear delivery calculations verified.** Production execution, conditioning and host qualification remain pending.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Amendment 2026-12-20: linear shock curve

Owner decision, 2026-12-20: "use the linear shock curve". Evaluated
(`TenorMatchMode::Interpolate`) node requests no longer ask the curve to move
by a given amount at each requested tenor; they define a shock curve, and the
curve's own pillars carry it. Steepeners, flatteners, twists and named-tenor
template shapes must apply as written on calibrated curves whose pillars sit
a few days off the tenor grid. The inverse solve could deliver such requests
only by moving a pillar by thousands of basis points, and the
target-centred triangles of item 3 notch back to zero at off-grid pillars.
This supersedes items 3 and 4, the inverse solve and identification gate of
item 5, item 6's per-row delivery residuals for evaluated requests, and item
2's rejection of extrapolated evaluated delivery. Exact mode (item 2's exact
branch) and item 1's coordinate resolution stand.

1. **Shock curve.** Sort the resolved requests by curve time. The shock at
   time `t` is linear in time between adjacent requested tenors,
   `s(t) = s₁ + (s₂ − s₁)(t − t₁)/(t₂ − t₁)` for `t₁ ≤ t ≤ t₂`, and flat
   beyond the first and the last requested tenor. A single request is a
   parallel shift.
2. **Every pillar moves by the shock curve.** Each eligible native pillar at
   time `tᵢ` moves by `s(tᵢ)` in the coordinate its kind already shocks:
   continuous zero rate for discount and projection factors (one native
   key-rate triangle per pillar, so the zero-rate shift between pillars is
   the chord of the pillar shifts), annual CPI growth for inflation, par
   spread quotes replayed to par for CDS, relative level for commodity
   prices and absolute points for the volatility index. A pillar exactly at
   a requested tenor moves by that request's size. Pillars whose shock is
   exactly zero are not sent.
3. **Eligible pillars.** Every native knot for rate factors (the origin knot
   carries the first request's size, so the zero-rate shift does not taper
   in front of the first pillar), commodity and volatility-index levels
   (spot included). Positive pillars only for CPI (the base CPI is fixed)
   and par-CDS (quotes have positive maturities).
4. **No inverse, no gate.** No requested tenor is a delivery target: where
   the shock curve has a kink strictly between two pillars, the curve
   between them follows its own interpolation of the moved pillars and an
   off-pillar requested tenor need not move by exactly its size. Nothing is
   rejected for its shape.
5. **Range and collisions.** A requested tenor outside the eligible pillar
   span emits `TenorExtrapolated` naming the tenor: pillars beyond it take
   its size flat, and the change at the tenor itself depends on the curve's
   extrapolation. Requests resolving to the same time with equal sizes are
   one request; with different sizes they are a validation error.

Independent checks on an ACT/365F curve from 2025-01-15 with pillars at 0,
34, 92, 372, 736, 1826 and 3656 days (2Y, 5Y, 10Y and 30Y fall at 730, 1826,
3652 and 10957 days): the bull steepener 2Y −50 / 10Y −10 moves the
736-day pillar by −50 + 40·6/2922 = −49.9179 bp, the 1826-day pillar by
−50 + 40·1096/2922 = −34.9966 bp and the 3656-day pillar by −10 bp; the
gfc_2008 rate nodes move the 3656-day pillar by 50 + 25·4/7305 = 50.0137 bp
and warn for 30Y.

## Accepted decision for exact scenario coordinates and checked node delivery

1. **Resolve exact source coordinates.** Admit an actual date, a positive
   tenor with an explicit origin and roll convention, or a native numeric
   coordinate where supported by the source. Resolve the tenor to its actual
   date and map once on the retained source clock. Use the selected view's
   reference-coordinate difference for rate factors and original source
   time for CPI and level curves. Reject repeated resolved coordinates,
   including collisions of distinct dates. Retire approximate-year
   fallback, epsilon snapping and the `0Y` pseudo-tenor.
   [Accepted tenor arithmetic](../core-conventions/007-tenor-date-arithmetic.md#accepted-decision-tenor-and-date-arithmetic-conventions) ·
   [ACT/365F definition](https://strata.opengamma.io/apidocs/com/opengamma/strata/basics/date/DayCounts.html#ACT_365F).

2. **Require an explicit delivery choice.** Exact mode selects one eligible
   original source pillar per request and applies the owner's direct
   parameter shock. Evaluated delivery selects coordinates within the
   original pillar span. Reject endpoint substitution and extrapolated
   delivery (evaluated delivery superseded by the [amendment](#amendment-2026-12-20-linear-shock-curve)). An actual origin pillar may be eligible for a native price or
   volatility-index level. CPI's pinned origin and the evaluated zero rate
   at the rate-factor conditioning reference are ineligible targets.
   [Accepted direct rate and CPI parameters](05-direct-rate-shocks.md#accepted-decision-for-typed-direct-rate-and-cpi-parameter-shocks) ·
   [Accepted level pillars](../core-market/price-curves.md#accepted-decision-explicit-level-pillars-and-parameter-shocks).

3. **Deliver evaluated rate-factor zero moves directly.** *(Superseded by the [amendment](#amendment-2026-12-20-linear-shock-curve).)* For discount
   and projection factors, center an exact triangular adjustment on each
   resolved target. Select its neighbors from the ordered union of native
   source knots and target coordinates. Each shape has unit weight at its
   center and zero weight at all other requested centers. Apply the moves
   together through the complete factor evaluator, preserving its prior
   shapes and original source grid. No inverse solve is needed.
   [Accepted exact rate geometry](../core-market/rate-shocks.md#accepted-decision-explicit-zero-rate-shocks-and-dated-conditioning).

4. **Elect adjustable pillars explicitly for the inverse.** *(Superseded by the [amendment](#amendment-2026-12-20-linear-shock-curve).)* For evaluated
   CPI use original-anchor annual growth plus the requested rate change.
   For commodity use the pre-action level scaled by the requested relative
   change. For the volatility index use the pre-action level plus absolute
   index points. Supply an ordered set of distinct original pillars with
   the same count as target rows. Hold other pillars fixed. Adjust CPI
   annual-growth parameters or native commodity and volatility-index
   levels. Preserve the source's anchor where applicable, grid,
   interpolation, tails and valid domain.
   [Accepted CPI parameter shocks](../core-market/inflation-projection.md#accepted-decision-explicit-cpi-levels-and-anchored-annual-parameter-shocks) ·
   [Hazard and CDS record 007](07-hazard-quote-shocks.md).

5. **Use a bounded joint solve with a required local identification gate.** *(Superseded by the [amendment](#amendment-2026-12-20-linear-shock-curve).)*
   Start at zero pillar changes. Use the accepted fallible
   Levenberg–Marquardt solver with explicit parameter scales, residual
   tolerance, step tolerance and work limit. Divide each signed residual
   by its own finite positive tolerance in native target units. Build one
   checked candidate per trial and evaluate all rows on it. At the
   returned candidate require resolved full local rank of the undamped
   scaled Jacobian under an explicit relative cutoff. A validated
   all-zero request may return the unchanged evaluator directly.
   [Accepted solver](../core-numerics/levenberg-marquardt.md#accepted-decision-checked-damped-least-squares-and-outcomes) ·
   [Accepted conditioning arithmetic](../calibration-framework/15-sensitivity-diagnostics.md#accepted-decision-for-calibration-sensitivities-and-conditioning).

6. **Re-evaluate every row on the exact post-action evaluator.** *(Per-row delivery residuals for evaluated requests superseded by the [amendment](#amendment-2026-12-20-linear-shock-curve).)* Include
   exact-pillar and zero-move rows in a mixed request. Require each signed
   native residual to pass its own tolerance. Preserve requested and
   realized moves, selected pillars, controls and actual work. Later
   authored actions may move the same levels again. Publish only through
   the accepted scenario transaction and retain the per-action evidence
   under the reporting owner.
   [Accepted scenario execution](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution) ·
   [Reporting record 017](17-reports-and-replay.md).

## Independent calculation checks

- A one-year tenor from 2024-01-01 maps to `366/365` under ACT/365F.
  A represented point one ULP from the left of a three-ULP interval
  has exact linear weights `2/3` and `1/3`.
- A linear midpoint increment of `1` admits endpoint moves `(2,0)`,
  `(1,1)` and `(0,2)`. Simultaneous increments `1` at the quarter
  point and `2` at the three-quarter point give `(.5,2.5)`.
- With log-linear pillars `1` and `4`, the midpoint is `2`.
  Fixing the right pillar and setting the left to `2.25` gives midpoint
  `3`. Fixing the left and setting the right to `9` also gives `3`.

## Observed choice and rationale at the audit revision

At the audit revision a request between native pillars specified the desired
move of the curve's evaluated economic quantity at that requested time; the
adapter started from a linear split and solved against the live interpolator.
That choice is replaced by the [shock curve](#amendment-2026-12-20-linear-shock-curve).

## Ordered algorithm and equations

As implemented after the 2026-12-20 amendment:

1. Convert tenor to contextual years from the curve's own base date, no calendar, `Unadjusted`, in the curve's day count (a tenor-quoted hazard curve uses its quoting rule). Also compute `Tenor::to_years_approx()` as an alias. Literal `0Y` is time zero.
2. `Exact` selects the first pillar within absolute `1e-6` of the contextual time, otherwise of the alias, otherwise errors; each request bumps its pillar by its size.
3. `Interpolate` uses the contextual time unless only the alias exactly matches a pillar. Requests within `1e-12` of an earlier request's time must have the same size (one request) or the action fails.
4. The requests, sorted by time, define `s(t)`: linear in time between adjacent requests, flat outside. Each eligible pillar `tᵢ` (all knots for discount, forward, commodity and volatility index; `tᵢ > 0` for inflation and par-CDS) gets `s(tᵢ)`; exact zeros are dropped. A request outside the eligible span emits `TenorExtrapolated`.
5. Discount, forward and inflation pillars become native triangular key-rate bumps centred on each pillar with its neighbouring pillars as wings (open first and last wings); par-CDS pillars become `QuoteBump::TenorsBp` replayed to par; commodity levels are multiplied by `1 + s/100` and volatility-index levels raised by `s` points, then rebuilt on the original grid.

## Approximation boundaries, failure and alternatives

Off-pillar requested tenors are shape points, not delivery targets. Where the shock curve kinks strictly between two pillars, the delivered move at that tenor follows the pillar chord (rate factors) or the native interpolation of the moved levels. Par-CDS pillar quotes move by the shock curve and the hazard curve is re-solved to par, so hazard intensities between quote pillars follow the recalibration. A request beyond the pillar span moves no pillar by its own size unless it is the nearest request; its own change depends on extrapolation. The rejected alternatives are the audit-era inverse solve (amplification blow-ups on off-grid pillars) and target-centred triangles from item 3 (notches to zero at off-grid pillars between requests).

## Evidence

Owning source: [adapters/curves.rs](../../../../finstack-quant/scenarios/src/adapters/curves.rs). Inline tests (`adapters/tests/curves.rs`) pin, on the off-grid ACT/365F curve, every pillar's key-rate size and realized zero-rate change for a bull steepener, a bear steepener, a twist, a front-zero steepener and the covid_2020 and gfc_2008 rate nodes, plus par-CDS quote pillars and the same-time collision rule. [Senior regression](../../../../finstack-quant/scenarios/tests/scenarios/senior_review_market_regressions.rs) requests +1 at 2Y and +2 at 4Y on linear, log-linear and cubic-Hermite volatility-index curves and checks the pillar levels 21, 21, 21.5 and 22. These are deterministic delivery checks, not economic-risk validation.

## Relationship to the accepted inflation parameter boundary

[CORE-MARKET-10](../core-market/inflation-projection.md#accepted-decision-explicit-cpi-levels-and-anchored-annual-parameter-shocks)
owns direct annual-growth parameter changes on original positive CPI pillars.
This record owns the separately elected evaluated delivery and its final
residual gates.

## Follow-up tracking

Implementation reconciliation and validation work are tracked in the
[scope follow-ups](../FOLLOW_UPS.md#scenarios).
