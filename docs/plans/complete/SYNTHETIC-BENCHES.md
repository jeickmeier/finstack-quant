# Synthetic benches: spec and implementation plan

**Status:** Complete. All six slices were implemented on 30 and 31 December
2026 and are in `master` as of `41e46b761f`. `mise run all` passed on that
commit. The nightly tier (`mise run all --full`), full Criterion timings and the
opt-in FULL and XL bench sizes were not run as part of this work.

This plan was split from the [goldens harness plan](GOLDENS-CONSOLIDATION.md) on
29 December 2026 and inventoried on `master` at `7ce6581067`. The original plan
follows.

Benches measure speed and memory on synthetic data and assert nothing about
results. Correctness checks that benches make today move to goldens or crate
tests, or are deleted.

## Spec

### Problem

Most bench files check results against prepared data before timing. Those
"controls" were computed offline with QuantLib, NumPy or Decimal, but no
in-tree script regenerates them. The ledger tags them `regression_pin`, though
their READMEs describe an independent basis. Examples are
[models/benches/support](../../../finstack-quant/models/benches/support/README.md)
and `core/benches/data`, which slice 2 removed.

### Rules

1. A bench measures time or memory on deterministic input built in code, at sizes
   chosen to expose scaling. Criterion targets measure time, and a crate's `memory`
   target measures peak heap.
2. It makes no assertion about results. It may check a shape precondition, such
   as a non-empty result, so that a failed setup is not timed as work.
3. It reads no data file from anywhere. That includes files outside `benches/`,
   such as `examples/`, `tests/data/` and `tests/performance/`.
4. `benches/` directories hold only `.rs` and `.md` files.

### Enforcement

[check_fixture_origins.py](../../../scripts/checks/check_fixture_origins.py)
rejects any file other than `.rs` or `.md` under `benches/`, and any
`include_str!`, `include_bytes!` or file read in a bench source. While the crates
were converted, a list named the ones still to do. Slice 6 deleted it.

## Inventory

- 21 bench directories, 147 Rust files and 167 data files.
- Data files by crate: factor 55, core 34, cashflows 31, features 15, models 14,
  analytics 13, valuations 2, curve_fit 2, calibration 1.
- Ledger tags: 118 `regression_pin`, 18 `inputs`, 31 unledgered.
- 134 of the 147 bench files contain an assertion.
- Benches in calibration, valuations, equity, fx, exotics and econ also read
  files outside their own `benches/` directory.
- The econ benches that read golden fixtures are converted in slice 7 of the
  goldens plan.

## Implementation slices

Each slice passes `mise run slice-gate` before commit.

### 1 · Rules and audit

**After** goldens slice 2

- Add the bench rules to ADR 0051, [INVARIANTS.md §6](../../../INVARIANTS.md#6-test-discipline)
  and the [invariant map](../../decisions/INVARIANT_MAP.md#6-test-discipline).
- Add the checker rules with the list of unconverted crates.
- Add a `--benches` flag to `rust-lint-crate`, which skips benches today.
- Classify every checked control in a table in this plan:
  - **Reproduce:** a generator using the documented tool can recompute it.
  - **Pin:** it guards behavior and has no independent basis.
  - **Covered:** an existing test or golden already checks it. Name the test.
  - **Delete:** none of these.

**Accept when** every control has a class and `scripts/tests` passes.

### 2–5 · Convert the benches

**After** 1 · independent of each other

- **2:** core, curve_fit.
- **3:** cashflows, analytics, features, factor.
- **4:** models, calibration, econ.
- **5:** the valuations family, portfolio, scenarios, statements, attribution.

For each bench:

1. Replace file inputs with deterministic builders in `benches/support/`, at a
   small, a medium and a large size. Keep Criterion ids where the workload is
   unchanged.
2. Remove result assertions and act on the audit class:
   - **Reproduce:** commit the generator and data to the goldens harness as
     `external_generator`, and add a golden with the same bound.
   - **Pin:** add an ordinary crate test.
   - **Covered** or **Delete:** list it in the commit message.
3. Delete the data files, ledger entries and data READMEs, and rewrite the bench
   README to describe workloads and sizes.

**Accept when:**

- `rust-lint-crate -- <package> --benches` passes for each crate;
- every target runs once with
  `mise run rust-bench-crate -- <package> <bench> --test`;
- the crate is off the unconverted list;
- every removed check is accounted for.

### 6 · Memory measurement

**After** 2–5

- Add heap measurement for the large cases with [`dhat`](https://docs.rs/dhat),
  in a separate bench target per crate so that its allocator does not affect
  Criterion timings.
- Report peak bytes and allocation count per case, and document in each bench
  README how to compare two runs.
- Delete the unconverted list.

**Accept when** one target per crate group reports peak heap for its large
cases, and `mise run all` passes.

## Risks

| Risk | Mitigation |
| --- | --- |
| A control cannot be reproduced and evidence is lost | Slice 1 classifies each one first, and deletions are listed |
| New input makes old timings incomparable | Keep ids only for unchanged workloads, and rename the rest |
| A bench silently times a failed calculation | Shape preconditions stay allowed |

## Decisions

Settled with the maintainer on 2026-12-29, as part of the goldens plan:

1. Independent controls are reproduced by an in-tree generator and kept as
   goldens, or deleted if they cannot be reproduced.
2. Memory measurement uses `dhat` in dedicated bench targets.

Settled on 2026-12-30, after slice 2:

3. The nearest-correlation golden holds the projection that the engine
   documents. That had an eigenvalue floor of 1e-8, which the core contract change
   of 2026-12-30 removed, so the golden is now the nearest matrix without a floor.
4. The pivoted factor product stays at a 1e-13 bound, without an exact pin.
5. A query bench runs on several curve sizes, like any other bench, and its
   queries cover the whole curve. Sizes stay realistic: a rate, credit or price
   curve has 10, 25 or 50 knots.

Settled on 2026-12-30, after slice 4:

6. The credit CS01 bench discounts on a ten-knot curve.
7. The tranche pricer keeps one average default intensity per period. The tranche
   goldens use the same convention. Replaced on 2026-12-31: `master` now settles
   losses at each daily close, and the goldens follow it.

Made during slice 6, on 2026-12-31:

8. Each crate with large cases has one bench target named `memory`, run with
   `mise run rust-bench-memory -- <package>`. In the valuations family these are
   rates, fixed-income, structured-credit and equity. The LSMC cases of rates
   and fixed-income peak at 229 MB and 73 MB. The credit, FX and exotics crates have
   no such target: their bench processes stay below 8 MB in total.
9. A memory case has the id, the input and the call of a timed case, and both take
   the input from `benches/support/`.
10. The measured call runs on one thread, so that an unchanged revision prints the
    same numbers. With a separate worker thread, the counts moved by up to 112 bytes
    and two allocations between runs.

## Audit of checked controls

Slice 1 result, taken on 2026-12-30 at `0b383b31a6`. Line numbers refer to that
commit. A control is one thing that a bench checks. The 2,855 assertion lines in
the 21 bench directories check 978 controls, because one helper often serves
several of them. A control reached only through a helper listed in another row has
`shared` in place of a line.

A covered row means that the named test exists and that its text checks the same
behavior. The tests were read, not mutated. Before a slice removes the assertions
of a bench, compare its covered rows with the named tests once more.

**Stays** is added to the four classes above. It marks a shape or setup
precondition, which rule 2 allows.
A converted bench keeps such a line only while it still applies. Lines that
measured a deleted reference array, a repeated run or a size now fixed in code went
with the check they served.

| Crate | Reproduce | Pin | Covered | Delete | Stays |
| --- | --: | --: | --: | --: | --: |
| core | 8 | 5 | 97 | 25 | 27 |
| curve_fit | 0 | 0 | 4 | 1 | 2 |
| cashflows | 1 | 1 | 57 | 1 | 18 |
| analytics | 4 | 0 | 16 | 1 | 16 |
| features | 1 | 0 | 9 | 1 | 4 |
| factor | 1 | 0 | 31 | 1 | 6 |
| models | 9 | 2 | 111 | 93 | 44 |
| calibration | 2 | 0 | 20 | 1 | 9 |
| econ | 0 | 0 | 43 | 0 | 6 |
| valuations | 4 | 1 | 24 | 0 | 8 |
| valuations/credit | 1 | 0 | 5 | 0 | 4 |
| valuations/equity | 0 | 2 | 15 | 0 | 4 |
| valuations/exotics | 0 | 0 | 3 | 1 | 3 |
| valuations/fixed-income | 0 | 0 | 16 | 4 | 17 |
| valuations/fx | 0 | 0 | 8 | 1 | 2 |
| valuations/rates | 3 | 2 | 15 | 6 | 18 |
| valuations/structured-credit | 0 | 0 | 3 | 4 | 7 |
| portfolio | 3 | 1 | 63 | 0 | 17 |
| scenarios | 0 | 0 | 13 | 1 | 6 |
| statements | 0 | 0 | 14 | 0 | 1 |
| **Total** | **37** | **14** | **567** | **141** | **219** |

### Notes for the conversion slices

**Reproduce and Pin**

- A generator for a simulated control matches only within sampling error, because
  the original script and seed are not recorded. This applies to the Cheyette
  call and the credit-line call in models.
- Three rows need the same tranche calculation: `credit_cs01_pricing.rs`,
  `cds_tranche_pricing.rs` and portfolio `support/trace.rs`. One generator can
  serve all three. The bench market in `credit_cs01_pricing.rs` has a different
  base PV from the frozen valuations fixture with the same id, so neither set of
  numbers replaces the other.
- Rows marked *slow tier only* rest on tests that the default gate skips and the
  nightly tier runs.

**The unconverted list and the audit track different things**

- `UNCONVERTED_BENCHES`, which slice 6 deleted, tracked data files and file reads, including reads in a
  module that a bench includes by `#[path]`. It did not look at assertions.
- Seven bench directories were never on it, because they hold and read no data:
  valuations credit, fixed-income, rates and structured-credit, scenarios,
  statements and attribution. For them, only this audit shows what remains.
  Attribution benches assert nothing.

**Old checks that already fail**

- No gate runs a bench, so an old check can be stale. Run each target with
  `--test` before converting it, and explain any failure before removing the
  check. A panic also stops the checks after it: run those with `--filter`. In
  core, one of 21 targets failed (nearest correlation). In slice 4, two of 19
  failed (`volatility_models` and `credit_calibration`): their SABR references came
  from the series that the exact CEV distance of MODELS-ANALYTIC-13 replaced.
- In slice 5, `swaption_pricing` failed for the same reason in its SABR group. Its
  references are QuantLib Hagan quotes from the replaced series. The formula is held
  by the models goldens and the swaption dispatch by a crate test.
- `portfolio_cashflows` failed at its first call. The cashflow contract change of
  2026-12-30 rejects nine positions of the shared book, because their payoff has no
  modeled schedule. The bench now uses a book whose positions all have one.
- `portfolio_workflows` ran one replay of 40 positions over 250 snapshots for more
  than ten minutes, even in a `--test` run. Three convertible bonds took about 90% of
  each attribution step. The replay now leaves them out and covers 20 and 60 days.
  `portfolio_attribution` still times them.
- The rows for the mixed portfolio book are covered piece by piece: each instrument
  type and each aggregation rule has a test. No test holds the totals of the 250 and
  3,000-position books any more.
- The portfolio book wrote its base-correlation detachments as fractions, but the
  curve reads percent. Every tranche silently priced at the last correlation. The
  FX benches had an inverted USD/CNY quote. Both are corrected, and neither had a
  check that could notice.

**Covered rows need the second comparison**

- Slice 2 compared core's covered rows with their tests again. Of 101, one had no
  test at the bench's precision (nearest correlation, now a golden) and ten were
  weak. Tests were added for nine of them: the step series query, the three
  joint-calendar rows, erf, the Gauss-Hermite nodes, the low digits of the Sobol
  scrambling, the one-segment integral and the conversion at an f64 rate.
- The tenth stays as it is. The pivoted factor product is held at 1e-13, not bit
  for bit as in the bench, because no contract promises its order of summation.
- The rows to delete were read again too. Two behaviours had no Rust test and now
  have one: the currency of a model value, and an unconstrained curve fit that
  reports no constraints.
- Slice 3 compared the 113 covered rows of cashflows, analytics, features and
  factor. In cashflows, eight were weak. In the other three, seven had a gap and
  four named the wrong test. Tests or golden fields were added for all 15 gaps,
  and the rows below now name the right tests.
- Slice 4 compared its 174 covered rows. Nine checks had no test of the same
  strength: the workout recovery cap, a Hull-White call on several dates, five CDS
  and CDS option risk measures under quote replay, an OIS factor with a payment
  lag, and a zero equilibrium residual. Each has one now. Where another test than
  the named one held a check, the row names it as well.
- Slice 5 compared its 178 covered rows. Eight gaps showed: a one-sided strike grid
  and a missing equity close, a missing FX fixing series, swaptions on sloped curves,
  the yield of a monthly par bond, SIMM rates curvature on two curves, a par CDS
  shock through a hierarchy, and a variance settlement in the portfolio cash ladder. Each has a test now. Nine rows named the wrong or a
  weaker test and are corrected below. The nested composite value was marked as a pin
  but a test already held it.
- The usual causes were a looser bound, a smaller input that misses a branch, and
  a test that compares the engine with itself.

**Data files that tests also read**

- analytics: `seed17_1.hex`, `seed17_2.hex`, `daily_w63_1.csv` to
  `daily_w63_4.csv` and `eviction.csv` are read by Rust, Python and WASM tests,
  and `analytics/tests/data/risk_v2_manifest.json` holds their digests. Move them
  to `tests/data` unchanged.
- cashflows: `tests/performance/history.rs` compiles `history_workloads.rs` and
  its 8 data files. Move its check and data into the tests.
- Benches in portfolio and valuations read
  files outside `benches/`. Remove the read from the bench. Keep each file that a
  test, an example or a host benchmark uses.

**Data files that nothing reads** (deleted in slice 3)

- `SHA256SUMS` and the 25 `*_internal.json` files in
  `factor/benches/support/credit_controls`. Delete them.
- `factor/tests/data/monthly_covariance.json` and `double_beta.json`. The second
  case of `credit_levels.json` keeps the rank-deficient covariance that the first
  one held. `leave_one_out_ols_recovers_double_beta` covers the other.

**Bench sources that tests depend on**

- `cashflows/tests/performance/accrual_work.rs` hashes the text of
  `cashflow_scaling.rs` and `accrual_workloads.rs`.
- `portfolio/tests/portfolio/materialization_benchmark_contract.rs` compiles
  `materialization_fixtures.rs` and `materialization_gate.rs`. An example uses
  the first. Changing the generated input changes the digest in the recorded
  baselines.
- `benchmarks/credit-calibration-evidence` records digests of
  `credit_calibration.rs` and `sabr_slice.rs` as they were for each measured run.
  Nothing checks them.
- `core/tests/performance/context_bump_work.rs` names `context_bump.rs` as its
  fixture source.
- Every bench in the seven valuations family crates includes
  `valuations/benches/support`. Convert that folder first in slice 5.

**Test sources that benches include by `#[path]`**

- cashflows: `tests/performance/support/accrual_fixture.rs`
- core: `tests/market_data/hierarchy_json.rs` and
  `tests/performance/context_bump_inputs.rs`
- econ: `tests/data/structural_controls.rs`, which holds no data file
- portfolio: `tests/common/linked.rs` and
  `valuations/tests/performance/context_bump_fixture.rs`
- valuations family: `tests/support/{credit,options,rates}.rs` and
  `tests/performance/context_bump_fixture.rs`

**Files that benches write**

- `materialization.rs` writes raw samples when `FQ_MATERIALIZATION_RAW_OUTPUT` is
  set. `scripts/benchmarks/materialization_bench.sh` uses them.
- `valuations/benches/support/record.rs` printed its records when
  `FQ_BENCH_CAPTURE=1`. Slice 5 deleted it, since nothing used the records.

**Text to correct** (done in slices 3 and 5)

- `factor/benches/README.md` says that one target is registered. There are three.
- `portfolio/benches/README.md` calls the margin positions mocked, but they are
  term repos. It also describes two independent valuations where `trace.rs`
  compares fixed tables.
- These comments name a bench as the source of their inputs:
  `commodity_asian_option.rs`, `bermudan.rs` and `ois_performance_baseline.rs`.

**Lint**

All benches compile. `rust-lint-crate -- <package> --benches` reports style
errors in calibration, cashflows, curve_fit, econ, factor, models, portfolio and
scenarios, which existed before this slice.

### Controls to reproduce or pin

| Class | Bench | Lines | Control | Basis or test to write |
| --- | --- | --- | --- | --- |
| Reproduce | core/binomial_pmf.rs | 26 | whole PMF at relative 1e-12, down to 1e-300 cells | Listed tests hold PMF tables only to absolute 1e-10 or 1e-13, and three tiny cells exactly, so relative accuracy across the tail is unguarded. Python: exact math.comb with 100-digit Decimal powers for the five (n, p) cases; assert relative 1e-12 with floor 1e-300. Nearest existing tests: binomial_pmf_all_matches_independent_probability_tables, fa6_t1_binomial_pmf_special_functions_and_distributions, binomial_recurrence_preserves_modes_and_representable_tails. |
| Reproduce | core/calendar_lookup.rs | 28, 32, 34, 38, 46, 51 | 2025 holiday and business-day flags of five exchange calendars | Only the ASX flags for 2025. NYSE, SSE and BSE have published-list tests, and japan_matches_cabinet_office_holidays_1970_through_2027 compares every JPX year, 2025 included. ASX rested on builtin_holiday_tables_match_the_pinned_digest, which is an engine digest. goldens/data/core/generate_calendar_quantlib.py now has an ASX window for 2012 to 2025. |
| Reproduce | core/curve_operations.rs | 72 | CPI level between knots | Line 72 is the shared assert_close() and is listed here because this is its only uncovered control. The tests read cpi() only at knots, or compare a curve with its own copy. data/README.md gives the input as 300 growing at 2.5% effective, so 300 \* 1.025^t in Python (Decimal) holds a log-linear off-knot query. Nearest existing tests: checked_queries_and_subnormals_behave_per_adr, shocks_follow_gross_annual_growth_and_extreme_domain_identities. |
| Reproduce | core/dates_extended.rs | 50, 55, 80 | full-year 2151 holiday, business-day flags and counts | The listed test holds a handful of 2151 dates; the pinned digest stops at 2040 and the QuantLib golden at 2050, so rule-generated dates past 2150 are otherwise unguarded. QuantLib 1.43 calendars per data/README.md for weekday holidays; weekend dates on TARGET and USNY use the unshifted rule and are not QuantLib output. Add a 2151 window to goldens/data/core/generate_calendar_quantlib.py. Nearest existing tests: fa1_t1_calendars_warm_2151_joint_and_bdc_adjust. |
| Reproduce | core/interpolation.rs | 37 | linear strategy extended to the left of the first knot | Line 37 is the shared assert_close() and is listed here because this is its only uncovered control. Tests only require the left value to exceed 1. NumPy per data/README.md: extend the first secant to t=-1. Nearest existing tests: extend_extrapolation_at_both_ends. |
| Reproduce | core/linalg_operations.rs | 43, 157 | correlation factor of rank n/2, n 8 to 64 | The rank-deficient tests stop at 3x3; above n=16 the elimination uses a cached column update, reached by tests at full rank only. data/README.md names NumPy LAPACK Cholesky with the pivot order from independent conditional variances (ties to the lowest index): one n=32, rank-16 case, holding rank and entries at 1e-12. Line 43 is the shared check_entries() and is listed here because this is its only uncovered control. Nearest existing tests: pivoted_cholesky_rank_deficient_3x3, a_pivoted_factor_reports_a_singular_matrix_by_rank_and_an_indefinite_one_by_error. |
| Reproduce | core/linalg_operations.rs | 247 | nearest correlation entries | Moved from covered during slice 2: the tests hold entries only to 1e-6 on a 3x3 matrix. The bench check had been failing since 2026-12-20, when the engine gained an eigenvalue floor of 1e-8 that moves entries by several 1e-9; its reference had no floor. The floor was removed on 2026-12-30, and nearest_correlation.json has none. |
| Reproduce | core/quadrature.rs | 27 | Gauss-Legendre grid nodes and weights, orders 8 and 16 | gauss_legendre_grid is called by tests only for its length and errors; its nodes are seen only through composite integrals, which are built on it. NumPy leggauss, named in the bench comment, mapped to each panel: hold points at 1e-14 and weights at 1e-15. Line 27 is the shared assert_close() and is listed here because this is its only uncovered control. Nearest existing tests: gauss_legendre_rules_share_orientation_and_zero_width_semantics, gauss_legendre_adaptive_counts_work_and_reuses_child_estimates, fa6_t1_interpolators_compounding_piecewise_rounding_quadrature. |
| Reproduce | cashflows/cashflow_scaling.rs | shared | BUS/252 monthly fractions and coupons, 360 periods | QuantLib 1.43 Business252 on the UnitedStates FederalReserve calendar (named in data/README.md): business days between the 15ths, divided by 252, times 1m at 6%. Tests check BUS/252 on usny only for single hand-built accrual periods, not for built coupons. Values are compared through close() at cashflow_scaling.rs lines 538 and 539. goldens/fixtures.toml lists monthly.json as a regression pin, so recompute it rather than copy it. |
| Reproduce | analytics/analytics_hot_paths.rs | shared | three-factor regression alpha, betas, R squared, residual volatility | Decimal normal equations (README method; seeds 23 to 25 on 26, 2,500 rows, 2,496 degrees of freedom), or NumPy lstsq in extended precision. The existing test with two or more factors has only a 1e-6 tolerance. Uses compare() at line 23. |
| Reproduce | analytics/analytics_hot_paths.rs | shared | correlation matrix values, 1,000 rows by 50 series | Decimal centered dot products over the seeded panel (README method). The blocked kernel runs only from 8 series; existing correlation tests use small panels and never reach it. Uses compare() at line 23. |
| Reproduce | analytics/analytics_hot_paths.rs | 23 | drawdown series and maximum from 10,000 returns | Python Decimal (90 digits, SplitMix64 seed 11, documented in support/analytics_hot_paths/README.md): gross wealth over running maximum including the initial 1, minus 1; 1e-12. Existing return-path tests use only short histories. Line 23 is the compare() helper shared by every control in this file. |
| Reproduce | analytics/analytics_hot_paths.rs | 418 | period statistics: counts, wins, losses and longest streaks | Decimal: monthly compounded products over the seeded daily returns (83 months), then sign runs. No Rust test asserts consecutive_losses computed from data. |
| Reproduce | features/features_hot_paths.rs | 239, 243 | risk-scaled weights on generic 95-name dates | Python fractions on the binary64 inputs: signal over volatility, subtract the exact mean, divide by the exact absolute gross. One 95-name date is enough. The large-book test checks only the output length. Lines 239 and 243 are the check_cell helper, shared with the robust z-score row. |
| Reproduce | factor/support/credit_controls.rs | 57, 67, 161 | every value of a calibrated credit factor model | Component formulas are covered on small panels (credit_calibration.rs, credit_decomposition.rs, credit_peel_parity.rs). Not covered end to end: a three-level panel with dense off-diagonal full-sample or Ledoit-Wolf covariance and mixed elected/fitted betas. README names the method: exact means in Python fractions.Fraction, square roots and logs in 90-digit Decimal; no generator is in the tree. Extend goldens/data/models/generate_credit_factor.py with one small three-level case at 1e-10: betas, loadings, anchor and bucket moves, adder vols, covariance. The other sizes add nothing. |
| Reproduce | models/closed_form_and_rates.rs | 782–783 | HW1F 80-caplet cap and floor strip | QuantLib blackFormula on discount ratios, summed over 80 quarterly periods, with the piecewise-sigma OU variance integrated to each reset. Existing tests cover one period with constant sigma only. |
| Reproduce | models/correlation_and_credit.rs | 657 | Expected prepayment rate for months 1 to 60 | NumPy 60-node Gauss-Hermite expectation of the monthly rate from the shocked annual rate, zero incentive, unit burnout. The bench allows 1e-11. expected_smm_integrates_the_monthly_rate_used_for_burnout allows 2e-6 for one month and shocked_smm_expectation_covers_small_rates_and_the_cpr_cap allows 1e-8. |
| Reproduce | models/fourier_pricing.rs | 346 | Variance-gamma price at very small nu | Black-Scholes or a gamma-clock quadrature in Python at theta 0 and nu 1e-4. The VG test uses nu 4 only, so the small-nu regime is otherwise unguarded. |
| Reproduce | models/mc_extended.rs | 97 | Monte Carlo price within a sampling band of its reference | One line, about 16 callers. Uncovered: the 12-quarter autocallable 97.80362 (NumPy GBM), the CIR call 0.01091956 (SciPy noncentral chi-square) and the credit-line call 0.027768 with spread sensitivity (NumPy 260-step full-truncation Euler). Covered callers are the tests in evidence: GBM, Heston, barriers, lookback, Asian, cliquet, quanto range, Schwartz-Smith, flat local volatility and the CIR mean. |
| Reproduce | models/mc_extended.rs | 923 | Cheyette rough-volatility short-rate call | NumPy direct Volterra convolution on the same 64 steps, 100,000 paths, call on the terminal short rate. Tests cover single steps and accumulated variance, not a price. The original script and seed are not recorded. Rough Bergomi differs: its complete paths are fixed by a test. |
| Reproduce | models/migration_matrix.rs | 48 | Simulated migration frequencies on 5 and 10 states | SciPy or NumPy matrix exponential of the 5- and 10-state generators at five years, with the bench binomial band. Tests of simulated frequencies use two states only. |
| Reproduce | models/pde_solvers.rs | 353 | One implicit Euler heat step on a sine mode | NumPy: the discrete Dirichlet sine mode divided by 1 + dt (4/h^2) sin^2(h/2) for each grid. Tests pin Crank-Nicolson to 1e-10 but the implicit scheme only to 0.025. |
| Reproduce | models/tree_pricing.rs | 397 | Coupon bond on Ho-Lee, BDT and BK lattices | A calibrated lattice must reprice a straight bond at the sum of cash flows times discount factors, so Python can compute it from the curve. callable_bond_tree_prices_are_bit_pinned holds a callable bond on the same lattices, but to engine values. Keep the 1e-5 bound. |
| Reproduce | models/volatility_models.rs | 854 | Skewed-smile variance replication | Python math.erfc Black premiums under the SVI smile, trapezoids on the forward-split refined mesh, flat wings from truncated lognormal moments. Model tests use flat smiles. The skewed variance-swap golden checks the same replication through a swap, but allows 2.3e-5 where the bench allows 1e-10. |
| Reproduce | calibration/credit_cs01_pricing.rs | 885 | tranche correlation delta per correlation point | Only the slow test tranche_check_exact_reference asserts a value, on a stored hazard curve and another market. NumPy: 125-name Gaussian conditional binomial over the common factor, repriced at correlation +/-0.01 on an explicit hazard curve. |
| Reproduce | calibration/support/fras.rs | 15 | projection factors at FRA dates | No test asserts the projection factor, and the rate tests do not fix its level between the anchor and the first reset. Comment gives the closed form: linear factors from the anchor to the July reset, then 1/(1 + 0.048 \* 92/360) to October. Assert df_on_date at both dates. |
| Reproduce | valuations/bucketed_risk.rs | 356, 360, 363 | Parallel DV01 and bucketed DV01 total equal independent reference | Only the 10Y and 30Y swaps. Bond DV01 and all 11 buckets, a one-coupon swap and the 5Y swap are covered (fixed_bond_dv01_matches_full_repricing_in_every_bucket, adjacent_projection_parallel_and_bucketed_coupon_controls, QuantLib golden). The generator for line 358 can give these too. |
| Reproduce | valuations/bucketed_risk.rs | 358 | Bond and IRS PV equals independent reference | Partly covered: the quantlib goldens (slow tier) hold 5Y swap PV at 1e-8, but bond PV only within 0.02 per 100, and no test prices 20Y or 30Y or discounts these PVs on a monotone-convex curve. Rebuild with QuantLib US settlement and SOFR calendars, Hagan-West discounting and log-linear 3M projection: PV of five 5 percent bonds (2 to 30Y) and three payer swaps (5, 10, 30Y). The comment gives the method but no script; curve knots are in the bench. |
| Reproduce | valuations/support/variance.rs | 53 | Observation dates equal the independent USNY and EUR/USD lists | USNY half is covered by the first test (252 dates against an independent CSV). For the joint EUR/USD schedule existing tests check only counts. The README names a method but no tool (weekdays less Federal Reserve and TARGET holidays); Use QuantLib JointCalendar(TARGET, UnitedStates FederalReserve). List the business days 2024-01-02 to 2026-01-02 (494) and compare FxVarianceSwap::observation_dates. |
| Reproduce | valuations/support/variance.rs | 78 | Variance swap PV equals independent erfc strip reference | Partly covered. Tests hold equity daily strips (1e-12 in variance), seasoned equity, one FX strip and both fixed-cash cases. No twin at this strength for multi-expiry FX PV (2Y with 493 returns, 6M, 100 expiries), the 1,000,000-evaluation equity grid, or forward starts (existing equity test 2e-3). Rebuild those in Python with erfc: normal-CDF Black OTM premiums on the quoted strikes split at the forward, refined at one eighth of an ATM standard deviation over +/-8, 64 trapezoids per wing, log-linear ACT/365F discounting, A=252 (benches README). |
| Reproduce | valuations/credit/cds_tranche_pricing.rs | 652, 681, 708 | Tranche DV01 and 11 key rates equal independent reference | Existing tests compare DV01 only with the engine generic calculator, or with QuantLib at 1 percent; no key rate has an independent value. Rebuild in Python Decimal (42 digits): 125-name binomial conditioned on a Gaussian factor, 384-node Gauss-Legendre on [-12, 12], ACT/360 accrual, mean default dates, log-linear discounting, symmetric 1 bp zero-rate shocks, parallel and on the standard triangular grid. |
| Reproduce | valuations/rates/future_option_pricing.rs | 144 | American future-delivery Black-76 PV, 201 and 401 steps | QuantLib BinomialVanillaEngine with the lr tree and odd steps, BlackScholesMertonProcess with equal flat risk-free and dividend curves (DF 0.90 at 2 years), 20% volatility, American exercise. Compute PV at 201 and 401 steps. Existing American tests of FutureOptionTerms use zero rates, zero volatility or only a sign; the models golden leisen_reimer_matches_quantlib_for_all_exercise_styles covers the tree with r not equal to q, not this mapping. |
| Reproduce | valuations/rates/future_option_pricing.rs | 174 | American future-delivery cash delta, 201 and 401 steps | QuantLib BinomialVanillaEngine with the lr tree and odd steps, BlackScholesMertonProcess with equal flat risk-free and dividend curves (DF 0.90 at 2 years), 20% volatility, American exercise. Compute the central difference of PV for a futures price shift of 0.01 each way at 201 and 401 steps. Existing American tests of FutureOptionTerms use zero rates, zero volatility or only a sign; the models golden leisen_reimer_matches_quantlib_for_all_exercise_styles covers the tree with r not equal to q, not this mapping. |
| Reproduce | valuations/rates/future_option_pricing.rs | 209, 213 | American terms PV at 401 and 801 steps | QuantLib BinomialVanillaEngine with the lr tree and odd steps, BlackScholesMertonProcess with equal flat risk-free and dividend curves (DF 0.90 at 2 years), 20% volatility, American exercise. Compute PV at 401 (same number as line 144) and 801 steps. Existing American tests of FutureOptionTerms use zero rates, zero volatility or only a sign; the models golden leisen_reimer_matches_quantlib_for_all_exercise_styles covers the tree with r not equal to q, not this mapping. |
| Reproduce | portfolio/portfolio_analytics.rs | 382–387, 392–395 | Carino-linked returns and sector effects over many periods | Existing Brinson link tests use degenerate cases (equal growth giving ln 2, 1e-20 cancellation) or compare two production calls; the grid test checks only compounded returns and the sum. The bench comment names 65-digit decimal products and Carino factors, enough to rewrite in Python decimal. Compute k_t/K and linked sector effects for 3 or 4 unequal periods and 2 sectors with non-zero allocation, selection and interaction. |
| Reproduce | portfolio/portfolio_metrics.rs | 280–281, 286 | per-bond z-spread CS01, native and base currency | Closed form: 100000 \* D \* (exp(-0.0001) - 1) for a one-year zero, D = 0.96 USD and 0.97 EUR, times FX 1.10. One small case at 1e-7. The nearest test, test_cs01_zspread_fallback_uses_settlement_anchored_basis, allows 0.10 on 413.8. |
| Reproduce | portfolio/support/trace.rs | 304, 311 | parallel and key-rate DV01 of bonds and tranche | The tranche part is not covered. Its default-tier test compares the reported buckets with a second production calculator, and the QuantLib tranche golden checks parallel DV01 only, at 1%. The bond parts are covered (fixed_bond_dv01_matches_full_repricing_in_every_bucket, direct_curve_risk_combines_a_deposit_and_fixed_bullet, 1e-6 references). Comment names the method: conditional binomial for 125 names, 256-point Gaussian-factor quadrature, quarterly ACT/360 premium at 5%, expected default timing, triangular +/-1 bp continuous zero shifts. Compute the parallel and key-rate DV01 of one tranche; extend goldens/generators/academic/valuation_tranche_reference.py. |
| Pin | core/canonical_and_contract.rs | 87, 130 | VolatilityClock canonical bytes and content hash | This repository's own wire bytes, so a unit test with an inline hash. The listed test only checks that the clock survives a round trip with an equal hash; no test pins its bytes. Python: json.dumps(sort_keys, compact separators) of the clock object and hashlib SHA-256 with the c1 domain prefix. Nearest existing tests: t3_fa1_fa8_schedule_and_period_plan_canonical_digest_and_contract_limits. |
| Pin | core/canonical_and_contract.rs | 103, 148–149 | canonical size and hash of a market with discount curves | This repository's own wire bytes, so a unit test with an inline hash. The pinned state in the listed tests has no curves; the state with curves is only compared with itself. Python json (compact, sorted) and hashlib SHA-256 with c1 prefix, on a small state with one discount curve and one scalar, would hold the wire form. Nearest existing tests: market_context_state_has_pinned_canonical_bytes_hash_and_order_invariance, t4_market_context_state_contract_limits_and_canonical_sha256_pipeline. |
| Pin | core/context_bump.rs | 93, 109 | curve bump replaces its target and shares all other curves | The listed test sees sharing per store only, and a curve bump rebuilds the curve store. Nothing guards that a curve bump keeps the Arc of each unrelated curve instead of copying it. Nearest existing tests: context_bump_work_matches_frozen_pattern. |
| Pin | core/context_bump.rs | 357 | reverted scratch curve bump restores the original Arc | The listed test holds pointer restoration for a surface only. Behaviour to pin: revert puts the saved curve back rather than an equal rebuilt copy. Nearest existing tests: scratch_surface_bump_restores_original_surface. |
| Pin | core/solver_operations.rs | 202 | analytic-Jacobian LM uses one residual evaluation per trial | The listed test only asserts fewer evaluations than finite differences. Behaviour to pin: residual_evals equals 1 + iterations with a supplied Jacobian. Nearest existing tests: fa6_t1_solvers_brent_and_lm_fd_and_analytical_jacobian. |
| Pin | cashflows/cashflow_hot_paths.rs | 1691 | schedule JSON decodes and re-encodes to identical text | No Rust test in the cashflows crate compares all flows, or the text, after a schedule JSON round trip: test_roundtrip covers only the small specification types, test_json_bridge checks that coupons exist, tier3_json_spec only the row count. No reference file is needed; add it to schema_roundtrip.rs as an identity test. |
| Pin | models/mc_extended.rs | 1544 | Cholesky fractional generator overwrites a used output buffer | The bench passes a buffer filled with 999 and requires the same bits. Every CholeskyFbm test passes a zeroed buffer. One assertion in cholesky_output_dimensions is enough. |
| Pin | models/mc_hot_paths.rs | 160 | LSMC in-the-money and exercise counts by month | Exercise counts for 11 dates replay the engine's own Philox stream (seed 42, streams 0 to 4999), so they are a pin, not an external reference. A test pins mean and standard error of an eight-date put to 1e-12, but none pins exercised_paths. |
| Pin | valuations/bucketed_risk.rs | 846 | 10bp credit shift moves one par quote and keeps the others | Cached and fresh recalibration providers must give the same shocked quotes for one scenario. The move of one quote and the fixed level of the others are tested (credit_spread_history_reuses_the_pricing_boundary_recalibration_provider, par_cds_exact_tenor_node_hits_imm_rolled_pillar); the agreement of the providers is not. |
| Pin | valuations/equity/equity_pricing.rs | 649 | Equity variance swap rejects work above 1,000,000 option evaluations | The core cap function and the FX pricer call are tested. The separate call in equity/src/variance_swap/pricer.rs (about line 444) has no test: remove it and no test fails. Needs one equity test: 101 expiries x 9,901 steps must return the cap error. |
| Pin | valuations/equity/option_pricing.rs | 292 | PV does not depend on the requested Greek menu | An American option PV must not change with the requested Greeks. No test compares them. One assertion on result.value in american_tree_prices_per_greek_menu is enough. |
| Pin | valuations/rates/linear_rates.rs | 272–273 | Fixed unpaid caplet without its fixing errors, naming series and date | No CapFloor test asserts that a fixed unpaid caplet without its fixing is rejected, with the series and date in the error. The shared lookup is tested in core and cashflows, but nothing fails if the cap stops calling it. |
| Pin | valuations/rates/swap_pricing.rs | 723 | Monthly swap without its fixing errors, naming the series | No term IRS test asserts that a swap without its past fixing is rejected, with the series in the error. test_seasoned_compounded_swap_requires_fixings covers only overnight swaps. |
| Pin | portfolio/portfolio_optimization.rs | 415, 456 | duplicate strategy id is rejected | No Rust, Python or WASM test sends a duplicate allocation strategy id; the check is in portfolio/src/allocation/engine.rs. No reference value is needed: add a behaviour test (one more row in allocation_admission_checks_histories_covariance_controls_and_zero_capital). |

### All other controls, by crate

Covered rows name the tests that hold the control. Deleted rows give the reason.

#### core

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| binomial_pmf.rs | 25, 31–32, 35 | PMF range, mode and symmetry at p=0.5 | Delete | Implied by the value table at a tighter tolerance. |
| binomial_pmf.rs | 22–23 | PMF length | Stays | |
| calendar_lookup.rs | 18–19, 44 | 365 dates, all in 2025, flags same length | Stays | |
| canonical_and_contract.rs | 86, 102 | repeated canonicalization gives equal bytes | Covered | `fa8_t1_canonical_bytes_and_content_hash_determinism_and_pins`, `market_context_state_has_pinned_canonical_bytes_hash_and_order_invariance` |
| canonical_and_contract.rs | 89 | clock JSON round trip keeps the reference date | Covered | `fa1_t1_tenor_date_extensions_and_volatility_clock`, `t3_fa1_fa8_schedule_and_period_plan_canonical_digest_and_contract_limits` |
| canonical_and_contract.rs | 171 | byte limit one below the size is rejected | Covered | `limit_exceeded_reports_full_compact_bytes_and_true_max_depth` |
| canonical_and_contract.rs | 269 | Rate parsed from percent, basis point and decimal strings | Covered | `quote_grammar_units_and_rejections`, `fa8_t1_typed_ids_rate_bps_and_credit_rating_ladder` |
| canonical_and_contract.rs | 284, 294, 324, 331 | DayCount wire name and parse | Covered | `daycount_display_roundtrip`, `canonical_parse_normalizes_only_case_and_surrounding_whitespace`, `fa8_t1_wire_codecs_and_enum_display_fromstr_roundtrips` |
| canonical_and_contract.rs | 302, 312 | BusinessDayConvention wire name and parse | Covered | `business_day_convention_display_strings`, `fa8_t1_wire_codecs_and_enum_display_fromstr_roundtrips` |
| canonical_and_contract.rs | 104 | canonical bytes longer than a minimum | Delete | Vacuous: the line before asserts the exact length. |
| canonical_and_contract.rs | 127–129, 146 | content hash has sha256 prefix, length 71 and hex digits | Delete | Implied by the exact hashes; the format is also pinned by content_hash_has_a_stable_versioned_sha256_fixture. |
| canonical_and_contract.rs | 224, 238, 252 | id text and id map lookup return what was put in | Delete | Restates constructor input; string-keyed lookup by typed id is held by fa8_t1_typed_ids_rate_bps_and_credit_rating_ladder. |
| canonical_and_contract.rs | 42, 44, 75, 111–112, 199, 205 | input grid counts and known workload; parsed state has the expected curves, prices and version key | Stays | |
| cashflow_operations.rs | 122, 124 | Money NPV: flat curve, shifted as_of, same-day rows, currency | Covered | `npv_matches_quantlib_cashflows_npv`, `fa4_t1_cashflow_npv_valuation_date_and_flat_df`, `fa4_t1_custom_discounting_zero_unused_queries_and_dispatch`, `record_016_discounts_relative_to_the_valuation_date_factor`, `record_016_same_date_rows_accumulate_without_netting`, `npv_discounts_to_valuation_date_when_base_differs_from_curve_base` |
| cashflow_operations.rs | 136 | npv_amounts on f64 flows | Covered | `npv_matches_quantlib_cashflows_npv`, `fa4_t1_cashflow_npv_valuation_date_and_flat_df`, `fa4_t1_custom_discounting_zero_unused_queries_and_dispatch` |
| cashflow_operations.rs | 146 | shaped curve returns its knot discount factors | Covered | `interval_average_forwards_are_preserved_across_rate_regimes` |
| cashflow_operations.rs | 119–120, 123, 132, 135, 145, 263, 286, 307, 324 | flows non-empty and single currency, as_of precondition, flow counts; NPV and discount factors are finite | Stays | |
| context_bump.rs | 85, 89–90, 222, 236–238, 247–249, 265, 277–279, 283, 291 | identity, axes, dates and conventions survive a bump | Covered | `context_bump_numerical_controls` |
| context_bump.rs | 99 | 1bp parallel bump at all 40 knots | Covered | `context_bump_numerical_controls`, `parallel_bump_magnitude_verification` |
| context_bump.rs | 107, 354 | 1bp parallel bump between pillars, new context and in place | Covered | `fa7_t1_market_context_bump_immutability_and_ordered_composition`, `parallel_bump_magnitude_verification`, `scratch_curve_bump_restores_original_curve` |
| context_bump.rs | 235, 296 | price, surface or series bump shares curves and untouched surface | Covered | `context_bump_work_matches_frozen_pattern` |
| context_bump.rs | 258 | additive and relative vol surface bump, bit for bit | Covered | `context_bump_numerical_controls` |
| context_bump.rs | 271 | spot price times 1.01 is exactly 101 | Covered | `context_bump_numerical_controls` |
| context_bump.rs | 286 | 256-point series times 1.01, bit for bit | Covered | `context_bump_numerical_controls` |
| context_bump.rs | 358 | reverted scratch bump restores discount factors | Covered | `scratch_curve_bump_restores_original_curve`, `fa7_t1_scratch_bump_lifo_hierarchy_and_context_state_serde` |
| context_bump.rs | 390, 394 | conditioned market: base dates and forward discount factor | Covered | `condition_from_handles_forward_settlement_dated_and_backward_rolls`, `fa7_t1_discount_forward_and_parametric_curves`, `conditioned_zero_rate_on_date_uses_source_clock_horizon` |
| context_bump.rs | 504–506 | market state JSON round trip keeps discount factors | Covered | `fa7_t1_scratch_bump_lifo_hierarchy_and_context_state_serde` |
| context_bump.rs | 557–558, 586–587 | hierarchy resolution: match count, depth, path | Covered | `root_resolution_collects_entire_tree`, `resolve_with_tag_filter_includes_descendants_of_matching_parent_even_if_child_differs`, `resolve_emits_unique_targets_in_preorder_with_deepest_matching_ancestor`, `t3_fa7_fa7_hierarchy_tag_resolution_driving_market_context_bumps` |
| context_bump.rs | 95, 241 | unbumped source curve holds its input discount factors | Delete | Source immutability after a bump is held by context_bump_numerical_controls and fa7_t1_market_context_bump_immutability_and_ordered_composition. |
| context_bump.rs | 391 | conditioned curve remembers its source base date | Delete | Restates the source curve date. The accessor value is compared by name nowhere; its effect, dated queries on the source clock, is held by the discount curve test conditioned_zero_rate_on_date_uses_source_clock_horizon. |
| context_bump.rs | 416, 431, 450–451 | lookup returns the inserted curve, surface and price | Delete | Restates inserted input; get_\* accessors are used by nearly every market test. |
| context_bump.rs | 83–84, 91, 98, 220–221, 225–229, 239, 250, 257, 281, 285, 388, 417, 432, 473–476, 498 | context, curve, surface and series counts; bumped values finite; conditioned and restored market keep the curve count; looked-up curve and surface sizes, serialized state counts | Stays | |
| correlation_apply.rs | shared | factor applied to shocks: small triangular, and pivoted | Covered | `triangular_apply_matches_exact_product_reference`, `triangular_flag_reflects_pivot_reality`, `fa6_t1_linalg_cholesky_eigen_factor_nearest_and_shrinkage` |
| correlation_apply.rs | 35 | correlation factor entries, triangular and pivoted | Covered | `the_pivots_do_not_increase_and_the_factor_matches_the_reordered_reference`, `the_pivoted_factor_in_input_order_is_the_correlation_factor_bit_for_bit`, `fa6_t1_linalg_cholesky_eigen_factor_nearest_and_shrinkage` |
| correlation_apply.rs | 41 | triangular factor applied to shocks, n 32 and 64, exact output | Covered | `triangular_apply_matches_exact_product_reference`. The packed kernel for larger factors is gone: `scaled_dot` now sums every row, and it has no path that depends on length. |
| correlation_apply.rs | 56, 74 | triangular case is lower triangular, pivoted case is not | Covered | `equicorrelation_factor_keeps_index_order_and_takes_the_triangular_path`, `triangular_flag_reflects_pivot_reality` |
| correlation_apply.rs | 32–33, 40, 52 | matrix and vector lengths, output finite | Stays | |
| curve_operations.rs | shared | discount factors under five interpolation styles | Covered | `fa6_t1_interpolators_compounding_piecewise_rounding_quadrature`, `fa7_t1_discount_forward_and_parametric_curves`, `interval_average_forwards_are_preserved_across_rate_regimes` |
| curve_operations.rs | shared | zero, forward and dated discount curve queries | Covered | `fa7_t1_discount_forward_and_parametric_curves`, `forward_matches_canonical_formula_across_tenor_grid`, `df_on_date_uses_stored_day_count`, `conditioned_zero_rate_on_date_uses_source_clock_horizon` |
| curve_operations.rs | shared | forward curve rate and rate between dates | Covered | `fa7_t1_discount_forward_and_parametric_curves`, `rate_between_dates_uses_explicit_accrual_and_admits_endpoints` |
| curve_operations.rs | shared | survival and default probabilities, by time and by date | Covered | `fa7_t1_hazard_inflation_price_and_base_correlation_curves`, `intensity_and_survival_pillars_match_independent_credit_controls`, `conditioning_preserves_conditional_survival_and_handles_exact_and_tail_horizons` |
| curve_operations.rs | shared | discount curve under parallel and key-rate bumps | Covered | `parallel_bump_magnitude_verification`, `triangular_key_rate_bump_weight_verification`, `sparse_bucket_shocks_partition_the_parallel_log_discount_shift` |
| curve_operations.rs | shared | Nelson-Siegel and Svensson discount factors and zero rates | Covered | `fa7_t1_discount_forward_and_parametric_curves`, `ns_and_nss_rolls_realize_discount_factors_and_survive_serde`, `conditioned_zero_rate_on_date_uses_source_clock_horizon` |
| curve_operations.rs | shared | price, base correlation and scalar series queries | Covered | `fa7_t1_hazard_inflation_price_and_base_correlation_curves`, `interpolates_forward_price`, `base_correlation_lookup_checks_the_financial_domain_before_flat_tails`, `fa7_t1_vol_surface_and_scalar_time_series_operations` |
| curve_operations.rs | 155 | zero rate at time zero is an error | Covered | `tiny_annual_zero_rate_avoids_subtractive_cancellation` |
| curve_operations.rs | 604 | conditioned Svensson curve is based at the horizon | Covered | `ns_and_nss_rolls_realize_discount_factors_and_survive_serde`, `conditioned_zero_rate_on_date_uses_source_clock_horizon` |
| curve_operations.rs | 79–81, 86, 223–224, 266–268, 294 | curve reports its id, base date, style, recovery and knots | Delete | Restates builder input; serde and builder tests exercise these accessors broadly. |
| curve_operations.rs | 49, 71, 82–83, 98, 225, 245 | curve point counts, results finite | Stays | |
| dates_extended.rs | 32, 423 | year fractions of the extended day counts | Covered | `daycount_matches_quantlib`, `daycount_matches_cited_formulas`, `daycount_matches_isda_30_360_workbook`, `act_act_afb_matches_quantlib_across_leap_and_century_boundaries`, `fa1_t1_daycount_all_14_variants_and_signed_symmetry` |
| dates_extended.rs | 107–108 | joint calendar id is normalized and closes on member holidays | Covered | `business_days_match_quantlib`, `fa1_t1_calendars_warm_2151_joint_and_bdc_adjust`, `joint_id_resolves_to_union_calendar_and_is_interned` |
| dates_extended.rs | 130, 158 | joint 2025 business days and counts | Covered | `business_days_match_quantlib`, `builtin_composite_bitmask_count_matches_scan_across_edge_cases`, `builtin_holiday_tables_match_the_pinned_digest` |
| dates_extended.rs | 209, 238 | adjust under each convention and add_business_days | Covered | `business_days_match_quantlib`, `fa1_t1_calendars_warm_2151_joint_and_bdc_adjust` |
| dates_extended.rs | 490–491, 502, 520 | tenor parse and add with end-of-month and calendar adjustment | Covered | `test_parse_valid_tenors`, `test_add_to_date_end_of_month`, `fa1_t1_tenor_date_extensions_and_volatility_clock` |
| dates_extended.rs | 542, 548, 554, 561, 574, 588, 597, 606 | period parse, actuals cutoff and trailing windows | Covered | `period_calendar_reference_cases`, `fa1_t1_periods_gregorian_fiscal_and_ltm_windows` |
| dates_extended.rs | 645 | volatility clock time to expiry and calendar id normalization | Covered | `t3_fa1_fa7_volatility_clock_and_bus252_joint_calendar_with_discount_curve`, `fa1_t1_tenor_date_extensions_and_volatility_clock` |
| dates_extended.rs | 81 | 2151 count lies in 245..=262 | Delete | Vacuous: the line before asserts the exact count. |
| dates_extended.rs | 230 | result of add_business_days is a business day | Delete | Implied by the exact date asserted next. |
| dates_extended.rs | 31, 48, 128, 560, 573 | values finite, table and plan lengths | Stays | |
| daycount_operations.rs | 17 | year fractions by convention, ISMA coupons and Bus/252 | Covered | `daycount_matches_quantlib`, `fa1_t1_daycount_all_14_variants_and_signed_symmetry`, `actact_isma_supported_frequencies`, `act_act_isma_coupon_period_mid_coupon_accrual` |
| daycount_operations.rs | 16, 87, 113, 143, 215, 218 | finite values, ordered dates and batch lengths | Stays | |
| expr_eval.rs | 26, 28, 30 | expression values: arithmetic, branches, scalar functions, NaN rows | Covered | `fa2_t1_arithmetic_unary_cse_and_signed_zero_literals`, `fa2_t1_diamond_dag_reuse_across_row_counts`, `fa2_t1_comparisons_and_if_then_else_waterfall`, `fa2_t1_all_twelve_scalar_functions_exact_semantics`, `fa2_t1_three_valued_kleene_logic_and_nan_propagation` |
| expr_eval.rs | 395 | one-row evaluation gives 1.25 | Covered | `fa2_t1_diamond_dag_reuse_across_row_counts`, `fa2_t1_comparisons_and_if_then_else_waterfall` |
| expr_eval.rs | 311, 360 | 26 NaN rows in the NaN-column cases | Delete | Implied by the row-by-row NaN comparison in check_rows. |
| expr_eval.rs | 23, 81, 119, 164, 206, 394 | row counts | Stays | |
| fx_matrix.rs | 45–46, 89 | direct, inverse, triangulated and pinned rates, repeat lookup | Covered | `fa3_t1_fx_matrix_routing_precedence_revisions_state_and_bump` |
| fx_matrix.rs | 154 | dated fixing does not answer another date | Covered | `fx_matrix_set_quote_on_overrides_only_the_seeded_date` |
| fx_matrix.rs | 44, 106–108, 145–146 | rate finite and positive, quote-store counts | Stays | |
| interpolation.rs | shared | five interpolation strategies, scalar and batch, flat extrapolation | Covered | `fa6_t1_interpolators_compounding_piecewise_rounding_quadrature`, `flat_extrapolation_at_both_ends`, `interval_average_forwards_are_preserved_across_rate_regimes` |
| interpolation.rs | shared | linear strategy extended to the right of the last knot | Covered | `fa6_t1_interpolators_compounding_piecewise_rounding_quadrature` |
| interpolation.rs | 36, 47 | result finite, table length | Stays | |
| linalg_operations.rs | shared | prepared design: coefficients and residuals for two responses | Covered | `prepared_design_reuses_factorization_across_rescaled_responses`, `centered_fit_preserves_small_differences_at_large_levels` |
| linalg_operations.rs | 63 | Cholesky factor and solve entries, zero upper triangle | Covered | `cholesky_solve_many_agrees_with_one_solve_per_column`, `fa6_t1_linalg_cholesky_eigen_factor_nearest_and_shrinkage`, `the_pivots_do_not_increase_and_the_factor_matches_the_reordered_reference` |
| linalg_operations.rs | 131 | full-rank dense correlation factor, n 8 to 64 | Covered | `the_pivots_do_not_increase_and_the_factor_matches_the_reordered_reference`, `the_pivoted_factor_in_input_order_is_the_correlation_factor_bit_for_bit` |
| linalg_operations.rs | 203–204, 242 | symmetric eigenvalues, eigenvectors and smallest eigenvalue | Covered | `fa6_t1_linalg_cholesky_eigen_factor_nearest_and_shrinkage`, `t4_multi_asset_risk_matrix_repair_shrinkage_and_shock_generation` |
| linalg_operations.rs | 282 | Ledoit-Wolf intensity and shrunk covariance | Covered | `t4_multi_asset_risk_matrix_repair_shrinkage_and_shock_generation`, `t3_fa6_fa5_ledoit_wolf_plus_cholesky_psd_factor_roundtrip` |
| linalg_operations.rs | 310–311, 323–324, 334, 351–352 | quadratic form variance and exact shares | Covered | `scaled_quadratic_form_preserves_effective_scores_and_exact_signed_shares`, `symmetric_quadratic_form_preserves_cancellation_extreme_scales_and_zeros`, `scaled_quadratic_form_retains_low_terms_and_rejects_unsafe_shifts` |
| linalg_operations.rs | 358 | quadratic form rejects an unsafe exponent spread | Covered | `scaled_quadratic_form_retains_low_terms_and_rejects_unsafe_shifts` |
| linalg_operations.rs | 276 | shrinkage intensity strictly between 0 and 1 | Delete | Implied by the value asserted at 282. |
| linalg_operations.rs | 41, 60, 189–190, 196, 232, 238, 273, 275 | matrix lengths and defective-input preconditions | Stays | |
| money_operations.rs | 25–26, 37–38, 50, 61, 73–74, 86 | Money built from f64, model value and decimal string | Covered | `decimal_admission_matches_exact_reference`, `fa3_t1_decimal_parse_and_f64_boundary_exactness`, `money_amount_view_is_correctly_rounded` |
| money_operations.rs | 102–103, 110–111, 117, 123 | parse_decimal and f64_to_decimal, value and scale | Covered | `decimal_admission_matches_exact_reference`, `fa3_t1_decimal_parse_and_f64_boundary_exactness` |
| money_operations.rs | 141, 144 | Decimal amount to nearest f64, scales 0 to 18 | Covered | `money_amount_view_is_correctly_rounded`, `fa3_t1_money_amount_single_rounding_across_scales` |
| money_operations.rs | 164, 173, 182, 190, 204, 226 | add, subtract, multiply, divide and exact sum | Covered | `money_sums_and_differences_follow_decision_d7`, `money_decimal_scalars_round_once_half_even`, `fa3_t1_money_checked_arithmetic_rounding_formatting_and_config`, `checked_sum_is_exact_while_the_total_fits` |
| money_operations.rs | 279 | round_to_scale, half-even and half-away | Covered | `money_rounding_matches_decimal_quantize`, `fa3_t1_money_checked_arithmetic_rounding_formatting_and_config` |
| money_operations.rs | 302, 318 | converted money carries the target currency | Covered | `money_conversion_at_resolved_rate`, `fa3_t1_money_checked_arithmetic_rounding_formatting_and_config` |
| money_operations.rs | 303, 319 | convert_at_rate with Decimal and f64 rate | Covered | `convert_at_rate_preserves_decimal_amount_precision`, `money_conversion_at_resolved_rate`, `fa3_t1_money_checked_arithmetic_rounding_formatting_and_config` |
| money_operations.rs | 339, 349, 357, 366 | formatted text: default, grouped, Display | Covered | `fa3_t1_money_checked_arithmetic_rounding_formatting_and_config` |
| money_operations.rs | 387 | currency parsed from code, any case | Covered | `fa3_t1_currency_parsing_ordering_and_metadata` |
| money_operations.rs | 24, 36, 49, 60, 72, 85, 163, 172, 181, 189, 203, 225, 278 | constructed, added, scaled or rounded money keeps its currency | Delete | Restates the operand currency; the arithmetic, currency-mismatch and formatting tests exercise it broadly, and `a_model_value_rounds_to_decimal_scale_and_keeps_its_currency` covers the model-value constructor. |
| money_operations.rs | 422 | BTreeMap keyed by currency returns inserted rates | Delete | Tests the standard map with the bench input; currency ordering is held by fa3_t1_currency_parsing_ordering_and_metadata. |
| quadrature.rs | shared | Gauss-Hermite nodes and weights, lognormal moment | Covered | `gauss_hermite_rules_match_numpy`, `gauss_hermite_supported_orders_match_standard_normal_moments`, `gauss_hermite_ten_point_integrates_a_kink`, `fa6_t1_interpolators_compounding_piecewise_rounding_quadrature` |
| quadrature.rs | shared | composite and adaptive Gauss-Legendre integrals | Covered | `gauss_legendre_rules_share_orientation_and_zero_width_semantics`, `gauss_legendre_adaptive_counts_work_and_reuses_child_estimates`, `fa6_t1_interpolators_compounding_piecewise_rounding_quadrature` |
| quadrature.rs | shared | adaptive Simpson integrals, scalar and paired | Covered | `adaptive_simpson_pair_shares_callback_work_and_preserves_node_order`, `adaptive_simpson_pair_refines_distinct_localized_components`, `fa6_t1_interpolators_compounding_piecewise_rounding_quadrature` |
| quadrature.rs | 201, 241, 287, 322, 365, 403 | adaptive rules actually refine (evaluation count floors) | Covered | `gauss_legendre_adaptive_counts_work_and_reuses_child_estimates`, `adaptive_simpson_pair_shares_callback_work_and_preserves_node_order` |
| quadrature.rs | 115, 117 | grid nodes inside the interval and increasing, weights positive | Delete | Implied by the node table. |
| quadrature.rs | 26, 49–50, 52, 111, 113 | node counts, value finite | Stays | |
| rate_conversions.rs | shared | factor from rate, rate from factor, z-spread factor | Covered | `fa6_t1_interpolators_compounding_piecewise_rounding_quadrature`, `t3_fa6_fa6_brent_solver_plus_compounding_and_z_spread_inversion` |
| rate_conversions.rs | 19 | convert_rate between conventions, single and batch | Covered | `fa6_t1_interpolators_compounding_piecewise_rounding_quadrature`, `test_convert_rate_roundtrip_cross_convention`, `test_all_conventions_agree_on_df` |
| rate_conversions.rs | 533, 565 | factors in (0, 1] and below the base factor | Delete | Implied by the values asserted next. |
| rate_conversions.rs | 18, 284–285, 288, 323–324, 327 | rates finite, batch lengths | Stays | |
| schedule_generation.rs | 32–33 | schedule accrual and payment dates across frequencies, stubs, adjustments | Covered | `test_schedule_quantlib_parity`, `test_schedule_record_rules`, `fa1_t1_schedule_stubs_grids_and_payment_fixing_lags`, `imm_schedule_on_cycle_endpoints_have_no_stubs` |
| schedule_generation.rs | 44 | no fixing dates when no lag is requested | Delete | The builder was given no fixing lag; fixing dates with a lag are held by fa1_t1_schedule_stubs_grids_and_payment_fixing_lags. |
| schedule_generation.rs | 38 | schedule dates strictly increase | Delete | Implied by the exact dates. |
| schedule_generation.rs | 317, 324 | iterating a schedule yields its dates, count and checksum | Delete | The iterator returns the stored dates already asserted; the checksum restates the same table. |
| schedule_generation.rs | 34, 264 | one payment date per period; adjusted payment fixture differs from the unadjusted dates | Stays | |
| sobol.rs | 56 | Sobol normals, plain and scrambled with seed 42 | Covered | `low_digits_are_permuted_as_in_the_reference_hash`, `full_width_normals_and_digit_permutations_match_independent_points`, `incremental_state_matches_from_scratch_definition`, `sobol_direction_numbers_match_joe_kuo_table` |
| sobol.rs | 61 | batch fill equals point-by-point fill, bit for bit | Covered | `full_width_normals_and_digit_permutations_match_independent_points`, `batched_fill_matches_consecutive_points` |
| sobol.rs | 38, 44, 60 | known seed, 1024 reference rows, values finite | Stays | |
| solver_operations.rs | 170 | XIRR, periodic IRR and Brent roots | Covered | `periodic_irr_matches_high_precision_roots`, `xirr_matches_high_precision_roots`, `fa4_t1_xirr_standard_leap_year_and_multi_flow_schedule`, `fa4_t1_irr_investment_borrowing_and_zero_period_preservation`, `fa6_t1_solvers_brent_and_lm_fd_and_analytical_jacobian`, `test_brent_solver` |
| solver_operations.rs | 184, 187, 193–194, 394, 425–426, 432 | LM termination reason, iteration and Jacobian counts, final damping | Covered | `test_lm_stats_reports_convergence_reason`, `test_lm_stats_reports_max_iterations_and_validates_config`, `test_lm_core_numerics_06_boundary_cases` |
| solver_operations.rs | 196, 427 | residual evaluations of a finite-difference LM step | Covered | `test_lm_core_numerics_06_boundary_cases` |
| solver_operations.rs | 208 | reported final residual norm belongs to the returned parameters | Covered | `test_jacobian_system_nonzero_residual_minimum` |
| solver_operations.rs | 286 | XIRR independent of flow order | Covered | `fa4_t1_xirr_unsorted_and_same_date_netting_bit_exactness` |
| solver_operations.rs | 387, 398, 467, 513 | converged LM residual below tolerance | Covered | `t4_lm_explicit_jacobian_and_numerical_derivatives`, `t4_lm_nonlinear_parametric_discount_curve_calibration` |
| solver_operations.rs | 389, 469, 515 | LM parameters of 4, 15 and 50 parameter nonlinear systems | Covered | `t4_lm_nonlinear_parametric_discount_curve_calibration`, `t4_lm_explicit_jacobian_and_numerical_derivatives` |
| solver_operations.rs | 138 | analytic Jacobian matches complex-step table | Delete | Tests a Jacobian written in the bench itself, not engine code. |
| solver_operations.rs | 306, 323 | residual at the Brent root is small | Delete | Implied by the root value. |
| solver_operations.rs | 428 | one-step rank-one fit is not converged | Delete | Follows from the MaxIterations reason asserted for the same solve. |
| solver_operations.rs | 35, 39, 44, 66, 99–100, 116–117, 136, 169, 182–183, 185–186, 207, 232, 242, 252, 311, 347, 353, 436 | system shapes, diagonal dominance, flow counts, permuted order; roots, parameters and diagnostics are finite | Stays | |
| special_functions.rs | shared | erf, ln_gamma and Student t CDF values | Covered | `test_erf`, `fa6_t1_binomial_pmf_special_functions_and_distributions`, `ln_gamma_matches_high_precision_references`, `test_student_t_cdf` |
| special_functions.rs | shared | piecewise-constant weighted integral | Covered | `one_segment_matches_its_antiderivative_over_a_long_period`, `piecewise_constant_integrates_exp_weight_across_knots`, `weighted_variance_retains_accuracy_near_zero_mean_reversion`, `fa6_t1_binomial_pmf_special_functions_and_distributions` |
| special_functions.rs | 20 | normal CDF, PDF, log CDF and inverse, scalar and batch | Covered | `fa6_t1_binomial_pmf_special_functions_and_distributions`, `erf_inv_erfc_inv_and_norm_inv_hit_double_precision`, `logarithmic_normal_cdf_preserves_underflowed_tails`, `norm_cdf_is_monotonic_and_smooth_across_former_statrs_knots` |
| special_functions.rs | 41, 151 | unchecked normal CDF equals the checked one by bits | Covered | `fa6_t1_binomial_pmf_special_functions_and_distributions` |
| special_functions.rs | 274 | Student t 97.5% quantile | Covered | `test_student_t_roundtrip`, `fa6_t1_binomial_pmf_special_functions_and_distributions` |
| special_functions.rs | 299 | chi-squared quantiles | Covered | `test_chi_squared_quantile_roundtrip`, `chi_squared_quantile_verifies_relative_upper_tail_accuracy`, `fa6_t1_binomial_pmf_special_functions_and_distributions` |
| special_functions.rs | 345 | Poisson inverse CDF | Covered | `quantiles_for_central_and_upper_probabilities`, `quantile_matches_independent_counts_across_intensities`, `fa6_t1_binomial_pmf_special_functions_and_distributions` |
| special_functions.rs | 128, 130, 171, 194 | normal CDF, PDF and quantile ranges and monotonicity | Delete | Implied by the value tables. |
| special_functions.rs | 216, 265 | erf range, Student tail fatter than normal | Delete | Implied by the values asserted beside them. |
| special_functions.rs | 19, 117, 192 | values finite, table length | Stays | |
| stats_operations.rs | shared | online mean, variance and covariance, and merge | Covered | `fa5_t1_online_stats_and_covariance_merge_parity` |
| stats_operations.rs | shared | log returns and realized variance, five estimators | Covered | `log_returns_matches_ln_ratio_for_positive_prices`, `test_realized_variance_golden`, `fa5_t1_realized_variance_all_five_methods_and_ols` |
| stats_operations.rs | shared | OLS coefficients, residuals, R squared | Covered | `fits_match_exact_rational_solve`, `rescaled_predictor_matches_six_r_lm_fits`, `fa5_t1_realized_variance_all_five_methods_and_ols` |
| stats_operations.rs | shared | excess risk ratio: ordinary, cancelling, subnormal | Covered | `log_ratios_growth_and_excess_risk_match_reference_values` |
| stats_operations.rs | shared | median and MAD score: ordinary, adjacent, extreme | Covered | `prepared_mad_preserves_exact_midpoint_and_final_range_checks`, `scaled_median_mad_and_quantile_bounds_cover_ties_and_extremes` |
| stats_operations.rs | 22, 80 | Neumaier and Kahan sums, accumulator equals function | Covered | `fa5_t1_compensated_summation_cancellation_and_streaming`, `test_neumaier_accumulator_matches_function` |
| stats_operations.rs | 155–156 | mean_var equals mean and variance by bits | Covered | `fa5_t1_batch_moments_cov_corr_shift_and_high_corr` |
| stats_operations.rs | 235, 253 | mean, variance, skewness, kurtosis, covariance and correlation | Covered | `fa5_t1_batch_moments_cov_corr_shift_and_high_corr`, `t4_qmc_32d_correlation_and_scenario_statistics` |
| stats_operations.rs | 384 | quantile, sorted quantile, median and expected shortfall | Covered | `fa5_t1_quantiles_median_and_tail_means_exact_r7`, `t4_qmc_32d_correlation_and_scenario_statistics` |
| stats_operations.rs | 642–645 | centering origin, exponent, mean and scaled coordinate | Covered | `centering_extrema_preserve_coordinates_and_first_anchor_estimators`, `center_scale_handles_large_offsets_extremes_subnormals_and_constants` |
| stats_operations.rs | 746, 752 | scaled sum and dot survive cancellation | Covered | `scaled_sum_dot_and_norms_preserve_cancellation_and_extremes`, `exact_products_survive_cancellation_in_a_dot_product` |
| stats_operations.rs | 143, 169, 183, 194, 221, 386, 403, 427, 520, 565 | sign and size bounds on moments, quantiles, variance, R squared | Delete | Each is implied by a fixed value asserted next to it. |
| stats_operations.rs | 21, 278, 317, 457, 459, 462, 506, 559–560, 562–564, 576–577, 641, 692 | values finite, counts and lengths | Stays | |

#### curve_fit

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| curve_fit_fit.rs | shared | weighted MAD scale after five-step burn-in | Covered | `a_huber_fit_equals_the_reference_loop_and_an_independent_minimizer`, `a_joint_huber_fit_keeps_one_scale_per_cohort_as_the_reference_loop_does`, `scale_freezes_at_the_requested_burn_in` |
| curve_fit_fit.rs | shared | published curve value at x=7.3, base and JPY level | Covered | `a_published_curve_is_served_as_an_independent_interpolation_serves_it` |
| curve_fit_fit.rs | 255 | first and last fitted values of pooled, cohort and Huber fits | Covered | `a_penalized_weighted_fit_equals_mgcv`, `a_huber_fit_equals_the_reference_loop_and_an_independent_minimizer`, `frozen_huber_fit_matches_independent_solution`, `a_categorical_fit_equals_a_direct_constrained_solve`, `a_joint_fit_with_a_shared_effect_equals_a_direct_constrained_solve`, `a_joint_huber_fit_keeps_one_scale_per_cohort_as_the_reference_loop_does` |
| curve_fit_fit.rs | 283, 291 | ordered-cohort slacks and first binding flag | Covered | `cohorts_held_in_order_equal_an_independent_quadratic_program`, `a_curve_held_rising_capped_and_pinned_equals_an_independent_quadratic_program` |
| curve_fit_fit.rs | 296–297, 317 | unordered or pooled fixture has no order or JPY entry | Delete | 296 and 317 check the reference file against the case name; 297 says a spec with no constraint reports none, which `a_penalized_weighted_fit_equals_mgcv` now asserts. |
| curve_fit_fit.rs | 263, 265, 277–278, 280–281, 420, 504 | cohort, constraint and prediction counts; every cohort converged, every constraint enforced | Stays | |

#### cashflows

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| cashflow_hot_paths.rs | shared | repayment life, uniform and fractional repayments | Covered | `tier1_repayment_life_uniform_amortizing_ladder`, `tier1_repayment_life_order_invariance_and_duplicate_dates`, `tier4_scenario1_30y_monthly_level_payment_mortgage_wal_and_midlife_normalize` |
| cashflow_hot_paths.rs | shared | linear, weighted, linear-between and custom principal amounts | Covered | `tier1_builder_amortization_all_variants_conservation`, `weighted_schedule_seasonal_with_balloon_and_prepayment_orders`, `linear_between_repays_in_equal_installments_by_end`, `tier4_scenario5_multi_currency_4ccy_portfolio_ladder_and_aggregation` |
| cashflow_hot_paths.rs | shared | step-up and margin-step rates, fixed-to-float row counts | Covered | `tier1_builder_floating_margin_steps_step_up_and_windows`, `step_up_uses_contractual_start_under_both_adjustment_directions`, `float_margin_steps_apply_base_spread_until_first_step`, `fixed_to_float_window_has_fresh_front_stub_at_switch`, `tier1_rate_helpers_calculate_and_project_conventions` |
| cashflow_hot_paths.rs | shared | capitalized interest and redemption of a PIK program | Covered | `tier1_builder_floating_margin_steps_step_up_and_windows`, `tier1_builder_fixed_cash_pik_split_exact_conservation`, `tier4_scenario5_multi_currency_4ccy_portfolio_ladder_and_aggregation` |
| cashflow_hot_paths.rs | 115, 118, 123, 125 | period totals, single currency, empty period absent | Covered | `tier1_aggregate_by_period_multi_currency_and_half_open_boundaries`, `nominal_aggregation_preserves_exact_decimal_cents` |
| cashflow_hot_paths.rs | 164–165, 171, 178–179 | period totals by currency, sorted and shuffled, exact decimals | Covered | `tier1_aggregate_by_period_multi_currency_and_half_open_boundaries`, `tier1_aggregate_by_period_unsorted_matches_sorted_and_preserves_plan_order`, `tier4_scenario5_multi_currency_4ccy_portfolio_ladder_and_aggregation` |
| cashflow_hot_paths.rs | 201 | cash total of 120 flows | Covered | `tier1_cash_total_exact_decimal_and_empty`, `nominal_aggregation_preserves_exact_decimal_cents` |
| cashflow_hot_paths.rs | 225 | dated flows repeat schedule dates and amounts | Covered | `tier1_schedule_from_flows_validate_coupons_dates_and_dated_flows`, `settlements_match_schedule_contents` |
| cashflow_hot_paths.rs | 231 | NPV of semiannual coupons on a log-linear curve | Covered | `npv_matches_quantlib_cashflows_npv` |
| cashflow_hot_paths.rs | 270–272, 276, 280, 282 | merge of 20 schedules: dates, calendars, principal rows | Covered | `tier1_merge_requires_identical_terms_and_no_principal_account`, `tier5_gap09_merge_k_way_loser_tree_non_pow2_collisions_and_overnight_flatten` |
| cashflow_hot_paths.rs | 343–344, 350–351, 355, 359–360, 362 | heterogeneous merge: order, metadata, rows per currency | Covered | `tier1_merge_requires_identical_terms_and_no_principal_account`, `tier4_scenario5_multi_currency_4ccy_portfolio_ladder_and_aggregation` |
| cashflow_hot_paths.rs | 544–545 | dated cash of a PIK split loan | Covered | `tier1_builder_floating_margin_steps_step_up_and_windows`, `tier1_builder_fixed_cash_pik_split_exact_conservation`, `tier4_scenario5_multi_currency_4ccy_portfolio_ladder_and_aggregation` |
| cashflow_hot_paths.rs | 578 | outstanding balances at query dates and by flow | Covered | `tier1_schedule_balance_views_outstanding_by_date_at_dates`, `tier4_scenario1_30y_monthly_level_payment_mortgage_wal_and_midlife_normalize` |
| cashflow_hot_paths.rs | 647–648, 663 | mid-life normalization: dates, notional, pending flow | Covered | `tier3_float_margin_steps_pik_split_complete_schedule_and_table_roundtrip`, `tier4_scenario1_30y_monthly_level_payment_mortgage_wal_and_midlife_normalize` |
| cashflow_hot_paths.rs | 722, 785 | shuffled flows rebuild the canonical order | Covered | `tier5_gap06_canonical_sort_large_cycle_permutation_bce_and_level4_to_10_ties`, `from_flows_sorts_by_date_then_kind_rank`, `from_rows_round_trips_schedule_flows_in_canonical_order` |
| cashflow_hot_paths.rs | 841–842, 846–847 | IMM short front grid | Covered | `tier1_builder_periods_and_day_counts_act_act_isma_and_bus252`, `imm_roll_rule_honours_the_leg_frequency_and_stub`, `test_schedule_quantlib_parity` |
| cashflow_hot_paths.rs | 876–877, 881–882 | IMM long front grid | Covered | `imm_roll_rule_merges_a_long_front_stub`, `imm_schedule_long_stubs_merge_into_the_adjacent_regular_period`, `test_schedule_quantlib_parity` |
| cashflow_hot_paths.rs | 912, 916–917 | month-end short back stub | Covered | `test_eom_with_stub_conventions`, `tier2_periods_icma_grid_limit_and_degenerate_inputs`, `short_back_icma_uses_forward_quasi_coupon` |
| cashflow_hot_paths.rs | 943, 947–948 | month-end long back stub | Covered | `tier2_periods_icma_grid_limit_and_degenerate_inputs`, `test_schedule_quantlib_parity`, `long_front_and_back_icma_stubs_decompose_across_nominal_periods` |
| cashflow_hot_paths.rs | 1059 | periodic 25 bp ACT/360 fee amounts | Covered | `tier1_builder_fees_fixed_periodic_integrated_undrawn_and_tiers`, `tier4_scenario2_10y_project_finance_sculpted_floating_loan_and_table` |
| cashflow_hot_paths.rs | 1440–1441, 1445–1447 | delayed draw loan: draw, prepayment, coupon and fee row counts | Covered | `prepayment_order_applies_identically_before_on_and_after_issue`, `tier3_ddtl_prepayment_orders_with_level_payment_weighted_and_undrawn_fees`, `weighted_schedule_seasonal_with_balloon_and_prepayment_orders` |
| cashflow_hot_paths.rs | 1716–1717, 1724 | dated-flow JSON rows equal schedule cash flows | Covered | `settlements_omit_non_cash_state_and_match_json`, `tier1_json_bridge_all_coupon_leg_variants_payment_program_and_dated_flow_json`, `tier3_json_spec_fixed_to_float_split_prepayment_and_table_lifecycle` |
| cashflow_hot_paths.rs | 1780, 1793 | ex-coupon window and accrued sign and amount | Covered | `ex_date_trades_ex_coupon_and_prior_day_retains_coupon`, `tier1_accrual_ex_coupon_calendar_and_business_day_windows`, `ccm_accrual_ex_coupon_segments_and_record_equality`, `ex_coupon_negative_ai_linear_value` |
| cashflow_hot_paths.rs | 130–131 | bench input dates and currency | Delete | Restates how the bench built its input. |
| cashflow_hot_paths.rs | 108–109, 159–161, 168, 223, 327, 441, 443–446, 488, 537, 539, 542, 572, 576, 602–603, 637, 653, 699, 703, 761, 765, 840, 875, 910, 941, 1013, 1019, 1049, 1055, 1099, 1168–1169, 1211–1212, 1281–1282, 1505, 1572, 1628, 1714, 1722 | aggregation input sizes and bucket count; dated flow count for NPV; heterogeneous merge input inventory; repayment life input checks; lifecycle row counts and query order; period counts; structured coupon, principal, fee and fixing counts; dated-flow JSON row counts | Stays | |
| cashflow_scaling.rs | shared | level payment interest and principal by month | Covered | `tier4_scenario1_30y_monthly_level_payment_mortgage_wal_and_midlife_normalize`, `level_payment_fixed_30_360_matches_closed_form_annuity`, `level_payment_act360_and_balloon_amortization_periods_exact` |
| cashflow_scaling.rs | shared | table outstanding column ends at zero | Covered | `to_table_with_outstanding_appends_replayed_balances`, `tier1_schedule_table_roundtrip_to_table_and_from_rows` |
| cashflow_scaling.rs | 54, 60, 67–70 | amortizing monthly loan: dates and declining interest | Covered | `tier4_scenario1_30y_monthly_level_payment_mortgage_wal_and_midlife_normalize`, `tier4_scenario5_multi_currency_4ccy_portfolio_ladder_and_aggregation`, `ccm_accrual_monthly_matrix_matches_independent_elapsed_days` |
| cashflow_scaling.rs | 363–364 | floating level payment recast: repayment every period, no PIK | Covered | `tier2_builder_level_payment_floating_neg_amort_and_cap_zero_boundaries`, `level_payment_floating_reset_policies_cover_recast_cap_zero_and_neg_amort`, `tier3_level_payment_with_floating_term_and_overnight_resets` |
| cashflow_scaling.rs | 438–439, 448 | negative amortization: PIK rows, balloon range | Covered | `tier2_builder_level_payment_floating_neg_amort_and_cap_zero_boundaries`, `level_payment_floating_reset_policies_cover_recast_cap_zero_and_neg_amort` |
| cashflow_scaling.rs | 526 | ACT/365F, 30/360 and ACT/ACT ICMA monthly coupons | Covered | `ccm_accrual_monthly_matrix_matches_independent_elapsed_days`, `tier4_scenario1_30y_monthly_level_payment_mortgage_wal_and_midlife_normalize`, `long_front_and_back_icma_stubs_decompose_across_nominal_periods`, `icma_eom_requires_a_month_end_reference_anchor` |
| cashflow_scaling.rs | 677 | accrued interest, direct and indexed, by exercise date | Covered | `ccm_accrual_monthly_matrix_matches_independent_elapsed_days`, `tier1_accrual_act_act_isma_long_stubs_and_act365l` |
| cashflow_scaling.rs | 835–836 | cash total of scaled ladders, exact decimals | Covered | `tier1_cash_total_exact_decimal_and_empty`, `nominal_aggregation_preserves_exact_decimal_cents` |
| cashflow_scaling.rs | 961 | table rows rebuild the same flows | Covered | `from_rows_round_trips_schedule_flows_in_canonical_order`, `tier1_schedule_table_roundtrip_to_table_and_from_rows` |
| cashflow_scaling.rs | 52–53, 59, 133, 291–293, 297, 352, 427, 520–521, 524, 607–608, 612, 614, 714–715, 719, 721, 855, 881, 884–887, 905, 910–911, 915, 918, 934, 953 | sizes, preconditions, reference lengths, probe dates, table shape | Stays | |
| cashflow_workflows.rs | shared | prepayment SMM: constant, PSA, CMBS lockout, ABS, vector | Covered | `tier1_prepayment_all_five_variants`, `psa_matches_industry_standard_ramp`, `psa_multiplier_scales_correctly`, `lockout_boundary_months`, `monthly_credit_anchors` |
| cashflow_workflows.rs | shared | default MDR: constant, SDA, vector | Covered | `tier1_default_rate_based_constant_sda_vector`, `sda_matches_industry_standard_curve`, `sda_multiplier_scales_correctly`, `vector_curves_hold_the_last_value` |
| cashflow_workflows.rs | shared | default MDR from cumulative loss and timing curves, with survival | Covered | `tier1_default_target_based_cumulative_loss_and_timing`, `cumulative_loss_curve_reproduces_its_defaults_without_amortization`, `cumulative_loss_mdr_scales_with_the_surviving_balance`, `tier2_default_timing_bigrational_extreme_scales_and_underflow` |
| cashflow_workflows.rs | shared | recovery rates and annual to monthly conversion | Covered | `tier1_recovery_flat_and_severity_vector_hold_last`, `tier1_credit_rate_conversions_and_constants`, `monthly_credit_anchors`, `tier4_scenario6_360_month_mbs_abs_pool_credit_sweep_and_wal` |
| cashflow_workflows.rs | 351, 353, 371, 373, 424, 429, 431, 469, 501, 539 | sculpting against DSCR: binding constraint, coverage, zero balance | Covered | `constant_and_stepped_dscr_reproduce_exact_target_coverage_in_cashflow_builder`, `floating_rate_and_aggregate_by_period_sculpting_exact`, `tier1_sculpt_fixed_constant_and_stepped_dscr_closed_form_match`, `tier1_sculpt_aggregate_by_period_monthly_cfads_into_quarterly_debt`, `tier4_scenario2_10y_project_finance_sculpted_floating_loan_and_table` |
| cashflow_workflows.rs | 574, 576–577, 580, 603, 605–606, 609 | sculpting under debt cap and minimum LLCR | Covered | `max_debt_and_llcr_caps_apply_uniform_dscr_uplift_with_balloon_and_grace`, `a_debt_cap_pays_down_to_the_balloon_at_the_best_even_coverage`, `tier4_scenario2_10y_project_finance_sculpted_floating_loan_and_table` |
| cashflow_workflows.rs | 629–631 | sculpting table column names | Covered | `tier4_scenario2_10y_project_finance_sculpted_floating_loan_and_table` |
| cashflow_workflows.rs | 680–681, 689–690, 747, 764, 797, 817 | fixing roll: values, counts, cutoff, source market unchanged | Covered | `tier1_materialize_fixings_realizes_crossed_overnight_and_term_schedules`, `tier1_roll_rejects_unpublished_history_without_revising_it`, `tier1_multi_schedule_roll_deduplicates_consistent_fixings_and_merges_with_history`, `tier1_publication_phase_roll_pre_vs_post_release`, `production_roll_keeps_existing_fixing_values_and_series_metadata`, `tier4_scenario3_20y_usny_quarterly_frn_sofr_overnight_and_fixing_roll` |
| cashflow_workflows.rs | 698–699 | fixing roll keeps currency and interpolation | Covered | `tier1_roll_fixings_direct_slice_and_series_metadata_preservation`, `production_roll_keeps_existing_fixing_values_and_series_metadata` |
| cashflow_workflows.rs | 902–904, 906, 921–922 | overnight observation dates, weights, shift and lockout | Covered | `ccm_history_lookback_shift_cutoff_and_average`, `observation_shift_reproduces_the_arrc_holiday_example`, `lockout_freezes_only_from_the_contractual_cutoff`, `lookback_moves_observations_and_keeps_accrual_weights`, `tier1_overnight_all_four_methods_incremental_matches_oneshot` |
| cashflow_workflows.rs | 971, 976–977 | replayed projected and bounded rates and weight days | Covered | `tier1_overnight_all_four_methods_incremental_matches_oneshot`, `daily_and_period_index_bounds_apply_at_different_levels` |
| cashflow_workflows.rs | 1028 | checkpointed replay equals one-shot replay | Covered | `tier1_overnight_all_four_methods_incremental_matches_oneshot`, `tier2_proptest_overnight_incremental_equals_oneshot_and_monotone_bounds`, `replay_to_a_date_matches_a_period_ending_on_that_date` |
| cashflow_workflows.rs | 1090, 1099, 1101 | registered SOFR schedule: series, payment lag, rate range | Covered | `tier4_scenario3_20y_usny_quarterly_frn_sofr_overnight_and_fixing_roll` |
| cashflow_workflows.rs | 1186, 1195, 1197 | registered EURIBOR schedule: series, reset, rate range | Covered | `euribor_fixing_before_curve_origin_projects_its_spot_quarter_not_the_coupon_stub`, `tier1_registered_term_indices_joint_calendars_and_eom_roll` |
| cashflow_workflows.rs | 1240, 1252–1253, 1258 | reset, value and publication date lookups | Covered | `tier1_registered_term_indices_joint_calendars_and_eom_roll`, `tier1_registered_overnight_indices_publication_lags_and_aliases` |
| cashflow_workflows.rs | 1409 | compiled floating coupon: accrued, settlement and cash split | Covered | `tier1_compiled_floating_coupon_term_and_overnight_lifecycle`, `tier2_proptest_overnight_incremental_equals_oneshot_and_monotone_bounds` |
| cashflow_workflows.rs | 1817, 1821, 1828 | fee tier lookup | Covered | `tier1_builder_fees_fixed_periodic_integrated_undrawn_and_tiers` |
| cashflow_workflows.rs | 350, 370, 423, 468, 500, 537, 627–628, 663, 735–736, 974–975, 1087–1089, 1177–1179, 1185, 1467, 1472, 1627, 1652, 1677–1678, 1707–1708, 1826 | sculpting and table counts; fixing portfolio size, coupon count and projected fixing count; replayed rates are finite; registered index schedule counts and currency; credit input and output lengths | Stays | |
| support/checks.rs | 12 | helper: value within tolerance | Covered | `ccm_accrual_monthly_matrix_matches_independent_elapsed_days`, `tier4_scenario1_30y_monthly_level_payment_mortgage_wal_and_midlife_normalize`, `tier4_scenario2_10y_project_finance_sculpted_floating_loan_and_table`, `tier4_scenario3_20y_usny_quarterly_frn_sofr_overnight_and_fixing_roll`, `tier4_scenario5_multi_currency_4ccy_portfolio_ladder_and_aggregation` |
| support/checks.rs | 21, 28 | flows in date order and one currency | Covered | `from_flows_sorts_by_date_then_kind_rank`, `tier5_gap06_canonical_sort_large_cycle_permutation_bce_and_level4_to_10_ties` |
| support/checks.rs | 61, 66–67, 71, 81, 102–104 | fixed coupons: kind, accrual dates, payment date, maturity, amounts | Covered | `ccm_accrual_monthly_matrix_matches_independent_elapsed_days`, `explicit_periods_match_generated_periods_across_adjustments_and_lags`, `payment_lag_applies_after_business_day_adjustment`, `swap_accrual_boundaries_follow_the_business_day_roll` |
| support/checks.rs | 90–91, 94 | principal: funding at issue and redemption at the last coupon | Covered | `ccm_history_axes_preserve_complete_economics`, `tier4_scenario3_20y_usny_quarterly_frn_sofr_overnight_and_fixing_roll` |
| support/checks.rs | 139–140, 144, 146, 148–149, 153, 155–156, 160–161 | floating coupons: fixings, reset and accrual dates, rates, cash | Covered | `ccm_history_axes_preserve_complete_economics`, `ccm_history_lookback_shift_cutoff_and_average`, `tier4_scenario3_20y_usny_quarterly_frn_sofr_overnight_and_fixing_roll`, `tier1_registered_term_indices_joint_calendars_and_eom_roll` |
| support/checks.rs | 177, 182–184 | outstanding balance path of level repayments | Covered | `tier1_schedule_balance_views_outstanding_by_date_at_dates`, `tier4_scenario1_30y_monthly_level_payment_mortgage_wal_and_midlife_normalize` |
| support/checks.rs | 195, 197 | calendar-year ladder years and totals | Covered | `tier1_calendar_year_ladder_free_fn_schedule_method_and_table`, `tier4_scenario2_10y_project_finance_sculpted_floating_loan_and_table`, `tier4_scenario5_multi_currency_4ccy_portfolio_ladder_and_aggregation` |
| support/checks.rs | 10–11, 20, 29–31, 59, 135, 178 | outputs are finite, row counts, fixture has enough rows, known case; balance reference length | Stays | |
| support/fixtures.rs | 411, 551 | unknown workload name | Stays | |
| support/history_workloads.rs | 230, 238–241, 245, 268–269, 274, 278–279, 283, 287–288, 313–314, 316, 318, 328–329, 340–342 | term and overnight history builds: every coupon, fixing, principal row | Covered | `ccm_history_axes_preserve_complete_economics`, `ccm_history_cutoffs_and_irrelevant_history_preserve_selection` |
| support/history_workloads.rs | 98, 229, 263, 266 | fixture precondition, finite values, reference present, reference length | Stays | |

#### analytics

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| analytics_coverage.rs | 21 | scalar and summary metrics on the coverage panel | Covered | `performance_facade_exercises_broad_api_surface`, `rolling_returns_preserve_tiny_windows_after_positive_outlier_leaves`, `periodic_returns_monthly_has_one_bucket_per_month`, `summary_all_23_metrics_match_standalone_scalar_calls_with_open_episodes` |
| analytics_coverage.rs | 25–26, 28 | summary table rows, column name and column type | Stays | |
| analytics_hot_paths.rs | shared | VaR and expected shortfall, 2.5k and 100k observations | Covered | `validated_tail_risk_matches_joint_estimator_across_lengths`, `historical_summary_covers_gains_neighbors_terminal_and_cancellation`, `tail_mass_is_exact_with_ties_and_fractional_observations`, `fa5_t1_quantiles_median_and_tail_means_exact_r7` |
| analytics_hot_paths.rs | shared | period statistics: win rate, payoff, profit factor, Kelly, CPC | Covered | `neutral_bucket_changes_cpc_but_not_loss_normalized_kelly`, `period_stats_basic`, `losses_without_gains_preserve_defined_zero_profit_factor`, `missing_calendar_bucket_does_not_interrupt_occupied_streak`, `fiscal_period_stats_matches_shared_boundary_groups`, `equal_returns_have_their_own_value_as_every_mean` |
| analytics_hot_paths.rs | 67 | confidence of 0.5 or less, or 1 or more, is rejected | Covered | `performance_tail_metrics_reject_confidence_outside_open_unit_interval`, `requests_are_validated_before_availability` |
| analytics_hot_paths.rs | 139 | non-finite return row is rejected with its row number | Covered | `cash_and_validation` |
| analytics_hot_paths.rs | 278–281 | performance built from prices: names, benchmark, frequency, dates, returns | Covered | `w60_and_prices`, `a_price_back_at_its_peak_ends_the_drawdown` |
| analytics_hot_paths.rs | 334 | rolling greeks alpha and beta, 2,500 days, window 63 | Covered | `rolling_greeks_matches_independent_decimal_ols_on_long_series`, `derived_consumers`, `rolling_greeks_matches_fresh_windows_across_constant_benchmark_spans` |
| analytics_hot_paths.rs | 355 | multi-factor regression observation count | Covered | `multi_factor_reports_the_regression_sample_size` |
| analytics_hot_paths.rs | 396–399 | correlation observation count, tickers and common span | Covered | `panel_uses_every_tickers_common_span_without_frequency_or_benchmark` |
| analytics_hot_paths.rs | 21, 73–74, 237, 243, 274, 276, 284–285, 325, 386–387, 400 | helper: result length equals reference length; tail-risk panel sizes; drawdown reference and result lengths; price fixture and output counts; rolling greeks reference length; correlation matrix is 50 by 50 | Stays | |
| analytics_scaling.rs | 35 | VaR and expected shortfall from 2,500 to 100,000 rows | Covered | `validated_tail_risk_matches_joint_estimator_across_lengths`, `tail_mass_is_exact_with_ties_and_fractional_observations` |
| analytics_scaling.rs | 34, 165 | one scalar per call; needs-repair fixture is not a valid correlation matrix | Stays | |
| support/fixtures.rs | 53 | panel has a benchmark and one series | Stays | |
| support/rolling.rs | shared | long periodic series risk values, 2,500 to 250,000 rows, eight widths | Covered | `changing_wide_windows_preserve_cash_remainders`, `departed_rewards_cannot_mask_a_cash_neighbor`, `seed_and_cash_eviction_worksheets` |
| support/rolling.rs | shared | risk after an anchor or outlier leaves the window, 68 cases | Covered | `test_complete_dated_outputs_survive_panel_release`, `rolling_qualification.test.mjs`, `seed_and_cash_eviction_worksheets`, `eviction_w4`, `eviction_w63`, `rescaling_recovers_small_risk_after_an_anchor_is_evicted`, `scaled_replacement_alternates_between_exact_cash_and_outlier_risk` |
| support/rolling.rs | shared | risk across a scheduled refit, 12,291 windows, 8 cases | Covered | `wide_windows_recover_and_cross_the_scheduled_refit`, `shared_risk_words` |
| support/rolling.rs | 121–122, 177–178, 187 | seed17 rolling volatility, Sharpe and Sortino, width 63 | Covered | `seed_and_cash_eviction_worksheets` |
| support/rolling.rs | 224, 246–247 | cancellation: Sharpe of 5.29e-18 from tiny excess returns | Covered | `daily_sharpe_keeps_small_excess_and_january_close` |
| support/rolling.rs | 314, 372 | exceptional windows: outlier, constant and signed-zero Sharpe | Covered | `sharpe_reference_cases_cover_scalar_first_slide_and_rebuilt_windows`, `outlier_before_scheduled_rebuild_moves_the_next_rebuild` |
| support/rolling.rs | 31 | generated returns equal the stored seed17 words | Delete | Checks the bench input against a copy of itself. numerical_parity, Python and WASM read the same words and check their digests through risk_v2_manifest.json. |
| support/rolling.rs | 27–28, 30, 53, 63–65, 179–180, 245, 248, 313, 443, 453, 457, 467–468, 489, 493, 497, 508–509, 511–512 | seed17 word count and width; daily and periodic reference row counts, phase alignment; series and reference lengths; tiny case returns one value; exceptional case returns one value; eviction and reset file headers, case counts and labels | Stays | |

#### features

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| features_hot_paths.rs | shared | robust z-score values | Covered | golden `cross_section.json`, `signal_numerics`, `interleaved_groups_clear_reused_rank_and_robust_storage` |
| features_hot_paths.rs | 248 | missing cells stay missing | Covered | `signal_numerics` |
| features_hot_paths.rs | 273 | cross-sectional rank with ties | Covered | `grouped_operations_and_named_rank_pipeline`, `interleaved_groups_clear_reused_rank_and_robust_storage`, `ambiguous_coordinates_keep_partition_units_and_exact_zero` |
| features_hot_paths.rs | 581, 583, 601, 603 | signal numerics fixture: values and validation errors | Covered | `signal_numerics` |
| features_hot_paths.rs | 258, 595 | control column has no spare rows; signal numerics output length | Stays | |
| support/fixtures.rs | 182 | rolling regression residuals, windows 21 and 63 | Covered | `reference_panels` |
| support/fixtures.rs | 83–85, 180 | panel size preconditions and output length | Stays | |
| support/panel_controls.rs | 66–68 | rank then weights pipeline: column names and values | Covered | `grouped_operations_and_named_rank_pipeline`, `interleaved_groups_clear_reused_rank_and_robust_storage` |
| support/panel_controls.rs | 119–121 | host panel equals the inputs it was built from | Delete | Restates the bench input. The Python and WASM benchmarks also read this file, so keep it. |
| support/panel_controls.rs | 31, 35, 58, 65, 93 | control table order, sizes and column counts | Stays | |
| support/partition_sweep.rs | 49, 55, 82, 88 | rank, robust and weights with many identical partitions | Covered | `risk_scaled_weights_large_universe_with_exact_mean_entry_succeeds`, `interleaved_groups_clear_reused_rank_and_robust_storage`, `grouped_operations_and_named_rank_pipeline`, `signal_numerics` |
| support/partition_sweep.rs | 146, 177 | mixed regular, constant and missing partitions | Covered | `signal_numerics` |
| support/partition_sweep.rs | 223–224 | unresolved centering is rejected with a validation error | Covered | `risk_scaled_weights_rejects_unresolved_center_before_reconstruction` |

#### factor

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| credit_factor_calibration.rs | 159 | bucket-only issuers keep a unit common beta | Covered | `globally_off_uses_elected_unit_loadings_and_measured_residuals` |
| credit_factor_calibration.rs | 160–161, 247 | legacy anchor generic level and IG bucket | Covered | `calibrated_anchor_matches_decompose_levels_for_single_level_case`, `decompose_levels_reconciles_each_issuer` |
| credit_factor_calibration.rs | 199, 203–204 | dominant DTS issuer fits beta 2 and residual -50 | Covered | `leave_one_out_dts_uses_remaining_signal_and_inclusive_application` |
| credit_factor_calibration.rs | 239 | singleton residual vol proxied from the IG bucket | Covered | `singleton_uses_deepest_qualified_pool_excluding_overrides_and_assigned_proxies` |
| credit_factor_calibration.rs | 273 | missing observation rejected with the issuer name | Covered | `calibration_rejects_missing_observation_and_names_the_issuer`, `invalid_credit_observations_report_generic_then_first_issuer_in_date_order` |
| credit_factor_calibration.rs | 336 | EWMA generic variance under recent and equal decay | Covered | `ewma_retains_old_dominant_move_before_annualization`, `ewma_variance_matches_hand_worked_recursion_and_near_one_decay` |
| credit_factor_calibration.rs | 68, 158 | panel and issuer counts | Stays | |
| factor_model.rs | 71–72, 75, 101–102 | covariance and correlation lookups | Covered | `test_variance_accessor`, `known_two_factor_correlations` |
| factor_model.rs | 140, 160 | mapping table returns first and last rule | Covered | `exact_id_hit_does_not_require_later_exact_rules`, `test_first_match_wins` |
| factor_model.rs | 303, 320 | cascade returns exact stage then fallback stage | Covered | `test_cascade_tries_in_order` |
| factor_model.rs | 421–422 | level decomposition generic and IG bucket | Covered | golden `credit_levels.json`, `decompose_levels_reconciles_each_issuer` |
| factor_model.rs | 436–438, 442, 453–454, 456–457 | period decomposition dates, moves, adders and unchanged membership | Covered | `decompose_period_reconciles_each_issuer`, `test_decompose_period_runs_without_error`, `issuer_replacement_reports_membership_and_continuing_residual_change` |
| factor_model.rs | 476–477, 494–495, 539–542 | credit matcher factor ids and betas | Covered | `credit_hierarchical_matcher_returns_generic_and_bucket_factors`, `matcher_finds_issuer_in_sorted_vec`, `explicit_proxy_emits_signed_authorized_loadings_only` |
| factor_model.rs | 508 | unknown issuer without a proxy is rejected | Covered | `runtime_tags_cannot_authorize_a_proxy_or_override_an_exact_row` |
| factor_model.rs | 591–592 | sensitivity matrix row and column element | Covered | `test_matrix_set_and_get`, `test_factor_deltas_column` |
| factor_model.rs | 632 | restored model keeps its IG anchor | Covered | `fresh_calibration_and_restoration_verify_once_per_unchanged_model` |
| factor_model.rs | 439–440, 450–451 | counts of period decomposition levels and adders | Stays | |
| factor_model_scale.rs | 61 | mapping table last-rule hit | Covered | `exact_id_hit_does_not_require_later_exact_rules` |
| factor_model_scale.rs | 67 | mapping table miss returns none | Covered | `test_no_match_returns_none` |
| factor_model_scale.rs | 86–87 | credit matcher generic factor and beta | Covered | `matcher_finds_issuer_in_sorted_vec` |
| factor_model_scale.rs | 180 | 500-issuer generic level | Covered | golden `credit_levels.json`, `calibrated_anchor_matches_decompose_levels_for_single_level_case`, `decompose_levels_reconciles_each_issuer` |
| factor_model_scale.rs | 202 | new sensitivity matrix is zero | Covered | `test_matrix_construction` |
| factor_model_scale.rs | 224–225 | covariance and correlation lookups | Covered | `test_variance_accessor`, `known_two_factor_correlations` |
| factor_model_scale.rs | 181 | one adder per issuer | Stays | |
| support/credit_controls.rs | 108, 117, 119–120, 168, 180, 195–196, 202, 206–207 | factor ids, issuer ids, tags, proxy and history dates in order | Covered | golden `credit_levels.json`, `single_level_hierarchy_builds_expected_factor_ids`, `decompose_levels_reconciles_each_issuer` |
| support/credit_controls.rs | 128, 160 | no bucket is folded to its parent | Covered | golden `credit_levels.json`, `mixed_mode_bucket_above_threshold_is_not_folded`, `sparse_bucket_folds_to_parent` |
| support/credit_controls.rs | 150, 190 | recorded calendar and risk input identity | Covered | `calibrated_identity_must_resolve_to_the_recorded_panel_and_method`, `fresh_calibration_and_restoration_verify_once_per_unchanged_model` |
| support/credit_controls.rs | 157–159 | bucket sizes, mode counts and R-squared histogram | Covered | golden `credit_levels.json`, `bucket_sizes_count_all_members`, `mixed_mode_bucket_above_threshold_is_not_folded`, `fit_preserves_signed_application_quality_and_raw_slope_under_shrinkage` |
| support/credit_controls.rs | 192–193, 197 | vol model, annualization factor and observation count recorded | Covered | `frequencies_and_panel_space_annualize_the_same_three_moves_once`, `ledoit_wolf_covariance_is_independent_of_vol_model` |
| support/credit_controls.rs | 231 | source of each issuer residual volatility | Covered | `singleton_uses_deepest_qualified_pool_excluding_overrides_and_assigned_proxies` |
| support/credit_controls.rs | 233 | issuer mode is fitted or bucket-only as elected | Covered | `globally_off_uses_elected_unit_loadings_and_measured_residuals`, `override_force_issuer_beta_wins` |
| support/credit_controls.rs | 250–251, 255 | beta source, proxy reason and aligned observation count | Covered | `nonrefining_level_uses_an_explicit_unit_proxy`, `fit_preserves_signed_application_quality_and_raw_slope_under_shrinkage`, `unavailable_fits_need_a_separate_election_from_issuer_mode` |
| support/credit_controls.rs | 280, 284 | fit statistics present for fitted levels, absent otherwise | Covered | `issuer_beta_rows_record_per_level_fit_quality`, `unavailable_fits_need_a_separate_election_from_issuer_mode` |
| support/credit_controls.rs | 148–149, 151–156 | retained source, dates, hierarchy and config equal the request | Delete | Restates the bench input. credit::hierarchy tests replay the retained source on every load and reject a mutated copy. |
| support/credit_controls.rs | 72, 79, 109–111, 122, 127, 146, 163, 177–178, 187, 204, 214, 229, 241, 245–246 | lengths of vectors, buckets, snapshot, covariance and beta rows; match arms that refuse an unqualified source, strategy or provenance | Stays | |
| support/credit_lifecycle.rs | 28 | edited model fails its record check | Covered | `replay_rejects_post_load_mutation_even_when_the_matching_view_agrees`, `nested_edits_invalidate_only_the_changed_clone_including_failed_checks` |
| support/fixtures.rs | 138 | fixture hierarchy depth in range | Stays | |

#### models

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| closed_form_and_rates.rs | 84 | Closed-form and yield-panel grids match reference arrays | Covered | `vanilla_prices_and_greeks_in_native_units`, `barrier_prices_match_independent_bridge_premiums`, `fixed_call_premiums_include_seasoned_and_unreached_strikes`, `fixed_put_premiums_include_seasoned_and_unreached_strikes`, `quanto_call_and_put_by_correlation`, `zcb_option_matches_independent_call_and_put`, `pca_fit_basic`, `test_vol_models_quantlib_parity`, `floating_strike_with_zero_and_nonzero_carry`, `black76_unit_premiums_match_independent_quotes`, `bachelier_price_checks_domain_and_atm_unit_premium` |
| closed_form_and_rates.rs | 238, 243–244, 329–330 | Black-Scholes prices, delta and vega | Covered | `vanilla_prices_and_greeks_in_native_units`, `broadcast_rows_match_scalar_prices_and_greeks_exactly` |
| closed_form_and_rates.rs | 384 | Black implied volatility recovers the input | Covered | `black_implied_volatility_from_independent_call_and_put_quotes`, `test_implied_vol_round_trip_quantlib_prices`, `implied_vol_adapters_reprice_calls_and_puts_with_carry`, `test_implied_vol_recovers_market_vol`, `test_implied_vol_put_option` |
| closed_form_and_rates.rs | 419, 459 | ATM Black-76 and Bachelier prices | Covered | `test_vol_models_quantlib_parity`, `vanilla_prices_and_greeks_in_native_units`, `black76_unit_premiums_match_independent_quotes`, `bachelier_price_checks_domain_and_atm_unit_premium` |
| closed_form_and_rates.rs | 506, 508, 526 | Asian prices, including the single-fixing vanilla limit | Covered | `irregular_forwards_match_independent_joint_normal_references`, `golden_pricing_fixtures_quantlib`, `tiny_atm_premiums_match_the_first_order_vega_limit` |
| closed_form_and_rates.rs | 577, 587 | Reiner-Rubinstein barrier prices | Covered | `barrier_prices_match_independent_bridge_premiums` |
| closed_form_and_rates.rs | 686–687 | Quanto price at zero and non-zero correlation | Covered | `test_quanto_zero_correlation_vs_vanilla`, `quanto_call_and_put_by_correlation` |
| closed_form_and_rates.rs | 725 | Hull-White bond volatility | Covered | `constant_and_scheduled_bond_vol_agree` |
| closed_form_and_rates.rs | 730 | ATM zero-coupon bond option prices | Covered | `zcb_option_matches_independent_call_and_put` |
| closed_form_and_rates.rs | 880–881 | HW1F Monte Carlo forward mean and standard error | Covered | `prepared_rate_driver_preserves_rates_banks_and_event_order`, `term_forward_on_flat_curve_includes_state_convexity`, `short_rate_european_call_matches_analytical`, `pair_estimate_uses_sample_stderr_and_student_t_interval` |
| closed_form_and_rates.rs | 882–883, 887, 899 | Seeded Monte Carlo run repeats the same bits | Covered | `test_serial_vs_parallel_bit_identical_for_varying_payoff`, `test_default_chunking_bit_identical_across_thread_pool_sizes`, `equal_simulation_budgets_count_antithetic_pairs_once` |
| closed_form_and_rates.rs | 952 | HW1F zero-volatility term forward | Covered | `term_forward_on_flat_curve_includes_state_convexity` |
| closed_form_and_rates.rs | 1028–1029 | HW1F LSMC mean and standard error | Covered | `heldout_single_call_agrees_with_bond_less_issuer_option`, `issuer_lsmc_prices_four_exercise_dates_and_a_discounted_first_call`, `an_issuer_call_on_twelve_dates_matches_numpy_regression` |
| closed_form_and_rates.rs | 1030–1031, 1035, 1047 | Seeded Monte Carlo run repeats the same bits | Covered | `heldout_single_call_agrees_with_bond_less_issuer_option` |
| closed_form_and_rates.rs | 1088 | Diebold-Li fit quality | Covered | `extract_factors_recovers_known_ns` |
| closed_form_and_rates.rs | 1114 | VAR forecast lies inside its interval | Covered | `var_fit_and_forecast_basic` |
| closed_form_and_rates.rs | 1135–1137, 1142, 1145 | PCA eigenvalue order, explained variance and orthogonal loadings | Covered | `pca_fit_basic`, `pca_three_factor_explains_most_variance`, `fit_yield_changes_reproduces_the_level_round_trip_results` |
| closed_form_and_rates.rs | 50–51, 318–323, 512, 784, 1102, 1107, 1146, 1151 | Repeated call returns the same bits | Delete | A pure function called twice on the same input. Any seed and scratch buffer are reset first, so it guards nothing and states no value. |
| closed_form_and_rates.rs | 245–246, 315–316 | Strike monotonicity and call/put gamma and vega equality | Delete | Any correct price has these properties, and the same prices and Greeks are compared with QuantLib in tests. |
| closed_form_and_rates.rs | 418, 458, 576, 586, 729 | Inline reference constant exceeds a floor | Delete | Vacuous: both sides are literals, so no production code is checked. |
| closed_form_and_rates.rs | 518 | Asian price lies between zero and vanilla | Delete | Weaker than the reference comparison on line 526. |
| closed_form_and_rates.rs | 873, 1020 | Finite result with the expected sign | Delete | Sign of any correct result; the reference comparison beside it is stronger. Keep a finiteness check if wanted. |
| closed_form_and_rates.rs | 876–877, 1023–1024 | Confidence interval brackets the mean | Delete | True of any symmetric interval. |
| closed_form_and_rates.rs | 82, 233–234, 236, 291–292, 300, 358, 490, 569, 629, 707, 870–872, 1017–1019, 1099–1101, 1132 | Shape, counts, configuration and finite output | Stays | |
| correlation_and_credit.rs | 79 | Portfolio expected loss | Covered | `gaussian_latent_variable_marginal_recovers_pd`, `portfolio_marginal_and_joint_defaults_match_independent_student_t_paths`, `common_recovery_uses_the_selected_gaussian_coordinate_for_both_copulas` |
| correlation_and_credit.rs | 80–82, 86 | Serial, parallel and repeated portfolio losses are identical | Covered | `parallel_and_serial_path_indexed_streams_are_bit_identical`, `path_indexed_streams_make_repeated_results_identical` |
| correlation_and_credit.rs | 131, 181, 224, 267 | Copula marginals recover the input default probability | Covered | `gaussian_latent_variable_marginal_recovers_pd`, `test_latent_variable_marginal_recovers_pd`, `per_name_marginals_recover_input_pd`, `split_factor_probabilities_match_gaussian_reference` |
| correlation_and_credit.rs | 132, 182, 225, 268 | Conditional default probability rises under a bad factor | Covered | `gaussian_conditional_default_prob_increases_with_negative_z`, `conditional_default_probabilities_match_student_t_reference`, `conditional_pds_match_clipped_loading_reference`, `split_factor_probabilities_match_gaussian_reference` |
| correlation_and_credit.rs | 388 | Correlated recovery raises expected loss | Covered | `common_recovery_uses_the_selected_gaussian_coordinate_for_both_copulas`, `conditional_and_unconditional_means_match_independent_quadrature` |
| correlation_and_credit.rs | 433–434, 471–472 | Merton calibration and first-passage default probability | Covered | `merton_models_match_external_references`, `first_passage_pd_higher_than_terminal`, `first_passage_nonzero_drift_reflection_sign` |
| correlation_and_credit.rs | 510–511 | Simulated Merton terminal mean and seed repeat | Covered | `simulate_paths_gbm_mean_converges`, `merton_seeded_paths_match_pcg_reference`, `simulate_paths_is_reproducible_per_seed` |
| correlation_and_credit.rs | 565, 588 | Per-name default events repeat and have a plausible count | Covered | `per_name_simulation_is_deterministic`, `per_name_marginals_recover_input_pd` |
| correlation_and_credit.rs | 615, 627–628 | Conditional, expected and sampled monthly default rate | Covered | `test_negative_factor_increases_mdr`, `test_copula_based_creation`, `conditional_probabilities_match_gaussian_reference`, `gaussian_latent_variable_marginal_recovers_pd`, `test_conditional_mdr_at_zero_factor`, `monthly_model_reuses_its_law_but_checks_every_factor_realization` |
| correlation_and_credit.rs | 688 | Conditional prepayment rate at a rate incentive | Covered | `test_refi_incentive_increases_prepay` |
| correlation_and_credit.rs | 729 | Seeded Monte Carlo run repeats the same bits | Covered | `one_path_major_pcg_stream_drives_both_actions` |
| correlation_and_credit.rs | 732–733 | Nested toggle action difference and breaches | Covered | `one_path_major_pcg_stream_drives_both_actions` |
| correlation_and_credit.rs | 775–777 | Workout recovery and loss given default | Covered | `workout_lgd_returns_net_recovery_and_lgd`, `workout_lgd_multiple_collateral`, `recovery_above_the_exposure_is_capped_before_costs_and_discounting` |
| correlation_and_credit.rs | 835 | Entity recovery waterfall pays the expected cash | Covered | `random_groups_match_the_independent_references`, `one_entity_pays_by_rank_and_keeps_every_cent` |
| correlation_and_credit.rs | 73–74, 504 | Finite result with the expected sign | Delete | Sign of any correct result; the reference comparison beside it is stronger. Keep a finiteness check if wanted. |
| correlation_and_credit.rs | 76–78 | Expected loss, VaR and shortfall ordering | Delete | True of any loss distribution with these definitions. |
| correlation_and_credit.rs | 130, 180, 223, 266, 466–467, 623, 680–681 | Probabilities stay in range and increase with maturity | Delete | Weaker than the reference comparison beside it. |
| correlation_and_credit.rs | 141, 191, 234, 277, 435–436, 474, 614, 678, 779 | Repeated call returns the same bits | Delete | A pure function called twice on the same input. Any seed and scratch buffer are reset first, so it guards nothing and states no value. |
| correlation_and_credit.rs | 72, 75, 465, 469, 501–503, 564, 587, 655, 677, 772 | Shape, counts, configuration and finite output | Stays | |
| fourier_pricing.rs | 48 | Batch Fourier prices match references by strike | Covered | `direct_prices_agree_with_independent_merton_and_vg_references`, `call_and_put_controls_across_strikes_and_horizons`, `gaussian_and_inactive_jumps_match_closed_form_across_maturities` |
| fourier_pricing.rs | 90 | Short-expiry Heston price | Covered | `short_expiry_matches_wider_grid_reference` |
| fourier_pricing.rs | 122–124 | Heston near-zero volatility-of-volatility limit | Covered | `black_scholes_limit`, `tiny_positive_vol_of_vol_resolves_the_origin_lobe`, `vanilla_prices_and_greeks_in_native_units` |
| fourier_pricing.rs | 174, 252, 259 | COS prices match Black-Scholes without active jumps | Covered | `cos_requires_a_nonempty_expansion_and_reconciles_to_black_scholes`, `gaussian_and_inactive_jumps_match_closed_form_across_maturities` |
| fourier_pricing.rs | 240, 327 | Merton and VG reference prices | Covered | `direct_prices_agree_with_independent_merton_and_vg_references` |
| fourier_pricing.rs | 248, 343 | Black-Scholes comparison values | Covered | `vanilla_prices_and_greeks_in_native_units` |
| fourier_pricing.rs | 54, 59, 63 | No-arbitrage bounds, increasing strikes and falling calls | Delete | Weaker than the reference on line 48; line 59 restates the fixture. |
| fourier_pricing.rs | 180, 265, 352, 399 | Repeated call returns the same bits | Delete | A pure function called twice on the same input. Any seed and scratch buffer are reset first, so it guards nothing and states no value. |
| fourier_pricing.rs | 42–43, 53 | Shape, counts, configuration and finite output | Stays | |
| liquidity.rs | 24 | Roll effective spread | Covered | `trading_history_measures_pair_each_return_with_its_day`, `roll_known_value` |
| liquidity.rs | 47 | Amihud illiquidity | Covered | `amihud_basic`, `trading_history_measures_pair_each_return_with_its_day` |
| liquidity.rs | 72 | Kyle volume proxy | Covered | `kyle_lambda_calibrates_price_space_lambda`, `trading_history_measures_pair_each_return_with_its_day` |
| liquidity.rs | 120–121, 130, 133 | Almgren-Chriss holdings and trades | Covered | `trajectory_sums_to_quantity`, `trajectories_reject_invalid_grids_and_score_stored_holdings` |
| liquidity.rs | 135–136 | Almgren-Chriss expected cost and variance | Covered | `trajectories_reject_invalid_grids_and_score_stored_holdings` |
| liquidity.rs | 137, 161 | Risk aversion front-loads trades and zero aversion is uniform | Covered | `trajectory_zero_risk_aversion_is_uniform`, `trajectory_sums_to_quantity` |
| liquidity.rs | 25, 48, 73, 143, 147, 151 | Repeated call returns the same bits | Delete | A pure function called twice on the same input. Any seed and scratch buffer are reset first, so it guards nothing and states no value. |
| liquidity.rs | 46, 71, 141–142 | Finite result with the expected sign | Delete | Sign of any correct result; the reference comparison beside it is stronger. Keep a finiteness check if wanted. |
| liquidity.rs | 118–119, 126–127 | Shapes and finite positive output | Stays | |
| mc_extended.rs | 93 | Reported standard error stays below its ceiling | Covered | `independent_pair_statistics`, `test_path_dependent_pricer_lookback`, `gbm_price_records_selected_discounted_values_and_grid` |
| mc_extended.rs | 105, 109, 113, 127, 141, 145–146 | Serial, parallel and repeated estimates are identical | Covered | `test_serial_vs_parallel_bit_identical_for_varying_payoff`, `test_default_chunking_bit_identical_across_thread_pool_sizes` |
| mc_extended.rs | 573 | Zero-volatility autocallable | Covered | `early_autocall_is_discounted_to_contractual_payment_date`, `memory_coupons_accrue_unpaid_earlier_coupons_on_autocall`, `autocall_redemption_uses_contractual_payment_discount_ratio`, `capture_autocall_knock_in_and_final_observation_follow_each_physical_leg` |
| mc_extended.rs | 679 | Zero-volatility cliquet | Covered | `test_cliquet_local_cap_floor`, `golden_pricing_fixtures_quantlib` |
| mc_extended.rs | 840, 846 | Rough Bergomi call and forward | Covered | `rough_bergomi_streams_match_independent_volterra_paths`, `rough_bergomi_spot_recovers_the_forward_under_every_generator`, `rbergomi_spot_is_a_martingale`, `rbergomi_small_eta_converges_to_black_scholes_atm_call` |
| mc_extended.rs | 841, 847, 924 | Rough Bergomi and Cheyette standard-error ceilings | Covered | `confidence_intervals_account_for_estimated_small_sample_variance` |
| mc_extended.rs | 941, 949 | Zero-volatility Cheyette terminal rate and drift | Covered | `volatility_level_controls_both_rate_and_accumulated_variance`, `test_phi_linear_interpolation` |
| mc_extended.rs | 996 | Schwartz-Smith futures price | Covered | `schwartz_smith_joint_moments_match_futures_for_any_step_partition`, `schwartz_smith_factor_means_and_futures` |
| mc_extended.rs | 1216–1219 | LRM delta, vega and standard errors | Covered | `seeded_gbm_asian_prices_and_scores_match_independent_reference`, `lrm_asian_greeks_match_common_random_number_bumps`, `streaming_lrm_preserves_captured_quantiles_and_serial_parallel_bit_identity` |
| mc_extended.rs | 1220, 1224–1225, 1480, 1484, 1488 | Seeded Monte Carlo run repeats the same bits | Covered | `test_serial_vs_parallel_bit_identical_for_varying_payoff`, `test_default_chunking_bit_identical_across_thread_pool_sizes`, `streaming_lrm_preserves_captured_quantiles_and_serial_parallel_bit_identity` |
| mc_extended.rs | 1272–1273, 1318–1319 | Finite-difference delta and gamma with standard errors | Covered | `monte_carlo_estimators_match_the_black_scholes_stencil`, `crn_replay_matches_independent_references_across_plain_antithetic_and_barrier` |
| mc_extended.rs | 1274–1275, 1320–1321 | Seeded Monte Carlo run repeats the same bits | Covered | `crn_replay_matches_independent_references_across_plain_antithetic_and_barrier` |
| mc_extended.rs | 1366, 1408–1409 | Simulated GBM and Heston terminal moments | Covered | `gbm_exact_lognormal_moments`, `heston_qe_forward_and_variance_mean` |
| mc_extended.rs | 1367, 1410 | Simulated paths repeat for one specification | Covered | `same_spec_reproduces_and_a_new_seed_differs` |
| mc_extended.rs | 1565, 1568 | Cholesky fractional increments by basis vector | Covered | `cholesky_preserves_fractional_increments_across_grid_refinement` |
| mc_extended.rs | 80–81, 86, 1271, 1317 | Finite result with the expected sign | Delete | Sign of any correct result; the reference comparison beside it is stronger. Keep a finiteness check if wanted. |
| mc_extended.rs | 83–84, 1470 | Interval brackets the mean and quantiles are ordered | Delete | True by construction; quantiles are checked against NumPy in a test. |
| mc_extended.rs | 543–544, 649–650, 745 | Structured payoff mean below its cap, positive error | Delete | Weaker than the reference on line 97. |
| mc_extended.rs | 842–843, 925–926 | Path loop written in the bench repeats the same bits | Delete | The loop, its fixed seed and its accumulator belong to the bench; the generators and steps it calls have fixed-stream tests. |
| mc_extended.rs | 1539 | Repeated call returns the same bits | Delete | A pure function called twice on the same input. Any seed and scratch buffer are reset first, so it guards nothing and states no value. |
| mc_extended.rs | 75–79, 82, 1360, 1398, 1448–1450, 1476–1478, 1526–1527, 1538, 1559, 1566 | Shape, counts, configuration and finite output | Stays | |
| mc_hot_paths.rs | 174 | Exercise boundary repeats | Covered | `replay_is_disjoint_and_does_not_refit` |
| mc_hot_paths.rs | 282 | Rough Heston spot positive and variance non-negative | Covered | `rough_heston_variance_is_non_negative_and_spot_recovers_the_forward` |
| mc_hot_paths.rs | 406–407, 412 | Sobol bridge Asian price and sampling metadata | Covered | `sobol_replicate_means_define_price_and_descriptive_spread`, `brownian_bridge_exact_geometric_and_european_accuracy`, `golden_pricing_fixtures_quantlib` |
| mc_hot_paths.rs | 169 | No exercise date falls back to continue-only | Delete | Follows from the in-the-money group counts on line 160. |
| mc_hot_paths.rs | 193, 285 | Repeated call returns the same bits | Delete | A pure function called twice on the same input. Any seed and scratch buffer are reset first, so it guards nothing and states no value. |
| mc_hot_paths.rs | 405 | Finite result with the expected sign | Delete | Sign of any correct result; the reference comparison beside it is stronger. Keep a finiteness check if wanted. |
| mc_hot_paths.rs | 87–92, 141–142, 146–147, 152–154, 158, 170, 281, 283–284, 403–404 | Shape, counts, configuration and finite output | Stays | |
| mc_scaling.rs | 301 | LMM forwards stay above the displacement floor | Covered | `forwards_are_frozen_at_their_fixing_date`, `lmm_forwards_fix_stay_positive_and_the_last_is_a_martingale` |
| mc_scaling.rs | 302–303, 432–434 | LMM forwards freeze at fixing and stay above the floor | Covered | `forwards_are_frozen_at_their_fixing_date`, `lmm_forwards_fix_stay_positive_and_the_last_is_a_martingale` |
| mc_scaling.rs | 306, 436 | LMM terminal forward under fixed shocks | Covered | `lmm_seeded_paths_and_terminal_measure_fixings`, `lmm_streams_match_independent_terminal_measure_paths` |
| mc_scaling.rs | 312 | LMM drift vector | Covered | `lmm_scalar_drift_and_denominator_probes` |
| mc_scaling.rs | 494, 517 | LMM martingale mean and displaced Black caplet | Covered | `terminal_forward_law_and_displaced_black_caplet`, `lmm_forwards_fix_stay_positive_and_the_last_is_a_martingale`, `lmm_seeded_paths_and_terminal_measure_fixings` |
| mc_scaling.rs | 580 | Volterra increments match the direct convolution | Covered | `all_volterra_impulses_match_the_normalized_kernel` |
| mc_scaling.rs | 584 | Volterra generation repeats over a dirty buffer | Covered | `generation_is_deterministic`, `consecutive_paths_reset_volterra_state_and_history` |
| mc_scaling.rs | 629 | Exact GBM under a constant shock | Covered | `test_exact_gbm_with_shock`, `test_exact_gbm_multiple_steps` |
| mc_scaling.rs | 285, 314, 577 | Loose sign checks on states, drift and increments | Delete | Weaker than the paths.json comparison in the same block. |
| mc_scaling.rs | 287, 349, 438, 630 | Repeated call returns the same bits | Delete | A pure function called twice on the same input. Any seed and scratch buffer are reset first, so it guards nothing and states no value. |
| mc_scaling.rs | 155, 281, 288, 299–300, 310, 343, 427, 431, 545, 570–571, 576, 578, 591, 617 | Shape, counts, configuration and finite output | Stays | |
| migration_matrix.rs | 61, 118 | Seeded paths and empirical matrices repeat | Covered | `deterministic_seed_reproducible`, `migration_empirical_matrix_is_reproducible_for_same_seed` |
| migration_matrix.rs | 78, 129 | Default is absorbing | Covered | `absorbing_state_stays_put` |
| migration_matrix.rs | 82–84 | Terminal state, default flag and default time agree | Covered | `default_time_recorded`, `seeded_migration_matches_pcg_event_sequence` |
| migration_matrix.rs | 225, 298 | Matrix exponential projection | Covered | `semi_group_7x7`, `six_month_projection`, `five_year_projection` |
| migration_matrix.rs | 234, 246, 248, 250, 252, 263 | Extracted generator values, signs and round trip | Covered | `generator_extraction_succeeds`, `erlang_chain_recovers_repeated_eigenvalues_without_spurious_migrations`, `known_2x2_round_trip` |
| migration_matrix.rs | 47, 71–72, 294 | Probabilities, times and states stay in range | Delete | Any valid path or matrix satisfies this, and the reference comparisons are stronger. |
| migration_matrix.rs | 68–69, 77, 79, 131 | Event order and moves the bench generator allows | Delete | Restates the bench generator and the event log; the seeded event-sequence test is stronger. |
| migration_matrix.rs | 124 | Two accessors return one matrix entry | Delete | Compares two views of the same stored value. |
| migration_matrix.rs | 204 | Repeated call returns the same bits | Delete | A pure function called twice on the same input. Any seed and scratch buffer are reset first, so it guards nothing and states no value. |
| migration_matrix.rs | 56–57, 62–66, 110–115, 119, 121, 201, 203, 223, 233, 244, 283–284, 291 | Shape, counts, configuration and finite output | Stays | |
| pde_solvers.rs | 114, 198 | Closed-form European comparison values | Covered | `vanilla_prices_and_greeks_in_native_units` |
| pde_solvers.rs | 115, 121 | European PDE price | Covered | `bs_call_pde_vs_analytical` |
| pde_solvers.rs | 203, 207 | American put PDE price | Covered | `american_put_converges_at_second_order`, `leisen_reimer_matches_quantlib_for_all_exercise_styles` |
| pde_solvers.rs | 294 | Heston Fourier comparison value | Covered | `test_vol_models_quantlib_parity`, `call_and_put_controls_across_strikes_and_horizons` |
| pde_solvers.rs | 295, 297 | Heston ADI price | Covered | `heston_pde_vs_fourier_coarse_anchor`, `heston_pde_vs_fourier_atm` (slow tier only) |
| pde_solvers.rs | 116–117, 202, 296, 355 | Positive prices inside no-arbitrage bounds | Delete | Weaker than the reference comparison beside each line. |
| pde_solvers.rs | 125–126, 211–212, 301–302, 356 | Repeated call returns the same bits | Delete | A pure function called twice on the same input. Any seed and scratch buffer are reset first, so it guards nothing and states no value. |
| pde_solvers.rs | 331, 351 | Shape, counts, configuration and finite output | Stays | |
| support/mc_reference.rs | 32 | Fixed-stream European and Bermudan estimates | Covered | `gbm_price_records_selected_discounted_values_and_grid`, `capture_contains_only_held_out_paths_through_the_actual_exercise_date` |
| support/mc_reference.rs | 68 | Least-squares rejects mismatched dimensions | Covered | `chan_qr_svd_validates_shapes_and_preserves_extreme_scales` |
| support/mc_reference.rs | 66 | Repeated call returns the same bits | Delete | A pure function called twice on the same input. Any seed and scratch buffer are reset first, so it guards nothing and states no value. |
| support/validity.rs | 33 | Reported standard error stays below its ceiling | Covered | `independent_pair_statistics`, `test_path_dependent_pricer_lookback` |
| support/validity.rs | 34 | GBM, Heston and Bermudan estimates near their references | Covered | `test_philox_exact_gbm_european_prices_match_black_scholes`, `golden_pricing_fixtures_quantlib`, `eight_exercise_dates_preserve_call_value_and_add_put_exercise_value`, `short_rate_european_call_matches_analytical` |
| support/validity.rs | 77, 81, 85, 99, 113, 117–118 | Two estimates are identical | Covered | `test_serial_vs_parallel_bit_identical_for_varying_payoff`, `test_default_chunking_bit_identical_across_thread_pool_sizes` |
| support/validity.rs | 126 | Least-squares coefficients | Covered | `tall_design_matches_exact_rational_solution`, `chan_qr_svd_matches_lapack_across_shapes_and_ranks` |
| support/validity.rs | 141–142 | First rough Heston step | Covered | `one_cell_draws_match_independent_quadratic_exponential_laws` |
| support/validity.rs | 14–15, 21 | Finite result with the expected sign | Delete | Sign of any correct result; the reference comparison beside it is stronger. Keep a finiteness check if wanted. |
| support/validity.rs | 18–19 | Confidence interval brackets the mean | Delete | True of any symmetric interval. |
| support/validity.rs | 9–13, 16–17, 122–123, 125, 140 | Shape, counts, configuration and finite output | Stays | |
| tree_pricing.rs | 216 | Closed-form European put comparison value | Covered | `vanilla_prices_and_greeks_in_native_units` |
| tree_pricing.rs | 221, 225 | Leisen-Reimer American put | Covered | `leisen_reimer_matches_quantlib_for_all_exercise_styles` |
| tree_pricing.rs | 296, 305 | Hull-White state prices and zero-coupon price | Covered | `test_tree_calibration`, `test_tree_calibration_steep_curve` |
| tree_pricing.rs | 326 | Hull-White straight coupon bond | Covered | `test_tree_calibration`, `test_tree_calibration_steep_curve`, `capture_hull_white_follows_actual_grid_and_owner_decisions` |
| tree_pricing.rs | 333, 404 | Callable bond is worth less than the straight bond | Covered | `callable_bond_tree_prices_are_bit_pinned`, `golden_pricing_fixtures_quantlib` |
| tree_pricing.rs | 380, 389 | Short-rate lattices reprice the curve | Covered | `bk_trinomial_reprices_curve_to_a_tenth_bp`, `ho_lee_stored_lattice_prices_zero_coupon_to_calibration_curve`, `test_bdt_stored_lattice_prices_zero_coupon_to_calibration_curve` |
| tree_pricing.rs | 433, 500 | Rates-credit tree risk-free zero | Covered | `calibration_quality_zcb_repricing`, `rates_credit_rollback_matches_forward_state_prices` |
| tree_pricing.rs | 441–442, 461, 465 | Rates-credit node hazard, survival and discount | Covered | `explicit_conditional_targets_define_levels_and_horizon`, `calibrated_factors_retain_one_affine_descriptor_per_step`, `captured_joint_topology_and_rollback_share_the_calibrated_states`, `calibration_quality_survival_matching` |
| tree_pricing.rs | 524, 576 | Rates-credit scheduled payments | Covered | `correlated_factors_match_an_independent_forward_sweep`, `rates_credit_rollback_matches_forward_state_prices` |
| tree_pricing.rs | 525 | Capped rates-credit claim is worth less than the straight claim | Covered | `correlated_factors_match_an_independent_forward_sweep` |
| tree_pricing.rs | 587 | Positive correlation lowers the floating coupon value | Covered | `rates_credit_rollback_matches_forward_state_prices`, `rates_credit_tree_correlation_extremes_price_survival_weighted_coupon` |
| tree_pricing.rs | 608, 630, 634 | Zero-volatility reset discount and folded coupon | Covered | `conditional_discount_factors_match_curve_at_zero_rate_vol`, `interior_node_coupon_uses_survival_until_payment_under_positive_hazard` |
| tree_pricing.rs | 687–691, 695 | Sampled paths repeat and visit calibrated states | Covered | `sampled_paths_are_seeded_weighted_and_antithetic`, `sampled_states_match_direct_node_terms_bit_for_bit` |
| tree_pricing.rs | 711, 715 | Sampled discount and survival means | Covered | `sampled_joint_moves_preserve_skewed_correlated_marginals`, `sampled_states_match_direct_node_terms_bit_for_bit` |
| tree_pricing.rs | 164–165 | Bench curves return their own nodes | Delete | Checks core curves that the bench builds as input, not a models function. |
| tree_pricing.rs | 167 | Bench hazard curve returns its recovery rate | Delete | Restates the input. |
| tree_pricing.rs | 220 | American put exceeds the European put | Delete | Weaker than the QuantLib comparison on line 221. |
| tree_pricing.rs | 229, 334, 405, 470, 474, 526, 591 | Repeated call returns the same bits | Delete | A pure function called twice on the same input. Any seed and scratch buffer are reset first, so it guards nothing and states no value. |
| tree_pricing.rs | 289 | Uniform tree step times | Delete | Restates the uniform grid. |
| tree_pricing.rs | 293 | State prices are non-negative | Delete | Tests compare every state price with a reference to 1e-12. |
| tree_pricing.rs | 427–428 | No hazard floor or rate clamping | Delete | Diagnostics have their own tests on calm and violent lattices; here they restate the fixture choice. |
| tree_pricing.rs | 583 | Floating-rate price lies between 0.5 and 1.2 | Delete | Too wide to catch an error; line 587 and the rollback test are stronger. |
| tree_pricing.rs | 155, 287, 429, 686 | Shape, counts, configuration and finite output | Stays | |
| volatility_models.rs | 139, 143 | SABR smile and ATM volatility | Covered | `sabr_preparation_matches_independent_expansion_grid`, `test_vol_models_quantlib_parity`, `test_sabr_atm_implied_volatility_matches_hagan_eq_2_18`, `test_sabr_smile_generator`, `atm_delta_strikes_match_independent_black_inversion` |
| volatility_models.rs | 204, 210–214, 218–220 | SABR calibration recovers parameters and repeats | Covered | `strict_sabr_recovery_budget`, `prepared_sabr_fits_match_independent_quotes_and_report_work` |
| volatility_models.rs | 263–264, 267 | SVI fit accuracy and positive density | Covered | `fitted_svi_acceptance_checks_density_after_quote_replay`, `calibrate_svi_from_independent_quotes` |
| volatility_models.rs | 328, 348 | Black implied volatility inversion and repricing | Covered | `black_implied_volatility_from_independent_call_and_put_quotes`, `test_implied_vol_round_trip_quantlib_prices` |
| volatility_models.rs | 386, 406 | Normal implied volatility inversion and repricing | Covered | `normal_implied_volatility_from_independent_call_and_put_quotes` |
| volatility_models.rs | 448 | Dupire local volatility surface | Covered | `local_vol_matches_the_exact_ssvi_local_vol` |
| volatility_models.rs | 505 | Calibrated local volatility | Covered | `host_skew_replays_independent_normalized_premiums`, `two_tenor_calibration_replays_variance_from_inception` |
| volatility_models.rs | 559 | Rough Heston Fourier price | Covered | `finite_roughness_matches_independent_fractional_reference` |
| volatility_models.rs | 596–598 | Arbitrage checks pass on a clean surface | Covered | `flat_surface_passes_all_checks`, `test_surface_passes_the_arbitrage_checks` |
| volatility_models.rs | 667, 675, 677, 683, 689, 695, 759, 767, 769, 775, 781, 787 | FX delta surface pillars | Covered | `five_point_smile_evaluates_and_clamps_wings`, `three_point_smile_evaluates_and_roundtrips_delta` |
| volatility_models.rs | 834 | Flat-smile variance replication | Covered | `coarse_grid_replication_is_accurate_and_continuous_across_strikes`, `flat_variance_does_not_depend_on_the_quoted_range`, `test_carr_madan_atm_flat_vol` |
| volatility_models.rs | 132–133, 453, 497, 502, 558, 739 | Volatility ranges and skew direction | Delete | Weaker than the reference comparison beside each line. For the batch of 64 FX queries only the range is checked. |
| volatility_models.rs | 147, 272–276, 350, 408, 454, 510, 563, 605–607, 609, 703, 793, 855 | Repeated call returns the same bits | Delete | A pure function called twice on the same input. Any seed and scratch buffer are reset first, so it guards nothing and states no value. |
| volatility_models.rs | 445 | Finite result with the expected sign | Delete | Sign of any correct result; the reference comparison beside it is stronger. Keep a finiteness check if wanted. |
| volatility_models.rs | 131, 137, 209, 305, 363, 443–444, 446, 495–496, 503, 645–646, 662, 738, 754 | Shape, counts, configuration and finite output | Stays | |

#### calibration

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| calibration.rs | 218 | deposit discount factors by date | Covered | `discount_curve_bootstrap_is_order_independent`, `test_residual_normalization_invariance` |
| calibration.rs | 420, 423–424 | FRA PV and DV01 on the calibrated market | Covered | `golden_pricing_fixtures_bloomberg`, `golden_pricing_fixtures_quantlib` (slow tier only) |
| calibration.rs | 418 | result count | Stays | |
| credit_calibration.rs | 193 | CDS survival by date across tenors, distress, upfront and bumps | Covered | `example_03_single_name_hazard_composes_on_initial_market`, `hazard_curve_cds_survival_and_repricing`, `hazard_calibration_handles_extreme_high_spread`, `hazard_calibration_upfront_reprices_to_zero_clean_pv`, `conventional_spreads_fit_flat_model_upfronts_and_replay_as_term_par`, `source_cache_shares_identity_across_bucket_order_and_zero_bumps`, `source_cache_concurrent_distinct_and_duplicate_bumps_solve_b_plus_one`, `parallel_cs01_uses_the_configured_credit_spread_bump` |
| credit_calibration.rs | 289 | largest residual within the report tolerance | Covered | `test_for_type_with_tolerance_success`, `test_for_type_with_tolerance_fails_exceeds_tolerance` |
| credit_calibration.rs | 347 | one-year OIS factor under the CDX market | Covered | `example_01_usd_discount_builds_queryable_curve` |
| credit_calibration.rs | 381–382, 390 | base correlations at each detachment, monotone | Covered | `example_05_cdx_base_correlation_builds_queryable_curve` |
| credit_calibration.rs | 395, 399 | calibrated correlation is written back to the credit index | Covered | `solve_returns_refreshed_index_and_requires_the_index`, `base_correlation_step_builds_curve_and_reprices_settlement_quoted_trades` |
| credit_calibration.rs | 609 | CDX option volatility surface | Covered | `example_06_cdx_index_vol_builds_queryable_surface` |
| credit_calibration.rs | 715 | SABR fits at 41 held-out strikes, free and pinned | Covered | `prepared_sabr_fits_match_independent_quotes_and_report_work` |
| credit_calibration.rs | 761 | SABR formula volatility | Covered | `sabr_preparation_matches_independent_expansion_grid`, `golden_sabr_fixtures_from_existing_json_files` |
| credit_calibration.rs | 380 | fallback correlations equal the authored 20-24% input | Delete | Restates correlations the bench itself authored; no solve is involved. |
| credit_calibration.rs | 73, 267, 277–286, 288, 300, 310–311, 318–319, 377, 471, 605–607, 692 | success, step, quote and residual counts, finite report fields; curve, grid, quote-set sizes and echoed vol grid | Stays | |
| credit_cs01_pricing.rs | 128, 130, 143, 591 | CDS, index, option and tranche PV, CS01, DV01 and buckets | Covered | `bucketed_cs01_quote_uses_each_off_grid_replay_pillar_once`, `test_cds_dv01_recalibrates_hazard_on_bumped_discount_market`, `test_bucketed_cs01_reconciles_with_parallel_under_cds_convention`, `dv01_rebootstraps_calibrated_index_hazard_from_unchanged_spreads`, `golden_pricing_fixtures_quantlib`, `golden_pricing_fixtures_bloomberg`, `rate_buckets_reconcile_with_hazard_replay`, `rate_buckets_reconcile_with_hazard_replay`, `rate_buckets_reconcile_with_hazard_replay`, `rate_buckets_reconcile_with_hazard_replay`, `test_parallel_cs01_reconciles_with_bucketed_cs01`, `valuation_value_preserves_selected_pricer`, `spread_risk_is_reported_per_hazard_curve_and_quote_pillar`, `rate_risk_by_key_depends_on_whether_the_hazard_curve_is_refitted`, `option_greeks_match_a_worksheet_that_refits_the_par_spreads` |
| credit_cs01_pricing.rs | 495–496 | shared source replay equals standalone pricing | Covered | `dependency_replay_shares_one_source_and_twenty_four_targets_across_positions` |
| credit_cs01_pricing.rs | 886 | tranche jump to default | Covered | `jump_is_the_payout_plus_the_change_in_value_of_what_remains` |
| credit_cs01_pricing.rs | 887 | tranche par spread | Covered | `par_spread_reprices_both_sides_to_zero`, `golden_pricing_fixtures_published` |
| credit_cs01_pricing.rs | 134, 167, 423, 453, 578, 633 | finite measures, bucket counts, single-curve and calibrated preconditions | Stays | |
| df_bootstrap.rs | 86 | two-year OIS factor | Covered | `usd_isda_ois_bootstrap_matches_spot_normalized_annual_cashflows`, `discount_curve_bootstrap_is_order_independent`, `ois_bootstrap_pays_annual_coupons_after_the_payment_lag` |
| df_bootstrap.rs | 77 | calibration succeeds | Stays | |
| fwd_curve.rs | 68 | calibration succeeds | Stays | |
| global_calibration.rs | 287, 312 | discount factors from the global solve | Covered | `usd_isda_ois_bootstrap_matches_spot_normalized_annual_cashflows`, `discount_curve_bootstrap_is_order_independent`, `discount_curve_swap_repricing`, `discount_curve_global_solve_smoke`, `test_bloomberg_usd_ois_calibration_accuracy` |
| global_calibration.rs | 327 | survival probabilities, global and bootstrap | Covered | `hazard_calibration_global_solve_sqrt_time_recovers_segment_intensities` |
| sabr_slice.rs | 84 | flat 20% quotes give a flat 20% surface | Covered | `example_08_equity_vol_surface_builds_queryable_surface` |
| sabr_slice.rs | 77, 79–80, 95 | calibration succeeds; surface grid equals the requested grid | Stays | |
| support/checked_calibration.rs | 9, 14–15 | calibration and every step succeed | Stays | |
| support/fras.rs | 34 | quoted FRA rates are repriced | Covered | `example_02_usd_3m_forward_builds_queryable_curve`, `forward_curve_fra_repricing`, `multiple_forward_deposits_use_distinct_end_parameters_and_df_residuals` |
| support/ois.rs | 18 | OIS discount factors at quoted dates | Covered | `usd_isda_ois_bootstrap_matches_spot_normalized_annual_cashflows`, `discount_curve_bootstrap_is_order_independent`, `ois_bootstrap_pays_annual_coupons_after_the_payment_lag` |

#### econ

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| econ.rs | 108–110 | wild cluster replications, exceedances and standard error | Covered | `wild_cluster_matches_offset_refits_and_dense_cr1` |
| econ.rs | 211, 228 | bridge mean and conditional VAR path | Covered | `september_bridge_and_guided_path_match_numpy_least_squares` |
| econ.rs | 245, 261 | ARDL coefficient and simulated median | Covered | `ardl_predict_and_simulate_ardl_compose_on_borrower_fixture` |
| econ.rs | 207–208, 242 | history lengths and last period | Stays | |
| econ/estimation.rs | 83–84, 86 | lagged sample rows, values and reasons | Covered | `exact_period_lags_match_the_shared_five_date_corpus`, `selection_uses_both_inclusive_cutoffs_and_preserves_input_provenance` |
| econ/quantile_prediction.rs | 54 | quantile predictions by row | Covered | `one_design_predicts_all_deciles_and_rejects_late_invalid_coefficients`, `unique_fits_objectives_and_holdout_predictions_match_r_quantreg` |
| econ/quantile_prediction.rs | 51–52 | prediction dimensions | Stays | |
| econ/research.rs | 42, 61 | local-level covariance after unobserved rows, filtered mean | Covered | `local_level_mask_does_not_condition_on_placeholders` |
| econ/research.rs | 53, 118 | principal-component singular values | Covered | `centered_rank_one_and_standardized_panel_preserve_units`, `rank_one_has_known_sample_variance_and_reconstruction` |
| econ/research.rs | 65 | seasonal ARIMA two-step forecast variance | Covered | `fixed_ar_preserves_state_and_shock_uncertainty` |
| econ/research.rs | 73 | seasonal adjustment forecast | Covered | `quarterly_filters_and_endpoint_revisions_match_r` |
| econ/research.rs | 82 | Markov next-period probability | Covered | `likelihood_ratio_three_gives_the_prescribed_update_and_next_prior` |
| econ/research.rs | 91 | conditional variance two-step forecast | Covered | `hand_two_step_recursion_and_replacement_news` |
| econ/research.rs | 100 | posterior conditional covariance | Covered | `simulation_draws_recover_the_normal_posterior_and_monte_carlo_error` |
| econ/research.rs | 109 | mixed-frequency monthly stock-flow value | Covered | `fixed_forecasts_and_responses_reproduce_stage_nine_scalar_var`, `stock_flow_and_average_close_on_quarter_ends`, `mixed_releases_condition_every_path_and_match_gaussian_quantiles` |
| econ/research.rs | 127 | vintage bridge growth estimate | Covered | `frozen_quarterly_growth_estimates_match_first_release_scores` |
| econ/research.rs | 137 | AR spectrum variance | Covered | `ar_density_matches_r_conditional_lm` |
| econ/research.rs | 146 | ARDL bounds long-run coefficient | Covered | `fitted_levels_and_error_correction_predictions_match_r` |
| econ/research.rs | 155 | VAR corrected covariance | Covered | `noncommuting_lags_system_diagnostics_and_joint_path_match_independent_r` |
| econ/research.rs | 164 | separated shock impact | Covered | `diagonalization_recovers_mixed_shocks_in_original_units` |
| econ/research.rs | 176 | panel VAR covariance | Covered | `bootstrap_and_fevd_reestimate_complete_issuer_copies` |
| econ/research.rs | 185 | matched forecast origins | Covered | `frozen_scale_decomposition_and_nested_comparison` |
| econ/research.rs | 194 | GSADF bubble statistic | Covered | `published_exuber_weekly_dax_benchmark`, `expanding_and_backward_paths_match_every_r_window_maximum` |
| econ/research.rs | 198 | cointegrated VAR long-run impact | Covered | `trend_and_spread_innovations_have_the_expected_signs_and_long_run_limit` |
| econ/research.rs | 201 | forecast error variance share | Covered | `one_step_impacts_two_step_shares_and_dated_history` |
| econ/research.rs | 223–224 | penalized regression choice and coefficient | Covered | `selects_on_matured_labels_only_and_predicts_in_input_units` |
| econ/research.rs | 239, 241 | event study matches and mean abnormal return | Covered | `event_window_uses_prior_market_fit_and_mean_clusters`, `exact_trackers_stay_descriptive_but_resolved_events_match_r` |
| econ/research.rs | 257–258 | issuer and residual variance components | Covered | `balanced_and_population_means` |
| econ/research.rs | 271, 273 | competing-risk counts and log likelihood | Covered | `multinomial_without_predictor_variation_uses_closed_form_mle` |
| econ/research.rs | 284–285 | panel projection effects at two horizons | Covered | `matches_panel_dummy_fit_and_whole_date_scores` |
| econ/research.rs | 297 | dynamic factor log likelihood | Covered | `mixed_frequency_em_matches_joint_gaussian_reference` |
| econ/research.rs | 312–314 | dynamic regression variance and prediction | Covered | `exposure_matches_batch_conditional_gaussian` |
| econ/research.rs | 323–325 | Bayesian VAR forecasts and predictive score | Covered | `independent_sequential_student_reference`, `predictive_draws_match_posterior_moments_and_recursion` |
| econ/research.rs | 41, 222, 255, 282, 295, 310, 326–328 | lengths, counts, finite and available outputs | Stays | |
| econ/shared.rs | 28–29 | matrix solve rank and residual | Covered | `original_spectrum_solution_inverse_and_cholesky_agree_with_lapack` |
| econ/shared.rs | 54–55 | bounded minimum objective and gradient | Covered | `constrained_exposure_matches_the_kkt_solution_and_r` |
| econ/shared.rs | 69–71 | active-set objective, multiplier and gradient | Covered | `constrained_exposure_matches_the_kkt_solution_and_r`, `active_face_checks_both_sides_with_correlated_exposures` |
| econ/shared.rs | 95 | third random stream first innovation | Covered | `consecutive_indices_reproduce_standalone_streams_and_numpy_pairs` |
| econ/shared.rs | 119–120 | Gaussian moments by quadrature | Covered | `correlated_gaussian_moments_and_refinement` |
| econ/shared.rs | 92–93 | draw failures and outcome count | Stays | |
| econ/sparse_io.rs | 68–69 | Leontief inverse elements | Covered | `asymmetric_network_shocks_and_linkages` |
| econ/sparse_io.rs | 90, 96, 100 | sparse totals and values, direct and adjoint | Covered | `dense_and_blocked_sparse_solutions_match_independent_lapack_controls`, `adjoint_aggregation_handles_both_orientations` |
| econ/sparse_io.rs | 97–98 | aggregation route used and values omitted when asked | Stays | |
| econ/structural.rs | 70 | equilibrium residual is zero | Covered | `analytic_levels_require_residual_and_open_domain` |
| econ/structural.rs | 83–84 | policy solution stationary with the expected impact | Covered | `two_sided_scalar_selects_the_stable_quadratic_root`, `new_keynesian_monetary_rules_match_independent_impact_controls`, `boundary_diagnostics_do_not_move_the_stability_cutoff` |
| econ/structural.rs | 106–107 | simulated state and reconstruction error | Covered | `propagation_separates_the_initial_state_from_innovation_history` |
| econ/structural.rs | 125–126 | household consumption and assets in equilibrium | Covered | `equilibrium_matches_direct_joint_transition_and_euler_bisection` |
| econ/structural.rs | 129 | first-date consumption after a transfer | Covered | `fake_news_matches_explicitly_resolved_news_at_each_date`, `heterogeneous_households_use_the_declared_transfer_date` |
| econ/structural.rs | 127 | path length | Stays | |

#### valuations

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| bucketed_risk.rs | 321, 325 | Bucket ladder and its total are not zero | Covered | `fixed_bond_dv01_matches_full_repricing_in_every_bucket`, `test_quoted_credit_bond_cs01_nonzero_and_matches_unquoted`, `test_bucketed_dv01_per_curve` |
| bucketed_risk.rs | 332 | Bucket sum equals reported bucketed DV01 or CS01 total | Covered | `test_bucketed_dv01_sums_to_parallel`, `test_bucketed_dv01_per_curve`, `test_bucketed_cs01_consistency`, `test_bucketed_cs01_reconciles_with_parallel_under_cds_convention` |
| bucketed_risk.rs | 419 | Fixed, floating and callable bond PV is positive | Covered | `external_quantlib_parity_vanilla_bond_npv_and_dv01`, `test_callable_bond_basic`, `golden_pricing_fixtures_quantlib`. The floater value rests on the slow golden `usd_floating_5y_risk_free_quantlib` |
| bucketed_risk.rs | 421 | Callable PV is below the same bullet bond PV | Covered | `callable_and_putable_holder_values_use_the_configured_rate_model`, `call_friction_raises_callable_price_toward_straight` |
| bucketed_risk.rs | 822 | Quoted credit bond CS01 is negative | Covered | `test_cs01_negative_for_long_bond`, `test_quoted_credit_bond_cs01_nonzero_and_matches_unquoted` |
| bucketed_risk.rs | 298–300, 307, 320, 326, 843 | Input is the intended contract; output is present, USD, finite | Stays | |
| cashflow_generation.rs | 125, 127 | Dated cashflows are in order and not before valuation | Covered | `test_irs_cashflow_dates_ordered`, `test_fixed_rate_cashflows` |
| cashflow_generation.rs | 161, 166 | Bond flows include principal and coupons | Covered | `half_and_double_sized_bullets_rebuild_coupons_and_principal` |
| cashflow_generation.rs | 211–212 | Payer swap has negative and positive flows | Covered | `test_irs_pay_fixed_cashflow_signs` |
| cashflow_generation.rs | 265 | Schedule builder returns flows in date order | Covered | `ordering_invariants_within_date` |
| cashflow_generation.rs | 275 | Each 5 percent semi-annual 30/360 coupon is 25,000 | Covered | `coupon_amount_fixed_values`, `half_and_double_sized_bullets_rebuild_coupons_and_principal` |
| cashflow_generation.rs | 309 | cash_total of fifty 1,000 flows is 50,000 | Covered | `tier1_cash_total_exact_decimal_and_empty` |
| cashflow_generation.rs | 124, 128–129, 206, 256, 258, 271–272, 303, 308 | Input is the intended contract; output is present, USD, finite | Stays | |
| composite_pricing.rs | 309 | Nested composite value when one leg repeats at every depth | Covered | `identical_leaf_quotes_share_only_with_matching_inherited_settings` |
| composite_pricing.rs | 134 | Flat composite value equals net of its legs | Covered | `flat_books_validate_and_price_one_time_per_leg`, `fixed_composite_values_and_decomposes` |
| composite_pricing.rs | 163–164, 166 | Each primitive path has its id, quantity and value | Covered | `registered_child_valuation_counts_by_depth`, `fixed_composite_values_and_decomposes` |
| composite_pricing.rs | 174–175, 178–179 | Primitive aggregates report net and gross quantity and value | Covered | `nested_composites_report_net_and_gross_repeated_primitives`, `overlapping_composite_and_direct_positions_report_net_and_gross` |
| composite_pricing.rs | 277 | Nested composite value equals the sum of distinct leaves | Covered | `registered_child_valuation_counts_by_depth`, `nested_pricing_applies_each_shock_once_and_revalidates_edits` |
| composite_pricing.rs | 289 | Nested composite delta per leaf equals its quantity | Covered | `registered_child_valuation_counts_by_depth`, `nesting_does_not_hide_qualified_equity_delta` |
| composite_pricing.rs | 133, 157–159, 165, 167–168, 176–177, 279, 281–282, 284, 308 | Input is the intended contract; output is present, USD, finite | Stays | |
| fd_greeks.rs | 312 | Finite-difference vanna equals the fixed stencil reference | Covered | `context_bump_vanna_consumer_matches_fixed_stencil_reference` |
| fd_greeks.rs | 181–183, 192, 212, 247–248, 283, 305–306, 311, 313 | Input is the intended contract; output is present, USD, finite | Stays | |
| fourier_var_pricing.rs | 158, 160 | Taylor VaR is a loss; largest multi-tenor P&L is a gain | Covered | `test_taylor_method_matches_full_revaluation_small_shifts`, `var_result_reports_losses_as_negative` |
| fourier_var_pricing.rs | 162 | Expected shortfall is at or beyond VaR | Covered | `test_var_result_from_distribution`, `var_result_reports_losses_as_negative`, `test_hvar_via_metrics_framework` |
| fourier_var_pricing.rs | 169 | P&L distribution is sorted ascending | Covered | `taylor_distinguishes_rate_grids_and_clears_shifts_between_scenarios`, `test_var_result_from_distribution` |
| fourier_var_pricing.rs | 131–132, 136–137, 153–155, 163 | Input is the intended contract; output is present, USD, finite | Stays | |
| support/equity_mc.rs | 14–15 | Input is the intended contract; output is present, USD, finite | Stays | |
| support/variance.rs | 54 | Qualified dates follow the publication phase | Covered | `prepared_schedule_handles_forward_first_close_seasoned_and_complete`, `publication_and_scenario_suffix_preserve_exact_observation_dates` |
| support/variance.rs | 93 | Discharged variance claim has no settlement flow | Covered | `residual_cash_and_discharge_need_evidence_in_the_settlement_currency`, `fx_observation_and_claim_evidence_are_mandatory` |
| support/variance.rs | 96, 98–99, 101–103 | Settlement flow: one, kind, date, source, cutoff and authority | Covered | `fixed_cash_preserves_currency_side_and_observation_authority`, `released_fx_swap_has_one_fixed_payment_and_only_domestic_discount_risk` |
| support/variance.rs | 77 | Input is the intended contract; output is present, USD, finite | Stays | |
| validator_cache.rs | 31, 39 | Input is the intended contract; output is present, USD, finite | Stays | |

#### valuations/credit

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| cds_index_pricing.rs | 51, 127–128, 142, 170–171, 197, 205, 224, 232 | Input is the intended contract; output is present, USD, finite | Stays | |
| cds_option_pricing.rs | 35 | CDS option PV is finite and not negative | Covered | `intrinsic_lower_bound_holds` |
| cds_option_pricing.rs | 271 | CDS option implied volatility returns the input 0.30 | Covered | `test_implied_vol_convergence_atm`, `test_implied_vol_round_trip` |
| cds_option_pricing.rs | 34, 161–162, 180–181, 218, 240, 284–285 | Input is the intended contract; output is present, USD, finite | Stays | |
| cds_pricing.rs | 87–89, 96, 121–122 | Input is the intended contract; output is present, USD, finite | Stays | |
| cds_tranche_pricing.rs | 679, 707 | 0-3% tranche PV equals independent Gaussian reference | Covered | `tranche_value_correlation_delta_and_rate_risk_match_a_pool_model` |
| cds_tranche_pricing.rs | 1102 | Prepared tranche price equals direct price | Covered | `prepared_tranche_snapshots_market_and_reuses_only_correlation_inputs` |
| cds_tranche_pricing.rs | 1128 | Reused prepared tranche equals fresh one after correlation change | Covered | `prepared_attachment_cache_tracks_effective_interpolated_correlation` |
| cds_tranche_pricing.rs | 39–40, 544, 649, 739, 775, 811, 882, 931, 1045, 1057–1058 | Input is the intended contract; output is present, USD, finite | Stays | |

#### valuations/equity

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| equity_exotics_pricing.rs | 73–74, 138–139 | Input is the intended contract; output is present, USD, finite | Stays | |
| equity_pricing.rs | 361 | Spot equity PV is quantity times price | Covered | `test_equity_pricer_from_market_data` |
| equity_pricing.rs | 581 | Option evaluations per expiry for three strike grids | Covered | `work_counts_include_the_forward_node_and_the_refinement` |
| equity_pricing.rs | 627 | One-sided strike grid is rejected | Covered | `one_sided_strike_grids_are_rejected`, `one_sided_strike_grid_returns_validation_error`, `replication_rejects_a_strike_grid_below_the_forward` |
| equity_pricing.rs | 675 | Realized fraction is 0 before and 0.5 after release | Covered | `same_day_opening_requires_a_release_and_keeps_live_spot_separate`, `seasoned_mtm_uses_settlement_observation_weighting` |
| equity_pricing.rs | 702 | Missing official close is an error naming series and date | Covered | `test_realized_variance_rejects_missing_exact_observation` |
| equity_pricing.rs | 713 | Historical prices return the two official closes | Covered | `test_get_historical_prices_filters_by_as_of_date` |
| equity_pricing.rs | 788 | DV01 of fixed unpaid equity variance settlement | Covered | `fixed_equity_settlement_retains_discount_risk_only` |
| equity_pricing.rs | 359–360, 390–391, 402–403, 420, 428–429, 551–552, 566, 572, 574, 640, 829, 837–838, 888–890, 896, 904–905 | Input is the intended contract; output is present, USD, finite | Stays | |
| option_pricing.rs | 202, 238 | European equity option PV equals QuantLib | Covered | `test_bs_call_price_matches_reference`, `golden_pricing_fixtures_quantlib` |
| option_pricing.rs | 240 | European option Greeks equal QuantLib | Covered | `test_all_greeks_computed_together`, `golden_pricing_fixtures_quantlib` |
| option_pricing.rs | 269, 271 | 24M American and European PV and Greeks equal references | Covered | `tree_greeks_match_quantlib_leisen_reimer_references`, `test_all_greeks_computed_together`, `golden_pricing_fixtures_quantlib` (nonzero rate and yield: slow tier only) |
| option_pricing.rs | 294 | A smaller Greek menu gives the bundle Greeks | Covered | `tree_greeks_match_quantlib_leisen_reimer_references`, `native_greeks_cache_is_scoped_to_market_and_theta_horizon`, `npv_and_greeks_match_pricer_outputs` |
| option_pricing.rs | 331 | PV returned beside bucketed vega | Covered | `test_bs_call_price_matches_reference`, `golden_pricing_fixtures_quantlib` |
| option_pricing.rs | 332, 358 | Bucketed vega total and 20 node values | Covered | `test_bucketed_vega_reports_raw_total_and_residual` |
| option_pricing.rs | 190–192, 201, 221–223, 237, 309–311, 328, 342 | Input is the intended contract; output is present, USD, finite | Stays | |
| private_markets_fund_pricing.rs | 216 | American waterfall rows carry their deal id | Covered | `american_tracks_carry_independently_by_deal` |
| private_markets_fund_pricing.rs | 221, 224, 232, 234–235 | LP cashflows match fund events in date, sign and contribution amount | Covered | `test_lp_cashflows_via_ledger` |
| private_markets_fund_pricing.rs | 202–203, 207, 213, 298, 315 | Input is the intended contract; output is present, USD, finite | Stays | |

#### valuations/exotics

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| commodity_pricing.rs | 421 | Commodity Asian call equals the stored reference | Covered | `commodity_asian_b4_numerical_panel` |
| commodity_pricing.rs | 218–219, 227–228, 260–262, 270–271, 304–306, 314–315, 353–355, 369–370, 372, 420, 469–472, 546–549, 618–619, 628–629, 693–695, 704–705, 732, 793–798, 802, 867–871, 875, 883–884, 946–951 | Input is the intended contract; output is present, USD, finite | Stays | |
| mc_exotics_pricing.rs | 182 | Seeded Asian Monte Carlo price equals the stored value | Covered | `arithmetic_asian_call_cv_price_scales_with_notional`, `arithmetic_asian_put_cv_price_scales_with_notional`, `asian_mc_performance_accuracy_panel`, `golden_pricing_fixtures_quantlib` (seasoned case: slow tier only) |
| mc_exotics_pricing.rs | 162–164, 181, 204–205, 273, 380–382, 396–397, 399 | Input is the intended contract; output is present, USD, finite | Stays | |
| rate_exotics_pricing.rs | 209, 213 | Reported path counts equal the HW1F configuration | Covered | `price_dyn_returns_mc_measures`, `equal_simulation_budgets_count_antithetic_pairs_once` |
| rate_exotics_pricing.rs | 217 | Reported Monte Carlo standard error is not negative | Delete | True by construction, runs only when FQ_BENCH_CAPTURE=1, and equal_simulation_budgets_count_antithetic_pairs_once checks two exact standard errors. |
| rate_exotics_pricing.rs | 160–161, 259–261, 267, 338–340, 366–367, 371–372, 382, 420–421, 425–426, 441, 479–480, 484–485, 500, 534–535, 539–540, 555 | Input is the intended contract; output is present, USD, finite | Stays | |

#### valuations/fixed-income

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| bond_future_bench.rs | 47, 238 | Bond future NPV against an offline USD mark | Covered | `npv_marks_contracts_from_the_entry_price_in_either_direction`, `model_price_and_npv_use_the_special_repo_curve` |
| bond_future_bench.rs | 55, 61, 83 | Parallel and bucketed DV01 against offline values | Covered | `test_bond_future_dv01_calculation` |
| bond_future_bench.rs | 58 | Theta is zero at a held futures mark | Covered | `theta_matches_held_market_repricing_across_ctd_coupon` |
| bond_future_bench.rs | 190 | Conversion factor 0.9171 | Covered | `factors_match_the_current_cme_worked_examples` |
| bond_future_bench.rs | 215 | Fair futures price from the CTD forward | Covered | `model_price_without_an_interim_coupon` |
| bond_future_bench.rs | 35–36, 48, 77 | Currency, finite and present; Shape, fixture terms and preconditions | Stays | |
| bond_pricing.rs | 227 | Par bond monthly Street YTM equals 5% coupon | Covered | `test_ytm_monthly_par_bond_equals_coupon` |
| bond_pricing.rs | 33–34, 43, 51, 433, 438–439, 470, 507, 651–652, 657, 661 | Currency, finite and present; Shape, fixture terms and preconditions | Stays | |
| bond_rates_credit.rs | 183 | Quoted bond bucketed DV01 above 1 | Covered | `quoted_risk_metrics_share_one_spread_solve_in_any_order` |
| bond_rates_credit.rs | 188, 191 | Implicit and explicit OAS menus give identical value and risk | Covered | `quoted_risk_metrics_share_one_spread_solve_in_any_order`, `quoted_credit_risk_matches_the_same_bond_quoted_by_oas_in_every_menu_order` |
| bond_rates_credit.rs | 97–98, 104, 111, 126–127, 146–148 | Currency, finite and present; Shape, fixture terms and preconditions | Stays | |
| convertible_pricing.rs | 477 | ATM convertible parity is 1.0 | Covered | `test_parity_metric` |
| convertible_pricing.rs | 210–211, 223, 298, 369, 397, 446, 475 | Currency, finite and present; Shape, fixture terms and preconditions | Stays | |
| fi_misc_pricing.rs | 316 | Revolver without reset fixings is rejected | Covered | `test_seasoned_facility_without_fixings_errors` |
| fi_misc_pricing.rs | 556, 739 | Agency MBS Monte Carlo OAS inside [-0.10, 0.20] | Covered | `oas_metric_reports_monte_carlo_oas_not_static_zspread` |
| fi_misc_pricing.rs | 747, 749 | Seasoned MBS loan age in months | Covered | `mc_oas_projects_prepayment_from_actual_pool_seasoning` |
| fi_misc_pricing.rs | 756 | 15 day stated delay payment date | Covered | `custom_payment_delay_uses_day_of_month_rule_with_usny_roll` |
| fi_misc_pricing.rs | 760 | GNMA I payment date rolls over weekend and holiday | Covered | `agency_payments_follow_the_accrual_month_and_banking_calendar` |
| fi_misc_pricing.rs | 53–54, 59, 67, 740, 742–745, 754 | Currency, finite and present; Shape, fixture terms and preconditions | Stays | |
| inflation_linked_bond_pricing.rs | 129, 204 | PV positive | Delete | Sign of any correct long bond PV. |
| inflation_linked_bond_pricing.rs | 172 | Real duration positive | Delete | Sign of any correct result. |
| inflation_linked_bond_pricing.rs | 97–98, 107–108, 130–132, 155, 205–206, 211–212 | Shape, fixture terms and preconditions; Currency, finite and present; Requested value present | Stays | |
| merton_mc_pricing.rs | 48–49 | Standard error non-negative, default rate in [0,1] | Delete | Any correct Monte Carlo result has these bounds. The merton_mc goldens check price against the closed form. |
| merton_mc_pricing.rs | 46, 51 | Currency, finite and present; Shape, fixture terms and preconditions | Stays | |
| metrics.rs | 291 | Par bond monthly Street YTM equals coupon | Covered | `test_ytm_monthly_par_bond_equals_coupon` |
| metrics.rs | 293 | Joint yield and risk menu equals standalone metrics | Covered | `street_slots_share_one_maturity_clock_across_yield_and_risk` |
| metrics.rs | 71 | Bond PV finite and positive | Delete | Sign of any correct long bond PV; keep the finite half if wanted. |
| metrics.rs | 70, 72, 79, 185, 247, 249 | Currency, finite and present; Shape, fixture terms and preconditions | Stays | |

#### valuations/fx

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| fx_exotics_pricing.rs | 422 | Breached down-and-out FX barrier without rebate is worth zero | Covered | `knocked_out_fx_barrier_prices_without_vol_surface` |
| fx_exotics_pricing.rs | 644–645 | Missing official opening is a validation error with series and date | Covered | `fx_rejects_missing_first_or_interior_official_fixings_and_foreign_revision` |
| fx_exotics_pricing.rs | 756–757 | One-sided strike grid is a validation error | Covered | `one_sided_strike_grid_returns_validation_error` |
| fx_exotics_pricing.rs | 776 | FX variance swap rejects work above the option cap | Covered | `dense_long_forward_schedule_rejects_before_replication`, `replication_work_cap_bounds_eval_product` |
| fx_exotics_pricing.rs | 838 | Realized fraction follows the publication phase | Covered | `unpublished_final_fix_does_not_change_completed_fx_returns`, `released_fx_swap_has_one_fixed_payment_and_only_domestic_discount_risk` |
| fx_exotics_pricing.rs | 868 | DV01 of fixed unpaid FX variance settlement | Covered | `released_fx_swap_has_one_fixed_payment_and_only_domestic_discount_risk` |
| fx_exotics_pricing.rs | 629 | 2Y FX variance PV is near the continuous strip value | Delete | Weaker duplicate: the next line checks the same two results at 1e-5 through support/variance.rs:78, which is marked reproduce. |
| fx_exotics_pricing.rs | 361–363, 371–372, 400–402, 405, 419–420, 443–446, 454–455, 477–480, 488–489, 512–514, 522–523, 576–577, 717, 917–921, 929–930 | Input is the intended contract; output is present, USD, finite | Stays | |
| fx_pricing.rs | 294 | Exercised FX option delta is the discounted foreign delivery | Covered | `exercised_exchange_retains_signed_delivery_risk_without_volatility` |
| fx_pricing.rs | 295–296, 299 | Exercised option: zero gamma and vega, live theta and rhos | Covered | `exercised_exchange_retains_signed_delivery_risk_without_volatility` |
| fx_pricing.rs | 108, 116–117, 159–160, 168–169, 199–200, 209–210, 236–237, 246–247, 325–326, 340–341, 343, 363–365, 373–374 | Input is the intended contract; output is present, USD, finite | Stays | |

#### valuations/rates

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| cms_pricing.rs | 165–166, 175–176, 194–195, 204–205, 253, 262–263, 285–286, 295–296 | Shape, fixture terms and preconditions; Currency, finite and present | Stays | |
| future_option_pricing.rs | 108 | European Black-76 cash option PV | Covered | `futures_style_value_is_pnl_against_reference_quote`, `golden_pricing_fixtures_quantlib` |
| future_option_pricing.rs | 243 | American fixed-date cash option equals European PV | Covered | `fixed_date_cash_american_matches_european_and_recorded_exercise`, `golden_pricing_fixtures_quantlib` |
| future_option_pricing.rs | 69–70, 74–78, 97–99, 109, 125, 129, 145, 227, 231–232, 241–242 | Shape, fixture terms and preconditions; Currency, finite and present | Stays | |
| inflation_pricing.rs | 163 | Inflation cap and floor PV positive | Delete | Sign of any correct option value. |
| inflation_pricing.rs | 130–133, 164–168 | Currency, finite and present; Shape, fixture terms and preconditions | Stays | |
| linear_rates.rs | 445, 453–454, 474, 482–483, 499, 507–508, 524, 533–534, 554, 568–569, 571, 591, 599–600, 613–614, 622–623 | Shape, fixture terms and preconditions; Currency, finite and present | Stays | |
| mc_pricing.rs | 104 | Capture run replays the preflight PV | Covered | `public_lsmc_counts_pricing_estimators_and_preserves_seed_determinism` |
| mc_pricing.rs | 133–134 | LSMC confidence interval brackets PV | Covered | `public_lsmc_counts_pricing_estimators_and_preserves_seed_determinism` |
| mc_pricing.rs | 131 | Reported seed equals configured seed | Delete | Restates the input. Runs only when capture is on. Compared with: config input. |
| mc_pricing.rs | 132 | LSMC standard error non-negative | Delete | Any correct result. Runs only when capture is on. |
| mc_pricing.rs | 378, 380 | LMM Bermudan PV and standard error positive | Delete | Sign of any correct result. The ignored slow test ccm_lmm_consumer_panel compares paths and PV with independent references. |
| mc_pricing.rs | 35–36, 118, 126–127, 173, 233, 285, 358–360, 369, 371, 379 | Reported path count equals configured paths; Currency, finite and present; Shape, fixture terms and preconditions | Stays | |
| support/irs_metric_reuse.rs | 58–62 | Joint PV, leg PVs, annuity and par rate, term and overnight 5Y | Covered | `golden_pricing_fixtures_quantlib`, `par_rate_uses_the_floating_leg_in_either_request_order`, `leg_metrics_use_the_released_fixing_through_the_final_payment_lag`, `ois_baseline_retained_tenors_match_coupon_and_dv01_references` |
| swap_pricing.rs | 910–913 | OIS fixing export: first and last date, order, series id | Covered | `ois_baseline_compact_export_and_inclusive_fixing_roll` |
| swap_pricing.rs | 1176 | IRS cross gamma -117,652,466 USD | Covered | `cross_gamma_matches_discount_representations_at_both_widths` |
| swap_pricing.rs | 996, 998 | Compound factor and accrual positive | Delete | Any correct projection. |
| swap_pricing.rs | 642–643, 648, 655, 673–674, 717–719, 753–754, 758, 793, 835, 864, 894, 898–899, 909, 918–919, 929, 994–995, 997, 999–1000, 1053, 1084, 1118 | Five-year OIS export size: 10 flows, 5 floating, 1,254 fixings; Currency, finite and present; Shape, fixture terms and preconditions | Stays | |
| swaption_pricing.rs | 291, 479 | European Black swaption PV | Covered | `golden_pricing_fixtures_quantlib`, `test_payer_receiver_prices_match_quantlib`, `swaptions_on_two_sloped_curves_match_quantlib` |
| swaption_pricing.rs | 326 | European SABR swaption PV | Covered | `test_simple_swaption_black_pricer_uses_sabr_dispatch_when_present` |
| swaption_pricing.rs | 401–403, 481, 486, 491 | European delta, gamma, vega | Covered | `physical_risk_matches_individual_measures_in_both_orders` |
| swaption_pricing.rs | 404 | European theta, one day roll | Covered | `test_theta_matches_one_day_rolled_reprice` |
| swaption_pricing.rs | 471, 475–476 | Joint risk menu equals standalone value and metrics | Covered | `physical_risk_matches_individual_measures_in_both_orders`, `bermudan_joint_risk_matches_standalone_requests` |
| swaption_pricing.rs | 503, 505, 510 | Bermudan Hull-White PV, delta and DV01 | Covered | `bermudan_joint_risk_matches_standalone_requests`, `golden_pricing_fixtures_quantlib` |
| swaption_pricing.rs | 548 | Forward swap rate | Covered | `test_forward_swap_rate_includes_first_multicurve_float_period`, `swaptions_on_two_sloped_curves_match_quantlib` |
| swaption_pricing.rs | 583 | Physical swap annuity | Covered | `test_payer_receiver_parity_diagnostics`, `swaptions_on_two_sloped_curves_match_quantlib` |
| swaption_pricing.rs | 129 | Swaption PV non-negative | Delete | Any correct option value. |
| swaption_pricing.rs | 118–124, 128, 130, 399 | Shape, fixture terms and preconditions; Currency, finite and present | Stays | |
| xccy_pricing.rs | 280–282, 284–287, 318–320, 322–325 | Currency, finite and present; Shape, fixture terms and preconditions | Stays | |

#### valuations/structured-credit

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| cmo_pricing.rs | 32–33, 80, 136 | Currency, finite and present; Shape, fixture terms and preconditions | Stays | |
| structured_credit_pricing.rs | 245 | Waterfall cashflows in date order | Covered | `e2e_cashflows_are_chronologically_ordered`, `deserialization_routes_unsorted_flows_through_canonical_constructor` |
| structured_credit_pricing.rs | 247 | No waterfall cashflow before the valuation date | Covered | `test_clo_generates_cashflows` |
| structured_credit_pricing.rs | 164 | Deal PV positive | Delete | Sign of any correct long PV. |
| structured_credit_pricing.rs | 251 | At least one positive waterfall cashflow | Delete | Any funded deal pays something; tests of the tranche flows check amounts. |
| structured_credit_pricing.rs | 162–163, 169–170, 181–182, 184, 244, 248–249 | Currency, finite and present; Shape, fixture terms and preconditions; Requested value present | Stays | |
| structured_credit_stochastic.rs | 126–128 | Standard error and confidence interval around NPV | Covered | `scenario_collector_small_sample_interval_uses_independent_estimator_count`, `antithetic_std_error_matches_pair_mean_recomputation` |
| structured_credit_stochastic.rs | 114, 165 | Deal NPV positive | Delete | Sign of any correct long PV. |
| structured_credit_stochastic.rs | 135 | Paths with principal not above path count | Delete | A count of a subset. |
| structured_credit_stochastic.rs | 93–94, 102–103, 124, 129, 131–134, 146, 148 | Currency, finite and present; Shape, fixture terms and preconditions | Stays | |

#### portfolio

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| bench_common.rs | 413, 417 | market FX quotes, and a missing pair is an error | Covered | `quote_directions_and_missing_pair`, `cross_currency_conversion_uses_fx_matrix` |
| materialization.rs | 112, 228 | cold p95 under the 1,000 ms gate, valid sample count | Stays | |
| materialization_fixtures.rs | 73–74, 76 | artifact and position counts are usable | Stays | |
| materialization_gate.rs | 34–35 | latency samples exist and are finite | Stays | |
| parallel_thresholds.rs | 70–72 | historical VaR, ES and first position tail share | Covered | `historical_tail_component_es_matches_sorted_serial_fold`, `historical_var_and_es_report_losses_as_negative`, `historical_es_is_invariant_to_empirical_sample_replication`, `historical_report_adds_the_stress_attribution` |
| portfolio_analytics.rs | 110 | desk and root totals of deposits | Covered | `aggregate_by_book_rolls_up_independent_exact_totals`, `test_book_hierarchy_three_levels` |
| portfolio_analytics.rs | 140, 146, 173 | mixed-book root equals reference and portfolio total | Covered | `aggregate_by_book_rolls_up_independent_exact_totals`, `test_book_hierarchy_three_levels`, `aggregate_by_book_reconciles_cent_scale_and_sub_minor_order_invariance` |
| portfolio_analytics.rs | 207–210 | net and gross quantity and value of a deposit | Covered | `overlapping_composite_and_direct_positions_report_net_and_gross`, `primitive_exposures_reconciles_exact_money_and_shared_arc_lots_with_value_portfolio` |
| portfolio_analytics.rs | 290–294 | Brinson-Fachler returns and effects | Covered | `reference_110_bp_decomposes_into_minus_10_minus_160_plus_60_bp` |
| portfolio_analytics.rs | 319 | oversized exact link is rejected | Covered | `project_f64_matches_ieee754_boundaries_and_enforces_size_limit` |
| portfolio_analytics.rs | 452–457 | Campisi carry, treasury, spread and residual | Covered | `campisi_single_period_matches_hand_worked_values`, `campisi_cash_coupon_and_independent_shock_fixture` |
| portfolio_analytics.rs | 508–513 | grid returns and curve, sector, selection effects | Covered | `grid_attribution_matches_hand_derived_values` |
| portfolio_analytics.rs | 570–573 | factor Brinson returns, allocation, selection | Covered | `factor_and_asset_contributions_are_pinned_exactly`, `continuous_factors_match_hand_derived_estimator_output` |
| portfolio_analytics.rs | 618–622 | excess, base and total returns | Covered | `lehman_figure_b2_excess_returns_reproduce_exactly`, `cell_table_averages_multiple_instruments_per_cell` |
| portfolio_analytics.rs | 709–715, 803–804 | linked return dates, count, cumulative, annualised, loss flag | Covered | `linked_return_rounds_display_independently_from_final_loss`, `linked_return_preserves_tiny_return_and_handles_terminal_loss_and_errors`, `linked_return_two_subperiods` |
| portfolio_analytics.rs | 717, 742, 757 | linked return table fields and wire round trip | Covered | `linked_return_rounds_display_independently_from_final_loss`, `linked_return_preserves_tiny_return_and_handles_terminal_loss_and_errors`, `linked_return_table_reports_one_summary_row` |
| portfolio_analytics.rs | 777, 789, 805 | early total loss and false terminal flag are rejected | Covered | `linked_return_preserves_tiny_return_and_handles_terminal_loss_and_errors` |
| portfolio_analytics.rs | 138, 201, 289, 381, 388, 391, 451, 504–505, 617 | book, sector, cell, position counts and base currency | Stays | |
| portfolio_attribution.rs | 65, 70, 75 | deposit P&L and carry | Covered | `test_attribution_carry_theta`, `test_attribution_parallel_rates_shift` |
| portfolio_attribution.rs | 85–86 | EUR deposit FX translation and total P&L | Covered | `test_attribution_fx_translation`, `test_attribution_metrics_based_fx_translation` |
| portfolio_attribution.rs | 62–63 | position count and valid result | Stays | |
| portfolio_cashflows.rs | 59–62 | settled variance swap cash, date, kind | Covered | `aggregate_full_cashflows_carries_a_fixed_unpaid_variance_settlement`, `fixed_equity_settlement_retains_discount_risk_only`, `fixed_cash_preserves_currency_side_and_observation_authority` |
| portfolio_cashflows.rs | 76–77, 119 | EUR deposit interest and principal | Covered | `aggregate_full_cashflows_preserves_kinds_and_position_detail`, `cross_currency_conversion_uses_fx_matrix` |
| portfolio_cashflows.rs | 120–121 | EUR cash converted at the covered-parity forward | Covered | `collapse_converts_1y_eur_flow_with_cip_forward`, `collapse_uses_explicit_discount_curve_ids` |
| portfolio_cashflows.rs | 126–127 | collapse keeps cash-flow kinds | Covered | `full_cashflows_collapse_to_base_by_date_kind_preserves_cfkind` |
| portfolio_cashflows.rs | 47–48, 57 | no issues, summary and settlement counts | Stays | |
| portfolio_margin.rs | 108–109, 112–113 | initial and variation margin, total and per netting set | Covered | `calculate_sums_netting_sets_into_portfolio_totals`, `bilateral_irs_portfolio_margin_reports_simm_and_positive_zero_vm` |
| portfolio_margin.rs | 160–161 | SIMM rates curvature across option expiries | Covered | `curvature_scales_expiries_before_factor_netting_and_ir_uses_hvr`, `simm_detail_matches_independent_v26_worksheet` |
| portfolio_margin.rs | 104–107 | position, netting set and degraded counts | Stays | |
| portfolio_metrics.rs | 56, 68–69, 157, 163 | DV01 per deposit, currency and basis of the total | Covered | `metrics_use_the_valuation_fx_rate`, `direct_curve_risk_combines_a_deposit_and_fixed_bullet`, `golden_pricing_fixtures_quantlib` |
| portfolio_metrics.rs | 58–59, 275 | FX rates recorded on positions | Covered | `cross_currency_conversion_uses_fx_matrix` |
| portfolio_metrics.rs | 121, 128 | mixed-book DV01 total and entity totals | Covered | `metrics_use_the_valuation_fx_rate`, `summable_metrics_scale_with_quantity_and_short_sign`, `golden_pricing_fixtures_quantlib` |
| portfolio_metrics.rs | 282–283 | spread CS01 totals: aggregation rule and currency | Covered | `aggregate_metrics_preserves_first_seen_metric_and_entity_order`, `metrics_use_the_valuation_fx_rate` |
| portfolio_metrics.rs | 47–48, 64, 67, 119, 125, 134, 252–253, 261–262, 284–285, 349, 353, 371 | row, key, entity counts, finite and complete rows; export row counts | Stays | |
| portfolio_optimization.rs | 134, 136 | budget binds with zero slack | Covered | `binding_weight_bounds_are_reported_per_position_and_side` |
| portfolio_optimization.rs | 138–139, 143, 148, 151 | yield-maximal vertex, objective, opening weight and turnover | Covered | `mo19_unfiltered_vwa_objective_with_unit_budget_picks_high_yield`, `optimize_max_yield_with_ccc_limit`, `m9_turnover_slack_uses_actual_turnover` |
| portfolio_optimization.rs | 197–199, 203, 207, 214, 219–220, 254–255 | allocation report echoes the request | Covered | `independent_schemes_match_fixed_references_and_restore`, `restoration_requires_the_full_source_and_matching_reports` |
| portfolio_optimization.rs | 211–212, 215, 218, 226, 231–234, 238, 240, 244, 247, 251, 256–257, 259, 262, 266 | weights, capital, volatility, risk shares and solver diagnostics | Covered | `independent_schemes_match_fixed_references_and_restore` |
| portfolio_optimization.rs | 332, 368 | request survives a wire round trip | Covered | `independent_schemes_match_fixed_references_and_restore` |
| portfolio_optimization.rs | 428 | contradictory report is rejected on restore | Covered | `restoration_requires_the_full_source_and_matching_reports` |
| portfolio_optimization.rs | 477 | unsolvable risk budget reports exhaustion | Covered | `risk_budget_reports_solver_exhaustion_on_near_singular_tight_budget` |
| portfolio_optimization.rs | 504 | covariance larger than the byte limit is rejected | Covered | `covariance_dimension_guard_includes_factorization_and_replay_before_copying` |
| portfolio_optimization.rs | 132–133, 135, 137, 141–142, 191–193, 195 | feasible, complete, expected row counts | Stays | |
| portfolio_valuation.rs | 253 | some positions carry an FX rate | Covered | `cross_currency_conversion_uses_fx_matrix` |
| portfolio_valuation.rs | 427, 597 | positions affected by a changed market factor | Covered | `affected_positions_route_each_curve_to_its_position`, `affected_positions_deduplicates`, `selective_dirty_fractions_match_full_repricing_and_exact_call_counts` |
| portfolio_valuation.rs | 449, 454, 462, 474, 479, 488 | deposit marks, DV01, FX rates and totals after selective repricing | Covered | `golden_pricing_fixtures_quantlib`, `direct_curve_risk_combines_a_deposit_and_fixed_bullet`, `cross_currency_conversion_uses_fx_matrix`, `selective_dirty_fractions_match_full_repricing_and_exact_call_counts`, `selective_fx_change_reprices_only_fx_dependent_instrument_and_refreshes_all_conversions` |
| portfolio_valuation.rs | 502–503, 509–510, 515–519, 522, 528 | selective repricing equals a full valuation | Covered | `selective_dirty_fractions_match_full_repricing_and_exact_call_counts`, `selective_fx_change_reprices_only_fx_dependent_instrument_and_refreshes_all_conversions` |
| portfolio_valuation.rs | 718–719, 723, 738–739, 749, 762, 766, 770–771, 777, 780–783 | shared lots priced once, scaled and totalled | Covered | `shared_lots_price_once_per_market_and_keep_their_own_scale_and_entity` |
| portfolio_valuation.rs | 223, 276, 286, 294, 315, 447 | entity, position, filter counts and match-arm guard | Stays | |
| portfolio_workflows.rs | 180–181, 196 | scenario ids and P&L keys keep order | Covered | `linked_overnight_pnl_matches_independent_revaluation_and_preserves_clean_cash`, `scenario_batch_values_the_base_once_and_reuses_no_op_children` |
| portfolio_workflows.rs | 182, 188–189, 296–297 | scenario P&L per deposit, untouched position is zero | Covered | `scenario_pnl_reconciles_end_to_end`, `scenario_pnl_by_position_reconciles_to_total`, `linked_overnight_pnl_matches_independent_revaluation_and_preserves_clean_cash` |
| portfolio_workflows.rs | 197 | EUR deposit value in USD | Covered | `cross_currency_conversion_uses_fx_matrix` |
| portfolio_workflows.rs | 375, 386 | replayed marks by date | Covered | `replay_pv_and_pnl_computes_daily_and_cumulative` |
| portfolio_workflows.rs | 393 | replayed daily attribution P&L | Covered | `replay_full_attribution_produces_attribution_at_each_step` |
| portfolio_workflows.rs | 163, 174–176, 190, 195, 294–295, 364–365, 373–374, 392 | scenario, position, step counts and nothing degraded or skipped | Stays | |
| sensitivity_simulation.rs | 181–183, 216–219 | repriced P&L grid, zero for unaffected positions | Covered | `test_full_repricing_engine_pnl_profiles_include_center_scenario`, `delta_skips_unaffected_and_profiles_keep_zero_rows`, `delta_and_full_grid_use_requested_bump_width` |
| sensitivity_simulation.rs | 261, 293–294 | curve delta per bp, zero off-diagonal | Covered | `delta_engine_usd_per_basis_point`, `delta_skips_unaffected_and_profiles_keep_zero_rows` |
| sensitivity_simulation.rs | 395–396, 422–423 | factor stress P&L, per position and total | Covered | `test_factor_stress_returns_position_pnl`, `factor_stress_pnl_matches_factor_stress_totals` |
| sensitivity_simulation.rs | 451, 510–511 | factor variance from priced and supplied sensitivities | Covered | `test_analyze_end_to_end_single_factor_with_real_decomposer`, `test_analyze_end_to_end_two_factors_with_real_decomposer` |
| sensitivity_simulation.rs | 579 | equity option delta under a context bump | Covered | `context_bump_factor_consumers_match_scalar_and_series_contracts` |
| sensitivity_simulation.rs | 573–575, 578 | dimensions and finite delta | Stays | |
| support/metric_enrichment.rs | 40, 52, 63 | deposit book total, deposit PV and DV01 | Covered | `golden_pricing_fixtures_quantlib`, `direct_curve_risk_combines_a_deposit_and_fixed_bullet`, `cross_currency_conversion_uses_fx_matrix`, `quantity_scaling_and_entity_totals` |
| support/metric_enrichment.rs | 43–44, 53, 57–60 | failed metric keeps PV and withholds the batch | Covered | `best_effort_withholds_a_failed_batch_without_repricing_the_base`, `withheld_batches_keep_position_order_and_do_not_mask_a_base_failure` |
| support/metric_enrichment.rs | 45, 47 | row and degraded counts | Stays | |
| support/selective.rs | 49–52, 68–70 | only affected positions repriced and result equals fresh valuation | Covered | `linked_overnight_source_shock_matches_full_valuation`, `selective_dirty_fractions_match_full_repricing_and_exact_call_counts` |
| support/selective.rs | 59 | linked overnight swap mark before and after the shock | Covered | `linked_overnight_source_shock_matches_full_valuation` |
| support/selective.rs | 61, 63 | grid change replaces buckets, no change keeps them | Covered | `changing_grid_bump_or_policy_invalidates_even_an_empty_manifest`, `selective_reprice_no_changes_returns_prior` |
| support/selective.rs | 64 | non-empty risk buckets | Stays | |
| support/trace.rs | 94 | USD subtotal of each of 17 product classes | Covered | `golden_pricing_fixtures_quantlib`, `golden_pricing_fixtures_published`, `valuation_value_preserves_selected_pricer`, `period_diagnostics_carry_the_executor_coverage_ratios_and_pool_path`, `rayon_threshold_preserves_order_and_totals` |
| support/trace.rs | 107 | CDS option mark | Covered | `put_call_parity_holds_with_distinct_coupon_and_strike`, `golden_pricing_fixtures_bloomberg`, `golden_pricing_fixtures_quantlib` |
| support/trace.rs | 127, 135 | variance swap mark and DV01 | Covered | `test_npv_before_start_uses_forward_variance_and_discounting`, `annual_flat_quote_risk_includes_carry_and_discount_exactly_once` |
| support/trace.rs | 140, 160 | only requested, supported metrics are present | Covered | `a_metric_list_is_narrowed_per_position_and_the_narrowing_is_reported` |
| support/trace.rs | 158, 162 | American and European option PV, delta, theta | Covered | `golden_pricing_fixtures_quantlib`, `tree_greeks_match_quantlib_leisen_reimer_references`, `leisen_reimer_matches_quantlib_for_all_exercise_styles`, `theta_horizon_follows_theta_period` |
| support/trace.rs | 489, 492–493 | result does not depend on position order | Covered | `assemble_valuation_is_order_invariant_and_reconciles_entities`, `serial_and_parallel_position_evaluation_match_in_logical_order` |
| support/trace.rs | 522, 529 | book and entity DV01 totals | Covered | `metrics_use_the_valuation_fx_rate`, `summable_metrics_scale_with_quantity_and_short_sign`, `golden_pricing_fixtures_quantlib` |
| support/trace.rs | 295, 338–339, 469, 519–520, 527 | instrument type, bucket, risk-row and entity counts | Stays | |
| support/validity.rs | 72–73 | metric without a calculator is reported, not priced | Covered | `a_metric_list_is_narrowed_per_position_and_the_narrowing_is_reported`, `inapplicable_positions_are_disclosed_per_metric` |
| support/validity.rs | 95, 102 | deposit PV and DV01 in three currencies | Covered | `golden_pricing_fixtures_quantlib`, `direct_curve_risk_combines_a_deposit_and_fixed_bullet`, `cross_currency_conversion_uses_fx_matrix` |
| support/validity.rs | 35–37, 41–42, 47–50, 55, 65–67, 75, 105, 112 | row counts, currencies, ids, finite values, complete risk | Stays | |

#### scenarios

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| scenarios.rs | 191 | Statement forecast percent, assign and rate binding levels | Covered | `test_statement_forecast_percent`, `test_statement_forecast_assign`, `test_rate_binding` |
| scenarios.rs | 206 | Shocked EUR/USD | Covered | `test_fx_shock` |
| scenarios.rs | 219 | Shocked equity prices | Covered | `test_equity_price_shock` |
| scenarios.rs | 228 | Shocked volatility and base correlation levels | Covered | `test_vol_surface_parallel_shock`, `test_vol_bucket_filtering_by_tenor`, `test_vol_bucket_unfiltered_is_multiplicative`, `test_base_correlation_parallel_shock`, `test_basecorr_bucket_filtering` |
| scenarios.rs | 244 | Composed scenario has 20 operations | Covered | `test_three_scenario_composition`, `test_scenario_composition_different_priorities` |
| scenarios.rs | 187, 189, 218, 226 | Shape, fixture terms and preconditions; Requested value present; Currency, finite and present | Stays | |
| scenarios_scaling.rs | 179, 191 | One month roll is 31 days; bond carry in USD | Covered | `apply_time_roll_forward_carry_uses_rolled_market_theta` |
| scenarios_scaling.rs | 207–208 | Composed operation count and priority | Covered | `test_three_scenario_composition`, `test_scenario_composition_different_priorities`, `test_scenario_composition_keeps_priority_and_descriptions` |
| scenarios_scaling.rs | 178, 180, 182–183 | Shape, fixture terms and preconditions; Currency, finite and present | Stays | |
| support/fixtures.rs | 387 | Report count of expanded operations | Covered | `tag_filter_matching_parent_and_child_shocks_each_curve_once` |
| support/fixtures.rs | 388 | Report counts of applied operations | Covered | `hierarchy_curve_parallel_bp_resolves_to_individual_bumps`, `test_equity_price_shock` |
| support/fixtures.rs | 397 | Changed instrument indices list every shocked instrument | Covered | `test_instrument_shock_multiple_types` |
| support/fixtures.rs | 398 | Stored spread shock in bp on every instrument | Covered | `test_instrument_type_spread_shock_matching`, `sequential_price_losses_compound_and_spreads_remain_additive` |
| support/fixtures.rs | 417 | Par CDS quotes after parallel and node shocks | Covered | `par_cds_shocks_are_exact_in_quote_space`, `hierarchy_par_cds_shock_moves_the_quotes_of_its_curve` |
| support/fixtures.rs | 429 | Discount factors after zero rate shocks | Covered | `discount_curve_shocks_shift_the_continuous_zero` |
| support/fixtures.rs | 386 | Report count of requested operations | Delete | Restates the length of the scenario operation list. Compared with: caller argument. |
| support/fixtures.rs | 197, 385, 394–395, 414 | Shape, fixture terms and preconditions | Stays | |

#### statements

| Bench | Lines | Control | Class | Tests or reason |
| --- | --- | --- | --- | --- |
| statements_operations.rs | 181 | Value node returns its input | Covered | `test_complete_pl_model` |
| statements_operations.rs | 232, 348, 684, 728 | Arithmetic formulas: EBITDA, scaled metrics, gross profit | Covered | `test_complete_pl_model` |
| statements_operations.rs | 295, 387 | Rolling sum of 4 quarters and 12 months | Covered | `test_windowed_functions_on_dimensionless_node`, `test_ttm_function_supports_expression_arguments` |
| statements_operations.rs | 478 | Forward fill forecast | Covered | `test_forward_fill` |
| statements_operations.rs | 509 | Growth forecast 115,762.5 | Covered | `test_growth_pct_forecast`, `forecast_percent_reaches_spec_driven_forecast_periods` |
| statements_operations.rs | 556 | Multiplicative seasonal forecast | Covered | `test_multiplicative_seasonal_forecast_preserves_relative_factors`, `test_seasonal_forecast_with_historical`, `seasonal_forecasts_continue_trend_and_phase_from_the_history` |
| statements_operations.rs | 590 | Seeded lognormal forecast | Covered | `test_lognormal_forecast_determinism`, `version_one_mapping_is_pinned` |
| statements_operations.rs | 839 | Simple P&L with growth, Q4 EBITDA | Covered | `test_forecast_pl_model`, `forecast_percent_reaches_spec_driven_forecast_periods` |
| statements_operations.rs | 915 | Seasonal P&L model, Q4 net income | Covered | `test_multiplicative_seasonal_forecast_preserves_relative_factors`, `test_seasonal_forecast_with_historical`, `seasonal_forecasts_continue_trend_and_phase_from_the_history`, `test_complete_pl_model` |
| statements_scale.rs | 82 | Monte Carlo 5th, 50th and 95th percentiles | Covered | `monte_carlo_runs_a_model_with_debt_and_varies_cs_nodes`, `quantiles_are_r7_with_units_and_sample_count` |
| statements_scale.rs | 155 | Rolling mean of two quarters | Covered | `test_lagged_rolling_mean_has_no_look_ahead` |
| statements_scale.rs | 240, 257 | Large model EBITDA, evaluate and prepared | Covered | `test_complete_pl_model`, `test_evaluate_prepared_is_isolated_from_later_evaluations` |
| statements_scale.rs | 298, 300 | Positive revenue predicate passes with no findings | Covered | `revenue_positive_passes` |
| statements_scale.rs | 321–324 | Lagged predicate is incomplete with one finding in the first period | Covered | `lag_before_first_period_reports_insufficient_data` |
| statements_scale.rs | 299, 320 | Number of periods the check evaluated | Stays | |
