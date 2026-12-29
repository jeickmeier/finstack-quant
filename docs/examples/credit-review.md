# From a cash miss to a credit decision

Juniper Packaging beat its quarterly sales budget by $32 million and
missed its free cash flow budget by $6 million. The investment committee
has room for **at most $1.5 million** of its second loan under the supplied
assumptions, and **$1.3 million** once the loan is repriced. The downside
forecast still has a **$5 million funding gap** while leverage passes. The committee needs evidence of a funding source
before approving a purchase.

The borrower, observations and choices are synthetic. The
[notebook](../../finstack-quant-py/examples/notebooks/10_capstone/credit_review.ipynb)
walks through the decision as of 15 February 2026, with its inputs typed as tables. The
[shared inputs](../../finstack-quant/tests/fixtures/credit_review.json) hold the same
case as independent specifications. The [Rust checks](../../finstack-quant/tests/umbrella/credit_review.rs)
and [web checks](../../finstack-quant-wasm/tests/facade/credit_review_cases.mjs)
show how to reconcile them.

## What the analyst should check

| Question | Rust and Python | WASM | Evidence in the example |
| --- | --- | --- | --- |
| What was known? | `econ.sample` | `econ.sample` | Four quarterly releases. The March revision is excluded. Removing Q2 leaves a gap. |
| Why did cash miss? | `statements_analytics.financial_review` | `statements_analytics.financialReview` | $9m of operating cash less $5m of capex gives $4m of free cash. The budget was $10m and the October forecast $8m. |
| Was an earlier forecast better? | `econ.evaluate_forecasts` | `econ.evaluateForecasts` | At the September origin, management, seasonal and challenger forecasts have absolute errors of $6m, $8m and $2m on the same first release. |
| Who warranted review? | `econ.evaluate_events` | `econ.evaluateEvents` | One September slot, three issuers. The model selected Juniper, the only subsequent low-conversion event. The policy missed it. |
| Which constraint binds first? | `statements_analytics.credit_downside` | `statements_analytics.creditDownside` | Downside liquidity runs out at $80m EBITDA. The severe path at $79m breaches the inclusive 5× covenant on $400m debt. |
| Which constraint moves? | `statements_analytics.goal_seek`, `first_constraint` in `credit_downside` | `statements_analytics.goalSeek`, `creditDownside` | On the February cash plan the payments need $100m of EBITDA. Collecting $6m of late receivables lowers that to $76m, below the $80m covenant boundary. |
| What did the restatement do? | `statements_analytics.covenant_bridge` | `statements_analytics.covenantBridge` | Leverage moves from 4.00× to 4.08×, all of it from EBITDA. |
| Whom to call first? | `statements_analytics.credit_watchlist` | `statements_analytics.creditWatchlist` | Alder has 4% of covenant headroom, Juniper a cash conversion flag, Spruce neither. |
| What fits? | `portfolio.credit_allocation` | `portfolio.creditAllocation` | Buy B up to $1.5m, subject to underwriting. A $2m minimum blocks B and leaves C at $1.5m as an alternative. |
| What does repricing change? | `scenarios.compute_horizon_return` | `scenarios.computeHorizonReturn` | B loses 11.6% if Juniper's swap quotes double, not the typed 10%, so the ticket falls to $1,295,820. |
| Is it better than a simple rule? | `portfolio.credit_policies` | `portfolio.creditPolicies` | Today's $2m rule breaks the stress limit and equal tickets fall below the minimum. |

Rust exposes the borrower functions under
`finstack_quant::statements_analytics::analysis`. All wire fields use
snake case. In Python the input file can be loaded directly.

```python
import json
from pathlib import Path

from finstack_quant import econ, portfolio, statements_analytics

path = Path("finstack-quant/tests/fixtures/credit_review.json")
case = json.loads(path.read_bytes())
filings = statements_analytics.financial_review(case["financial_review"])
forecasts = econ.evaluate_forecasts(case["evaluate_forecasts"])
assert forecasts["summaries"][0]["scores"]["management"]["bias"] == 6_000_000
watchlist = econ.evaluate_events(case["evaluate_events"])
stress = statements_analytics.credit_downside(case["credit_downside"])
ticket = portfolio.credit_allocation(case["credit_allocation"])
assert filings["as_of"] == watchlist["as_of"] == stress["as_of"] == ticket.as_of.isoformat()
assert stress["base"]["expected_loss"] == ticket.before["expected_loss"]
print(ticket.position_id, ticket.amount, ticket.binding_limits)
```

### Preserve the information cutoff

Use one currency and unscaled amounts for each statement review. Map
discrete quarters, signs, fiscal dates and contractual definitions before
calling the API. The first filing closes the window for prior forecasts.
Never insert an unreleased restatement. A revision replaces an entire row.
Check balance, cash and free cash flow gaps as well as the prior quarter's
closing cash. A quarter can reconcile in isolation and still fail the last
check. Resolve material discrepancies before using the spread.

`sample` and `evaluate_forecasts` use whole days since 1970-01-01 for
dates and consecutive fiscal ordinals for quarters. A lag requires an
exact period match. Statement, event, downside and allocation dates use
ISO calendar dates. Keep the source IDs, units and calendar when joining.

The 30 September decision uses information through 29 September. The
10 January budget is eligible. Management's 2 October update would have
introduced hindsight. Score the frozen September forecasts against the
10 February filing as of 15 February. For a separate review on 6 March,
choose `policy="latest"` to use the $3m restatement. The management,
seasonal and challenger errors then rise to $7m, $9m and $3m. With
`policy="first"` the original scores stay unchanged.

The case compares predictions supplied by the caller. One target and
one observed event cannot establish predictive performance. The warning
event measures cash conversion below 50% and has no role in setting PD.

### Separate borrower and investor exposures

The borrower owes $400m. The fund holds $8m in A. Its one-year expected
loss is $8m × 2.5% PD × 40% LGD = $80,000. The separate severe recovery
waterfall distributes $7.2m to A, leaving an $800,000 loss. Check the claim
perimeter and currency before transferring these results. With undrawn
commitments, compute the loss on exposure at default before converting it
to a per-funded-dollar rate for the allocation screen.

A and B share a parent with a $10m cap. The tighter bound is the remaining
$150,000 stress capacity divided by B's 10% stress rate. The projected
12-month profit over cash is $1.5m × (8% carry net of funding and hedges
− 1% expected loss − 2% cash return − 0.1% execution cost) = **$73,500**.
C would earn $36,000 over cash. Both use the same available capacity.

The [sizing calculation](../../finstack-quant/portfolio/README.md#sizing-a-credit-opportunity)
compares one continuous cash-funded ticket at a time with holding cash.
It takes dated, linear assumptions and rechecks the resulting book.
Refresh them when data, covenants, facility priority or pricing change.
The case reprices B as an 8% loan on a 2% discount curve and 650 bp swap
quotes. Its return and stress loss replace the typed rates, and the ticket
falls to $1,295,820. Both rates are per dollar of B's market value, so the
ticket is cash spent at today's price of 100.66% of par, not principal. For a
loan priced far from par, convert it to principal before comparing it with the
facility size or a claim. A keeps its typed stress loss, so repricing A too
would change the room left for B. Check market risk, correlated losses,
draws, settlement, executable lots and approval separately. Keep market
loss and physical credit loss separate wherever the shocks overlap.

The [portfolio integration test](../../finstack-quant/portfolio/tests/portfolio/optimization_basic.rs)
reproduces the size with the linear optimizer, rebalances two bonds and
an overnight deposit, and shocks the USD discount curve up 100 basis
points. In this separate pricing example the trade clears the credit
stress limit but breaches a $165,000 market loss cap. A desk with both
limits would have to reject that size and reassess the opportunity.

## Reproduce the decision

Run from the repository root with the workspace dependencies installed.

```sh
mise run rust-test-integration -- finstack-quant umbrella
mise run python-build
uv run --no-sync python finstack-quant-py/examples/notebooks/run_all_notebooks.py --directory 10_capstone/credit_review.ipynb
mise run wasm-build
node --test finstack-quant-wasm/tests/facade/credit_review.test.mjs
node finstack-quant-wasm/tests/facade/econ_export.mjs | uv run --no-sync python finstack-quant/econ/tests/golden/host_check.py
```

To repeat in a browser, serve the repository root over loopback with
`uv run --no-sync python -m http.server --bind 127.0.0.1`. Open
`/finstack-quant-wasm/tests/browser/credit-review.html` on that server.
The page prints the summary after all checks pass.

The installed packages run the same case outside the checkout:
`mise run wasm-consumer-check -- <tarball>` for the packed npm module and
`python scripts/release/smoke_python_wheel.py` for an installed wheel.

### Development replay on 14 December 2026

The uncommitted implementation on `d7dd2bd6ed` used original synthetic
data. The input SHA-256 was
`f7b68eb15cdc44f379cad70c41fe483860c5675daee4537cce901bb563a911b4`.
The workspace generated-artifact digest was
`114babfb20483b77ffe6689df7dcea207ad9dc7b24863915745e8eb7cbe0f3d7`.
Both refer to this replay only.

- The installed development wheel and packed npm module matched on 57
  calls across all 25 Econ operations. The largest absolute numeric
  difference was `2.67e-15` rounded up. The comparison also checks keys,
  shapes, discrete outcomes and nulls.
- Chromium ran the same borrower case, 21 Econ test groups, 39 schema
  examples in each of the canonical and bundled profiles, and the
  vintage forecast worker. A separate Rust consumer verified a saved
  Python fit and its WASM prediction using the packaged crates.
- Six operations ran on the shared study of that date. The synthetic issuer
  and opportunity set exercise deterministic reconciliations. Live
  suitability, operational coverage and release approval remain open.

## Measure analyst coverage

Use the [sample ledger](credit-coverage.csv) to exercise the
[coverage report](../../scripts/ci/measure_credit_coverage.py).

```sh
uv run --no-sync python scripts/ci/measure_credit_coverage.py docs/examples/credit-coverage.csv
```

The example accepts 340 of 400 baseline minutes in the blind replay
(85%) and 260 of 400 in the shadow period (65%). The shadow allocation
was unavailable and has an unresolved mandate issue. Adding `--check`
returns status 1 on synthetic data even when a period clears 80%.

### Work through a full pilot

The [pilot notebook](../../finstack-quant-py/examples/notebooks/10_capstone/credit_pilot.ipynb)
runs six invented borrowers through a baseline year, a blind replay of the
fourth-quarter 2025 review and a live shadow of the first-quarter 2026 review.
The library produces every statement, watchlist, downside, forecast and
allocation answer. The reviewers' answers and the minutes are typed.

The replay matches 17 of 19 cases, or 82.4% of the minutes. The live quarter
matches 16 of 19, or 76.7%, so the pilot recommends another live quarter
rather than a switch. The [pilot ledger](credit-pilot.csv) holds the same 38
cases for the coverage report.

```sh
uv run --no-sync python scripts/ci/measure_credit_coverage.py docs/examples/credit-pilot.csv
```

It is a worked example, marked `synthetic`, so the report never treats it as
evidence. It says nothing about time saved or loan selection on a real desk.

### Run a real study

Freeze the decision definitions, policy version, input hashes, as-of dates
and original minutes before the holdout. Keep confidential records outside
this repository. Include rejected, unsupported, abandoned and manual work.
Assign each unit of exposure once per period. A second reviewer must be able to reproduce each
accepted decision and explain exceptions. A correct escalation earns
credit only for an escalation task.

Each period independently needs at least 80% of baseline minutes,
an accepted decision in each of statements, credit and allocation,
and zero unresolved material failures. Report time savings and funded
and committed coverage separately. The command checks the supplied
records. Reviewers must verify sample completeness and attestations.
The [completed credit plan](../plans/complete/ECON-CREDIT-AND-FORECAST-REMAINDER.md)
lists what a real study needs from the desk.
