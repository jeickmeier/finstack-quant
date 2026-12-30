# CORE-CONVENTIONS-001: Actual-day accrual, year partitioning and business-day bases

- Decision status: **Accepted — complete actual-day package, 2026-11-07**.
- Implementation status: **Reconciled 2026-11-09**. The dispatcher checks context before equal-date zero, Bus/252 bounds its count and ISDA and AFB count whole years as integers.
- Validation status: **Independently qualified 2026-12-28** against QuantLib 1.44.1, ISDA's 30/360 workbook and cited formulas. [Boundary tests](#boundary-tests-and-vendor-limits-2026-12-30) extend coverage beyond the [vendor comparisons](#independent-qualification-2026-12-28).
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`; see [scope and inventory](README.md).

## Choice, scope and rationale

`DayCount` explicitly selects each accrual convention; there is no implicit default convention. These kernels support interest accrual and curve-time conversion, rather than instrument-specific eligibility. ISDA and ICMA references are named in the source; adoption of a convention for a particular contract is not established by the enum.

## Accepted decision: actual-day conventions

Accepted on **2026-11-07** after whole-record review. This package covers the
seven variants below and their common input/result boundary. Acceptance
records the methodology. The observed implementation is recorded separately below.

1. **Select the convention explicitly.** Keep the canonical enum and wire
   names, including the existing human-input case/outer-whitespace
   normalization. Do not infer a convention from currency, instrument type,
   observation frequency or another clock. Instrument records own their
   contractual selection. Calculate from the dates supplied; business-day
   adjustment is a separate operation, not an implicit accrual step.

2. **Adopt these formulas for a forward interval.** Let `D` be the exact
   integer number of elapsed calendar days, `end - start`.

   | Variant | Accepted definition |
   | --- | --- |
   | `Act360` | `D / 360`. Leap days remain in `D`. |
   | `Act365F` | `D / 365`, including in leap years. |
   | `OneOne` | One for every nonempty forward interval. This is a contractual period unit, not elapsed calendar years or prorated accrual. |
   | `Nl365` | `(D - L) / 365`, where `L` counts February 29 in `(start,end]`. |
   | `ActAct` (ISDA) | Partition `[start,end)` at calendar-year boundaries; divide each segment's actual days by that year's 365 or 366 and sum. A complete calendar year contributes one. |
   | `ActActAfb` | Use the explicit QuantLib-style backward-year algorithm below. |
   | `Bus252` | `B / basis`, where `B` counts supplied-calendar business days in `[start,end)` and `basis` is 252 unless explicitly overridden by a positive `u16`. |

   Fixed denominators can produce fractions greater than one. `OneOne` is
   nonadditive when an interval is split into multiple contractual periods.
   NL/365 deliberately uses a different leap-day endpoint rule from ISDA;
   do not homogenize them. The fixed-day and ISDA formulas follow
   [2006 ISDA Definitions, sections 4.13 and 4.16(a), (b), (d), (e)](https://www.sc.com/en/uploads/sites/66/content/docs/2006-ISDA-Definitions.pdf).
   Equal-date `OneOne = 0` is this API's boundary policy, rather than a claim
   that the contractual 1/1 definition itself prorates empty periods.
   [Strata's NL/365 definition](https://strata.opengamma.io/day_counts/#nl365)
   confirms the selected leap-day endpoints.

3. **Name the AFB interpretation precisely.** Starting at `end`, step
   backward by 12 months with calendar-day clamping. If the candidate is
   February 28 in a leap year, move it to February 29. Accept each candidate
   on or after `start` as one whole year and continue from it. The remaining
   fraction is actual days in `[start,residual_end)` divided by 366 if that
   interval contains February 29, otherwise 365. This selects the
   [QuantLib AFB algorithm](https://raw.githubusercontent.com/lballabio/QuantLib/master/ql/time/daycounters/actualactual.cpp)
   for the existing `ActActAfb` name. It does not claim universal AFB vendor
   parity: [Strata documents differing AFB interpretations](https://strata.opengamma.io/apidocs/com/opengamma/strata/basics/date/DayCounts.html#ACT_ACT_AFB).
   In particular, `2004-02-28 → 2005-02-28` gives `1 + 1/365`, and
   `2004-02-28 → 2008-02-28` gives `4 + 1/365`. Both leave a one-day
   residual ending on February 29; that excluded endpoint does not select
   366. Do not impose universal interval additivity or anniversary-equals-one
   rules on this variant.

4. **Make Bus/252 context and count meaning explicit.** A calendar is
   required, including for equal dates. A weekends-only calendar is valid
   when supplied deliberately; absence of a calendar is an input error.
   A non-252 override is an explicitly generalized business-day basis,
   not the standard 252 denominator. Do not infer it from holidays in a
   particular year or from analytics observation frequency. Require the
   integer count to satisfy `0 <= B <= D`; invalid custom-calendar counts
   are calculation errors. Cached and scanned counting must agree exactly.
   An interval containing no business days legitimately has zero accrual.
   Calendar coverage, projection and refresh policies remain owned by
   [004](004-holiday-engine.md) and [005](005-jurisdiction-calendars.md);
   successful counting does not certify complete holiday data.

5. **Validate context before equal-date shortcuts.** All supplied context
   must be structurally valid: reject zero business basis, empty/inverted
   supplied coupon boundaries and unresolved registered calendar IDs.
   Apply the same boundary to constructors, state restoration and direct
   runtime contexts; public-field construction must not bypass validation.
   Require missing fields only where the selected convention needs them;
   context-free variants need no calendar or coupon metadata. Valid but
   irrelevant fields may remain present. Validate selected-convention
   requirements before returning equal-date zero. Coupon-specific frequency,
   reference-grid and enclosing-period rules belong to
   [002](002-coupon-context-day-counts.md), not this package.

6. **Keep unsigned and signed results deliberate.** With valid context,
   equal dates return zero for all seven variants. The unsigned API rejects
   reversed dates; the signed API calculates the chronological forward span
   with the same applicable context and negates it. This establishes signed
   antisymmetry for these seven variants, without adopting termination-flag
   or coupon-metadata reversal rules for other variants. Those remain with
   [002](002-coupon-context-day-counts.md) and [003](003-thirty360.md).
   Distinct dates may legitimately produce zero under NL/365 or Bus/252;
   consumers requiring a strictly positive clock enforce their own
   [accepted clock eligibility](../conventions/0045-financial-clocks-and-date-boundaries.md#accepted-amendment-volatility-clocks-and-fixing-eligibility).

7. **Adopt financial formulas, not incidental rounding order.** Count days
   and complete years exactly in integers before conversion. Compute ISDA
   with an integer complete-year count and at most two partial-year
   fractions, avoiding a year-by-year floating-point accumulation contract.
   Use the supported `Date` domain without an arbitrary 50-year cap;
   qualify arithmetic near its boundaries rather than claiming accuracy
   from a source comment. An AFB backward probe may stop below `Date::MIN`
   when it is provably before any valid `start`; failure to construct a
   boundary actually needed by the calculation is an error. Forward
   results must be finite and nonnegative; signed reverse results finite
   and nonpositive. Invalid inputs or failed calculations return explicit
   errors, not NaN, infinity, fabricated zero, clipping, a denominator floor
   or substitution of another convention. No bitwise agreement with a
   vendor or obsolete summation order is promised.

8. **Keep one canonical contract across hosts.** Reconcile the existing
   Rust API, `DayCountContextState`, Python/WASM wrappers, canonical wire
   forms and public documentation together. Retain the existing context
   representation rather than adding a competing day-count framework or
   compatibility aliases.

## Boundary examples for the accepted package

These are independently calculated formula examples, not executed production
tests or regenerated vendor output. Each assumes valid applicable context.

| Dates / setup | Required result |
| --- | --- |
| `2024-02-28 → 2024-03-01` | Act360 `2/360`; Act365F `2/365`; ISDA `2/366`; NL/365 `1/365`; OneOne `1`. |
| `2024-01-01 → 2025-01-01` | Act360 `366/360`; Act365F `366/365`; ISDA `1`; NL/365 `1`. |
| `2023-12-31 → 2024-01-02` | ISDA `1/365 + 1/366`. |
| `2024-02-28 → 2024-02-29` | NL/365 `0`; reversing through the signed API also yields zero. |
| `2024-02-29 → 2024-03-01` | NL/365 `1/365`. |
| Explicit toy calendar with Saturday/Sunday closed, `2024-03-01 → 2024-03-04` | Bus252 `1/252`, because Friday is included and Monday excluded. |
| Same toy calendar, `2024-03-02 → 2024-03-04` | Bus252 `0`. |
| Equal dates with missing Bus252 calendar or invalid supplied context | Input error, rather than a zero shortcut. |

## Implementation and controls

[DayCount dispatch](../../../../finstack-quant/core/src/dates/daycount/convention.rs) rejects reversed unsigned intervals. Signed reversal negates the chronological result with the original context. Context validation precedes equal-date zero, including calendar coverage for Bus/252.

- Act/360 and Act/365F divide elapsed calendar days by the fixed basis. OneOne assigns a single unit to any nonempty forward interval.
- [NL/365 and Bus/252](../../../../finstack-quant/core/src/dates/daycount/other.rs) use different endpoints. NL/365 excludes February 29 in `(start,end]`. Bus/252 counts business days in `[start,end)` and rejects a count outside zero through elapsed days. The basis defaults to 252.
- [ISDA and AFB](../../../../finstack-quant/core/src/dates/daycount/act_act.rs) count whole years as integers. ISDA adds at most two partial calendar years using ordinal days. AFB locates the earliest eligible anniversary directly in the start year or the following year, applying the February rule in item 3. If no whole year fits, it uses the original end. The residual includes its start and excludes its end. Neither calculation requires an anniversary outside the supported date range.
- [DayCountContextState::new](../../../../finstack-quant/core/src/dates/daycount/context.rs) and deserialization reject a zero basis or a non-increasing coupon period. Runtime contexts receive the same checks. `to_ctx` resolves registered calendar identifiers. A custom calendar without a restorable identifier cannot be snapshotted.

## Evidence

[Inline tests](../../../../finstack-quant/core/src/dates/daycount/tests.rs) cover validation on equal dates and the full ISDA date range. The [AFB implementation tests](../../../../finstack-quant/core/src/dates/daycount/act_act.rs) compare pairs drawn from 70 endpoints against offline QuantLib 1.43 results. [Integration tests](../../../../finstack-quant/core/tests/dates/daycount.rs) exercise the public API. See also [ISDA 2006](../../../REFERENCES.md#isda-2006-definitions).

## Independent qualification, 2026-12-28

The [reference runner](../../../../goldens/rust/tests/core/daycount.rs) calls `DayCount::year_fraction` (or `signed_year_fraction` for signed cases) on every stored case twice: once with the runtime `DayCountContext`, and once after snapshotting that context as `DayCountContextState`, sending it through JSON and restoring it with `to_ctx`. A custom calendar must fail that snapshot. No expected value is computed in Rust. Three independent fixtures feed it:

- [`daycount_quantlib.json`](../../../../goldens/data/core/daycount_quantlib.json), 87 cases: QuantLib 1.44.1 output from [`generate_daycount_quantlib.py`](../../../../goldens/data/core/generate_daycount_quantlib.py). Every value now comes from QuantLib; the earlier hand-computed ICMA and ACT/365L rows are gone.
- [`daycount_isda_30_360.json`](../../../../goldens/data/core/daycount_isda_30_360.json), 181 cases: the worked examples in ISDA's 2006 Definitions 30/360 workbook (`https://www.isda.org/a/mIJEE/30-360-2006ISDADefs.xls`, retrieved 2026-12-28, sha256 `31be32a68831fede202f5e1c6f3510f833edd3046d2acd325746c8d229967ee2`). [`extract_daycount_isda_30_360.py`](../../../../goldens/data/core/extract_daycount_isda_30_360.py) transcribes them and cites each sheet and row.
- [`daycount_formula.json`](../../../../goldens/data/core/daycount_formula.json), 44 cases: exact rational values from the [cited-formula script](../../../../goldens/generators/academic/daycount_formula_reference.py). It cites ISDA 2006 §4.16, ISDA's 2022 A009 ACT/365L response, SIA (1993) with OpenGamma Strata's convention notes, and Hinnant's civil-day algorithm for the engine's `-9999-01-01`/`9999-12-31` limits, which lie outside QuantLib's range.

All 312 cases passed against unchanged production code on 2026-12-28.

Qualified for this record:

- **Leap, century and date limits.** Act/360 and Act/365F have 6 QuantLib cases each, Act/Act ISDA 11, AFB 9 and NL/365 8. They cover February 29 at either end, 1900/2000/2100 Februaries, whole leap years and QuantLib's 1901–2199 range (AFB from 1902, because QuantLib AFB needs the prior year). The 22 ISDA-workbook Actual/360 comparison rows are also included. Six formula cases cover the engine's ±9999 limits for Act/360, Act/365F, Act/Act ISDA and NL/365.
- **Zero, reversed and OneOne.** Each actual-day convention has one QuantLib signed reversal case, and two QuantLib OneOne nonempty intervals. The formula fixture covers signed reversal at the upper date limit. Equal dates, reversed `year_fraction`, and Bus/252 equal dates with missing or uncovered calendars are covered by the production-error tests in [day-count tests](../../../../finstack-quant/core/tests/dates/daycount.rs).
- **Business-day counts.** Nine QuantLib Bus/252 cases also check `count_business_days`. Seven use the cached `target2` calendar paired with `TARGET()`: weekends, year-end and Easter closures, a whole year, three decades, and an explicit 260 basis. Two use a custom listed-holiday calendar paired with a QuantLib `BespokeCalendar`, including a fully closed week.
- **Malformed and restored context.** Every case replays through a restored `DayCountContextState`. Custom-calendar snapshot rejection is asserted. Zero-basis and missing-calendar errors stay in the day-count tests.

## Boundary tests and vendor limits, 2026-12-30

The [public API tests](../../../../finstack-quant/core/tests/dates/daycount.rs) use fixed expectations for two cases outside the vendor comparison.

- **OneOne equal dates.** Both signed and unsigned APIs return zero at either date limit and on February 29 in year zero. QuantLib returns one on equal dates. Vendor agreement applies only to nonempty intervals.
- **AFB outside 1902–2199.** Hand-counted examples cover the first and last supported days, leap centuries on both sides of year zero, year zero itself and the common century 1900. The full span from `-9999-01-01` to `9999-12-31` has 19,998 whole anniversaries and a residual of 364/365. These checks use the accepted formula. QuantLib evidence covers only its supported AFB range.
