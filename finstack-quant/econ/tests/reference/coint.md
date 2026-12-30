# Residual and panel cointegration · 2026-12-29

Stage 9.3 covers D047–D050 and relevant parts of E041, E046, E049 and
E079. The scope inventory is for MacroEconometricModels.jl 2.1.0 at
`6df1a43128650bef96b84d5391a6262bd93b30b9`. The checks use original
synthetic series. No values come from that package.

## Independent controls

Run `Rscript --vanilla finstack-quant/econ/tests/reference/coint.R` from
the repository root. The [R 4.6.1 worksheet](coint.R) uses dense kernel
matrices, QR regressions, normal equations, `cancor` and explicit panel
stacking. The [Rust controls](../coint.rs) use fixed values from that
worksheet. The absolute tolerance of 2e−8 accommodates different
factorizations of the short polynomial and break regressions. Dates,
sample lengths and rejection directions are exact.

Each time series has 16 consecutive levels. The first leg is the
dependent variable. Both series are assumed I(1) for the residual tests.
The schema examples use this first pair with a constant. The second
unit of the DOLS schema example adds the regressor to the original
outcome, increasing its measured slope by exactly one. The expected
arithmetic mean is 2.4781164854730364. The panel references in the
worksheet use a distinct second pair to exercise heterogeneous slopes.
A two-regressor control joins both regressors to the first response.
Its one-sided regressor covariance has off-diagonal entries 0.3572
and −0.7850, distinguishing the two lag orientations.

## Long-run regression and stability

- [FMOLS](https://arch.readthedocs.io/en/latest/unitroot/generated/arch.unitroot.cointegration.FullyModifiedOLS.html)
  and [CCR](https://arch.readthedocs.io/en/latest/unitroot/generated/arch.unitroot.cointegration.CanonicalCointegratingReg.html)
  first fit levels on the original rows. The joint innovations are the
  residual from the second row onward and contemporaneous regressor
  changes. Changes lose their sample means when a constant is fitted.
  All lag products use the full innovation count as divisor. The
  one-sided matrix includes lag zero and places current innovations on
  rows and lagged innovations on columns. The two-sided matrix gives
  the regression of the first innovation on the others and the Schur
  complement giving conditional variance.
- FMOLS subtracts this long-run projection from the response and
  subtracts the adjusted one-sided covariance from the mean score on
  levels. CCR transforms both legs using the contemporaneous inverse
  and the change columns of the one-sided covariance. A constant with
  Bartlett bandwidth one gives slopes 1.9578743832 and 1.9548389113.
- DOLS includes every regressor change from the oldest lag through
  the furthest lead. One of each leaves original rows 2 through 14.
  Its covariance uses the long-run residual variance and the level
  block of the full design's inverse cross-product. The original
  levels residual excludes all change terms.
- Mean-group estimates weight units equally and use the sample
  covariance of unit slopes divided by the unit count. Common-slope
  GLS uses inverse unit covariance matrices after each unit has fitted
  its own nuisance coefficients. Both covariance calculations assume
  independent units.

[Hansen Lc and Park added trends](https://cdn1.eviews.com/EViews%2012%20Users%20Guide%20II.pdf#page=335)
use FMOLS. Lc averages cumulative adjusted-score quadratic forms,
normalized by the conditional variance and instrument-free levels
cross-product. Its optional stable-null bootstrap resamples the original
pilot residuals in circular blocks conditional on the regressors.
Park uses a Wald test on every added power through the requested degree
with an asymptotic chi-square reference. Both reject in the upper tail.
Their returned residuals belong to the transformed second-stage equation.

## No-cointegration tests

- Engle–Granger uses a residual ADF without extra deterministic terms.
  A bivariate fit with a constant or trend uses the same MacKinnon
  probabilities as `engle_granger`. Other cases can use block calibration.
- [Phillips–Ouliaris](https://arch.readthedocs.io/en/latest/unitroot/generated/arch.unitroot.cointegration.phillips_ouliaris.html)
  reports left-tail Z-alpha and Z-t and upper-tail Pu and Pz. Z statistics
  adjust the DF numerator using the strict one-sided autocovariance
  of the innovations. P statistics use a levels VAR(1), its long-run
  residual covariance with the original levels count as divisor and
  the detrended levels cross-product. Without deterministic terms,
  Pz removes the initial level.
- [Gregory–Hansen](https://doi.org/10.1016/0304-4076(69)41685-7)
  searches all trimmed splits. A split is the zero-based first new
  regime row. With 25% trim the four break models each consider rows
  4 through 12. In the full regime and trend case the three minima
  occur at 12, 9 and 12. The fourth model follows the
  [trend-shift extension](https://doi.org/10.1111/j.1468-0084.1996.mp58003008.x). ADF selects the reported residual series.
  No ordinary ADF probability is attached to the search minimum.

## Panel tests and calibration

[Pedroni and Kao formulas](https://www.stata.com/manuals/xtxtcointtest.pdf#page=14)
use one common time span, with no lag crossing a unit boundary. Pedroni
reports the raw four within and three between statistics. Unit slopes
are heterogeneous. The within statistics weight by inverse conditional
innovation variance. The ADF calculation partials out unit-specific
lagged residual differences. Only panel v rejects in the right tail.
Kao estimates common slopes after removing unit means. It applies the
short-run to long-run variance corrections to the pooled DF and ADF
tests and reports the two unadjusted variants. Its asymptotic normal
reference assumes independent units.

[Westerlund](https://cran.auckland.ac.nz/web/packages/Westerlund/vignettes/my-vignette.html)
uses level terms in an unrestricted ECM with fixed difference orders.
The group statistics average the individual adjustment t ratios and
scaled adjustment speeds. Pooling partials out lagged regressor levels,
deterministics, lagged response changes and regressor changes. The
adjustment normalization is the HAC standard deviation of ECM errors
divided by that of response changes net of the distributed regressor
changes. The effective time count excludes incomplete boundary rows.
An additional lag and lead in the worksheet retain 13 complete ECM
observations per unit. The lagged Kao calculation retains 14.
Pedroni and Westerlund return raw statistics without normal reference
tables. Request bootstrap inference for these statistics.

The no-cointegration bootstrap resamples circular blocks of joint
differences, retains initial levels and integrates the innovations.
No replication is replaced. Residual and panel tests repeat the
entire calculation, including any break search. Panel draws use the
same dates across units, preserving contemporaneous dependence.
The test p-value counts ties and adds one to numerator and denominator.
This is a joint difference-block null, distinct from a parametric
restricted ECM recursion.

Fisher–Johansen instead uses independent unit draws and the existing
Johansen trace and maximum eigenvalue statistics at rank zero.
The levels VAR order is one plus the requested difference lags.
Fisher's chi-square reference has twice the unit count degrees of
freedom. The panel null states that every unit has zero cointegrating
relations. Rejection supports cointegration in at least one unit.
This test does not estimate a positive common rank. Use individual
Johansen rank tests to assess additional relations. The Fisher reference
assumes independent units and is approximate for discrete
bootstrap probabilities. For the fixed control, the two unit trace
probabilities are 0.15 and 0.05. NumPy 2.5.5 PCG64 stream zero, seed 42,
with increment 1 and raw state 43 advanced once, supplies the 190
bootstrap starts in the worksheet. The first 95 starts also calibrate
the aligned panel and scalar checks. A block length of three and 19
replications deliberately test draw ordering and tail counting. They
are too few for precise statistical inference. For B independent draws
with conditional tail probability p, the plus-one estimate has Monte
Carlo standard deviation √(Bp(1−p))/(B+1). This is at most 0.109 at
B = 19. The fixed stream gives repeatable discrete tail counts.
This controls simulation reproducibility only. It leaves sampling
uncertainty and the quality of the block approximation unresolved.

The [pinned Julia cases](../../../../goldens/data/econ/julia/series.md) include the Engle–Granger
residual test. Broader package replays, browser behavior and release
resource measurements remain unverified. The panel methods require
a balanced common time axis and Fisher tests rank zero.

The 2026-12-29 scoped Econ run passed all 14 `coint::` controls.
The worksheet produced identical results before and after R formatting.
The panel diagnostics file subsequently moved to satisfy the production
module naming check. The check passed after the move.
