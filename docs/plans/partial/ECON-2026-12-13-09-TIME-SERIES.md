# Econ stage 9 · Time series and structural macroeconometrics

Historical stage plan · [Remaining validation](../todo/ECON-2026-12-31-VALIDATION.md) ·
[Verified comparisons](../complete/ECON-2026-12-13-PARITY-CLOSEOUT.md) ·
[Numerical audit](../complete/ECON-2026-12-13-NUMERICAL-AUDIT.md)

## Objective and delivery order

Give researchers a reproducible path from dated observations through tests,
model selection, structural shocks and out-of-sample comparison. Use the
v2.1.0 [time-series](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/api/timeseries.md),
[multivariate](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/api/multivariate.md)
and [testing](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/api/teststat.md)
catalogues to check scope. Derive methods from publications. Generate our
own inputs, null distributions and benchmarks. Record versions and options
when checking against independent packages.

Build in `finstack-quant/econ/src/` using the first release’s sample records,
Core decomposition and Econ covariance and instrument diagnostics. Start
9.2–9.3 and 9.4–9.6 in parallel once 9.1 supplies lags, long-run covariance
and spectral estimates. Add the ADF and model-based filters in 9.1 when
9.2 and 10.1–10.2 qualify. Start 9.7 and 9.8 with 9.4’s fitted innovations
and stage 8’s GMM and quantile estimators. Start 9.9 with the first forecasts.
Supply 9.4’s lag convention and 9.6’s response calculations to stage 10.
Track extensions using stage 10 models until those models qualify.

## Implementation milestones

### 9.1 Time indexes, filters, correlations and spectra

Extend the numeric period index with sampling frequency, origin, release
date and observed-row masks. Lags require exact periods within each unit.
Report lost endpoints and gaps for each transform. Separate two-sided
historical estimates from quantities available at a forecast origin.

- Build ACF, PACF, signed-lag cross-correlation and correlogram data. Share
  long-run covariance between HAC inference, root tests and forecast tests.
  Specify demeaning, divisor, bandwidth, prewhitening and kernel including
  Bartlett, Parzen, quadratic spectral and Tukey–Hanning. Reuse 8.1 for
  portmanteau and BDS tests on series or residuals.
- Implement [Hodrick–Prescott](https://business.columbia.edu/faculty/research/postwar-us-business-cycles-empirical-investigation),
  boosted HP with fixed, BIC and 9.2 ADF stopping, Hamilton and Baxter–King.
  Add Beveridge–Nelson and correlated component decompositions once stage 10
  supplies ARIMA and state-space estimation.
- Add tapered periodograms, Welch, Daniell smoothing, AR spectra, transfer
  functions, frequency-domain band-pass filtering, cross-spectrum, coherence,
  gain, phase, Fisher’s g and Bartlett’s cumulative periodogram test.

**Check.** Compare against a direct discrete Fourier transform and
[R spectral estimates](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/spec.pgram.html)
with matched taper and units. An untapered unit sine completing four cycles
in 32 samples puts variance 0.5 in bin four of a one-sided spectrum. Test
phase reversal on swapping series, an affine HP trend, zero spectral power
and a missing interior period. Unadjusted lag-zero HAC must reproduce HC0.

### 9.2 Unit roots, variance ratios, explosive episodes and breaks

Return the null, tail, deterministic terms, lag search, effective dates and
critical-value provenance with every test. Separate stationary-null KPSS
from unit-root ADF, Phillips–Perron, DF-GLS, ERS and Ng–Perron tests. Add
seasonal HEGY, Zivot–Andrews, two-break ADF, LM with zero to two breaks and
Fourier alternatives. For panels implement LLC, IPS, Breitung, Fisher,
Hadri and CIPS, then Moon–Perron and PANIC with stage 10’s factor extraction.

Add Lo–MacKinlay, Chow–Denning and Wright variance ratios. Implement SADF,
GSADF and backward dating with minimum windows, duration and wild-bootstrap
critical sequences. Deliver known-date Chow, CUSUM and squared CUSUM,
Andrews and score-based scans, then [Bai–Perron](https://www.columbia.edu/~jb3064/papers/1998_Estimating_and_testing_linear_models_with_multiple_structural_changes.pdf)
segmentation, confidence sets and factor breaks using 10.8 estimates.

**Check.** Compare small scans to every admissible partition and explosive
windows to [exuber](https://cran.r-project.org/web/packages/exuber/refman/exuber.html).
Validate simulated rejection frequencies against predeclared binomial
intervals using independent seeds. Reject impossible trimming and unsupported
panel balance. Report bounded probabilities where critical grids end.

### 9.3 Cointegrating regressions, ARDL, NARDL and MIDAS

Build residual-based Engle–Granger and Phillips–Ouliaris, Gregory–Hansen
break search, Hansen instability and Park added-variable tests. Fit FMOLS,
CCR and DOLS with explicit leads, lags and long-run corrections. Add panel
estimators and Pedroni, Kao and Westerlund tests. Finish Fisher–Johansen
after 9.5. Retain individual statistics and cross-unit bootstrap assumptions.

Implement common-sample ARDL order selection, error-correction conversion,
[Pesaran–Shin–Smith](https://doi.org/10.1002/jae.616) F and t bounds by
deterministic case, finite-sample simulation, short- and long-run effects
and dynamic multipliers. Add NARDL positive and negative partial sums and
symmetry tests. Share lag design with stage 8’s pooled mean group estimator.
Implement unrestricted, polynomial and exponential Almon, two- and
three-parameter beta MIDAS, autoregressive distributed lags and forecasts
with an explicit high-frequency release calendar.

**Check.** For lagged outcome coefficient 0.5 and input coefficients 0.3
and 0.1, the steady multiplier is 0.8. Match levels and error-correction
predictions and compare [ARDL](https://cran.r-project.org/web/packages/ARDL/refman/ARDL.html)
bounds under identical assumptions. Preserve inconclusive decisions, reject
known I(2) inputs for bounds testing and undefined long-run ratios. Changing
a later monthly release must leave a prior quarterly nowcast unchanged.

### 9.4 Reduced-form VAR and conditional forecasting

Fit all equations against one checked design, retaining ordered lag blocks,
deterministics, fitted observations, innovations and residual degrees of
freedom. Compare candidate orders on a common window using system likelihood,
AIC, HQ and BIC. Distinguish the likelihood divisor
from the degrees-of-freedom correction. Report companion roots, stability,
Granger exclusion tests and residual diagnostics. Keep the specialized yield
curve fit in Models independent.

Add recursive point forecasts, analytic covariance, Kilian bootstrap-B
refits with new future innovations and
[Waggoner–Zha](https://www.saif.sjtu.edu.cn/facultylist/tzha/articles/RESTAT_WZ_1999.pdf)
conditional paths with hard and soft restrictions. Expose constraint
residuals and accepted draw counts.

**Check.** Compare [VAR](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/multivariate/var.md)
conventions against [vars](https://cran.r-project.org/web/packages/vars/refman/vars.html)
after matching sample and divisor. Check two noncommuting lag matrices by
direct recursion, a scalar AR(1) by geometric sums and a fixed future value
by Gaussian conditioning. Reject contradictory paths. Flag unstable fits
and prevent stationary long-run calculations on them.

### 9.5 Johansen systems, VECM and structural VECM

Use 9.4’s level order to build one fewer lag of differences. Residualize
deterministic terms under each
[Johansen](https://researchprofiles.ku.dk/en/publications/estimation-and-hypothesis-testing-of-cointegration-vectors-in-gau/)
case, solve the reduced-rank problem and report trace and maximum-eigenvalue
tests. Fit the error-correction
system with rank choice, normalization, restrictions on adjustment and
cointegrating vectors, weak exogeneity and Granger tests. Convert back to
levels for forecasts. Add KPSW, Gonzalo–Ng and custom short- and long-run
zero restrictions for permanent and transitory shocks using 9.6.

**Check.** Compare against [urca](https://cran.r-project.org/web/packages/urca/refman/urca.html)
using projection matrices and the product of adjustment and cointegrating
matrices so basis rotations leave results invariant. Verify identical
level forecasts under both parameterizations. Exercise zero, intermediate
and full rank, singular normalization and inconsistent restrictions.
Transitory impacts must vanish in the long-run level response.

### 9.6 Structural identification and shock accounting

Start with an ordered Cholesky impact factor. A pivoted factor can
change the economic shock ordering. Add A, B and AB systems, Blanchard–Quah
long-run zeros, joint sign and zero restrictions, magnitude and elasticity
constraints, narrative dates, Uhlig penalties and
[Arias–Rubio-Ramírez–Waggoner](https://www.federalreserve.gov/pubs/ifdp/2014/1100/default.htm)
rotations. Implement proxy identification with relevance and weak-instrument
inference, then
horizon and frequency-band maximum share. Report shock scales, identifying
restrictions, admissible rotations and rejection reasons. Add robust Bayesian
bounds, Fry–Pagan and
[Inoue–Kilian](https://www.sciencedirect.com/science/article/pii/S0304407613001310)
summaries with stage 10 posterior draws.

Compute impulse responses from impact through horizon H. For H-step forecast
error variance decomposition (FEVD), accumulate responses through H−1. Keep
raw and normalized generalized shares distinct. Include frequency-specific
shares and historical decomposition into initial conditions, deterministic
paths and dated shocks. Add theoretical bands, iid, block and wild bootstraps,
Kilian bias correction and nested rotations for set identification. Keep
instruments paired with residuals when resampling proxies. Reidentify each
refit and cumulate within draws before quantiles. Distinguish shocks of one
standard deviation from shocks scaled to a specified impact.

**Check.** For VAR(1) rows `[0.4, 0.2], [0, 0.5]` and impact rows
`[2, 0], [1, 1]`, the first response row one period later is `[1, 0.2]`.
The second variable’s one-step shares are equal. The first variable’s
two-step shares are `5/5.04` and `0.04/5.04`. Reconstruct every historical
observation. Test zero normalization, conflicting signs, weak proxies and
exhausted rotation budgets against the
[response contract](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/multivariate/impulse_responses.md).

### 9.7 Statistical identification and non-fundamental SVARMA

Whiten 9.4 innovations. Implement FastICA, JADE, SOBI, distance covariance,
HSIC and Cramér–von Mises methods. Add Student, skew-normal and normal
mixture likelihoods, pseudo-likelihood, higher-moment and Lanne–Luoto GMM
using stage 8, with independence, Gaussian shock count and overidentification
tests. Report the chosen moment order, weighting, sandwich, Hessian or
outer-product covariance, and convergence for each start.
Identify variance shifts by external regimes, smooth transitions and Lewis
time-varying volatility moments. Integrate stage 10 Markov switching,
GARCH and stochastic volatility with joint covariance diagonalization,
regime distinctness tests and latent log-variance smoothing. Compare with
[svars](https://www.jstatsoft.org/article/view/v097i05) on shared cases.

For [strong SVARMA](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/multivariate/svarma.md),
follow [Gouriéroux, Monfort and Renne](https://academic.oup.com/restud/article-abstract/87/4/1915/5490841).
Qualify ordered real Schur filtering on native and WASM targets. Enumerate
Blaschke root flips preserving conjugate pairs. Fit fundamental, mixed and
non-fundamental regimes by two-stage least squares GMM, full and
pseudo-maximum likelihood.
Include Chen–Choi–Escanciano fundamentalness and Forni–Gambetti information
sufficiency diagnostics.

**Check.** Recover planted shocks up to sign and permutation. Equal variance
ratios must expose unresolved identification. Verify that reciprocal MA(1)
roots with rescaled innovation variance preserve autocovariances. Exercise
near-unit roots, failed optimization and explicit limits on regime counts.

### 9.8 Local projections, panel VAR and quantile VAR

Implement [Jordà projections](https://pubs.aeaweb.org/doi/10.1257/0002828053828518)
with horizon-specific samples, White, HAC and Driscoll–Kraay inference.
Add IV with Anderson–Rubin sets, joint GMM, spline smoothing, logistic state
dependence, propensity weighting and doubly robust adjustment, structural
responses, forecasts, historical decomposition and bias-corrected FEVD.
Stage 8 owns event-study LP-DiD and reuses the projection horizon logic.

Build panel VAR with first differences and forward orthogonal deviations,
difference and system GMM, instrument windows, collapse, Windmeijer correction,
Hansen J, AR(1/2), moment and model selection, panel causality including
Dumitrescu–Hurlin, bootstrap responses and FEVD. Extend stage 8’s quantile
regression to recursive quantile systems and structural quantile responses.

**Check.** Refit each projection as a standalone regression. Match explicit
instrument matrices and [panelvar](https://cran.r-project.org/web/packages/panelvar/refman/panelvar.html)
on a small panel. Test missing horizons, excess instruments, weak IV,
quantile crossing and order sensitivity. Report unavailable horizons.

### 9.9 Forecast evaluation, calibration and combination

Align each model by origin, horizon, target date and vintage. Return matched
counts and exclusions. Compute ME, MAE, RMSE, MAPE, sMAPE,
[MASE](https://p5g.robjhyndman.com/publications/another-look-at-measures-of-forecast-accuracy/),
Theil U1 and U2 and the bias, variance and covariance decomposition. Record
the seasonal scaling sample. Add Diebold–Mariano with Harvey–Leybourne–Newbold
correction, Clark–West for nested forecasts, Mincer–Zarnowitz calibration and
encompassing tests with overlap-aware covariance. Combine using equal,
Bates–Granger and constrained Granger–Ramanathan weights.

**Check.** Training MSEs 1 and 4 give inverse-error weights 0.8 and 0.2.
Validate rolling origins against hand calculations. Mutating holdout outcomes
must leave weights unchanged. Test zero actuals, constant scaling samples,
duplicate forecasts and zero loss-difference variance.

## Stage acceptance

Run an original dated example from lag selection through structural responses,
historical reconstruction and held-out comparison with projections. Repeat on
a cointegrated system. Check labels, retained rows, axes, numerical results
and failures through Rust, Python, Node and a browser. Bind each milestone
through the same Rust calculations and typed results in both hosts. Use
declarative restrictions for sign patterns and narrative dates so workers
never need host callbacks during estimation. Use asymmetric arrays
to catch transposes and JS-safe dates and seeds. Check tensor sizes before
allocation and test bounded draw batches under browser memory limits.
Document tolerances by statistic, including simulation error for randomized
methods. Require a reproducible independent comparison and failure case for
each method family before declaring coverage.
