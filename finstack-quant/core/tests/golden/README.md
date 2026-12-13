# finstack-quant-core golden fixtures

Reference values from external sources, pinned as JSON with their provenance, so
that a change in `finstack-quant-core` which moves a market-standard number fails
loudly.

The envelope format, loader, tolerance semantics, and assertion helpers belong to
[`finstack-quant-test-utils`](../../../test-utils/README.md); read that README
first if you are writing a new suite. This file documents what lives here.

## Layout

```
golden/
├── README.md
├── mod.rs                          declares the fixture suites
├── calendar_quantlib_tests.rs
├── daycount_quantlib_tests.rs
├── schedule_quantlib_tests.rs
├── variance_tests.rs
└── data/
    ├── calendar_quantlib.json      10 cases
    ├── daycount_quantlib.json      37 cases
    ├── schedule_quantlib.json      14 cases
    └── realized_variance.json       4 cases
```

Cargo discovers [`tests/core.rs`](../core.rs) as the `core` test target.
The golden module declares the fixture suites in [mod.rs](mod.rs).

## Suites

### `daycount_quantlib.json` — 37 cases

Day-count year fractions and 30/360 synthetic day counts, driven by
`daycount_quantlib_tests.rs` through the public `DayCount::year_fraction`.
Regenerate with
`uv run --no-sync python finstack-quant/core/tests/golden/generate_daycount_quantlib.py`,
which runs QuantLib (1.43 at the last
generation). Cases by `convention` tag:

| Tag | `DayCount` | Source | Cases |
|-----|------------|--------|-------|
| `30_360` | `Thirty360` | quantlib | 7 |
| `act_act_isma` | `ActActIsma` | hand | 7 |
| `30e_360_isda` | `ThirtyE360Isda` | quantlib | 4 |
| `act_365l` | `Act365L` | hand | 4 |
| `30_360_isda` | `Thirty360Isda` | quantlib | 3 |
| `act_act` | `ActAct` | quantlib | 3 |
| `act_act_afb` | `ActActAfb` | quantlib | 3 |
| `30_360_it` | `Thirty360It` | quantlib | 2 |
| `30e_360` | `ThirtyE360` | quantlib | 2 |
| `act_360` | `Act360` | quantlib | 1 |
| `act_365f` | `Act365F` | quantlib | 1 |

`source: "quantlib"` cases are QuantLib output; `quantlib_convention` names the
exact day counter, because vendor enum names are not portable identities
(QuantLib `BondBasis` is `Thirty360Isda`, QuantLib `ISDA` is `ThirtyE360Isda`).
30E/360 ISDA cases record `end_is_termination_date`, passed to QuantLib as its
termination date. `source: "hand"` cases (ACT/ACT ICMA, which QuantLib computes
from a schedule, and ACT/365L, which QuantLib lacks) are hand-computed from the
accepted formulas, not vendor output; the suite status is therefore
`provisional`.

Convention notes that matter when reading a failure:

- `30_360` is fixed US 30U/360 EOM (QuantLib `Thirty360::USA`), not 30/360 PSA.
  `30_360_isda` is ISDA 2006 §4.16(f) bond basis, with no February rule.
- 30E/360 is ISDA 2006 §4.16(g); 30E/360 ISDA is §4.16(h).
- Act/Act ISDA — year-boundary splitting, ISDA 2006 §4.16(b).
- Act/Act ICMA — coupon-period basis, ICMA Rule 251. Every case carries a
  `frequency`; an irregular span also carries its regular `coupon_period`.
- Act/365L — ISDA coupon-end-year rule (366 when the period ends in a leap
  year), **not** ACT/ACT AFB.

Each case's `expected` object holds `year_fraction`, a plain `tolerance`, and
either `days` (30/360 family, checked as `year_fraction * 360`) or
`actual_days` (documentation).

### `calendar_quantlib.json` — 10 cases

Holiday calendars, driven by `calendar_quantlib_tests.rs` through the public
`calendar_by_id_strict`. Regenerate with
`uv run --no-sync python finstack-quant/core/tests/golden/generate_calendar_quantlib.py`,
which runs QuantLib (1.43 at the last generation). Each case pairs a Finstack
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

Only calendars that agree on every weekday are listed. The twelve calendars in
the table below were checked against their nearest QuantLib 1.43 calendar on
2026-12-05; `bse`, `jpx`, `hkhk`, `ficc_gsd` and `weekends_only` have not been
compared with QuantLib. For the twelve, every QuantLib-only closure and
one-off Finstack closure was checked against a primary source; Finstack-only
closures in the lunar calendars rest on the per-date sources in their JSON and
on spot checks. Finstack is right wherever it was checked, so these calendars
stay out. The generator's docstring cites the source for each:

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

### `schedule_quantlib.json` — 14 cases

Coupon schedule generation, driven by `schedule_quantlib_tests.rs` through
`Schedule::from_spec`. Regenerate with
`uv run --no-sync python finstack-quant/core/tests/golden/generate_schedule_quantlib.py`,
which runs QuantLib's `Schedule`. Each case is a complete `ScheduleSpec`;
Finstack's unadjusted grid must equal QuantLib's schedule on `NullCalendar`,
and Finstack's payment dates must equal QuantLib's adjusted dates after the
first, on the QuantLib calendar that `calendar_quantlib.json` pins to the
Finstack calendar (`target2`, `usny`, `gblo`).

The cases cover no stub, short and long front and back stubs, backward rolls
from 31 August, forward rolls from 29 February, the end-of-month grid
(`endOfMonth`), the quarterly IMM grid (`ThirdWednesday`, forward only), weekly
and 28-day tenors, and the Following, Modified Following and Preceding
conventions. QuantLib forms a long stub only from an explicit `firstDate` or
`nextToLastDate`; the generator reads those from QuantLib's own short-stub
schedule of the same leg.

### `realized_variance.json` — 4 cases

OHLC realized-variance estimators, checked against
`finstack_quant_core::math::stats::realized_variance_ohlc`:

| Case | Estimator |
|------|-----------|
| `parkinson_two_day` | Parkinson (1980), high-low range |
| `garman_klass_two_day` | Garman-Klass (1980), OHLC |
| `rogers_satchell_two_day` | Rogers-Satchell (1991) |
| `yang_zhang_four_day` | Yang-Zhang (2000), drift-independent |

This is the one suite here that uses the shared `Expectation` type, so
`GoldenAssert::expected` reads the tolerance out of the fixture.
`variance_tests.rs` also asserts on `suite.meta` (suite id, non-empty reference
source, non-empty `generated.at`/`by`, `status == "certified"`). That checks that
the provenance block is present and labelled; it does not show that the expected
values are independent of the implementation.

Evidence status of the expected values: `meta.generated.by` names the
`finstack_quant_core::math::stats` implementation, so the pinned values are
implementation output at 1e-10, and the per-case "Hand-calculated" notes carry
only three to four significant digits. A separate recomputation from the cited
formulas (plain Python `math`, the Parkinson, Garman-Klass and Rogers-Satchell
definitions above; Yang-Zhang with period count `m = n - 1` for the overnight and
open-close sample variances and the Rogers-Satchell average, and
`k = 0.34 / (1.34 + (m + 1) / (m - 1))`) reproduced all four expected values to
within 1e-12. That recomputation is the independent derivation for these cases;
it is not stored as a generator, and the fixture's `generated` block has not
been changed to reflect it.

References: Parkinson (1980) *J. Business* 53(1) 61-65; Garman & Klass (1980)
*J. Business* 53(1) 67-78; Rogers & Satchell (1991) *Ann. Appl. Probab.* 1(4)
504-512; Yang & Zhang (2000) *J. Business* 73(3) 477-491.

## Running

```bash
mise run rust-test-filter -- finstack-quant-core golden:: --integration core

# one suite
mise run rust-test-filter -- finstack-quant-core golden::variance_tests:: --integration core
```

These are part of `mise run rust-test`. The workspace `mise run goldens-*` tasks
drive the `finstack-quant-valuations` pricing and attribution goldens and do not
touch this directory.

## Adding or regenerating a fixture

1. Add JSON under `data/` with a complete `meta` block: `suite_id`,
   `description`, `reference_source` (name, version, vendor, url), `generated`
   (`at`, `by`, and `command` when a generator exists), and `schema_version: 1`.
2. Set `"status": "provisional"` until the expected values have independent
   evidence: a hand derivation, a separate implementation, or a cited external
   reference, recorded per case with the method, inputs, units and tolerance
   rationale (see [ADR 0014](../../../../docs/decisions/project/0014-financial-reference-evidence.md)
   and [ADR 0048](../../../../docs/decisions/project/0048-reference-provenance-and-version-pinning.md)).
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

The day-count and variance suites record their origin in `meta.generated.by`:
`"Market Standards Audit - finstack"` for the day-count suite and
`"finstack_quant_core::math::stats implementation"` for the variance suite.
