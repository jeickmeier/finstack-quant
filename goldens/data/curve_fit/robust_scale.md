# Kish smoothing and Huber scale controls

[The generator](robust_scale.py) writes [four cases](robust_scale.json) from external libraries.
All three hosts read the same input tables, model specifications and targets.
The twelve synthetic observations are spreads in basis points at tenors 1 through 12, with integer frequency weights.
These are numerical examples of [CURVE-FIT-003](../../../docs/decisions/financial/curve-fit/03-observation-weights.md)
and [CURVE-FIT-004](../../../docs/decisions/financial/curve-fit/04-huber-scale-threshold-and-reweighting.md).
They have no valuation date, random seed or market calibration.

## Reference construction

- **Kish smoothing.** SciPy 1.18.1 [gaussian_kde](https://docs.scipy.org/doc/scipy/reference/generated/scipy.stats.gaussian_kde.html)
  supplies normalized weights and effective sample size. Only these two properties enter
  [make_smoothing_spline](https://docs.scipy.org/doc/scipy/reference/generated/scipy.interpolate.make_smoothing_spline.html).
  The smoothing spline uses those proportions with a total mass of 8.894736842105262,
  squared loss and a curvature penalty of 1.5. Its natural cubic space has a knot at each observation.
  At tenor 8, SciPy returns 79.6773006815 bp. Using a positive penalty makes a change in weight
  normalization visible in every host even if the reported Kish count remains correct.
- **Huber fits.** SciPy's natural cubic cardinal functions at knots 1, 4, 8 and 12
  supply the design. The curvature penalty is zero. Expanding each observation into
  its integer number of copies gives 26 rows. This frequency representation supplies
  the observation weights throughout the entire fit, including the robust scale estimate.
  [statsmodels 0.15.0 RLM](https://www.statsmodels.org/stable/generated/statsmodels.robust.robust_linear_model.RLM.fit.html)
  runs Huber regression with tuning constant 1.345. Its two-argument scale interface
  delegates to R 4.6.1 [quantile](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/quantile.html)
  with type 1 at 0.5 for the center and [mad](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/mad.html)
  with `low=TRUE` and the default factor 1.4826 for the scale. This avoids a degrees-of-freedom
  correction and any hand-coded weighted quantile or reweighting loop.
  The 13th and 14th ordered initial residuals differ, as do the middle absolute deviations.
  The scale history starts at weighted least squares. Entries 0, 1 and 5
  are the external estimates after the corresponding numbers of updates. A fresh RLM fit from
  least squares at each fixed scale gives the twelve reference predictions. The floor
  of 0.01 bp is inactive at every step. No reference estimate enters the production fit.

| Updates before freeze | Scale (bp) | Threshold (bp) | Fitted spread at tenor 8 (bp) |
| ---: | ---: | ---: | ---: |
| 0 | 6.8129130214 | 9.1633680137 | 65.0953850615 |
| 1 | 2.5487834962 | 3.4281138024 | 64.1443037626 |
| 5 | 1.7013952072 | 2.2883765537 | 63.9553003212 |

## Discriminating cases

As a second check on the design, R 4.6.1 and mgcv 1.9-4 give the following results
on the same inputs. Use `smoothCon` with `bs="cr"`, the declared knots,
`absorb.cons=FALSE` and `scale.penalty=FALSE`. For the twelve-knot case,
fit `gam(y ~ X - 1)` with that design and the curvature matrix supplied by
`paraPen` at 1.5. The weights sum to 26 and their squares sum to 76.
Prior weights of `w * 13/38` give 79.6773006815 bp at tenor 8.
Raw weights give 85.4323357534 and normalization to twelve rows gives 81.0448333079.
For the four-knot case, `lm.wfit` with raw weights followed by frequency replication
of the residuals gives a lower MAD scale of 6.8129130214 bp.
R's ordinary interpolated median and MAD give 5.9913575339 bp.
Keeping the lower center but interpolating the absolute deviations gives 7.1843068346 bp.
Keeping both lower order statistics but changing the factor to `1 / qnorm(0.75)`
gives 6.8129232159 bp. Each alternative fails its corresponding control.

The weight sum is an exact integer. The Kish size uses an absolute tolerance of
1e-12 observations for binary64 summation and normalization. The spline values,
scales and thresholds use 1e-10 bp for roundoff across the small dense and banded
solves. The Huber predictions allow 1e-9 bp for the difference between the production
relative coefficient stop of 1e-12 on levels below 100 bp and RLM's absolute
coefficient stop of 1e-12 bp. These are test tolerances for this panel.

## Reproduction

Run from the repository root with Rscript 4.6.1 on the path.

```sh
uv run --no-project --with scipy==1.18.1 --with statsmodels==0.15.0 --with numpy==2.5.5 python goldens/data/curve_fit/robust_scale.py
mise run goldens --filter curve_fit
```

The tests call public fit and prediction in
[Rust](../../rust/tests/curve_fit/robust_scale.rs),
[Python](../../python/test_curve_fit_scale.py)
and [WASM](../../wasm/curve_fit_scale.test.mjs).
The cases cover exact integer half-mass ties. Rounding of fractional weights
in row order is specific to the accepted rule and retains separate Rust coverage.
