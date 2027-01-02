# SCENARIOS-013: Time-roll dates, fixing materialization and hazard replay

- Decision status: **Accepted 2026-11-15 — complete date admission, fixing treatment, market conditioning and explicit horizon replay package.**
- Implementation status: **Explicit scenario roll and hazard replay implemented.** Qualification of the linked product dependencies is in progress.
- Validation status: **Independent date, fixing eligibility, factor ratio and local survival examples verified.** Rust roll, replay and restoration checks passed with the restored product APIs. The host checks exercise elections and date admission. Product reset discovery and held-clock eligibility remain open.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Accepted decision for checked scenario time rolls and horizon replay

1. **Resolve one explicit target date.** Accept the exact target civil
   date or a positive calendar tenor with an explicit business-day
   convention and a qualified calendar for adjusted dates. Compute the raw
   calendar endpoint once, then adjust it once. Report the actual elapsed
   calendar days. Retire scenario-level approximation and implicit
   weekends-only/calendar adjustment defaults.
   [Tenor and date arithmetic](../core-conventions/007-tenor-date-arithmetic.md#accepted-decision-tenor-and-date-arithmetic-conventions) ·
   [Calendar adjustments](../core-conventions/006-business-day-adjustments.md#accepted-decision-rolling-and-joint-calendar-conventions).

2. **Make identity and continuation explicit.** Reject a resolved target
   before the opening date. An equal target with preserved information is
   an admitted identity with zero elapsed days and empty carry evidence.
   Horizon requoting requires a later date. Same-day factual or
   hypothetical information changes use their fixing owners. Require an
   explicit continuation choice and admit one roll per scenario. A
   roll with `apply_shocks=false` is the sole operation and ends after
   any elected carry.
   [Scenario specification](01-specification-and-composition.md#accepted-decision-for-checked-scenario-specifications-and-ordered-composition).

3. **Elect fixing treatment over exact observation keys.** Preserve the
   selected factual snapshot, cutoff and prior hypothetical records, or
   expressly elect qualified raw projection realization from the frozen
   pre-roll market. Determine required keys under the active product
   information rules. Discover dependencies independently of full
   payoff schedules. A qualified empty set is valid. Failed or unsupported
   required discovery and missing required published data fail. Admit the
   complete batch before qualified exact-observation precedence. Retain
   the full paired information and hypothetical provenance for downstream
   pricing, later rolls and restoration.
   [Fixing materialization](../cashflows/16-fixing-materialization.md#accepted-decision-qualified-hypothetical-fixing-materialization) ·
   [Fixing knowledge](../conventions/0045-financial-clocks-and-date-boundaries.md#accepted-amendment-volatility-clocks-and-fixing-eligibility).

4. **Condition the original curve evaluators at the same target date.**
   Preserve full original evaluators, clocks and tails. Condition discount
   and projection factors as `C(T)/C(v)` on the original source
   coordinates. For hazard use conditional survival from local integrated
   intensity on the original source clock, including when absolute
   survival has underflowed. Rebind affected credit-index dependencies
   canonically to the admitted dated sources.
   [Market context lifecycle](../core-market/context-lifecycle.md#accepted-decision-typed-targets-and-atomic-context-lifecycle) ·
   [Hazard conditioning](../core-market/hazard-survival.md#accepted-decision-explicit-intensity-sources-and-local-probability-evaluation).

5. **Keep frozen sources and product eligibility explicit.** Retain the
   original absolute CPI, commodity and volatility-index sources with
   their clocks, along with selected observations, stored spot and scalar
   data, dividend dates, volatility axes and correlation basis. Held FX
   requires captured quotes with coverage for the applicable queries.
   Active frozen vol or history use requires product qualification.
   Exercise, settlement, rebalancing and stochastic evolution stay with
   their product owners.
   [Market context horizon and FX rules](../core-market/context-lifecycle.md#accepted-decision-typed-targets-and-atomic-context-lifecycle).

6. **Require an express horizon hazard requote.** Identify each exact
   hazard and discount dependency in an ordered, duplicate-free election.
   Qualify the original fit on its immutable source market and bind the
   horizon discount and information state independently. Requote surviving
   exact contractual maturities, report expiries and require a nonempty
   live set and complete native quote repricing. Check local integrated
   hazard at every civil date through the elected end date within explicit
   tolerance and work limits. Ordinary rolls retain conditioned intensity.
   An attached recipe or later CDS shock does not elect a refit.
   [Horizon hazard replay](../calibration-framework/22-hazard-deal-and-horizon.md#accepted-decision-for-deal-overrides-and-horizon-hazard-replay) ·
   [Scenario hazard actions](07-hazard-quote-shocks.md#accepted-decision-for-native-hazard-shocks-and-exact-cds-scenario-replay).

7. **Share preparation and publish atomically.** Direct scenarios and
   instrument-horizon analysis use the same date and fixing preparation.
   Stage the date, market, fixing provenance, fit/replay evidence and
   report together. Required failures preserve the opening scenario
   state. Record 014 owns optional carry admission and failure policy.
   Record 017 owns report and replay representation. Apply the checked
   Rust contract across Python and WASM.
   [Atomic execution](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution) ·
   [Carry record 014](14-carry-aggregation.md) ·
   [Reporting record 017](17-reports-and-replay.md).

## Accepted amendment on volatility clocks, 2027-01-01

The owner approved an explicit election on every roll. `preserve` retains
the opening calibration clocks and all quotes. Using a held quote requires
an eligible product and model. Direct dated pricing must still reject a
clock that does not match the valuation date. `constant_tenor` keeps quotes,
numeric axes, day counts and contexts unchanged, and moves surface and cube
expiry clocks anchored on the opening date to the closing date. Undated
sources and clocks anchored elsewhere retain their original coordinates.
The closing clock applies before carry, later shocks and endpoint pricing.
An invalid closing clock aborts the roll. Neither election constructs a
forward-variance surface.

### Held asset range accrual quotes

For generic theta and eligible inventory carry under `preserve`, the owner
approved holding the opening annual quote at each live fixing's opening
expiry and strike. Static replication retains the separate strike quotes
of each digital spread. The selected GBM approximation retains its
single last-fixing quote. Where applicable, the opening quanto pair uses
the same observation horizon as the asset quote. Apply those inputs over
remaining model time with the closing forwards and discount factors.
`constant_tenor` instead samples the explicitly re-anchored grid.
Product implementation and verification are deferred to the valuation
PR. The clock decision leaves the digital bandwidth and replication
law unchanged. See [asset range accrual](../valuations-fx-and-exotics/asset-range-accrual.md).

### Independent revolving credit control

The [six-month roll](../../../../finstack-quant/scenarios/tests/scenarios/horizon_theta_parity.rs)
runs from 1 January to 1 July 2024. The 65-digit Decimal calculation
used 12 quarterly ACT/360 accruals, splitting balances of USD 10, 15 and
12 million at 1 March 2024 and 1 June 2025. The USD 50 million commitment
bears 25 bp undrawn, 10 bp drawn and 5 bp on the whole commitment.
The spread is 250 bp over a 4% historical reset and later simple
projection-factor ratios on the 0, 1 and 5 year linear grid. T−2 fixing
and T+2 value dates give 4.00035560139% for Q2. USNY modified following
sets payments including final principal on 4 January 2027.
Discounting with 0.96 raised to ACT/365F time and conditioning at day 182
gives USD 11,258,424.513895489 opening and 16,051,848.14272911 closing.
The USD 5 million draw and receipts of 225,770.8333333333 and
278,700.9832192766 give carry of USD 297,895.445386231. Using the
exact binary64 curve inputs moved this by less than USD 0.000000001.
The existing USD 0.00001 budget applies separately to pricing theta,
inventory carry and the attributed hold.

### Held rate quote coordinates

[FRAMEWORK-13](../valuations-framework/carry-theta-breakeven.md#implementation-update-on-2026-12-22)
holds the opening volatility quote clock for theta and for the opening
volatility family in attribution. For a fixed-strike term optionlet,
the reset date and strike identify the same quote at both dates.
For the [cap/floor owner](../valuations-rates/05-cap-floor-pricing.md),
eligibility, observation windows and closing-date validation are deferred
to the valuation PR. The controls below record independent calculations.
They do not certify those product paths.

## Independent calculation checks

The owner approved paired [swaption floor controls](../../../../finstack-quant/scenarios/tests/scenarios/horizon_theta_parity.rs)
on the unchanged January 15 to July 15, 2026 roll. Under `preserve`,
the Black swaption can hold its one-year, 25% quote and use 184/365
years of remaining model time. Independent Black-76 valuation of the
adjusted January 18, 2027 to January 19, 2032 swap uses semiannual
30/360 fixed accruals, telescoping overnight coupons and discount
factors 0.96^(days/365). USD 502,126.7172081 falls to USD 497,914.3112934.
The original USD −4,212.405915 control, USD 1 budget and 1e−5 theta
comparison remain in force. Under `constant_tenor` the same remaining
expiry is below 0.75 years. The slot fails at closing with no contribution.
The companion grid starting at 0.25 years admits that expiry.

The [Bermudan put control](../../../../finstack-quant/scenarios/tests/scenarios/horizon_theta_parity.rs)
prices 100 units at spot and strike 100, 20% volatility, zero yield
and ACT/365F discount factors `0.96^t`. The April 1, July 1 and October 1
exercise dates and January 1, 2025 expiry fall at days (91, 182, 274, 366)
from January 1, 2024 and (90, 181, 273, 365) from January 2. Each tuple
has greatest common divisor one. The [exact lattice](../../../../finstack-quant/valuations/core/src/instruments/pricing/equity_lattice.rs)
therefore requires 366 and 365 steps for the 201-step target.
[MODELS-NUMERICAL-001](../models-numerical/equity-binomial-construction.md)
clauses 14, 15 and 22 prescribe Leisen–Reimer on both dates.

An independent 64-digit decimal calculation used binomial sums between
exercise dates. For 366 steps it inverted the strict majority by bisection
of the explicit binomial tail. For 365 it used Peizer–Pratt method 2.
The cash and share measures use the weights for d₂ and d₁ respectively.
Comparing immediate exercise with the conditional value of later
opportunities gives largest exercising up-counts (38, 84, 132, 183)
and (37, 84, 131, 182). Propagating survivor masses forward under both
measures gives each first-exercise contribution per unit as
`K D(t) P_cash(first at t) − S P_share(first at t)`.
The USD position marks are 627.1269750833961 and 626.4421185207529.
One-day theta and carry are USD −0.6848565626432162. The existing
USD 1e−5 comparison budget covers binary64 inversion, accumulation and
subtraction on this finite grid.

For a separate continuous-diffusion check, QuantLib 1.44.1
`FdBlackScholesVanillaEngine` with eight time steps per day, 3,201
spatial points and four damping steps gave USD 627.1712927050098 and
626.4923937032420. Its one-day difference was USD −0.6788990017678316,
versus −0.6789682951230134 at four steps per day and 1,601 points.
The approximately USD 0.00596 gap to the selected finite lattice
measures discretization sensitivity, separately from the numerical
comparison budget under clause 26.

- The [Black swaption control](../../../../finstack-quant/valuations/rates/src/swaption/pricing/black.rs)
  expires January 15, 2027, exactly 730 and 365 days after the two cuts.
  Both strike and tenor grids contain both coordinates. Holding the
  opening quote selects 30% with one year remaining and constant tenor
  selects 20%. A direct price on the stale date must fail in-grid.
- The [term optionlet control](../../../../finstack-quant/valuations/rates/src/cap_floor/metrics/theta.rs)
  resets December 29, 2023 for January 3 to April 3, 2024. With zero
  rates and strike the ATM Normal integral in USD is
  `10,000,000 × 91/360 × σ × sqrt(t/(2π))`.
  Offline 65-digit decimal evaluation gives 14,261.458917457173 on
  December 29, 2021 at 100 bp. One year later the held 100 bp quote
  gives 10,084.374310147326 and the one-year 80 bp quote gives
  8,067.499448117861. Held theta is −4,177.084607309847.
- In the [seasoned CMS controls](../../../../finstack-quant/valuations/rates/src/cms_swap/tests/pricer.rs),
  the 4.5% published fixing on USD 1 million with 0.25 accrual pays
  USD 11,250. The June 1, 2025 value of this July 1 payment is
  `11250 exp(−0.03 × 30/365)`, or USD 11,222.294445542836.
  Once published, neither the Hagan nor static replication route needs a
  volatility surface. The contractual 4% cap and 5% floor cases pay
  USD 10,000 and USD 12,500 respectively.

- March 31, 2025 plus two calendar months gives May 31, 61 days
  later. Modified Following on a weekends-only calendar gives May
  30, 60 days later. May 30 plus one day under the same convention
  resolves to May 30. If the selected calendar also closes that
  Friday, the same request resolves to May 29 and fails.
- A Monday observation released Tuesday at 08:00 is ineligible at
  Tuesday 07:00 and eligible at 09:00 in a snapshot with that release.
  A Tuesday observation released Wednesday remains unpublished at
  either Tuesday cutoff.
- Source factors `.97` at horizon and `.92` at payment imply
  a conditioned factor of about `.948453608247423`. At constant
  intensity 1000, absolute survival at years 1 and 1.1 underflows
  in binary64. The local conditional survival is
  `exp(−100) ≈ 3.720075976020836e−44`.

- For a European call on 100 units with spot and strike both USD 100,
  zero rates and dividends, the Black–Scholes mark in USD simplifies to
  `10000 erf(σ √(T/8))`. Independent evaluation with the standard-library
  error function gives 1403.162048013338 at two years and σ = 25%.
  After one year the held opening quote gives 994.7644966022577 and
  the one-year 20% node gives 796.5567455405798. This distinguishes the
  timing of the clock change even if both policies preserve every grid quote.

- For the [exposure path swap](../../../../finstack-quant/portfolio/src/exposure.rs),
  offline QuantLib 1.44.1 values a USD 10 million fixed payer on a flat 4%
  ACT/365F continuously compounded curve. Use unadjusted January 2, 2024
  to January 2, 2029 accruals, semiannual 4% 30/360 fixed and quarterly
  ACT/360 floating. Adjust payments Modified Following on the Federal
  Reserve calendar. Fix two joint Federal Reserve and SOFR business days
  before each period. Start the index deposit two SOFR business days later
  and adjust its three-month maturity Modified Following on SOFR. With
  zero simulated moves, discount the remaining payments at each cut.
  On December 1, 2023 floating and fixed PVs are 1808092.4179208993 and
  1788184.281178664 USD. On May 1, 2024 they are 1737919.048405641
  and 1818220.4921704968 USD. Signed exposures are 19908.136742235394
  and −80301.44376485585 USD, then zero at both post-maturity cuts.

## Range accrual integration with master

The owner approved updating the [two horizon cases](../../../../finstack-quant/scenarios/tests/scenarios/horizon_theta_parity.rs)
for the valuation method on `91fc5882d1`. The product example elects 1%
outer call spreads, replacing the earlier centered 1 bp spreads.
The original dates, market, 12 monthly observations, held hits, ACT/365F
clock, 8% coupon on USD 100,000 over 366 days and USD 1e−5 limits remain.

Independent lognormal integration of the two ramps on [94.05, 95] and
[105, 106.05] and the unit interval between them used
`F(t) = 100 exp((−ln(.96) − .01)t)`. The first one and six hits are known
on February 1 and July 1 respectively. An independent QuantLib European
call calculation agreed within USD 3e−11.

| USD measure | Historical centered spreads | Master outer spreads |
|---|---:|---:|
| January 1 opening | 2393.1308067453983 | 2608.375538644900 |
| February 1 at 20% | 2931.4510339042613 | 3135.362428603342 |
| February 1 at 25% | 2506.4814977985543 | 2679.137775382640 |
| February volatility P&L | −424.969536105707 | −456.2246532207022 |
| July 1 at 20% | 5482.875220564129 | 5616.910775020271 |
| Six-month carry | 3089.744413818731 | 3008.535236375371 |

## Implementation evidence, 2027-01-01

- [Specification](../../../../finstack-quant/scenarios/src/spec/types.rs)
  and [validation](../../../../finstack-quant/scenarios/src/spec/validation.rs)
  require the date mode, continuation, fixing and volatility elections, carry
  flag and ordered requotes. Exact dates bypass adjustment. Adjusted tenors
  require the registered execution calendar or explicit weekends-only mode.
- [Market conditioning](../../../../finstack-quant/scenarios/src/adapters/time_roll.rs)
  applies the selected surface and cube clock policy before pricing.
  Product eligibility for held quotes and rejection of stale inputs
  across all models remain open. The flat 20% range accrual controls
  below cannot distinguish the two clocks.
- The [portfolio scenario path](../../../../finstack-quant/portfolio/src/scenarios.rs)
  restates the opening contract before valuation and prepares simulated
  closing observations through each product owner. The
  [paired variance controls](../../../../finstack-quant/portfolio/src/tests/scenarios.rs)
  separate the hypothetical January 7–8, 2025 roll from the recorded
  January 8 close. The opening market contains a future 112 print.
  The simulated close holds January 7 spot at 111. The historical
  [attribution path](../../../../finstack-quant/portfolio/src/attribution/engine.rs)
  uses the released 112 on January 8. Both paths retain the contract's
  126 annual trading days, two returns, USD 1 million notional, 0.01
  strike variance and January 10 settlement. For a final level `s`,
  independent 65-digit Decimal evaluation of
  `1000000 × (63 × [ln²(111/110) + ln²(s/111)] − 0.01) × exp(−0.04 × 2/365)`
  gives USD −4,839.269276928502 at 111 and USD 227.153751845615 at 112.
  The owner approved the projected control and preservation of the
  historical USD 227.1537518455 reference. Both retain the absolute
  USD 1e−6 valuation and 1e−9 reconciliation limits.
- [Roll preparation](../../../../finstack-quant/scenarios/src/adapters/time_roll.rs)
  freezes FX quotes, preserves the opening information cutoff or selects
  model observations via the instrument dependency interface, and conditions
  the original market at the resolved target. The selected fixing cutoff
  and declared complete vintage travel with the
  [market state](../../../../finstack-quant/core/src/market_data/context/state_serde.rs).
  The [fixing owner](../../../../finstack-quant/cashflows/src/fixings.rs)
  selects releases between information dates. A preserved January 2 cutoff
  carried into January 3 still requires the January 3 term reset on a
  subsequent January 6 realization. A product must identify January 3
  as the projection date. The baseline term bond instead stamps
  January 2. The additional term bond projection test was withdrawn
  with its product implementation. The original direct January 2–6
  bond control and separate two-stage overnight control remain. At a continuous 3% for 90 days ACT/360 the simple
  benchmark is `expm1(0.03 × 90/360) / (90/360) = 0.030112781778135755`,
  excluding the 150 bp coupon spread.
  The default [instrument interface](../../../../finstack-quant/valuations/core/src/instruments/traits/instrument.rs)
  may still obtain observations through a payout schedule. Independent
  contractual discovery and complete coverage of raw term, overnight,
  cross-currency, CMS and financing resets remain valuation dependencies.
- Only the listed hazard curves trigger a horizon requote. The
  [dated gate](../../../../finstack-quant/calibration/src/recalibration/hazard.rs)
  checks contractual and pricing dates and every civil date through the
  inclusive elected end. [Evidence](../../../../finstack-quant/scenarios/src/report/application.rs)
  retains original and derived curve recipes, expired ordinals, live counts,
  the maximum integrated-hazard discrepancy and its first occurrence. The
  [delivery check](../../../../finstack-quant/scenarios/src/report/curves.rs)
  connects the derived curve to subsequent actions or the published market.
- [Rust controls](../../../../finstack-quant/scenarios/tests/integration/time_roll_test.rs)
  cover holiday and absolute targets, identity, local survival after
  underflow, captured FX, ordinary and elected credit conditioning, volatility
  elections and invalid closing clocks. [Python](../../../../finstack-quant-py/tests/test_scenarios_engine_parity.py)
  and [WASM](../../../../finstack-quant-wasm/tests/facade/scenarios.test.mjs)
  exercise date admission through the bound scenario API. See the
  [scoped results](README.md#verification-results) for the tested boundary.

## Product qualification deferred on 2027-01-01

The owner reserved all valuation changes for the dedicated PR. These
numerical checks identify dependencies and preserve evidence. They do
not replace existing product references.

- A March 1, 2024 caplet on USD 1 million at 5% over 92 ACT/360 days
  pays June 3. Projecting the same-day reset at 12.1858954% gives a
  discounted USD 18,125.76152905172. A published 12% gives
  USD 17,656.857451589093. Same-day publication and the corresponding
  CMS rules remain open.
- A January 1 to July 1, 2024 fixed-income index TRS holds the index
  at 100. Both the projection clock and settlement on held levels
  are deferred. On ACT/365F, independent opening and closing marks of
  USD −3,052.0390675124976 and −2,154.2998986772076 with financing
  cash of −126,393.38329531441 imply −125,495.64412647912 carry.
  Projected index yield would add USD 125,437.74790186896.
- For a range accrual with annual volatility
  `0.165 + 0.1u − 0.001(K − 100)`, independent integration of the
  digital bands and a separate 63-digit Black call calculation give
  USD 2,271.601187767039 opening and six-month carry of
  USD 2,961.5459895857975 holding the opening quote clock, versus
  USD 3,260.561664202047 at constant tenor. A future valuation
  check must distinguish these cases.

## Observed choice and rationale at the audit revision

Observed choice: horizon market evolution realizes curve forwards and projects crossed coupon observations before advancing curve origins. It is not an unchanged-curve lookup at a later valuation date. A completed roll can be followed by market shocks; `apply_shocks=false` is permitted only as the sole operation and terminates immediately after this roll.

## Historical date domain and ordered algorithm

Parse the tenor. `CalendarDays` advances actual months/years/days without adjustment. `BusinessDays` advances the tenor then uses **ModifiedFollowing**, supplying the provided calendar or `WEEKENDS_ONLY`; it does not mean counting N business days for a tenor such as `1D`. Reject any resolved negative day shift. A zero shift returns an empty carry report without fixing projection, market roll or hazard replay.

For an advancing roll:

1. Collect additional `(hazard,discount)` replay targets requested by upcoming solve-to-par ParCDS shocks. Also scan every calibrated hazard curve and read its discount curve via `provider.get_hazard_discount_curve_id(hazard)?`, validating through `curves::resolve_discount_curve_id`. Deduplicate hazard targets.
2. If an inventory is supplied, collect every instrument's canonical pre-roll cashflow schedule. Any schedule failure aborts the roll before committing state. Materialize required coupon observations crossed in `[old_date,new_date]` against the pre-roll market; existing exact-date observations retain priority. Missing/conflicting projections error. This projection is not simulated future fixings.
3. Call shared `MarketContext::roll_forward(day_shift)` on the projected market. Curve-specific clocks shift knots/base dates and realize forwards: discount curves renormalize by the starting DF, forward curves preserve future forward levels, inflation rebases CPI and price/index curves take spot from the old forward. Shared curve-roll details remain in [core market lifecycle](../core-market/context-lifecycle.md).
4. Replay each calibrated/requested hazard using its original hazard and original source market, the rolled target market and resolved discount curve, with `TimeRollReplay`. Provider failure aborts before context assignment.
5. Compute carry rows using original and rolled markets, then assign the rolled market and new as-of date. Carry-row failures are reported/excluded but do not block this final commit.

## Historical limits, controls and alternatives

The raw market roll leaves FX spot, scalar prices, observations, dividends, hierarchy and volatility surfaces/cubes with their expiry axes unchanged; only explicitly materialized coupon fixings are added beforehand. It does not model stochastic spot/vol evolution, forward variance conditioning or new realized option histories. Instruments themselves are not state-transitioned or exercised by this operation; their valuation/schedule interfaces determine lifecycle support.

The roll's construction is atomic with respect to its market/date assignment, but the overall multi-operation scenario is not. Pre-roll schedule projection is stricter than carry collection: one schedule failure aborts the whole roll, whereas one endpoint-value/cashflow failure after a constructed roll removes only that carry row. Expiring all useful curve pillars or replaying beyond supported calibration maturities may error rather than extrapolate indefinitely.

## Historical evidence and call path

Owning source: [adapters/time_roll.rs](../../../../finstack-quant/scenarios/src/adapters/time_roll.rs), [engine/runner.rs](../../../../finstack-quant/scenarios/src/engine/runner.rs). Shared projection: [fixing materialization](../cashflows/16-fixing-materialization.md). Inspected inline regression verifies failed projection leaves market/date unchanged. [Time-roll tests](../../../../finstack-quant/scenarios/tests/integration/time_roll_test.rs), [credit historical-VaR tests](../../../../finstack-quant/valuations/tests/metrics/credit_historical_var.rs) and [ParCDS replay tests](../../../../finstack-quant/scenarios/tests/scenarios/par_cds_bump.rs) locate exact-observation priority, horizon quote replay and zero-day no-replay evidence. These are replay/lifecycle invariants, not a historical market forecasting model.

The pre-amendment adapter called `condition_from(old_date, new_date)` and delegated canonical
credit-index rebinding to core. It discovered fixings via complete
cashflow schedules, applied a generic observation-date window, and inferred
replay from recipes or later CDS operations. The older rebasing and
`roll_forward(day_shift)` description is retained above as audit evidence.

After the carry rows and before committing the market, the pre-amendment adapter called core's
`roll_volatility_clocks(old_date, new_date)`. Carry therefore used the opening
volatility coordinates, and later shocks and pricing saw clocks anchored on the
new date with unchanged quotes and expiry axes. A clock that rejected the new date
aborted the roll before the market or date changed. The caller could not elect or
decline this step. The historical behavior is described in
[core market lifecycle](../core-market/context-lifecycle.md#observed-implementation-and-discrepancies).

## Relationship to the accepted frozen CPI boundary

[CORE-MARKET-10's complete accepted package](../core-market/inflation-projection.md#accepted-decision-explicit-cpi-levels-and-anchored-annual-parameter-shocks) retains absolute CPI levels
on their original source base/clock, with an independent valuation reference.
It removes CPI rebasing, interpolated new origin levels and expired-pillar
deletion; original annual-parameter shocks retain their original coordinates.
A projection cannot become a published fixing merely because the valuation
date advances. Step 3 above records the audit-era runtime. Record 10 was
accepted on **2026-11-08**; its reconciliation and qualification remain pending.

## Relationship to the accepted observation knowledge boundary

[CORE-MARKET-11's complete accepted package](../core-market/inflation-observations.md#accepted-decision-exact-monthly-fixing-snapshots-and-explicit-availability) keeps an immutable selected
fixing snapshot and knowledge cutoff K distinct from valuation date v. Moving
v alone cannot make a projection a published observation or advance actual
revision knowledge. A new cutoff/version requires explicitly supplied data;
any hypothetical projected-fixing materialization must remain labelled as such.
Reconcile availability routing and provenance with the accepted CPI source
boundary. Record 11 was accepted on **2026-11-08** with reconciliation and
qualification pending.

## Relationship to the accepted rate fixing dataset boundary

[CORE-MARKET-12's complete accepted package](../core-market/scalar-series-and-fixings.md#accepted-decision-validated-values-literal-sampling-and-qualified-exact-fixings) keeps exact observation
identity distinct from projection identity and prohibits ordinary generic bumps
of fixing histories, including no-ops. Explicit pre-roll model materialization
must retain hypothetical-dataset provenance; advancing valuation date or
inserting FIXING data is not actual publication knowledge. Reconcile strict
series sampling policies and financial eligibility without copying the monthly
CPI snapshot representation into a universal fixing store. Record 12 was
accepted on **2026-11-08**, with reconciliation and qualification pending.

## Relationship to the accepted context lifecycle boundary

[CORE-MARKET-20's accepted package](../core-market/context-lifecycle.md#accepted-decision-typed-targets-and-atomic-context-lifecycle)
replaces per-source day-offset roll with explicit target-date source conditioning
and atomic canonical composite rebinding. Retain actual frozen observation/event/
volatility clocks and knowledge cutoffs; active horizon pricing still requires
its qualified model/eligibility. Recipe presence does not authorize automatic
current-fit/replay claims; replay qualifies the actual request under accepted06.
Cloned FX can retain a live date-sensitive provider, so held-FX scenarios need
explicit qualified quote capture/coverage. Accepted record 20 does not
adopt this record's date resolution, projected fixings, replay selection, carry
rows or broader scenario financial model.

## Follow-up tracking

Implementation reconciliation and production qualification are tracked
in the [scope follow-ups](../FOLLOW_UPS.md#scenarios).
