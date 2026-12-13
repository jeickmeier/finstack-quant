# finstack-quant-curve_fit benchmarks

One Criterion target, `curve_fit_fit`, registered in
[`../Cargo.toml`](../Cargo.toml) with `harness = false`. The crate sets
`autobenches = false`, so a new file here is inert until it is added as a
`[[bench]]` target.

```sh
mise run rust-bench-crate -- finstack-quant-curve_fit curve_fit_fit
```

Before timing, the run prints how many reweighted solves small Huber cohorts
take, and what the constrained fits come to: their rows, how many bind and
how many solves they take. `--filter report` prints those tables alone.

## Groups

| Group | Sizes | Measures |
| --- | --- | --- |
| `fit_coefficients` | 4 / 8 / 16 / 32 / 64 knots at 2,000 rows, squared loss | Growth in the coefficient count: assembly is `O(n p^2)` and the dense factor `O(p^3)` |
| `fit_rows_squared` | 250 / 1,000 / 4,000 / 16,000 rows at 8 knots | One assembly and one solve; ns per row should stay flat |
| `fit_rows_huber` | The same rows, with one row in 25 moved off the curve | The reweighting loop; ns per row should stay flat |
| `fit_20_cohorts` | 20 cohorts of 500 rows, an 8-knot spline plus a 4-level categorical (11 coefficients a cohort) | The serial multi-cohort fit, under squared and Huber loss |
| `fit_joint_cohorts` | 5 / 20 / 40 cohorts of 500 rows with the same terms, fitted independently and jointly with the categorical shared (`8 * cohorts + 3` coefficients in one system) | The dense joint system against one system of eleven per cohort, under squared and Huber loss |
| `fit_constrained_cohorts` | The joint fits of 5 / 20 cohorts held to an order across their cohorts: an ordered ladder at the average currency mix, on a union grid of both ends of the range, every knot and every whole `x` (112 / 532 rows) | One constrained solve on top of the joint fit under squared loss, and one per reweighting under Huber loss |
| `predict_rows` | 1,000 / 10,000 / 100,000 rows over 20 cohorts | Prediction; ns per row should stay flat |
| `value_nodes` | One read of a published pooled curve of 6 / 10 / 18 / 34 / 66 nodes | The per-call cost of `PublishedCurve::value`, which rebuilds the cohort's interpolation basis |
| `value_20_cohorts` | One read of the last of 20 published cohorts of 10 nodes, with and without a named level | The cohort lookup and the effect lookup on top of the interpolation |

Rows are interleaved across cohorts, so the multi-cohort cases include
gathering each cohort's rows from across the table. Every fit case includes
tabulating each converged cohort for publishing, which a fit does whether or
not the result is published.

## Recorded numbers

Apple M5 Max, rustc 1.97.1, `bench` profile, 2026-12-13. Median of
Criterion's estimate. They are a record of one machine, not a threshold.

| Case | Time | Per element |
| --- | --- | --- |
| `fit_coefficients/4` | 69.3 µs | |
| `fit_coefficients/8` | 120 µs | |
| `fit_coefficients/16` | 248 µs | |
| `fit_coefficients/32` | 587 µs | |
| `fit_coefficients/64` | 1.73 ms | |
| `fit_rows_squared/250` | 20.0 µs | 80 ns per row |
| `fit_rows_squared/1000` | 61.2 µs | 61 ns per row |
| `fit_rows_squared/4000` | 231 µs | 58 ns per row |
| `fit_rows_squared/16000` | 869 µs | 54 ns per row |
| `fit_rows_huber/250` | 74.9 µs | 300 ns per row |
| `fit_rows_huber/1000` | 278 µs | 278 ns per row |
| `fit_rows_huber/4000` | 1.17 ms | 292 ns per row |
| `fit_rows_huber/16000` | 5.85 ms | 365 ns per row |
| `fit_20_cohorts/squared` | 1.29 ms | |
| `fit_20_cohorts/huber` | 4.23 ms | |
| `predict_rows/1000` | 58.6 µs | 59 ns per row |
| `predict_rows/10000` | 603 µs | 60 ns per row |
| `predict_rows/100000` | 5.92 ms | 59 ns per row |
| `value_nodes/6` | 0.34 µs | |
| `value_nodes/10` | 1.12 µs | |
| `value_nodes/18` | 4.79 µs | |
| `value_nodes/34` | 22.6 µs | |
| `value_nodes/66` | 113 µs | |
| `value_20_cohorts/base` | 1.17 µs | |
| `value_20_cohorts/with_level` | 1.17 µs | |

`fit_rows_huber/16000` was the one noisy case of the run: Criterion's
interval for it ran from 5.12 ms to 7.95 ms.

Cost is linear in rows under both losses and in prediction. Doubling the
coefficient count at 2,000 rows multiplies the time by 1.7, 2.1, 2.4 and
3.0, the passage from the `p^2` assembly to the `p^3` factor.

**Tabulation at fit time.** Since the run of 2026-12-12 a fit also tabulates
each converged cohort. Against that run the smallest case,
`fit_rows_squared/250`, went from 16.7 µs to 20.0 µs, and
`fit_coefficients/64` from 1.60 ms to 1.73 ms; the cases of 4,000 rows and
more did not move beyond the run-to-run difference, which the prediction
cases, unchanged in code, put at about 10%.

**Reading a published curve.** `value` rebuilds the interpolation basis of
the cohort on each call, a dense factorization of the node count. Each
near-doubling of the nodes multiplies the time by 3.3, 4.3, 4.7 and 5.0,
between the square and the cube. A cohort of eight knots has ten nodes and
reads in about a microsecond; finding the last of 20 cohorts and adding a
level cost nothing measurable beside it. No cache and no batch read were
built: the published curve is plain data equal to its stored form.

**Joint fits.** `fit_joint_cohorts` was added after the table above and
timed in a separate run, on 2026-12-13, while the machine was running other
builds: `fit_20_cohorts` read 1.97 ms and 7.01 ms in that run against the
1.29 ms and 4.23 ms above, so these are high by about a half and are a
record of the growth, not of the level.

| Cohorts | Joint coefficients | Independent, squared | Joint, squared | Independent, Huber | Joint, Huber |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 5 | 43 | 0.45 ms | 0.50 ms | 1.70 ms | 2.03 ms |
| 20 | 163 | 1.93 ms | 4.49 ms | 6.95 ms | 33.6 ms |
| 40 | 323 | 5.26 ms | 26.9 ms | 14.6 ms | 168 ms |

The independent fits grow in proportion to the cohort count. The joint fit
is one dense system: doubling its coefficients from 163 to 323 multiplies
the time by 6.0 under squared loss and 5.0 under Huber, between the square
and the cube of the count. The run was not profiled, so how the time splits
between assembling the system and factoring it is not known. A joint fit of
a few hundred coefficients costs tens to hundreds of milliseconds. No sparse
factorization was built; the block structure a joint system has when few
terms are shared would be the place to start if one were needed.

**Constrained fits.** `fit_constrained_cohorts` was timed again on
2026-12-13 after two changes of that day: a stepped grid now holds both
ends of its range, which adds two rows a comparison, and each row is
whitened by core's triangular solve. The unconstrained joint fits of the
same rows were timed in the same session beside it. The cohorts are drawn
from one curve, so the order the ladder asks for is not in the data and
rows bind along the whole range.

| Cohorts | Coefficients | Rows | Binding, squared / Huber | Joint, squared | Ordered, squared | Joint, Huber | Ordered, Huber | Reweighted solves, joint / ordered Huber |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 5 | 43 | 112 | 15 / 15 | 0.46 ms | 4.29 ms | 2.00 ms | 12.4 ms | 8 / 10 |
| 20 | 163 | 532 | 229 / 236 | 4.44 ms | 102 ms | 23.6 ms | 490 ms | 11 / 15 |

A constrained fit is the unconstrained fit plus the constrained solves.
Under squared loss there is one: about 3.8 ms at 43 coefficients and 112
rows and about 97 ms at 163 coefficients and 532 rows, 25 times as much for
3.8 times the coefficients and 4.8 times the rows. Under the Huber loss
there is one more for each reweighting that follows the unconstrained fit,
three and five constrained solves here, and the whole fit takes 6 and 21
times the unconstrained one. The solver is started from nothing at each
reweighting; no warm start was built. A fit whose rows the unconstrained
curves already satisfy pays for evaluating the rows only.

The whitening loops the crate had before it took core's triangular solves
gave, in the same session, 4.16 ms and 12.1 ms for the ordered fits of 5
cohorts and 102 ms and 490 ms for those of 20: core's solves, which check
the factor on every call, cost about 3 percent at 5 cohorts and nothing
measurable at 20.

**Parallel cohort fitting is not proposed.** The plan proposes it to the
owner only if the serial 20-cohort fit exceeds 250 ms, itself a proposed
threshold. The fit takes 4.2 ms under Huber loss, about a sixtieth of it.

## Iteration counts of small Huber cohorts

Each case is a pooled Huber fit under the loss settings of the crate
README's example (multiple 1.345, burn-in 5, tolerance 1e-8), with knots
evenly spaced over the range of `x`. Outliers sit 150 above a curve whose
noise is within 4. The count is the number of reweighted solves to
convergence, run with a budget large enough not to bind.

| Rows | Knots | Outliers | Reweighted solves |
| ---: | ---: | ---: | ---: |
| 8 | 4 | 0 | 9 |
| 8 | 4 | 1 | 10 |
| 8 | 4 | 2 | 169 |
| 8 | 8 | 0 | 19 |
| 8 | 8 | 1 | 10 |
| 8 | 8 | 2 | 84 |
| 12 | 4 | 0 | 6 |
| 12 | 4 | 1 | 8 |
| 12 | 4 | 3 | 17 |
| 12 | 8 | 0 | 9 |
| 12 | 8 | 1 | 14 |
| 12 | 8 | 3 | 9 |
| 20 | 4 | 0 | 12 |
| 20 | 4 | 2 | 14 |
| 20 | 4 | 5 | 15 |
| 20 | 8 | 0 | 19 |
| 20 | 8 | 2 | 17 |
| 20 | 8 | 5 | 43 |
| 40 | 4 | 0 | 7 |
| 40 | 4 | 5 | 15 |
| 40 | 4 | 10 | 17 |
| 40 | 8 | 0 | 6 |
| 40 | 8 | 5 | 25 |
| 40 | 8 | 10 | 13 |
| 80 | 4 | 0 | 6 |
| 80 | 4 | 11 | 18 |
| 80 | 4 | 20 | 11 |
| 80 | 8 | 0 | 6 |
| 80 | 8 | 11 | 46 |
| 80 | 8 | 20 | 16 |

The largest count is 169, for eight rows of which two are outliers. The
crate README's example sets `max_iterations` to 400, more than twice that.

The loop converges linearly, so the count grows with the logarithm of the
tolerance. The slowest case needs 65 solves at a tolerance of 1e-4, 117 at
1e-6, 169 at 1e-8, 221 at 1e-10 and 273 at 1e-12: about 26 solves for each
two decades. A budget is therefore a bound chosen for a tolerance and a kind
of data, not a guarantee. A cohort that exhausts it is reported as
`not_converged` and is not predicted; it is not an error.

These cases are synthetic. They say nothing about how many solves a given
data set needs.
