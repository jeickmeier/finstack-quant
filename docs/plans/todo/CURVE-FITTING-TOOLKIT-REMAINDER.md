# Curve-fitting toolkit: remaining decisions and qualification

**Status:** Open. [Implementation slices 1–9](../complete/CURVE-FITTING-TOOLKIT-IMPLEMENTATION-PLAN.md)
landed. The [original specification](../partial/CURVE-FITTING-TOOLKIT-SPEC.md)
preserves the design and decision IDs; the
[accepted records](../../decisions/financial/curve-fit/README.md)
and [follow-up register](../../decisions/financial/FOLLOW_UPS.md#curve-fit)
govern the current contract.

1. **Select production configurations.** Choose the Huber burn-in,
   threshold multiplier, floor, iteration budget and any scale warning
   (N3/N4); production knot candidates and minimum count (N1); and the
   ladder's common-mix or cohort-mix template and overlap or union grid
   (D9). The example values are not defaults. Decide whether the external
   production implementation is a parity target, on which data and at what
   tolerance (the open part of D8).
2. **Review the constrained solver follow-ups.** Resolve the pivoted
   equalities, infeasibility attribution, near-dependent pins and the
   post-acceptance scaling and row-admission rules in
   [CURVE-FIT-008](../../decisions/financial/curve-fit/08-constrained-minimum-and-solver-choice.md).
   Keep feasible, contradictory, skipped and computation-failure cases
   distinct in the three hosts. Record the threshold trade-off and the
   outside comparisons rather than changing the tolerance to pass.
3. **Qualify actual cohorts.** Obtain independent Huber-scale and weight
   rescaling evidence. Recheck identifiability, robust convergence, knot
   selection and serving on realistic candidate placements, weight spreads
   and contamination; test constrained fits and the reported grid violation
   with independent targets. Keep reuse-only comparisons separate.
4. **Reconcile the specification.** Decide whether to revise the historical
   spec, retain it as the proposal or retire it. Current examples, outcomes,
   serving fields and constraints must follow the accepted records.
5. **Only extend for a named configuration.** Use the original
   [layer 3 scope](../partial/CURVE-FITTING-TOOLKIT-SPEC.md#10-delivery-layers)
   for candidate work: log response and N11 bias treatment, new bases,
   tensor/numeric/interaction/parametric terms, quantile knots, grouped CV,
   fixed or staged robust losses and prior-fit penalties. N7 rolldown and
   the other speculative terms remain undefined or deferred, not defects
   in the shipped two layers. Approve a separate slice before adding one.

Close each selected item with its decision, independent numerical controls,
bounded resource use and matching Rust, Python, WASM and persisted contracts.
