# Global decisions and sovereign debt

The controls for Stage 12.5 use analytic examples and independent computations
in base R 4.6.1. Run `Rscript --vanilla tests/reference/defaults.R` from the econ
crate to regenerate the reference values. The script runs separately from the
tests. It uses explicit model inputs and has no dependency on engine results.

## Finite decisions

The four feasible policies in the dry and wet crop problem give the following
pairs of present values by direct solution of the discounted Markov system.

| Dry | Wet | Dry start | Wet start |
| --- | --- | ---: | ---: |
| Wait | Wait | 0.9574468085106387 | 3.0851063829787244 |
| Wait | Harvest | 1.040462427745665 | 3.352601156069365 |
| Irrigate | Wait | 3.010471204188483 | 4.057591623036651 |
| Irrigate | Harvest | 7.066246056782342 | 8.643533123028400 |

The final policy dominates from both states. Value iteration, exact Howard
policy iteration and Anderson acceleration must recover it within 2e-11,
allowing for the 1e-12 stopping residual and discount of 0.9. A perpetual
unit reward with discount 0.99 has present value 100. The five-step test
requires Anderson to reach that value within 1e-8 and residual 1e-10.

## Spectral controls

The [anisotropic Smolyak construction](https://www.nber.org/papers/w19326)
uses nested Chebyshev extrema and distinct polynomial increments. The
production problem allows polynomial rewards and transitions, one bounded
continuous control and independent standard normal innovations. The impulse
calculation uses paired, caller-supplied innovation paths.

* For reward 0.75x² + xu − u², the optimal control is x/2. With next state
  x/2 + ε/4 and discount 0.5, matching constant and quadratic terms yields
  V(x) = 8x²/7 + 1/14. A standard normal has variance one. The probe at
  x = 0.5 gives 5/14. The 1e-12 variance and 1e-11 probe tolerances cover
  tabulated quadrature weights and linear-solve rounding.
* For reward −x² − u², next state x + u and discount 0.5, the stabilizing
  Riccati solution gives V(x) = −√2 x², u = −(√2 − 1)x. The probe comparison
  uses the requested Newton tolerance of 1e-9.
* The static reward −u⁴ + 1.75u² + 0.5u has derivative
  (1 − u)(4u² + 4u + 0.5). The global maximum is 1.25 at u = 1 despite
  a second local maximum at negative u. With an upper bound of 0.75 the
  optimum moves to that bound and gives 1.04296875. The 1e-11 tolerance
  covers control rescaling, polynomial evaluation and interpolation.
* For the undiscounted single decision with reward x⁴ + y² − u², the
  five-node sparse grid interpolates x⁴ as x². At (0.5, 0.25) the absolute
  error is 0.1875. Adding only the second x increment gives seven nodes,
  value 0.125 and exact polynomial reproduction to 1e-11.
* Under x' = x² + ε/4 and the first reward at zero discount, a unit pulse
  from zero gives an initial state difference of 0.25 on each path. The
  second differences for baseline innovations (0,0) and (1,0) are 0.0625
  and 0.1875. The mean is 0.125. Controls respond by half these amounts.
  Both grid endpoints exit the domain for every one of five normal nodes.
  The solver reports extrapolation and independent probe errors.

## Sovereign debt

The [Arellano model](https://doi.org/10.1257/aer.98.3.690) motivates the
short-debt benchmark. Here the income chain and default output schedule are
explicit. Positive face values are liabilities. Exclusion extinguishes debt,
re-entry begins at zero and recovery is an external fraction of scheduled
service. For maturity λ and coupon z, service per unit is λ + (1 − λ)z.
Lenders price the surviving claim at its next market price after issuance.
The pricing probabilities are proportional to transition probability times
next income raised to minus the lender risk coefficient. One riskless unit
due next period at 4% costs 25/26, with zero spread. With inherited face
two, default output 0.95 and certain re-entry, default at date zero gives
debt to output of 40/19 followed by debt-free access. A four-date sample
contains one default and one excluded date.

The two-income, four-debt-node control solves a ten-state linear system
including the two excluded states. R stabilizes the entire policy at each
trial price before updating prices. The Rust solver updates the schedules
jointly and checks undamped pricing, decision and policy errors separately.
Both start at safe prices. The short and long examples use joint price
weights 0.5 and 0.1 respectively. Discontinuous choices can admit several
fixed points, so these comparisons establish the stated branch only. The
price tolerance of 1e-10 for one-period debt and 1e-9 for long prices and
values allows repeated discounting and resale at a 1e-11 solver tolerance.

The continuous debt test uses R's bounded Brent search with linear
interpolation. The upper endpoint is analytically optimal at inherited
face 0.4. The interior choice and present values allow 2e-6 for Brent
termination error accumulated at discount 0.95. The uniform additive
repayment-shock control computes every pairwise crossing and integrates
each winning interval numerically. The centered nested taste-shock
control sums the exponentials directly. The 2e-8 tolerance covers
fixed-point iteration and quadrature near moving choice boundaries.

With face 50 and output at most 1.2 even full refinancing at the safe price
cannot service old debt. The zero-debt value is five times expected utility
on [0.8, 1.2]. Numerical integration gives −0.03374113494858306 for log
utility and −0.0683138513520548 for risk aversion two. The 1e-9 tolerance
covers the discounted stopping residual and perturbations of 1e-14 in risk
aversion. In the safe two-node control with discount 0.99, positive issuance
is initially attractive at zero debt under zero continuation values. At
convergence, both states issue zero and values are zero and log(0.6). The
1e-8 tolerance propagates a 1e-10 Bellman residual at discount 0.99.
