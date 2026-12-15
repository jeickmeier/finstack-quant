# ECON-002 · Fixed effects and panel support

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`fixed_effects` and panel absorption](../../../../finstack-quant/econ/src/panel/fixed_effects.rs).

**Validation status** — Evidence located in [panel tests](../../../../finstack-quant/econ/tests/panel/panel.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#empirical-estimation).

## Scope and proposed rationale

Estimate slopes on the variation left within entities, optionally after
also absorbing common date effects. [Alternating projections](../../../REFERENCES.md#econ-panel)
avoid building a dense matrix of indicators. On unbalanced panels a single
pass through the entity and date means can leave nonzero entity means.
Explicit indicators provide a useful independent formulation for small cases.

## Selection and calculation

1. Require one row per observed entity and integer period pair. Gaps and
   unequal histories are permitted. Validate the original data, then
   recursively remove groups with a single observation along each absorbed
   dimension until stable. Report both retained and removed input indices.
2. For E entities alone the absorbed rank is E. With T date effects it is
   `E + T − C`, where C counts connected components in the retained
   entity-date graph. The absorbed space already contains the constant.
3. Apply the same sample to the outcome and all regressors, including
   treatment and instruments in [panel IV](03-instruments.md). Subtract
   entity means, then date means when requested. Repeat until all remaining
   group means in magnitude are at most `8 ε` times the column’s maximum
   absolute transformed value. Stop with an error after 10,000 sweeps.
   Columns at or below `8 ε N` times their post-first-entity-sweep scale
   are treated as absorbed.
4. Fit [unweighted linear slopes](01-linear.md) on the projected columns.
   Choose classical covariance, CR0/CR1 by retained entity or
   [two-way CR0/CR1](20-dependence.md) by retained entity and period. Include
   absorbed rank in residual degrees of freedom and the CR1 correction.
   Residuals and row identifiers follow retained input order.

## Limits and evidence

Duplicate keys, empty support, unidentified slopes and exhausted residual
degrees of freedom fail. Time-invariant regressors cannot be identified
separately from entity effects. The fit does not recover effect levels.

The disconnected-panel test compares slopes and covariance with explicit
indicators on a retained design of absorbed rank nine. It uses
`1e-10 × (1 + |expected|)`. The Rust indicator comparison shares the
linear solver. The same test records a separate R 4.6.1 calculation with
explicit indicators. Cascading singletons and reordering have exact index
checks.

The [direct fixest comparison](../../../../finstack-quant/econ/tests/golden/panel_check.R)
uses version 0.14.2 with exact full fixed-effect rank. Across entity-only,
connected and disconnected two-way panels with classical, CR0 and CR1
inference, the largest absolute covariance difference was below 5.8 × 10⁻¹⁴.
The comparison also checks retained indices, coefficient order, degrees
of freedom, standard errors, tests and interval endpoints.
