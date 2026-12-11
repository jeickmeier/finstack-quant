# Statements analytics: status

**Status:** Partial. The original implementation sequence is no longer an
accurate task list; the financial follow-up register now defines the
remaining items.

## Landed or narrowed

- The typed `evaluate_credit_context` path exists, but the corporate
  valuation orchestrator still has a legacy `compute_credit_context` route
  that requires reconciliation.
- Analytics still reads statement cells through the crate-private
  `cell_float` view; typed cell status and exact amounts are not yet used at
  every analytics boundary.
- The accepted-record register contains remaining implementation and
  independent qualification work for valuation/comparison templates,
  corporate checks, and credit impairment.

## Remaining work

See [Statements analytics remainder](../todo/STATEMENTS-ANALYTICS-REMAINDER.md)
and the live [valuation/comparisons/templates](../../decisions/financial/FOLLOW_UPS.md#statements-analytics-valuation-comparisons-and-templates)
and [credit checks/impairment](../../decisions/financial/FOLLOW_UPS.md#statements-analytics-credit-checks-and-impairment)
registers.

## Verification

Register and source-status inspection only. No Statements tests or host
parity checks were run for this update.
