# finstack-quant-curve_fit benchmarks

One Criterion target, `curve_fit_fit`, registered in
[`../Cargo.toml`](../Cargo.toml) with `harness = false`. The crate sets
`autobenches = false`, so a new file here is inert until it is added as a
`[[bench]]` target.

```sh
mise run rust-bench-crate -- finstack-quant-curve_fit curve_fit_fit
```

Before timing, the run prints how many reweighted solves small Huber cohorts
take. `--filter report` prints that table alone.

## Groups

| Group | Sizes | Measures |
| --- | --- | --- |
| `fit_coefficients` | 4 / 8 / 16 / 32 / 64 knots at 2,000 rows, squared loss | Growth in the coefficient count: assembly is `O(n p^2)` and the dense factor `O(p^3)` |
| `fit_rows_squared` | 250 / 1,000 / 4,000 / 16,000 rows at 8 knots | One assembly and one solve; ns per row should stay flat |
| `fit_rows_huber` | The same rows, with one row in 25 moved off the curve | The reweighting loop; ns per row should stay flat |
| `fit_20_cohorts` | 20 cohorts of 500 rows, an 8-knot spline plus a 4-level categorical (11 coefficients a cohort) | The serial multi-cohort fit, under squared and Huber loss |
| `predict_rows` | 1,000 / 10,000 / 100,000 rows over 20 cohorts | Prediction; ns per row should stay flat |

Rows are interleaved across cohorts, so the multi-cohort cases include
gathering each cohort's rows from across the table.

## Recorded numbers

Apple M5 Max, rustc 1.97.1, `bench` profile, 2026-12-12. Median of
Criterion's estimate. They are a record of one machine, not a threshold.

| Case | Time | Per element |
| --- | --- | --- |
| `fit_coefficients/4` | 65.7 µs | |
| `fit_coefficients/8` | 115 µs | |
| `fit_coefficients/16` | 244 µs | |
| `fit_coefficients/32` | 578 µs | |
| `fit_coefficients/64` | 1.60 ms | |
| `fit_rows_squared/250` | 16.7 µs | 67 ns per row |
| `fit_rows_squared/1000` | 58.7 µs | 59 ns per row |
| `fit_rows_squared/4000` | 231 µs | 58 ns per row |
| `fit_rows_squared/16000` | 900 µs | 56 ns per row |
| `fit_rows_huber/250` | 73.7 µs | 295 ns per row |
| `fit_rows_huber/1000` | 281 µs | 281 ns per row |
| `fit_rows_huber/4000` | 1.16 ms | 290 ns per row |
| `fit_rows_huber/16000` | 5.24 ms | 328 ns per row |
| `fit_20_cohorts/squared` | 1.26 ms | |
| `fit_20_cohorts/huber` | 4.29 ms | |
| `predict_rows/1000` | 68.7 µs | 69 ns per row |
| `predict_rows/10000` | 632 µs | 63 ns per row |
| `predict_rows/100000` | 6.41 ms | 64 ns per row |

Cost is linear in rows under both losses and in prediction. Doubling the
coefficient count at 2,000 rows multiplies the time by 1.8, 2.1, 2.4 and
2.8, the passage from the `p^2` assembly to the `p^3` factor.

**Parallel cohort fitting is not proposed.** The plan proposes it to the
owner only if the serial 20-cohort fit exceeds 250 ms, itself a proposed
threshold. The fit takes 4.3 ms under Huber loss, about a sixtieth of it.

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
