# Shapley change attribution

30 December 2026 · **Proposed** · [Shared mathematics and delivery order](SHAPLEY-2026-12-30.md)
· [Prediction explanations](SHAPLEY-2026-12-30-PREDICTIONS.md)

## Change specification

Given two replayable input states, explain a signed change in a named
financial output. For example, explain the difference between management
and lender EBITDA for one quarter, or the revaluation of one held bond.
Two previously computed totals alone do not identify interactions.

Let $a$ and $b$ be baseline and comparison inputs. A player owns a
disjoint set of primitive changes. At subset $S$, take the comparison
values for the included players and baseline values for the other players.
Run the production evaluator $F$ with the same fixed context $c$.

$$
v(S)=F(c,b_S,a_{\bar S}),\qquad
\Delta=v(N)-v(\varnothing).
$$

Construct each state independently from immutable inputs. Rebuild derived
quantities in the owner's dependency order. Require that the state for
a subset is independent of the order in which its members were listed.
A deterministic ordering for a sequence of conflicting overrides cannot
establish that property. Group inseparable changes or reject the request.

### Proposed request and result

| Input | Required evidence |
| --- | --- |
| Target | Owner, target ID, period or valuation cut, unit, currency where applicable, direction and reporting scope |
| Endpoints | Reproducible source identities, model and policy versions, inputs, dated markets and original endpoint results where available |
| Players | Unique IDs with disjoint primitive keys, both values or paths, and a complete inventory of changes |
| Fixed context | Held economics, input basis, calendar, evaluator configuration, classifications and any explicitly separated bridge steps |
| Algorithm | Exact or paired permutations with the shared work controls and declared replay settings |

Reprice or rerun both endpoints independently. Match the empty and full
states to their intended sources as well as to their values. Missing driver
coverage, incomparable definitions or failed pricing invalidate a full
bridge, even if offsetting changes happen to give zero net movement.
Only claim a partial comparison when the domain defines its restricted
target and separately measures the gap to the requested comparison.

Publish both original endpoints, the coalition endpoints, signed change,
fixed steps, ordered driver amounts, effective units, evaluation counts,
provenance and reconciliation evidence. Preserve the distinction between
economic amounts outside the game, documented rounding adjustments and
the numerical residual. Report unavailable amounts with reasons. Keep
diagnostic rows separate from the additive total.

For monetary outputs retain checked currency-tagged amounts at every
endpoint. Accumulate fractional Shapley weights with widened or rational
arithmetic before the owner's decimal projection. Record representation
adjustments separately. No intermediate rounding to display precision.
Respect the [money policy](../../decisions/financial/core-conventions/012-money-decimal-precision.md)
and the domain's stricter rules. Never invent a balancing contribution.

### Worked statement bridge

A product sells 100,000 units at USD 10 in the baseline and 120,000 at
USD 12 in the comparison. Use one production revenue formula in all runs.

| Replaced inputs | Revenue | Marginal price effect | Marginal volume effect |
| --- | ---: | ---: | ---: |
| Neither | USD 1,000,000 | — | — |
| Price only | USD 1,200,000 | USD 200,000 | — |
| Volume only | USD 1,200,000 | — | USD 200,000 |
| Both | USD 1,440,000 | USD 240,000 after volume | USD 240,000 after price |

Averaging both orders assigns USD 220,000 to price and USD 220,000 to
volume. The USD 40,000 interaction is already included. Revenue rises by
USD 440,000 and the residual is zero. Tests should load these fixed
independent amounts and compare the returned fields directly.

## Implementation plan

Use the [common acceptance steps](SHAPLEY-2026-12-30.md#acceptance-for-every-public-slice)
for each slice. Begin with exact, deterministic reruns. Add sampled routes
only after A3 qualification. Each owner must validate admissibility of
the game, including for combinations sampling might never visit.

### C1 · Statement variance and assumption bridges

**Depends on A2.** Add checked monetary allocation and a proposed
`shapley_bridge(spec)` in
[Statements Analytics scenarios](../../../finstack-quant/statements-analytics/src/analysis/scenarios/).
Keep [variance_bridge](../../../finstack-quant/statements-analytics/src/analysis/scenarios/variance.rs)
for additive components under its
[existing decision](../../decisions/financial/statements-analytics-valuation/11-variance-bridges.md).
The new call needs an identified model, both scenario definitions and
their inputs, a target node and period, and named groups of changes.

Resolve [scenario inheritance](../../../finstack-quant/statements-analytics/src/analysis/scenarios/scenario_set.rs)
at both endpoints. Compare resolved primitive overrides. Reuse
[sensitivity targets](../../../finstack-quant/statements-analytics/src/analysis/scenarios/types.rs)
where their semantics match. Start with forecast input cells and complete
assumption paths. Reevaluate affected history through the target period
using the [statement evaluator](../../../finstack-quant/statements/src/evaluator/).
Reject overlapping cell and path ownership, the target as a driver,
a derived subtotal with its inputs, and overrides shadowed by actuals.
Hold a common information cut for prospective comparisons. Label
retrospective comparisons and retain both vintages.

**Exit.** Demonstrate the price and volume case, a negative expense effect,
a prior-period working-capital change, an inherited override and unchanged
totals with offsetting effects. Reject masked required inputs, mixed
currencies, duplicate keys, failed checks and invalid intermediate ratios.
Verify the original additive bridge remains independently callable.
Benchmark the evaluator and coalition overhead separately.

### C2 · DCF, LBO and investment cases

**Depends on C1.** Start with one corporate DCF enterprise value at a
common cut and currency. Use
[DCF scenarios](../../../finstack-quant/statements-analytics/src/analysis/scenarios/scenario_set.rs)
for changes in revenue, margins, working capital and capital expenditure.
The existing scenario set shares a valuation request. To admit WACC or
terminal assumptions, construct and validate the full request per subset
and call the existing DCF evaluator. Keep interdependent terminal inputs
together when a combination would be inadmissible.

For [LBO](../../../finstack-quant/statements-analytics/src/analysis/valuation/lbo.rs)
start with sponsor exit value and a fixed closing and exit calendar.
Rebuild sources and uses, debt schedules and exit proceeds. Qualify
money multiples and annualized XIRR individually. A missing or ambiguous
return in any required state prevents that return bridge. Attribute decimal
rate changes in rate units, with optional percentage-point display.

**Exit.** Compare independent valuations of every state in a two-driver
operating and discount-rate example. Reject invalid terminal economics,
unfunded acquisition structures and mismatched dates. Verify a valid
money bridge remains available as its own request when XIRR is undefined.
Extend to rent, occupancy and capitalization inputs through the same
statement graph after qualifying the real estate template.

### C3 · Held-instrument and portfolio P&L

**Depends on A2 and C1 monetary support.** Propose
`AttributionMethod::Shapley` as a fifth
[method](../../../finstack-quant/attribution/src/result/types.rs).
Review [execution and endpoints](../../decisions/financial/attribution/01-execution-and-endpoints.md)
before extending [dispatch](../../../finstack-quant/attribution/src/api.rs),
[wire options](../../../finstack-quant/attribution/src/spec.rs),
[execution](../../../finstack-quant/attribution/src/execution.rs) and
result validation. Preserve Parallel, Waterfall, Taylor and MetricsBased.

1. Start with a same-date comparison of one held instrument. Freeze deal
   terms, pricing registry, pricer, controls and source quotes. Require
   complete coverage of changed market families. Reuse the
   [restoration rules](../../decisions/financial/attribution/02-market-factor-restoration.md)
   and checked market construction behind the
   [waterfall](../../../finstack-quant/attribution/src/waterfall.rs).
   Build every subset from its own source selection. Recalibrate dependent
   curves deterministically. Reject conflicts between quote replay and
   direct curve replacement. Keep nested credit detail outside parent sums.
2. For dated comparisons propose **fixed gross carry first**. Resolve
   the held opening state at the closing cut. Permute only eligible
   changes to rates, credit, inflation, correlations, pricing FX, volatility,
   market scalars and model parameters. Order independence applies within
   this block. An alternative that permutes time needs a separate decision
   on cash, fixings, expiry and settlement feasibility.
3. In native holder currency let $V_0$ be the opening mark and $V_H$ the
   held mark at closing. Apply the
   [cash and carry contract](../../decisions/financial/attribution/03-total-return-carry.md).
   Gross carry is $V_H-V_0+C_H$. Use $v(S)=V_S+C_S$ at the closing cut.
   Its endpoints are $V_H+C_H$ and $V_1+C_1$. Gross carry plus the
   allocation therefore explains $V_1-V_0+C_1$. Preserve price and cash
   components and settlement identities. Reject unsupported cash
   realization. Keep funding and any carry partition separately identified.
4. Apply [reporting FX and sizing](../../decisions/financial/attribution/13-target-currency-and-scaling.md)
   once per authored edge. Translate native effects at closing cash FX
   $q_1$ and include the opening translation $V_0(q_1-q_0)$ once.
   Keep pricing FX inside the game and reporting translation outside it.
   Extend the [portfolio engine](../../../finstack-quant/portfolio/src/attribution/engine.rs)
   only for compatible dates, games, units and currencies. Reconcile
   independently aggregated endpoints to signed holding results.

**Exit.** Test a rates and credit interaction in both label orders,
carry-only, paid and detached cash, same-day inclusion, observed versus
simulated closing, nested FX, short positions, cancellation and zero
headline P&L. Reject missing families, unsupported parameters, path-dependent
restoration and stale marks. With eight active players require at most
256 distinct coalition states per frozen game. Count endpoint checks,
cash work, recalibrations and underlying pricing attempts separately.
Benchmark the `attribution` target against ordered and parallel methods.

### C4 · Stress scenarios and nonlinear revaluation

**Depends on C3.** Use the [scenario runner](../../../finstack-quant/scenarios/src/engine/runner.rs)
and [portfolio scenario P&L](../../../finstack-quant/portfolio/src/scenarios.rs)
for a common held book. Identify a baseline, one stress, horizon and
nonoverlapping shock groups. Resolve relative shocks against the declared
base and apply their dependencies consistently. Keep horizon roll fixed.
Explain full repriced portfolio or instrument value. P5 in the prediction
plan covers a distinct linear approximation.

**Exit.** Check a rates and volatility stress on a nonlinear instrument,
a hedged portfolio and a zero shock. Test conflicting shocks and unsupported
horizon data. Verify every full coalition reproduces the ordinary scenario
endpoint. Report any linear approximation gap independently.

### C5 · ECL and CECL allowance movements

**Depends on C1 and A2.** Begin with a matched exposure, common reporting
date, currency, stage, effective rate and resolved policy. Use the
[public impairment calls](../../../finstack-quant/statements-analytics/src/analysis/ecl/request.rs)
for every hybrid. Candidate groups are the exposure schedule, PD path,
LGD or recovery basis, macro assumptions and complete scenario-weight
vector. Apply [scenario weighting](../../decisions/financial/statements-analytics-credit/16-ecl-scenario-weighting.md)
once. Keep scenario IDs aligned and prevent double counting a macro
change and its derived PD curve.

Expand separately to [staging](../../decisions/financial/statements-analytics-credit/13-ecl-staging.md),
[CECL reversion](../../decisions/financial/statements-analytics-credit/17-cecl-forecast-reversion.md)
and [WARM](../../decisions/financial/statements-analytics-credit/18-cecl-warm.md).
Group horizon and measurement basis with their stage or policy when
required. For quarter-to-quarter reporting first separate time passage,
currency translation, new exposures and exits from the matched book.
Hold transitions without comparable measurement evidence out of the
qualified scope and disclose any unallocated movement.

**Exit.** Verify independent allowance references for joint PD and LGD
changes and reweighting two scenarios. Reject invalid weights, missing
positive-weight evidence and incompatible recovery or policy states.
Check that native scenario contributions remain distinct from the change
allocation. A missing aggregate cannot appear as a zero allowance.

### C6 · Covenant headroom and breaches

**Depends on C1.** Use the [statement adapter](../../../finstack-quant/statements-analytics/src/analysis/credit/verified_covenants.rs)
and [forecast owner](../../../finstack-quant/covenants/src/forward/forecast.rs).
Start with one signed headroom metric at a fixed test date. Explain debt,
earnings, cash and threshold paths under the same covenant definition.
Preserve the owner's bound direction, test schedule, springing condition
and units. Treat inactive or indeterminate tests explicitly. Admit breach
probability only for a common event, horizon and simulation design.

**Exit.** Cover upper and lower bounds, a threshold step, a missing
denominator, a springing test changing applicability and a breach at
the boundary. Require C7 draw coupling for simulation-based probabilities.

### C7 · Structured credit and stochastic valuation

**Depends on A3, C3, C4 and qualified underlying valuation engines.** Begin with a deterministic tranche value
using the [existing pricer](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pricing_methods.rs).
Keep deal and waterfall rules fixed. Group primitive default, recovery,
prepayment, reinvestment and dependence assumptions. Recompute endogenous
triggers and payment priority. Require valid correlation structures.
Extend to mortgage, callable and exotic products only with qualified
owner-specific inputs.

For simulation use common random numbers keyed by economic path, date
and risk source across coalitions. A common seed alone does not preserve
coupling when branches consume different numbers of draws. Keep the
permutation stream independent. Report simulation uncertainty separately
using independent repeated path batches. Record path count, stream map,
variance reduction and actual work.

**Exit.** Test a trigger crossing, waterfall conservation from production
diagnostics, zero shock, repeated-seed replay and independent convergence
references for both uncertainty sources. Reject unaligned draws, invalid
hybrids and work above the agreed cap before committing to a full run.

## Later applications

| Owner | Admission criterion |
| --- | --- |
| Portfolio and Analytics | Define a replayable investment process, benchmark, return convention and admissible decision sets. Compare against existing performance attribution. Keep binding limits and optimizer diagnostics visible |
| Margin | Rebuild one validated netting set for every subset. Reconcile to the original margin call and label allocation as explanatory. Preserve prescribed regulatory totals |
| Calibration | Replay source quotes with one fixed target and solver policy. Require qualified convergence for every subset. Compare finite changes with local sensitivities |
| Liquidity | Define common trade size, schedule, cost units and market snapshot. Check spread and impact interactions against production cost estimates |
| Features | Preserve fitted transformations and as-of alignment. Explain a downstream model's output with named feature lineage. Keep model selection and out-of-sample evaluation separate |

These extensions require a concrete consumer and independent evidence
before adding public APIs. No new backtesting engine is part of this plan.

## References

- [Moehle, Boyd and Ang, Portfolio Performance Attribution via Shapley Value](https://arxiv.org/abs/2102.05799)
  for attribution relative to a baseline investment process.
- [Attributing Differences Between Forecast Runs to Input Changes](https://arxiv.org/abs/2608.04547)
  for the distinct choice of feasible hybrid forecast runs and groupings.
