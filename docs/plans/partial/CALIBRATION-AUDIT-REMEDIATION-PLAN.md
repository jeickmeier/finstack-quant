# Calibration audit: status

**Status:** Partial. This page records the verified remainder; it is not the
original finding-by-finding audit or evidence that the full calibration
surface has passed independent qualification.

## Landed or no longer actionable

- The original draft was re-baselined against accepted decision records;
  findings that were already fixed, refuted, or contradicted by an accepted
  contract were removed from the proposed changes.
- Exact quote replay is in place for several calibration paths. Rate
  `TenorsBp` requires one exact executed binding, and hazard replay resolves
  nominal tenors through the CDS maturity rule (checked 2026-12-27).
- The source checks in this page's former plan were not test runs. Treat any
  item not independently rechecked below as unverified, not completed.

## Confirmed remaining work

- Cross-currency basis knot validation still rejects factors above `1.5` in
  [`xccy_basis.rs`](../../../finstack-quant/calibration/src/targets/xccy_basis.rs).
- Term-cap calibration still skips the first period unconditionally in
  [`step_runtime.rs`](../../../finstack-quant/calibration/src/step_runtime.rs);
  reconcile inclusion with the accepted quote convention.
- Re-baseline the remaining Phase 1 and Phase 2 items in the residual plan
  before implementation. Preserve items marked Repro or Decision until a
  test or owner decision resolves them.

## Remaining work

See [Calibration audit remainder](../todo/CALIBRATION-AUDIT-REMAINDER.md).
The [calibration follow-up register](../../decisions/financial/FOLLOW_UPS.md#calibration-orchestration-solvers-and-replay)
is authoritative for open accepted-record reconciliation.

## Verification

Source inspection only; no tests, builds, or calibration runs were performed
for this status update.
