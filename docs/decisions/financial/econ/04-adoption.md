# ECON-004 · Cohort and event-time treatment effects

**Decision status** — Accepted 2026-12-29. The owner approved the record as
built, including null standard errors and bounds for a cell with one treated
or one control entity.

**Implementation status** — Observed in [`did`](../../../../finstack-quant/econ/src/causal/did.rs).

**Validation status** — Evidence located in [adoption tests](../../../../finstack-quant/econ/tests/causal/did.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#causal-comparisons).

## Scope and proposed rationale

Use the [cohort-time contrast](../../../REFERENCES.md#econ-did) on an
unadjusted balanced panel with common observed dates and absorbing treatment.
Never-treated entities supply the comparison throughout. This avoids
using already-treated entities as controls when effects vary with exposure.
A causal interpretation requires no anticipation and parallel untreated
trends for each cohort and its controls.

## Calculation and inference

1. Sort the entity-period index, keeping the input rows intact. Require at
   least one treated and one never-treated entity, unique keys, finite y
   and no treatment reversals. Every first exposure g needs an observation
   at the integer period `g − 1`. Other gaps keep their calendar length.
2. For each g and observed t, compute `y(t) − y(g − 1)` for each unit.
   Subtract the mean change among never-treated units from the mean change
   in cohort g. Event time `t − g = −1` is zero by construction. Earlier
   contrasts are pre-treatment comparisons.
3. At each supported horizon average the cells using cohort sizes among
   participating cohorts. The simple effect averages all post-adoption
   cells with weights proportional to cohort size. Longer exposed histories
   therefore contribute more to this summary.
4. For each cell use the within-group centered change divided by group
   size, with a minus sign for controls and zero for other treated cohorts.
   Aggregate scores include the variation of estimated cohort shares.
   Sum entity score outer products jointly over cells, horizons and the
   simple effect. Intervals use pointwise normal critical values and
   assume independent entities with dependence allowed within each unit.
5. Report uncertainty for an estimated cell only with at least two
   never-treated controls and two entities in its adoption cohort. For
   an event or the simple effect, require this support in every cell with
   positive weight. Otherwise retain the point estimate, report null
   standard error and bounds, and give the reason in `unavailable`.
   The normalized reference at event time −1 always has zero effect,
   standard error and bounds.

## Limits and evidence

No covariate adjustment, simultaneous bands or comparison with future
adopters is selected. The labelled raw covariance remains available for
diagnostics. A single entity contributes no within-group dispersion.
Even with one unit per group, varying the empirical cohort shares can
produce positive aggregate variance. Neither a zero nor a positive
diagonal alone establishes that uncertainty is supported.
Covariance work above one billion lower-triangle products is rejected
in addition to the memory bound.

The two-period test has hand variance `2.5`. Equal cohorts with post paths
`[2, 4, 6]` and `[10, 12]` give event effects `[6, 8, 6]` and simple effect
`34/5`. These distinguish aggregation choices from a pooled regression.
The noisy covariance example records an R 4.6.1 calculation perturbing
entity weights and recomputing cohort shares. The test tolerance is
`1e-10 + 1e-8 × |expected|`.

The [direct package comparison](../../../../finstack-quant/econ/tests/golden/did_check.R)
used R 4.6.1 with did 2.5.1 and DRDID 1.4.1, a universal base period,
never-treated controls, no bootstrap and no simultaneous bands.
All 14 point estimates agreed with the independent fixture to within
5 × 10⁻¹⁴. The largest absolute difference across the 196 entries of the
joint covariance was below 2.7 × 10⁻¹⁰. The package reports unavailable
standard errors for the normalized reference periods. The check confirms
their estimates and influence columns are exactly zero before comparing
them to Econ's deterministic zero contrasts.
