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

Apple M5 Max, rustc 1.97.1, `bench` profile, 2026-12-13, at the commit
before the solve moved to core's pivoted factorization. Median of
Criterion's estimate. They are a record of one machine, not a threshold.
The machine was building other things through every run of that day: a
case whose code did not change read up to a quarter slower from one run to
the next, so only cases timed side by side are compared below.

| Case | Time | Per element |
| --- | --- | --- |
| `fit_coefficients/4` | 79.0 µs | |
| `fit_coefficients/8` | 160 µs | |
| `fit_coefficients/16` | 450 µs | |
| `fit_coefficients/32` | 1.47 ms | |
| `fit_coefficients/64` | 5.57 ms | |
| `fit_rows_squared/250` | 25.7 µs | 103 ns per row |
| `fit_rows_squared/1000` | 82.5 µs | 83 ns per row |
| `fit_rows_squared/4000` | 310 µs | 78 ns per row |
| `fit_rows_squared/16000` | 1.20 ms | 75 ns per row |
| `fit_rows_huber/250` | 98.6 µs | 394 ns per row |
| `fit_rows_huber/1000` | 371 µs | 371 ns per row |
| `fit_rows_huber/4000` | 1.51 ms | 378 ns per row |
| `fit_rows_huber/16000` | 6.74 ms | 421 ns per row |
| `fit_20_cohorts/squared` | 1.95 ms | |
| `fit_20_cohorts/huber` | 6.62 ms | |
| `predict_rows/1000` | 64.6 µs | 65 ns per row |
| `predict_rows/10000` | 635 µs | 64 ns per row |
| `predict_rows/100000` | 6.65 ms | 66 ns per row |
| `value_nodes/6` | 0.36 µs | |
| `value_nodes/10` | 1.23 µs | |
| `value_nodes/18` | 4.98 µs | |
| `value_nodes/34` | 22.9 µs | |
| `value_nodes/66` | 119 µs | |
| `value_20_cohorts/base` | 1.29 µs | |
| `value_20_cohorts/with_level` | 1.30 µs | |

Cost is linear in rows under squared loss and in prediction. Under the
Huber loss the cost per row rises from 371 ns to 421 ns between 1,000 and
16,000 rows: the scale is a weighted median, which sorts the residuals.
Doubling the coefficient count at 2,000 rows multiplies the time by 2.0,
2.8, 3.3 and 3.8, toward the four of an assembly that is `O(n p^2)`. The
factor is not what grows: at 64 coefficients it is under half a percent of
the fit (see "Where the time goes").

**The first record, and what changed since.** The table first recorded
here, on 2026-12-12 and 13 before joint fits were built, read 1.73 ms for
`fit_coefficients/64`, 869 µs for `fit_rows_squared/16000`, and 1.29 ms and
4.23 ms for `fit_20_cohorts`. Since the joint fit, the assembly places each
product through its block's column map, where it had been a plain loop
over the row, and those cases take 3.2, 1.4, 1.5 and 1.6 times as long.
The same record put tabulating each converged cohort at fit time at 3 µs
on the smallest case, `fit_rows_squared/250`.

**The move to core's pivoted factorization (2026-12-13).** The solve chose
its elimination order in a loop of the crate's own and then factored the
reordered matrix with core. It now makes one pass of core's
`cholesky_pivoted`. The build before and the build after were timed in
turn, twice each, in one session:

| Case | Before | After |
| --- | ---: | ---: |
| `fit_coefficients/64` | 5.73, 5.90 ms | 5.68, 5.73 ms |
| `fit_rows_huber/16000` | 8.74, 6.85 ms | 6.68, 6.81 ms |
| `fit_20_cohorts/huber` | 6.80, 6.87 ms | 7.45, 6.88 ms |
| `fit_joint_cohorts/independent_huber/20` | 7.37, 7.07 ms | 6.81, 6.90 ms |
| `fit_joint_cohorts/joint_squared/40` | 26.5, 25.7 ms | 18.6, 19.6 ms |
| `fit_joint_cohorts/joint_huber/20` | 24.7, 24.6 ms | 13.7, 13.1 ms |
| `fit_joint_cohorts/joint_huber/40` | 123, 132 ms | 51.8, 45.4 ms |
| `fit_constrained_cohorts/ordered_squared/5` | 4.54, 4.39 ms | 4.33, 4.32 ms |
| `fit_constrained_cohorts/ordered_huber/5` | 12.4, 12.5 ms | 12.3, 12.5 ms |
| `fit_constrained_cohorts/ordered_squared/20` | 107, 101 ms | 108, 102 ms |
| `fit_constrained_cohorts/ordered_huber/20` | 484, 476 ms | 472, 471 ms |
| `predict_rows/10000` | 626, 648 µs | 649, 648 µs |

A joint fit of 163 coefficients under the Huber loss takes a little over
half the time it took, and one of 323 under two fifths; under squared loss
at 323 it takes three quarters. A system of eleven coefficients, and a fit
whose time is in the constrained solves, did not move. The counts the run
prints before timing (the reweighted solves of small cohorts, and the
rows, binding rows and solves of the constrained fits) are the same line
for line.

**Where the time goes.** The fits were timed again on 2026-12-13, after
the move, with timers around each step. The timers are not in the tree.
Percent of one fit; a dash is a step the case does not take.

| Case | Read the table | Design rows | Assembly for the scaling | Assembly in the solves | Factor | Scale | Degrees of freedom | Constrained solves | Tabulate |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fit_rows_squared/16000` | 8 | 17 | 35 | 35 | 0.1 | – | 0.1 | – | 0.4 |
| `fit_coefficients/64` | 0.3 | 2 | 45 | 45 | 0.4 | – | 2 | – | 3 |
| `fit_rows_huber/16000` | 2 | 3 | 6 | 45 | 0.1 | 39 | 0 | – | 0.1 |
| `fit_20_cohorts/squared` | 18 | 21 | 26 | 25 | 1 | – | 1 | – | 4 |
| `fit_20_cohorts/huber` | 5 | 7 | 7 | 54 | 2 | 18 | 0.4 | – | 1 |
| `fit_joint_cohorts/joint_squared/40` | 7 | 5 | 6 | 6 | 7 | – | 67 | – | 1 |
| `fit_joint_cohorts/joint_huber/40` | 3 | 2 | 2 | 26 | 28 | 6 | 27 | – | 0.3 |
| `fit_constrained_cohorts/ordered_squared/20` | 0.4 | 0.4 | 0.5 | 0.5 | 0.2 | – | 1 | 96 | 0.1 |
| `fit_constrained_cohorts/ordered_huber/20` | 0.1 | 0.1 | 0.1 | 2 | 0.6 | 0.3 | 0.3 | 96 | 0 |

- **The matrix is assembled once more than it is solved.** The scaling is
  taken from the diagonal of the matrix at unit robustness weights, and
  the whole matrix is assembled to read it. Under squared loss that is
  half of the assembly.
- **Assembly is most of a fit that has no constraint.** Seven tenths of a
  squared-loss fit of 16,000 rows, nine tenths at 64 coefficients, and
  half to three fifths of a Huber fit of one cohort or of twenty.
- **The scale is two sorts a call.** It is called once for each solve of
  the burn-in and once before it: 39 percent of a Huber fit of 16,000
  rows, 24 percent at 250.
- **The degrees of freedom are one solve per coefficient.** At 323
  coefficients they take 12.5 ms against 1.2 ms for the factorization.
- **A constrained solve is the library's.** Nine tenths of a constrained
  fit is inside it; whitening the rows is 4 percent and building the
  program 2.
- **Reading the table finds each row's cohort by walking the declared
  list.** 14 ns a row at 5 cohorts, 41 at 20 and 64 at 40. In
  `predict_rows/100000` it is half of the call: 37 ns a row to read and
  35 to predict.

**Reading a published curve.** `value` rebuilds the interpolation basis of
the cohort on each call, a dense factorization of the node count. Each
near-doubling of the nodes multiplies the time by 3.4, 4.0, 4.6 and 5.2,
between the square and the cube. A cohort of eight knots has ten nodes and
reads in about a microsecond; finding the last of 20 cohorts and adding a
level cost nothing measurable beside it. No cache and no batch read were
built: the published curve is plain data equal to its stored form.

**Joint fits.** Timed on 2026-12-13 after the move. The cases of 20 and 40
cohorts that the table of the move lists are the mean of its two runs; the
others are one run.

| Cohorts | Joint coefficients | Independent, squared | Joint, squared | Independent, Huber | Joint, Huber |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 5 | 43 | 0.47 ms | 0.50 ms | 1.69 ms | 1.91 ms |
| 20 | 163 | 1.95 ms | 4.37 ms | 6.9 ms | 13.4 ms |
| 40 | 323 | 4.62 ms | 19.1 ms | 15.4 ms | 48.6 ms |

The independent fits grow in proportion to the cohort count. The joint fit
is one dense system: doubling its coefficients from 163 to 323 multiplies
the time by 4.4 under squared loss and 3.6 under Huber, between the square
and the cube of the count. At 323 coefficients the factorization is 1.2 ms
a solve and the assembly 1.1 ms, and the degrees of freedom, taken once,
are 12.5 ms: two thirds of the squared-loss fit and a quarter of the Huber
fit. No sparse factorization was built; the block structure a joint system
has when few terms are shared would be the place to start if one were
needed.

**Constrained fits.** Timed on 2026-12-13 after the move; the ordered fits
are the second runs of its table and the joint fits those of the table
above. A stepped grid holds both ends of its range, and each row is
whitened by core's triangular solve. The cohorts are drawn from one curve,
so the order the ladder asks for is not in the data and rows bind along
the whole range.

| Cohorts | Coefficients | Rows | Binding, squared / Huber | Joint, squared | Ordered, squared | Joint, Huber | Ordered, Huber | Reweighted solves, joint / ordered Huber |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 5 | 43 | 112 | 15 / 15 | 0.50 ms | 4.32 ms | 1.91 ms | 12.5 ms | 8 / 10 |
| 20 | 163 | 532 | 229 / 236 | 4.37 ms | 102 ms | 13.4 ms | 471 ms | 11 / 15 |

A constrained fit is the unconstrained fit plus the constrained solves.
Under squared loss there is one: about 3.7 ms at 43 coefficients and 112
rows and about 98 ms at 163 coefficients and 532 rows, 26 times as much for
3.8 times the coefficients and 4.8 times the rows. Under the Huber loss
there is one more for each reweighting that follows the unconstrained fit,
three and five constrained solves here, and the whole fit takes 6.5 and 35
times the unconstrained one. The solver is started from nothing at each
reweighting; no warm start was built. A fit whose rows the unconstrained
curves already satisfy pays for evaluating the rows only.

The whitening loops the crate had before it took core's triangular solves
gave, in one session on 2026-12-13, 4.16 ms and 12.1 ms for the ordered
fits of 5 cohorts against 4.29 ms and 12.4 ms with core's: about 3 percent
at 5 cohorts, and nothing measurable at 20.

**Parallel cohort fitting is not proposed.** The plan proposes it to the
owner only if the serial 20-cohort fit exceeds 250 ms, itself a proposed
threshold. The fit takes 6.6 ms under Huber loss, about a fortieth of it.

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
| 12 | 4 | 3 | 34 |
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

Twelve rows on four knots with three outliers took 17 solves until
2026-12-13. The weights of these cohorts are 1, 2 and 3 in turn, which on
twelve rows puts half the weight on six of them exactly, and the weighted
median of the scale decides such a tie by the rounding of its sums. On
that day the sums changed their order: the scale of this cohort went from
51.4 to 36.1 and its count from 17 to 34. Three more of the six cohorts of
twelve rows changed their scale and kept their count; the other 26 are as
they were. See
[CURVE-FIT-004](../../../docs/decisions/financial/curve-fit/04-huber-scale-threshold-and-reweighting.md).

The loop converges linearly, so the count grows with the logarithm of the
tolerance. The slowest case needs 65 solves at a tolerance of 1e-4, 117 at
1e-6, 169 at 1e-8, 221 at 1e-10 and 273 at 1e-12: about 26 solves for each
two decades. A budget is therefore a bound chosen for a tolerance and a kind
of data, not a guarantee. A cohort that exhausts it is reported as
`not_converged` and is not predicted; it is not an error.

These cases are synthetic. They say nothing about how many solves a given
data set needs.
