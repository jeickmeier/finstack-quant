# Aggregation, incidence and misallocation · 2026-12-29

Stage 11.7 D120, D121 and the incidence portion of E007–008. The Rust,
Python and WASM operation is `incidence`. The
[production tests](../macro_econ/incidence.rs) use original monetary tables.
The mathematical references are Baqaee and Farhi on
[nonlinear aggregation](https://www.nber.org/papers/w23145) and
[distortions](https://www.nber.org/papers/w24007).

## Calculation

Retain the 11.6 calibration at all shock scales. Negative flows fail by
default. With `network.adjust_negative`, the result lists each removed
flow once in `adjustments`, in supplier order then purchaser order with
final demand last. A missing purchaser denotes final demand. Normalize every monetary
flow by benchmark nominal GDP. Let B contain intermediate cost shares in
**purchaser rows**, F the primary cost shares, μ the gross markups and b
the household expenditure shares. Let s denote sector sales over GDP.

- Revenue Domar weights are s. They solve
  `(I − Bᵀ diag(1/μ)) s = b`. Cost weights λ solve `(I − Bᵀ) λ = b`.
  Factor cost exposures are `f = Fᵀ λ`. These coincide with factor
  income shares under competition.
- Write a, e and m for the log changes in productivity, physical
  endowments and gross markups. The first price response p solves
  `(I − B) p = m − a + F w`, with w the log wage response. For a CES
  nest of elasticity σ, each log cost-share derivative is
  `(1 − σ) (input log price change − weighted mean change)`.
  The price curvature is the weighted variance times `1 − σ`.
  Outer and inner log share derivatives add. The curvature of the
  intermediate price enters the outer equation at the intermediate share.
- Differentiate the revenue equation and market clearing
  `Fᵀ diag(1/μ) s = factor payments` using these share derivatives.
  Solve goods blocks with the common sparse solver conditional on each
  wage direction, then solve the factor system. At second order use the
  same linear operator with forcing from first-order products, nested CES
  variances, markup changes and squared log payment responses.
- Real log output changes by `−bᵀ p`. This equals the cost-weighted
  Hulten terms `λᵀ a + fᵀ e`, plus allocation terms
  `−λᵀ m − fᵀ (w + e)`. These contributions are local derivatives.
  The second derivative includes household price-index curvature.
  The exact response comes from separately solving the nonlinear
  equilibrium at each requested multiple of the original direction.

The ordinary path never constructs a shock Hessian. It stores the supplied
calibration, sparse goods links, factor system and directional vectors.
`full` also evaluates basis directions and their pairwise sums. Polarization
gives the analytical mixed derivatives. Price and wage Jacobians use output
rows and primitive columns. Primitive order is productivity by sector,
supply by factor, markup by sector. A separate central Hessian uses paired
positive and negative equilibrium perturbations, with four corner solves
for each mixed partial. The step is a log shock for coordinate comparisons
and a scale multiplier for the directional check. Solver noise in curvature
can grow as inverse step squared. Central checks tighten the requested
clearing tolerance to at most 1e−13. For small steps, the target falls
with step squared to a floor of 64 machine epsilons unless the caller
already requires greater precision. Full mode costs quadratically many
solves. Sparse elimination, equilibrium trials and factor derivatives
share the work limit. The workspace charge includes live curve storage,
host copies and sparse fill.

The efficient comparison holds technical coefficients, factor supplies
and preferences fixed while changing every markup to one. The output gap
is log efficient GDP minus log benchmark GDP. With u the benchmark log
markup vector, Harberger loss is `−uᵀ H_efficient u / 2` in the markup
block. The reported observed wedge curvature instead evaluates
`uᵀ H_observed u`. The removal slope points toward the efficient economy.

## Independent checks

These closed forms were evaluated outside test execution. All production
calls use the ordinary validated model. Numerical controls allow 1e−11
for local responses, 1e−10 for solved log changes, and 2e−6 for central
differences at step 0.002 with equilibrium tolerance 1e−13, accounting
for truncation and solver-error amplification.

1. The two-industry competitive table has final sales 75 and 30 and
   intermediate sales 25 and 20. Both Domar vectors are 100/105 and
   50/105. Unit elasticities keep the shares constant. An A productivity
   increment of 0.078 lowers log prices by 0.10 and 0.01, raising log
   output by 0.07428571428571429. With no wedges the gap is zero.
   Recalibrating to gross markups 1.25 leaves sales unchanged and gives
   cost rows (0.25, 0.25) and (0.125, 0). The two cost-weight equations
   give 1.0434782608695652 and 0.546583850931677.
2. Two equal final goods, a common factor, no intermediate sales and
   household elasticity two give `log((1 + exp(t))/2)` for a log
   productivity gain t at A. The slope is 1/2, curvature 1/4 and mixed
   sector entry −1/4. At one the exact response is 0.6201145069582775.
3. With equal Cobb–Douglas expenditure and markups 2 and 1, factor
   income is three quarters of GDP. Increasing A's log markup by t
   changes log output by `−log((exp(−t) + 2)/3) − t/2`. Its initial slope
   is −1/6 and curvature −2/9. At one it gives −0.26338251539014146.
   Removing the wedge gives `log(2)/2 − log(4/3) = 0.0588915178281918`.
   At the efficient point the markup curvature is −1/4, so Harberger
   loss is `log(2)²/8 = 0.06005662673977517`.
4. Give each good its own factor. Household elasticity two and log supply
   expansion t at the first factor give `2 log((1 + exp(t/2))/2)`.
   The initial slope is 1/2 and curvature 1/8. At one the exact change
   is 0.5618596072403228. Market clearing gives wage slopes −3/4 and −1/4.
5. A composite uses equal shares of intermediate inputs and a common
   factor. Two intermediate suppliers split the bundle equally. Inner
   elasticity two gives log bundle price `−log((1 + exp(t))/2)` for a
   productivity change at A. At outer elasticity one half, the final
   price is the square of the average of one and the bundle square root.
   Output slope is 1/4, curvature 3/32 and the unit response 0.2861190370241012.
6. For 512 independent equal-sized producers with one common primary
   factor, every cost weight equals 0.001953125. A common productivity
   gain of 0.1 has unit pass-through and zero curvature. Directional
   mode avoids the 1,025-square shock matrix. The full comparison exceeds
   the work budget before allocating the Hessian.
7. In the adjusted benchmark, A and B self-purchases of −3 and −4 and
   A final sales of −5 are removed. A then sells 20 to B, which sells
   40 to households. Unit elasticities give A weight one half and log
   GDP gains of 0.025 and 0.05 for log productivity gains of 0.05 and 0.1.
8. A single competitive producer with fixed labor has unit productivity
   pass-through at every scale. For a displacement of 1e−5, smaller than
   the requested 1e−4 market tolerance, rounding of unit-scale outputs
   motivates tolerances of 1e−10 for the slope and 1e−5 for curvature.
9. The wide curved case comprises 256 two-stage supply chains sharing one
   factor. Each upstream sector sells one unit to its downstream buyer,
   which sells two units to households. Cost weights are 1/512 upstream
   and 1/256 downstream. With elasticity two, a common log productivity
   shock 0.1t upstream raises log output by `log((1 + exp(0.1t))/2)`.
   Its slope and curvature at zero are 0.05 and 0.0025. At one the
   quadratic is 0.05125 and the exact response is 0.05124947951362559.

## Reciprocal production with two factors

The independent reference for all 36 Hessian entries uses a single
relative price. A sells 20 to B and 80 to households. B sells 10 to A
and 40 to households. Both markups are 1.25. Land costs A 70 and labor
costs B 20. Production elasticities are 0.5 and 2, and household elasticity
is 2. Use log shocks `(a₁,a₂,e₁,e₂,m₁,m₂)` ordered as above. For a trial
relative price `x² = p₁/p₂`, set the provisional price of B to one.
Write `u = exp((a₁−m₁)/2)`, `v = exp(m₂−a₂)` and `μᵢ = 1.25 exp(mᵢ)`.
Inverting the two unit cost functions gives provisional factor prices
and intermediate cost shares.

- `w₁ = ((8xu−1)/7)²` and `w₂ = 1/(2v−1/x²)`.
- `c₁ = 1/(8xu)` and `c₂ = 1/(2vx²)`.
- The household spends `b₁ = 2/(2+x²)` on A and `b₂ = 1−b₁` on B.
- Sales relative to expenditure are
  `s₁ = (b₁+b₂ c₂/μ₂)/(1−c₁ c₂/(μ₁ μ₂))` and `s₂ = b₂+c₁ s₁/μ₁`.

Factor supplies relative to benchmark GDP are `L₁ = 70 exp(e₁)/120`
and `L₂ = 20 exp(e₂)/120`. Each factor separately implies a nominal
scale `kᵢ = sᵢ(1−cᵢ)/(μᵢ Lᵢ wᵢ)`. Bisect x over [0.9, 1.4], increasing
the lower endpoint if `k₁ > k₂`. At the common scale k, log real output
relative to baseline is `log((2/x²+1)/(3k))`. Actual A price and labor
wage are `kx²` and `k w₂`.

The fixed reference values were prepared offline with Python 3.14.9
`decimal`, 90 significant digits and 291 bisections per solve. The two
scales agreed to within 1e−80. Centered slopes, centered diagonal second
differences and four-corner mixed differences at steps 1e−15 and 1e−19
gave the same binary64 Hessian entries. At the test step 0.002 the largest
absolute truncation error was below 9e−8. The 2e−6 central tolerance
allows additional equilibrium error amplification. The analytical entries
use 1e−11. The directional comparison uses the entire shock
`(0.2, −0.1, 0.05, −0.025, −0.04, 0.03)` multiplied by one scalar.
Log GDP at unit scale is 0.169822870670126. Its initial slope is
0.164391225337487 and curvature is 0.011185478198599112. Setting both
markup shocks to `−log(1.25)` with all other shocks zero gives a log gap
of 0.010620651935529536. Negative half the directional second derivative
along that markup change at the efficient point is 0.011712304939537394.

These are benchmark-normalized comparative statics with fixed household
preferences. No direct comparison with the pinned Julia implementation
or provider data is claimed by these controls.
