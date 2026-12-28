# CORE-CONVENTIONS-004: Holiday materialization, cache equivalence and date-table horizons

- Decision status: **Accepted — complete holiday-engine package, 2026-11-07**.
- The 2026-11-08 implementation checkpoint established fallible membership and counts, nominal-year spillovers, checked rule evaluation and input validation. The source audit remained Rust-only.
- The November review inspected source evidence and date examples. Its validation statements below describe the audited revision.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`; see [scope and inventory](README.md).

## Implementation update, 2026-12-04

The 25 market definitions declare inclusive date intervals in `supported_periods`. A calendar can admit isolated dates or several disjoint intervals. A point query or business-day roll fails on the first uncovered date it needs. A count checks every included date in `[start, end)` and checks the start of an empty interval. The `weekends_only` convention covers the full date domain. Joint calendars expose the intersection of their members’ intervals. Rust, Python and WASM expose the exact intervals on the calendar and on single-market metadata. [Market definitions](../../../../finstack-quant/core/data/calendars) · [Calendar API](../../../../finstack-quant/core/src/dates/calendar/business_days.rs)

Maintainers record each exceptional full-day opening or closure with an ISO date, status, reason and source. A dated exception takes precedence over recurring rules and the venue’s ordinary weekend regime, including Tokyo’s historical Saturday sessions. The build rejects duplicate dates, missing provenance and exceptions outside admitted coverage. Point checks, rolls, cached counts and Bus/252 accruals use the same calendar. A partial trading session counts as an open date for the applicable full-day market purpose. [Generator](../../../../finstack-quant/core/build/generate_calendars.rs) · [Date classification](../../../../finstack-quant/core/src/dates/calendar/types.rs) · [Count implementation](../../../../finstack-quant/core/src/dates/calendar/year_cache.rs)

The November decision and observations below retain the original review scope. The dated coverage and session rules above supersede its fixed-weekend restriction and its descriptions of the former Shanghai bridge estimate and input admission.

## Implementation update, 2026-12-23

Clauses 8, 9 and 10 are amended. The year cache has no year limits of its own: it serves any year whose rules and data the calendar supports. The business-day prefix sums are gone, because one counting function over the year bitsets now serves single and joint calendars. Each lunar or equinox table states its own years in `data/lunar_tables.provenance.json` (since 2026-12-27; previously the constants `BASE_YEAR` and `END_YEAR`). No calendar date, count or coverage error changed. [Count implementation](../../../../finstack-quant/core/src/dates/calendar/year_cache.rs)

Clause 1 is amended for one convention. A definition can set `open_month_ends`, which keeps the last calendar day of every month open when it falls on a Saturday or Sunday. Holiday rules and dated closures still close such a day. Only `weekday-me` sets it. Like `weekends_only`, that calendar is a date convention rather than a market, so it covers the full date domain. [Definition](../../../../finstack-quant/core/data/calendars/weekday-me.json)

## Independent qualification, 2026-12-28

The engine's coverage boundary is qualified at the edges of the Japanese, Hong Kong and Shanghai calendars: the first uncovered date errors and names itself, the last covered date answers, and a count across the edge fails ([calendars.rs](../../../../finstack-quant/core/tests/dates/calendars.rs), `calendar_coverage_edges_fail_explicitly`). Rule output for the Japanese substitution, citizens' and equinox rules (1970–2027) and the Hong Kong collision and substitution rules (11 gazetted years) is checked against pinned government lists ([005 qualification](005-jurisdiction-calendars.md#independent-qualification-2026-12-28)). Malformed definitions and table inputs (clause 10) are not yet qualified against an independent reference.

## Implementation update, 2026-12-28

Clause 11 is implemented for source pinning. Each entry in a calendar's `sources` needs a name, edition, `https` URL, ISO retrieval date and lowercase SHA-256 of the retrieved bytes. A calendar with any `published` period must pin at least one source. Each dated exception inside a `published` period must cite one of the pinned URLs. The build fails otherwise. Secondary and rule-based periods may still cite unpinned references. [Generator](../../../../finstack-quant/core/build/generate_calendars.rs)

## Implementation update, 2026-12-27

Clause 8 is implemented for purpose and evidence basis. Every built-in definition must name its purpose, and every coverage period must name its basis. The build fails when either is missing. From strongest to weakest evidence, the four bases are:

- `published`: dates come from the authority's issued holiday notices, pinned in the calendar's `sources`.
- `recurring_rule`: dates come from statutory or venue rules plus dated exceptions.
- `secondary`: dated closures come from secondary reports (press or third-party archives) because no primary notice is pinned.
- `projected`: rules are applied past the authority's published or legislated horizon.

A dataset can mix bases. For example, `jpto` and `jpx` are `recurring_rule` through 2027 and `projected` from 2028, matching the published equinox horizon. `hkhk` and `hkex` are `projected` from 2101, beyond the Hong Kong Observatory tables. The basis is static data from recorded evidence and never comes from the wall clock. Where member periods overlap, a joint calendar takes the weaker basis.

Rust, Python and WASM expose the purpose, each period's basis and the pinned `sources` on the calendar metadata. A calendar whose purpose is `holiday_labels` (`nerc`) names holidays but defines no business days for financial use. Business-day rolls, business-day addition and joint-calendar construction reject it in every host. Point classification and counts stay available for labeling. [Calendar API](../../../../finstack-quant/core/src/dates/calendar/business_days.rs) · [Generator](../../../../finstack-quant/core/build/generate_calendars.rs)

## Accepted decision: holiday engine and data boundaries

Accepted on **2026-11-07** after whole-record review. This complete package
covers rule semantics, materialization, availability, caching and maintained-input
controls together. At the decision date, runtime reconciliation and independent qualification remained
open. Jurisdiction-specific rule selection, coverage and eligibility remain
with [005](005-jurisdiction-calendars.md). The observed algorithms and
maintenance paths are recorded separately below.

1. **Keep a full-day closure engine with Saturday/Sunday weekends.**
   For the raw union of rule dates `H`, business days are dates that are
   neither Saturday/Sunday nor members of `H`. `is_holiday` reports rule
   membership, suppressing that label on weekends when `ignore_weekends`
   is true; it is not the complement of `is_business_day`. This reporting
   flag never reopens a weekend. The explicit weekends-only calendar has
   no additional rule closures. Do not promise sessions, half-days,
   non-Saturday/Sunday weekend regimes or working-weekend reopenings through
   this engine. A jurisdiction/purpose needing those capabilities must not
   be represented as fully supported by this model. Do not add a session
   or reopening framework in this record.

2. **Adopt the five observation transforms exactly.** Each fixed holiday
   has one nominal occurrence; observation replaces that rule's occurrence
   with the date below. Other rules may independently include the original
   date. The weekend predicate remains separate.

   | Observation | Saturday | Sunday | Other weekdays |
   | --- | --- | --- | --- |
   | None | Unchanged | Unchanged | Unchanged |
   | Next Monday | Add two days | Add one day | Unchanged |
   | Friday if Saturday / Monday if Sunday | Subtract one day | Add one day | Unchanged |
   | Monday if Sunday | Unchanged | Add one day | Unchanged |
   | Two-day weekend shift | Add two days | Add two days | Unchanged |

   The last transform describes the existing paired Christmas/Boxing-Day
   algorithm, not a general collision resolver or universal legal rule.
   Overlapping closures form a set; duplicate dates count once and do not
   trigger extra substitute holidays. Particular calendars must explicitly
   supply any additional statutory collision/substitution rules.

3. **Adopt exact-date, weekday and Gregorian Easter semantics.** Exact
   dates occur only in their specified nominal year. Recurring month/day
   rules may specify February 29, with no occurrence in a common year;
   impossible patterns such as April 31 are invalid. Nth weekdays support
   `-5..=-1` and `1..=5`; negative means counting backwards from month end.
   A nonexistent fifth occurrence is a valid empty result, while zero or
   any other ordinal is invalid. Weekday shifts mean inclusive on-or-before
   or on-or-after, moving at most six calendar days. Easter uses the selected
   integer Gregorian computus, with Easter Monday one day after Easter
   Sunday and an explicit signed calendar-day offset thereafter. It is
   ecclesiastical Easter, not a calculation from observed astronomical
   phases; see [USNO](https://aa.usno.navy.mil/faq/easter) and the
   [Royal Observatory algorithm](https://robinfo.oma.be/en/astro-info/calendar/algorithm-for-the-computation-of-the-easter-date/).
   Support positive representable Gregorian years, explicitly proleptic
   before historical adoption; this does not approve a jurisdiction's
   historical calendar or an Orthodox Easter rule. An active Easter rule
   outside that domain errors rather than silently contributing no holiday.

4. **Make span and bridge domains explicit.** A span has positive length
   `1..=255` and emits `anchor + offset + k` for `k = 0..len-1`, in calendar
   days, from each supplied anchor occurrence. Reject zero length as an
   invalid definition; omitting a rule or an inactive effective range is
   how a rule is absent. Do not implicitly roll span dates or remove their
   weekends. ChinaBridge takes one unobserved festival occurrence per active
   nominal year, or a legitimate absent occurrence; reject pre-observed or
   multi-occurrence festival sources. Keep its weekday expansion: Mon/Wed/Fri
   emits the festival; Tue emits preceding Mon plus Tue; Thu emits Thu plus
   following Fri; Sat/Sun emits following Mon. It neither reopens weekends
   nor establishes an official Chinese holiday schedule. Country-specific
   adoption, notices and estimates remain with 005.

5. **Gate once on the nominal event year and retain spillovers.**
   Inclusive `from_year` / `to_year` bounds apply to the underlying nominal
   event year before observation, offsets, spans or bridges. Do not gate
   again on the resulting closure date's year. Each annual event is
   materialized once for its nominal year; transforms operate on those
   occurrences without independently rematerializing prior-year anchors.
   Gather all potentially contributing nominal years and then filter the
   resulting sorted, unique closure set to the requested dates. This is an
   explicit engine convention; jurisdictional exceptions belong in data.

6. **Evaluate the complete supported transform reach.** Derive finite
   candidate anchor ranges from validated composed offsets, observation
   shifts and span lengths. Do not silently stop at the requested year plus
   or minus one, or truncate the existing signed-offset domain. Preserve
   nominal-year identity through nested transforms. Use checked date/year
   arithmetic and reject invalid or cyclic rule definitions. Skip an
   unavailable probe only when it is provably unable to affect the request;
   a coarse search range is not proof that every probe is required. A
   required unrepresentable date/source year is an explicit error. Avoid
   unnecessary out-of-range construction, such as requiring next January
   to find the last weekday of a representable December.

7. **Distinguish valid absence from missing required data.** An inactive
   effective rule, a common-year February 29 or a nonexistent fifth weekday
   can validly emit no date. An active lunar/equinox table lacking a needed
   year, unsupported calendar coverage, invalid definition or failed
   calculation must error. Use fallible canonical rule/calendar membership
   and counting operations, propagate their failures through financial
   callers, and remove warning-plus-empty/false behavior and compatibility
   paths. No failed calculation may publish a partial calendar or cache
   entry. Source availability must cover potentially contributing spillover
   years; irrelevant neighboring years must not create false coverage errors.

8. **Separate coverage, projection and table horizons.** Extend compiled
   built-ins' existing calendar metadata with purpose, supported ranges, frozen
   source edition/revision and evidence basis, distinguishing published,
   supported recurring-rule and projected ranges within mixed datasets.
   The 1970–2150 table extents are neither universal legal
   coverage nor approval for every calendar/year. Queries outside the
   declared domain fail. Forecast use requires explicit adoption for the
   named calendar/purpose/range in 005 or its consuming product; preserve
   the projected status and never relabel a forecast as published because
   it appears in a table. Japanese equinox holidays become official through
   the preceding year's Gazette publication; earlier astronomical dates
   remain forecasts, as [NAOJ explains](https://www.nao.ac.jp/faq/a0301.html).
   Use recorded publication evidence, not the current wall clock, to assign
   that status. Custom calendars retain their explicit provider contracts
   and optional metadata under [001](001-actual-day-counts.md#accepted-decision-actual-day-conventions);
   missing custom metadata must not invent built-in coverage or a fallback.
   No generic projection-policy framework is introduced here.

9. **Require cache and direct evaluation to agree exactly.** Retain the
   year bitset cache as an optimization of the same validated closure set
   and error contract. Keys distinguish the immutable calendar definition
   and source data, not only its display ID; process-local rule identity is
   sufficient for genuinely immutable built-in arrays. Never cache partial
   success after a missing dependency. A year entry may be used only when
   that complete entry is admissible. If a valid query needs fewer data than
   the full year, evaluate it directly rather than introducing a cache-only
   coverage error or publishing a partial year entry. The cache has no year
   limits: it may serve any year whose needed rules/data are supported.
   Count business days in `[start,end)`, once per date, using exact integers;
   validate the calendar and requested domain before equal-date zero and reject reversed
   unsigned ranges. Bitset and scan results must match exactly, with
   `0 <= count <= elapsed days`. Cache equivalence proves computational
   consistency, not the correctness or completeness of holiday sources.

10. **Admit maintained JSON strictly and make financial controls explicit.**
    Reject unknown fields recursively, malformed/case-colliding IDs,
    impossible dates, invalid weekday ordinals, zero span lengths,
    inverted year bounds and invalid rule composition before registry
    generation. Keep explicitly supported informational fields such as
    `name`, `notes` and `comment`; they do not alter financial behavior.
    Require a fixed rule's observation choice, including explicit `none`,
    the calendar's `ignore_weekends` Boolean and a span's offset, including
    explicit zero. Omitted effective bounds mean unbounded on that side,
    subject to declared data/domain coverage; they do not grant projection
    eligibility. Canonical built-in IDs are nonempty lowercase ASCII within
    the existing 32-byte standalone lookup domain and unique under ASCII
    case folding. Retain case-insensitive standalone lookup without implicit
    whitespace trimming; unknown IDs error without selecting weekends-only.

11. **Render deterministically from frozen, independently covered inputs.**
    Cargo registry generation and `gen-write` consume checked-in JSON/CSV
    without network access or automatic astronomical refresh. Require exact
    CSV headers and row widths, valid dates, no duplicate/missing years and
    exactly one date for each year in each declared festival-table range.
    Reject extra trailing cells rather than ignoring them. Declare table
    ranges with their data; caching a year must
    not manufacture or require new holiday data. Keep stable ordering,
    deterministic rendering and a read-only drift check. Other outputs of
    the shared renderer retain the financial owners in [010](010-sifma-settlement.md)
    and [012](012-money-decimal-precision.md).

12. **Make astronomical maintenance reproducible and qualification explicit.**
    Keep refresh separate from rendering and pin its existing library and
    environment through maintained dependency controls. Record the exact
    generator revision, command, library version, source/publication inputs,
    output revision and civil-time assumptions. Qualify the library's UTC+8
    interpretation and the selected UTC+8 Chinese/Qing-Ming and UTC+9 Japanese
    date conversion. Ordinary lunar month/day selection is explicit;
    statutory effective years, observance and exchange closures remain
    calendar rules. Establish the CNY input's provenance and reproducible
    refresh path within this maintenance process. Independently compare
    dated vectors, including dates near local midnight and official
    Japanese publications, before claiming agreement. Remove unsupported
    cross-library/official-calibration assertions; maintained rows and a
    passing renderer check alone do not certify market dates.

13. **Keep ownership and host behavior coherent.** Preserve the existing
    rule/calendar/generator components and propagate the selected validation,
    availability and error semantics through Rust, Python, WASM, wire/schema
    forms, metadata and consuming calculations. Jurisdiction delegates must
    obey the same closure/error boundary; their legal contents are reviewed
    in 005. No new calendar registry, automatic data service, compatibility
    layer or market-wide session engine is adopted. Methodology agreement
   does not implement or independently qualify these changes; the
    [existing follow-ups](../FOLLOW_UPS.md#core-conventions) own that work.

## Boundary examples for the accepted package

These are independently calculated rule examples and proposed admission
outcomes, not executed production tests or verified jurisdiction calendars.

| Rule / request | Required result |
| --- | --- |
| Nominal January 1 with Friday-if-Saturday observation, effective from 2022 | The 2022 occurrence contributes `2021-12-31`, even when requesting closures in 2021. |
| Same rule effective only through 2021 | Its 2022 occurrence cannot contribute `2021-12-31`. |
| Exact `2020-01-01`, span length 1 and offset 800 days | Emit `2022-03-11`, including when querying 2022; do not lose its 2020 anchor. |
| Fixed February 29 in 2025; fifth Monday of February 2025 | Valid empty occurrence sets. |
| April 31, nth weekday zero or span length zero | Reject the definition. |
| On-or-after Monday from `2025-03-03` | Remain `2025-03-03`; the search is inclusive. |
| Two-day weekend-shift rules for December 25 and 26, 2021 | Emit `2021-12-27` and `2021-12-28`, respectively. |
| ChinaBridge toy festival Tuesday `2025-03-04` | Emit Monday March 3 and Tuesday March 4; no claim about an actual festival. |
| Two rules emit the same weekday closure | One holiday date and one business-day exclusion, without an invented extra substitute. |
| Needed active table year absent; inactive rule with no needed lookup | Coverage error for the former; a valid empty occurrence for the latter. |
| Supported date outside the lunar and equinox table years | Same answer/error as evaluating the rules directly; caching neither rejects nor authorizes a year. |

## Observed algorithm

The following algorithm, selection, build and limitation sections describe the November source revision.

- Fixed-date rules apply one of five observations: none; weekend to next Monday; Saturday to Friday/Sunday to Monday; Sunday-only to Monday; or add two days to Saturday/Sunday (paired Christmas/Boxing-Day substitution).
- Nth-weekday rules calculate positive positions from month start or negative positions from month end using weekday modular offsets; candidates outside the requested month are rejected. Weekday-shift rules are inclusive on-or-before/on-or-after, scanning at most seven days.
- Easter Monday uses the integer Gregorian Meeus/Jones/Butcher-style computus in `easter_monday`; Easter offsets add signed calendar days with checked addition.
- At the audited revision, exact-date rules emitted only in their own year. Spans emit `len` consecutive calendar days from each start plus `offset`; zero length emits none. Span materialization includes prior-year starts when needed. `dates_in_year` evaluates neighboring base years and filters candidates back to the requested year to retain observed cross-year closures.
- Effective wrappers gate inclusively by requested year at `dates_in_year`, and by base year at inner materialization. The position of a year gate is therefore material for cross-year observations.
- The former China bridge rules emitted festival alone on Mon/Wed/Fri; preceding Monday plus Tuesday festival; Thursday plus following Friday; or following Monday for a weekend festival. They left weekends closed.
- Chinese New Year and seven festival/equinox helpers look up `(month,day)` in generated perfect-hash tables for 1970–2150; absent years return `None`, so that holiday rule contributes no date.

The audited cache stored six `u64` holiday bitsets and 367 cumulative business-day counts per year. It subtracted prefixes over `[start,end)` and returned zero for `start >= end`. Its key included calendar ID, year, ignore-weekends flag and rule-slice identity and length. Outside 1970–2150 the former direct evaluation could omit unavailable tabulated holidays after a once-only warning.

## Selection, conventions and controls

The audited calendars treated all Saturdays and Sundays as closed. Their `ignore_weekends` setting affected holiday labels. The build-generated registry is included from `OUT_DIR`; [calendar JSON definitions](../../../../finstack-quant/core/data/calendars) are the financial inputs. All eight lunar/equinox tables contain one valid date per year over their stated range, as enforced by their generator. No holiday approximation is selected automatically when table lookup returns none.

## Build-time financial selection

[Build entry](../../../../finstack-quant/core/build.rs) regenerates the registry from the calendar-data directory. [Generator](../../../../finstack-quant/core/build/generate_calendars.rs) reads every `.json`, rejects duplicate exact IDs, orders IDs through a BTreeMap and emits static Rule arrays plus a registry. Missing `observed` emits `Rule::fixed` (no substitution); missing `ignore_weekends` emits false; missing span offset emits zero. Fixed/Easter/nth-weekday/span/ChinaBridge year bounds wrap the selected inner rule in `Effective`. Month/weekday/observed/direction names parse case-insensitively. Registry lookup tries exact ID then ASCII-lowercased ID up to 32 bytes; it does not trim a standalone ID. Only weekends-only is publicly exposed as a static; all other calendars resolve by ID.

The generator ignores unknown JSON fields (including descriptive `name` fields by design) and does not validate date existence, nth-weekday range or from/to ordering. The inspected current data use the intended fields, but a misspelled future observation/year control could be silently ignored; invalid dates can disappear when runtime Date construction fails. Semantic validation of financial definitions is an open gap, not proof of an incorrect current holiday row.

## Lunar/equinox input generation and CSV rendering

[Lunar table generator](../../../../finstack-quant/core/build/gen_lunar_festivals.py) is a manual maintenance tool (`mise run core-lunar-tables`), not a step invoked by Cargo or `mise run gen-write`. The task pins `lunar_python==1.5.1`. Over its own inclusive range (1970–2150) the generator converts the lunar month/day pairs Chinese New Year `(1,1)`, Dragon Boat `(5,5)`, Mid-Autumn `(8,15)`, Buddha's Birthday `(4,8)` and Chung Yeung `(9,9)` with `Lunar.fromYmd(...).getSolar()`; a Gregorian year different from the requested year raises an error. For Qing Ming and Japanese equinoxes it reads the `清明`, `春分` and `秋分` solar-term instants from the library's JieQi table selected through April 1 of each year, treats them as UTC+8 and adds zero hours for Qing Ming or one hour for Japan's UTC+9. Dated overrides replace a library date where the Hong Kong Observatory publishes another; the only one is Chung Yeung 2057 (HKO 2057-10-06, library 2057-10-07). The script writes eight CSVs and refreshes their ranges and SHA-256 in [lunar_tables.provenance.json](../../../../finstack-quant/core/data/lunar_tables.provenance.json). It does not apply statutory effective-year gates, substitute observed holidays or decide exchange closures; those controls remain in calendar definitions and the rule engine.

[Reference-data renderer](../../../../finstack-quant/core/build/generate_reference_data.py) is the separate `gen-write`/`gen-check-sources` step: it takes maintained CSVs as authoritative and neither fetches nor recomputes their dates. For each date table it requires the SHA-256 and inclusive year range recorded in the provenance file, the exact date header and exactly one valid Gregorian date per year, then emits the perfect-hash table and a test-only `*_YEARS` range. It also sorts/validates ISO currency identities and scales and SIFMA month/class observations before rendering their Rust tables (and available sibling WASM currency factories); unpublished SIFMA class cells stay `None`, without estimation. See [012](012-money-decimal-precision.md) and [010](010-sifma-settlement.md). `--check` compares expected source text with checked-in artifacts and fails on drift without writing.

Neither Python script copies or queries QuantLib. On 2026-12-27 the six Chinese lunar tables were checked row by row against the Hong Kong Observatory Gregorian–Lunar conversion tables for 1970–2100 (`gen_lunar_festivals.py --verify-hko`; per-file SHA-256 in the provenance file). The check replaced the hand-kept Chinese New Year CSV, whose origin was unknown, with generated rows: that CSV disagreed with HKO in 2052, 2057 and 2099 and with the library in 36 later years. Rows after 2100 are library projections with no published primary source. The Japanese equinox rows for 2026 and 2027 match the National Astronomical Observatory of Japan announcements of 2025-02-03 and 2026-02-02, so the equinox tables are published through 2027 and projected after it. Earlier equinox rows have not been checked against a primary source. Import/conversion failures propagate rather than silently selecting approximate dates.

An algorithmic Easter rule, bounded tabular lunar/equinox dates and published exact-date notices coexist; none establishes universal calendar completeness. The accepted package requires declared coverage, explicit forecast eligibility and fallible queries when required data are unavailable. Cache equivalence cannot improve dataset accuracy. The November package excluded intraday sessions, other weekend regimes and maintained weekend openings. The December implementation update records the subsequent full-day changes.

## Evidence

[Rule engine](../../../../finstack-quant/core/src/dates/calendar/rule.rs), [computus and nth weekday](../../../../finstack-quant/core/src/dates/calendar/algo.rs), [cache](../../../../finstack-quant/core/src/dates/calendar/year_cache.rs), [calendar predicate](../../../../finstack-quant/core/src/dates/calendar/types.rs), [generator](../../../../finstack-quant/core/build/generate_reference_data.py). [Rule tests](../../../../finstack-quant/core/src/dates/calendar/tests/rule.rs) include hand-specified dates and a 1990–2040 golden digest pinned from earlier implementation behavior; the digest is a regression invariant, not independent market evidence. [Coverage tests](../../../../finstack-quant/core/src/dates/calendar/tests/rule_coverage.rs) cover span offsets, observation modes, out-of-range tables and weekday arithmetic. Cache tests compare production rule scanning with cache results. [Meeus](../../../REFERENCES.md#meeus-1991) supplies background, not certification of the maintained CSV dates.

The renderer's `--check` was executed successfully only as a source-artifact consistency check; the lunar generator and Rust tests were not run. [Renderer tests](../../../../scripts/tests/test_generate_core_reference_data.py) exercise malformed/missing data, drift detection and isolated idempotent output; they were inspected, not executed, and do not independently test lunar/solar calculations. The 1970–2150 cache/table range must not be described as full published-holiday validation.

## Follow-up tracking

Implementation reconciliation and missing evidence are tracked in the
[core-conventions follow-ups](../FOLLOW_UPS.md#core-conventions).
