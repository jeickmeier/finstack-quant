# Curve-fitting toolkit: remaining decisions and qualification

**Status:** Open. [Implementation slices 1–9](../complete/CURVE-FITTING-TOOLKIT-IMPLEMENTATION-PLAN.md)
landed. The [original specification](../partial/CURVE-FITTING-TOOLKIT-SPEC.md)
preserves the design and decision IDs; the
[accepted records](../../decisions/financial/curve-fit/README.md)
and [follow-up register](../../decisions/financial/FOLLOW_UPS.md#curve-fit)
govern the current contract.

**Checked 2026-12-27** against the register and the curve-fit commits up to
`dc98cc6fda`. No item below is closed.

1. **Select production configurations.** Choose the Huber burn-in,
   threshold multiplier, floor, iteration budget and any scale warning
   (N3/N4); production knot candidates and minimum count (N1); and the
   ladder's common-mix or cohort-mix template and overlap or union grid
   (D9). The example values are not defaults. Decide whether the external
   production implementation is a parity target, on which data and at what
   tolerance (the open part of D8).
2. **Review the constrained solver follow-ups.** Resolve the pivoted
   equalities, infeasibility attribution and near-dependent pins in
   [CURVE-FIT-008](../../decisions/financial/curve-fit/08-constrained-minimum-and-solver-choice.md).
   Also review the three rules that came with the 2026-12-22 scaling fix
   (`4daa7e5fff`): the library tolerance, the acceptance within ten times
   the target (008) and the cancelled-row rule
   ([009](../../decisions/financial/curve-fit/09-comparisons-ladders-and-constrained-fits.md)).
   The owner asked for the unseen-level skip in the same commit, so it is not
   part of this review. `dc98cc6fda` moved the equality choice into
   `choose_equalities` without changing behavior. Keep feasible,
   contradictory, skipped and computation-failure cases distinct in the
   three hosts. Record the threshold trade-off and the outside comparisons
   rather than changing the tolerance to pass.
3. **Qualify actual cohorts.** Obtain independent Huber-scale and weight
   rescaling evidence. Recheck identifiability, robust convergence, knot
   selection and serving on realistic candidate placements, weight spreads
   and contamination; test constrained fits and the reported grid violation
   with independent targets. Keep reuse-only comparisons separate.
   The register names gaps that no fixture covers yet. There is no reference
   for joint fits of more than three cohorts or with a shared spline, and the
   pivot threshold is uncalibrated under a shared term. Stepped grids,
   ladders and templates have no outside solver check. Nothing reaches the
   `stopped` failure through a fit. Native/wasm32 bit equality was not rerun
   after the 2026-12-13 and 2026-12-22 solver changes, and the host scripts
   behind it are not in the repository.
4. **Reconcile the specification.** Decide whether to revise the historical
   spec, retain it as the proposal or retire it. Current examples, outcomes,
   serving fields and constraints must follow the accepted records. If it is
   revised, state the robust joint-fit bound as `rho / (1 - rho)` times the
   tolerance
   ([007](../../decisions/financial/curve-fit/07-joint-fits-and-shared-terms.md)),
   not as a constant above one.
5. **Only extend for a named configuration.** Use the original
   [layer 3 scope](../partial/CURVE-FITTING-TOOLKIT-SPEC.md#10-delivery-layers)
   for candidate work: log response and N11 bias treatment, new bases,
   tensor/numeric/interaction/parametric terms, quantile knots, grouped CV,
   fixed or staged robust losses and prior-fit penalties. N7 rolldown and
   the other speculative terms remain undefined or deferred, not defects
   in the shipped two layers. Approve a separate slice before adding one.

The register's "Observed" entries (a typed column reader in core, and the
`1.4826` MAD factor that differs from the features crate's) are not
scheduled. Each one moves other crates' behavior or errors, so take it up
only as its own reuse slice.

Close each selected item with its decision, independent numerical controls,
bounded resource use and matching Rust, Python, WASM and persisted contracts.
