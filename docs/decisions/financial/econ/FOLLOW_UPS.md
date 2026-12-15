# Econometrics methodology follow-ups

The [scope inventory](README.md) lists the evidence located for each draft.
For acceptance, record the comparison inputs, reference version and options,
generator or derivation, tolerance, executed result and revision. Compare
the same sample and estimand first. Record any discrepancies and their
resolution before changing a decision or validation status.

## Empirical estimation

- [ECON-001](01-linear.md) — Expand the sandwich comparison across
  leverage and weight extremes and few-cluster designs.
- [ECON-002](02-panel.md) — Extend the fixest comparisons to poorly
  connected panels with long singleton cascades.
- [ECON-003](03-instruments.md) — Recheck weak projection after row
  pruning in the independent IV comparison. Separate weak projection,
  rank loss and singular restriction covariance.
- [ECON-011](11-gmm.md) — Check two-step covariance and J with
  nearly dependent instruments at the boundary of the rank policy.

## Causal comparisons

- [ECON-004](04-adoption.md) — Extend the direct R package comparison to
  additional cohort imbalances and calendar gaps. Retain the documented
  distinction for normalized baseline standard errors.
- [ECON-005](05-discontinuity.md) — Extend the six external comparisons
  to weak receipt and increasingly sparse support near the cutoff.

## Dynamic models

- [ECON-006](06-var.md) — Extend the multivariate R comparisons to
  alternative shock orderings and systems close to a stability boundary.
- [ECON-007](07-kalman.md) — Add an independent comparison with a
  singular predicted state covariance and partial measurement gaps.
- [ECON-009](09-equilibrium.md) — Check the near-unit stability margin
  and scaled equation residuals against higher-precision solutions.
- [ECON-012](12-lag-selection.md) — Test the tie rule for nearly equal
  multivariate information criteria on common rows.
- [ECON-013](13-bellman.md) — Extend the enumerated near-unit discount
  example to nearly tied policies.
- [ECON-016](16-arima.md) — Compare mixed-model roots and forecasts with
  matched initial innovations, intercept and differencing conventions.

## Sector accounts

- [ECON-008](08-accounts.md) — Compare extraction definitions against
  an independent sector package on a matched asymmetric table.
- [ECON-014](14-balance.md) — Extend the independent signed balancing
  comparison to zero net margins and nearly infeasible support.
- [ECON-015](15-decomposition.md) — Compare ordered demand splits under
  independent forward and reverse paths, including zero category volume.

## Series transformations

- [ECON-010](10-transforms.md) — Extend the seven R comparisons to
  long held-out paths and log-scale extremes.
- [ECON-017](17-correlogram.md) — Stress the two lag windows when
  only a single pair supports a distant lag.
