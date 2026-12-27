# CURVE-FIT-003: Observation weights: raw, and rescaled to the Kish effective sample size

**Decision status:** Accepted 2026-12-13 — the two weight schemes, raw and rescaled to the Kish effective sample size. The owner confirmed note N2 of the [toolkit specification](../../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) as built. Acceptance is of the rule as built; the evidence is synthetic and its limits are below.

**Implementation status:** Observed for both schemes.

**Validation status:** Checks executed on 2026-12-12: the crate's unit and fit tests pass. No independent reference covers the rescaling; it is checked against its definition. See Evidence.

**Audit date / revision:** 2026-12-12, at the commit that last changed the [source ledger](coverage.json). See [scope and source ledger](README.md).

## Accepted decision for observation weights

1. A spec names one weight column and one of two schemes. `raw` fits each cohort with the column as given. `effective_sample_size` multiplies a cohort's weights by one factor so that they sum to the cohort's Kish effective sample size, `n_eff = (sum w)^2 / sum w^2`.
2. The scheme is applied per cohort, from that cohort's rows alone.
3. Every weight must be finite and strictly positive. A weight that is not is an error naming the column and the row; no row is dropped or given a weight of zero.

## Scope and actual selection

The weights enter three places: the data term of the normal equations, the shares of each categorical term, and the weighted median and scale of the Huber loss. The diagnostics report, per cohort, the sum of the column as given and `n_eff`, whichever scheme is used.

## Ordered computation

1. Divide the cohort's weights by their largest, so that squaring cannot overflow, and accumulate the sum and the sum of squares in row order. `n_eff` is the ratio of the squared sum to the sum of squares; it does not depend on the scale of the column.
2. Under `raw` the fitting weights are the column. Under `effective_sample_size` each is multiplied by `n_eff / sum w`.
3. A cohort with no rows has a sum and an `n_eff` of zero and is reported as `no_data`.

The fit minimizes `sum_i w_i * loss(r_i) + penalty`. Multiplying every weight and every hyperparameter by one factor leaves the fitted curve unchanged, so the scheme decides how strong a given hyperparameter is against the data, and nothing else. Under `raw` a penalty weight means something different in two cohorts whose weight columns differ in scale; under `effective_sample_size` the data term of each cohort has the size of its effective row count, so one hyperparameter value means the same in each.

## Rationale and alternatives

Kish's effective sample size is 1 when one row holds all the weight and the row count when the weights are equal. Normalizing weights to sum to the row count is the common alternative; it treats a cohort dominated by a few heavy rows as if every row counted. Normalizing to sum to one makes the strength of a fixed penalty grow with the size of the cohort. Neither was implemented.

## Limitations and failure behavior

- `n_eff` measures concentration of the weights. It is not a count of independent observations and it is not used for any inference.
- A hyperparameter tuned under one scheme does not carry to the other.
- The weights are taken as given: no winsorizing, no cap.

## Evidence

- Owning [weights](../../../../finstack-quant/curve_fit/src/weights.rs): `summarize`, `fitting_weights`. Validation of the column is in [data](../../../../finstack-quant/curve_fit/src/data.rs).
- Unit tests in the same file, executed: equal weights have an effective sample size of the row count; the value equals the Kish formula; it does not depend on the weight scale; raw weights are untouched; rescaled weights sum to the Kish value and keep their ratios; no rows summarize to zero.
- [Fit tests](../../../../finstack-quant/curve_fit/tests/curve_fit/fit.rs), executed: the diagnostics report the weights as given and their Kish size; scaling every weight and every `lambda` by one factor leaves the fit unchanged; a fit under `effective_sample_size` does not depend on the scale of the column. [Error tests](../../../../finstack-quant/curve_fit/tests/curve_fit/errors.rs): a zero, negative or non-finite weight names the column and the row.
- The `mgcv` fixtures use `raw` weights as prior weights, so they are evidence for how weights enter the fit, not for the rescaling.
- [Kish 1965](../../../REFERENCES.md#kish-1965-survey-sampling).

## Follow-up tracking

Pending choices and qualification work are in the [curve-fit follow-ups](../FOLLOW_UPS.md#curve-fit).
