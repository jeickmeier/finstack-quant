# ECON-020 · Two-way covariance and residual dependence

**Decision status** — Draft, acceptance pending.

**Implementation** — [Clustered inference](../../../../finstack-quant/econ/src/regression/covariance.rs)
and [panel diagnostics](../../../../finstack-quant/econ/src/panel/dependence.rs).

## Covariance

For each observation multiply its residual by the coefficient sensitivity to
that outcome, including analytic weights where supplied. Sum these scores within
each group and accumulate outer products. With dimensions A and B, compute
`V(A) + V(B) − V(A ∩ B)` using tuple keys for intersections. With nested groups
use the coarser one-way estimate directly. Fixed effects use retained entities
and periods after singleton pruning, independent of date absorption.

CR0 uses unadjusted sums. CR1 scales each component with its own group count
G by `G/(G−1) × (N−1)/(N−K)`, counting absorbed rank in K. Report marginal
and intersection counts. Use Student t with `min(G_A,G_B)−1` degrees of freedom.
Require at least two groups on each axis. Warn below 30 and reject invalid
covariance without eigenvalue clipping. Two-way covariance assumes that rows
sharing neither grouping key have independent scores.

The [R fixture](../../../../finstack-quant/econ/tests/golden/two_way.R)
uses [sandwich](../../../REFERENCES.md#econ-two-way) with component-specific
corrections and explicit indicators, including repeated cells for pooled fits.

## Panel dependence

Pass the original panel index alongside its fixed-effects result. Keep only
retained observations, join each pair of entities on exact dates, and center
each residual series on that overlap. Report overlap, signed correlation and
the unweighted means of signed and absolute valid correlations. Exclude pairs
with fewer than two common dates or zero residual variation.

For P pairs with complete support, sum the pair correlations multiplied by
the square root of each overlap and divide by √P. Use a two-sided normal
reference. Omit inference for undefined pairs, fewer than two entities or
absorbed time effects. Time effects can induce residual dependence under
the null. A diagnostic never changes the requested covariance estimator.
The [plm comparison](../../../../finstack-quant/econ/tests/panel/dependence.rs)
checks the [CD test](../../../REFERENCES.md#econ-panel-dependence) on an
unbalanced panel with removed singletons.
