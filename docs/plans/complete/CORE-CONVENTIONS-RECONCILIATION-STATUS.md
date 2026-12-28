# Core conventions reconciliation run: status

**Run status:** The recorded run completed on 2026-11-13 and reported a
passing `mise run all` gate at `99d7b96b0c`. Its test counts and branch details
are historical evidence for that revision, not a current verification result.

## Remaining after the run

Closed since the run: C3, private `PeriodPlan` state, the ICMA long-stub
composition, the `from_years` removal, the two slow-tier CDS goldens
(re-blessed 2026-11-13) and the stale docs-site content (removed). Open at the run, all
closed on 2026-12-28:

- Calendar input admission and coverage metadata (rest of C2).
- Private validated `Period` fields.
- The single product-owned five-date CDS resolver.
- Calendar-data work H3–H5, including independent source and coverage
  qualification.
- Independent qualification across the accepted conventions, including
  calendar, schedule, FX, monetary, cashflow, discounting, IRR and rating
  boundaries.

Every item above closed on 2026-12-28; see
[Core conventions remainder](CORE-CONVENTIONS-REMAINDER.md) and the
[live follow-up register](../../decisions/financial/FOLLOW_UPS.md#core-conventions).

## Verification

This is a historical run report reconciled to the current register. No tests
were run for this update.
