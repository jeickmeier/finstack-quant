# ECON-005 · Sharp and fuzzy regression discontinuity

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`rd`](../../../../finstack-quant/econ/src/causal/rd.rs).

**Validation status** — Evidence located in [discontinuity tests](../../../../finstack-quant/econ/tests/causal/rd.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#causal-comparisons).

## Scope and proposed rationale

Estimate the right-minus-left jump at one supplied cutoff. A local
linear fit limits reliance on distant observations. The [quadratic pilot](../../../REFERENCES.md#econ-rd)
estimates leading bias at the cost of additional sampling variability.
Identification requires continuity of potential outcome means at the
cutoff. For a fuzzy local effect also justify exclusion, monotone receipt
and a nonzero first stage.

## Selection and inference

1. Supply positive main and pilot half-widths h and b in score units.
   Validate all rows. Ties go right. On each side use triangular weights
   `max(0, 1 − |score − cutoff|/width)`, excluding zero-weight boundaries.
   Each degree p fit needs at least `p + 1` distinct scores, more than
   `p + 1` observations and a full-rank design.
2. Fit a local line in h. Without a treatment column return the outcome
   intercept jump Y. Supplying treatment selects the fuzzy estimate
   `θ = Y/D`, where D is its intercept jump on the same rows and weights.
3. On each side let a be the linear intercept weights, q the weights for
   the quadratic coefficient estimated in b and m the a-weighted second
   moment of distance from the cutoff, on a common score scale. Correct
   the intercept weights to `a − m q` on the union of both windows. For
   fuzzy effects subtract `(bias_Y − θ bias_D)/D` from θ using the
   gradient at the original jumps.
4. Conventional HC0 errors use a and linear residuals. Bias-corrected
   HC0 errors use the corrected weights and pilot residuals, including
   pilot predictions on any linear-only rows. For fuzzy effects use joint
   residuals `(e_Y − θ e_D)/D`. Both intervals are pointwise normal.

## Limits and evidence

A numerically zero D fails. A conventional first-stage interval covering
zero raises a weak-treatment flag. Ratio inference can be unreliable in
that case. The caller chooses the windows and is responsible for justifying
independent observations. Repeated scores are counted explicitly.

The tests cover cutoff ties, unequal windows in both directions, shared
outcome and treatment noise, and an exact quadratic response. The fixtures
describe an R 4.6.1 weighted QR calculation and a Python `rdrobust` 2.1.2
comparison with the kernel, windows and HC0 fixed. Their numeric comparisons
use `1e-10 + 1e-8 × |reference|`.
