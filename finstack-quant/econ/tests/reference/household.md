# Household saving, labour and prices · stage 12.7

The [Rust controls](../structural/household.rs) call `household` and
`household_choices` directly. Monetary quantities are real levels per
person. All rates are net decimals per model period. The examples are
independent calibrations.

## Timing and invariant law

Income state i and beginning assets a give cash `(1+r[t])a + y[i,t]`.
Consumption plus end assets exhaust cash. The date-t row of the income
matrix sends state i to next period's income. The gross return on new
saving is `1+r[t+1]`. In a competitive firm economy, labour efficiency has
stationary mean one and competitive factor prices follow Cobb–Douglas
production. Public bonds are fixed in quantity. Their issuer stands
outside the household budget. This block does not impose a fiscal rule.

The one-asset block follows [Carroll's endogenous grid](https://www.nber.org/papers/t0309).
It interpolates next marginal utilities linearly on the exogenous grid.
After locating the endogenous cell, a safeguarded correction enforces
the Euler equation under the same asset lottery used to move households.
On the lower bound marginal utility can exceed discounted expected
marginal utility. On the upper bound the inequality reverses. Both bounds
are economic constraints. The upper mass and midpoint error identify
grids needing a higher ceiling or finer mesh. Each refinement inserts
midpoints where the largest statewise Euler violation reaches at least
one quarter of the largest violation across intervals.

A sparse transition splits continuous saving between its two neighbours.
A graph reachability check detects multiple closed classes. A supplied
joint initial mass selects a mixture. In particular block-diagonal
transition matrices with assigned class weights model distinct income
populations at common prices and preferences. Half-step iteration deals
with periodic chains while the reported stationarity error uses the full
transition. Borrowing or saving limits can bind with positive mass.

### Nearly absorbing states

Both operations first select one representative state in each closed
class. A backward probability recursion checks whether every state
reaches a representative with probability at least one half within
2,048 steps. The geometric tail then bounds the expected hitting time
by 4,096 steps. For a payoff bounded by one, subtracting its long-run
mean conditional on the starting state gives a payoff bounded by two.
The sum of this centered payoff up to the first representative solves
the Poisson equation with zero value at each representative. Thus the
1e−13 residual tolerance limits the L1 error to 8.192e−10 in exact
arithmetic, for the class mixture selected by the starting mass.

If that bound cannot be established and the chain has at most 128
states and one closed class, the solver uses
[Grassmann–Taksar–Heyman elimination](https://quanteconpy.readthedocs.io/en/latest/markov/gth_solve.html)
and verifies the result on the original transition. It computes exit
probabilities from the off-diagonal flows. This avoids subtracting a
near-unit self-transition from one. The histogram iteration count in
this case records the single verification step. Larger or multiclass
chains without the hitting-time bound return an error.

The rare-switching checks have zero interest and endowments one and
two. Flow balance with equal switching probabilities 1e−14 gives masses
one half each, hence consumption 1.5 in either label order. With entry
to the high-income state twice as likely as exit, masses are one third
and two thirds, giving consumption 5/3. Starting entirely in the first
state cannot alter those unique limiting weights. A separate three-state
example has slow absorption and two closed classes and must fail.

## Independent references

Run the [offline generator](household.py) with NumPy 2.5.5 using
`uv run --no-sync python finstack-quant/econ/tests/reference/household.py`.
It imports no Quant code. For each asset and income state it bisects the
Euler gap on the entire feasible savings interval. Interpolating identity
matrix columns at these decisions constructs the dense transition Q.
A direct linear solve of `(I - Q' + 11') d = 1` gives the stationary law.
On the seven-node benchmark, 1,000 successive dense matrix multiplications
from uniform mass differed from that solve by at most 1.89e−15 per cell.
For two separate permanent income groups earning one and two, initial
shares 0.25 and 0.75 give mean income 1.75. With discount 0.5 both groups
at the borrowing limit consume all of a surprise transfer of 0.01.

The benchmark uses discount 0.9, relative risk aversion 2, incomes 0.4
and 1.4, net return 0.02 and asset nodes 0, 0.25, 0.5, 1, 2, 4 and 8.
Unemployment transitions to employment with probability 0.18.
Employment transitions to unemployment with probability 0.02. Flow
balance gives unemployment 0.10. The independent solver obtains the
following levels and errors.

| Adaptive passes | Nodes | Mean assets | Largest midpoint error |
| ---: | ---: | ---: | ---: |
| 0 | 7 | 0.436930669911510 | 0.101988232245074 |
| 1 | 11 | 0.386206405353022 | 0.113970829390931 |
| 2 | 12 | 0.367564887119547 | 0.119156322212262 |
| 3 | 14 | 0.363796550217072 | 0.052648636359828 |
| 4 | 18 | 0.342972565510171 | 0.026748268254400 |
| 5 | 25 | 0.342887408457705 | 0.006916615053052 |

Coarse-grid consumption is 1.30873861339823. The first passes expose a
kink at the borrowing constraint. Even at 25 nodes the off-grid error
remains measurable. The tests check the specified discretizations without
claiming a continuum solution.

## Sequence derivatives and equilibrium

The [fake-news algorithm](https://www.nber.org/papers/w26123) combines a
backward news sweep with forward expectations and diagonal accumulation.
It includes the direct effect of the changing Markov matrix on the
distribution. Reported Jacobians are partials. Rows are outcome dates and
columns are dates of impulses announced before date zero. The independent
generator resolves the entire nonlinear transition for each signed,
dated perturbation with step 0.00001. The immediate consumption responses
to the rate, finding probability and transfer are 0.111433757943313,
0.009162577851995 and 0.296488137241369 respectively.

A three-date transition announces a transfer of 0.02 at date zero, a
rate increment of 0.01 at date one and a finding increment of 0.03 at
date two. Its directional expansion uses the paths at signed scales 0.01
and the unshocked path. The quadratic coefficients include the factor
one half. At kinks these are finite-step diagnostics.

In a bond economy, supply 0.4369306699115098 clears at 0.02. During
transition the solver uses the asset-return Jacobian as a fixed Newton
matrix with backtracking. Saving at date t clears against bonds plus
capital for date t+1. A two-date transfer path (0.005, 0) has clearing
returns −0.004297023664620 and 0.039991719197246. The second return pays
on the final date's saving and affects the terminal budget before all
later inputs revert to baseline. A separate Newton solve using fresh
finite differences of the entire path supplied those references.
At signed scales of 0.1 the same solve gives date-one consumption
1.307643250892944 and 1.309846814258854. The quadratic term is
0.00064191776690814. Bond holdings remain fixed. The expansion clears
the three auxiliary paths to 1e−13 because small-amplitude second
differences amplify any residual by the inverse squared amplitude.
For unit capital, unit labour, productivity one, capital exponent 0.25
and depreciation 0.21, competitive rentals net of depreciation are 0.04
and wages 0.75. A household holding its one-unit lower bound consumes 0.79.

## Search and matching

The beginning unemployed pool hires at rate f. Newly separated workers
cannot rematch until the next period. The model solves free entry
`cost = q J` and match values
`J[t] = productivity[t] - wage[t] + beta (1-separation[t]) J[t+1]`.
Stationary entry costs are calibrated from the supplied baseline rates.
The wage is a convex combination of the stationary norm and the Nash
wage `(1-share) benefit + share (productivity + cost × tightness)`.
[Hall's wage rigidity mechanism](https://pubs.aeaweb.org/doi/10.1257/0002828053828482)
motivates the fixed norm. Cobb–Douglas and Den Haan–Ramey–Watson matching
are available. Infeasible probabilities fail validation.

With matching efficiency 0.18, unemployment elasticity and bargaining
share 0.5, unemployment income 0.4 and productivity 1.4, tightness is
one and filling probability 0.18. The cost per vacancy is 0.09/0.208.
A productivity increase of 0.1 for one date gives the following direct
roots of the quadratic in the square root of tightness. Re-solving
household paths separately supplies the last column, the response today
to a marginal productivity increase next period.

| Wage rigidity | Impact vacancies | Impact wage | Consumption news derivative |
| ---: | ---: | ---: | ---: |
| 0 | 0.103551684968841 | 1.174030087672973 | 0.108133642695574 |
| 0.8 | 0.107353705551103 | 1.129528045671150 | 0.029195473505439 |
| 1 | 0.108493056000000 | 1.116346153846154 | 0.001513463254721 |

With wage rigidity 0.8 and separation semi-elasticity 1.5, the
productivity increase of 0.1 also lowers separation to
`0.02 exp(−0.15)`. Solving the quadratic with these changing job survival
rates and recomputing household paths yields impact consumption
1.055628224804852. The derivative with respect to an impact productivity
shock at baseline is 0.078564437877571.

With unit Den Haan–Ramey–Watson curvature, filling probability is
one minus finding probability, or 0.82. At discount 0.5 a temporary drop
from 1.4 to 0.1 under a fixed wage makes new hires unprofitable.
No vacancies are posted and the unemployment rate rises from 0.10
to 0.118 as existing jobs separate.

## Liquid saving and lumpy investment

The stationary portfolio block compares the maximum on every piece of
the interpolated continuation value. Inverting the marginal utility
against each local slope and checking the interval bounds allows nonconcave
envelopes, a concern in [discrete-continuous saving problems](https://ideas.repec.org/a/red/issued/11-275.html).
Illiquid assets are discrete. A change incurs one fixed goods cost.
Participation adds a work alternative with a utility cost. Positive
taste scale gives a logit distribution with mean-zero extreme-value shocks.
This block does not supply sequence derivatives.

With log utility, income one, zero liquid return, discount 0.9 and
illiquid positions 0 and 0.25 earning 0.5, entering from zero with cost
0.01 leaves consumption 0.74. Holding the stock thereafter consumes 1.125.
The entry and continuation values are 0.7589422281235294 and
1.1778303565638344 by geometric discounting. In the participation control
work income 1.5, outside income 0.5 and work cost log(3) give equal utility
at the borrowing constraint. Both alternatives therefore have probability
0.5. With taste scale 0.1 and discount 0.5 the value is −1.8 log(2).

Absolute tolerances of 1e−10 for grid values and 2e−10 for discounted
values allow accumulation of the fixed-point stopping errors. Jacobian
controls allow 2e−8 for central-difference cancellation and propagation.
Market-rate comparisons allow 1e−8 for inversion of a residual accurate
to 1e−9. The directional curvature comparison allows 1e−9 after division
by the squared amplitude. No independent runtime is needed by tests.
