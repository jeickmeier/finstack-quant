# ECON-009 · Stable backward-looking linear systems

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`equilibrium`](../../../../finstack-quant/econ/src/macro_econ/structural.rs).

**Validation status** — Evidence located in [structural tests](../../../../finstack-quant/econ/tests/macro_econ/structural.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#dynamic-models).

## Scope and proposed rationale

The caller supplies simultaneous current equations in levels,
`A x(t) = c + B x(t−1) + D e(t)`. Rows are equations and columns follow
the named variable and shock orders. A direct [linear recursion](../../../REFERENCES.md#econ-equilibrium)
is sufficient with an invertible current matrix and one predetermined lag.
It avoids iteration for a fixed point. Expected future variables, nonlinear
constraints and rational-expectations determinacy tests are outside scope.

## Selection and computation

1. Scale equations and solve the simultaneous system with full pivoting
   for transition `M = A⁻¹B` and impact `J = A⁻¹D`. Solve
   `(A − B) x* = c` for the zero-innovation fixed point. A singular or
   numerically unresolved system fails.
2. Require spectral radius `ρ(M) < 1 − 1e-10`. This conservative local
   margin excludes stable roots too close to one. An estimated
   [VAR](06-var.md) reports its own stability diagnostic under a different
   rule.
3. Start at the supplied pre-sample levels or x* when omitted. Return
   simulated levels for each chronological shock vector, excluding the
   initial state. An empty shock path skips simulation.
4. For H response periods return `M^h J` for h from zero through H−1,
   in horizon, variable and shock order. Each shock is one unit in the
   declared scale. Impact counts as the first period.
5. Check reduced coefficients, fixed point, responses and simulated levels
   against the original equations. The maximum absolute equation error
   relative to its largest absolute term must not exceed `1e-10`.

## Evidence

Analytic geometric decay and a simultaneous spending multiplier check levels
and shocks to `1e-12` absolute tolerance. A separate three-equation example
records R 4.6.1 solves. Other cases cover equation scaling, complex roots,
the near-unit exclusion and overflow.
