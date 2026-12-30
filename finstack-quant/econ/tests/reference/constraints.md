# Constrained transitions and nonlinear minimization

All data are original synthetic levels. The checks in
`tests/structural/constraints.rs` use analytic controls and a separate
R 4.6.1 enumeration prepared offline. No reference runtime is needed to
execute the tests. Absolute tolerances of 1e-11 or 1e-12 on small linear
systems allow for differences in pivot ordering. The nonlinear checks
use declared equation or KKT tolerances of 1e-10 and 1e-8.

## Methods and signs

The [Guerrieri and Iacoviello OccBin method](https://www.federalreserve.gov/econres/feds/occbin-a-toolkit-for-solving-dynamic-models-with-occasionally-binding-constraints-easily.htm)
switches linearizations on a candidate binding calendar. Here the binding
equation is a constant floor or ceiling on the designated variable. For
a rule written actual minus shadow, the multiplier on a floor equals that
raw residual. The multiplier on a ceiling equals its negative. For more
general gaps, declare a model variable equal to the gap by a separate
identity and pair it with the displaced equation.

A new announcement triggers a re-solve conditional on the realized lag,
with previously announced innovations still known. Decision-time leads
are retained. This uses the information convention in the
[Dynare manual on deterministic simulations](https://www.dynare.org/manual/the-model-file.html#deterministic-simulation).
A single initial lag and a single terminal lead correspond to the
one-lag, one-lead model representation. Earlier histories can be carried
in additional lag states. An implicit OccBin boundary applies the unique
stationary linear policy to the last deviation. A fixed terminal level
is taken literally. Its error measures violation of the boundary equation.
Distance to the steady state is reported separately. A terminal lead on a
bound or too few consecutive slack dates fails a requested return to slack.

Mixed complementarity uses the natural residual
`x − projection_[lower,upper](x − F)`. In a projected row the generalized
derivative uses the paired variable's unit vector. Elsewhere it uses the
original equation gradient. See Facchinei and Pang, *Finite-Dimensional
Variational Inequalities and Complementarity Problems*, Springer (2003).
A banded partial-pivoting solve handles the stacked Jacobian including
cross-date pivots and the policy derivative at the final date.

## Transition controls

- With `x(t) = 0.5 x(t−1) + e(t)`, zero history and first innovation −2,
  the floor −1 binds once with multiplier 1. Subsequent levels −0.5 and
  −0.25 give terminal lead −0.125. Initial lag 2 and innovation 1 give the
  strictly slack path (2, 1, 0.5). The sign-reversed equation `−x−e=0`
  at e = 2 would require a negative floor multiplier. No complementary
  solution exists and the two regime guesses cycle.
- For `x(t) = 0.5 x(t+1) + e(t)`, three dates and terminal 2, a shock of
  4 on date one gives (2.25, 4.5, 1) when known from date zero. A surprise
  at date one leaves the initial level at 0.25 with anticipated lead 0.5.
- The positive-domain equation
  `x(t)^2 − 0.5 x(t−1) − 0.25 x(t+1) − 0.25 = e(t)` has steady level 1.
  Initial lag 2, terminal lead 3 and innovations (2, 7) give levels (2, 3)
  by substitution. For the separate projected equation `x² − 1 − e = 0`,
  the interval [0.5, 2] and innovations (−2, 8, 1.25) yield (0.5, 2, 1.5)
  and signed multipliers (1.25, −5, 0).

## Independent simultaneous-regime enumeration

In variable order (x, y), each two-row residual equals the current vector
less the lag multiplied by rows (0.4, 0.1), (0.2, 0.3), the lead multiplied
by diagonal (0.1, 0.2), and innovations. Both boundaries are zero.
Innovations are (−3, 2), (−1, 0), (0, 0). Limits are x ≥ −1 and y ≤ 1.

The independent R calculation stacked the three diagonal identity blocks,
negative lag blocks below them and negative lead blocks above them. For
each of the 64 binary masks in `expand.grid`, the selected rows were
replaced with unit vectors and right-hand sides −1 for x or 1 for y.
Base R `solve` computed each full six-by-six solution with LAPACK. Checking
the original inequalities and signs to 1e-9 retained only mask
(1, 1, 1, 0, 0, 0). The solution in date order was
(−1, 1), (−1, 0.06382978723404252),
(−0.39361702127659576, −0.18085106382978725).
The first three signed multipliers were 2.1, −1.012765957446808 and
0.3393617021276596. The production declaration deliberately reverses the
equation order while keeping the variable and bound axes unchanged.

## Optimization controls

The optimizer uses exact derivatives in sequential quadratic programming,
with sparse [Clarabel interior-point subproblems](https://clarabel.org/v0.11/examples/example_qp/).
The returned candidate must satisfy the original stationarity, feasibility
and complementarity tests. Negative Lagrangian curvature on the tangent
space also fails. The test is local and conservative at degenerate corners.

For `(x + 2)² / 2` on x ≥ 0, the unconstrained stationary point −2 lies
outside the interval. At 0 the derivative 2 equals the lower multiplier
and the objective is 2. For half the squared Euclidean distance to (2, 0)
subject to `x² + y² ≤ 1` and `y = 0`, the nearest feasible point (1, 0)
gives 0.5. The cap gradient (2, 0) offsets the objective gradient (−1, 0)
with multiplier 0.5. The equality multiplier is zero. An unconstrained
stationary maximum of `−x²` is rejected.

## New Keynesian floor

The independently declared QuantFloor in
[`julia/structural_check.jl`](../../../../goldens/data/econ/julia/structural_check.jl) supplies an additional
replication case. With no further shocks the unconstrained solution for
a natural-rate state r has gap r, inflation 0.25r and policy rate 0.625r,
and the state decays by half each period. A negative unit demand innovation
sets the initial state to −0.01. The floor of −0.005 binds at impact only.
Substituting the next period's slack continuation into the spending and
pricing equations gives −0.01125 for the gap and −0.0026625 for inflation.
The implied shadow rate is −0.00680625, leaving multiplier 0.00180625.
The positive disturbance leaves all three checked dates slack. These tests
use a 1e-10 absolute tolerance for the generalized Schur continuation.

The persistence stress case uses a unit impact and coefficient 0.999 for
16,384 dates. Independently raising the decimal coefficient to powers
1,000 and 16,383 at 70-digit precision gives 0.36769542477096404463 and
7.6101568207316293866e-8. The absolute 1e-12 threshold allows for repeated
binary rounding. A full double-precision Jacobian would occupy 2 GiB.
The band factor stores four doubles per date for this scalar path.
