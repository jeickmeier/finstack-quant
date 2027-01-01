# finstack-quant-curve_fit benchmarks

One Criterion target, `curve_fit_fit`, and one heap target, `memory`, registered
in [`../Cargo.toml`](../Cargo.toml) with `harness = false`. The crate sets
`autobenches = false`, so a new file here is inert until it is added as a
`[[bench]]` target.

```sh
mise run rust-bench-crate -- finstack-quant-curve_fit curve_fit_fit
```

Before timing, the run prints how many reweighted solves small Huber cohorts
take, and what the constrained fits come to: their rows, how many bind and
how many solves they take. `--filter report` prints those tables alone.

Every input is built in the bench. Before timing, a case checks only that each
cohort converged and each constraint was enforced. The fitted values are checked
in the crate's tests and in [`goldens/`](../../../goldens/README.md).

## Groups

| Group | Sizes | Measures |
| --- | --- | --- |
| `fit_coefficients` | 4 / 8 / 16 / 32 / 64 knots at 2,000 rows, squared loss | Growth in the coefficient count: assembly is `O(n p^2)` and the dense factor `O(p^3)` |
| `fit_rows_squared` | 250 / 1,000 / 4,000 / 16,000 rows at 8 knots | One assembly and one solve; ns per row should stay flat |
| `fit_rows_huber` | The same rows, with one row in 25 moved off the curve | The reweighting loop; ns per row should stay flat |
| `fit_huber_conditioning` | 40 rows at 8 knots, clean and with one row in four moved off the curve | The reweighting loop where only the number of solves differs |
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

## Memory

`memory` reports the peak heap bytes and the number of allocations of four large
cases. Each has the id and the input of the timed case.

| Case | Measured call |
| --- | --- |
| `fit_rows_squared/16000` | `fit`, 16,000 pooled rows on 8 knots |
| `fit_joint_cohorts/joint_huber/40` | `fit`, 40 cohorts of 500 rows as one dense system |
| `fit_constrained_cohorts/ordered_huber/20` | `fit`, 20 cohorts of 500 rows held in order |
| `predict_rows/100000` | `predict`, 100,000 rows over 20 cohorts |

To compare two revisions, save the output of each and compare the files:

```sh
mise run rust-bench-memory -- finstack-quant-curve_fit > before.txt
# change the code
mise run rust-bench-memory -- finstack-quant-curve_fit > after.txt
diff before.txt after.txt
```

The peak includes the result of the call but not its input. The task runs on one
thread, so an unchanged revision prints the same numbers again. The target's
allocator is slow, so it measures no time.

## Recorded numbers

Apple M5 Max, rustc 1.97.1, `bench` profile, 2026-12-13. Median of
Criterion's estimate over three runs. They are a record of one machine,
not a threshold. The machine was building other things through every run
of that day: a case whose code did not change read up to a quarter slower
from one run to the next, so only cases timed side by side are compared.

On that day the owner had the costs this file had measured removed (see
"The cost changes of 2026-12-13"). "Before" is the build at the commit
before the first of those changes and "after" the build at the last; the
two were run in turn, case by case, three times.

| Case | Before | After | After / before | Per element, after |
| --- | ---: | ---: | ---: | --- |
| `fit_coefficients/4` | 87.1 µs | 72.8 µs | 0.84 |  |
| `fit_coefficients/8` | 170 µs | 122 µs | 0.72 |  |
| `fit_coefficients/16` | 522 µs | 204 µs | 0.39 |  |
| `fit_coefficients/32` | 1.54 ms | 363 µs | 0.24 |  |
| `fit_coefficients/64` | 5.63 ms | 1.03 ms | 0.18 |  |
| `fit_rows_squared/250` | 26.1 µs | 17.6 µs | 0.67 | 70 ns per row |
| `fit_rows_squared/1000` | 83.5 µs | 50.3 µs | 0.60 | 50 ns per row |
| `fit_rows_squared/4000` | 333 µs | 181 µs | 0.54 | 45 ns per row |
| `fit_rows_squared/16000` | 1.24 ms | 710 µs | 0.57 | 44 ns per row |
| `fit_rows_huber/250` | 101 µs | 70.9 µs | 0.70 | 284 ns per row |
| `fit_rows_huber/1000` | 377 µs | 244 µs | 0.65 | 244 ns per row |
| `fit_rows_huber/4000` | 1.52 ms | 929 µs | 0.61 | 232 ns per row |
| `fit_rows_huber/16000` | 6.88 ms | 3.71 ms | 0.54 | 232 ns per row |
| `fit_20_cohorts/squared` | 2.08 ms | 1.04 ms | 0.50 |  |
| `fit_20_cohorts/huber` | 7.33 ms | 3.69 ms | 0.50 |  |
| `fit_joint_cohorts/independent_squared/5` | 453 µs | 240 µs | 0.53 |  |
| `fit_joint_cohorts/joint_squared/5` | 488 µs | 262 µs | 0.54 |  |
| `fit_joint_cohorts/independent_huber/5` | 1.78 ms | 941 µs | 0.53 |  |
| `fit_joint_cohorts/joint_huber/5` | 2.06 ms | 1.15 ms | 0.56 |  |
| `fit_joint_cohorts/independent_squared/20` | 2.7 ms | 1.35 ms | 0.50 |  |
| `fit_joint_cohorts/joint_squared/20` | 3.76 ms | 1.56 ms | 0.42 |  |
| `fit_joint_cohorts/independent_huber/20` | 8.43 ms | 3.92 ms | 0.46 |  |
| `fit_joint_cohorts/joint_huber/20` | 13.9 ms | 8.71 ms | 0.63 |  |
| `fit_joint_cohorts/independent_squared/40` | 5.55 ms | 2.13 ms | 0.38 |  |
| `fit_joint_cohorts/joint_squared/40` | 18.4 ms | 6.09 ms | 0.33 |  |
| `fit_joint_cohorts/independent_huber/40` | 13.9 ms | 6.93 ms | 0.50 |  |
| `fit_joint_cohorts/joint_huber/40` | 44.8 ms | 25.3 ms | 0.56 |  |
| `fit_constrained_cohorts/ordered_squared/5` | 4.43 ms | 4.25 ms | 0.96 |  |
| `fit_constrained_cohorts/ordered_huber/5` | 12.1 ms | 11.3 ms | 0.93 |  |
| `fit_constrained_cohorts/ordered_squared/20` | 103 ms | 100 ms | 0.97 |  |
| `fit_constrained_cohorts/ordered_huber/20` | 474 ms | 461 ms | 0.97 |  |
| `predict_rows/1000` | 64.6 µs | 37.7 µs | 0.58 | 38 ns per row |
| `predict_rows/10000` | 640 µs | 375 µs | 0.59 | 38 ns per row |
| `predict_rows/100000` | 6.51 ms | 3.81 ms | 0.58 | 38 ns per row |
| `value_nodes/6` | 0.36 µs | not timed again | | |
| `value_nodes/10` | 1.23 µs | not timed again | | |
| `value_nodes/18` | 4.98 µs | not timed again | | |
| `value_nodes/34` | 22.9 µs | not timed again | | |
| `value_nodes/66` | 119 µs | not timed again | | |
| `value_20_cohorts/base` | 1.29 µs | not timed again | | |
| `value_20_cohorts/with_level` | 1.30 µs | not timed again | | |

The `value_*` cases read a published curve; no change of that day reaches
them, and their numbers are those recorded before the move to core's
pivoted factorization.

Cost is linear in rows under both losses and in prediction. Under the
Huber loss the cost per row had risen from 371 ns to 421 ns between 1,000
and 16,000 rows, because the scale sorted the residuals; it is now flat
from 4,000 rows. Doubling the coefficient count at 2,000 rows multiplies
the time by 1.7, 1.7, 1.8 and 2.8: below 32 coefficients the design rows
and the tabulation, which grow with the count and not its square, are as
much of the fit as the assembly.

The three runs of a case were not equally quiet. `fit_coefficients/8` read
101, 122 and 152 µs after the changes and
`fit_joint_cohorts/joint_huber/20` 7.3, 12.0 and 8.7 ms; an earlier round
of the same day gave 106 µs and 7.9 ms for them. The ratio column is of
medians and is good to about a tenth.

**The first record, and what changed since.** The table first recorded
here, on 2026-12-12 and 13 before joint fits were built, read 1.73 ms for
`fit_coefficients/64`, 869 µs for `fit_rows_squared/16000`, and 1.29 ms and
4.23 ms for `fit_20_cohorts`. With the joint fit, the assembly placed each
product through its block's column map, where it had been a plain loop
over the row, and those cases rose to 5.57 ms, 1.20 ms, 1.95 ms and
6.62 ms. After the cost changes they read 1.03 ms, 710 µs, 1.04 ms and
3.69 ms, below the first record; those three sets of numbers are from
different sessions. The same first record put tabulating each converged
cohort at fit time at 3 µs on the smallest case, `fit_rows_squared/250`.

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

**The cost changes of 2026-12-13.** Timers around each step of a fit, not
in the tree, had shown five steps that cost more than they needed to. Each
was changed in a commit of its own. The first two change no number of a
fit of one cohort; what the others moved is in the decision records.

| Step | Before | After | What a fit can see |
| --- | --- | --- | --- |
| The scaling of the normal equations | The whole matrix was assembled at unit robustness weights to read its diagonal: half of the assembly of a squared-loss fit | The diagonal is accumulated alone, 7 percent of the fit at most | Nothing: the same products in the same order |
| The assembly | Each product was placed through its block's column map | Each block is summed densely and placed once | Nothing for one cohort; a joint fit with a shared term moves in its last digits, because an entry between shared coefficients is added block by block ([CURVE-FIT-007](../../../docs/decisions/financial/curve-fit/07-joint-fits-and-shared-terms.md)) |
| The degrees of freedom | One call of core's solve per coefficient: 12.5 ms at 323 coefficients | One call of core's `cholesky_solve_many`, which skips the zeros of the factor: 2.7 ms | The last digits of the degrees of freedom ([CURVE-FIT-005](../../../docs/decisions/financial/curve-fit/05-penalized-solve-and-identifiability.md)) |
| The scale of the Huber loss | Two sorts of the residuals a call: 2.6 ms of a fit of 16,000 rows | A weighted median by selection: 1.0 ms | The median where the weight on its two sides ties to rounding, which is common for weights that are multiples of one number: see "Iteration counts" below and [CURVE-FIT-004](../../../docs/decisions/financial/curve-fit/04-huber-scale-threshold-and-reweighting.md) |
| Finding a row's cohort | A walk of the declared list for every row: 14 ns a row at 5 cohorts, 41 at 20, 64 at 40 | One lookup in core's hash map: 10 to 12 ns a row at any count | Nothing |

Two of the changes were first made another way. An explicit inverse of the
factor gave the degrees of freedom in 2.3 ms and was not kept: it is not
the solves the accepted rule names, and it was the farthest from the exact
value on a system near the pivot threshold. A search of the sorted cohort
labels replaced the walk for one commit: timed on its own it was slower
than the walk below about twenty cohorts (a prediction took about 54 ns a
row at 5 cohorts against about 44), because each step of a bisection waits
for the string comparison before it. The hash map takes 37 to 41 ns a row
at 2, 5, 20 and 40 cohorts, where the walk took 40 to 86.

The median by selection alone, timed in turn against the build before it:
`fit_rows_huber/16000` from 5.3 ms to 3.6 ms, `fit_rows_huber/250` from
77 µs to 70 µs, `fit_20_cohorts/huber` from 4.4 ms to 4.1 ms.

A constrained fit did not move: its time is in the library's solve. The
counts the run prints before timing are the same line for line, except
one count of the small Huber cohorts, which the median changed.

**Where the time goes.** The fits were timed again on 2026-12-13 after the
changes, with the timers put back and removed again. Percent of one fit; a
dash is a step the case does not take. The table this one replaces is in
the file's history; where a step changed, the bullets give both numbers.

| Case | Read the table | Design rows | Diagonal for the scaling | Assembly in the solves | Factor and solve | Scale | Degrees of freedom | Constrained solves | Tabulate |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fit_rows_squared/16000` | 15 | 34 | 7 | 39 | 0.1 | – | 0 | – | 0.5 |
| `fit_coefficients/64` | 1 | 10 | 2 | 52 | 2 | – | 3 | – | 18 |
| `fit_rows_huber/16000` | 3 | 7 | 1 | 53 | 0.1 | 28 | 0 | – | 0.1 |
| `fit_20_cohorts/squared` | 13 | 43 | 4 | 25 | 2 | – | 1 | – | 9 |
| `fit_20_cohorts/huber` | 4 | 11 | 1 | 50 | 4 | 20 | 0.3 | – | 2 |
| `fit_joint_cohorts/joint_squared/40` | 4 | 14 | 1 | 8 | 22 | – | 47 | – | 3 |
| `fit_joint_cohorts/joint_huber/40` | 1 | 4 | 0.3 | 22 | 59 | 6 | 4 | – | 0.7 |
| `fit_constrained_cohorts/ordered_squared/20` | 0.1 | 0.4 | 0 | 0.2 | 0.2 | – | 0.3 | 98 | 0.1 |
| `fit_constrained_cohorts/ordered_huber/20` | 0 | 0.1 | 0 | 0.8 | 0.7 | 0.2 | 0 | 98 | 0 |

Under the Huber loss a further 3 to 7 percent goes to the residuals and
the robustness weights of each reweighting, which the table does not list.

- **The matrix is assembled once per solve and no more.** The diagonal for
  the scaling had been 35 percent of a squared-loss fit of 16,000 rows and
  45 percent at 64 coefficients.
- **Assembly is still the largest step of a fit of one cohort.** Two
  fifths of a squared-loss fit of 16,000 rows and half of a Huber fit,
  where it had been seven tenths and half with the scaling counted. What
  is left is the products themselves: `O(n p^2)`.
- **Building the design rows is now a third of a squared-loss fit.** Its
  time did not change; the steps around it shrank. It was not looked into.
- **The scale is a selection.** It is called once for each solve of the
  burn-in and once before it, and its time includes the residuals it is
  taken from: 28 percent of a Huber fit of 16,000 rows where it had been
  39, and 25 percent at 250 rows where it had been 24 of a longer fit.
- **The degrees of freedom are one pass over the factor.** At 323
  coefficients they take 2.7 ms against 1.2 ms for the factorization. That
  is still 47 percent of the squared-loss joint fit of 40 cohorts.
- **A joint Huber fit is now mostly factorizations.** Eleven of them, with
  their solves, are 59 percent of the fit at 323 coefficients. They are
  dense.
- **A constrained solve is the library's.** Nine tenths of a constrained
  fit is inside it; whitening the rows is 4 percent and building the
  program 2.
- **Reading the table is 10 to 12 ns a row** at 5, 20 and 40 cohorts. In
  `predict_rows/100000` it is a fifth of the call: 7 ns a row to read and
  31 to predict, where it had been 37 and 35.
- **Tabulating for publication** is 18 percent of a fit at 64
  coefficients and 9 percent of twenty cohorts under squared loss. It was
  not looked into.

**Reading a published curve.** `value` rebuilds the interpolation basis of
the cohort on each call, a dense factorization of the node count. Each
near-doubling of the nodes multiplies the time by 3.4, 4.0, 4.6 and 5.2,
between the square and the cube. A cohort of eight knots has ten nodes and
reads in about a microsecond; finding the last of 20 cohorts and adding a
level cost nothing measurable beside it. No cache and no batch read were
built: the published curve is plain data equal to its stored form.

**Joint fits.** The "after" column of the recorded numbers.

| Cohorts | Joint coefficients | Independent, squared | Joint, squared | Independent, Huber | Joint, Huber |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 5 | 43 | 0.24 ms | 0.26 ms | 0.94 ms | 1.15 ms |
| 20 | 163 | 1.35 ms | 1.56 ms | 3.9 ms | 8.7 ms |
| 40 | 323 | 2.13 ms | 6.09 ms | 6.9 ms | 25.3 ms |

The independent fits grow in proportion to the cohort count. The joint fit
is one dense system: doubling its coefficients from 163 to 323 multiplies
the time by 3.9 under squared loss and 2.9 under Huber, between the square
and the cube of the count. At 323 coefficients the factorization is 1.2 ms
a solve and the assembly 0.5 ms, and the degrees of freedom, taken once,
are 2.7 ms: just under half of the squared-loss fit and 4 percent of the
Huber fit. No sparse factorization was built; the block structure a joint
system has when few terms are shared would be the place to start if one
were needed.

Before the cost changes the same table read 0.47, 0.50, 1.69 and 1.91 ms
at 5 cohorts, 1.95, 4.37, 6.9 and 13.4 ms at 20, and 4.62, 19.1, 15.4 and
48.6 ms at 40.

**Constrained fits.** The "after" column of the recorded numbers. A
stepped grid holds both ends of its range, and each row is whitened by
core's triangular solve. The cohorts are drawn from one curve, so the
order the ladder asks for is not in the data and rows bind along the whole
range.

| Cohorts | Coefficients | Rows | Binding, squared / Huber | Joint, squared | Ordered, squared | Joint, Huber | Ordered, Huber | Reweighted solves, joint / ordered Huber |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 5 | 43 | 112 | 15 / 15 | 0.26 ms | 4.25 ms | 1.15 ms | 11.3 ms | 8 / 10 |
| 20 | 163 | 532 | 229 / 236 | 1.56 ms | 100 ms | 8.7 ms | 461 ms | 11 / 15 |

A constrained fit is the unconstrained fit plus the constrained solves.
Under squared loss there is one: by the timers about 3.6 ms at 43
coefficients and 112 rows and about 99 ms at 163 coefficients and 532
rows, 27 times as much for 3.8 times the coefficients and 4.8 times the
rows. Under the Huber loss there is one more for each reweighting that
follows the unconstrained fit, three and five constrained solves here, and
the whole fit takes 10 and 53 times the unconstrained one. Those multiples
were 6.5 and 35 before the cost changes, which shortened the unconstrained
fit and left the constrained solves as they were. The solver is started
from nothing at each reweighting; no warm start was built. A fit whose
rows the unconstrained curves already satisfy pays for evaluating the rows
only.

The whitening loops the crate had before it took core's triangular solves
gave, in one session on 2026-12-13, 4.16 ms and 12.1 ms for the ordered
fits of 5 cohorts against 4.29 ms and 12.4 ms with core's: about 3 percent
at 5 cohorts, and nothing measurable at 20.

**The Python host.** Not a Criterion case: `fit` and `predict` called
from Python on a release build of the extension, with the shapes above,
median of 15 to 40 calls, on 2026-12-13. A host call builds the table from
the frame before the Rust call, which the Rust column does not. "Before"
is the performance review of that day; "after" follows the cost changes,
two of which are in the binding.

| Call | Rust, after | Polars, before | Polars, after | pandas, before | pandas, after | Arrow table, before | Arrow table, after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `fit`, pooled, 250 rows | 18 µs | 134 µs | 114 µs | 73 µs | 63 µs | 125 µs | 44 µs |
| `fit`, pooled, 16,000 rows | 0.71 ms | 1.30 ms | 0.80 ms | 1.27 ms | 0.76 ms | 6.14 ms | 0.75 ms |
| `fit`, 20 cohorts, 10,000 rows | 1.04 ms | 2.56 ms | 1.57 ms | 2.60 ms | 1.60 ms | 8.91 ms | 1.54 ms |
| `predict`, 1,000 rows | 38 µs | 246 µs | 144 µs | 210 µs | 155 µs | 811 µs | 126 µs |
| `predict`, 100,000 rows | 3.8 ms | 13.5 ms | 10.6 ms | 13.8 ms | 10.9 ms | 78.6 ms | 10.6 ms |

An Arrow table had been converted one Python object per cell, about
100 ns a cell for a number. The shared reader now copies a numeric column
from one buffer, as it did for Polars and pandas, and takes a string
column's cells from NumPy in one call. `predict` had converted the
response and the weights, which it does not read; it now converts the
cohort column and each term's column. From Arrow a fit of 16,000 rows
takes an eighth of the time it took and a prediction of 100,000 rows
between a seventh and an eighth. A second run of the "after" columns
agreed with the first within 5 percent, except the Polars fit of 250 rows
(126 µs).

What the host still adds is the text: a prediction of 100,000 rows spends
about 7 ms of its 10.6 ms outside the Rust call, nearly all of it building
the table. The 200,000 cells of the cohort and the currency columns are
turned from Python strings into Rust ones, about 30 ns a cell from any of
the three frames. It was not changed. A fit of 250 rows from Polars spends most of its 114 µs finding
the frame's kind and probing each column's type from Python.

**Parallel cohort fitting is not proposed.** The plan proposes it to the
owner only if the serial 20-cohort fit exceeds 250 ms, itself a proposed
threshold. The fit takes 3.7 ms under Huber loss, about a seventieth of it.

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
