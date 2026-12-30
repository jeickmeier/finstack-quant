# Ho–Kalman and the household estimation bridge

Stage 12.7, Quant 0.11.0 development. The [Rust controls](../structural/realization.rs)
use impact-first responses and fixed analytical or independently computed
reference values. No singular-vector sign convention is assumed.

## Timing and rank

The realization uses the [Ho–Kalman construction](https://doi.org/10.1524/auto.1966.14.112.545).
For response blocks `G_j`, the first response `D = G_0` loads directly on
the date-zero innovation. Subsequent responses are `G_j = C A^(j−1) B`.
The two Hankel arrays contain blocks with lags `i+j+1` and `i+j+2` for
zero-based block indices i and j. The implementation balances the retained
left and right factors using the square roots of the singular values.
The cutoff scales the largest singular value by the larger of the requested
relative tolerance and machine epsilon times the greater Hankel dimension.
At least one lagged mode must be identified. Truncation cannot split a
numerically tied singular subspace because the retained direction would
depend on an arbitrary rotation. The returned reconstruction
error includes observations beyond the last fitted lag.

* The scalar example has D, B and C equal to one and A equal to 0.5.
  Its 2 by 2 Hankel matrix is the outer product of (1, 0.5) with itself,
  with singular values 1.25 and zero. Its held-out fifth lag is 0.0625.
* In the two-input example the lag-one block is diagonal with entries 3
  and 1, followed by decay factors 0.5 and −0.25 respectively. Truncating
  to rank one drops a unit lag-one response. The direct cross effects of
  1 and 2 are unaffected by truncation.

## Gaussian likelihood and forecast

Inputs and extra measurement disturbances are independent across dates.
For diagonal input variance Q and extra observation variance R, the
process, measurement and cross covariance blocks passed to
`linear_states` are BQBᵀ, DQDᵀ + R and BQDᵀ. This preserves the information
in today's direct response about tomorrow's state.

The scalar control starts from a known zero state with both variances one.
The observations and next forecast target are jointly normal with covariance

```text
2    1    0.5
1    3    1.5
0.5  1.5  3.25
```

Conditioning directly on the first two readings (1, −1) gives log density
−3.3425960226263953, forecast −0.5 and variance 2.5. The independent
calculation uses the determinant 5, quadratic form 1.4 and regression
coefficients (0, 0.5). In the stationary variant the first measurement is
missing. The unconditional variance of the second measurement is 10/3,
so its log density at zero is −1.5209249353676408. Tolerances of 1e−13
for the small factorizations and 1e−12 for conditional moments allow
binary64 rounding in decomposition, filtering and smoothing.

## News timing

The household example uses the same two-state economy and seven asset nodes
as the [household controls](household.md). The independent NumPy calculation
uses Euler bisection and an explicit joint transition matrix, with a fresh
solve for a date-zero rate or job-finding impulse. The following rows are
output dates. Each entry is an aggregate level derivative.

| Date | Consumption / rate | Consumption / finding | Assets / rate | Assets / finding |
| --- | ---: | ---: | ---: | ---: |
| 0 | 0.111433757943313 | 0.009162577851995 | 0.325496911954271 | −0.009162577840893 |
| 1 | 0.082507730891912 | 0.082347413032924 | 0.249499119284180 | 0.008306757570686 |
| 2 | 0.063792886295655 | 0.071084172026392 | 0.190696215379704 | 0.017388720699452 |

The test passes the public household result directly into `realize`. Column
zero of each date-by-news matrix follows the unanticipated impulse. Later
columns encode anticipated shocks and are excluded. The 2e−8 derivative
tolerance is inherited from the independent household comparison.

The same household call includes an observed zero deviation in both series
on the first date and requests a one-period forecast. Independent unit
input and measurement variances imply first-date covariance S = I + DDᵀ.
With G the second row of response blocks above, direct Gaussian conditioning
gives forecast covariance S + GGᵀ − GDᵀ S⁻¹ DGᵀ. Evaluating these 2 by 2
expressions in mpmath 1.4.1 at 40 digits gave log density −1.8938935140603508
and forecast covariance entries 1.0253922950198366, 0.05531547487847302
and 1.1617700509633223. The 5e−8 absolute covariance tolerance includes
propagated error from both independently differentiated response blocks.
