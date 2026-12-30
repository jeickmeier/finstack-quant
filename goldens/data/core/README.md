# Core reference data

How each file was derived, what it covers and why its tolerance holds.
[fixtures.toml](../../fixtures.toml) records the origin of each file. The tests
are in [goldens/rust/tests/core/](../../rust/tests/core/); run them with
`mise run goldens --rust --filter core`. The
[goldens guide](../../README.md#rust-suite-format) describes the envelope format,
loader and assertion helpers.

Correct a reference only from its source. Do not widen a tolerance, skip a case
or change an expected value to make a regenerated file pass: under
[ADR 0014](../../../docs/decisions/project/0014-financial-reference-evidence.md)
that needs independent evidence and explicit authorization.

## Day counts — `daycount_quantlib.json`, `daycount_isda_30_360.json`, `daycount_formula.json`

Day-count year fractions, 30/360 synthetic day counts and Bus/252 business-day
counts, driven by `goldens/rust/tests/core/daycount.rs` through the public
`DayCount::year_fraction` (or `signed_year_fraction` for a `signed` case). Each
case runs twice: with its runtime `DayCountContext`, and with that context
snapshotted as `DayCountContextState`, sent through JSON and restored. A custom
calendar has no registered identifier, so its snapshot must be rejected.

**`daycount_quantlib.json` — 87 cases.** Regenerate with
`uv run --no-sync python goldens/data/core/generate_daycount_quantlib.py`,
which runs QuantLib (1.44.1 at the last generation). Every case is QuantLib
output; `quantlib_convention` names the exact day counter, because vendor enum
names are not portable identities (QuantLib `BondBasis` is `Thirty360Isda`,
QuantLib `ISDA` is `ThirtyE360Isda`). 30E/360 ISDA cases record
`end_is_termination_date`, passed to QuantLib as its termination date;
ACT/ACT ICMA cases record `frequency` and the `coupon_period` passed as
QuantLib's reference period; Bus/252 cases record a registered `calendar`
(`target2` paired with `TARGET()`) or the `holidays` of a QuantLib
`BespokeCalendar`, an optional `bus_basis`, and QuantLib's
`expected.business_days`. Leap, century and QuantLib's 1901–2199 date-range
cases cover the actual-day conventions.

| Tag | `DayCount` | Cases |
|-----|------------|-------|
| `act_act_isma` | `ActActIsma` | 18 |
| `act_act` | `ActAct` | 11 |
| `act_act_afb` | `ActActAfb` | 9 |
| `bus_252` | `Bus252` | 9 |
| `nl_365` | `Nl365` | 8 |
| `30_360` | `Thirty360` | 7 |
| `act_360` | `Act360` | 6 |
| `act_365f` | `Act365F` | 6 |
| `30e_360_isda` | `ThirtyE360Isda` | 4 |
| `30_360_isda` | `Thirty360Isda` | 3 |
| `30e_360` | `ThirtyE360` | 2 |
| `30_360_it` | `Thirty360It` | 2 |
| `one_one` | `OneOne` | 2 |

**`daycount_isda_30_360.json` — 181 cases.** Transcribed by
`uv run --no-sync --with xlrd==2.0.1 python goldens/data/core/extract_daycount_isda_30_360.py`
from ISDA's workbook of worked examples for the 2006 ISDA Definitions section
4.16(f)–(h), `https://www.isda.org/a/mIJEE/30-360-2006ISDADefs.xls` (retrieved
2026-12-28, sha256
`31be32a68831fede202f5e1c6f3510f833edd3046d2acd325746c8d229967ee2`; the script
refuses any other file). Each case cites its sheet and row: 22 comparison rows
for bond basis (`30_360_isda`), 30E/360, 30E/360 ISDA and Actual/360, and
every worked example of the three per-convention sheets. 30E/360 ISDA cases
take `end_is_termination_date` from the termination date printed under their
table.

**`daycount_formula.json` — 44 cases.** Written by
`uv run --no-sync python goldens/generators/academic/daycount_formula_reference.py --write`
with exact rational arithmetic from the definition cited in each case's
`reference`: ACT/365L (ISDA's 2022 A009 response), 30U/360 EOM (Strata; SIA
1993), signed, equal-date, synthetic-zero and nonadditive 30/360 boundaries
(2006 ISDA §4.16), and the engine's `-9999-01-01`/`9999-12-31` date limits,
which lie outside QuantLib's range.

Convention notes that matter when reading a failure:

- `30_360` is fixed US 30U/360 EOM (QuantLib `Thirty360::USA`), not 30/360 PSA.
  `30_360_isda` is ISDA 2006 §4.16(f) bond basis, with no February rule.
- 30E/360 is ISDA 2006 §4.16(g); 30E/360 ISDA is §4.16(h).
- Act/Act ISDA — year-boundary splitting, ISDA 2006 §4.16(b).
- Act/Act ICMA — coupon-period basis, ICMA Rule 251. Every case carries a
  `frequency` and the regular nominal `coupon_period` containing it.
- Act/365L — ISDA coupon-end-year rule (366 when the period ends in a leap
  year), **not** ACT/ACT AFB.

Each case's `expected` object holds `year_fraction` and a plain `tolerance`
(1e-14, widened to 1e-11 for fractions of ten years or more), plus `days`
(30/360 family, checked as `360 * year_fraction`), `business_days` (Bus/252,
checked against the calendar's `count_business_days`) or `actual_days`
(documentation).

## `calendar_quantlib.json` — 15 cases

Holiday calendars, driven by `goldens/rust/tests/core/calendar.rs` through the public
`calendar_by_id_strict`. Regenerate with
`uv run --no-sync python goldens/data/core/generate_calendar_quantlib.py`,
which runs QuantLib (1.44.1 at the last generation). Each case pairs a Finstack
calendar with a QuantLib calendar and lists every weekday from 2000-01-01 (or
the start of the Finstack calendar's supported period: 2018-04-02 for `sofr`,
2011 for `nerc`, 2022 for `chzh`, 2001 for `brbd`) to 2050-12-31 that QuantLib
closes; the test checks every weekday in that window,
so a listed date must be a holiday and any other weekday a business day.

| Finstack | QuantLib |
|----------|----------|
| `target2` | `TARGET()` |
| `gblo` | `UnitedKingdom(Settlement)` |
| `usny` | `UnitedStates(FederalReserve)` |
| `nyse` | `UnitedStates(NYSE)` |
| `sofr` | `UnitedStates(SOFR)` |
| `nerc` | `UnitedStates(NERC)` |
| `cato` | `Canada(Settlement)` |
| `chzh` | `Switzerland()` |
| `nzau` | `NewZealand(Auckland)` |
| `brbd` | `Brazil(Settlement)` |

Five more cases use other windows. `target2`, `gblo`, `usny` and `nyse` are listed
again for 2151, past the last year of the lunar and equinox tables. `asx` is listed
against `Australia(ASX)` for 2012 to 2025, the years in which they agree.

Only calendars that agree on every weekday are listed. The twelve calendars in
the table below were checked against their nearest QuantLib 1.43 calendar on
2026-12-05; `bse`, `jpx`, `hkhk`, `ficc_gsd`, `weekends_only` and `weekday-me`
have not been compared with QuantLib. For the twelve, every QuantLib-only closure and
one-off Finstack closure was checked against a primary source; Finstack-only
closures in the lunar calendars rest on the per-date sources in their JSON and
on spot checks. Finstack is right wherever it was checked, so these calendars
stay out of the main window. The generator's docstring cites the source for each:

| Finstack | QuantLib | Why it stays out |
|----------|----------|------------------|
| `sifma` | `UnitedStates(GovernmentBond)` | QuantLib opens 12 Sep 2001; the bond market was closed (US Treasury po605) |
| `tsx` | `Canada(TSX)` | QuantLib opens 12 Sep 2001; the TSX was closed (Bank of Canada, 12 Sep 2001) |
| `jpto` | `Japan()` | QuantLib closes 6 May 2003; not a holiday (Cabinet Office list; the substitute rule dates from 2007) |
| `eurex` | `Germany(Eurex)` | QuantLib opens Whit Monday 2015; Eurex circular 164/14 closed it as a one-off |
| `six` | `Switzerland()` | `Switzerland()` is a bank calendar; SIX closes 24 and 31 Dec, and QuantLib has no SIX calendar |
| `defr` | `Germany(Settlement)` | QuantLib opens 31 Dec (a Bundesbank bank non-business day) and 31 Oct 2017 (Hesse statutory holiday) |
| `auce` | `Australia(Settlement)` | QuantLib 1.43 opens 26 Apr 2011 and the NSW additional Anzac days 27 Apr 2026 and 26 Apr 2027 |
| `asx` | `Australia(ASX)` | QuantLib opens 26 Apr 2010 and 26 Apr 2011; ASX's own calendars show both closed |
| `hkex` | `HongKong(HKEx)` | QuantLib has no data before 2004 or after 2025, no typhoon closures, and a stray 10 May 2012 |
| `sgsi` | `Singapore(SGX)` | QuantLib has gaps (2011, 2015-2018) and five ordinary days closed in error |
| `sse` | `China(SSE)` | QuantLib applies the 2008 Qingming, Dragon Boat and Mid-Autumn dates to every earlier year |
| `nse` | `India(NSE)` | QuantLib's NSE calendar lists clearing holidays, not trading holidays |

## `business_day_quantlib.json` — 216 cases

Business-day adjustment, offsets and counts, driven by
`goldens/rust/tests/core/business_day.rs` through the public `adjust`,
`DateExt::add_business_days`, `DateExt::add_weekdays` and
`HolidayCalendar::count_business_days`. Regenerate with
`uv run --no-sync python goldens/data/core/generate_business_day_quantlib.py`,
which runs QuantLib (1.44.1 at the last generation).

| Operation | QuantLib | Cases |
|-----------|----------|------:|
| `adjust`, six conventions | `Calendar.adjust` | 168 |
| `add_business_days`, `n != 0` | `Calendar.advance(date, n, Days)` | 22 |
| `add_weekdays`, `n != 0` | `WeekendsOnly().advance(date, n, Days)` | 11 |
| `count_business_days`, `[start, end)` | `Calendar.businessDaysBetween(start, end, True, False)` | 15 |

A case names a registered calendar paired with QuantLib as in
`calendar_quantlib.json` (`target2`, `gblo`, `usny`, `nyse`, and
`weekends_only` with `WeekendsOnly()`), a joint `gblo+target2`, `gblo+nyse` or
`usny+target2+jpto` (QuantLib `JoinHolidays`), or lists the closed ranges of a custom calendar that
also closes weekends (a QuantLib `BespokeCalendar`): a Nearest tie, a
four-month closure, a fully closed June and a year-end closure. Every
registered or joint case runs again on the calendar restored from a
`DayCountContextState` JSON snapshot, and every count runs both the calendar's
own count and the trait's day-by-day scan. QuantLib adjusts the start of a
zero-day `advance`, which CORE-CONVENTIONS-006 rejects, so no zero offset is
generated. Range-end failures and missing calendar data are outside QuantLib's
1901-2199 range and are covered by the closure tests in
`src/dates/calendar/tests/closures.rs`.

## Roll dates — `roll_date_quantlib.json`, `roll_date_formula.json`

Unadjusted roll dates, driven by `goldens/rust/tests/core/roll_date.rs` through the
public functions of `dates::imm`. A `{"error": "validation"}` expectation
requires `Error::Validation`.

`roll_date_quantlib.json` (98 cases) is regenerated by
`uv run --no-sync python goldens/data/core/generate_roll_date_quantlib.py`
from QuantLib (1.44.1 at the last generation): third Wednesday and Friday of
every month of 2024 and 2025, century Februaries and both ends of QuantLib's
range (`Date.nthWeekday`); strict `next_imm` (`IMM.nextDate(date, True)`);
`is_imm_date` (`IMM.isIMMdate(date, True)`, so a February third Wednesday is
not an IMM date); and strict `next_third_friday`. Cases whose raw third Friday
is Good Friday 2014 or 2025 carry `nyse_closed`, and the test checks the
registered `nyse` calendar is closed on the returned date.

`roll_date_formula.json` (56 cases) is written by
`uv run --no-sync python goldens/generators/academic/roll_date_formula_reference.py --write`
from the cited lattice definitions: the ISDA CDS 20 March/June/September/December
lattice with strict next and previous search, the inclusive March/September
floor and June/December ceiling of the December 2015 semiannual roll,
membership on weekend twentieths, year transitions across year 0, and every
search and third-weekday request at the engine's -9999 and 9999 year limits.

## Schedules — `schedule_quantlib.json`, `schedule_formula.json`

Coupon schedule generation, driven by `goldens/rust/tests/core/schedule.rs` through
`Schedule::from_spec`. Every generated schedule must also survive a JSON round
trip unchanged.

`schedule_quantlib.json` (47 cases) is regenerated with
`uv run --no-sync python goldens/data/core/generate_schedule_quantlib.py`,
which runs QuantLib's `Schedule`. Each case is a complete `ScheduleSpec`.
Finstack's unadjusted grid must equal QuantLib's schedule on `NullCalendar`.
Its payment dates must equal each period end adjusted on the QuantLib calendar
that `calendar_quantlib.json` pins to the Finstack calendar (`target2`, `usny`,
`gblo`, `weekends_only` and the joint `gblo+target2`), then advanced by the
payment lag, as QuantLib's coupon legs do. Its fixing dates must equal each
period start adjusted and moved back by the fixing lag, as
`IborCoupon::fixingDate` does. The cases cover every stub policy, including
long stubs on aligned and single-period legs, backward rolls from 31 August
and 30 April, forward rolls from 29 February, the end-of-month grid
(`endOfMonth`), the quarterly IMM grid (`ThirdWednesday`, forward only), daily,
weekly and 28-day tenors, the record 008 boundary examples, payment and fixing
lags, Preceding payments before the raw end, and colliding payment and fixing
dates kept one per period. QuantLib forms a long stub only from an explicit
`firstDate` or `nextToLastDate`; the generator reads those from QuantLib's own
short-stub schedule of the same leg and merges only a period QuantLib marks
irregular.

`schedule_formula.json` (68 cases) is regenerated with
`uv run --no-sync python goldens/generators/academic/schedule_formula_reference.py --write`
from the accepted CORE-CONVENTIONS-008 rules, with Python's `datetime` and the
CME third-Wednesday IMM lattice. It covers backward quarterly IMM grids,
grids finishing at 9999-12-31 without an unrepresentable successor, the
100,000-date ceiling in both directions (a merged long-stub boundary does not
count), calendar use by role (identity operations classify no date; required
queries outside TARGET2 coverage and unknown identifiers fail), rejected
specifications and restored `Schedule` shapes. A rejected specification is
checked twice: deserialization must reject it, and the same values built
directly must fail at execution with the expected error.
The [Python](../../python/test_core.py) and [WASM](../../wasm/core.test.mjs)
suites share the 11 restoration cases with Rust. Two grids must round-trip
unchanged and nine malformed schedules must fail validation.

## `fx_forward_quantlib.json` — 3 cases

FX forward value dates, driven by `goldens/rust/tests/core/fx_forward.rs` through the
public `fx_forward_date` (record CORE-CONVENTIONS-011 #7–#10). Regenerate with
`uv run --no-sync python goldens/data/core/generate_fx_forward_quantlib.py`.
The script runs QuantLib's `Calendar.adjust` (natural branch) and `Calendar.advance` with
`endOfMonth` (business month-end preservation) on `target2`, `target2+usny`
and a bespoke weekends-plus-closures calendar the test rebuilds. Each row is
`[spot, tenor, convention, preserve, expected]`. A `null` expected is a result
the record rejects (closed, not after spot, or a preserved month end outside a
wholly closed target month); `fx_forward_date` must fail with a validation error.
The generator's docstring explains the `Unadjusted` preserved rows, where
QuantLib's `advance` uses the calendar month end.

## `fx_quote_units.json`

FX rate points (`pips * pip_size`) and reciprocals (`1 / rate`), written by
`goldens/generators/academic/fx_quote_units_reference.py` with exact decimal
arithmetic, and the inputs record 011 rejects. `goldens/rust/tests/core/fx_quote_units.rs` calls
`FxPairConvention` and `invert_fx_rate`; results must be within four ulps.

## `money_decimal.json` — 587 cases

Money and Decimal boundaries from record CORE-CONVENTIONS-012, written by
`goldens/generators/academic/money_decimal_reference.py` with exact rational
arithmetic and 80-digit `decimal` quantization: text and binary64 admission,
the `amount()` view, sums under owner decision D7, Decimal scalar transforms,
ratios, explicit rounding in every mode, resolved-rate conversion and value
equality. `goldens/rust/tests/core/money_decimal.rs` calls the public Rust operations; Decimal
results must match exactly, `amount()` views bit for bit and ratios within
`1.5 * f64::EPSILON` relative.

## SIFMA settlement dates — `sifma_settlement_source.json`, `sifma_settlement_search.json`

Published TBA settlement dates, driven by `goldens/rust/tests/core/sifma.rs` through
`sifma_settlement_date` and `next_sifma_settlement`.

`sifma_settlement_source.json` (48 months, 2024-01 to 2027-12) is transcribed
with
`uv run --no-sync --with openpyxl==3.1.5 python goldens/data/core/extract_sifma_settlements.py`
from SIFMA's "MBS Notification and Settlement Dates" workbook, pinned by URL,
retrieval date and SHA-256. It keeps both the Notification and the Settlement
row of every month. Every Settlement cell inside the class coverage declared in
`core/data/sifma_settlements.provenance.json` must be returned unchanged; every
other published cell must be a not-found error.

`sifma_settlement_search.json` (565 cases) is regenerated with
`uv run --no-sync python goldens/generators/academic/sifma_settlement_reference.py --write`
from the transcription, the declared coverage and the strict-next rule of
CORE-CONVENTIONS-010. It probes the first of each maintained month, the days
around each settlement, equality and the month end, the month before each
class's coverage, and lookups and searches at the -9999..9999 year limits.

## Numerics — `binomial_pmf.json`, `gauss_legendre_grid.json`, `gauss_hermite.json`, `correlation_factor.json`, `nearest_correlation.json`, `interpolation.json`

Six fixtures from Python `decimal` and NumPy, driven by
`goldens/rust/tests/core/numerics.rs`. The Python and WASM suites repeat the
correlation factor, the nearest correlation matrix and the CPI curve, the three
that they expose. Regenerate the files with
`uv run --no-sync python goldens/data/core/generate_numerics.py`. Its docstring
gives each method.

| File | Checks | Bound |
|------|--------|-------|
| `binomial_pmf.json` | Every cell for (25, 1%), (125, 20%), (1000, 50%), (125, 1e-8) and (125, 1 − 1e-8) | 1e-12 relative, with a floor of 1e-300 |
| `gauss_legendre_grid.json` | Points and weights of orders 8 and 16 on 1 and 8 panels of [0, 4] | 1e-14 for a point, 1e-15 for a weight |
| `gauss_hermite.json` | Points and weights of orders 5, 7, 10, 15 and 20 for the weight exp(-x^2) | 1e-13 for a point, 1e-14 for a weight |
| `correlation_factor.json` | A 32 by 32 correlation matrix of rank 16: rank and every entry | 1e-12 |
| `nearest_correlation.json` | The closest correlation matrix to an indefinite one, for 8 and 32 variables | 1e-9 |
| `interpolation.json` | A log-linear CPI curve between knots, and a linear curve left of its first knot | 2e-13 relative |

The references are exact to binary64 rounding, so most bounds allow only the
engine's own accumulated rounding. The nearest correlation also allows for its
stopping rule, a relative change of 1e-10 in the whole matrix. Its eigenvalues
are kept at 1e-8 or above, as the engine documents; that floor moves entries by
several 1e-9, so a projection without it fails the bound. The tail cells need a relative bound because an
absolute one accepts any value near zero. The floor covers cells too small for
binary64 to hold with full precision. The correlation matrix has 32 variables
because the factorization takes a different path above 16.

## Published holidays and sessions — `published_holiday_sources.json`

`published_holidays.rs` compares whole calendars with lists from exchanges and
governments. `published_holiday_sources.json` pins each source by URL, edition,
retrieval date and SHA-256, and `normalize_published_holidays.py` writes the CSV
files from the downloaded sources.

## Currencies — `iso_4217_six.csv`

Every active ISO 4217 code with its number and minor units, written by
`normalize_iso_4217.py` from SIX's published list. `currency.rs` compares the
currency table with it.

## `realized_variance.json` — 4 cases

OHLC realized-variance estimators, checked against
`finstack_quant_core::math::stats::realized_variance_ohlc`:

| Case | Estimator |
|------|-----------|
| `parkinson_two_day` | Parkinson (1980), high-low range |
| `garman_klass_two_day` | Garman-Klass (1980), OHLC |
| `rogers_satchell_two_day` | Rogers-Satchell (1991) |
| `yang_zhang_four_day` | Yang-Zhang (2000), drift-independent |

### OHLC reference procedure

Each expected value carries its own tolerance.
The original fixture used engine-generated targets. On 17 December 2026
the four targets were recomputed independently with decimal logarithms at
60 significant digits (`uv run --no-sync python -m goldens.generators.academic.realized_variance_reference`)
and rounded once to binary64. The first three
estimators average their two supplied OHLC bars. Apply
the fixture's annualization factor in each case. For Yang–Zhang use
previous close 101 followed by the three OHLC bars and sample variances of
the three overnight and three intraday log returns, each with denominator
two, the three-row Rogers–Satchell mean and the weight
`0.34 / (1.34 + 4 / 2)`. The fixed 1e-10 absolute tolerance covers binary64
logarithm and accumulation error on these annualized values.

| Estimator | Independent annualized variance |
| --- | ---: |
| Parkinson | 1.92346332993122812350939565097 |
| Garman–Klass | 2.36343735652753284336262857233 |
| Rogers–Satchell | 2.30094856692133932981809032805 |
| Yang–Zhang | 3.22689332155118798605351531032 |

References: Parkinson (1980) *J. Business* 53(1) 61-65; Garman & Klass (1980)
*J. Business* 53(1) 67-78; Rogers & Satchell (1991) *Ann. Appl. Probab.* 1(4)
504-512; Yang & Zhang (2000) *J. Business* 73(3) 477-491.

## Adding or regenerating a fixture

1. Add JSON here with a complete `meta` block: `suite_id`,
   `description`, `reference_source` (name, version, vendor, url), `generated`
   (`at`, `by`, and `command` when a generator exists), and `schema_version: 1`.
2. Set `"status": "provisional"` until the expected values have independent
   evidence: a hand derivation, a separate implementation, or a cited external
   reference, recorded per case with the method, inputs, units and tolerance
   rationale (see [ADR 0014](../../../docs/decisions/project/0014-financial-reference-evidence.md)
   and [ADR 0048](../../../docs/decisions/project/0048-reference-provenance-and-version-pinning.md)).
   Promote to `"certified"` only with that evidence and the required
   authorization; a generator that calls the implementation under test does not
   qualify.
3. Add a section to this README covering the cases, conventions, and tolerances.
4. When a vendor version changes: regenerate, bump `reference_source.version` and
   `generated.at`, and record the rationale in the test module docs. Do **not**
   widen a tolerance, skip a case, or change an expected value to make a
   regenerated fixture pass: that changes a protected reference and needs
   evidence and explicit authorization under ADR 0014. A `skip` with an
   explanation does not authorize disabling a protected test; fix the root
   cause.
