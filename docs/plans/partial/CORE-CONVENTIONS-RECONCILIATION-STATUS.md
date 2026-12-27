# Core conventions reconciliation run: status

**Run status:** The recorded run completed on 2026-11-13 and reported a
passing `mise run all` gate at `99d7b96b0c`. Its test counts and branch details
are historical evidence for that revision, not a current verification result.

## Remaining after the run

- Partial or blocked calendar resolver and product-default work (C2/C3).
- Owner-blocked `from_years` removal and private validated `Period` /
  `PeriodPlan` state. The constructor was
  [subsequently removed](../complete/API-AND-CREDIT-CONTEXT-CLOSEOUTS.md).
- The single product-owned five-date CDS resolver and skipped ICMA long-stub
  composition work.
- Calendar-data work H3-H5, including independent source and coverage
  qualification.
- Two slow-tier CDS golden failures that were not re-pinned, plus stale
  docs-site contract content.
- Independent qualification across the accepted conventions, including
  calendar, schedule, FX, monetary, cashflow, discounting, IRR, and rating
  boundaries.

The current itemized backlog and dependencies are in
[Core conventions remainder](../todo/CORE-CONVENTIONS-REMAINDER.md) and the
[live follow-up register](../../decisions/financial/FOLLOW_UPS.md#core-conventions).

## Verification

This is a historical run report reconciled to the current register. No tests
were run for this update.
