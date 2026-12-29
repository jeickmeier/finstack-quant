# Econ borrower forecasts and credit pilot: completed work

**Status:** Implementation complete, 2026-12-29. The owner approved D1 to D5
as recommended, and slices 1 to 8 are delivered. The full gate's one failure
was an out-of-date reference price on `master`, since corrected. Most doctests
were left to the nightly run. The [final gate](../../../finstack-quant/econ/tests/golden/EVIDENCE.md#final-gate--2026-12-29)
lists every result and what was not tested.

**Part B changed.** The owner asked for a realistic example instead of real
records. The [pilot notebook](../../../finstack-quant-py/examples/notebooks/10_capstone/credit_pilot.ipynb)
replaces the real pilot. It uses invented borrowers and is not evidence of time
saved or loan selection on a real desk. No such evidence has been supplied.

The text below is the plan as it was carried out, reviewed against `e2e54924`.
Its findings and file descriptions predate the work.

It was the queue for the
[forecast design](../partial/ECON-2026-12-14-QUARTERLY-BORROWER-FORECAST.md),
the [28-slice remediation](../partial/ECON-2026-12-14-REMEDIATION.md) and the
[credit pilot](../partial/ECON-2026-12-14-CREDIT-80-20.md). Those plans are
history: they name files and entry points that no longer exist. The
[engineering closeout](ECON-BORROWER-ENGINEERING-CLOSEOUT.md)
records what was delivered on synthetic cases.

The work has two parts. **Part A** is engineering and can be finished in this
repository. **Part B** needs real records, reviewers or a live quarter, and no
code change can close it.

## What the review found

1. **The three open methodology rules are already in the code.** What is
   missing is the owner's answer, not an implementation.
   - Difference-in-differences withholds standard errors and bounds when a
     cohort or its control has one unit, and keeps the estimate, raw covariance
     and normalized reference
     ([did.rs](../../../finstack-quant/econ/src/causal/did.rs)).
   - Forecast tests use a verified recursion depth separate from the fiscal
     horizon, and suppress mixed or unverified depths
     ([scoring.rs](../../../finstack-quant/econ/src/evaluation/scoring.rs)).
   - Bridge covariance is conditional on the months actually available and is
     null, with a reason, when too few errors support it
     ([bridge.rs](../../../finstack-quant/econ/src/forecast/nowcast/bridge.rs)).
2. **No example replays the 35 Juniper decisions.** The all-in-one forecast
   engine was removed and its kernels kept. The
   [Python](../../../finstack-quant-py/examples/scripts/quarterly_borrower.py)
   and [JavaScript](../../../finstack-quant-wasm/examples/quarterly-borrower.mjs)
   examples accept `--full`, but it only raises the simulation count and the
   printed decision count. Both forecast only the five decisions from
   30 September 2025. The Rust example that the remediation plan's final
   acceptance links to is gone.
3. **Published replay figures describe the removed engine.** This covers the
   17,292 attempts, the 6-of-12 interval coverage, the $4.86m, $4.70m and
   $7.05m mean errors, and the replay sizes and timings in
   [EVIDENCE.md](../../../finstack-quant/econ/tests/golden/EVIDENCE.md) and
   [REMEDIATION.md](../../../finstack-quant/econ/tests/golden/REMEDIATION.md).
4. **Both examples calculate outside Rust.** Each hand-writes the choice of the
   latest visible release and the joining of history to a forecast path.
   `splice_drivers` already does the second in Rust and is bound in both hosts,
   but neither example calls it. No public function does the first for scalar
   releases: `econ.sample` takes complete multi-column rows.
5. **The previous plan named the wrong capstone.** `credit_extension.ipynb` is
   now a CLO, revolver and convertible lesson. The Juniper case is
   [`credit_review.ipynb`](../../../finstack-quant-py/examples/notebooks/10_capstone/credit_review.ipynb).
   It already shows the restatement, a missing quarter, a stale date, an
   infeasible opening book, a minimum ticket, a competing deal and a second
   facility of the same parent.
6. **Some records describe removed names.** `guidance_gap`, `calendar_rows` and
   `DecisionResult` in [record 23](../../decisions/financial/econ/23-forecast-replay.md),
   and `guidance_gap` and `base_delta` in the
   [Econ README](../../../finstack-quant/econ/README.md), match nothing in
   `econ/src` or either binding.
7. **Econ changed after the evidence was recorded.** `d631e6c6` (#262) changed
   random streams, a metric critical value, error types and several public
   names. Seeded results recorded before it need a fresh run.

**Test state.** The nightly run on `84d6980d` (28 December) passed all 616
regular Econ tests, all five slow Econ tests and the three Rust Juniper credit
tests. The run failed on tests outside this plan, plus one in its area: the
`CreditAssessment` doctest in
[reports.rs](../../../finstack-quant/statements-analytics/src/analysis/reports.rs)
builds a `Period` from fields that are now private. Slice 1 fixes it. Nothing
was run locally for this review.

## Already built: reuse, do not rebuild

| Need | Existing owner |
| --- | --- |
| Quarter review, EBITDA bases, plan gaps, sales bridge, peers, flags | `financial_review` |
| Dated covenant tests and headroom | `assess_statement_covenants`, `compute_covenant_cushions` |
| Watchlist hit rates, false alerts and lead time | `econ.evaluate_events` |
| Three-path downside, several facilities, recovery by rank | `credit_downside` |
| Reverse stress on a statement model | `goal_seek` |
| Enterprise-value recovery cases | `recovery_waterfall` |
| One ticket sized against cash and the mandate | `credit_allocation` |
| Dated portfolio repricing | `replay_portfolio` |
| Forecast kernels | `nowcast`, `conditional_var`, `splice_drivers`, `ardl`, `predict_ardl`, `simulate_ardl`, `combine_forecasts`, `evaluate_forecasts`, `explain_forecast` |
| Minutes and exposure coverage | [`measure_credit_coverage.py`](../../../scripts/ci/measure_credit_coverage.py) |

## Decisions needed from the owner

| ID | Question | Recommendation | Blocks |
| --- | --- | --- | --- |
| D1 | Accept records [04](../../decisions/financial/econ/04-adoption.md), [19](../../decisions/financial/econ/19-forecast-tests.md) and [25](../../decisions/financial/econ/25-bridge-nowcasts.md) as built? | Yes, one answer per record. For 25, accept the method and state that its bands are not calibrated: nominal 80% bands covered 10/11, 10/11, 7/11 and 6/11 outcomes as information thinned. | Marking them accepted |
| D2 | Should the replay be one Rust function again, or a loop over the kernels in the examples? | A loop. The kernels already do the calculations, so only the as-of selection moves to Rust (slice 2). | Slice 3 |
| D3 | Drop the `pooled` and `within` models from the fixture? | Yes. Their entry points are gone. Keep management, seasonal, supplied, dynamic, ARIMA and quantile. | Slice 3 |
| D4 | Approve the new credit API in slices 4 to 6? | Yes: `covenant_bridge`, `credit_watchlist`, `credit_policies` and a `first_constraint` field. Each fills a gap no existing function covers. | Slices 4 to 6 |
| D5 | What is a "feasible equal allocation"? | Equal currency amounts across every eligible new facility, reduced by one common factor until the whole book meets the mandate. If that takes any ticket below its minimum, report the policy as infeasible. | Slice 6 |

The [Python refactor draft](../todo/2026-12-27-pythonic-refactors.md) would turn Econ
dictionaries into classes. Finish this plan first, using today's conventions,
so the refactor converts one settled surface.

## Part A: engineering

Order: 1, then 2, then 3. Slices 4, 5 and 6 are independent of those and of
each other. Slice 7 needs 3 to 6, and slice 8 is last.

### Slice 1 · Correct the records

- Fix records 23, 24, 28 and 29, the Econ README and the
  [examples README](../../../finstack-quant/econ/examples/README.md) to
  describe the current kernels. Delete text about removed fields.
- Add a disposition table for the
  [31 review IDs](../partial/ECON-2026-12-14-REMEDIATION.md#delivery-and-coverage-index)
  to `econ/tests/golden/REMEDIATION.md`: the current test that covers each, or
  "retired with the replay engine" with the kernel test that replaces it. Expect
  most retirements in remediation slices 15 to 20 and 24 to 26. List any ID with
  neither as a gap and add its test in the slice that owns the code.
- Label the old replay figures as belonging to the removed engine. Slice 3
  replaces them.
- Repair the `CreditAssessment` doctest with the public `Period` constructor.
- When D1 is answered, set each record's decision status with the date and the
  owner's words. Leave the other Econ records as drafts.

**Done when** every name in those documents resolves to a public symbol, all 31
IDs have a disposition, and the doctest passes.

### Slice 2 · Select visible releases in Rust

- Add `releases_as_of` beside `Release` in `finstack-quant-econ`. Inputs:
  releases, entity, series names, last period and cutoff. Output: one row per
  period in the requested column order, with values, release IDs and nulls for
  anything not yet published. The latest `available` on or before the cutoff
  wins. Two versions with the same key and day are an error.
- Share the existing vintage lookup in `bridge.rs`; do not add a second copy.
- Store fixture guidance as ordinary releases, one series per provider, so the
  same function selects it.
- Bind it in Python and WASM with stubs, schema and parity entry.
- In both examples and the README snippet, replace the hand-written selection
  with this function and the path joining with `splice_drivers`.

**Done when** fixed cases cover a revision on the cutoff day, one the day after,
a missing series, reordered input and a duplicate, and no example selects a
vintage or joins a path itself.

### Slice 3 · Replay all 35 decisions

- Make `--full` in both examples forecast every decision and carry each issued
  forecast forward as the archive for later combination weights. Record
  unavailable attempts with their reason; never skip them.
- Restore the Rust example as `econ/examples/quarterly_borrower.rs`, so all
  three hosts run the same case.
- Test through the public kernels, against values fixed outside the test run:
  - September guidance is $10m and seasonal $12m; October guidance is $8m, and
    the September forecast does not change.
  - First and revised cash flow are $4m and $3m. September management errors
    are +$6m and +$7m, October +$4m and +$5m. Later actuals change scores only.
  - One decision run alone with its archive equals the same row of the full run.
  - Reordered inputs give the same results.
  - The 16 January 2026 estimate has horizon zero and no ordinary horizon test.
- Regenerate the replay figures from the new run: attempts by outcome, errors by
  model, interval coverage and width, tail misses, and bridge coverage by
  available months and pending horizon. Record size, time and memory once, with
  no comparison against the removed engine.

**Done when** the three hosts agree on eligibility, nulls, order and counts
exactly, and on values within the existing fixture tolerances. Each test stays
under the 60-second limit; a longer full replay goes in the slow tier.

### Slice 4 · Covenant bridge and borrower watchlist

In `finstack-quant-statements-analytics`, bound in both hosts:

- `covenant_bridge` compares one ratio covenant between two assessments. It
  splits the change into numerator, denominator and interaction, like the
  existing sales bridge, and reports headroom before and after. It serves two
  uses: quarter to quarter, and first filing to restatement at two cutoffs. It
  uses the component bindings `compute_covenant_cushions` already takes.
- `credit_watchlist` ranks borrowers from their reviews and covenant headroom.
  The caller supplies the thresholds: maximum filing age, minimum headroom and
  flags that escalate. Rank by breach, then missing evidence, then smallest
  headroom, then stale filing, then flags, with issuer ID breaking ties. Return
  the reasons for each rank. Do not blend them into a score.

**Done when** the bridge reconciles to the ratio change on a fixed Juniper
restatement case, a borrower with missing data ranks as unresolved rather than
healthy, and a filing published after the review date never affects a rank.

### Slice 5 · First constraint and cash break-even

- Add `first_constraint` to each `credit_downside` path: the earliest of
  covenant breach, cash shortfall and maturity gap, with its date. List ties. If
  leverage is unavailable on or before that date, say so instead of naming a
  winner.
- Add no new solver. Solve for the EBITDA at which cash reaches zero with
  `goal_seek` on a statement model, then confirm the solved path in
  `credit_downside`. Test one case where cash fails first and one where the
  covenant does.
- Extend the recovery tests to one obligor with a drawn senior loan, an undrawn
  revolver and a junior loan. Check allocations against a waterfall worked by
  hand and stored as fixed values. A missing estate or loss rate must leave the
  affected result null.

**Done when** both orders of failure and the tie are covered, and the
three-facility recovery matches the fixed values.

### Slice 6 · Compare the trade with simple policies

- Add `credit_policies` beside `credit_allocation` in
  `finstack-quant-portfolio`. On one opportunity set it returns the resulting
  book under four policies: no trade, equal allocation (D5), the incumbent
  policy's supplied funded amounts, and the recommended ticket. Each reports net
  return after costs, limits breached and whether it is feasible.
- Accept an optional realized return per facility, including exit proceeds, and
  report each policy's realized result separately from its expected one.
- Reuse the private book calculation in
  [sizing.rs](../../../finstack-quant/portfolio/src/credit_decision/sizing.rs),
  extended from one ticket to a set of funded amounts.
- Keep dated replay as a loop over opportunity sets. Each date is judged alone,
  and no compounded track record is claimed.

**Done when** fixed cases cover an infeasible equal allocation, an incumbent
policy that breaches a parent cap, a no-trade win and a realized loss, and the
recommended book equals `credit_allocation`'s `after` book.

### Slice 7 · Complete the capstone and consumer checks

Extend `credit_review.ipynb`; keep every calculation in Rust. Add only what it
lacks:

- the restatement shown as a covenant bridge, and a ranked watchlist (the fixture
  has full filings for Juniper only, so add at least two more borrowers);
- a revised cash plan case, with the cash break-even and first constraint;
- facility B in the downside and recovery test, not only in sizing;
- the policy comparison;
- the chosen loan repriced as an instrument, with sizing rerun on the repriced
  inputs. The committee note must follow the rerun result.

Then update [the worked example](../../examples/credit-review.md), its fixture,
the Rust `credit_review` test and the WASM facade and browser cases. Add one
short borrower-to-ticket case to the installed wheel smoke test
(`scripts/release/smoke_python_wheel.py`) and to `wasm-consumer-check`; today
neither runs this workflow.

**Done when** the notebook runs clean, all hosts return the same ticket, and
both installed packages complete the case outside the checkout.

### Slice 8 · Final gate and closeout

- Per slice: scoped `rust-lint-crate` and `rust-test-crate`,
  `mise run gen-write` after any wire or binding change, then
  `mise run slice-gate`.
- Once at the end, on the final candidate: `mise run all --full`, both example
  replays with `--full`, and the Juniper browser pages.
- Record the commit, results and any unsupported case in
  `econ/tests/golden/EVIDENCE.md`. Move Part A to `complete/` and leave Part B
  here.

## Part B: pilot evidence that code cannot supply

**Replaced on 2026-12-29** by the worked example named at the top. The steps
below describe a real pilot, should the owner want one later. Real records
stay outside the repository; publish only aggregate results. Synthetic cases
never count.

| Step | Needed from the owner |
| --- | --- |
| Freeze the baseline | Installed package versions, a year of decision counts and manual minutes, including rejected and abandoned work. Use three quarters to set priorities and hold back the fourth. |
| Freeze the rules | Estimation choices, watchlist thresholds, the rule for switching forecast models and the reviewers' criteria, all before the held-back quarter is opened. |
| Blind replay | Eligible filings with first and revised versions, covenant terms, dated opportunity sets and the incumbent policy's choices. Independent reviewers for statements, credit and allocation. |
| Live shadow | One full quarterly cycle after the blind replay, with the same rules. |

## Acceptance

**Part A** is complete when slices 1 to 8 meet their conditions, the owner has
answered D1 to D5, and `mise run all --full` passes on the final candidate.

**Part B**, for a real pilot, is complete when, in both the blind replay and
the live shadow:

- independently accepted decisions account for at least 80% of eligible
  baseline minutes, counting shared work once;
- statements, credit and allocation each have an accepted decision, and macro
  and borrower forecasts each have an accepted case;
- no material reconciliation, look-ahead or mandate failure is unresolved;
- point errors, forecast availability, downside calibration, time saved and
  funded and committed exposure are reported separately.

Do not infer future performance from the Juniper simulation. The
[specialist credit backlog](../todo/CREDIT-ANALYTICS-DEFERRED-BACKLOG.md) stays
deferred.
