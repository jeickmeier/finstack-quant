# Switching regression and centered autoregression

Stage 10.4 D090 and E095, pinned comparison index 6df1a43128650bef96b84d5391a6262bd93b30b9.
Prepared on 2026-12-29 with base R 4.6.1. Independent expectations are stored in
`tests/markov.rs`. Reproduce with `Rscript --vanilla finstack-quant/econ/tests/reference/markov.R`.

Reference script SHA256
`8e24c02ffe1b4e0eb5939eac71eae642faa1318bdc3742d8762ff5bb95a08a42`.

## Tolerances

* Fixed filtering and complete-history enumeration use 1e−11 absolute
  tolerance for log likelihoods and probabilities. The reference uses
  ordinary powers and probabilities and the implementation uses logs.
* Fitted log likelihoods use absolute 1e−6 and equations use 2e−5 in
  original units. These allow optimizer and finite difference variation
  on the short sample. Reported score norms must be below 1e−5 in
  standardized average negative log likelihood coordinates.
* 65,536 fixed-parameter simulations with seed 729 use absolute 0.035
  for outcome means and standard deviation and 0.055 for quantiles.
  The exact first-horizon mixture has standard deviation 1.24839 and
  density at the 10th, 50th and 90th percentiles of approximately
  0.179, 0.286 and 0.139. Monte Carlo standard errors are 0.00488 for
  the mean and at most 0.0085 for those quantiles. Retaining paths
  must leave all summaries exactly unchanged.

## Specification and controls

The equations follow [Hamilton (1989)](https://ideas.repec.org/a/ecm/emetrp/v57y1989i2p357-84.html).
Each state has its own constant and regression coefficients. At date t the
conditional mean is the current regression mean plus the sum, for lags
j from one through p, of the current state's lag-j slope times the past
departure from the regression mean **in the state at t−j**. The AR error
recursion therefore needs the current regime and p past regimes. The
conditional likelihood treats the first p outcomes as given. The chain starts
on the first input row and evolves through the conditioning window.
The filtered probabilities use each outcome once. The backward probabilities
use the entire sample, including any rows beyond the training cutoff.

* Equal initial probabilities and unit-separated means with variance
  0.45511961331341866 give a density ratio of three at outcome zero.
  The first posterior is (0.75, 0.25), and transition rows (0.9, 0.1)
  and (0.2, 0.8) give a next prior of (0.725, 0.275).
* The offline R program enumerates all 32 histories of a two-state,
  five-date sample with two lags, a time-varying predictor and switching
  coefficients and variances. For each path it multiplies the supplied
  initial probability, all transition probabilities and the normal
  densities of the modeled observations. Subsets of the paths identify
  each marginal probability. A separate three-state case enumerates all
  81 paths, including forbidden transitions with zero mass.
* Forecast controls condition on the terminal distribution over **joint**
  states, then integrate over the future transitions. R inverts the
  exact first-horizon Gaussian mixture CDF and evaluates the first two
  conditional means and state probabilities. Rust draws one terminal
  history per path. PCG64 stream j corresponds to replication j under
  the supplied seed. The predictive distribution conditions on the
  estimated equations without parameter draws.
* The 14-row sample in `markov.R` has 16,384 paths. R optimizes the log
  of the summed path probabilities with BFGS, using 1e−6 central probes
  and relative tolerance 1e−14. The predictor regression and AR(1) fit
  both use the stationary initial probabilities. The regression uses
  14 densities and the centered AR(1) uses 13.

## Independent package fit

The package check used statsmodels 0.15.0
[MarkovRegression](https://www.statsmodels.org/stable/generated/statsmodels.tsa.regime_switching.markov_regression.MarkovRegression.html)
and [MarkovAutoregression](https://www.statsmodels.org/stable/generated/statsmodels.tsa.regime_switching.markov_autoregression.MarkovAutoregression.html).
To reproduce with the final vectors `y` and `x` in the R script, pass them
as one-dimensional float NumPy arrays, with two regimes and a switching
constant. The regression has `exog=x`. The autoregression has `order=1`
and `switching_ar` equal to `switching_variance`. In package parameter
order start with transition probabilities into the first regime of
0.7 and 0.3, constants −1.8 and 1.8, zero slopes, each variance 0.15,
then zero AR coefficients when applicable. Estimate with
`fit(start_params=start, method="bfgs", em_iter=0, gtol=1e-8, maxiter=500)`.
Sort by mean at the training-average predictor, moving the corresponding
rows and columns of the transition matrix together. All four package fits
converged, with the same ordering as the R estimates.

| Model | R path likelihood in logs | statsmodels log likelihood |
| --- | ---: | ---: |
| Regression, common variance | −10.393835697013326 | −10.393835697013323 |
| Regression, state variances | −10.004364074547842 | −10.004364074547839 |
| AR(1), shared slope and variance | −10.716119634001029 | −10.716119634001029 |
| AR(1), state slopes and variances | −10.439519867372633 | −10.439519867372594 |

A fifth fit uses the deliberately overlapping series `overlap` from the
same script. The intercept-only common-variance `MarkovRegression` fit
started from (0.7, 0.3, −0.5, 0.5, 0.25) and converged to log likelihood
−14.703101733209945. Full path enumeration gives −14.703101733210037.
Both regimes retain appreciable posterior mass on several dates.
All 14 smoothed probabilities of the first state are checked against R,
with the same 2e−5 absolute tolerance as fitted coefficients.

## Estimation and limits

Regression EM runs six steps per deterministic start using free initial
probabilities, posterior-weighted least squares and expected transition
counts. AR starts use the same regression algorithm before adding the
lag coefficients. The final BFGS likelihood imposes a stationary initial
distribution. Row logits parameterize transition probabilities, log
variance enforces positivity and partial autocorrelations constrain each
estimated AR equation to be stable. This last condition alone does not
establish joint stationarity of a switching process. A separate Richardson
central-difference score checks termination. Estimates require distinct
supported states, normalized variance above 1e−10 and transition entries
above 1e−8. These are local likelihood optima. A global maximum is not
guaranteed for Gaussian mixtures.

Fixed evaluations preserve supplied order and admit structural zeros,
including absorbing states when their prior is unambiguous. A chain with
multiple recurrent classes requires explicit initial probabilities.
Fitting is limited to 32 free parameters. History count, state arrays,
path storage, host copies and repeated likelihood evaluations are bounded.
The model assumes complete, equally spaced Gaussian observations and
time-invariant transition probabilities. The existing `regime` operation
covers uncentered observed-lag regressors. The centered model can also use
observed lags as supplied predictors with p set to zero and the conditioning
rows removed in advance.
