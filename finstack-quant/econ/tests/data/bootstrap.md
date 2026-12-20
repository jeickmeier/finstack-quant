# Independent bootstrap controls

The two JSON files freeze ten complete coefficient and uncertainty controls.
The first row of each draw table is the unsampled original, with empty indices.
Subsequent rows store zero-based source positions **in draw order**, including
all repeated rows. Nothing in a test or benchmark recomputes a reference fit.
The two historical 99-draw inputs preserve the original 144-row panel and the
same production call boundaries. Conditioning, observation count, cluster count
and replication count then change separately.

## Independent construction

Inputs were prepared outside the test runner with Python binary64 arithmetic.
For zero-based row `i`, use `t = i + 1`, `a = sin(0.29 t)`, `b = cos(0.41 t)`
and `shock = 0.4 sin(0.37 floor(i/3)) + 0.24 cos(0.74 t)`. The response is
`0.9 + 0.7 a - 0.45 b + shock`, plus 2 on rows divisible by 17. The collinear
case replaces `b` with `a + 0.05 b` in both predictors and response. The
bounded case replaces the shock and outliers with alternating +0.35 and −0.35.
The heavy-tail case adds 3 to the shock on rows divisible by 3. Each cluster
contains one contiguous equal-size block in the frozen panel.

NumPy 2.5.5 PCG64 generated draws from seed 42, stream 0, using increment 1
and initial internal state `(43 * 0x2360ED051FC65DA44385DF649FCCF645 + 1) mod 2^128`.
For each population of size k, all raw words were checked against the unbiased
rejection boundary before reduction modulo k. The quantile design draws rows.
Each Huber design draws entire clusters in sampled order, preserving member
order within each selected cluster.

* SciPy 1.18.1 HiGHS solved the primal 10th percentile linear program with
  free intercept and slopes, one nonnegative residual pair per observation,
  equality constraints and positive/negative penalties 0.1 and 0.9.
  The stored update count is zero because the LP uses no IRLS updates.
  Diagnostic output records the actual interior-point iterations separately.
* NumPy least squares solved the initial fit and subsequent row-whitened
  designs. Each step used the Type-7 median absolute residual about zero
  divided by 0.6744897501960817, Huber tuning 1.345 and a 100-update limit.
  Every fitted value and the scale had to change by at most 1e−8 times
  the preceding scale. The original Huber case reproduces the historical
  schedule of 100 initial and 1,220 weighted decompositions, draw by draw.
* NumPy sample standard deviations used one lost degree of freedom and
  percentile intervals used the 2.5th and 97.5th linear quantiles, excluding
  the original fit. The archived absolute 1e−6 comparison budget covers
  iterative stopping and distinct primal/dual LP solvers. Row selections,
  failures, Huber update counts and factorization counts must match exactly.

## Replay

Use `mise run rust-test-filter -- finstack-quant-econ bootstrap_profile`.

| File | SHA-256 |
| --- | --- |
| bootstrap.json | 43451c6f8e38bd2a7b5788ce5ba5e045bb1adcc402168b402a9d6e42f9c87b4f |
| bootstrap_variants.json | f591aca21769f2863d4b2759537d5658169c79526c12f8119c30b7269a9dbc4e |
