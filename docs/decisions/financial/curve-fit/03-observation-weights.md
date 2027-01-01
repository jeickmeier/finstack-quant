# CURVE-FIT-003: Observation weights: raw, and rescaled to the Kish effective sample size

**Decision status:** Accepted 2026-12-13 — the two weight schemes, raw and rescaled to the Kish effective sample size. The owner confirmed note N2 of the [toolkit specification](../../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) as built. The original evidence was synthetic.

**Implementation status:** Both schemes are implemented. The fit checks the reportable weight sum, preserves representable normalized weights across extreme scales and propagates computation errors for unrepresentable weights.

**Validation status:** The original 2026-12-12 checks used the Kish definition. An [external smoothing comparison](scale-evidence.md) now covers both the reported size and the fitted curve. See the [qualification record](qualification.md) for execution status by host.

**Audit date / revision:** First reviewed 2026-12-12. Updated 2027-01-01 against the [source ledger](coverage.json) and [scope inventory](README.md).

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

The fit minimizes `sum_i w_i * loss(r_i) + penalty`. Multiplying all fitting weights and every penalty weight in one problem by a common factor preserves that objective's minimizer. Separate cohort factors in a joint problem can also change the relative influence of cohorts and the shares of shared terms. Under `raw` a penalty weight means something different in two cohorts whose weight columns differ in scale; under `effective_sample_size` the data term of each cohort has the size of its effective row count, so one hyperparameter value means the same in each.

## Rationale and alternatives

Kish's effective sample size is 1 when one row holds all the weight and the row count when the weights are equal. Normalizing weights to sum to the row count is the common alternative; it treats a cohort dominated by a few heavy rows as if every row counted. Normalizing to sum to one makes the strength of a fixed penalty grow with the size of the cohort. Neither was implemented.

## Limitations and failure behavior

- `n_eff` measures concentration of the weights. It is not a count of independent observations and it is not used for any inference.
- A hyperparameter tuned under one scheme does not carry to the other.
- The weights are taken as given: no winsorizing, no cap.

## Implementation and evidence, 2027-01-01

The [typed table reader](../../../../finstack-quant/core/src/table.rs) and
[training frame](../../../../finstack-quant/curve_fit/src/data.rs) validate
column types, missing cells, finiteness and positivity. At [admission](../../../../finstack-quant/curve_fit/src/fit.rs)
a non-finite raw sum fails the entire fit under either scheme. For Kish
weights, [`fitting_weights`](../../../../finstack-quant/curve_fit/src/weights.rs)
keeps the factor's exponent separate through multiplication. Three equal
weights of `1e-310` therefore give unit fitting weights even though the
common factor overflows binary64. A positive normalized weight that cannot
be represented gives a computation error. No observation is discarded.
[CURVE-FIT-005](05-penalized-solve-and-identifiability.md) covers scaling
inside the solve for both schemes.

The [fit regressions](../../../../finstack-quant/curve_fit/tests/curve_fit/fit.rs)
also use subnormal weights in ratio 1:2:1. With unit curvature penalty
the three knot values are 1.9, 3.1 and 3.9. The [SciPy reference](../../../../goldens/data/curve_fit/robust_scale.md)
gives a Kish count of 8.894736842105262 and a fitted spread of
79.6773006815 bp at tenor 8. Raw weighting gives 85.4323357534 bp.
A positive penalty makes the normalization observable. The [bond
samples](bond-sample.md) use amounts outstanding and the [USD spread
specification](../../../../finstack-quant/curve_fit/examples/usd_spreads.json)
to exercise Kish weights on actual cross-sections.

## Historical evidence

- Owning [weights](../../../../finstack-quant/curve_fit/src/weights.rs): `summarize`, `fitting_weights`. Validation of the column is in [data](../../../../finstack-quant/curve_fit/src/data.rs).
- Unit tests in the same file, executed: equal weights have an effective sample size of the row count; the value equals the Kish formula; it does not depend on the weight scale; raw weights are untouched; rescaled weights sum to the Kish value and keep their ratios; no rows summarize to zero.
- [Fit tests](../../../../finstack-quant/curve_fit/tests/curve_fit/fit.rs), executed: the diagnostics report the weights as given and their Kish size; scaling every weight and every `lambda` by one factor leaves the fit unchanged; a fit under `effective_sample_size` does not depend on the scale of the column. [Error tests](../../../../finstack-quant/curve_fit/tests/curve_fit/errors.rs): a zero, negative or non-finite weight names the column and the row.
- The `mgcv` fixtures use `raw` weights as prior weights, so they are evidence for how weights enter the fit, not for the rescaling.
- [Kish 1965](../../../REFERENCES.md#kish-1965-survey-sampling).
