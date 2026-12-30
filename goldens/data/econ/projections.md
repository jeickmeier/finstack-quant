# Stage 9.8 local projections · 2026-12-29

Quant 0.11.0 development. Frozen MacroEconometricModels.jl v2.1.0 scope
D070–D075, E039, E076 and E080. The source index uses revision
6df1a43128650bef96b84d5391a6262bd93b30b9.

## Reference design

Use R 4.6.1 with stats, splines and jsonlite to prepare reference values
outside the Rust and host tests. No stochastic draws. Check double
precision results against independent weighted QR and direct matrix
calculations to absolute tolerance 2e−9 on these deliberately nonsingular
small designs. Require exact origins, order, exclusions and grid decisions.

- D073, E039 and E076 follow [Jordà (2005)](https://doi.org/10.1257/0002828053828518).
  Refit each dated response separately with its own lag and lead support.
  Compare White HC0, Bartlett HAC on calendar distances, and Driscoll–Kraay
  after absorbing entity effects on the horizon-specific rows.
- D070 and E080 compare the just-identified Wald ratio and grid inversion
  of the null-adjusted reduced form with separate R regressions. A Wald
  statistic below ten withholds conventional single-IV uncertainty. Fit
  the full two-step joint moment system with different origins per horizon,
  including all contemporaneous and lagged cross-products.
- D072 and E039 follow Barnichon and Brownlees (2019). Fit cubic B-spline
  coefficients jointly with an unscaled second-difference penalty and
  horizon-specific unpenalized nuisance terms. Compare R splines::bs.
- D074 and E080 interact the shock, controls and intercept with a logistic
  transform of the observed state one calendar period earlier. Report
  the two limiting effects in low then high order.
- D071 and E080 estimate the treatment contrast by inverse-probability
  weighting or augmented weighting with separate arm regressions. Compare
  estimated propensities with R glm and check estimated nuisance sensitivity.
- D075 and E076 estimate structural local projections with externally supplied
  shocks or a recursively identified auxiliary VAR. Compare direct forecasts
  and scenario convolutions, finite histories, and the R-squared forecast
  error variance estimator of Gorodnichenko and Lee (2020). Refit both
  stages on each delete-one sample in R for an independent bias correction.
  The jackknife freezes shock extraction and applies no normalization.

## Inputs and conventions

The [fixed controls](projections.json) come from
[`projections.R`](projections.R). Run
`Rscript --vanilla goldens/data/econ/projections.R`
from the repository root. Inputs are original synthetic series. Continuous
observations and past controls keep their original units. Every projection
includes a constant or issuer effects. Missing dates break required lag
blocks and cumulative paths. For endpoint responses only the specified
lead and conditioning dates must exist.

| Case | Independent calculation |
| --- | --- |
| `linear0`, `linear2` | The same standalone OLS fits at leads two and zero with one missing period, one lag of the shock and outcome, and a dense date-distance matrix with zero or two Bartlett lags. |
| `panel` | Four explicit issuer indicators, a one-period lead and date-kernel cross-products over all pairs of issuers. |
| `state` | Separate low and high columns at the previous observed calendar state. The logistic weight on the high state increases with the state. |
| `strong`, `weak` | Independent IV ratio, Wald statistic and nonrejection decisions over eight effect values. Accepted boundaries refer to the supplied grid. No extrapolation into untested tails. |
| `ipw`, `aipw` | Known probabilities or binary logit on the control and a constant. Differentiate the full weighted estimator by central changes of 1e−4 to case weights, refitting each nuisance regression. Compare the resulting sandwich to analytic stacked influence functions. |
| `smooth` | Five horizons, one interior knot and penalty 0.7 on summed squared second differences. Use one joint normal system with five horizon intercepts. |
| `joint` | Two instruments and two leads. Check the centered instrument matrix, two-step coefficient vector, Hansen statistic and full covariance in horizon order. Unsupported rows enter each score as zero. |
| Recursive and observed structural cases | Two series, three horizons, one lag and a nonzero two-shock scenario. In R refit every forecast independently and recompute every variance-share regression after deleting one origin. Compare all matrices, shock histories, forecasts and remainders. |

The [Rust tests](../../../finstack-quant/econ/tests/projections.rs) also exercise unsupported leads, excess
instruments, zero relevance and calendar gaps. In the exactly irrelevant
IV example the instrument has mean zero in each shock group. R HC0
null-adjusted regressions at −2, 0 and 2 give normal probabilities 0.8461,
0.7775 and 0.6955. The 95% set therefore spans the entire grid with both
ends flagged as truncated.

For the host examples, separate differences in binary group means are
7/3 at impact and −11/6 at lead one. In the univariate structural example
R `lm` on the lag and constant gives intercept 5.478260869565216 and slope
−0.6231884057971013. The final observation is one. The recursive innovation
is orthogonal to these regressors, so the forecast at zero future shock
is 4.8550724637681144. Regressing those forecast errors on a pulse in
the final period and a constant in R gives R-squared 0.0009707338899885543.
Deleting that period leaves no pulse variation. The raw estimate remains
available and the jackknife reports the loss of rank.

SHA-256 digests from the original reference generation follow.

| File | Digest |
| --- | --- |
| `projections.R` | `f1ce767555f9d091370819c8e51409edfcaeffa87e95f2cf97a19ae5991c6f0d` |
| `projections.json` | `feb21939eed5844057b968c5807fb1dcdffa01cf1b4e6b3e14dad50177d41fdd` |

## Host checks

On 2026-12-29 all 12 cases also passed through the installed development
wheel on CPython 3.14.9 and the web WASM facade on Node 24.14.0. Both
hosts received the original `spec` objects. The checks covered retained rows,
effects, covariance, weights, instrument matrices, grid decisions, first-stage
and Hansen statistics where applicable. Structural checks covered shocks,
responses, standard errors, forecasts, scenario paths, historical contributions,
remainders and both variance-share matrices. The pulse case returned the
raw estimate and identified the loss of rank in both hosts. These checks
used the same R values and numerical tolerance as the Rust tests.

## Interpretation and limits

- Use a sufficiently long panel time dimension for Driscoll–Kraay.
  A common user-selected lag is used for the entire projection system.
  The lag must cover the dependence of interest, including overlap.
- Propensity adjustment targets an unconditional binary treatment contrast
  on each retained sample. It requires overlap and conditional exchangeability.
  Nuisance regressions are estimated on the same sample, without trimming
  or cross-fitting. The spline penalty and logistic transition are fixed.
- Only the single-instrument fit inverts weak-IV tests. General joint GMM
  assumes valid, relevant instruments and nonsingular moment covariance.
  The Hansen reference distribution uses the excess moment count.
- Structural inference conditions on extracted or supplied shocks. The
  [structural projection workflow](https://api.friedman.jp/MacroEconometricModels.jl/stable/multivariate/lp_structural/)
  uses a variance decomposition based on forecast-error regressions.
  Quant reports raw R-squared and its fixed-design jackknife adjustment.
  The latter can lie outside [0,1]. Orthogonality, stability and causal
  interpretation require substantive identifying assumptions. The fitted
  history has finite support. Its remainder retains omitted contributions.
- The [pinned Julia checks](julia/series.md) match slopes and HC0
  variances on complete dates at horizons 0–2. Exact equivalence
  of default choices, LP-FEVD corrections and public dispatch forms
  remains unverified. The Node replay does not establish browser compatibility.
