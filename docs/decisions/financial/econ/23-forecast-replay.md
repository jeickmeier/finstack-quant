# ECON-023 · Dated borrower decisions and forecast replay

**Decision status** — Draft, acceptance pending. [Inventory and evidence scope](README.md).

## Choice and scope

Use a [scheduled quarterly replay](../../../../finstack-quant/econ/src/forecast/engine.rs)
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
The [schedule checks](../../../../finstack-quant/econ/src/forecast/validation.rs)
allow distinct horizons from 0 to 40 quarters and require an explicit
calendar end for each forward horizon. A post-close decision allows only
horizon zero.

At each decision freeze observations with `available ≤ cutoff < decision`.
Use one series identifier per reporting basis and unit. The
[snapshot](../../../../finstack-quant/econ/src/forecast/projection.rs) uses the latest
eligible scalar release per entity, series and quarter. Preserve original
release IDs and positions. Keep guidance separate from observations since
a budget can cover a future target. Use the latest visible guidance from
the named provider. The [replay](../../../../finstack-quant/econ/src/forecast/replay.rs)
processes decisions in chronological order. The quarterly seasonal
benchmark looks up exactly `period − 4`. If that year-ago value is still
unpublished, the forecast is unavailable. This can happen at horizon four.
For fitting, supply a window length in quarters or omit it to expand.
Use archived predictions from earlier decisions when reproducing
[combination weights](29-forecast-attribution.md) for a single decision.
For each archived forward forecast include both fiscal ends in the
calendar. A forward decision after its origin quarter closed is invalid.
Changing the ID cannot turn a duplicate scheduled attempt into new evidence.
The replay looks up first or latest outcomes through the new cutoff.

The external model name `management` supplies the reference for
`guidance_gap`. Keep the `base` economic path separate from named
restrictions. Only `dynamic`, `pooled` and `within` take conditional
paths directly. A combination also requires all its components to
support the selected path. A constraint on a published current-quarter
driver is invalid. If a valid scenario cannot be solved, retain the
unrestricted path and other successful scenarios and report the failure.

## Direct quantile evidence

For a [direct fit](../../../../finstack-quant/econ/src/forecast/direct.rs), fix the
predictor lags visible at today's cutoff. When this cutoff equals the first
filing day of the preceding target quarter, anchor each historical cutoff
to the corresponding filing. Otherwise keep the same signed offset from
the fiscal close. Carry the same cutoff-to-decision delay into each row.
The historical decision must follow the prior close and precede first
publication of the outcome. Forward decisions must also occur by the
origin close. A July 10 filing review cannot train a June 30 forward
forecast even if the outcome is still unpublished.

`DecisionResult.source_ids` identifies the current snapshot. The
`direct` evidence on each fitted horizon separately identifies the
feature vintages available at each historical cutoff and the outcomes
known by today's cutoff. Resolve the zero-based indices in `features`,
`labels`, `current` and any filing anchors through `release_ids` and look
up those IDs in the original release archive. An absent ID prevents
reconstruction. Keep the original calendar positions in `calendar_rows`
when aligning bootstrap clusters. Omitted historical origins have a
reason at their original position in `exclusions`.

## Evaluation and checks

For [evaluation](19-forecast-tests.md), join attempts to the expected
schedule and distinguish a missing attempt from a failed model. Count
predictions across the models separately from complete comparisons.
For decisions through the scoring day,

`planned = missing + attempted` and
`attempted = failed + pending + matched + excluded`.

A [synthetic timeline](../../../../finstack-quant/econ/tests/golden/quarterly_borrower.py)
gives a hand check. A $10m January budget is visible on 30 September.
The $8m update of 2 October applies at the 3 October decision. Against
the $4m first release the two signed errors are +$6m and +$4m. A revision
to $3m increases each error by $1m. Only the actual changes on rescoring.
The exercise checks timing and sign conventions. It cannot establish
the completeness of a caller's original release archive.
