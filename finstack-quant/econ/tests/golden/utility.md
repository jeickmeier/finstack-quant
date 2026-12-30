# Recursive utility, pricing kernels and zero-coupon curves

Stage 12.3, D127, Quant 0.11.0 development. The [Rust controls](../structural/utility.rs)
use original calibrations. Reference values were prepared separately with
mpmath 1.4.1 at 60 decimal digits using closed-form normal moments, a
direct integral and independent Hermite roots. No reference runtime is
used by the tests.

## Model and units

The household consumes the endowment. Write g for log consumption growth,
v for log utility per unit of current consumption and c for the log
certainty equivalent of next utility per unit of current consumption.
The time aggregator power is a = 1 − 1/ψ, and risk power is b = 1 − γ.
The following log equations use the consumption normalization in
[Backus, Routledge and Zin, section 4](https://pages.stern.nyu.edu/~dbackus/GE_asset_pricing/Zin_lausanne/BRZ_returns_latest.pdf#page=8).

```text
c = log E[exp(b (g + v_next))] / b
v = log(1 − β + β exp(a c)) / a
log M = log β − g/ψ + (1/ψ − γ) (g + v_next − c)
log M_nominal = log M − log inflation factor
```

At b = 0 the certainty equivalent is the conditional mean of log next
utility. At a = 0 the current log value is βc. The implementation centers
power means before exponentiation, including near the geometric limit.

Two persistent states describe predictable growth x and a volatility
index h. Four independent standard normals drive news e, volatility u,
transitory growth z and inflation w. With scale s = exp(tanh(h)),

```text
g = μ + x + s σ z
x_next = ρ x + s ν e
h_next = ρ_h h + η u
log inflation factor = π + λ x + d_z z + d_e e + d_w w
```

The bounded log scale keeps Gaussian growth moments finite, including at
high risk aversion. This is a specified long-run risk endowment model.
It does not replicate an entire DSGE preset. The deterministic value sets
all uncertainty to zero. The risky value is evaluated at x = h = 0
with the same conditional law used throughout the recursion. Each state
axis encloses every transition for the requested Gaussian nodes. Interpolation
uses log values and log prices, with no extrapolation. The maximum grid
residual describes the discrete recursion. A separate relative pricing
check re-evaluates discounted future prices in levels.

Bond prices are conditional on the risky steady state. Annual continuous
yields use model periods per year. The term premium is the yield less the
annualized physical expectation of average future one-period log rates.
Asset moments refer to one period at the same state. The equity proxy
pays exp(L g), with leverage L. It is a one-period claim.

## Constant and transitory risk

With flat consumption and prices, β = 0.98 gives first and second unit
bond prices 0.98 and 0.9604. Utility per consumption is one. The same
values hold within 1e−14 when the standard deviation is 1e−9 because the
normal moment corrections are quadratic.

With only transitory growth risk, put f = μ + b σ²/2. Normalized utility
is `[(1−β)/(1−β exp(a f))]^(1/a)`, with log limit βf/(1−β).
Use f = μ for its deterministic counterpart. The log real kernel is
`K − γ σ z`, where `K = log β − μ/ψ + (1/ψ−γ)(μ−f)`.
For any normal linear form the mean of its exponential is the exponential
of its mean plus half its variance. Applying this identity to the real
kernel, nominal kernel and real kernel times the levered payoff gives
the independent prices. The expected gross equity return is
`exp(γ L σ²) / E[M]`. Its standard deviation is the gross mean times
`sqrt(exp(L² σ²)−1)`. The Hansen–Jagannathan bound is
`sqrt(exp(γ² σ²)−1)`.

For β = 0.96, γ = 4, ψ = 1.5, μ = 0.01 and σ = 0.08, the independent
order-five Hermite calculation gives V/C = 1.009662417714334 and a
one-period price of 0.9721077161995663. The exact normal results are
1.0096624175469884 and 0.9721077165295061. Orders ten and fifteen use
the exact targets with 2e−13 absolute tolerance. The order-five reference
was prepared with `mpmath.gauss_quadrature(5, "hermite")`, scaling the
abscissas by √2 and weights by 1/√π.

The high-risk case uses γ = 100, β = 0.995, ψ = 1, μ = 0.05 and σ = 0.002.
V/C is 20142.715734352955 and its direct power −99 underflows binary64.
The 1e−8 absolute level tolerance allows less than 5e−13 relative error
on this scale. The one-period real price is 0.9468500487151295.

## Persistent news and the full strip

At ψ = 1 and constant volatility the exact log solution is A + Bx,
where B = β/(1−βρ), S = σ² + (Bν)² and A = β(μ + bS/2)/(1−β).
The real log kernel is affine with intercept
`k = log β − μ − b²S/2` and loadings (q, r, j, l) on (x, z, e, w)
equal to (−1, −γσ, bBν, 0). Subtract the inflation intercept and
corresponding loadings for the nominal claim.

The reference integrates the joint normal distribution of the full
maturity strip at once. For maturity n its log price at x = 0 is

```text
n k + n (r² + l²)/2 + 1/2 sum over i=0,...,n−1 of
    [j + ν q (1−ρ^i)/(1−ρ)]².
```

The expected short rate remains at its initial level because the state
has zero conditional mean at every horizon. At maturity 12, real and
nominal prices are 0.27554270240215254 and 0.26184848309103335. With
12 periods per year the premia are −0.0106415251383807 and
−0.006087458314116461. The 2e−12 tolerance includes the value iteration
error for β = 0.9 with a 1e−13 residual bound.

## Persistent volatility

At γ = ψ = 1, β = 0.97, σ = 0.04 and zero mean growth and news,
V/C is one. The second bond price is the first price times β times
the standard-normal integral of `exp(σ² exp(2 tanh(0.1 u))/2)`.
Direct integration over ±12 standard deviations gives 0.9424215850281428.
The 1e−7 tolerance covers log-price interpolation on 401 h nodes. For
ρ_h = 0.4 and order ten, spacing is under 0.0041 and the second derivative
of the one-period log price is bounded by 0.036, giving interpolation
error below 7.6e−8 before integration.
