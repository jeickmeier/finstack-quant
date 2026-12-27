# Core conventions reconciliation remainder

## Status

Open. This is the shared remainder for both core-conventions status pages.
The historical `mise run all` result is not a current gate. The
[Core conventions register](../../decisions/financial/FOLLOW_UPS.md#core-conventions)
is authoritative; accepted decisions are not reopened by this plan.

## Work

1. **Finish implementation gaps.** Reconcile C2/C3 resolver and product
   defaults; make `Period` and `PeriodPlan` state private and validated;
   implement the product-owned five-date CDS resolver; and complete the
   skipped ICMA long-stub composition. The
   [`from_years` removal has landed](../complete/API-AND-CREDIT-CONTEXT-CLOSEOUTS.md);
   reconcile the tenor record and finish owner review and independent evidence.
2. **Complete calendar data work.** Finish H3-H5 only with pinned source,
   edition, retrieval date, and hash. Distinguish partial moving-holiday rows
   from full-calendar coverage and constrain each calendar to its declared
   purpose.
3. **Close release-blocking evidence.** Reproduce and resolve the two slow-tier
   CDS golden failures; refresh docs-site lessons and contract fixtures that
   still show pre-run APIs.
4. **Complete independent qualification.** Work through the register's
   per-record boundary cases for calendars, schedules, day counts, FX,
   monetary conversion, cashflows, NPV, IRR, periods, and ratings. A same
   kernel replay or generated golden alone is not independent qualification.
5. **Close each register item with its owner.** Update the accepted record,
   source coverage, generated artifacts, hosts, and central references in the
   same slice. Preserve blocked items as blocked until the named decision is
   recorded.

## Dependencies and acceptance

- Owner decisions precede any behavior change they govern.
- Calendar/data slices depend on pinned external sources.
- Every completed slice passes its scoped Rust, Python, WASM, and generated
  artifact checks; run `mise run all` after the remaining batch.
- Remove a follow-up only after its implementation and qualification are
  complete.
