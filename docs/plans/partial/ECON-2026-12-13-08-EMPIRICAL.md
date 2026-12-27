# Econ stage 8 · Empirical methods and causal inference

Historical stage plan · 13 December 2026 ·
[Remaining parity work](../todo/ECON-2026-12-13-PARITY.md#8--empirical-methods-and-causal-inference) ·
[Verified comparisons](../complete/ECON-2026-12-13-PARITY-CLOSEOUT.md) ·
[Stages 0–7](../complete/ECON-2026-12-13-IMPLEMENTATION-PLAN.md)

Extend the three first-release studies to cover the v2.1.0
[regression](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/api/regression.md)
and [diagnostic](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/api/teststat.md)
workflows below. Use those public descriptions to define coverage. Derive
the estimators from published methods and build original test data. Record
sample choices, normalization, omitted terms, covariance corrections and
reference distributions before comparing estimates.

## Delivery order

Start after stage 7. Build 8.1 first, then 8.2 → 8.4 → 8.5. Start 8.3
alongside 8.2 and use its moment machinery in 8.5. Start the basic fits
in 8.6–8.9 after 8.1. Panel extensions follow 8.4. Complete the weighted
event studies with 8.6 propensity scores and the projections with 9.8.
Deliver each family through Rust, Python and WASM as it qualifies.

All module names below are proposed owners in `finstack-quant/econ/src/`.
Reuse Core's checked solves, distributions and ordered execution. Coordinate
shared optimizer work with 13.3 at first use. Stage 9.1 supplies long-run
covariances for HAC variants. Schedule those variants with that dependency
while the independent-data cases proceed. Stage 9 owns structural breaks,
unit roots, cointegration tests, Granger tests, panel VAR and time-series
local projections.

### 8.1 Linear inference and diagnostics

Extend `linear` with explicit pivoted omission alongside strict rank checking,
variance inflation, leverage and deletion diagnostics. Retain the selected
model, search history and forced terms for forward, backward, bidirectional,
best-subset and general-to-specific searches. Label any conventional
post-selection intervals as unadjusted for model search.

In `inference` add multiway clustering by inclusion-exclusion, Conley spatial
and space-time covariance with uniform or Bartlett kernels, and wild cluster
bootstrap tests and interval inversion. Specify Euclidean units or great-circle
kilometres, record any requested eigenvalue clipping and support restricted
and unrestricted Rademacher and Webb draws.
Support custom covariance estimators through a typed contract for scores,
weights, groups and residual degrees of freedom. Validate the returned
shape, symmetry, labels and finiteness. Keep registration local to a fit.

Build `diagnostics` on aligned arrays, then add fitted-model entry points.

- Cover RESET, BDS, likelihood ratio and score tests. Check nesting and
  identical response rows. Add White, Breusch–Pagan, Glejser, Harvey and ARCH
  tests, plus Durbin–Watson, Breusch–Godfrey, Box–Pierce and Ljung–Box.
  Account for fitted degrees of freedom. Connect standardized residuals and
  sign-bias diagnostics when volatility fits arrive.
- Cover component and joint Jarque–Bera, Mardia, Doornik–Hansen and
  Henze–Zirkler. Distinguish fitted and specified nulls for Anderson–Darling,
  Kolmogorov–Smirnov, Lilliefors, Cramér–von Mises and Watson across supported
  normal, exponential, logistic, Gumbel, gamma, Weibull and chi-square cases.
  Reject unsupported calibrations explicitly.
- Add paired, pooled and Welch comparisons, one-sample t, ANOVA,
  Mann–Whitney, Wilcoxon, Kruskal–Wallis, van der Waerden and median tests.
  Cover F, Bartlett, Levene, Brown–Forsythe and Siegel–Tukey scale tests.
  Expose tie handling and Pearson, Spearman and Kendall association.

**Checks.** Leverages sum to rank. Identical cluster dimensions collapse to
one-way covariance under matched corrections. Enumerate all 16 Rademacher
assignments for four clusters. A cutoff below all positive distances at
unique sites reproduces HC0 without finite-sample scaling. Compare against
[sandwich](https://cran.r-project.org/web/packages/sandwich/refman/sandwich.html)
and [lmtest](https://cran.r-project.org/web/packages/lmtest/refman/lmtest.html).
Reject singular whitening and zero residuals in log-variance regressions.

### 8.2 Instrumental variables and equation systems

Extend `iv` to multiple endogenous regressors, k-class, LIML and Fuller.
Report first-stage rank and partial strength, weak-identification and
overidentification tests with their covariance assumptions. Invert the
scalar Anderson–Rubin test for cross-sectional and panel fits. Preserve
disconnected or empty sets and distinguish grid truncation from an
established infinite endpoint.

In `systems` fit SUR, iterated and linearly restricted SUR, then 3SLS with
shared or equation-specific instruments. Publish equation ordering, common
rows, cross-equation covariance, restrictions, system fit and convergence.

**Checks.** k equal to zero and one recovers OLS and 2SLS respectively.
Unrestricted SUR with identical designs reproduces equation-wise OLS.
Reject incompatible restrictions, underidentification and singular residual
blocks. Compare [IV formulas](https://bashtage.github.io/linearmodels/iv/mathematical-formula.html)
and [systemfit](https://cran.r-project.org/web/packages/systemfit/refman/systemfit.html).

### 8.3 Generalized and simulated moments

Build `moments` around observation-level contributions. Deliver linear GMM
then nonlinear GMM with identity, optimal, two-step, iterated and continuously
updated weighting. Expose objectives, weight estimates, derivatives, bounded
parameter transforms and Jacobians, sandwich covariance, Hansen J and
Andrews–Lu selection criteria. Report the rank and conditioning of each
weight update.

For SMM add identity and two-step fitting, simulation length relative to
sample size, burn-in, common random numbers and simulation-noise adjustment.
Support raw and standardized autocovariances and their influence contributions.
Accept user moments and simulators as typed Rust functions or synchronous
Python and JS callbacks over bounded batches. Rust controls the draws,
transforms and iteration. Reject shape changes, nonfinite values and failed
callbacks before updating a fit.

**Checks.** The moment `y − θ` on `[1, 2, 6]` yields 3 for any positive
scalar weight and no overidentification test. Match overidentified examples
to [gmm](https://cran.r-project.org/web/packages/gmm/refman/gmm.html).
Replay a fixed innovation sequence across hosts and check the simulation
variance multiplier at several length ratios.

### 8.4 Static panels, panel IV and dependence

Extend `panel` with between, first differences, Swamy–Arora random effects,
Mundlak correlated effects and arbitrary categorical absorption. Track
singleton removal, acceleration, projection residuals and rank against
explicit dummies. Add two-way clustering, Driscoll–Kraay, panel-corrected
errors with casewise or pairwise overlap, and Prais–Winsten with common or
unit-specific AR(1). Report effective pair counts for unbalanced samples.

Apply the 8.2 machinery to first-difference IV, error-components 2SLS and
Hausman–Taylor with explicit time-invariant and endogenous partitions.
Add fixed-effects F, random-effects LM, Hausman, Pesaran CD, Wooldridge AR
and modified Wald tests.

**Checks.** Compare supported models to
[plm](https://cran.r-project.org/web/packages/plm/refman/plm.html).
Periods 1, 2 and 4 supply exactly one consecutive difference. Verify a
three-effect fit against its dummy matrix. Surface failed absorption,
insufficient overlap and unidentified time-invariant effects.

### 8.5 Dynamic panels and long-run relationships

Combine `panel` and `moments` for Arellano–Bond difference GMM and
Blundell–Bond system GMM. Record instruments by period and lag, optional
collapse or principal-component reduction, one- and two-step estimates,
Windmeijer correction, AR(1), AR(2) and Hansen tests. Compare instrument
counts, coefficients and corrected errors to `plm::pgmm`.

After 9.3 supplies long-run inputs, fit panel ARDL models by mean group,
[pooled mean group](https://ideas.repec.org/p/edn/esedps/16.html)
and dynamic fixed effects. Expose trend, lag orders,
unit adjustment coefficients, common restrictions, profile likelihood
convergence and a Hausman comparison of long-run slopes.

**Checks.** For five complete periods and one lagged outcome, differenced
equations at dates 3–5 admit 1 + 2 + 3 level instruments from lag two
onward. Collapse to three columns before rank pruning. Reject unsupported
lags and flag weakly determined long-run ratios near zero adjustment.

### 8.6 Discrete choices, limited outcomes and counts

In `choice` start with logit and probit, classification, odds ratios and
delta-method effects averaged, at means or at specified profiles. Add
ordered models with ordered cut points, generalized residuals and Brant
diagnostics, then multinomial logit and Hausman–McFadden IIA. For panels
provide pooled, random and correlated random effects for both links,
Gauss–Hermite integration and conditional fixed-effects logit.

In `limited` distinguish censored observations, truncation and unobserved
outcomes. Cover one- and two-sided Tobit with normal, logistic and
extreme-value errors, McDonald–Moffitt effects, truncated normal fits and
Heckman selection by corrected two-step and joint likelihood. Add Poisson
quasi-likelihood and NB2, offsets, exposure, rate ratios and dispersion tests.

Complete `choice` with the
[Matějka–McKay](https://pubs.aeaweb.org/doi/10.1257/aer.20130047)
rational-inattention solver, menu changes and IIA diagnostics, then
RI logit estimation by environment.
Coordinate information prices, capacities, units and priors with 12.9.
Check normalization, active choices and fixed-point residuals.

**Checks.** Three successes in four imply intercept `ln(3)` under logit.
Category probabilities sum to one and their derivatives to zero. Doubling
all Poisson exposures shifts the intercept by `−ln(2)`. Detect separation,
invalid cut points, fractional counts and degenerate selection. Compare
[MASS](https://cran.r-project.org/web/packages/MASS/refman/MASS.html),
[nnet](https://cran.r-project.org/web/packages/nnet/refman/nnet.html)
and [sampleSelection](https://cran.r-project.org/web/packages/sampleSelection/refman/sampleSelection.html).

### 8.7 Quantile, penalized and robust fits

Build `quantile` for multiple quantiles with interior-point and iteratively
reweighted fits, Hall–Sheather, Powell and pairs-bootstrap inference. In
`penalized` deliver ridge, lasso, elastic net and adaptive paths, explicit
fold assignment, ordered validation, information criteria including EBIC
and post-selection OLS. Fit standardization within each training fold.
Add Huber and bisquare M fits, fast-S initialization and MM refinement,
robust scale and sandwich errors in `robust`.

**Checks.** The intercept median of `[0, 1, 3, 5, 100]` is 3. Compare
objectives and optimality residuals where solutions are nonunique. Check
[quantreg](https://cran.r-project.org/web/packages/quantreg/refman/quantreg.html)
and [glmnet](https://cran.r-project.org/web/packages/glmnet/refman/glmnet.html)
under matched loss scaling. Flag zero scale and unconverged paths.

### 8.8 Smoothing and cutoff designs

In `smooth` add residualized binscatter with fixed effects, Gaussian,
Epanechnikov, triangular and uniform density kernels on a common variance
scale, Silverman and Sheather–Jones bandwidths, local polynomial regression
with leave-one-out selection, robust LOWESS and clamped B-splines with
linear controls, ridge or roughness penalties.

Extend `rd` to local quadratic fits, uniform and Epanechnikov kernels and
automatic plug-in estimation and pilot bandwidths. Retain bias-corrected
inference for both treatment designs. Report the density continuity screen
separately from treatment effects.

**Checks.** Verify unit density mass, partition of unity and reproduction
of `1 + 2x` at the boundary. Compare fixed-bandwidth estimates before
automatic selection with [rdrobust](https://cran.r-project.org/web/packages/rdrobust/refman/rdrobust.html).
Reject insufficient distinct scores on either side, including the pilot.

### 8.9 Staggered adoption and event-study local projections

Extend `did` with dynamic TWFE, covariates, varying Callaway–Sant’Anna
reference periods, not-yet-treated controls, Sun–Abraham interactions,
Borusyak–Jaravel–Spiess imputation and de Chaisemartin–D’Haultfœuille
switching contrasts. Add Bacon decomposition, negative-weight diagnostics
and joint pretrend tests. Build simultaneous event-time bands from the
maximum absolute studentized statistic using the same cluster multipliers
across all horizons. Use joint covariance for relative-magnitude and smoothness
sensitivity bounds. Compare supported
cases with [did](https://bcallaway11.github.io/did/reference/att_gt.html)
and [HonestDiD](https://cran.r-project.org/web/packages/HonestDiD/refman/HonestDiD.html).

Add panel event-study projections and
[LP-DiD](https://www.frbsf.org/research-and-insights/publications/working-papers/2023/04/a-local-projections-approach-to-difference-in-differences-event-studies/)
for absorbing, reversible and one-off treatments. Publish horizon-specific
clean controls, stabilization windows, first-transition filters, outcome
and difference lags, pre-period averaging, propensity reweighting, balanced
composition, pooled contrasts and cluster counts.

**Checks.** In a two-cohort design, units first treated at date 4 can
control for date-2 adopters at dates 2 and 3. Without never-treated units,
report lost support at date 4. Check simultaneous coverage over the whole
supported path under repeated sampling.
Recover a planted constant effect on every supported
post-treatment date with parallel untreated paths. Reject switches under
absorbing rules and diagnose absent propensity overlap.

## Qualification

Keep original inputs and expected values under `finstack-quant/econ/tests/golden`.
For each milestone compare Rust, installed Python, Node and browser results
including row IDs, parameter labels, axes, warnings and typed failures.
Exercise large panel identifiers and callback exceptions in both bindings.
Require exact discrete decisions on well-separated fixtures. Set numerical
tolerances by conditioning and compare stochastic results against independent
Monte Carlo uncertainty. Record any unresolved method, host or calibration
gap against the corresponding milestone before claiming parity.
