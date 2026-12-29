# Test suite qualification, 29 December 2026

This is the evidence for the [test-suite closeout](../../plans/complete/TEST-SUITE-REMAINDER.md).
The [audit](../../plans/partial/TEST-SUITE-2026-12-15-REMEDIATION.md) used
`5b77a55109`. Most changes had landed by `78b7eb9926`. The matched baseline
here is `4b299f5b90` on master. The after column includes the test and
example edits in this batch. An unrelated deletion of a vendor plan appeared
during verification. No engine, reference, tolerance, binding, CI or release
configuration changed in this batch.

## 01, 02 and 25 · Selection and results

Darwin arm64, mise 2026.12.11, rustc 1.100.1, Cargo reporting nextest
0.9.131, uv 0.14.0, Python 3.14.9, mise Node 26.13.0. The initial extension
lacked `models.credit.entity_recovery` and caused three collection errors.
`mise run python-build` rebuilt the dev extension before taking the baseline.
Rust used the optimized test profile with debug information, automatic
nextest scheduling and one Tokio coordinator thread. Python used the
repository seed 20260820 and four xdist workers for tier runs. Local
dependency and build caches were reused. Concurrent compilation affected
elapsed time. These are local run times, excluding builds unless specified.

| Runner or tier | Audit | Before | After | Result |
| --- | ---: | ---: | ---: | --- |
| Native default | 18,703 | 19,386 | 19,386 | All passed, 80.142 s before, 49.287 s after |
| Native slow | 207 | 204 | 204 | All passed, 116.502 s, no slow test edited |
| Python fast including scripts | 8,436 | 9,254 | 9,256 | 9,246 passed, ten kernel startup failures, 39.56 s |
| Python slow | 416 | 354 | 354 | All passed, 135 expected warnings, 13.56 s |
| Python doctest | 414 | 424 | 424 | All passed, 9.71 s |
| Valuations test-support doctest | — | 7 | 10 | All passed, zero ignored |
| wasm32 unit and integration | 242 source sites | 5 + 242 | unchanged | All passed, 0.09 + 12.59 s |
| Node facade | 1,529 | 2,258 | unchanged | All passed, 75.65 s, declarations current, three type-checks passed |
| Node scripts | 28 | 28 | unchanged | 8 CCM + 3 schema + 17 docs tools, all passed |
| WASM documentation | 407 | 424 | unchanged | All passed, 3.38 s |
| Documentation site | 197 | 23 | unchanged | 22 passed, one kernel startup failure, 19.00 s |
| QuantLib generation | 45 | 39 | unchanged | All passed, 5.81 s |
| Review tool and manual binding benchmarks | 4 + 93 | 4 + 121 | unchanged | Collection only |

“Unchanged” means a single measurement on code unaffected by these edits.
The audit column gives historical context. It includes unrelated product
changes between revisions. No speedup follows from these suite totals.

* `cargo nextest list --workspace --exclude finstack-quant-py --tests --message-format json`
  gave identical sets of (binary ID, case name, ignored flag) before and after.
  The 60 binaries matched the default and slow JUnit reports from
  `mise run rust-test` and `mise run rust-test --slow` exactly. The two
  strengthened Rust cases retained their IDs. Scoped lint passed for
  `finstack-quant-covenants`, `finstack-quant-valuations` and
  `finstack-quant-valuations-test-support`. All 98 covenant cases and the
  individual missing-index regression also passed in scoped runs.
* `uv run --no-sync pytest --collect-only -q` gave 10,032 then 10,034 IDs.
  Compare with `uv run --no-sync pytest -q -n 4 --benchmark-disable -m EXPR`
  and a separate `--junitxml` per run. The expressions were `not slow and not doctest`,
  `slow` and `doctest`. Normalizing file and class separators for JUnit and
  preserving parameter IDs gave no missing or unexpected IDs. The entire
  delta was the long path below and two new fast tests in
  `scripts/tests/test_slice_gate.py`, `test_pydoc_sources_reach_the_standalone_rust_harness`
  and `test_ccm_harness_reaches_the_contract_check`.
* `mise run wasm-test` ran wasm32 under Node, the facade and TypeScript
  checks. `FQ_SKIP_BUILD=1 mise run wasm-test --doctest` reused that package.
  `npm --prefix finstack-quant-wasm run test:docs-tools` owns the 17 other
  script tests. They are separate from `gen-check-contracts-ts`.
* Run `uv run --no-sync pytest -W error docs-site/tests` and
  `uv run --no-sync pytest -q scripts/golden/quantlib/test_generate.py`
  separately. Use `--collect-only -q` for `.agents/skills/finstack-human-code-review/tests`
  and `finstack-quant-py/benchmarks/bench_bindings.py`. The lesson generator
  was retired in the [closeouts](../../plans/complete/CI-AND-TEST-SUITE-CLOSEOUTS.md).
* The first fast run lost a worker on `test_large_carino_parse_compute_and_serialize_release_gil`.
  It passed alone and on the full fast rerun. All ten remaining failures in
  `test_run_all_notebooks.py` and the docs-site case
  `test_build_publishes_results_and_reruns_only_what_changed` hit the
  sandbox's ZeroMQ IPC bind denial before a kernel could reply. No transport
  override or skip was used.

### Hook and failure controls

`mise run python-lint` ran the 20 standalone `build/pydoc.rs` tests once
outside nextest. Both `build.rs` and `build/pydoc.rs` match the pre-commit
Python hook and select lint. The CCM test path selects `gen-check`, which
reaches `gen-check-contracts` and `gen-check-contracts-ts`. The latter ran
the 11 Node tests once without starting benchmark jobs. In temporary copies,
the parent shell commands from `mise-tasks.toml` each exited 1 on an
injected pydoc compile error, failing pydoc test or failing CCM test.
The real clean selectors passed. With one warmup and three timed invocations
per task, median wall times including startup were 0.96 s (0.94–0.98) for
Python lint and 1.70 s (1.66–1.97) for the TypeScript contract task.

147 focused tests passed in `scripts/tests` across `test_gate_parity`,
`test_slice_gate`, `test_materialization_baseline_orchestration`,
`test_check_public_api_input_docs`, `test_check_schema_residue` and
`test_check_generated_instrument_fixtures`. The parity and orchestration
tests cover stage ordering, reuse, standalone execution and failure paths.
With the same warmup and timing protocol, the 20 tests in
`test_materialization_baseline_orchestration.py` took 0.64 s (0.61–0.71)
and `mise exec -- npm --prefix finstack-quant-wasm run test:dts` took
0.86 s (0.84–0.89) for libcheck, esnext-disposable and nodenext together.
These are costs of individual stages. The full run stopped before reuse
and there was no matched hosted CI timing experiment.

## 04–05 · Golden execution

[Path inventory](goldens.csv) joins the audit drivers to disk and the
current parameter IDs. Of 59 historical pricing files, 58 contained 59
`run_golden` calls and one tested market resolution separately.
Resolving the discovery arguments against the audit
tree matched 149 unique pricing fixtures once each, including the extra
market-envelope case in the deposit file. SABR contributed three fast cases.
Of those 152 paths, 124 blobs remain identical, 27 changed before this
batch and `pricing/bloomberg/swaption/usd_swaption_5y_into_5y_receiver_25_otm.json`
was removed in `78b7eb9926`. The 41 additions brought the current total
to 189 slow pricing and three fast SABR.

Of 477 audit path/metric pairs, 474 remain. The removed swaption accounted
for NPV, DV01 and vega. The existing BHCCN and FRA fixtures gained
`option_free_ytm` and `gamma` respectively. The 41 new paths added 266
more pairs. Among the shared pairs, 46 reference values and 39 tolerance
entries changed between the audit and the matched baseline. The CSV names
each affected metric. These are comparisons of checked-in inputs. Historical
prices for changed or retired inputs were not reconstructed.

The current IDs are `golden/test_pricing.py::test_pricing[path]` and
`models/test_sabr_golden.py::test_volatility_sabr_smile[path]` under
`finstack-quant-py/tests`. Explicit IDs restore the full
`pricing/quantlib/bermudan_swaption/usd_hull_white_5nc1_bermudan_payer_swaption_monte_carlo_quantlib.json`
in place of `golden_path51`. Selecting that node directly passed. Reinstating
automatic IDs in an isolated baseline copy with the new hook failed collection.
Adding a second copy of `pricing/quantlib/fra/usd_fra_3x6_quantlib.json`
in a temporary driver also failed collection with multiplicity two,
even under the fast filter.
The 180 s structured-credit and 600 s long swaption limits remain. Runner
checks for market resolution, unmodified instrument results and the term-loan
wire contract remain separate from numeric fixture counts.

| Selection | Result |
| --- | --- |
| Both test roots and marker-filtered tier runs | 192 paths exactly once before deselection, 3 fast, 189 slow, zero doctest |
| Both numerical drivers with `-n 4` | 192 passed, 742 distinct path/metric pairs, 607 within tolerance, 135 warnings across 24 fixtures |
| Serial `GOLDEN_IGNORE_NON_EXECUTABLE=1` on pricing driver and SABR file | 24 failed, exactly the allowlisted fixtures, 169 passed including the separate strike-key test |
| Omit either driver with `--ignore` during root collection | Both fail with missing paths even with a fast marker filter |
| Inventory and runner controls | Missing root, FRA, SABR, duplicate, extra, malformed instrument, missing curve, absent output, stale allowance, outsize or nonfinite gap and unrelated mismatch rejected |

The tests now exercise the real CSV writer and comparator with dimensionless
boundary inputs. They also run malformed and missing-curve deposits from
temporary files through the standard loader. The latter raises `KeyError`
for `MISSING-OIS` even with an allowance for NPV. No pricing function or
comparison writer is stubbed.

For timing, use `/usr/bin/time -p uv run --no-sync pytest -q -n 4` with
the two driver node IDs above without their brackets. Both snapshots used
the same extension, environment, schema assets, seed and Git index for
tracked screenshots. After a warmup per copy the order was before/after,
after/before, before/after. Before took 11.33, 11.75 and 11.60 s (median
11.60). After took 11.64, 11.18 and 15.87 s (median 11.64). The spread
exceeds the median difference.

All recorded Python comparison rows matched across both snapshots,
marker tiers and strict mode, including actuals, expected values, differences,
tolerances, reasons and flags. The normal warning identities matched
`known_benchmark_discrepancies.json` exactly. To reproduce the CSV hashes,
read `target/golden-reports/golden-comparisons.csv` with `csv.reader`,
select runner `python` and the live paths, then take SHA-256 of
`json.dumps(sorted(rows), separators=(',', ':')).encode()` per path.
The combined digest was
`18591ef7ef8d85c0b6e9a67f93e6d73b52b19eaf6dd93a187f932c0e01699022`.
The digest checks the recorded precision. The 135 financial discrepancies
remain unresolved.

## 06–08 · Python and WASM contracts

Replaying the old `_collect_from` on the audit stubs and comparing full
public module, class, callable and argument names with `DECLARATIONS` gives
6,145 old parameters, 6,043 exact matches, 102 old-only and 371 new-only.
[Keyword differences](keywords.csv) gives all changed callables. A rename
counts as two differences without assuming semantic equivalence. Unlisted
callables retain their full sets. Of the 2,369 old `self` probes across
1,955 methods, 2,351 parameter names still exist and 18 no longer occur on
those owners. The other 84 old-only names were outside this receiver group.

`parity/test_keyword_calls.py` checked signatures and ran 68 nonempty
modules covering 6,414 parameters on 3,785 callables. Successful calls on
bound receivers, constructors and functions must empty the pending sets.
The misspelled-key control supplies the same siblings. Python defaults
represented by ellipses need an explicit example and `LmeTerms` uses only
fields valid for its transaction. No current in-scope parameter was left
signature-only. The inventory excludes positional-only inputs, property
descriptors and reporting. A direct `Performance.cagr(day_count="act365_25", ctx=None)`
call on an instance returned a `LabeledSeries`. The misspelled keyword
and invalid receiver each raised a distinct `TypeError`. No compiled
parser mutation was attempted.

### The 39 historical return probes

Owners below are modules in `finstack-quant-py/tests`. The historical
shape labels included six builder mutations and a portfolio list. These
are checked against their live API contracts.

| Operations | Owner and observed result |
| --- | --- |
| `attribute_pnl`, `attribute_return_contribution` | `test_attribution_entry` checks `PnlAttribution` and `ReturnContributionResult` |
| `attribute_pnl_envelope`, `dry_run` | `test_production_attribution_carry` checks the attribution envelope and `test_envelope_diagnostics` checks the calibration report |
| `normalize` | `test_statements_wasm_parity` checks nonempty `NormalizationResult` rows and the cross-host record |
| `compose_scenarios`, `apply_scenario`, `parallel_bp_many` | `test_scenarios_engine_parity` checks the spec, application report and nonempty list of `OperationSpec` |
| `build_from_template`, `build_template_component`, `list_builtin_template_metadata` | `test_scenario_resolution_mode` checks built specs and round-trips the nonempty metadata list |
| `generate_tornado_entries` | `test_statements_analytics_typed` checks the single `TornadoEntry` and its parameter |
| `run_checks`, `run_three_statement_checks`, `run_credit_underwriting_checks` | `test_statements_analytics_bindings` checks `CheckReport` |
| `add_vintage_buildup`, `add_roll_forward`, `add_noi_buildup`, `add_ncf_buildup`, `add_rent_roll`, `add_property_operating_statement` | `test_statements_wasm_parity` requires `None`, builds the mutated models and compares the artifacts |
| `value_portfolio`, `aggregate_full_cashflows`, `brinson_linked` | `test_portfolio_binding_performance_paths`, `test_portfolio_parity_fixes` and `test_portfolio_brinson` respectively |
| `brinson_fachler`, `carino_link`, `campisi_attribution`, `campisi_carino_link`, `cell_returns_from_reference`, `cell_returns_from_curves`, `excess_returns`, `grid_attribution`, `grid_carino_link`, `factor_brinson_attribution`, `twrr_linked`, `aggregate_metrics`, `replay_portfolio`, `allocate_weights`, `scenario_pnl` | `test_typed_portfolio_results` checks typed results, table contents, nonempty scenario items, explicit JSON twins and rejection of unsupported allocation inputs |

`test_result_class_contract` checks callable JSON operations, a static
descriptor and the getter on all 59 classes. Pickle tests exercise values
after reconstruction. Separate tests retain nonfinite values, orientation
and table exports. `test_binding_audit_fixes` checks both barrier variants.
`layer4c_bindings.test.mjs` exercises changed loan quote compounding, null
setters, IDs and bond behavior.

All 84 names from the 12 audit import probes resolved in the rebuilt
extension and were present in the contract's crate or module symbol sets.
`test_contract_topology` validates 118 public rows before importing 55
distinct paths and tests 33 missing rows. Appending a flattened row with an
empty module name and an already valid analytics path failed as intended.
Keep the callable, linear-algebra and behavioral namespace checks. Retain
all six independent WASM inventories in `portfolio`, `cashflows`,
`core_namespace`, `covenants`, `margin_xva` and `valuations_instruments`.
`surface.test.mjs` depends on a regenerable manifest. `error_structure.test.mjs`
owns wrong instrument type and unknown venue diagnostics. Valid venues
and malformed JSON still have separate cases.

## 09–13 · Retained branches

| Area | Evidence in the current tree |
| --- | --- |
| Tranche | `test_all_standard_metrics_calculable` looks up finite RiskyPv01, Correlation01, Cs01, ParSpread, ExpectedLoss, JumpToDefault, Dv01 and Theta by canonical key. `test_missing_credit_index_errors_for_price_tranche` covers direct pricing. `test_metrics_with_missing_credit_index` now checks both identities and NotFound on base failure and on each wrapped calculator cause. It supplies a real full-market PV and requests RiskyPv01, ExpectedLoss and JumpToDefault separately from the registry with no index. |
| Schema cache | Core `validator_cache_reuses_validators_across_calls_and_replays_compile_errors` inspects stored failure and success reuse. Valuations `test_cached_validator_matches_uncached_verdicts` and sibling tests retain cross-thread reuse, type isolation, unknown fields and malformed scalars. |
| Calibration | `validation/surfaces.rs` exercises disabled arbitrage, required forwards, bounds, overlap, dividends and calendar tolerances. Integration validation and model tests retain diagnostics, cap, warn/error policy and typed arbitrage cases. |
| Models | `heston_and_cir_variance_paths_agree_exactly` compares variance stepwise across both QE regimes with separate spot shocks. `vol_surface_explicit_grid_opts_construct_consistently` checks 20 ordered nodes at 1e-15. The builder comparison is separate. |
| Fixed income and economics | `test_pv_matches_projected_index_ratio_times_nominal_df` exercises instrument dispatch against USD 980676.7838627581 at 1e-7. The quantile control checks coefficients [3, 1]. `group_medians_reject_unresolved_complementary_slackness` requires the specific diagnostic at 1e30. |
| Structure and ordering | `proptest_dsl` checks valid trees, parentheses, determinism and ordered precedence. `instrument_shocks_test` targets indices [0, 2] at −10% with a deposit control. `market_restore` checks the requested waterfall order. |
| Analytics and market data | `correctness_regressions` separates negative prices and −1.1 returns from a terminal or interior −1. `benchmark::tests` requires date, alpha and beta lengths 7 and 16. Core `context` checks populated and missing dividend schedules. `bumps` retains both parallel curve types, key rates, rolls and unsupported cases. |
| Schema and fixtures | The schema worker and parent tests cover within/across-batch conflicts, references, owner order, containers, numeric types and signed zero. `scripts/codegen/check_schema_residue.py` passed. The fixture checker tests cover valid, extra, absent, malformed, version, discriminator and duplicate cases. `registry_manifest_and_fixtures_are_consistent` and `every_registered_instrument_satisfies_persistence_contract` retain live native manifest, schema, tag and wire checks. File existence alone cannot prove tracking. |

## 14–20 · Work and removals

Warm local runs used `mise run rust-test-filter -- finstack-quant-valuations-fixed-income NAME`
sequentially, with one warmup and three timed passes per name. Times are
nextest case durations. The current convertible engine uses a dated grid.
Historical 50/100-step workloads cannot establish a comparable speedup here.

| Test | Work and bounds | Median and range |
| --- | --- | --- |
| `test_standard_convertible_price_and_greeks` | One pricing call checks price and five Greeks against independently tabulated daily NumPy CRR at 1e-8. Bump, moneyness and zero-coupon cases remain separate. | 265 ms, 261–266 |
| `atm_greeks_sanity` | One ATM call checks gamma, vega, theta and rho at 1e-8. This is a sanity case. | 264 ms, 262–279 |
| `split_and_stepped_prices_stay_between_cash_and_pik` | One cash and one PIK call plus split and stepped, 2,500 paths each, seed 42, antithetic. Both prices between 50 and 150 percent of par. Positive cash spread, cash SE between 0.001 and 10, PIK default fraction in [0,1], terminal notional at least 100 and positive SE. Separate 500-path replay retained. | 10 ms, 10–15 |

* `ledoit_wolf_covariance_is_independent_of_vol_model` runs sample and EWMA
  once each and checks variance/covariance at 1e-10, shrinkage at 1e-12 and
  differing volatility. Missing observations remain separate. In
  `schema_parity.test.mjs` one lazy `readCases` supplies the shared registry
  and cashflow scan. Explicit canonical calls, prototype checks, text/object
  inputs, bad selectors and the committed reference remain independent.
* `no_op_preserves_pv_and_has_zero_scenario_pnl` checks single and batch
  results, operation count, USD and position amounts. The covenant case now
  checks failure without distances and runs `CovenantEngine` at 5.5x against
  a 5x limit, requiring a breach with −0.10 relative and −0.5x raw headroom.
  The passing report remains separate.
* `overnight_lockout_repeats_the_preceding_fixing` uses changing final
  fixings and pins 0.03572293746918578. Flat, averaging and compounding
  cases remain distinct. `lifetime_loss_distinguishes_immediate_and_linear_reversion`
  checks 22230 and 20030.65388332626 with explicit bucket widths.
* [All 74 decisions](removals.md) account for the historical 120 cases.
  This batch removes no candidate and merges no additional pricing calls.

## 21–24 · Examples, diagnostics and release

The tooling tests keep both missing-root settings, hidden forms, malformed
JSON, exact diagnostics, generated parity files, deterministic regeneration
and stale-file rejection. All four affected stub files ran under
`test_stub_doctests` (FRTB, SA-CCR, optimization and risk contributions).
All 145 `test_runtime_docs.py` cases passed against the rebuilt extension.

`DOCTEST_PACKAGES=finstack-quant-valuations-test-support mise run rust-test --doctest`
initially passed seven cases, only four in `test_helpers.rs` (module,
dates, simple forward and hazard). Three missing examples now exercise the
current `flat_discount` and `flat_forward_with_tenor` APIs in
`discount_forward_curves.rs`. They check unit discount at inception,
ACT/360 versus ACT/365F and 3M versus 6M tenors. The crate passed ten
cases. An isolated `rustdoc --test` replay of the inception example passed
and changing its dates import to a missing name failed with E0432.

* `mise run rust-bench-crate -- finstack-quant-valuations validator_cache`
  completed. Criterion reported 1.0715 ms for compile and validate and
  1.2127 µs for warmed lookup and validation on the same bond, ten samples
  per case. The bench build took 8 min 06 s. No timing threshold applies.
* `cargo run -p finstack-quant-valuations --example cdx_ig_46_convention_matrix`
  printed eight metrics for each of CdxMarket and Dated on S531. Neither
  diagnostic appeared in either nextest tier. The default tests
  `cdx_ig_46_default_uses_the_market_model_for_value_and_risk` and
  `cdx_ig_46_recovers_ticket_volatility_for_both_models` passed. They cover
  model dispatch and quote inversion. The old 16 combinations and two
  sub-cent quadrature comparisons are no longer the current contract.
  Vendor agreement cannot be inferred from these passes.
* Keep both required workflows in `release.yml`. Standard Rust/Python
  runs have 45/30 minute budgets. Full checks use instrumented 120/50
  minute jobs, publish LCOV and Cobertura and retain separate notebook,
  slow, documentation and cache responsibilities. The build depends on
  both workflows. There is no evidence of interchangeable artifacts or job
  requirements. No release or publication was triggered.

## Gate status and remaining limits

`mise run slice-gate --dry-run` selected lint, Rust, WASM, generated
artifacts, Python and notebooks. `mise run all --full` stopped at the
opening audit because the advisory database lock in the default Cargo home
was read-only. Repeating `mise run all-audit` with a writable copy of the
database under a temporary home let `cargo deny` pass. OSV read all four
lockfiles but could not resolve `api.osv.dev` after four attempts. Its empty
result cannot qualify the dependencies.

Standalone `mise run pre-commit-run`, `mise run gen-check` and
`mise run all-doc` passed. The registry check reproduced all 769 schemas.
Rustdoc JSON generation warned about redundant link targets in unchanged
files. The workspace `mise run rust-test --doctest` passed 886 examples
with zero ignored, including the ten test-support examples. Explicit
Markdown and text checks also covered the new qualification files.

The complete gate and notebook execution remain open. Repeat the full
gate on a host with a writable advisory database, OSV connectivity and
Jupyter IPC. The local reports and per-run snapshots are under
`target/test-remainder/`. They are disposable build products. The measured
deltas above cover this batch. This review did not rebuild the December 15
engine, reproduce every intervening product change, run historical line
coverage or inject every proposed production fault. The matched comparisons
and owner inventory cannot certify those historical claims.
