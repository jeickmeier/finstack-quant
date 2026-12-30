# Econ expansion 3 · Borrower fundamentals and structural change

**Decision status** — Draft, acceptance pending. Synthetic comparisons check estimation and timing.
Business use requires performance on later vintages and unseen issuers.

## Combining sector and borrower information

Use `mixed_effects` for a sector forecast with partial pooling of issuer
intercepts. The `mixed` model in `forecast` reuses the [pooled panel](27-panel-forecasts.md)
sample, sector indicators and requested sector interactions. Issuer effects
and row errors are independent Gaussian variables with variances τ² and σ².
The model assumes exogenous predictors. A lagged target is inappropriate here.

The [REML fit](../../../../finstack-quant/econ/src/hierarchical.rs) profiles
the variance ratio τ²/σ², including the complete-pooling boundary at zero.
Within each issuer, contrasts have variance σ² and the mean has variance
τ² + σ²/n. A thin QR factorization of the contrasts is reusable at every
trial ratio. See [Bates et al.](https://doi.org/10.18637/jss.v067.i01).

Unbalanced panels can produce several local minima. Evaluate minus twice the
profiled restricted log likelihood, up to a constant, at zero, exp(j) − 1
for j from 1 through 32 and {¼, ½, 1, 2, 4}/n for each distinct issuer
size n. Refine each negative-to-positive derivative bracket with Brent's
method. Compare the resulting criteria and include zero if its right
derivative is nonnegative. Ties within 64 machine epsilons times the larger
of one and the absolute best criterion favor the smaller variance ratio.
Reject unresolved residual scale, a flat profile (range ≤ 1e−8), a best
value at the upper search limit, or exhausted search work. The finite grid
cannot guarantee detection of arbitrarily narrow minima.

`random.competitors` flags local minima within two criterion units that
move an issuer offset by at least 0.1 selected residual standard deviations.
These thresholds highlight sensitivity to pooling. They carry no confidence
level. Compare each alternative's weight and offset with the selected
effect for the named issuer, the one with the largest absolute change.
Lexical order breaks ties.

For an issuer with n observations, `predict_mixed` adds its mean residual
times nτ²/(σ² + nτ²) to the population estimate. A singleton can contribute.
An unseen issuer receives the represented sector mean conditional on its
predictors. An unseen sector or a changed classification requires a new fit.
The variance components are in squared outcome units. They do not provide
clustered coefficient uncertainty or calibrated forecast bands.

When loading a fit, check the saved weight against the weight w implied by
the saved variances and count. Each published field has 12 significant digits.
Allow 5e−12 times the saved weight plus 1e−11 times w(1−w) for rounding of
the two variances, with a further 16 machine epsilons times w for arithmetic.
This tolerance applies only to the weight identity.

## Forecast inputs and evidence

An equation using only borrower exposures can produce its baseline without
a macro archive or a VAR. An explicitly conditioned scenario requires a
supported macro path. `ForecastFit.evidence` stores one tagged payload per fit.
Panel evidence carries intercepts or random effects as applicable, direct
evidence carries historical feature lineage and dynamic evidence stores
one `ArdlFit` for the symmetric or signed-lag equation.

## Changes in pass-through

Use `nardl` to compare cost increases and decreases. Each raw driver first
enters at zero, then accumulates positive changes and signed negative changes
separately. A gap in driver history invalidates this decomposition. A missing
outcome excludes equations requiring that observation. Select a stable order
by [common-sample BIC](24-dynamic-regression.md). The `nardl` forecast path
continues the same signed sums from the estimation window through the last
requested scenario quarter. Its saved projection uses the transformed inputs.

Step responses include the sign of the unit shock. The long-run response
divides the signed sum of driver coefficients by one minus the sum of
autoregressive coefficients. Unresolved adjustment withholds the limit.
Classical F tests compare coefficient pairs at all lags and their sums.
These tests condition on the selected equation and assume independent,
homoskedastic errors. A stable recursion alone cannot establish cointegration.
Neither `mixed` nor `nardl` uses the current simulation option.

## Regime changes and alert timing

Use `chow_test` for a prespecified split. For unknown dates, `breaks`
uses consecutive first-release observations through the inclusive cutoff.
The Gaussian bootstrap repeats the trimmed single-split search for the
supremum F statistic. CUSUM provides a separate residual stability check.
[Bai–Perron segmentation](https://doi.org/10.1002/jae.659) estimates all
coefficients per segment and selects the number of changes by BIC, counting
one parameter per break and one shared residual variance.

For historical alerts, the jth eligible prefix spends α/[j(j+1)] divided
among its j splits. The alarm records both the estimated first changed
period and the date the evidence became observable. Use the latter for
decisions. The search and alarm tests assume fixed regressors and independent
Gaussian errors with common variance.

## Persistence across issuers

`dynamic_panel` estimates one lagged outcome and strictly exogenous controls
by [Arellano–Bond difference GMM](https://doi.org/10.2307/2297968).
First differences remove static issuer intercepts. The instrument matrix
combines one level column per selected lag, starting at lag two or later,
with differenced controls. Calendar gaps restart the available history.
Require more retained issuers than instruments.

Use independent issuers and serially uncorrelated level innovations.
The second step uses issuer moment products and the
[Windmeijer correction](https://doi.org/10.1016/j.jeconom.2004.02.005).
Expect first-order dependence after differencing. Second-order dependence
questions the instrument assumptions. Hansen J requires overidentification
and the efficient second step. Inspect support and weak-instrument risk
even when the tests do not reject.

Check the remaining instrument–regressor moment Jacobian after deleting
each issuer, using the supported instrument directions and the requested
one-step or efficient two-step weights. Withhold the standard error for
each coefficient that loses identification under any such deletion.
Keep the full-sample coefficients, raw covariance, residuals and separate
serial-correlation tests. A singular full-sample weight still invalidates
the requested estimator.

## Independent numerical controls

Run the linked scripts with R 4.6.1. The inputs are synthetic.

| Reference | Expected result and absolute tolerance |
| --- | --- |
| [Unbalanced REML](../../../../finstack-quant/econ/tests/reference/hierarchical.R), nlme 3.1-169 | Five issuers including one singleton. Between variance 6.04838823 within 1e-5. Residual variance 0.55444875, slopes and offsets within 2e-6. A dense restricted likelihood independently checks the variance optimum after 80 EM initialization steps. |
| [Competing minima](../../../../finstack-quant/econ/tests/reference/hierarchical.R), base R | Dense covariance for four singletons and three 60-row issuers. The selected criterion 972.926873983 uses df log RSS. The ratio 0.011689415 and positive singleton offset 0.024610768 agree within 2e-7. The competing ratio 1.32930314 moves this offset to 1.21556342 for a criterion increase of 0.158440683. |
| [Breaks and NARDL](../../../../finstack-quant/econ/tests/reference/structural_change.R), base R | Exhaustive search splits after observations 6 and 12. First alert at observation 10. Limit responses +0.85668338 and −0.89731449 rounded for display. Tests use 1e-11 times the larger of one and the full reference magnitude. |
| [Difference GMM](../../../../finstack-quant/econ/tests/reference/dynamic_panel.R), plm 2.6-7 | Twelve issuers, six periods and collapsed lags 2–4. Two-step persistence 0.4188120801712403. Compare coefficients, covariance, AR tests and Hansen J to 1e-10. |
| [Issuer support](../../../../finstack-quant/econ/tests/reference/dynamic_panel.R), base R | Literal issuer deletion with maximum lag two and a control active only for issuer 1 from period 3 retains the full-sample one-step coefficient 0.3125 while withholding its standard error. |
