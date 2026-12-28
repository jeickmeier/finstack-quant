# Curve-fitting toolkit: constrained solver follow-up

**Status:** Complete. This follow-up resolves the high-severity solver
issue after [implementation slices 1–9](CURVE-FITTING-TOOLKIT-IMPLEMENTATION-PLAN.md).

**Resolved — Feasible pins could abort a fit as contradictory.** Equality
reduction now reports a validation error only for an impossible zero row or
conflicting exactly proportional rows. An unresolved close pair stops the
affected solve without rejecting the whole fit or serving an unreliable
curve. The solver and its original-unit feasibility check are unchanged.
See [CURVE-FIT-008](../../decisions/financial/curve-fit/08-constrained-minimum-and-solver-choice.md)
and [CURVE-FIT-009](../../decisions/financial/curve-fit/09-comparisons-ladders-and-constrained-fits.md).

**Verification:** The Rust curve-fit suite and crate lint, the focused
Python fit and parity tests, the WASM test task, and the workspace gate
(`mise run all`) passed. Regressions cover close pins, exact contradictions,
and comparisons skipped when a cohort does not fit. The
[follow-up register](../../decisions/financial/FOLLOW_UPS.md#curve-fit)
retains the broader audit findings.
