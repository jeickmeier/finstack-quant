# Time-series simulation controls

The [D168 catalogue](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/data/dgp_time_series.md)
identifies the design families. The calculations below use original fixed
inputs and public mathematical definitions. The assertions in
`shared/generators_time.rs` call `generate_sample` with its production
validation, history, mask and output conventions. The absolute tolerance
of 2e−12 allows for special function and root-solver differences across
platforms on these small, well-conditioned examples.

## Catalogue and conventions

| Reference design | Rust design and interpretation |
| --- | --- |
| ARIMA, AR(2) peak and exact ARMA spectrum | `Arima` and `Ar2Peak` report stationary responses and two-sided spectra in cycles per observation. The integral from −0.5 to 0.5 is stationary variance. |
| Trend-cycle and lagged pair | `TrendCycle` adds a drifting walk, damped cycle and measurement noise. A zero trend shock scale gives a linear trend. `LaggedPair` isolates a delayed signal. |
| State space | `StateSpace` takes rectangular innovation loadings, allowing a common shock to several states. Process noise precedes measurement. |
| ADF, KPSS, trend, level and trend breaks, seasonal, Fourier and explosive tests | `UnitRootPair` uses `Root` with selectable null and deterministic terms, `Break` with level and slope changes, `Seasonal`, `Fourier` and `Explosive`. |
| Cointegration, Granger causality, panel roots, non-Gaussian errors and variance groups | `Cointegrated`, `Granger`, `Panel`, `NonGaussian` and `Heteroskedastic` pair the same underlying shocks under two hypotheses. |
| Conditional and stochastic volatility | `Garch` accepts all nine `VarianceModel` families. `Sv` couples today's normal driver to tomorrow's log variance. The Student and generalized-error returns are quantile transforms of the normal input. |
| MIDAS and temporal aggregation | `Midas` records the chronological high-frequency block, response, lag weights, aggregate and stationary aggregate variance. Fixed weights accept any lag profile. |
| Regime switching | `Switching` uses a Markov chain, threshold or logistic or exponential smooth transition. Truth reports the realized upper-regime weight. |
| Distributed lags and panel error correction | `Ardl` has one driver or signed partial sums of its changes. `Pmg` has group-specific short-run dynamics. |

All levels start at zero unless declared. Sample masks affect only retained
observables. A lag can span the burn-in boundary. Truth includes burn-in
and uses date-major order for multivariate quantities.

## Independent R references

These offline base R 4.6.1 and stats 4.6.1 expressions reproduce the
controls as of 2026-12-30. R uses the positive MA sign. The two seasonal
factors expand on paper as (1 − 0.5L)(1 − 0.25L²) and (1 + 0.25L)(1 −
0.5L²). At modulus 0.5 and period four the AR(2) denominator is
1 + 0.25L². The noninvertible MA(1) with slope two has zero-frequency
power nine. The mixed-frequency example computes the full covariance
matrix independently of the simulation's scalar innovation recursion.
For first differences of a stationary AR(1), the variance simplifies to
2/(1 + ρ), which remains well conditioned near the positive unit root.
The generalized-error law with shape 0.5 has the distribution of a signed
squared gamma variable with shape two scaled to unit variance.

```r
options(digits = 17)
print(stats::ARMAtoMA(ar = 0.5, ma = 0.25, lag.max = 3))
print(cumsum(stats::filter(c(1, 0.25, -1, -0.25), 0.5, method = "recursive")))
z <- exp(-2i * pi * c(0, 0.25, 0.5))
print(Mod((1 + 0.25*z)/(1 - 0.5*z))^2)
print(Mod(1/(1 + 0.25*z^2))^2)
print(stats::ARMAtoMA(ar = c(0.5, 0.25, -0.125),
                      ma = c(0.25, -0.5, -0.125), lag.max = 4))
w <- exp(-0.5 * (0:3))
w <- w / sum(w)
print(w)
for (b in list(rep(1, 3), rep(1/3, 3), w, c(0.1, 0.8, 0.1))) {
  print(t(b) %*% toeplitz(0.5^(seq_along(b) - 1)) %*% b / 0.75)
  print(sum(b * c(0.25, 0.5, 1, 0)[seq_along(b)]))
  print(sum(b * c(0.03125, 0.0625, 0.125, 0.25)[seq_along(b)]))
}
print(sqrt(3/5))
print(qt(pnorm(c(-1, 1)), 5) * sqrt(3/5))
print(2/(1 + 0.999999999))
print(qgamma(2 * pnorm(1) - 1, shape = 2)^2 / sqrt(gamma(6)))
print(-log(2 * pnorm(-1))/sqrt(2))
print(exp(0.125 + 0.125 * (2 - sqrt(2/pi)) - 0.125 * (-2)))
print(exp(0.125 + 0.5 * (0 - 0.125) + 0.125 * (2 - sqrt(2/pi)) - 0.125 * (-2)))
print(exp(c(0.5, 0.25, 0.125)))
print(plogis(1))
print(1 - exp(-1))
print(sqrt(0.25) + sqrt(0.75))
```

## Hand calculations

The fixed-shock controls below use only substitution and exact rational
arithmetic apart from the transcendental functions listed above.

- Trend increments 0.75, −0.25 and 0.25 give trend levels 0.75, 0.5 and
  0.75. A single unit shock gives cycle 1, 0, −0.25. Measurement errors
  are 0, 0.125 and −0.125. The delayed unit driver with gain two yields
  signal 0, 2, −2 before observation errors.
- The state example begins at (1,0). The deterministic transition gives
  (2,0), and the rank-one process shock adds (2,1). The next transition
  yields (6,1). State differences and sums with offset (0,1) give (3,6)
  and (5,8), before adding measurement noise (−0.5,1) and (0.5,−1).
- The linear distributed lag on levels 2, 1, 1 contributes 2, 2, 1.5.
  The signed version contributes 2, 2.75, 2.75. After adding the shocks
  1, 0, −1 and half of lagged response, the two terminal levels are
  2.25 and 3.875. Dividing each lag sum by 0.5 gives the long-run effects
  3 and 0.5. In the two groups the initial responses 2 and −0.5 miss
  targets 3 and −1.5 by −1 and 1 respectively. The following date removes
  half and all of those errors.
- For conditional variance, the initial variance is one, the first
  innovation is −2 and the intercept is 1/8. ARCH adds 4/8 to the
  intercept. GARCH adds 1/2 more, and GJR a further 4/8. The power model
  squares a transformed magnitude of three, giving 1.75. Integrated
  variance adds 4/8 and 7/8 to the intercept. The component model's
  permanent part is 1.25 and its transitory part is 3/8. Truncating
  the fractional polynomial after weights 3/8 and 5/32 gives 1/6 +
  4(3/8) + 5/32 with presample variance one. The two log models use
  the Gaussian absolute mean and zero presample centered shocks. Their
  exponentials appear in the R block. See also the independent
  [conditional variance controls](conditional_variance.md).
- Perfect negative leverage with log-volatility scale 0.5 gives log
  variances 0, 0.5 and 0.25. For the Markov chain, normal probabilities
  at 1, −1 and 0 respectively exceed 0.75, fall below 0.5 and equal
  0.5. A tie switches state. The threshold design uses the preceding
  observation and a strict inequality. Both smooth links are checked
  at distance one.
- Common shocks 1, 0, −1 yield walk 1, 1, 0 and stationary path 1, 0.5,
  −0.75. Both receive the same deterministic levels 1.25, 1.5 and 1.75.
  Break shifts are 0, 1 and 1.5. Seasonal feedback contributes one or
  one half on date three. Sinusoidal shifts are 2, 0 and −2. Doubling
  lagged levels from the second date gives 1, 2, 3. Tripling the
  post-split deviations changes the last shock to −3.
- In the cointegrated system the independent walk stays at one and the
  stationary spread halves twice. The predictive system receives the
  additional lagged-driver inputs 0, 2 and 1. The panel's first shocks
  combine common loading 0.5 and independent loading √0.75. With no
  second shock the stationary alternative halves each first value.
