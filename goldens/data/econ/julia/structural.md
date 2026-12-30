# Structural macroeconomics and policy · 30 December 2026

From the workspace root run `mise run econ-julia-test --stage 12`.
The [runner](run.sh) verifies the API inventory, starts the
[structural study](structural_check.jl), then runs the
[Bellman study](bellman_check.jl) and [preset controls](../../../../finstack-quant/econ/tests/reference/structural_presets.md)
in fresh processes. The reference is
[MacroEconometricModels.jl 2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/structural)
on Julia 1.13.5. Quant has no runtime dependency on either.

The structural study passed 68 numerical comparisons. The absolute
tolerance was 1e−12 except for the iterated employment distribution,
which uses 1e−11. Its maximum error was 3.59e−12 or less. All other
structural errors were below 3.56e−15. Four grid-policy trials also
passed. Each run checks that the [preset register](../../../../finstack-quant/econ/tests/reference/structural_presets.md)
covers every public constructor and verifies default return types.
No upstream implementations or fitted output arrays supply expected
values. The numerical controls are original hand calculations and
independent joint Gaussian calculations in base R.

## A monetary rule with two shocks

The structural study enters the following equations directly in the
Julia model language. Variables are quarterly decimal deviations from a
zero steady state in the order natural real rate r, output gap x,
inflation π and policy rate i. Demand d and monetary policy m are
independent, serially uncorrelated unit-variance innovations. Expectations
use all information through the current quarter.

```text
r[t] = 0.5 r[t−1] + 0.01 d[t]
x[t] = E[t] x[t+1] − i[t] + E[t] π[t+1] + r[t]
π[t] = 0.96 E[t] π[t+1] + 0.13 x[t]
i[t] = φ π[t] + 0.25 x[t] + 0.0025 m[t]
```

The baseline has φ = 1.5. The alternative sets φ = 2 and holds every
other parameter fixed. The nominal floor, when invoked, is −0.005 in
deviation units. The two shocks shift their equations by 100 and 25
basis points respectively.

For the persistent state, write x = a r and π = b r. The Phillips
curve gives b = 0.13 a / (1 − 0.96 × 0.5) = a/4. Substituting in the
spending equation gives a = 1 / (0.75 + (φ − 0.5)/4). Every response
to d halves after impact. For the transitory shock both expected future
responses vanish. The impact gap is −0.0025 / (1.25 + 0.13 φ), inflation
is 0.13 times this gap and the rate is its negative.

| Rule and unit shock | Natural rate | Gap | Inflation | Rate |
| --- | ---: | ---: | ---: | ---: |
| Baseline demand | 0.01 | 0.01 | 0.0025 | 0.00625 |
| Baseline policy | 0 | −0.001730104 | −0.000224913 | 0.001730104 |
| Stronger rule, demand | 0.01 | 0.008888889 | 0.002222222 | 0.006666667 |
| Stronger rule, policy | 0 | −0.001655629 | −0.000215232 | 0.001655629 |

The `:gensys`, `:klein` and `:blanchard_kahn` requests all returned
stable, determinate solutions and matched the baseline transition,
three response dates and new-rule impacts. These are three public entry
points within one reference package. The algebra above is the separate
solution. The first transition column is (0.5, 0.5, 0.125, 0.3125)
and every other column is zero. For each outcome the three-period
forecast variance splits between the squared demand impact times
1.3125 and the squared policy impact. The rate share attributable to
policy is 0.05516228.

With a negative unit demand shock the baseline impact rate would be
−0.00625. The floor binds only on impact. Next quarter's gap and
inflation are −0.005 and −0.00125. Substitution at the floor gives
impact (−0.01, −0.01125, −0.0026625, −0.005). The six-quarter OccBin
path checks all four variables and the regime sequence. A positive
shock never binds and retains the linear path.

## Measurement and estimation

Observing r and i makes the contemporaneous two-shock loading matrix
triangular with nonzero diagonal. The minimal system has one lagged
state. The study checks all four ABCD matrices, invertibility and unit
shock recovery through two leads in the absence of measurement noise.

For the separate likelihood exercise, independent observation errors
have standard deviation 0.001. Three rows are (0.01, 0.00625),
(0.005, 0.003125) and (0.0025, 0.0015625). Let a and b be the two
columns of the baseline impact matrix restricted to r and i. The
joint stationary covariance block for dates j and k is

```text
0.5^|j−k| (a aᵀ) / 0.75 + 1[j=k] (b bᵀ + 0.000001 I).
```

The six-dimensional Gaussian density evaluated by a direct determinant
and solve gives log likelihood 26.277231963729104. Julia's observation
model and smoother agree. The identification test for φ alone has rank
one using two autocovariance lags. This checks the likelihood at the
declared parameter, without claiming an estimated rule from three dates.

An independent scalar exercise observes (0.2, missing, −0.1, 0.4).
The retained dates are 1, 3 and 4. Their covariance entries are
0.12 × 0.5^|j−k| plus 0.01 on the diagonal. The joint log density
is −0.7537390281629566. Multiplying the observed-data precision
solution by the full-to-observed latent covariance gives smoothed
states (0.18228196, 0.04563922, −0.06818390, 0.35659080).

## Other stage controls

| Stage | Independent control and scope |
| --- | --- |
| 12.1 | Starting at 1.9, a root of x² = 4 on the positive branch has level 2 and derivative 4. |
| 12.2 | The original demand, spending and production examples check levels, transition, impact, responses and simulated paths. See [their initial conditions](README.md#forecasting-and-economic-systems). |
| 12.3 | For persistence 0.8 and innovation loading 0.3 the autocovariances are 0.25, 0.2 and 0.16. Impact and two later responses are 0.3, 0.24 and 0.192. Second- and third-order solutions retain these values, with zero nonlinear terms. A separate constant discount 0.98 gives a two-period price of 0.9604. |
| 12.4 | The monetary floor checks one binding period and an entirely slack episode. |
| 12.5 | The three-stock grid uses discount 0.5, next stock 1−sale and two explicit objectives. Both optimal policies agree with fixed hand targets under zero and five Howard steps. A separate seven-debt, five-income economy has no default on the tested grid. Every one-period risk-neutral price equals 25/26 at 4%. |
| 12.6 | The two joint Gaussian density controls above check likelihood, missing-date smoothing and identification. |
| 12.7 | With no immediate rematch, separation 0.02 and finding 0.18 give unemployment 0.02/0.20 = 0.10 by equality of inflows and outflows. |
| 12.8 | Four ages, five asset nodes, no bequest, unit pension and zero interest give terminal spending from 1 to 3 and zero terminal assets. The two-state continuous generator with exit rates 2 and 1 has invariant masses 1/3 and 2/3. |
| 12.9 | A white-noise target of variance 4 under quadratic loss retains variance 4 at zero bits and 1 at one bit. The latter is also checked via the Sims preset with explicit overrides. |
| 12.10 | Projecting gaps (1, 2) onto the single direction (1, 1) selects −1.5 without bounds and −1 with a floor of −1. Julia reports half the squared loss, 0.25 and 0.5. Quant reports sums of squares, 0.5 and 1. |

These examples cover specific numerical controls. They leave full
published preset replications, risky recursive utility and term premia,
large transition systems, particle inference, heterogeneous-agent
equilibrium responses and model-bank evidence to separate qualification.
