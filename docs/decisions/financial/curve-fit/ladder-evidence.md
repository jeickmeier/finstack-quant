# External checks of constrained fits

This supplements [CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md).
The comparisons exercise the generic numeric toolkit. Neither the observations
nor the constraints select a production spread model.

## The 10,000-point cap

The [grid builder](../../../../finstack-quant/curve_fit/src/constraint/rows.rs)
formerly rejected a span of more than 10,000 steps. The owner confirmed
the limit of 10,000 points in item 4 and approved correcting the protected
test on 2027-01-01. The original interval from 0 to 2 at a step of
0.0002 includes indices 0 through 10,000. Its interior knot and the
inner range endpoint coincide at 1. That still leaves 10,001 points.
The original inputs now require a validation error.

The [public fit regression](../../../../finstack-quant/curve_fit/tests/curve_fit/constraints.rs)
also tests 0 through 9,999 at a unit step. The knot 5000.001 replaces
the 5000 step within the 0.009999 merge distance, leaving exactly
10,000 points. The knot 5000.5 adds a point and exceeds the cap.
An off-step inner range endpoint has the same effect. The fit now
checks the completed grid before constructing any constraint rows for
the comparison. The limit applies to stepped grids.

At a large offset, counting nominal steps can also reject a valid grid.
From 10,000,000,000,000,000 to 10,000,000,000,000,008 the spacing of
binary64 values is 2. A step of 0.0005 gives 16,000 intervals and only
five distinct coordinates. The same five are reached with the smallest
positive binary64 step. The public regression exercises both. The
builder bounds the work by enumerating representable coordinates when
steps are denser than the local spacing and the span can fit under
the cap.

## Five monthly cohorts

The [external generator](../../../../goldens/data/curve_fit/ladder_reference.R)
uses the 116 measured ozone values from R 4.6.1 `datasets::airquality`. Its
sources are the New York State Department of Conservation and the National
Weather Service. The measurements cover May through September 1973. Wind is
in mph and ozone in parts per billion (ppb). There is no valuation date.
Run `Rscript --vanilla ladder_reference.R` in the fixture directory with
mgcv 1.9-4, MASS 7.3-65, Matrix 1.7-5 and jsonlite 2.0.0.

Each month has a five-knot natural spline with curvature weight 5. The joint
model also has a shared temperature effect, split at 80 °F with ridge weight
1. All observations have unit weight. R builds the unscaled basis and
penalty with `mgcv::smoothCon`. It retains both temperature indicators,
constrains their weighted sum with an explicit row (59 cool and 57 hot)
and enters the ridge once. The production model eliminates a level. R
uses 27 coefficients and the production fit uses 26.

The [two cases](../../../../goldens/data/curve_fit/ladder_reference.json)
use the same observations and different hypothetical restrictions.

- **Union.** The ladder orders the months at the same half-hot, half-cool
  mix with a 1 ppb gap. The four independently listed grids have 10, 11,
  11 and 11 points. For May and June the span is 5.7–20.7 mph. Both inner
  ends (8 and 20.1) matter. The first 3.6 mph step lands at 9.3, just
  0.000001 from the 9.300001 knot. The knot takes precedence within the
  0.000015 merge distance. A final row requires the May hot level to exceed
  the mix by at least 25 ppb. The active-set solve by `mgcv::pcls` puts
  24 of 44 rows on their bounds, of rank 21. The generator checks primal
  feasibility, stationarity and positive multipliers on the active basis
  by QR. The shared contrast has a unique multiplier of 1247.5908799190452
  in objective units per ppb. The dependent ladder multipliers have no
  unique allocation. The largest between-point misses on the first, second
  and fourth steps are about 0.6890, 0.0647 and 0.4436 ppb.
- **Overlap.** July hot must exceed the June mix by exactly 12 ppb
  at 37 points from 8 to 14.9 mph. The 0.2 mph steps include 14, the
  9.300001 knot adds a point and the final interval ends at 14.9. The
  rows have rank five. `MASS::ginv` solves the entire equality-constrained
  stationarity system by SVD with relative cutoff `1e-12`. The system
  retains all redundant equations. Its residual must be below `1e-9`.
  The primal minimizer is unique even though equality multipliers are not.

The [Rust](../../../../goldens/rust/tests/curve_fit/ladder_reference.rs),
[Python](../../../../goldens/python/test_curve_fit_ladder.py) and
[WASM](../../../../goldens/wasm/curve_fit_ladder.test.mjs) checks compare
all 116 predictions in each case, both coordinates of every row, slacks,
binding flags, binding counts, maximum violations and the union case's
shared multiplier. Absolute allowances of `1e-7` ppb and `1e-6` objective
units per ppb allow about one part in a billion on the response and
multiplier scales for differences between the independent algorithms.
The coordinate allowance of `1e-12` mph covers binary64 step arithmetic
and resolves the close step and knot. Bindings are exact booleans under
the specified `1e-9` ppb feasibility tolerance.

## Constrained Huber convergence

A local rate follows from the stationarity equations. Take the scale
and threshold as frozen. Assume an unchanged active face in a neighborhood
of a fixed point, no residual at a clipping boundary, and a positive
definite penalized system. Write `Z` for a basis of the null space of
the active rows, `X` for the design and `P` for the penalty. At that
point let `W` contain the final observation weights including Huber
weights. Let `W_out` retain only the diagonal entries of `W` where
the residual exceeds its threshold in absolute value. Define

```text
M = Z' (X' W X + P) Z
N = Z' X' W_out X Z
```

For a perturbation of the current iterate, the differential of a clipped
weight times its residual is the weight times the differential of the
current fitted value. Unclipped weights have zero differential. Thus the
projected stationarity equation for the next iterate gives
`M d_next = N d_current` in face coordinates. The largest generalized
eigenvalue of `(N, M)` is the linearized rate in the M norm. It is at most
one because `M - N` is the sum of the projected inlier information and
penalty. A strict bound below one requires that sum to be positive
definite. This local result gives no uniform iteration budget across
changing active sets, small pivots or changing thresholds.

For example, use the R knot values and threshold of the
[existing Huber case](../../../../goldens/data/curve_fit/constrained_fit.json),
its `mgcv` basis, the null space of the eighth rising row and the 60
fixture weights. With R 4.6.1, mgcv 1.9-4 and MASS 7.3-65 the four
eigenvalues of `solve(M, N)` are approximately 0.135330, 0.098504,
0.001203 and 0.000372. This describes the neighborhood of the external
solution at the frozen threshold. It does not certify the scale rule,
the history of the preceding iterations or a production cohort.
