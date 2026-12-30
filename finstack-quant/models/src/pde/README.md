# models::pde

Finite-difference PDE engines: a 1D convection-diffusion-reaction solver with
theta / Rannacher time stepping and an implicit penalty method for early exercise, and a
2D tensor-product solver using the Modified Craig-Sneyd ADI scheme with an
explicit cross-derivative term.

The `PdeProblem1D` and `PdeProblem2D` traits supply coefficients, boundaries
and a terminal payoff. Two Feynman–Kac bridges implement them for option
pricing, `BlackScholesPde` and `HestonPde`.

## Position in the stack

The solvers accept resolved numerical inputs. Instrument pricers under
[`valuations`](../../../valuations) resolve market data and contract terms.

| Pricer | Model key | Uses |
|--------|-----------|------|
| [Equity option 1D](../../../valuations/equity/src/equity_option/pricing/pde.rs) | `PdeCrankNicolson1D` | `BlackScholesPde`, `Grid1D`, `Solver1D` |
| [Equity option 2D](../../../valuations/equity/src/equity_option/pricing/pde2d.rs) | `PdeAdi2D` | `HestonPde`, `Grid1D`, `Grid2D`, `Solver2D` |
| [Barrier option](../../../valuations/exotics/src/exotics/barrier_option/pde_pricer.rs) | `PdeCrankNicolson1D` | `BoundaryCondition`, `Grid1D`, `PdeProblem1D`, `Solver1D` and its own `BarrierPde` |

Python and WASM select these solvers via instrument model keys. The low-level
grids and steppers are Rust APIs. [Closed-form pricing](../closed_form/README.md)
provides convergence targets for both dimensions.

## Layout

| File | Contents |
|------|----------|
| [`mod.rs`](mod.rs) | Pipeline overview, submodule declarations, root re-exports |
| [`problem.rs`](problem.rs) | `PdeProblem1D` — `diffusion`/`convection`/`reaction`/`source`, terminal condition, two boundaries, `is_time_homogeneous` |
| [`problem2d.rs`](problem2d.rs) | `PdeProblem2D` — `diffusion_xx`/`_yy`, `mixed_diffusion`, `convection_x`/`_y`, `reaction`, `source`, terminal condition, four edge boundaries |
| [`boundary.rs`](boundary.rs) | `BoundaryCondition::{Dirichlet, Neumann, Linear, LinearInExp, Degenerate}` |
| [`grid.rs`](grid.rs) | `Grid1D` (uniform / sinh-concentrated / user points), `pub(crate)` `find_interval` |
| [`grid2d.rs`](grid2d.rs) | `Grid2D` tensor product, row-major indexing, bilinear interpolation |
| [`operator.rs`](operator.rs) | `TridiagOperator` assembly, boundary elimination, Thomas solve |
| [`operator2d.rs`](operator2d.rs) | `Operators2D` (per-line directional tridiagonals + cross-derivative coefficients), the monotone upwind switch, `apply_cross_derivative` |
| [`stepper.rs`](stepper.rs) | `ThetaStepper` (theta scheme with optional Rannacher start-up) |
| [`adi.rs`](adi.rs) | `McsStepper` (Modified Craig-Sneyd), `AdiWorkBuffers`, `with_boundaries` |
| [`exercise.rs`](exercise.rs) | `EarlyExercise`, `ExerciseType::{American, Bermudan}` |
| [`solver.rs`](solver.rs) | `Solver1D`, `Solver1DBuilder`, `PdeSolution` |
| [`solver2d.rs`](solver2d.rs) | `Solver2D`, `PdeSolution2D` |
| [`bridge.rs`](bridge.rs) | `BlackScholesPde` in log-spot coordinates |
| [`bridge2d.rs`](bridge2d.rs) | `HestonPde` in (log-spot, variance) coordinates; the Fourier convergence anchors |

Pipelines, as in the module doc:

```text
PdeProblem1D → TridiagOperator → ThetaStepper → EarlyExercise → PdeSolution
PdeProblem2D → Operators2D     → McsStepper             → PdeSolution2D
```

## Public API vs internal plumbing

The [module root](mod.rs) re-exports the public types below. Fallible
operations use `finstack_quant_core::Result` and `finstack_quant_core::Error`.

- `BoundaryCondition`, `Grid1D`, `Grid2D`, `PdeProblem1D`, `PdeProblem2D`
- `BlackScholesPde`, `HestonPde`
- `ThetaStepper`, `Solver1D`, `Solver1DBuilder`, `PdeSolution`
- `McsStepper`, `Solver2D`, `PdeSolution2D`

The operators (`TridiagOperator`, `Operators2D`, `apply_cross_derivative`), the
exercise constraint (`EarlyExercise`, `ExerciseType`), work buffers, interval
searches, and test-only steppers are internal; early exercise is configured
through `Solver1DBuilder::american` / `bermudan`.

## Grids

`Grid1D` guarantees strictly increasing points and at least 3 of them.

| Constructor | Notes |
|-------------|-------|
| `uniform(x_min, x_max, n)` | Equal spacing |
| `sinh_concentrated(x_min, x_max, n, center, intensity)` | Concentrates near `center`, typically `ln K` |
| `from_points(Vec<f64>)` | Caller-supplied; rejects non-monotonic input |

Accessors: `n`, `n_interior` (= `n - 2`), `points`, `h_left(i)`, `h_right(i)`,
`x_min`, `x_max`, `interpolate(values, x)`, `derivatives(values, x)`.
`interpolate` clamps to the boundary value outside the domain rather than
extrapolating; `derivatives` returns an error there.

The sinh map is
`x(ξ) = center + d·sinh(a_min + ξ(a_max − a_min))` with `d = intensity·(x_max − x_min)`
and `a_min`/`a_max` the `asinh` of the scaled endpoints, so it is monotone by
construction and hits the endpoints exactly (the two end nodes are overwritten
with `x_min`/`x_max` to remove floating-point drift). Smaller `intensity` means
tighter concentration. An inverse-sinh range below `1e-15` in magnitude
or a nonfinite range returns `Error::Validation`. The Heston adapter splits
the sinh map at the requested state to place both query coordinates exactly
on the grid.

`Grid2D::new(x, y)` is a tensor product of two `Grid1D`s. Layout is **row-major
with `y` fastest**: node `(i, j)` is at flat index `i * ny + j`.
`interpolate(values, x, y)` is bilinear and clamps outside the domain.

## Boundary conditions

`BoundaryCondition` is applied at assembly time by eliminating the boundary node
from the tridiagonal system and folding its contribution into an RHS correction.

| Variant | Elimination |
|---------|-------------|
| `Dirichlet(g)` | `u_bnd = g`; correction `lower[0]·g` (resp. `upper[last]·g`), coupling zeroed |
| `Neumann(g)` | **One-sided at the boundary node**: `u[0] = u[1] − h·g` with `h = h_left(1)`; `main[0] += lower[0]`, correction `−lower[0]·h·g` |
| `Linear` | `d²u/dx² = 0` ⇒ `u[0] = (1 + q)u[1] − q·u[2]`, with `q = (x[1] − x[0])/(x[2] − x[1])`; the upper edge is analogous |
| `LinearInExp` | Zero gamma in `S = exp(x)` ⇒ `u[0] = (1 + q)u[1] − q·u[2]`, with `q = (exp(x[1]) − exp(x[0]))/(exp(x[2]) − exp(x[1]))`; the upper edge is analogous |

`Degenerate` is the exception: it eliminates nothing. It states that the PDE
itself holds on the edge, which is right where the diffusion normal to the edge
and the mixed coefficient vanish and the normal convection points into the
domain, so that the equation needs no boundary data there. The edge nodes are
then unknowns of the ADI systems. Their normal derivative is the second-order
one-sided difference over the edge and the two nodes above it; its third weight
lies outside the tridiagonal band, and the y-sweep removes it against row 1
before the forward elimination. Only the lower y-edge of a 2D problem supports
it. `Solver2D::solve` and `Solver1D::solve` return
`Error::Validation` for any other edge, for an edge where
`diffusion_yy` or `mixed_diffusion` is non-zero, and for one where
`convection_y` is negative.

The Neumann form is deliberately one-sided rather than a centered ghost node: a
centered ghost imposes the derivative at a different location and is wrong on a
non-uniform grid. It must stay identical to the reconstruction of the boundary
value, or the interior solve and the reported edge disagree. Both live in
`boundary::GridEdge` (`eliminate` and `value`), which each `Grid1D` holds for its
two ends and which the 1D and 2D solvers share.
[`pde_solver::neumann_preserves_linear_profile_on_nonuniform_grid`](../../tests/models/pde_solver.rs)
checks this agreement.

Both option bridges use `LinearInExp` on their deep-ITM log-spot edges to make
the option value affine in spot, with zero spot gamma. `Linear` instead makes
the value affine in the grid coordinate. The deep-OTM edges use `Dirichlet(0.0)`.

## 1D solver

`TridiagOperator::assemble(problem, grid, t)` discretizes
`a·u'' + b·u' + c·u + f` with the three-point non-uniform stencils

```text
u''  →  [ 2a/(h_m·h_s) ,  −2a/(h_m·h_p) ,  2a/(h_p·h_s) ]
u'   →  [ −b·h_p/(h_m·h_s) ,  b(h_p − h_m)/(h_m·h_p) ,  b·h_m/(h_p·h_s) ]
h_m = h_left(i),  h_p = h_right(i),  h_s = h_m + h_p
```

Both 1D and 2D assembly use the centered stencil when its off-diagonal
coefficients are nonnegative. In convection-dominated cells where either
coefficient would be negative, a first-order one-sided convection stencil
preserves their nonnegativity (see below).

The one-sided branch adds about `|b|·h/2` numerical diffusion, so positivity
does not establish pricing accuracy on a fixed mesh. Near-deterministic
payoffs need spatial refinement. For example, the call with `S=109.7`, `K=100`,
`r=0`, `q=0.10`, `sigma=0.001`, and `T=1` has an analytical value below
`1e-10`, but the production 200-node/100-step grid returns about `0.183114`.
Refining to 400/200, 800/400, and 1600/800 reduces the values to `0.079615`,
`0.026986`, and `0.005956`. Increasing only the time steps to 400 leaves
`0.179620`; spatial resolution is the limiting factor. The regression checks
nonnegative prices and decreasing absolute errors under joint refinement;
the default mesh carries no uniform accuracy guarantee in this regime.

`ThetaStepper` advances

```text
(I − θ·dt·A_to)·u_to = (I + (1−θ)·dt·A_from)·u_from
                       + dt·[ θ·(src_to + bc_to) + (1−θ)·(src_from + bc_from) ]
```

with `dt = t_from − t_to > 0`. `is_time_homogeneous() == true` collapses the two
assemblies into one. Constructors: `crank_nicolson(n)` (θ = 0.5),
`implicit(n)` (θ = 1.0), and checked `custom(θ, n)` for θ in [0.5, 1].
`ThetaStepper::rannacher(implicit_steps, n_steps)` runs `implicit_steps` fully
implicit steps at the terminal condition and Crank-Nicolson thereafter, which
damps the high-frequency modes a payoff kink injects and which plain CN
propagates undamped.

`Solver1D::builder()` is the only way to obtain a `Solver1DBuilder`, which
exposes `grid`, `crank_nicolson`, `implicit`, `rannacher`, `american`,
`bermudan`, `build`.

### Stability and failure modes

| Condition | Error |
|-----------|-------|
| Custom θ outside [0.5, 1] or nonfinite | `Error::Validation` at construction |
| Nonpositive or nonfinite step size or maturity, or zero solver steps | `Error::Validation` |
| Time levels exceeding 512,000,000 bytes or rounding to repeated knots | `Error::Validation` |
| Time-level reservation failure | `Error::Internal` |
| Missing grid or stepper on the 1D builder | `Error::Validation` |
| Wrong interior length, unsupported degenerate edge or nonfinite boundary or interior values in a 1D step | `Error::Validation` before stepping |
| Degenerate Thomas pivot | `Error::Internal` |

`ThetaStepper::time_levels` and `McsStepper::time_levels` return
`Result<Vec<f64>>`. Both solvers use the same checked generator, including
for the graded American grid. The storage budget includes both endpoints,
so it allows at most 63,999,999 intervals.

Crank-Nicolson can oscillate near nonsmooth terminal payoffs. The stability of a full pricing problem also depends on its spatial operator and boundary conditions.

The Thomas guard rejects a pivot that is non-finite or whose magnitude has
fallen below `THOMAS_PIVOT_REL_EPS = 1e-12` times the row scale
`max(|term_a|, |term_b|, 1.0)`. The floor of 1 also imposes an absolute
threshold on rows with small coefficients.

### Early exercise

`EarlyExercise` enforces American exercise inside every implicit solve with
the penalty method of Forsyth and Vetzal (2002). Each step solves

```text
(I − α·A + P)·u = rhs + P·payoff,    P = diag(α / 1e-8 where u < payoff)
```

where `α` is the implicit weight of the step: `θ·dt` for a theta step, and
`k_n / c0` for the BDF2 march below (`k_n` the step, `c0 = (1+2w)/(1+w)` with
`w` the ratio of this step to the previous one).

and repeats with `P` taken from the new solution until the penalized set stops
changing or the solution stops moving (usually two or three Thomas solves;
fifty without settling is an `Error::Internal`). The penalty is
`alpha / 1e-8` (Forsyth and Vetzal's `1/tol` per unit of implicit weight): the
constraint error it leaves, about rate × strike × 1e-8, does not depend on the
step, and the residual's sign, which lets a node leave the exercise region as
the boundary moves, stays clear of rounding. A fixed penalty large enough to
clamp exactly (1e10) hid that sign on fine grids under coarse steps and priced
an ATM put at 4.0 against 7.018.

An American solve marches its own scheme: variable-step BDF2, started by one
implicit Euler step, on time levels equally spaced in the square root of time
to maturity. Only the stepper's step count is used. Crank-Nicolson does not
damp the kink the constraint leaves at the moving boundary, and the boundary
moves like the square root of time to maturity near expiry, so equal steps
under-resolve it. On a one-year ATM American put the error falls by about four
per refinement of space and time together (2.8e-4 per unit at 200 points and
100 steps). Projecting the unconstrained Crank-Nicolson solution onto the
payoff after each step, the former scheme, was first order: 4.7e-3 at the same
grid, halving with each doubling.

Bermudan exercise takes `max(u, payoff)` at each selected receiving time.
Supply a nonempty set of distinct, finite times in `[0, T)` that exactly
match entries in `stepper.time_levels(T)?[1..]`. Time zero is eligible.
The terminal payoff supplies the maturity right once. Both the cached and
time-dependent marches use the same validated exercise steps. The builder
checks the obstacle length and values before solving.

### Solution

`PdeSolution` carries `grid` and `values` (all nodes, boundaries included).
`interpolate(x)` is linear. Coordinates are the problem's, not the
instrument's: under the log-spot bridges `x = ln S`.

`derivatives(x)` returns `u_x` and `u_xx` in the same coordinate: each node
takes the derivatives of the parabola through its nearest three nodes, and a
query between nodes blends the two estimates linearly. A log-spot problem turns
them into `delta = u_x / S` and `gamma = (u_xx − u_x) / S²`. For a 2D solution,
apply `Grid1D::derivatives` to the grid line of the fixed coordinate.

Do not difference reprices for a second-order Greek. The price error depends on
where the strike and the query fall between the nodes, and a reprice usually
moves the nodes; dividing that change by the squared bump can exceed the Greek
itself. Either read the derivatives of one solution or keep one grid for the
whole stencil. The two equity option pricers do so. The barrier option pricer
returns PV only and its Greeks come from reprices.

## 2D solver (Modified Craig-Sneyd ADI)

`Operators2D::assemble` builds one `TridiagOperator` per interior y-level along
x (`op_x[j]`, size `nx_interior`) and one per interior x-level along y
(`op_y[i]`, one entry per interior y-node), plus a flat vector of cross-derivative
coefficients. **The reaction term `c·u` is split 50/50** between the two
directional operators so the ADI splitting does not double-count it.

The mixed term is always explicit, precomputed as `a_xy / (4·hx·hy)` with
`hx = ½(h_left + h_right)` and applied to the solved values and the four
reconstructed edges via the four-point stencil

```text
∂²u/∂x∂y ≈ [ u(i+1,j+1) − u(i+1,j−1) − u(i−1,j+1) + u(i−1,j−1) ] / (4·hx·hy)
```

`node_stencil` carries the **monotone upwind switch**: the second-order central
convection stencil is used while the off-diagonals stay non-negative
(`b·h_p ≤ 2a` for `b ≥ 0`, `−b·h_m ≤ 2a` otherwise — cell Péclet at most 1), and
falls back to the first-order one-sided upwind stencil otherwise. The x-line
along a `Degenerate` edge uses `central_stencil` whatever the Péclet number:
its x-diffusion can be zero, and the `|b|·h/2` of numerical diffusion an upwind
difference adds there smears the terminal kink at first order in `h`. This replaced
a global `MCS_PECLET_MAX = 4` rejection: a strongly mean-reverting Heston
configuration (large κ) now solves with locally reduced order near the variance
floor instead of erroring out, which `bridge2d::tests::heston_pde_high_kappa_solves_via_upwinding`
pins against the Fourier reference at κ = 10.

`McsStepper` implements the MCS scheme of In 't Hout & Welfert (2009), in
the form given by In 't Hout & Mishra (2010, eq. 1.4). With
`F = F₀ + F₁ + F₂` (mixed, x, y):

```text
Y₀     = uⁿ + dt·F(tₙ, uⁿ)                                        [predictor]
Yⱼ     = Yⱼ₋₁ + θ·dt·(Fⱼ(tₙ₊₁, Yⱼ) − Fⱼ(tₙ, uⁿ))        j = 1,2   [implicit sweeps]
Ŷ₀     = Y₀ + θ·dt·(F₀(tₙ₊₁, Y₂) − F₀(tₙ, uⁿ))                    [mixed corrector]
Ỹ₀     = Ŷ₀ + (½ − θ)·dt·(F(tₙ₊₁, Y₂) − F(tₙ, uⁿ))                [MCS corrector]
Ỹⱼ     = Ỹⱼ₋₁ + θ·dt·(Fⱼ(tₙ₊₁, Ỹⱼ) − Fⱼ(tₙ, uⁿ))       j = 1,2
uⁿ⁺¹   = Ỹ₂
```

The `Yⱼ` lines alone are the first-order Douglas scheme; the `Ŷ₀`/`Ỹⱼ` stages
upgrade it to second order. At θ = ½ the `Ỹ₀` line vanishes and MCS degenerates
to plain Craig-Sneyd — the type name is historical.

The implementation uses `MCS_THETA = 1/3`. Its stability on an individual
grid depends on the coefficients, boundaries and mixed stencil. The test
`bridge2d::tests::heston_pde_mcs_negative_correlation` checks
pricing and second-order time convergence on a fixed spatial grid. It
uses differences between successive time refinements to cancel spatial
bias. Spatial and time errors can offset each other in the absolute
Fourier comparison.

`McsStepper::with_damping(implicit_start, n_steps)` replaces the first
`implicit_start` intervals with pairs of factorized implicit-Euler halfsteps.
Each halfstep solves the x and y directional operators implicitly and keeps
the mixed derivative explicit. This first-order directional split damps stiff
payoff modes; it is not a fully coupled backward-Euler solve, nor MCS with θ=1.
`McsStepper` exposes `new`, `with_damping`, `n_steps` and `time_levels`.
Run the ADI march through `Solver2D::solve`. The one-step ADI helper is
internal to tests. The 1D `ThetaStepper::step` is public.

`Solver2D::solve` creates `AdiWorkBuffers` once per solve. The directional
sweeps reuse the solution vectors, operator storage and factorization scratch
throughout the time march.

The solved vectors cover the interior x-nodes and the solved y-levels
(`operator2d::SolvedRows`): the interior levels, preceded by the lower edge
when it is `Degenerate`. `Solver2D` starts each interior x-node from
`PdeProblem2D::terminal_cell_average`, the terminal condition averaged over the
cell between the midpoints to its neighbours. The default samples the node;
`HestonPde` returns the exact average of the payoff, so a strike between two
nodes does not make the price depend on where in its cell it falls.

The mixed term's four-point stencil also reads the edge nodes. `fill_edge_halo`
reconstructs the four edges from the solved values before the predictor and again
before the corrector: the y-edges that are not solved across interior `i`, then the
x-edges across all `j`, so the corners use current y-edge values. `with_boundaries`
puts the same edges around the solved values once, at `t = 0`.

**`Solver2D` has no early exercise.** `Solver2D::new` takes only a grid and a
`McsStepper` (plain or `with_damping`), and the `Solver2D` struct has
no exercise field. `PdeSolution2D` likewise exposes only `grid`, `values` and
`interpolate`.

`Solver2D::solve` returns `Error::Validation` for invalid time or edge
inputs and `Error::Internal` for failed tridiagonal solves.

## Bridges and convergence anchors

`BlackScholesPde` solves, in `x = ln S`,

```text
∂u/∂t = ½σ²·∂²u/∂x² + (r − q − ½σ²)·∂u/∂x − r·u
```

with `Dirichlet(0)` on the deep-OTM edge and `LinearInExp` on the deep-ITM edge, and
reports `is_time_homogeneous() == true`. `bridge::tests` grades it against
`finstack_quant_core::math::special_functions::norm_cdf`-based Black-Scholes at 301 sinh points and
300 CN steps: relative error below 1e-3 for both a call and a put.

`HestonPde` solves, in `x = ln S` and `y = v`,

```text
∂u/∂t = ½v·∂²u/∂x² + ½σ_v²v·∂²u/∂y² + ρσ_v v·∂²u/∂x∂y
      + (r − q − ½v)·∂u/∂x + κ(θ − v)·∂u/∂y − r·u
```

Variance is floored with `y.max(0.0)` in every diffusion and in `convection_x`,
but not in `convection_y`, so the mean-reversion drift stays signed. The upper
`v` edge uses `Linear`, since the option value is insensitive at `v → ∞`;
log-spot far fields use `LinearInExp` to impose zero spot gamma (`u_xx = u_x`).
At `v = 0` the PDE degenerates to `u_t = (r − q)·u_x + κθ·u_v − r·u`, and the
lower edge is `Degenerate`: that equation is solved on the edge (In 't Hout &
Foulon 2010), so the variance axis must start at exactly zero. A linear
extrapolation there converges at an order of about 1.5 when the Feller condition
fails. The terminal payoff is averaged over each log-spot cell.

The documented anchor is against
[`closed_form::heston_price`](../closed_form/README.md):

| Test | Runs by default | Configuration | Tolerance |
|------|-----------------|---------------|-----------|
| `heston_pde_vs_fourier_coarse_anchor` | yes | K ∈ {100, 120}, 141 × 61 grid, MCS + implicit damping(4), 150 steps, ρ = −0.7 | 2.5% |
| `heston_pde_high_kappa_solves_via_upwinding` | yes | κ = 10, same grid | 2.5% |
| `heston_pde_call_and_put_against_quantlib` | yes | 121 × 51 grid, 200 MCS steps | 2% |
| `heston_pde_vs_fourier_atm` | `#[ignore]` | 201 × 81 grid, 400 steps | 2% |
| `heston_pde_mcs_negative_correlation` | `#[ignore]` | ρ = −0.9, MCS at 100, 200 and 400 steps | MCS < 1e-3 |
| `heston_pde_mcs_positive_correlation` | `#[ignore]` | ρ = +0.9 | < 1e-3 |

The always-running K = 120 out-of-the-money check tests sensitivity to
the sign of the cross derivative. Put-call parity alone cannot catch this
error. The call and put share the same dependence on variance and their
difference is affine in spot. The positive-correlation test exercises the
opposite sign.

## Production configurations

For reference when reading a PDE price, the defaults the three pricers use:

| Pricer | Grid | Steps | Notes |
|--------|------|-------|-------|
| Equity option 1D | 200 sinh points, centered on `ln K`, intensity 0.1, domain `[min(ln S, ln K) − 5σ√t, max(ln S, ln K) + 5σ√t]` | 100, Rannacher(4) | Rannacher for European; American marches BDF2 on square-root-graded levels with the implicit `EarlyExercise` penalty; Bermudan is rejected |
| Equity option 2D Heston | 200 x-points (sinh on `ln S`, scale `0.1 ln 200`) × 80 v-points (sinh on `min(v0, theta_v)`, intensity 0.025) | 100, MCS + implicit damping(2) | European only; future discrete dividends rejected |
| Barrier option 1D | 200 sinh points, centered on `ln K`, intensity 0.1, domain truncated so the barrier lands on the edge node | 100, Rannacher(2) | Knock-out via `Dirichlet(0)` at the barrier; knock-in as `Vanilla − KO` on a vanilla grid that *extends* the KO grid, so shared nodes cancel discretization error rather than summing two independent grid errors |

The Heston domain covers log spot and log strike, with margins for
integrated variance and absolute carry on each side. It includes the log
forward. The PDE uses `log(S_t) − (r−q)t` so deterministic carry becomes a
strike adjustment by `exp(−(r−q)T)` and a price multiplier of `exp(−qT)`.
The variance axis starts at zero and extends past the initial
variance. The lower edge retains the degenerate equation qualified in the
[2026-11-25 refinement study](../../../../goldens/generators/quantlib/pde.py).
The adapter checks discounted European lower and upper bounds before
applying the signed quantity. Zero volatility of variance uses the exact
deterministic integrated-variance expectation.

## Verification

```bash
mise run rust-test-filter -- finstack-quant-models pde::
mise run rust-test-filter -- finstack-quant-valuations-equity pde
mise run rust-bench-crate -- finstack-quant-models pde_solvers
```

Tests are colocated in each file. Coverage is heaviest on the failure paths
added to replace silent `NaN`: invalid time weights, non-positive `dt` and maturity, zero time steps, degenerate
Thomas pivot, degenerate sinh concentration, and iteration-count invariance of
the exercise boundary. Correctness is anchored on the analytic heat equation
(1D and 2D), Black-Scholes closed form, and the Heston Fourier pricer.

The [Criterion benchmarks](../../benches/pde_solvers.rs) cover European
and American Black–Scholes, Heston ADI and a 1D Thomas kernel.

## Adding a scheme or a problem

1. **A new PDE**: implement `PdeProblem1D` or `PdeProblem2D` on a plain struct
   of `f64` parameters. Work in log-spot so diffusion is constant for flat vol,
   convection is `r − q − ½σ²`, and the payoff kink lands on `ln K`. Return
   `true` from `is_time_homogeneous` whenever the coefficients are static — it
   halves the per-step operator assembly.
2. Pick boundaries deliberately: `Dirichlet(0)` where the value genuinely
   vanishes, `Linear` for zero curvature in the grid coordinate, `LinearInExp`
   for zero spot gamma on log-spot grids, and `Neumann` only if you
   know the derivative — and remember the one-sided discretization above.
3. **A new 1D time scheme**: add a constructor to `ThetaStepper` if it is a
   theta schedule; anything else needs its own stepper type and a `Solver1D`
   change, since the solver holds `ThetaStepper` concretely. Validate the time weight and interval, and propagate tridiagonal solve failures.
4. **A new 2D time scheme** needs more than a trait impl: `Solver2D` holds
   `McsStepper` concretely, so a second scheme means introducing a 2D
   stepper trait first.
5. Declare the file in [`mod.rs`](mod.rs) and add the root re-export.
6. Anchor it. Every scheme here is graded against an independent closed form —
   the heat equation for the operators, `closed_form` Black-Scholes for 1D,
   `closed_form::heston_price` for 2D. Add at least one always-running case that is
   sensitive to the term you introduced; a parity or symmetry identity alone is
   not enough (see the K = 120 note above).
7. Cite the scheme in the module doc with author, year, and journal per
   [`.agents/rules/rust/documentation.md`](../../../../.agents/rules/rust/documentation.md),
   and add a `docs/REFERENCES.md#anchor` where one exists.

## References

- Craig, I. J. D. & Sneyd, A. D. (1988). "An alternating-direction implicit
  scheme for parabolic equations with mixed derivatives." *Computers &
  Mathematics with Applications*, 16(4), 341-350.
- In 't Hout, K. J. & Welfert, B. D. (2009). "Unconditional stability of
  second-order ADI schemes applied to multi-dimensional diffusion equations with
  mixed derivative terms." *Applied Numerical Mathematics*, 59(3-4), 677-692.
  [`docs/REFERENCES.md#in-t-hout-welfert-2009`](../../../../docs/REFERENCES.md#in-t-hout-welfert-2009)
- In 't Hout, K. J. & Mishra, C. (2010). "Stability of the Modified Craig-Sneyd
  scheme for two-dimensional convection-diffusion equations with mixed
  derivative term." arXiv:1011.6528. (Source of the MCS form in eq. 1.4 above
  and of the θ ≥ ⅓ / θ ≥ ⅖ bounds.)
- In 't Hout, K. J. & Foulon, S. (2010). "ADI finite difference schemes for
  option pricing in the Heston model with correlation." *International Journal of
  Numerical Analysis and Modeling*, 7(2), 303-320.
- Rannacher, R. (1984). "Finite element solution of diffusion problems with
  irregular data." *Numerische Mathematik*, 43(2), 309-327. (Implicit start-up
  smoothing.)
- Forsyth, P. A. & Vetzal, K. R. (2002). "Quadratic Convergence for Valuing
  American Options Using a Penalty Method." *SIAM Journal on Scientific
  Computing*, 23(6), 2095-2122.
- Ayache, E., Forsyth, P. A. & Vetzal, K. R. (2003). "Valuation of Convertible
  Bonds with Credit Risk." *Journal of Derivatives*, 11(1), 9-29.
  [`docs/REFERENCES.md#ayache-forsyth-vetzal-2003`](../../../../docs/REFERENCES.md#ayache-forsyth-vetzal-2003)
- Heston, S. L. (1993). "A Closed-Form Solution for Options with Stochastic
  Volatility with Applications to Bond and Currency Options." *Review of
  Financial Studies*, 6(2), 327-343.
  [`docs/REFERENCES.md#heston-1993`](../../../../docs/REFERENCES.md#heston-1993)
- Duffy, D. J. (2006). *Finite Difference Methods in Financial Engineering: A
  Partial Differential Equation Approach*. Wiley, ch. 8. (Upwinding
  convection-dominated cells.)
- Giles, M. B. & Carter, R. (2006). "Convergence analysis of Crank-Nicolson and
  Rannacher time-marching." *Journal of Computational Finance*, 9(4), 89-112.
- Thomas, L. H. (1949). *Elliptic Problems in Linear Difference Equations over a
  Network*. Watson Scientific Computing Laboratory, Columbia University.
  (Tridiagonal algorithm.)

Full bibliography with stable anchors:
[docs/REFERENCES.md](../../../../docs/REFERENCES.md).

## Related

- [`../closed_form/README.md`](../closed_form/README.md) — the analytic reference the PDE engines are graded against
- [`../trees/README.md`](../trees/README.md) — the lattice alternative for early exercise
- [`../credit/README.md`](../credit/README.md), [`../volatility/README.md`](../volatility/README.md) — sibling model families
- [`../../../valuations/core/src/pricer/README.md`](../../../valuations/core/src/pricer/README.md) — `ModelKey::PdeCrankNicolson1D` / `PdeAdi2D` dispatch
- [Valuation pricers](../../../valuations/README.md) supply the instrument terms and market inputs.
