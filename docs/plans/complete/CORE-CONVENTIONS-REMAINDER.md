# Core conventions reconciliation remainder

## Status

Closed on 2026-12-28. The owner accepted the current date-source pinning and
independent qualification, and removed every date-convention item from the
[Core conventions register](../../decisions/financial/FOLLOW_UPS.md#core-conventions)
permanently. The register still tracks the non-date items there (money,
cashflows and NPV, IRR, ratings and barrier consumers). The original slice
plan, which introduced the C/E/F/H labels, is readable via
`git show 042b499cf4^:docs/plans/CORE-CONVENTIONS-RECONCILIATION-PLAN.md`.

Checked 2026-12-28. These items from the run have since closed:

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
- Calendar input admission: each astronomical table declares its own range in
  `core/data/lunar_tables.provenance.json` (pinned `lunar_python`, generator
  revision, civil-time assumption, output hash), and `chinese_new_year.csv`
  comes from the same generator (2026-12-27).
- `CalendarMetadata` carries `purpose`, each supported period a `published`,
  `recurring_rule`, `secondary` or `projected` basis, and published periods require pinned
  sources, in Rust, Python, WASM and the schema. Rolls, business-day addition
  and joint calendars reject the `holiday_labels` purpose (`nerc`).
- Calendar data (H3–H5): SSE is notice-only, NSE and BSE are split with
  exceptional notices, Japan applies its citizens'-holiday epochs and marks
  equinoxes projected from 2028, SIFMA records per-year closures and early
  sessions with `core/data/sifma_settlements.provenance.json`. Primary sources
  are pinned for every 2015+ dated row (2026-12-28).
- `Period` state is private: `Period::new(id, calendar, is_actual)` derives
  canonical bounds, and the stub-year fixture takes its stub from the
  valuation date (2026-12-28).
- CDS contract dates: `CdsDateRegime::resolve` in
  `valuations/credit/src/cds/dates.rs` builds accrual start, protection start,
  upfront settlement, maturity and the default-payment lag; calibration builds
  through it (2026-12-28).
- Record 007: every structured-credit site uses the 007 completed-month count,
  recorded in each owning record; pool seasoning propagates errors instead of
  `unwrap_or(0)` (2026-12-28).
- Independent qualification fixtures for records 001–006, 008–012, 014–017,
  019 and 020 are registered in `scripts/golden/fixtures.toml` (2026-12-28).
  Fiscal day 366 and week 53 now find the next fiscal year's opening, which
  the 014 qualification exposed.

## Closure

The last blocker fixed before closure: the CDS option's spot underlying
accrued from the day after the unadjusted roll. It now takes the standard
accrual start from `CdsDateRegime::resolve`. The limits each record states
(for example the OneOne equal-date contract, plan contiguity at construction,
and sources blocked before 2015) stay documented in that record and are not
tracked as follow-ups.
