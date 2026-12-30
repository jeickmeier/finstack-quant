# Generations and continuous time · Stage 12.8

The [Rust controls](../structural/generations.rs) use hand calculations
and the [independent R systems](structural_r.md). The models have explicit
calibrations. The [preset register](structural_presets.md) records the
separate status of complete published calibrations.

## Finite ages and pension reform

The life-cycle model has deterministic efficiency by age, CRRA utility,
no borrowing, perfect annuities, no bequests, constant births and a
pay-as-you-go pension. Age probabilities are successive survival products
normalized to sum to one. A surviving saver receives the gross capital
return divided by survival. Retirement starts when efficiency entries end.

For each possible future exhaustion date, consumption is affine in current
cash. Work backward from the last age, where consumption exhausts cash.
An interior policy gives next consumption equal to current consumption
times the gross return multiplied by discount, raised to the inverse risk
aversion. The survival factor in the utility weight cancels the mortality
credit. Taking the minimum over the resulting lines enforces all interim
borrowing constraints. At each trial capital path the forward pass starts
with pre-reform holdings and redistributes assets among survivors. The
solver updates trial capital by half the supply imbalance and requires
all markets to clear. The last tax persists. Every final cohort holding
must be close to the new stationary age profile.

With survival (0.5, 0), population weights are 2/3 and 1/3. One worker
supplies one labor unit. Production is six times the geometric mean of
capital and labor. Capital depreciates fully. Write x for the square root
of capital per worker. The wage is 3x and the gross return is 3/x.
Log utility and discount one give worker saving of x at zero tax.
Stationarity gives x = 1, per-capita capital 2/3 and worker consumption 2.
A surviving retiree holds 2, consumes 6 and leaves zero.

A permanent 20% tax raises 0.4 on impact and pays each retiree 1.2.
The Euler equation and budget give worker saving of 0.8x less 2/15 times
next period's squared x. Setting that saving equal to next capital per
worker gives next squared x equal to 12/17 of current x. Hence per-capita
capital next period is 8/17 and converges to 96/289. The 32-date test
checks the final age profile at 1e−7 and clearing at 1e−11. A single
date fails the terminal check. Price and quantity tolerance 1e−9 allows
for the root residual carried through marginal products.

The zero-tax regression also starts the capital bracket at 1e−24.
At that endpoint the level of aggregate saving is small while its
ratio to trial capital is enormous. Stationary and transition dates
must pass both absolute and relative capital tolerances. The goods
imbalance relative to output plus undepreciated capital must also
clear. At the actual root, available goods are 4, so the 1e−11
relative tolerance corresponds to 4e−11 in levels.

## Perpetual youth

The [Blanchard framework](https://www.nber.org/papers/w1389) here uses
continuous time, unit labor, log utility and fixed public debt B. Annuities
add mortality μ to the net interest rate r. Lump-sum taxes finance
government spending plus interest on B. Capital drift equals output less
depreciation, spending and consumption. Consumption drift equals
(r − ρ)C − μ(ρ + μ)(K + B) for discount rate ρ. Stationary candidates
come from the supplied disjoint brackets. Multiple candidates require
an explicit selection and the selected Jacobian must have one negative
and one positive eigenvalue. Dates report the local stable eigenmode
and the corresponding exact nonlinear drifts. The monetary extension
closes the Fisher relation with an active inflation rule centered on the
steady real rate. Monetary shifts affect nominal quantities only.

Output 2√K, ρ = μ = 0.5, B = 1 and zero depreciation and spending
give K = 1 and C = 2, with net rate 1 and annuity rate 1.5. The drift
Jacobian has rows (1, −1) and (−1.5, 0.5). Its eigenvalues are −0.5 and 2.
The stable consumption loading is 1.5. Starting at 1.1 gives consumption
2.15 and capital 1.0367879441171443 at time two. Target inflation 0.02,
feedback 2 and impact shift 0.01 give inflation −0.0365374107544077.
These small exact-root controls allow 1e−12.
With spending 0.875 and debt 0.125 the stationary equations instead
admit K = 0.25 and 1. The low root has two unstable directions. Selecting
the saddle at one gives consumption 1.125. The solver rejects the
unselected pair and selection of the low root.

For every bracket, an exact endpoint or opposite signs must establish
a candidate before applying tolerance. The stationary Euler residual
is the consumption drift per unit of consumption. This matters at
small nominal scales. Without mortality and with positive consumption,
the rate must equal the discount rate. With productivity 1e−7, capital
share 0.5, depreciation 0.1 and discount 0.1, equating the marginal
product to 0.2 gives unique capital 6.25e−14 and consumption 1.875e−14.
Capital 1e−14 would instead give a net rate of 0.4. The regression
rejects disjoint false candidates and same-sign rates inside the
nominal tolerance. It checks the valid bracket at 1e−14 in rate units
and 1e−26 in levels, allowing for the sensitivity of the inverse
marginal product.

## Upwind HJB and forward probabilities

The [continuous-time model](https://www.nber.org/papers/w23732) uses
log utility, a Poisson labor process, liquid saving and optional illiquid
holdings paying liquid dividends. A discrete transfer menu incurs a
quadratic cost. For each feasible transfer, compare zero liquid drift with
the two feasible one-sided optima. A drift creates a nonnegative jump
intensity equal to its magnitude divided by the adjacent spacing. Missing
neighbors prohibit outward jumps. Discounted sparse policy evaluation
alternates with maximization until the optimal Bellman residual passes.

The exact same generator drives probability flows. A unique closed class
is required. Pinning a recurrent state allows a sparse transposed solve
for the invariant law before normalization. Mass divided by the product
of local trapezoid weights gives density. The transition uses implicit
Euler backward for values and forward for mass. Cobb-Douglas demand for
total wealth clears against beginning-of-interval asset supply. Temporary
productivity changes revert to the initial equilibrium after the requested
dates. The final population must be close to that equilibrium in L1.
The upper truncation mass and outward flux are checked separately.

- The row generator (−2, 2), (1, −1) gives masses 1/3 and 2/3.
  Equal efficiencies and discount rate 2 make households impatient at
  net rate 0.5. At capital and labor one with production √(KL), the wage
  is 0.5. All mass sits at the liquid floor one and consumes one. Each
  endpoint has weight 0.5. A one-interval 20% productivity gain gives
  consumption 1.2. The implicit value is log(1.2)/3 for a unit time step.
- With an additional grid (0, 1, 2), transfer menu (−0.5, 0, 0.5)
  and cost coefficient 0.2, the state with one unit in each account
  withdraws 0.5. Cash flow 1.5 plus the withdrawal less cost 0.025
  gives consumption 1.975. Its value log(1.975)/2.5 exceeds the value
  log(1.5)/2 from holding. The invariant mass remains at zero illiquid
  wealth.
- At zero interest, income and discount rate one, and liquid grid
  (0, 1, 3), value at the floor is zero. At the middle node the
  stationary equation is V = log(c) + (1 − c)V. The interior first-order
  condition gives cV = 1, so c is Euler's number and V is its reciprocal.
  This checks an active drift and a nonuniform grid independently.

Mass controls allow 1e−12. Equation errors and level controls use 1e−10.
Inverting a marginal value in the interior policy allows 1e−8 for the
consumption and drift levels. A one-interval eightfold productivity jump
leaves households above their baseline asset holdings, failing the
terminal check. A fixed net rate of 2 at discount 0.1 on the grid (0, 1)
pushes probability to the ceiling and fails the truncation check.

## Refining the liquid asset grid

Keep income and discount at one, interest at zero and the domain [0, 2].
At wealth one the continuous optimum consumes above income until liquid
wealth runs out. Consumption falls exponentially to one, then remains
there. Integrating this path gives initial consumption c satisfying
c − log(c) = 2 on the branch c > 1. Its root is 3.1461932206205825.

For spacing h the discrete first-order condition on that branch is
c times the backward value slope equal to one. Substitution into the
Bellman equation gives the scalar root below. The independent R 4.6.1
calculation uses Brent's method at successive wealth points. Rust solves
the whole sparse policy system. The table uses the node at wealth one.

| Cells per wealth unit | Consumption | Value | Absolute consumption error against continuum |
| --- | --- | --- | --- |
| 2 | 2.8819505689404066 | 0.40545456019431986 | 0.264243 |
| 8 | 3.0615854457145293 | 0.44556105450201017 | 0.084608 |
| 16 | 3.100910879773169 | 0.4541817889438679 | 0.045282 |

```r
options(digits = 17)
uniroot(function(c) c - log(c) - 2, c(1, 4), tol = 1e-14)$root
for (n in c(2, 8, 16)) {
    v <- 0
    for (j in seq_len(n)) {
        x <- uniroot(function(x) log(x) + (1 - 1/n)/x - 1 - v, c(1, 4), tol = 1e-14)$root
        v <- log(x) - 1 + 1/x
    }
    print(c(n, x, v))
}
```

The discrete targets allow 1e−10 on value and 1e−9 on consumption for
differencing and inversion at the finest spacing. Separate continuum
error bounds of 0.3, 0.1 and 0.05 capture the expected decrease in
discretization error on this policy. These controls do not establish
grid convergence for other preferences or the two-asset calibration.
