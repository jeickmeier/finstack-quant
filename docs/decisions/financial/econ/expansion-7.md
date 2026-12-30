# Econ expansion 7 · Regimes, changing exposures and relative value

**Decision status** — Draft. These methods require chronological, equally
spaced observations. Fit on the vintage available at the decision. A
statistical state or a forecast of a narrowing spread alone cannot establish
a profitable allocation.

## Switching relationships

[`regime`](../../../../finstack-quant/econ/src/switching/regime.rs) fits
`y[t] = a[s] + b[s]′ x[t] + Σ φ[s,j] y[t−j] + e[t]`.
The state follows a two-state Markov chain with stationary initialization.
Each state's innovation is conditionally Gaussian with its own variance.
Lagged outcomes enter as observed regressors, as in a
[Markov switching regression](https://www.statsmodels.org/stable/generated/statsmodels.tsa.regime_switching.markov_regression.MarkovRegression.html).
Order states by mean at the training-average regressors, breaking ties by
variance. The separate [intercept-only financial diagnostic](32-finance.md)
orders states by variance.

The likelihood search uses deterministic starts and BFGS refinement. Local
optima can differ. The initial `train_rows` includes lag history. Subsequent
observations update probabilities with parameters held fixed. Use predicted
probabilities before a release and filtered probabilities after observing it.
Earlier training-period probabilities also depend on the fitted parameters.
The smoother uses subsequent outcomes and is retrospective.

Before selecting the best likelihood, weight each training row, including
the constant and every lag, by the square root of its smoothed state
probability. Retain the pooled predictor scales. Each state needs more
probability mass than coefficients and a full-rank weighted design. A
pivoted Cholesky check rejects a last Gram pivot at or below the largest
pivot times the training count times machine epsilon. This rejects the
100-date control in which the low state has mass 50 but no predictor
variation. Reordering two supported columns preserves the likelihood.

[`threshold`](../../../../finstack-quant/econ/src/switching/threshold.rs)
fits independent equations on either side of an observed cutoff. For
[self-exciting threshold autoregression](https://cran.r-project.org/web/packages/tsDyn/refman/tsDyn.html)
the driver is a lagged outcome. All candidate delays use the same rows.
Keep ties together, include the cutoff in the lower regime and minimize
total residual sum of squares over trimmed full-rank splits. This search
does not provide a post-selection significance test.

## Changing exposures

[`dynamic_regression`](../../../../finstack-quant/econ/src/switching/dynamic.rs)
uses the [Kalman update](07-kalman.md) with a dated measurement row and
independent random-walk innovations for each coefficient. Include a column of
ones to estimate an intercept. Supply prior moments and variances or estimate
variances on a training prefix by Gaussian likelihood. A zero process
variance fixes the underlying coefficient through time. Missing responses
advance the state without updating it.

Fit on the scale of the root mean square residual from the prior means.
Use the maximum absolute value of each predictor on observed training dates
to rescale that state and its covariance. Search log measurement variance
and process standard deviations from both a residual-based start and a
bounded version of the supplied start. Recheck nearby likelihoods and the
score per observed date independently of the optimizer's stopping scale.
An estimated process component can reach zero when an inward move gives
no improvement. Reject unresolved measurement noise or an unbounded fit.
The accepted model runs in original units, including its log likelihood.

Optimizer trials retain no state history and skip smoothing. The accepted
model and likelihood trials share the forward filter. Each innovation uses
the same prediction and state cross covariance for likelihood, gain and
reported uncertainty. For cancellation-sensitive loadings, the
[Kalman projection](../../../../finstack-quant/econ/src/series/state_space.rs)
factors the state covariance as LLᵀ and computes ZL with compensated products.
Two identical unit-variance exposures with loadings 16777216 and −16777215
therefore have the variance of one exposure. For a first reading of one
with measurement variance 0.01, the predicted variance is 1.01 and both
filtered means equal 1/1.01.

For a scalar exposure with prior mean zero, prior variance one, process
variance 0.5 and measurement variance one, take predictor rows 1, 2, 3
and responses 1, 4, missing. The third response has predicted mean 5.1 and
variance 7.3, including observation noise. With zero process variance these
values become 4.5 and 2.5.

## Relative value

The [error-correction estimators](../../../../finstack-quant/econ/src/correction.rs)
assume series integrated of order one. Check the integration order, stability
of the training relationship and sensitivity to deterministic terms separately.

- `ecm` uses the [Engle–Granger](https://doi.org/10.2307/1913236) residual from
  the preceding date, current change in a weakly exogenous hedge, lagged changes
  of both series and a constant. Scenario hedge levels enter only after fitting.
  A forecast requires rejection of no cointegration at 5% with residual-specific
  critical values and stable conditional dynamics.
- `vecm` fits level order p with p − 1 lagged changes and a prespecified
  reduced rank. Deterministic terms enter the change equations unrestricted.
  Forecasts require agreement with the sequential 5% [Johansen](https://doi.org/10.2307/2938278)
  trace rank and stable transitory roots after removing common trends.
  Compare the fitted adjustment times the cointegrating matrix across
  implementations because an equivalent basis can change individual signs.

Both estimators return the fitted equations and an explanation when these
forecast checks fail. The level projections are conditional point estimates
without parameter uncertainty.

## Numerical evidence

[Base R 4.6.1](../../../../finstack-quant/econ/tests/reference/switching.R)
independently evaluates a switching autoregression, enumerates threshold
splits and conditions the joint Gaussian response distribution. The test
targets a training log likelihood of −8.42955049 and SETAR delay two with
cutoff 1.8 on its synthetic series. [The error-correction reference](../../../../finstack-quant/econ/tests/reference/correction.R)
uses two linear regressions and `urca` 1.3-4 on a 48-date synthetic pair.
The first conditional forecast is 820.66473 at hedge level 397. The joint
model instead projects levels 822.34756 and 399.39369. These checks concern
the specified examples. Economic qualification requires held-out outcomes.

On the second registered dynamic example, joint Gaussian conditioning in R
gives measurement variance 21.50208878 within 2 × 10⁻⁶ and process variance
zero. The right derivative of negative log likelihood in process variance
is about 0.78437. For a fixed zero coefficient, ten alternating ±1,000,000
observations give variance 10¹² from starting variances one and 10¹².
Ten identical readings with an uncertain constant and no process noise
instead have unbounded likelihood as measurement noise approaches zero.
The [batch Gaussian reference](../../../../finstack-quant/econ/tests/golden/kalman.R)
also checks the offsetting loadings, an intervening gap and a second update.
