# Numerical qualification at the first economic use

The [matrix and bounded-regression controls](../shared/numerics.rs)
use explicit declarations, call the public Rust operations and compare the
results with fixed analytic and offline references. The same inputs are
accepted by the Python and WASM operations. All computations use binary64.

## Solves, inversion and covariance factors

`matrix_diagnostics` computes a bounded thin SVD of the original matrix.
A singular value counts only if strictly above the effective relative
cutoff times the largest singular value. Machine epsilon times the larger
dimension is the numerical floor on this relative cutoff. The condition
number is absent at rank loss. A right-hand side always requires a unique
solution of the unmodified square system. Neither diagonal additions nor
rank truncation can identify an otherwise singular equation.

A strict inverse uses both identity products. A pseudoinverse retains
only the selected singular subspace and checks all four Moore–Penrose
identities there. The largest discarded singular value divided by the
largest original singular value is reported separately. Ridge shifts the
inverse target by λI. Jitter shifts the Cholesky target by δI. Each
addition has to be positive, finite and representable at every diagonal.
The two inputs are independent and there is no automatic retry.
A pivoted Cholesky reports the permutation and factor rank, so the
reconstruction target is A in that order. The two ranks can differ
because the pivot test concerns the factor's diagonal.

The rejection threshold is 1e−8 times the maximum absolute target entry,
or an absolute 1e−8 for a zero target. Well-conditioned controls require
2e−12 agreement to allow binary rounding in the independent decompositions.
The 2 by 2 diagonal host example reserves 1,664 bytes. The workspace
guard accounts for rectangular factors and, when an inverse is requested,
both square projectors. The 1024 by 1024 request in the error test
exceeds the computation budget before factorization.

Offline reproduction with R 4.6.1 and its LAPACK backend follows.

```r
options(digits=17)
A <- matrix(c(4,2,2,2),2)
svd(A)$d
kappa(A,exact=TRUE)
solve(A,c(10,6))
solve(A)
t(chol(A))
B <- matrix(c(1,2,2,4),2)
MASS::ginv(B)
solve(B+diag(2))
t(chol(B+0.5*diag(2)))
```

A has spectrum 5.236067977499791 and 0.7639320225002101, condition
6.854101966249688 and solution (2,1). B is the outer product of (1,2)
with itself and has rank one. Its pseudoinverse has rows (0.04,0.08)
and (0.08,0.16). Complete diagonal pivoting first eliminates index 1,
giving the column (2,1) and one zero column. The operation-specific
shifts in the worksheet leave the original rank unchanged. For the
rectangular design with rows (1,0,0) and (0,2,0), cutoff 0.5 discards
the first singular direction of magnitude one at exact equality.

## Bounded regression and parameter transforms

The response is in level units. The criterion is half the sum of squared
residuals, with a column per exposure. Projected descent removes an
outward descent component at an active limit. The acceptance check uses
each absolute projected score against 1e−8 times the larger of
the corresponding absolute entry of X′y and the squared largest absolute
entry of that design column. This prevents a high-volume regressor
from masking a poorly identified coefficient on a smaller scale.
A transform maps the strictly interior initial point to
unconstrained coordinates. The closed-box solve can still return a
coefficient exactly at a bound.

Dense BFGS reuses the likelihood optimizer's curvature checks. Projected
limited-memory BFGS uses the two-loop recursion on eight accepted pairs.
Both apply Armijo decrease to the actual feasible step. Feasible
Nelder–Mead uses reflection, expansion, contraction and shrinkage, with
the analytic projected score as an independent stopping test. The scalar
method tests both endpoint scores and otherwise brackets the derivative
with Core Brent. This is sufficient for a full-rank convex regression.
See [Nocedal and Wright, Numerical Optimization](https://doi.org/10.1007/978-0-387-40065-5)
and [Nelder and Mead, A Simplex Method for Function Minimization](https://doi.org/10.1093/comjnl/7.4.308).

```r
X <- rbind(diag(2),diag(2))
y <- c(2,-1,4,1)
Q <- function(b) sum((X%*%b-y)^2)/2
h <- 2^-12
(Q(c(1+h,0))-Q(c(1-h,0)))/(2*h)
optim(c(0,.25), Q,
      function(b) drop(t(X)%*%(X%*%b-y)),
      lower=c(-1,-Inf), upper=c(1,Inf), method="L-BFGS-B")
a <- .999999
z <- c(log1p(a)-log(1-a),log(.3),log(.5),.3)
D <- c((1-a)*(1+a)/2,.3,-.5,1)
z
D
sum(log(abs(D)))
```

The first unconstrained mean is 3, above its cap of 1. R gives the
exposures (1,−4.70e−17) and objective 6. The centered derivative of
the unrestricted criterion along the first coordinate gives −4.
The [offline R controls](../../../../goldens/data/econ/stage13_packages.R) also estimate the
coefficients with PORT. The feasible score is zero. The absolute
tolerance 1e−7 on the free component and score covers
the optimizer stopping thresholds of 6e−8 and 1e−8. A one-update budget fails for
all four multivariate methods. Separate scalar controls use sample
means 3, −1.5 and 5.5 on [0,4]. The four transform cases cover a finite
interval near its upper endpoint, a lower limit, an upper limit, and a
free coefficient. The inverse slopes include a negative derivative for
the upper limit. The total log absolute Jacobian is −15.712631042821524.

## Active limits and stationary points

The `active_set` choice solves a least-squares problem on the current
free columns using Core's column-normalized thin SVD. The original
design must still pass the same rank check as the other methods. Each
iteration fixes the first blocking limit on the segment to the free
optimum or accepts the unrestricted step on that face. Column order
breaks ties. Once a face optimum is feasible, an active variable with
a wrong-sign score can return to the free set. The method stops only
after checking the projected score of every coefficient. A one-iteration
budget can end at a blocking point and fail that check. The work estimate
allows for a decomposition at every step. See [Nocedal and Wright,
§16.5](https://doi.org/10.1007/978-0-387-40065-5) for feasible active sets.

All five optimizers report the nonnegative `lower_multipliers` and
`upper_multipliers` of the half-sum-of-squares criterion in coefficient
order. A slack or absent bound has zero multiplier. The gradient minus
the lower multipliers plus the upper multipliers is the projected
gradient. Each multiplier is in units of squared response per coefficient
unit. A positive multiplier gives the local cost of tightening its
bound by one marginal unit. Multipliers describe optimization sensitivity
and carry no sampling uncertainty estimate.

Both independent quadratic controls impose a floor of zero on the first
coefficient and a cap of one on the second.

| Design rows and responses | Independent solution | Residual and dual checks |
| --- | --- | --- |
| (1,0), (0,1), (1,1) against −3, 4, 3 | (0,1), objective 11 | Residuals (−3,3,2) give gradient (1,−5). Floor and cap multipliers are 1 and 5. |
| (1,0), (1,1) against −2, 4 | (0.5,1), objective 6.25 | Residuals (−2.5,2.5) give gradient (0,−2.5). Only the cap binds, with multiplier 2.5. |

The second design has unconstrained solution (−2,6). Starting at
(0.1,0) reaches the floor before the cap. With both coordinates fixed
at (0,1), the first score is −1, so the solver must release the floor.
At the final point the residuals sum to zero.

These commands use R 4.6.1 with `quadprog` 1.5-8. Both positive definite
quadratics are specified directly. The package drops the constant
terms 17 and 10 and returns objective values −6 and −3.75 up to
rounding. On macOS arm64, estimates differed from the analytic values
by at most 2.23e−16 and multipliers by at most 6.67e−16.

```r
library(quadprog)
options(digits=17)
solve.QP(matrix(c(2,1,1,2),2), c(0,7), diag(c(1,-1)), c(0,-1))
solve.QP(matrix(c(2,1,1,1),2), c(2,4), diag(c(1,-1)), c(0,-1))
```

The active-set checks use absolute tolerance 2e−12 for rounding in
the factorizations. A second production path, structural SQP with
Clarabel subproblems, solves the first problem expressed as a scalar
objective and checks primal feasibility, stationarity, complementarity
and multipliers to the configured 1e−8 threshold. Separately, the
scaled free design (10⁸,0), (0,1), (0,1) against (2×10⁸,−3,−1) must
recover (2,−2) with objective 1. Rank loss and excessive work fail.

Stationarity alone is insufficient for equilibrium. The production
Newton and dogleg solvers both reject the starting point q = 0 for
the clearing equation q² + 1 = 0. Its derivative vanishes there
while the residual is exactly one. The error identifies the equation.

## Production paths and remaining numerical evidence

| Problem | Checked implementation and independent evidence |
| --- | --- |
| Sandwich products and small tails | [Spatial, time and cluster controls](../sandwich.rs) use [offline R](sandwich.R). [Core upper tails](../../../core/src/math/special_functions/survival.rs) cover F probabilities down to 8.86e−216 and a chi-squared tail of 4.16e−314 against direct upper-tail references. |
| Normal expectations and integration | [Expectation tests](../shared/expectations.rs) exercise correlated moments, adaptive order and unit uniforms. For covariance rows (4,1) and (1,1), the cross moment is 1 and the first marginal fourth moment is 48. The uniform sixth moment is 1/7. [Core integration tests](../../../core/tests/math/integration.rs) check the individual normal rules. |
| Generalized symmetric pairs | [Johansen controls](../cointegration.rs) compare canonical eigenvalues 0.5495771546514379 and 0.0684363498443089 and test changes of units and column order. Whitening by rank-checked thin SVD avoids inversion of a singular Gram matrix. |
| Nonsymmetric systems and ordered generalized Schur | [Policy controls](policy.md) compare real projectors with Julia LAPACK for complex pairs, verify both original pencil residuals and distinguish infinite chains, singular pencils, repeated roots and the stability boundary. The [ordered decomposition contract](https://netlib.org/lapack/lug/node56.html) uses left and right deflating subspaces. |
| Lyapunov and Riccati | [State controls](../linear_states.rs) check stationary variance 4 for transition 0.5 and innovation variance 3. Unit roots fail stationary initialization. [Riccati controls](linear_states.md) require a stabilizing solution and residual at most 1e−13, including correlated noise. An unstable zero-residual solution fails. |
| Nonlinear roots and least squares | [Steady-state tests](../structural/model.rs) check the positive root 2 and derivative 4 for x² = 4, scaled Newton and dogleg trust regions, domain failures and nonconvergence. [Core LM](../../../core/tests/math/solver_multi.rs) distinguishes a stationary least-squares point at 3 with nonzero residual from a root. [Moment tests](moments.md) exercise parameter derivatives and the covariance calculation. |
| Fixed points and sparse differentiation | [Bellman controls](../macro_econ/bellman.rs) compare value iteration, Howard and safeguarded Anderson acceleration. [Model controls](model.md) exercise timed gradients, source-labelled dependencies and equilibrium restrictions. [Perturbation controls](perturb.md) compare structured second- and third-order solves to independently extracted Taylor coefficients and centered differences. |
| Sparse systems, grids and inequality constraints | [Selected Leontief solves](../macro_econ/sparse_io.rs) test dense LAPACK controls, transpose aggregation and rejection before fill exceeds budget. [Transition tests](../structural/constraints.rs) exercise a 64-regime enumeration, complementarity signs, banded long horizons, nonlinear stationarity, curvature and infeasibility. [Household refinement](household.md) tracks Euler and budget errors and [bank equilibrium](hank.md) checks market clearing. |

## Backend and measurement scope

The locked Rust dependencies include nalgebra 0.35.0 with default
features disabled and `std` enabled, and Clarabel 0.11.1. Both publish
Apache-2.0 licences. The installed source and Core wrapper were checked
before use. The wrapper corrects the final singular-vector rotations with
orthogonalized columns and bounds the iteration count. See the
[nalgebra API](https://docs.rs/nalgebra/0.35.0/nalgebra/)
and [Clarabel interface](https://docs.rs/clarabel/0.11.1/clarabel/).
The matrix and bounded regression operations add no dependency.
Econometric policy lives in Rust and does not expose library-specific
matrix types. The [native benchmark evidence](structural_bench.md) records
end-to-end timings, workspace guards, RSS, iteration counts where exposed,
and measured residuals for the model, policy, shock and grid workflows.
The [Stage 12 host baseline](2026-12-30-structural.md#host-checks)
records 219,371,891 bytes for the entire WebAssembly module before the
shared workflows. All changes since that measurement contribute to any
subsequent package size difference.

NonlinearSolve, Ipopt and PATH are not selectable engines. The supported
alternatives are the checked Newton and dogleg methods, constrained
minimization with Clarabel subproblems, and projected complementarity or
regime iteration. Their failure and stopping controls apply to those
implementations only. No claim of vendor-option equivalence follows from
agreement on the economics. Dependency count alone does not measure
linked package bytes. Browser runtime and bundle measurements require a
built host package and are separate from the native controls above.
