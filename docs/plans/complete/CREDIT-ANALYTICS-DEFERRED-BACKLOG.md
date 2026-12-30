# Specialist credit analytics: implementation plan

**Status:** Implementation complete, 2026-12-29. The owner approved D1 to D9 as
recommended. Slices 1 to 5 were merged in
[pull request 278](https://github.com/jeickmeier/finstack-quant/pull/278), and slices 6
and 7 are in [pull request 281](https://github.com/jeickmeier/finstack-quant/pull/281).
The pull request's checks stand in for the final local `mise run all`. Doctests are
left to the nightly run.

**Not delivered.** Risk 3 asks for examples from public credit agreements. None could
be downloaded, so the references are worked out by hand or computed outside the
library, and no published agreement or exercise has been reproduced.

**Changed on the way.** The exercise recoveries have their own
[record 21](../../decisions/financial/models-and-valuations-credit/21-lme-recovery.md)
instead of a change to record 20.

The text below is the plan as it was carried out. Its descriptions of the code
predate the work.

**29 December 2026 · Baseline `master` at `e2e54924`**

Build the four items that were left out of the 80/20 credit work:

1. call premiums, make-whole, original issue discount (OID) and refinancing
   inside a forecast;
2. pricing grids and default interest driven by the statements;
3. recoveries across several legal entities, and liability-management
   transactions (LMEs) on that structure;
4. scorecards that can express a rating agency's methodology.

| | Today | After |
| --- | --- | --- |
| A loan with a call schedule in a model with a sweep | The model is rejected | It is prepaid at its contractual price |
| A maturity inside the forecast | A principal shortfall, unless the replacement was typed in by hand at a fixed size | Refinanced if it passes the gate, sized from what is retired |
| OID and financing fees | Not amortized in `cs.*` | Amortized, and written off when the debt is retired |
| Margin that moves with leverage | Typed in as dated steps | Follows the forecast, commitment fee included |
| Default interest on arrears | None | A margin step that ends when the arrears are cured |
| HoldCo, OpCo and guarantors | One flat ranking | Recovery by entity, guarantee and intercompany claim |
| Agency-style scorecard | Weighted formulas only | Factor groups, analyst scores and two-way matrices, from versioned data |

## What changed since the backlog was written

Much of what the backlog asked for now exists, so the plan is smaller than the
old text suggests.

| Backlog said | The code today | Effect |
| --- | --- | --- |
| Add a `MarginElection` ledger to both loan types | `LoanScheduleAdjustments.margin_steps` already takes dated steps, negative ones included, on `TermLoan` and `RevolvingCredit` | No new type. Only revolver *fee* steps are missing |
| Pricing grids wait for statement-driven covenants | `CapitalStructureCovenantsSpec` evaluates covenants at each close and applies rate increases, sweeps, cash traps, draw stops and acceleration from the next period | The grid follows the same timing |
| Metric-to-tier logic is new | `EcfStepDownSpec` already selects a tier from a metric | Same tier shape |
| A refinancing needs new instruments created mid-run | A loan dated in the future already runs in statements: zero balance before issue, then funding | The replacement is authored up front; the run only decides whether and how much to issue |
| Prepayment is one payment | Reserves, minimum cash, revolver draws, proceeds sweeps and lagged sweeps have landed | The premium must work in every rung |
| `ffo_to_debt` is missing | `fin.ffo_to_debt` and the `funds_from_operations` line item exist | No metric work in item 4 |
| *(not mentioned)* | `models::credit::allocate_recovery` pays collateral first, then deficiency claims by priority | Extend this, not a third allocator |
| *(not mentioned)* | `models::credit::analyze_exchange_offer` and `analyze_lme` cover exchange, tender, amend-and-extend and drop-down arithmetic | The entity solver supplies the recoveries they take as inputs |

Still true: the waterfall repays at par only.
`CapitalStructureSpec::validate` rejects a called loan in any prepayment, and
rejects bonds beside a prepayment rung.

### Owned by other plans

The [statements remainder](STATEMENTS-RECONCILIATION-REMAINDER.md) owns the
principal-effective date of a lagged sweep, PIK amendments, capitalized arrears
and company-perspective schedules. Slice 1 settles only the *price* of a payoff,
not the treatment of an earned PIK coupon.

## Decisions needed

| # | Question | Pick |
| --- | --- | --- |
| D1 | Which prepayments pay the call price? Credit agreements usually charge it on voluntary and refinancing prepayments, and not on cash-flow or asset-sale sweeps. | The caller states it on each prepayment: `price: at_par` or `price: call_schedule`. It is required when an elected loan has a call schedule. No default |
| D2 | How is a refinancing described? | The replacement is an ordinary debt instrument in the structure, authored in full, whose principal is a maximum. The rule names it, the debt it retires and the gate. The engine issues only what is needed, so `cs.*` references to it resolve from the first period |
| D3 | What happens when the gate fails at maturity? | Nothing is issued. The maturity stays a claim, today's shortfall warning appears and the outcome names the failed test. An early refinancing is skipped with its reason |
| D4 | How is unamortized OID handled on a part prepayment? | Write off the same share as the principal repaid, keeping the original effective rate. Amortization plus write-offs then always equals the original discount. Solving the rate again each period would restate history |
| D5 | On what does default interest accrue, and does it add to other steps? | On the whole principal, as a margin step while arrears or an elected covenant default is open. It adds to the grid margin and to any covenant rate increase. The alternative, overdue amounts only, needs a second accrual ledger |
| D6 | When does a new grid tier apply, and what if its metric is missing? | Measured at the close, delivered after a stated number of days, effective from the next interest period. A missing metric is an error, unless the grid elects its highest tier |
| D7 | Where does the entity solver live? | `models::credit`, since it needs no statements. It replaces `allocate_recovery`, which is the one-entity case. This removes a public function in Rust, Python and WASM, and moves its callers: the downside paths, the recovery chart and one notebook |
| D8 | A claim on several entities can be paid in full by more than one combination. Who pays first? | The obligors in the order the claim lists them, each up to what is still unpaid. The evidence below shows that some rule is needed: without one the answer depends on processing order |
| D9 | Do we ship the agencies' own grids? | Ship the machinery and one template of our own. Add an agency grid only after the owner confirms the right to redistribute it, pinned to its edition and date. Users can enter a grid they are licensed to use |

Approving these also approves the record changes named in each slice.

## Design

### Call premium and make-whole (slice 1)

- `valuations/fixed-income` gains one public function on `TermLoan`: the clean
  redemption price per unit of principal on a date, for a given schedule. It
  wraps `ExerciseClaims` and `clean_call_price` in `term_loan/pricing/call.rs`.
  Statements holds no premium rule of its own.
- The entry in force on the exercise date applies, as in the tree pricer. Before
  the first entry the loan cannot be called, so a `call_schedule` prepayment
  skips it and says why. An `at_par` sweep still pays it.
- For budget `B` and premium rate `p`, principal is `B / (1 + p)` rounded down
  to the payment unit, and the rest is premium. At 101, 10.10m of cash retires
  10.00m and pays 0.10m. A make-whole price is linear in principal, so a part
  payment uses the same rate.
- Requested amounts are principal. The premium becomes a use in the exact cash
  check of `waterfall/engine.rs`, a `premium` field on `PrepaymentOutcome`, and
  `cs.prepayment_premium`. It is not interest expense.
- Soft-call premiums apply to a repricing. Slice 4 supplies that trigger; an
  ordinary voluntary prepayment of a soft-call loan is at par.

### OID and fee amortization (slice 2)

- Expose the origination schedule that `build_oid_eir_schedule` already builds,
  for term loans and revolvers. Statements takes each period's share from it,
  by days when a period ends between payment dates.
- State carries the unamortized balance per instrument. A prepayment writes off
  its share (D4), and a payoff writes off the rest.
- New components: `cs.oid_amortization`, `cs.oid_write_off` and
  `cs.unamortized_oid`. All are non-cash and outside the waterfall. Extinguishment
  loss is the write-off plus the premium.
- Before coding, check that a floating loan issued before the valuation date
  builds its origination schedule from stored fixings.

### Pricing grids and default interest (slice 3)

- `CapitalStructureSpec.pricing_grids`: facilities, metric, tiers
  (`max_threshold`, `margin_delta_bp`, `commitment_fee_delta_bp`), delivery days
  and the missing-metric election. Deltas are against the authored margin.
- `CapitalStructureSpec.default_rate`: facilities, `margin_step_bp` and whether
  a covenant default also triggers it.
- `LoanScheduleAdjustments` gains `fee_steps: &[FeeStep]`, used by revolvers.
- Grid, default interest and covenant penalties each keep their own active level
  in state and post only the difference, so curing one leaves the others alone.
- Both sit beside the waterfall, not in it, and work without one.

### Refinancing (slice 4)

- `CapitalStructureSpec.refinancings`: the debt retired, the replacement, a date
  (default: the maturity), an optional gate (metric and limit) and the new-money
  amount.
- The decision runs at the start of the period, before contractual flows, on
  metrics closed in the prior period. No same-period circularity can arise.
- The new principal covers retired principal, premium, the replacement's own
  discount and fees, and new money, up to the authored maximum. Proceeds pay the
  retired debt first; only new money enters the cash pool.
- If the maximum is too small, a maturity takes the rest from the pool as an
  ordinary claim, and an early refinancing is skipped.
- The issued amount and schedule live in the staged state, so Monte Carlo paths
  and failed periods behave as they do now. The instruments map is not changed.
- A bond may be retired in full: its schedule stops at the redemption date, at
  its `CallPutSchedule` price. Part prepayment of bonds stays out of scope,
  because nothing rebuilds a bond's remaining schedule.

### Entity recovery (slices 5 and 6)

Inputs are entities (asset value, cash, administrative cost, owner), collateral
pools (owning entity, value, haircut), claims (amount, obligors in order, rank
at each, liens, guarantee cap) and intercompany claims (lender, borrower,
amount, rank).

1. Collateral pays its liens in order. Any deficiency joins the unsecured claims.
2. Each entity pays its claims by rank and pro rata within a rank. A claim is
   filed in full at every obligor, and is never paid more than it is owed.
3. What an entity has left goes to its owner. What it pays on an intercompany
   claim becomes an asset of the lender.
4. Steps 2 and 3 repeat from zero until nothing changes, because intercompany
   claims can run in a circle. Hitting the iteration limit is an error.
5. Amounts are rounded once, at the end, so that recoveries plus residual equity
   equal the assets exactly.

`recovery_waterfall` in `statements-analytics` keeps its report and gains an
optional entity structure: debt claims come from the model, and each valuation
case gives a value per entity. The largest-remainder allocation, now written
separately in statements and statements-analytics, moves to core `Money` and
both use it.

For LMEs, three typed changes turn one structure into another: a drop-down moves
assets, an uptier changes claims and ranks, and a double-dip adds a finance
entity, its guarantee and its intercompany claim. A comparison reports recovery
before and after, per claim. Its values, once discounted by the caller, feed
`analyze_exchange_offer`.

### Scorecards (slice 7)

Finish the accepted record 14 first, since any agency method depends on it: typed
bands without gaps or overlaps, a minimum evidence share, and no grade when
evidence is short. Then add factor groups with weights, analyst-entered scores
with a required rationale, a two-way matrix (for example business risk by
financial risk), and dated notch adjustments with caps. A template is JSON with
its source, edition and date. It is labelled an internal score, never an agency
rating.

## Evidence

A throwaway Python model of the entity rules, in whole cents, on 3,000 random
structures of 2 to 6 entities. It shows that the method works, not that the Rust
code will.

| Question | Result |
| --- | --- |
| Is a payment order needed (D8)? | Yes. When each obligor pays whatever the others have not, 627 of 3,000 structures give an answer that depends on processing order |
| Does the D8 rule fix it? | Yes: none of the 2,998 solved cases depends on it. Starting from the top instead of zero moves a recovery by at most 1 cent wherever that start also settles |
| Does cash balance? | Yes, in all 2,998 |
| Does it always settle? | Two structures cycle by 1 to 2 cents, from rounding at every step. At a thousandth of a cent the cycle is gone, hence step 5. Otherwise it takes at most 242 rounds |
| Why start from zero? | Starting from the top failed to settle within 20,000 rounds in 35 structures |
| Does it reproduce a double-dip? | Yes. With 600m of assets, 800m of old debt and 200m of new debt, both recover 60%. Give the new debt a guarantee plus a 200m intercompany claim and it recovers 100%, the old debt 50% |

The premium, amortization, grid and refinancing designs were checked by reading
the code only. Nothing was built or run for them.

## Slices

| Slice | Adds | Records changed |
| --- | --- | --- |
| 1 · Call price | Premium and make-whole on prepayments | Statements-capital 01, 06, 07; other-fixed-income 08 |
| 2 · OID | Amortization and write-off | Statements-capital 03, 09; other-fixed-income 07 |
| 3 · Grid and default interest | Metric-driven margin and fees | New statements-capital 10 |
| 4 · Refinancing | Gated, sized replacement debt | New statements-capital 11 |
| 5 · Entity solver | Recovery across entities in `models::credit` | Models-credit 06 |
| 6 · Statements and LME | Entities in `recovery_waterfall`; before and after | New statements-analytics-credit 19; models-credit 20 |
| 7 · Scorecards | Record 14, then factors, matrix and template | Statements-analytics-valuation 14 |
| 8 · Final gate | `mise run all`, move this file to `complete/` | |

Slice 4 needs 1 and 2, and slice 6 needs 5. Slices 3, 5 and 7 stand alone. The
tree works after every slice.

**Stop after slice 1 for the owner's review** of the `price` election and the
reported premium, since slices 2 and 4 build on both.

### Every slice includes

1. Rust code, Python and WASM bindings, stubs, `parity_contract.toml` and
   `mise run gen-write`. The bindings only convert.
2. Validation errors that name the instrument and the setting. Any new sizing
   expression is registered in `sizing_expressions()`, so that the same-period
   `cs.*` check covers it.
3. Reference values prepared outside the tests, with their derivation script and
   source ([ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md)).
   Conservation is checked on production outputs.
4. The decision record, the [follow-up register](../../decisions/financial/FOLLOW_UPS.md),
   the crate README and `changelog/unreleased.md`. The "at par only" text goes
   in slice 1, and "no OID" in slice 2.
5. A notebook cell that only defines inputs and reads results:
   `debt_waterfall.ipynb` for slices 1 to 4, `credit_events_and_restructuring.ipynb`
   for 5 and 6, `credit_scoring_and_pd.ipynb` for 7.
6. Scoped lint and tests, then `mise run slice-gate`.

### Acceptance cases

| Slice | Must hold |
| --- | --- |
| 1 | 102/101/par steps on their dates; a make-whole above and at its floor; cash that cannot cover the premium; a non-call period; a revolver and a called loan in one sweep; a call schedule without `price` is an error; an uncalled loan gives today's numbers exactly |
| 2 | Amortization plus write-offs equals the original discount after a part prepayment and a payoff; period ends between coupons; a loan issued before the valuation date |
| 3 | A tier change up and down; the exact threshold; the delivery delay; commitment fee moves; arrears opened and cured; grid, default interest and a covenant step active together and removed one at a time |
| 4 | Gate passed, failed and unavailable; maximum too small at maturity and early; new money reaches the pool; a bond retired at its call price; a replacement that itself matures and is refinanced; Monte Carlo paths that decide differently |
| 5 | Structural subordination; guarantee and guarantee cap; deficiency claim; double-dip; a circular intercompany claim; the retired function's own cases; claim and entity order do not change results |
| 6 | One entity reproduces today's `recovery_waterfall` report; drop-down, uptier and double-dip before and after |
| 7 | Every record 14 example; shared band edges; short evidence withholds the grade; matrix corners; notch cap |

## Risks

- **Slice 4 is the largest.** If it needs splitting, land refinancing at maturity
  first and early refinancing second. Each works alone.
- **Slices 5 and 7 change public results.** `allocate_recovery` disappears, and a
  scorecard with incomplete evidence stops returning a grade. The changelog must
  say both.
- **Independent examples.** Record 07 still lacks agreement examples with dated
  sweeps. Premiums and grids need at least one worked example each from a public
  credit agreement.
