# Structural policy functions and ordered generalized Schur controls

These dimensionless, per-period economies use zero steady levels and
unit innovations. The controls for `tests/structural/policy.rs` were prepared
offline with Julia 1.13.5, LinearAlgebra and its LAPACK generalized real
Schur factorization. The production path uses a shifted linear solve,
complex Schur reduction and unitary reordering. The [LAPACK generalized
Schur contract](https://netlib.org/lapack/lug/node56.html) specifies the
invariant subspace comparison. Comparing real projectors removes arbitrary
signs, phases and within-subspace rotations.

For the residual derivative blocks L, C, F and N at lag, present, lead
and innovation dates, S selects lagged variables in state order. The
companion pair is A = [0 S; −L S′ −C], B = diag(I,F). Each generalized
root is a transition multiplier. The leading right subspace has coordinates
[lagged states, current variables]. Its graph gives the Klein rule.
Eliminating the explosive coordinates gives the Blanchard–Kahn rule.
[Sims (2002)](https://collaborate.princeton.edu/en/publications/solving-linear-rational-expectations-models/)
uses the left explosive restrictions on forecast errors and innovations.
The fitted rule x = P x(−1) + H e has residuals (C + F P)P + L and
(C + F P)H + N. A unit anticipated deviation one date ahead propagates
through −(C + F P)⁻¹F.

If each lagged state has an independent scalar law, its persistence ρ
is known from the equation coefficients. After rank and uniqueness
checks, solve (C + ρ F) Gⱼ = −Lⱼ for each active transition column.
Require agreement with the ordered subspace graph and check the full
policy residual. This keeps platform differences in eigenvector rounding
from entering the finite differences used in likelihood estimation.
For two states with persistence 0.5 and −0.5 and a forward price
z = x + y + 0.5 E z(+1), summing the two geometric series gives
z = (4/3)x + 0.8y. Its transition coefficients on lagged x and y are
2/3 and −0.4 in either state ordering.

## Reproduction

The following standalone Julia calculation produced the three ordered
projectors and scalar controls. The first fixture has one active state.
The second permutes states to y, x and leaves the variable order x, y.
The third has both lagged and expected x.

```julia
using LinearAlgebra
println(VERSION)
for (a,b) in [([0 1 0;.8 -1 0;0 2 -1], [1,0,-.5]),
               ([0 0 0 1;0 0 1 0;-.4 .6 -1 0;.6 .4 0 -1], [1,1,0,0]),
               ([0 1;.2 -1], [1,-.3])]
    q=schur(a,Matrix{Float64}(Diagonal(b)))
    inside=abs.(q.α).<abs.(q.β)
    f=ordschur(q,inside)
    Z=f.Z[:,1:count(inside)]
    println(f.α,f.β)
    println(vec(Z*Z'))
end
p=(1-sqrt(.76))/.6
println(p," ",.5/(1-.3*p)," ",.3/(1-.3*p))
```

* For x = 0.8 x(−1) + 0.3 e and y = 0.5 E y(+1) + 2 x,
  substitution gives y = (10/3)x. The stable root is 0.8, the forward
  root is 2 and the static restriction gives an infinite root. Keeping
  y(−1) adds one zero root without changing either policy coefficient.
* The rotation has roots 0.6 ± 0.4i and two infinite roots. The projector
  is symmetric, so Julia's column-major flattened values also give the
  row-major control.
* In x = 0.2 x(−1) + 0.3 E x(+1) + 0.5 e, the smaller quadratic root
  0.2137003521531089 determines the stationary graph. Impact and news
  propagation equal 0.534250880382772 and 0.32055052822966323.
* Varying the AR coefficient across 0.8, 0.999999999, 1, 1.000000001,
  1.2 and −1.5 gives two stationary, one unit and three explosive cases.
  The centered 1e−8 sensitivity band contains the three points nearest
  one. A purely forward equation has multiplier 1/coefficient and no
  predetermined state. Coefficients 0.9 and 1.2 therefore imply uniqueness
  and indeterminacy respectively.
* Rows x + y and x(−1) + y(−1) are proportional as polynomial rows.
  The four-dimensional pencil has normal rank three. Its zero-over-zero
  defect is reported separately from roots at infinity.

All matrix controls use absolute tolerance 2e−11. This covers rounding in
the independent real and complex reductions of the small pencils including
the final triangular solves. The maximum normalized reconstruction and
policy discrepancies must be below 2e−12 on the mixed model. The
reconstruction checks both pencil matrices and both orthogonality defects.

## New Keynesian policy experiment

The unrestricted three-equation model with a natural-rate process uses
[QuantFloor](../../../../goldens/data/econ/julia/structural_check.jl) in natural rate, gap, inflation
and nominal rate order. All quantities are deviations in decimal units.
Columns are demand and policy shocks, each with unit variance. The
nominal-rate response to inflation takes values 1.5 and 2.0. The following
independent calculation provides the two transition and shock controls
and confirms two infinite roots and an unstable conjugate pair for each
rule. The linear policy omits the occasionally binding floor.

```julia
using LinearAlgebra
for phi in (1.5,2.0)
    C=[1 0 0 0;-1 1 0 1;0 -.13 1 0;0 -.25 -phi 1]
    F=[0. 0 0 0;0 -1 -1 0;0 0 -.96 0;0 0 0 0]
    L=[-.5;0.;0.;0.;;]
    N=[-.01 0;0 0;0 0;0 -.0025]
    S=[1. 0. 0. 0.]
    A=[0 S;-L -C]
    B=[1 zeros(1,4);zeros(4,1) F]
    f=schur(A,B)
    g=ordschur(f,abs.(f.α).<abs.(f.β))
    println(g.α,g.β)
    P=g.Z[2:end,1]/g.Z[1,1]*S
    println(P)
    println(-(C+F*P)\N)
    println(-(C+F*P)\F)
end
```

The separate rank control places the explosive process x = 1.2 x(−1)
beside y = 1.25 E y(+1). Its stable multiplier 0.8 belongs entirely to
y. The admissible right subspace projects to zero on the lagged x state,
so arbitrary initial x cannot generate a bounded path despite one stable
root for one state.

For x = E y(+1), y = 0.5 y(−1) + e, the determinant has degree one
in a three-dimensional pencil. It therefore has two roots at infinity.
The one-dimensional null space of B means these belong to a single
nilpotent chain. The conditional expectation gives x = 0.5 y, with
transition column (0.25, 0.5) and innovation column (0.5, 1).

## Repeated roots in backward systems

The transition has diagonal ρ and unit first superdiagonal with a single
innovation in the final coordinate. Its characteristic polynomial is
(λ − ρ)ⁿ by triangularity. The companion adds n infinite roots. At n = 12
and ρ = 0.98, and at n = 6 and ρ = 0.9999, every finite root is stable.
At n = 6 and ρ = 1.0001 each is explosive. Permuting the lag coordinates
preserves this polynomial. These defective matrices are ill-conditioned
eigenvalue problems even when the factorization residual is tiny. Reducing
the finite state transition before lifting its graph preserves this
triangular structure. Both original pencil residuals still have to pass.
