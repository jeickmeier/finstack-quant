# Structural declarations and equilibrium · 2026-12-30

The [production tests](../structural/model.rs) exercise the Rust `steady_state`
operation on original equations. The Python spelling is `steady_state` and the
WASM spelling is `steadyState`. The declarations contain no executable host
code. Coefficients, bounds, grid points and initial conditions use model units.

## Reading a declaration

The first variable fixes column zero at every date. `lag`, `current` and
`lead` select t−1, t and t+1. An innovation uses `shock` at t. A `parameter`
is fixed, while a coefficient to be calibrated is a variable with a target
equation. A binary operation consumes two preceding expressions, left operand
first. For example, this custom block solves a positive production level.

```json
{
  "variables": [{"name": "x", "initial": 1, "lower": 0}],
  "blocks": [{
    "name": "technology",
    "equations": [{
      "label": "production",
      "residual": [{"current": "x"}, {"pow": 2}, {"constant": 4}, "sub"]
    }]
  }],
  "solver": "trust_region"
}
```

Top-level equations retain declaration order. Block dependencies order the
next rows, breaking ties by declaration order. Agent controls then generate
optimality rows followed by the agent's laws. Equations can describe arbitrary
shock processes, constraints, calibration or clearing in this scalar language.
Each retains its label and source or declaration path. Structural sparsity
lists zero-based input columns across concatenated lag, current, lead and
innovation axes. A dependence can evaluate to zero at a particular point.
Rust extensions edit the typed representation through `transform` and repeat
the same checks as `build`. Only declarations and results need persistence.

`point` and `integrate` take a named, finite grid and its probabilities.
`expect` takes either the public information set, conditioning on all supplied
values, or a named finite distribution of hidden shocks. The latter averages
the entire expression across joint outcomes and leaves observed innovations
and dated levels fixed. A lead is a supplied continuation. The policy solver
specifies its stochastic law. A new model must explicitly augment its state
to represent additional dates. Generated conditions reject shifts beyond
one lag or lead and shifts of an unintegrated innovation.

For a flow payoff U net of information costs, the condition for choice c at t
sums the derivatives of U at t, discounted U at t+1 and U at t−1 divided by
the discount factor. Each derivative is with respect to c at t. Only terms
containing that choice enter the sum. The declared information set conditions
the result. Constrained agents include their shadow prices in the supplied
Lagrangian and add the corresponding restrictions as laws.

## Numerics

The compiler maps symbols to input slots and lowers expressions to acyclic
scalar graphs. Reverse accumulation computes gradients. Forward symbolic
partials followed by reverse accumulation supply symmetric higher derivatives
to perturbation and constrained optimization. These are raw derivatives
without factorials. See Griewank and Walther,
[Evaluating Derivatives](https://doi.org/10.1137/1.9780898717761).

At equilibrium all three dates use the same level and innovations are zero.
The static Jacobian sums the three dated derivative blocks. With row scales
R and variable scales S, the solver uses residual R⁻¹F and derivative R⁻¹JS.
Newton backtracks on squared scaled residuals. The trust-region method follows
the Cauchy and Newton dogleg and updates the radius using actual versus
predicted reduction. See Nocedal and Wright,
[Numerical Optimization](https://doi.org/10.1007/978-0-387-40065-5), chapters
3–4. Both methods and analytic verification require feasible levels and the
declared maximum scaled residual. The default is 1e−10. Small steps and
stationary least-squares points alone cannot certify an equilibrium.

Rank is checked on the scaled dated polynomial A + zB + z²C for lag, current
and lead matrices A, B and C. Full pivoting at one regular point suffices
even for a unit root at z = 1. The determinant has degree at most twice the
number of variables. A search over 2n + 1 distinct points fails closed if
every point is numerically singular, using 64n machine epsilons times the
largest matrix entry as the pivot cutoff. The policy solver performs its own
pencil classification so it can report singular cases. A chosen steady level
does not imply a unique stable stochastic solution.

`workspace_bytes` is a conservative planning charge for declarations, graphs,
dense derivatives, solver storage and host copies. The shared byte and
element-step ceilings apply before dense allocation and during iteration.
Higher-order tensor calls reserve additional storage separately. The charge
is an estimate rather than a measured process high-water mark.

## Independent controls

These controls were obtained before test execution, without importing Quant.

- For x² − 4 on x > 0, R 4.6.1
  [stats::uniroot](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/uniroot.html)
  on [0.01, 5] with tolerance 1e−14 returned 2 with zero residual. A centered
  difference at step 1/32 gave 4 exactly. Near 2 the slope is 4, so a scaled
  residual of 1e−10 allows about 2.5e−11 in x. The tests allow 3e−11 in x
  and 6e−11 in the slope. Both numerical paths start at 0.01. A bound of
  one above the root search region excludes the positive root. At x = 0,
  x² + 1 has zero merit gradient and nonzero residual.
- Target rate 2e−6 and stock equal to 1e14 times the rate imply stock 2e8.
  R 4.6.1 base `solve` on the two-row coefficient matrix with rows
  (0, 1) and (1, −1e14) and right side (2e−6, 0) confirmed these values.
  The two row scales are 1e−6 and 1e8. The absolute tolerances of 1e−16 and
  0.011 reflect these scales and the residual criterion.
- The AR equation is x(t) − 0.8x(t−1) − 0.3e(t). At zero innovations its
  fixed point is zero. Lag, current, lead and shock coefficients are
  −0.8, 1, 0 and −0.3. The static slope is 0.2. At persistence one a
  supplied constant level has zero static slope and a regular dated system.
- The household receives minus half the squared deviation from 2 and minus
  half the squared change from the lag. Information costs are half the
  squared choice. With discount 0.5 the condition is
  2 + c(t−1) − 3.5c(t) + 0.5c(t+1) = 0. The steady choice is 1. Charging
  the adjustment against the next choice instead gives coefficients
  (2, −5, 1) in lag, current and lead order.
- For the consumption Lagrangian log c + λ(2 − c), the budget implies
  c = 2 and stationarity gives λ = 1/2. The marginal condition has
  derivatives −1/4 and −1 with respect to c and λ.
- Hidden shock a has values −1 and 3 with probabilities 0.75 and 0.25.
  The conditional expectation of (a + 1)² + b is 4 + b. The second moment
  of an equally weighted grid at −1 and 1 is 1. The equilibrium level is
  5 and the innovation derivatives are 0 and −1.
- At all levels one, log current plus exp(lag − 1) minus reciprocal lead
  vanishes. Each dated derivative equals one. The static slope is three.

For unit-scale closed forms the 1e−14 to 1e−13 tolerances cover binary64
rounding through scalar arithmetic and linear solves. Error tests also cover
unknown symbols, invalid dates, open bounds, malformed probability weights,
stack underflow, surplus expressions, dependencies, rank and work limits.
