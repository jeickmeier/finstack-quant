# ECON-023 · Dated borrower decisions and forecast replay

**Decision status** — Draft, acceptance pending. [Inventory and evidence scope](README.md).

## Choice and scope

Use a scheduled quarterly replay
to compare an issuer forecast to guidance and a prior-year seasonal
benchmark. A schedule preserves decisions with no usable forecast.
Publication dates prevent a late filing or revised budget from silently
changing an earlier result. This requires a dated release history and a
common fiscal calendar. See [rolling origins](../../../REFERENCES.md#econ-forecast).

## Time and information

The example uses fiscal ordinals `4 × year + quarter − 1`. The forecast horizon is
`period − origin`. Use whole days since 1970-01-01 for period ends,
releases, information cutoffs, decisions and scoring. A current estimate
has horizon zero. For an estimate after close but before first publication,
keep the target's ordinal as the origin and retain the later decision day.
Schedule checks
allow distinct horizons from 0 to 40 quarters and require an explicit
calendar end for each forward horizon. A post-close decision allows only
horizon zero.

At each decision freeze observations with `available ≤ cutoff < decision`.
Use one series identifier per reporting basis and unit. The
point-in-time snapshot uses the latest
eligible scalar release per entity, series and quarter. Preserve original
release IDs and positions. Keep guidance separate from observations since
a budget can cover a future target. Use the latest visible guidance from
the named provider. Process decisions in chronological order. The quarterly seasonal
benchmark looks up exactly `period − 4`. If that year-ago value is still
unpublished, the forecast is unavailable. This can happen at horizon four.
For fitting, supply a window length in quarters or omit it to expand.
Use archived predictions from earlier decisions when reproducing
[combination weights](29-forecast-attribution.md) for a single decision.
For each archived forward forecast include both fiscal ends in the
calendar. A forward decision after its origin quarter closed is invalid.
Changing the ID cannot turn a duplicate scheduled attempt into new evidence.
Look up first or latest outcomes through the new cutoff.

Keep the `base` economic path separate from named restrictions. Only
[`predict_ardl` and `simulate_ardl`](24-dynamic-regression.md) take
conditional paths directly. A constraint on a published current-quarter
driver is invalid.

## Composition

No function runs the whole schedule. The caller loops over the decisions and
composes the kernels: select the visible releases, estimate pending macro
quarters with [`nowcast`](25-bridge-nowcasts.md), project them with
[`conditional_var`](26-conditional-paths.md), fit and project the borrower
equation, [combine](29-forecast-attribution.md), then
[evaluate](19-forecast-tests.md). Carry each issued forecast forward as the
archive for later weights. Record a decision that yields no forecast as a
missing value with its reason.

`nowcast` reports the release IDs behind each equation in
`rows[].equations[].source_ids`, and `observed_id` for a released value.

## Evaluation and checks

For [evaluation](19-forecast-tests.md), join attempts to the expected
schedule and distinguish a missing attempt from a failed model. Count
predictions across the models separately from complete comparisons.
For decisions through the scoring day,

`planned = missing + attempted` and
`attempted = failed + pending + matched + excluded`.

A [synthetic timeline](../../../../finstack-quant/econ/tests/data/investment/quarterly_borrower.py)
gives a hand check. A $10m January budget is visible on 30 September.
The $8m update of 2 October applies at the 3 October decision. Against
the $4m first release the two signed errors are +$6m and +$4m. A revision
to $3m increases each error by $1m. Only the actual changes on rescoring.
The exercise checks timing and sign conventions. It cannot establish
the completeness of a caller's original release archive.
