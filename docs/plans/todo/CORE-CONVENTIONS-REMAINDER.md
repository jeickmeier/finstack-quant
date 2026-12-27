# Core conventions reconciliation remainder

## Status

Open. This is the shared remainder for both core-conventions status pages.
The historical `mise run all` result is not a current gate. The
[Core conventions register](../../decisions/financial/FOLLOW_UPS.md#core-conventions)
is authoritative; accepted decisions are not reopened by this plan. The
original slice plan, which introduced the C/E/F/H labels, is readable via
`git show 042b499cf4^:docs/plans/CORE-CONVENTIONS-RECONCILIATION-PLAN.md`.

Checked 2026-12-27. These items from the run have since closed:

- C3: `BusinessDayConvention` has no `Default`, and `resolve_calendar(None)` is
  gone.
- `PeriodPlan` state is private (`pub(super)`) and validated by its wire type.
- The ICMA long-stub composition (E6) landed: `icma_sliced_year_fraction` in
  `cashflows/src/builder/date_generation.rs` slices multi-period intervals on
  the quasi-coupon grid.
- [`from_years` was removed](../complete/API-AND-CREDIT-CONTEXT-CLOSEOUTS.md).
- Both slow-tier CDS goldens were re-blessed on 2026-11-13
  (`usd_5y_cds_self_test`, `cdx_ig_5y_3_7_mezz`), together with the
  `tranche_check_exact_reference` input hashes.
- The stale docs-site lessons and `docs-site/contracts/core.json` no longer
  exist; the docs site now publishes the example notebooks.

## Work

1. **Finish implementation gaps.**
   - Calendar input admission (004 items 8, 10, 11): the generator already
     uses `deny_unknown_fields` and pinned source editions. Still to do:
     - declare each table's own range instead of the shared 1970–2150
       `BASE_YEAR`/`END_YEAR` pair in `core/src/dates/calendar/algo.rs`;
     - add purpose, ranges, edition and evidence basis to `CalendarMetadata`
       (today: `id`, `name`, `ignore_weekends`, `supported_periods`), in
       every host;
     - constrain NERC and exchange IDs to their declared purposes.
   - Make `Period` fields private and validated
     (`core/src/dates/periods/plan.rs`; record 014 #10). Canonical bounds need
     the owner's decision on the two stub-year fixtures first.
   - Implement one product-owned five-date CDS resolver per date regime:
     premium start/end, protection effective date and valuation convention,
     upfront date, protection settlement delay. Today the dates are separate
     product fields; the only joint resolution is calibration's private
     `resolve_cds_dates` in `calibration/src/build/cds.rs`.
   - Record 007: choose the structured-credit month-count measures. Each site
     still keeps a named pre-007 count.
2. **Complete calendar data work (H3–H5).**
   - Replace the SSE estimates and bridge with annual notices, and remove
     automatic estimate selection.
   - Split NSE and BSE data, and add Indian exceptional notices.
   - Add epoch-correct Japanese citizens' holidays and mark each equinox as
     published or projected.
   - Pin the lunar generator (`core/build/gen_lunar_festivals.py`, unpinned
     `lunar_python`) and its CNY provenance.
   - SIFMA: per-year closures, full versus early close, and a pinned MBS
     settlement edition.

   Use only sources pinned by edition, retrieval date and hash. Distinguish
   partial moving-holiday rows from full-calendar coverage.
3. **Complete independent qualification.** Work through the register's
   per-record boundary cases for calendars, schedules, day counts, FX,
   monetary conversion, cashflows, NPV, IRR, periods, ratings and barrier
   consumers. A same-kernel replay or generated golden alone is not
   independent qualification.
4. **Close each register item with its owner.** Update the accepted record,
   source coverage, generated artifacts, hosts and central references in the
   same slice. Preserve blocked items as blocked until the named decision is
   recorded.

## Dependencies and acceptance

- Owner decisions precede any behavior change they govern.
- Calendar/data slices depend on pinned external sources.
- Every completed slice passes its scoped Rust, Python, WASM, and generated
  artifact checks; run `mise run all` after the remaining batch.
- Remove a follow-up only after its implementation and qualification are
  complete.
