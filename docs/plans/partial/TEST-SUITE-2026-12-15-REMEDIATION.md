# Test suite remediation plan

**Historical plan.** See the [runner and gate closeouts](../complete/CI-AND-TEST-SUITE-CLOSEOUTS.md)
and [test-suite closeout](../complete/TEST-SUITE-REMAINDER.md).

**Proposed · 15 December 2026 · Finstack Quant · `master` at `5b77a55109a82836d3d6bbf7e98b1616bf1ce0ac`**

Planning only. The source is the local `docs/audits/2026-12-15-test-suite-audit.md`. That file is Git-ignored. This plan includes the scope, acceptance tests and [complete removal list](#removal-list) so a fresh checkout can execute it.

**First restore the checks that never run. Then make weak tests detect real regressions. Remove duplicates only after the retained checks have passed.** The Python golden fixtures offer the largest measured opportunity to reduce repeated work. The previous reports attributed 198.392 seconds of summed test time to the extra validation pass and 2.195 seconds to the 113 native deletion candidates. These figures include overhead and parallel work. Measure elapsed time separately.

## Delivery order

The numbered order works serially. The dependency column allows parallel work on separate files. Use the numbered work items to track progress outside this file. Mark an item `in_progress` when work starts and attach evidence when it closes. Leave this plan and other existing plans unchanged.

| Phase | Work | Earliest start | Exit condition |
| --- | --- | --- | --- |
| [1. Restore coverage](#phase-1) | 01–03 · F2 and stale lessons | Start here | Baseline captured, 20 Rust and 8 Node tests routinely exercised, lesson drift resolved |
| [2. Golden fixtures](#phase-2) | 04–05 · F1 | After 01 | 149 pricing and 3 SABR executions accounted for exactly once, duplicate validation removed |
| [3. Binding behavior](#phase-3) | 06–08 · F3, F6 | After 01 | Keyword, return type and setter regressions fail for the right reason |
| [4. Rust and checker behavior](#phase-4) | 09–13 · F3, F6 | After 01 | Each weak assertion exercises its production path and distinguishes a wrong result |
| [5. Repeated scenarios](#phase-5) | 14–16 · F5 | After 01 and the relevant repairs in 3–4 | Four pricing runs replace 17, with all distinct assertions preserved |
| [6. Direct removals](#phase-6) | 17–20 · F4 | After phases 2–5 in each affected area | All 74 groups have a decision, a coverage owner and a reconciled count |
| [7. Tooling and diagnostics](#phase-7) | 21–24 · F6 and remaining hazards | After 02 and affected repairs, before final verification | Repeated work eliminated where safe, standalone checks preserved, diagnostics runnable |
| [8. Qualification](#phase-8) | 25 · F1–F6 and safeguards | All prior items | No unexplained collection or behavioral changes, scoped evidence and full gate recorded |

When moving files, use `mv` and update references in the same change. Coordinate edits to `mise.toml`, the shared pytest hooks, the parity suites and the same Rust test files. Finish the earlier change to a shared file before editing it again. Recheck locations after any concurrent statistics or CI consolidation. Do not expand this work into those projects.

### Rules for every change

- Paths beginning `Py/` and `Wasm/` are relative to [finstack-quant-py](../../../finstack-quant-py/) and [finstack-quant-wasm](../../../finstack-quant-wasm/). Rust crate paths start in [finstack-quant](../../../finstack-quant/). Other paths start at the repository root. Line numbers refer to the reviewed commit.
- In a repair, reproduce the blind spot with a small wrong input, wrong output or temporary local fault. Show the strengthened test rejects it and accepts the valid neighbor. Remove temporary faults before committing. If the new test exposes a product defect, preserve the reproducer, identify the production owner and resolve the contract before deleting any related test. Do not bless current output, loosen a tolerance or hide a failure behind a skip.
- Preserve reference provenance, exact financial conventions, dates, units, seeds, path counts, errors, precision, thread-count checks and runner tiers. Keep separate tests for independent host or product contracts even when their code looks identical. Use existing helpers local to the owning suite. Avoid new cross-workspace test frameworks, compatibility aliases and duplicate data files.
- No public API, pricing convention, generator output, parity exclusion or schema change is planned. Any necessary production correction needs its own reviewed change with regression evidence. Preserve both hosts and the [parity contract](../../../finstack-quant-py/parity_contract.toml). Follow [AGENTS.md](../../../AGENTS.md) for regeneration, documentation and checks.
- Record the old and new test IDs, behavior retained, selection tier and reason for each change in the implementation evidence. Count removals, mergers, strengthened or moved tests, newly reached checks and skipped runner invocations separately. Revert just the affected change if the replacement misses a case or a runner loses coverage. Keep earlier independent repairs.

<a id="phase-1"></a>

## Phase 1 · Establish the baseline and restore missed checks

### 01 · Capture comparable evidence

Record the current revision and working diff, tool versions, build profile, worker count, cache state, test selection and any existing failures. Build matching local artifacts before runtime comparisons. Save inventories and reports outside tracked source. Preserve reports before a later selection overwrites them, especially `coverage/python/junit.xml`. Compare full IDs including suite, parameter and tier. Keep before-and-after reports for affected production lines using the existing coverage tasks when tests cross crate or host boundaries. Use the same seed and inputs before and after.

| Surface | Audited reference | How to compare |
| --- | --- | --- |
| Native Rust including WASM host tests | 18,703 default + 207 ignored = 18,910 | `cargo nextest list --workspace --exclude finstack-quant-py --tests --message-format json`, then compare with default and slow JUnit reports. The prior audit matched IDs to existing reports. |
| Configured pytest | 8,436 fast + 416 slow + 414 doctests = 9,266 | `uv run --no-sync pytest --collect-only -q` and the marker expressions in [python-test](../../../mise.toml#L642). Include `scripts/tests`. |
| Other Python roots | 197 documentation, 45 QuantLib generator, 4 review-tool and 93 benchmark items | Collect the four paths in item 25 explicitly. Run touched roots directly. Preserve manual and benchmark selections. |
| WASM and Node | 242 wasm-bindgen source sites, 1,529 facade, 28 script and 407 doc tests, 3 TypeScript configurations | Compare wasm32 registration and executed results separately. Record which command owns each script. The 8 manual Node cases are already in the 28. |
| Golden comparisons | 152 distinct paths, 149 slow pricing and 3 fast SABR | Save paths, per-path metric keys, reference values, actuals, tolerances, unresolved warning identities, IDs, marks and comparison reports. |

Record comparable elapsed times for the golden suite, four pricing scenarios and repeated gate steps. Use repeated warm runs on the same host and report the median and range. Keep build time separate. Counts are reconciliation aids, never quotas. The prior focused run passed 1,246 Python and 1,964 Node tests. The separate documentation failure in 03 remains part of the baseline.

### 02 · Put disconnected tests on the normal PR path

- Extend [python-lint](../../../mise.toml#L686) using its existing temporary directory, error aggregation and ordered logs. Compile `finstack-quant-py/build/pydoc.rs` with `rustc --edition 2024 --test` and run the resulting temporary executable. Propagate compile and test failures. Include the build-script sources in the Python hook selection in `.pre-commit-config.yaml`. Keep the PyO3 library target disabled. Do not run tests from `build.rs`.
- Include `Wasm/tests/scripts/ccm_benchmarks.test.mjs` alongside `prepare_schema.test.mjs` in [gen-check-contracts-ts](../../../mise.toml#L591). Run only its eight harness tests. Leave actual benchmark jobs and the two documentation-tool files in their existing owners.
- Confirm `scripts/slice_gate.py` selects these paths, check local and CI stage parity, and update `scripts/README.md` and binding test guides. Verify `mise run python-lint` and `mise run gen-check-contracts-ts` each run the intended tests once. Confirm an intentional failure reaches the parent command. Count 20 standalone Rust tests outside nextest, with zero new extension-linking requirements.

### 03 · Repair the stale lesson sources independently

Run `uv run --no-sync python docs-site/gen/materialize_notebook_blocks.py --check`. Review each discrepancy against the source notebook and lesson mapping. The audit found 28 of 33 lessons affected. Correct wrong selections at their source, regenerate only the affected marked blocks with the same tool and `--lesson <id>`, and review the diff for unintended edits to prose, examples or results. Respect the engine-to-documentation boundary.

**Accept when** a second check is clean, all 33 lessons validate, and `uv run --no-sync pytest -W error docs-site/tests` passes. In particular, keep [the manifest test](../../../docs-site/tests/test_execution_contract.py#L43) and [the independent fixture-source test](../../../docs-site/tests/test_fixture_build_sources.py#L49). Resolve any further failures exposed once stale lessons stop short-circuiting validation. No publication is involved.

<a id="phase-2"></a>

## Phase 2 · Validate each golden fixture during execution

### 04 · Establish independent discovery before deleting the walk

Replace the source-text search in [test_walk.py](../../../finstack-quant-py/tests/golden/test_walk.py) with a comparison of path **multiplicities**. One side enumerates JSON under each `DATA_ROOTS[domain] / domain` independently, including `pricing` and `market_data`, excluding screenshot directories. The other side comes only from the parameters consumed by actual `run_golden` drivers. Use domain-relative paths, preserve duplicates until comparison and report missing, extra and multiply scheduled paths separately.

Mark real execution parameters distinctly from helper and negative tests. In [the existing collection hook](../../../finstack-quant-py/tests/conftest.py), check full-root collections before marker or name filtering. Keep focused file and node selections usable. A complete collection with one driver removed must fail even when a helper still calls `discover_fixtures`. Use the same deterministic parameter lists for focused inventory checks. Verify normal, fast-only, slow-only, single-node and parallel collection. Exercise missing FRA, duplicate pricing, missing SABR, an extra file and missing roots. The term-loan metric check must never count as a second pricing driver.

### 05 · Remove the second pass and consolidate the pricing drivers

Once 04 passes, remove the 152 `test_fixture_well_formed` rows. Keep loading and validation before dispatch in [run_golden](../../../finstack-quant-py/tests/golden/conftest.py#L283). Preserve metadata, strict-mode behavior, tolerances, comparison CSV, failure messages and stale-entry detection. `known_benchmark_discrepancies.json` lists individual unresolved metrics. Every affected fixture must still execute. No fixture-wide exemptions are needed at baseline.

Replace the 59 one-call pricing drivers spread across 58 files with one parametrized pricing driver using the existing product selectors and per-case marks. Keep stable relative fixture IDs and record old-to-new node mappings. Keep both barrier roots, market-envelope smoke cases, the 180-second structured-credit timeout, term-loan `all_in_rate` and `yt2y`, malformed input cases and the [fast SABR driver](../../../finstack-quant-py/tests/models/test_sabr_golden.py) outside the slow directory. Update test guides and live links, including `docs/decisions/financial/valuations-rates/02-fra.md`. Delete empty drivers only after moving distinct checks.

**Accept when** each path has one numerical execution, the baseline metric comparison and warning inventory matches, a malformed fixture fails before pricing, and missing or duplicate cases fail discovery. Measure the reduction in elapsed time. Report validated workload even if timing is noisy.

<a id="phase-3"></a>

## Phase 3 · Make binding tests observe real behavior

### 06 · Separate signature checks from calls that prove keyword acceptance

In [test_keyword_calls.py](../../../finstack-quant-py/tests/parity/test_keyword_calls.py), retain stub discovery, public lookup and signature checks for every applicable declaration. Reconcile all 6,145 audited parameter probes. Of these, 2,369 probes on 1,955 unbound methods stopped at receiver validation. The four empty module batches out of 71 add no behavioral coverage.

1. Group by callable. Reuse valid inputs from existing runtime tests, examples and small domain fixtures. Bind instance methods on real instances. Handle constructors, class methods, static methods and module functions according to the public API. Exclude positional-only parameters from keyword claims. Use fresh inputs for mutating operations.
2. Start with `Performance.cagr(day_count=…)` on a real performance object. Require a valid documented call and a control with a deliberately misspelled name that is rejected for that keyword. Supply the other required arguments so a missing sibling or invalid receiver cannot satisfy the control. Extend by domain. A single successful call may exercise several documented keywords.
3. Remove sentinel calls that cannot reach parsing. Neither a blanket exception handler nor a passing signature inspection proves acceptance. For genuine catch-all keyword signatures, verify documented behavior rather than requiring an unsupported rejection. Record any remaining signature-only coverage by qualified name and reason, with no silent omissions. Omit empty parameter batches and keep a separate positive check of inventory completeness.

**Accept when** a renamed keyword with unchanged displayed signature fails the behavioral test, a bad receiver cannot pass, and the before/after inventory identifies a real valid call or explicit limitation for every probe. An unresolved invalid-receiver case blocks completion. Report counts of parameters separately from pytest items.

### 07 · Check actual return values, wrappers and setters

| Location | Change | Acceptance |
| --- | --- | --- |
| [Python entry points](../../../finstack-quant-py/tests/parity/test_return_shapes.py#L167) | Map each of the 35 wrapper and 4 list rows to the test that invokes it. Assert the concrete documented type and representative contents there. Add a minimal valid call for a missing owner. Retire the resolve-only check after all 39 are covered. | Returning JSON text or the wrong wrapper fails. Check element type on a nonempty list. Verify expected types against the stub and public contract before changing an assertion. |
| Same file, result classes | Combine the two presence checks for 59 classes. Require callable accessors and a positive static descriptor check for `from_json`. Exercise actual serialization, reconstruction and public values using valid results. | A plain function or class method fails. Preserve typed getters, table exports, orient behavior, non-finite values and pickle coverage. Keep the cross-host shape inventory aligned with `Wasm/tests/facade/return_shapes.test.mjs`. |
| [Loan builders](../../../finstack-quant-wasm/tests/facade/layer4c_bindings.test.mjs#L23) | For TermLoan and RevolvingCredit choose published compounding forms different from each example. Check the rebuilt `quoteCompounding` getter and keep the Bond, ID and null-setter cases. | A setter that returns its input unchanged fails. The expected value comes from the requested form. |
| [Hashability](../../../finstack-quant-py/tests/test_binding_audit_fixes.py#L631) | Replace identical set equality with a two-element cardinality assertion for the two BarrierCrossing variants. | Unhashable or indistinguishable variants fail. |

Update `Py/tests/README.md` and `Wasm/tests/README.md` to distinguish callable inventories, behavior and the Rust-only serializer guard.

### 08 · Deduplicate namespace and error assertions

- In [test_contract_topology.py](../../../finstack-quant-py/tests/parity/test_contract_topology.py#L274) validate all 113 rows, including names, status and required path. Import the 53 distinct paths once each. Keep the missing-module and negative-import checks. Prove an invalid flattened row still fails even when another row names a valid common path.
- Match the 84 pinned names in `Py/tests/test_namespace.py` at lines 21, 37, 54, 112, 215, 243, 302, 396, 413, 432, 451 and 538 against live exports and the independent contract. Remove only covered assertions from these 12 probes. Keep unpinned linear algebra, callable checks and actual operations. A missing public name must still fail topology and parity validation.
- In `Wasm/tests/facade/valuations_instruments.test.mjs` remove only the duplicate error blocks at 94–102 and 184–187 once `error_structure.test.mjs` catches both wrong instrument type and unknown venue with stronger details. Preserve valid venue and malformed JSON cases.
- **Keep the six hand-written WASM inventories by default.** The 144 name or kind checks in `portfolio`, `cashflows`, `core_namespace`, `covenants`, `margin_xva` and `valuations_instruments` protect against accidentally regenerating a changed surface. Compare them to `surface.test.mjs` and `facade-surface.json`. Retire a list only with independent review of generated changes and proof that removing or changing an export would still fail. Preserve arity, instance, call and declaration checks. Record the decision for each file.

<a id="phase-4"></a>

## Phase 4 · Repair Rust assertions and repository checks

### 09 · Exercise real validation, cache and error paths

- [CDS tranche metrics](../../../finstack-quant/valuations/tests/instruments/cds_tranche/metrics_calculator_tests.rs#L473). Look up every requested result by canonical key and require a finite value for RiskyPv01, Correlation01, Cs01, ParSpread, ExpectedLoss, JumpToDefault, Dv01 and Theta. Reject empty and partial maps. For a missing credit index assert `NotFound` with `CDX.NA.IG.42` and the tranche identity, as in [direct pricing](../../../finstack-quant/valuations/tests/instruments/cds_tranche/pricing_tests.rs#L167). Keep both entry points. Check the affected calculators directly if base pricing rejects the request first. A zero substitute or unrelated error must fail.
- [Core validator](../../../finstack-quant/core/src/schema/validator.rs#L468). In its private test module use an isolated cache with a registered ID and a malformed schema document. Call `validator(id)` twice. Verify the production entry starts empty, stores a compilation error on the first request and reuses that stored failure on the second. Inspect the entry because returned errors are cloned. Preserve successful pointer reuse, missing IDs, concurrent access and cached versus uncached verdicts. Only then drop the test-local `OnceLock` in `valuations/src/schema/tests.rs` and the two uncached compilation calls.
- [Calibration validation](../../../finstack-quant/calibration/tests/calibration/validation.rs#L15). Retire `sampled_checks` as a source of policy and diagnostic text. Exercise `surface_violations` inside [the owning unit module](../../../finstack-quant/calibration/src/validation/surfaces.rs) and keep public integration checks. Cover disabled cases at 390, 455 and 606, the diagnostic at 805, proportional carry, incomplete coverage, warn/error modes, the volatility cap and malformed forwards. Disabled arbitrage must still validate forwards and bounds. Keep typed model-level calendar, butterfly and vertical-spread assertions. No visibility expansion.

### 10 · Replace self-comparisons with independent expectations

| Location | Action and failure control |
| --- | --- |
| [QE variance](../../../finstack-quant/models/src/monte_carlo/discretization/qe_common.rs#L639) | Run `QeCir` and `QeHeston` with matching parameters, time steps, variance state and shocks. Compare CIR state 0 to Heston state 1 step by step. Use independent Heston spot shocks. Cover quadratic and exponential-mixture regimes. Swapping shock indices must fail. |
| [Volatility grid](../../../finstack-quant/models/tests/models/simplicity_parity.rs#L127) | Construct one surface. Check all 4 × 5 nodes against the original ordered volatility array at the existing precision. Keep the separate builder comparison. A row or column transposition must fail. |
| [Inflation-linked bond](../../../finstack-quant/valuations/fixed-income/tests/inflation_linked_bond/test_pricing.rs#L116) | Replace the two identical `value` calls with an actual instrument-trait call on the hand-computable projected-index case at 542. Check nominal discounted principal and currency against the independent CPI and discount knots. Keep the sample TIPS bounds and UK gilt case. |
| [Extreme quantile fit](../../../finstack-quant/econ/tests/regression/quantile.rs#L97) | Keep both medians 3 and 4 in a well-scaled control and require coefficients `[3, 1]`. Isolate the `1e30` case. Check [the solver contract](../../../finstack-quant/econ/src/regression/quantile.rs#L419) and the specific convergence diagnostic. Pin a single outcome for that input, either `[3, 1]` for a certified solve or a specific numerical rejection for unresolved precision. Never allow an arbitrary error to pass. |

### 11 · Make structural, ordering and return checks discriminating

- `statements/tests/dsl/proptest_dsl.rs`. Generate legal identifiers and literals. Require valid formulas and their parenthesized equivalents to parse, compare their trees and check determinism. For `a + b * c` require addition at the root, multiplication on the right and correctly ordered operands. Keep explicit invalid-input properties separate. Replay stored proptest failures.
- `scenarios/tests/shocks/instrument_shocks_test.rs` and `attribution/tests/attribution/market_restore.rs`. Use a bond, a loan and an unmatched control. Check exactly which instruments changed and by how much. Choose a non-default factor order and compare the full ordered sequence. A dropped loan or reversed order must fail.
- `analytics/tests/analytics/correctness_regressions.rs` and `analytics/src/benchmark/tests.rs`. Keep negative-price rejection. Use the returns entry point to reject −1.1 and distinguish an allowed terminal −1 from an invalid interior wipeout. Require all date, alpha and beta vectors to have 7 observations for the 12/6 example and 16 for 20/5 before zipping or checking NaNs. A truncated vector must fail.
- `core/tests/market_data/context.rs`. Eliminate repeated lookups at 1194 and 1201–1202. Move the repeated missing-dividend checks at 1195–1196 to the populated schedule, proving the real ID is present. In `core/tests/market_data/bumps.rs` drop only the second identical parallel bumps at 252–253 and 286–287. Keep both curve types, key-rate, roll and unsupported-bump behavior.

### 12 · Test the schema collision detector that actually runs

In `scripts/tests/test_check_schema_residue.py` drive the real [batch worker](../../../scripts/check_schema_residue.py#L1003) and parent merge with small schema files. Exercise conflicts in one batch and across workers, different reference targets with equivalent bodies, stable file ordering, {} versus [], integer versus Boolean versus float, and signed zero. Use the same production merge for tests and the command. Remove the alternate `_schema_signature` path after checking all callers. Verify both a real collision failure with owner paths and a clean repository scan.

### 13 · Give fixture validation a single owner per responsibility

In `scripts/tests/` exercise [the generation checker](../../../scripts/check_generated_instrument_fixtures.py) with a valid temporary manifest and fixtures, an extra file, missing file, malformed JSON, wrong envelope version, wrong discriminator and duplicate tag. Verify rejection through the real checker. In [registry_coverage.rs](../../../finstack-quant/valuations/tests/instruments/registry_coverage.rs#L80), retain the live manifest comparison, file-set equality, schema identity, public tags, example construction and persistence tests. Add any missing envelope check to the existing Rust loop. Remove the existence-only test and Rust mirror of the Python freshness checker once both owners pass. The native suite must still verify the real fixtures without Python. File existence alone cannot establish Git tracking.

<a id="phase-5"></a>

## Phase 5 · Share expensive calculations without losing distinct scenarios

### 14 · Run four fixed-income scenarios once each

Build each result once in its owning test and label each assertion with the quantity and the actual value. Do not cache results across tests. Preserve original tolerances, inputs, seeds and any additional reference checks. Confirm an ID change cannot affect pricing or random streams before merging.

| File under `valuations/fixed-income/` | Baseline lines | Result and retained checks |
| --- | --- | --- |
| `tests/convertible/test_greeks.rs` | 16, 37, 117, 200, 246, 275, 303, 468 | 8 → 1 at 50 steps. Preserve all six finiteness checks, delta sign and conversion limit, gamma and vega signs, theta and rho limits and price bounds. Keep separate bump, moneyness and zero-coupon sweeps. |
| `tests/convertible/quantlib_parity.rs` | 381, 414, 446, 484 | 4 → 1 at 100 steps, at the money. Check every original condition on gamma, vega, theta and rho. Name this a sanity check. Reserve the QuantLib comparison claim for cases with independent reference numbers. |
| `src/bond/pricing/merton_mc/tests.rs` | Cash 360, 1443, 1461. PIK 378, 669 | 5 → 2 at 2,500 paths each. Keep positive pricing, effective spread, standard error in percent of par and payment-in-kind statistics. Leave the deliberate two-run seed replay at 651 intact. |

**Accept when** the same four scenario outputs and assertion bounds match the baseline, all failures identify the affected metric and 13 repeated calculations disappear. These 13 are separate from the 120 candidates.

### 15 · Reuse factor and WASM results within their suites

- `factor/tests/factor/credit_calibration.rs` at 694, 733 and 783. Run sample and EWMA with Ledoit–Wolf once each instead of four fits. Keep all variance and covariance bounds and the observed volatility difference. For 204, 426 and 1451 share identical fixture setup, preserving fit, history, taxonomy and default-adder checks. Keep missing-observation rejection separate from successful fits.
- `Wasm/tests/facade/schema_parity.test.mjs` at 69, 120–140 and 178–199. Reuse identical results for 13 registries and cashflow URIs within the file. Preserve independent golden values, completeness, prototype, explicit canonical profile calls, object versus text, invalid inputs and per-registry diagnostics. Never reuse mutable handles across consumers or derive expected values from the result.

### 16 · Share setup where similar tests protect different contracts

| File | Required distinction |
| --- | --- |
| `portfolio/tests/portfolio/integration_scenarios.rs` 647, 677 | Use one no-op setup. Verify the single revaluation equals the base PV with no operations applied. Keep the batch API and exact zero total and position P&L with currency. |
| `covenants/tests/covenants/integration.rs` 10, 33 | Fold the smoke check into the failed report. Check failure before and after adding negative headroom and verify its value. Preserve the passing report. |
| `cashflows/tests/cashflows/builder/floating_rate.rs` 929–1087 | Reuse schedule setup but keep compounding, averaging and lockout distinct. Keep the flat-curve expectation. Add varying final fixings and an independent locked rate, so a missing cutoff is visible. |
| `statements-analytics/src/analysis/ecl/cecl.rs` 599, 622 | Replace positive-only checks with independent amounts. Use a performing exposure, level EAD, fixed LGD, one unit-weight scenario, no discounting, two annual buckets, one forecast year and one year of linear reversion. For unequal forecast and historical annual survival `f` and `h`, immediate loss is `EAD × LGD × (1 − f h)`. With the midpoint hazard blend, linear loss is `EAD × LGD × (1 − f √(f h))`. Set the bucket width explicitly. |

**Accept when** interchanging reversion modes, omitting the cutoff, losing failure state or changing a position under a no-op makes the corresponding test fail.

<a id="phase-6"></a>

## Phase 6 · Review and remove the direct candidates

Work from the [removal list](#removal-list). Its 112 declarations span 1,854 source lines and expand to 120 cases. Groups A, B, C and E are 99 duplicate or subsumed cases. D contains 21 tests of setup or test-local logic. The runner split is 111 native default, 2 native slow and 7 pytest. These figures exclude every other phase.

For each row first resolve both sides at the audited commit, then find their current names and run the retained check. Compare the actual production entry point, input data, expected values and errors, tolerances, feature flags and selected runner. Transfer any distinct assertion before deleting its old owner. Preserve an independent target when a narrower runner needs it. For tests that never reached the claimed owner, verify that the real behavior is covered. Remove unused imports, comments and helper code only after checking remaining callers. Recheck the survivor after the change.

| Item | Groups | Cases | Specific safeguards |
| --- | --- | ---: | --- |
| 17 · Core, Models, Calibration and umbrella | A01–A14 | 28 | Reconcile the 14 interpolation cases from six declarations across five strategies. Keep knot bits, bounds, derivatives, extrapolation, signed zero and non-finite errors. A14 is the only direct slow removal. Confirm both default replacements and run the remaining slow diagnostics. |
| 18 · Statements, Statements Analytics, Margin, Scenarios and Factor | B01–B12 | 19 | Keep parser properties from 11, optional metadata, monthly lags, invalid schedules, PSD rejection and target-specific warnings. Rename the missing-observation survivor so it describes the rejected issuer. |
| 19 · Valuations | C01–C33 | 45 | Work by package, first FX/equity, then rates, then fixed income and credit. Preserve currency, wire, sign, seed and error checks. Check actual IRS dates and legs before dropping the duplicate. Rename the invalid-deposit survivor to identify construction rejection. |
| 20 · Input-only and host checks | D01–D10, E01–E05 | 28 | Cover real factor matching, decomposition, DSL evaluation, FX pricing, tranche construction and JS currency behavior. Keep Python hand-written pricing, negative imports, field diagnostics, canonical-profile intent and path assertions. Coordinate the FX and futures edits with 19. |

**Accept when** each group has a recorded outcome of removed, merged with named owner, or retained with specific evidence. Account for all cases including macro expansions. A retained candidate reduces the proposed deletion total. Do not replace it with an unrelated deletion. Review changes to coverage in the affected production branches and rerun both sides of cross-crate changes.

<a id="phase-7"></a>

## Phase 7 · Clean up tooling, examples and diagnostics

### 21 · Remove redundant tooling parameters and repair skipped examples

- `scripts/tests/test_check_public_api_input_docs.py` at 260, 272, 285, 309 and 432. Remove the second `includes_private` setting from the 14 rooted cases. Keep every hidden representation and both missing-root branches at 334. Verify malformed JSON and the exact diagnostic text.
- `scripts/tests/test_slice_gate.py` at 49. Drop only the core parity path parameter already checked at 92–94. Keep the generated-file variant. In `goldens/generators/quantlib/test_generate.py` at 93 drop only the bond attribution parameter after verifying every assertion is covered by lines 52–78. Keep deterministic regeneration and stale-file rejection.
- Replace the six skipped Python prompts with runnable setup for [FRTB](../../../finstack-quant-py/finstack_quant/margin/_regulatory/frtb.pyi#L1257), [SA-CCR](../../../finstack-quant-py/finstack_quant/margin/_regulatory/saccr.pyi#L1334), [optimization](../../../finstack-quant-py/finstack_quant/portfolio/_optimization/spec_result.pyi#L909) and [risk contributions](../../../finstack-quant-py/finstack_quant/models/factor/risk/_contributions.pyi#L869). Build real results, check useful properties and keep examples in the stubs. Rebuild and verify runtime documentation equality.
- Supply missing imports, setup and expected values for all seven ignored examples in [test_helpers.rs](../../../finstack-quant/valuations/test-support/src/test_helpers.rs). Require execution during doctests. Keep documentation and every required example. Confirm a broken setup fails.

### 22 · Separate optional diagnostics from the slow correctness suite

- Move `bench_validator_cache` out of `valuations/src/schema/tests.rs` into a Criterion benchmark under `valuations/benches/`. Register the target in `valuations/Cargo.toml` because `autobenches` is disabled. Use the public artifacts, Core cache and validation APIs to compare uncached compilation and validation against a warmed lookup on the same bond. Keep cached versus uncached correctness, concurrency and invalid-payload tests. No pass threshold based on timing.
- Move `cdx_ig_46_convention_matrix` from `valuations/tests/instruments/cds_option/test_cdx_ig_46_quadrature.rs` to an explicit manual example in the same umbrella crate. Share the minimal fixture loader and context construction with the tests. Keep calibration out of the credit crate. Preserve the 16 combinations, six screen comparisons and tolerances. Keep the two sub-cent quadrature regressions in the normal suite. Update [RECONCILIATION.md](../../../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/cds_option/RECONCILIATION.md#L78) and `valuations/benches/README.md`.
- Verify `mise run rust-bench-crate -- finstack-quant-valuations validator_cache` and `cargo run -p finstack-quant-valuations --example cdx_ig_46_convention_matrix` once the targets exist. Confirm both diagnostics leave the ignored-test inventory. Marking them ignored again would still run them under `--slow`.

### 23 · Avoid repeated checks in a single local full run

Update [the gate orchestration](../../../mise.toml#L67), `scripts/materialization_bench.sh` and `Wasm/package.json`. Reuse successful results only within that invocation, for the same artifacts. Keep separate evidence of completed fast pytest and declaration tests. Build reuse alone (`FQ_SKIP_BUILD`) cannot prove either ran.

- Skip just the second run of the 18 baseline orchestration tests in `doc-check` when the same fast pytest stage completed. Keep digest and baseline consistency checks.
- Separate the documentation checks and tools from the three `test:dts` configurations. Omit only an already successful declaration run. Preserve the full standalone `docs:check`, `wasm-doc` and `all-doc` behavior, including separate CI jobs.
- Extend the recording tests in `scripts/tests/test_gate_parity.py` and the materialization orchestration tests. Exercise normal, full and release orchestration with stubs, an earlier failure, changed build, standalone commands and late resume. A resume from `python-examples` must assume neither test group ran. A resume from `python-test` can reuse only its own successful pytest result. Never carry proof across invocations.

### 24 · Preserve independent checks and decide release policy

**Keep both release profiles under the current policy.** In `.github/workflows/release.yml` the fast runs and coverage jobs differ in instrumentation and timeout budgets. Record the cost and the protection each provides. Do not change release qualification on timing evidence alone. If the project later authorizes one profile, follow `nightly.yml` and set `fast-tests-in-full-tier` on both `checks.yml` and `full-checks.yml` calls together. Require evidence of identical selection, notebooks, cache ownership, coverage artifacts and required job behavior before that switch. Never trigger a release to test this.

Keep the Rust-only WASM serializer guard, live Python registration, parity-ledger checks, runtime facade versus declarations, wasm-bindgen conversions, independent JSON pricing and generated versus checked-in schema examples. Keep distinct cashflow and covenant goldens, FX pricers, inflation swap variants, parser inputs, theta horizons, reference tranches, Decimal and FX policies, seeded replay and thread-count equality. The 207 ignored native tests all appeared in the prior slow report. Only individually justified changes count.

<a id="phase-8"></a>

## Phase 8 · Verify and reconcile

### 25 · Prove the retained coverage and report measured results

Use scoped checks as each batch completes. Keep the build and test inputs consistent. Run `mise run gen-write` first after a generator, wire type, binding or facade change. Inspect generated diffs and investigate unrelated churn. Use `mise run slice-gate` before committing a slice, resuming with `--from <stage>` only when earlier results still apply. For one uncommitted batch proceed from scoped checks directly to the final gate.

| Scope | Verification during implementation |
| --- | --- |
| Rust | Use `mise run rust-lint-crate -- <package>` and `mise run rust-test-crate -- <package>` for affected packages. Narrow with `rust-test-filter` or `rust-test-integration` while iterating. Include the owners of both sides of each removal. Use `--slow` where relevant and check example and benchmark targets separately. |
| Python | After dependency changes run `mise run python-sync`. Build once with `mise run python-build` and use `mise run python-test-file -- <file-or-node-id>`. Cover parity, runtime docs, golden harness, SABR, namespace and tooling suites. Run both fast and slow golden selections, including xdist. Check `mise run python-lint`. |
| WASM | Run `mise run wasm-test` for changed bindings and current packages. Reuse `mise run wasm-test-built` for focused facade and declaration reruns. Verify the harness and docs-tool scripts and all three TypeScript configurations. |
| Separate roots | Run `uv run --no-sync pytest -W error docs-site/tests` and `uv run --no-sync pytest -q goldens/generators/quantlib/test_generate.py` explicitly. Reconcile discovery of `.agents/skills/finstack-human-code-review/tests` and `finstack-quant-py/benchmarks/bench_bindings.py`. Run changed auxiliary checks directly. |
| Gate and CI | Exercise `scripts/tests/test_gate_parity.py`, `test_slice_gate.py` and `test_materialization_baseline_orchestration.py`, then check `mise run slice-gate --dry-run`. Verify stage mapping, failure propagation and standalone mode. |

Run **`mise run all --full` once at the end**. It includes the normal `mise run all` stages plus the affected documentation, doctest and slow tiers. Use `mise run all --full --from <stage>` only for a valid PR-stage resume. Preserve fast, slow and documentation results separately. No ad hoc gate, release job or publication is necessary.

Close the work with an evidence summary containing the following.

1. A before/after inventory by runner and tier with all changed, moved, added and retired IDs mapped to items 01–24, all 74 removal decisions and no unexplained omissions. Distinguish manual diagnostics from tests and inner assertions from collected cases.
2. The 152-path comparison, unchanged independent expectations, metric warnings and tolerances, successful negative controls for every repaired blind spot, and the remaining explicitly documented limitations. Investigate any lost production branch or untested contract before closure.
3. The 20 Rust and 8 Node harness results, all 33 lessons, runnable examples, separate suites and full gate outcomes. Document any failures or unmet conditions as open work.
4. Comparable elapsed times and work counts for the golden run, pricing and gate reuse, with observed variability. Only claim savings supported by those measurements. Record the decisions to retain independent checks, including release profiles, separately from any blocked work.

<a id="removal-list"></a>

## Removal list

These are **candidates**, subject to the checks in Phase 6. Each location is a file followed by its baseline lines. Links open the first indicated line in the working tree. `Same` means the candidate file. For rows with several cases, the retained checks cover the group collectively. For D, the right side identifies meaningful behavior to preserve. `Py/` and `Wasm/` use the roots defined above. Rust paths omit `finstack-quant/`.

### A · Core, Models, Calibration and umbrella · 28 cases

| ID | Candidate | Retain | Coverage or reason | Cases |
| --- | --- | --- | --- | ---: |
| A01 | [core/tests/math/interp.rs 28, 445](../../../finstack-quant/core/tests/math/interp.rs#L28) | [Same 39, 487, 515](../../../finstack-quant/core/tests/math/interp.rs#L39) | Five strategies, construction and interior knots | 10 |
| A02 | [core/tests/math/interp.rs 998, 1014, 1029, 1452](../../../finstack-quant/core/tests/math/interp.rs#L998) | [Same 39, 191, 279, 297, 351, 1398](../../../finstack-quant/core/tests/math/interp.rs#L39) | Monotone-convex endpoints and log-linear round trip | 4 |
| A03 | [core/src/math/special_functions/tests.rs 187](../../../finstack-quant/core/src/math/special_functions/tests.rs#L187) | [Same 615](../../../finstack-quant/core/src/math/special_functions/tests.rs#L615) | Stricter normal probability round trips and tails | 1 |
| A04 | [core/tests/expr/ast.rs 99](../../../finstack-quant/core/tests/expr/ast.rs#L99) | [Same 85](../../../finstack-quant/core/tests/expr/ast.rs#L85) | RollingMean structural equality | 1 |
| A05 | [core/src/dates/calendar/tests/rule.rs 425, 441](../../../finstack-quant/core/src/dates/calendar/tests/rule.rs#L425) | [core/src/dates/calendar/tests/rule_coverage.rs 328](../../../finstack-quant/core/src/dates/calendar/tests/rule_coverage.rs#L328) | Both adjustment directions on 1 January 2025 | 2 |
| A06 | [core/src/dates/fx.rs 305](../../../finstack-quant/core/src/dates/fx.rs#L305) | [core/src/dates/calendar/business_days.rs 881](../../../finstack-quant/core/src/dates/calendar/business_days.rs#L881) | Unknown calendar error belongs in Core | 1 |
| A07 | [core/tests/cashflow/primitives.rs 92](../../../finstack-quant/core/tests/cashflow/primitives.rs#L92) | [core/src/money/tests/mod.rs 99](../../../finstack-quant/core/src/money/tests/mod.rs#L99) | NaN amount rejected by Money | 1 |
| A08 | [valuations/fx/src/fx_touch_option/types.rs 555](../../../finstack-quant/valuations/fx/src/fx_touch_option/types.rs#L555) | [core/src/money/tests/mod.rs 99](../../../finstack-quant/core/src/money/tests/mod.rs#L99) | Payout fails during Money construction | 1 |
| A09 | [valuations/fx/tests/fx_settlement/mod.rs 356](../../../finstack-quant/valuations/fx/tests/fx_settlement/mod.rs#L356) | [core/src/dates/calendar/business_days.rs 953](../../../finstack-quant/core/src/dates/calendar/business_days.rs#L953) | Joint calendar addition never reaches FX settlement | 1 |
| A10 | [models/src/correlation/recovery/tests.rs 112](../../../finstack-quant/models/src/correlation/recovery/tests.rs#L112) | [models/src/correlation/recovery/constant.rs 184](../../../finstack-quant/models/src/correlation/recovery/constant.rs#L184) | Constant recovery and loss fraction | 1 |
| A11 | [models/src/credit/scoring/tests.rs 260](../../../finstack-quant/models/src/credit/scoring/tests.rs#L260) | [Same 303](../../../finstack-quant/models/src/credit/scoring/tests.rs#L303) | PD category with tighter probability bounds | 1 |
| A12 | [models/tests/models/simplicity_parity.rs 267](../../../finstack-quant/models/tests/models/simplicity_parity.rs#L267) | [core/tests/types/rates.rs 155](../../../finstack-quant/core/tests/types/rates.rs#L155) | Non-finite decimal rate input | 1 |
| A13 | [calibration/src/solver/bracketing/tests.rs 301](../../../finstack-quant/calibration/src/solver/bracketing/tests.rs#L301) | [core/tests/math/brent.rs 506](../../../finstack-quant/core/tests/math/brent.rs#L506) | All sign pairs covered by Brent. Keep signed zero at 334 | 1 |
| A14 | [src/schema.rs 377, 425](../../../finstack-quant/src/schema.rs#L377) | [Same 572, 621](../../../finstack-quant/src/schema.rs#L572) | Default tests cover valid bond and malformed maturity with pointer | 2 |

### B · Statements, Margin, Scenarios and Factor · 19 cases

| ID | Candidate | Retain | Coverage or reason | Cases |
| --- | --- | --- | --- | ---: |
| B01 | [statements/tests/spec/registry_tests.rs 466, 495, 555](../../../finstack-quant/statements/tests/spec/registry_tests.rs#L466) | [statements/tests/statements/registry_dynamic.rs 95, 126, 149](../../../finstack-quant/statements/tests/statements/registry_dynamic.rs#L95) | Registry listing, duplicate and multiple namespaces | 3 |
| B02 | [statements/src/dsl/parser.rs 625, 641, 653, 687, 755, 775](../../../finstack-quant/statements/src/dsl/parser.rs#L625) | [statements/tests/dsl/dsl_tests.rs 70, 130, 240, 270, 93, 58, 293](../../../finstack-quant/statements/tests/dsl/dsl_tests.rs#L70) | Public parser covers grouping, lag, conditional, precedence and syntax errors | 6 |
| B03 | [statements/tests/dsl/capital_structure_dsl_tests.rs 79](../../../finstack-quant/statements/tests/dsl/capital_structure_dsl_tests.rs#L79) | [statements/tests/dsl/dsl_tests.rs 293](../../../finstack-quant/statements/tests/dsl/dsl_tests.rs#L293) | Malformed capital-structure expression | 1 |
| B04 | [statements/tests/integration/money_integration_tests.rs 670](../../../finstack-quant/statements/tests/integration/money_integration_tests.rs#L670) | [statements/src/types/value.rs 185](../../../finstack-quant/statements/src/types/value.rs#L185) | Money conversion and scalar rejection | 1 |
| B05 | [statements/src/types/value.rs 170](../../../finstack-quant/statements/src/types/value.rs#L170) | [statements/tests/builder/builder_tests.rs 594](../../../finstack-quant/statements/tests/builder/builder_tests.rs#L594) | Scalar construction and amount | 1 |
| B06 | [statements/tests/statements/market_standards_tests.rs 837](../../../finstack-quant/statements/tests/statements/market_standards_tests.rs#L837) | [statements/tests/forecast/time_series_tests.rs 8](../../../finstack-quant/statements/tests/forecast/time_series_tests.rs#L8) | Quarterly lag with first period missing | 1 |
| B07 | [statements-analytics/src/analysis/ecl/tests/engine.rs 651](../../../finstack-quant/statements-analytics/src/analysis/ecl/tests/engine.rs#L651) | [statements-analytics/tests/statements_analytics/analysis_ecl.rs 273](../../../finstack-quant/statements-analytics/tests/statements_analytics/analysis_ecl.rs#L273) | Stage 1 at 75% conversion and 11,700 loss | 1 |
| B08 | [margin/src/registry/tests.rs 190](../../../finstack-quant/margin/src/registry/tests.rs#L190) | [Same 89](../../../finstack-quant/margin/src/registry/tests.rs#L89) | Full PSD validation of v2.6 parameters | 1 |
| B09 | [margin/src/calculators/im/haircut.rs 499](../../../finstack-quant/margin/src/calculators/im/haircut.rs#L499) | [margin/src/types/collateral.rs 555](../../../finstack-quant/margin/src/types/collateral.rs#L555) | Cash, gold and equity haircuts | 1 |
| B10 | [scenarios/src/engine/tests.rs 81](../../../finstack-quant/scenarios/src/engine/tests.rs#L81) | [scenarios/tests/hierarchy_targeting/mod.rs 709](../../../finstack-quant/scenarios/tests/hierarchy_targeting/mod.rs#L709) | Reject composition of no specifications | 1 |
| B11 | [scenarios/tests/shocks/boundary_conditions_test.rs 291](../../../finstack-quant/scenarios/tests/shocks/boundary_conditions_test.rs#L291) | [scenarios/tests/engine/engine_edge_cases_test.rs 219](../../../finstack-quant/scenarios/tests/engine/engine_edge_cases_test.rs#L219) | Missing target warning names the instrument | 1 |
| B12 | [factor/src/credit/calibration/tests.rs 1082](../../../finstack-quant/factor/src/credit/calibration/tests.rs#L1082) | [factor/tests/factor/credit_calibration.rs 488](../../../finstack-quant/factor/tests/factor/credit_calibration.rs#L488) | Missing observation fails before hierarchy selection | 1 |

### C · Valuations · 45 cases

| ID | Candidate | Retain | Coverage or reason | Cases |
| --- | --- | --- | --- | ---: |
| C01 | [valuations/fx/tests/fx_option/test_instrument.rs 140](../../../finstack-quant/valuations/fx/tests/fx_option/test_instrument.rs#L140) | [Same 124](../../../finstack-quant/valuations/fx/tests/fx_option/test_instrument.rs#L124) | Positive call PV | 1 |
| C02 | [valuations/fx/tests/fx_option/test_instrument.rs 206, 235](../../../finstack-quant/valuations/fx/tests/fx_option/test_instrument.rs#L206) | [valuations/fx/tests/fx_option/test_calculator.rs 327, 165](../../../finstack-quant/valuations/fx/tests/fx_option/test_calculator.rs#L327) | Delta and volatility override | 2 |
| C03 | [valuations/fx/tests/fx_option/test_implied_vol.rs 92](../../../finstack-quant/valuations/fx/tests/fx_option/test_implied_vol.rs#L92) | [Same 65](../../../finstack-quant/valuations/fx/tests/fx_option/test_implied_vol.rs#L65) | Recover 15% volatility from unchanged starting point | 1 |
| C04 | [valuations/fx/tests/fx_option/test_edge_cases.rs 426](../../../finstack-quant/valuations/fx/tests/fx_option/test_edge_cases.rs#L426) | [valuations/fx/tests/fx_option/test_calculator.rs 309](../../../finstack-quant/valuations/fx/tests/fx_option/test_calculator.rs#L309) | Reject currency mismatch | 1 |
| C05 | [valuations/fx/tests/fx_spot/integration/market_standards.rs 16, 253](../../../finstack-quant/valuations/fx/tests/fx_spot/integration/market_standards.rs#L16) | [valuations/fx/tests/fx_spot/cashflows.rs 50](../../../finstack-quant/valuations/fx/tests/fx_spot/cashflows.rs#L50)<br>[valuations/fx/tests/fx_spot/pricing.rs 11](../../../finstack-quant/valuations/fx/tests/fx_spot/pricing.rs#L11) | T+2 exchange and EUR/USD value | 2 |
| C06 | [valuations/fx/tests/fx_spot/pricing.rs 68](../../../finstack-quant/valuations/fx/tests/fx_spot/pricing.rs#L68) | [valuations/fx/tests/fx_spot/edge_cases.rs 221](../../../finstack-quant/valuations/fx/tests/fx_spot/edge_cases.rs#L221) | Missing market with error context | 1 |
| C07 | [valuations/fx/tests/fx_spot/construction.rs 122, 234](../../../finstack-quant/valuations/fx/tests/fx_spot/construction.rs#L122) | [Same 11](../../../finstack-quant/valuations/fx/tests/fx_spot/construction.rs#L11) | Builder already checks both currencies and amount | 2 |
| C08 | [valuations/equity/tests/equity/pricer_tests.rs 92, 206, 212](../../../finstack-quant/valuations/equity/tests/equity/pricer_tests.rs#L92) | [valuations/equity/tests/equity/types_tests.rs 160, 108, 114](../../../finstack-quant/valuations/equity/tests/equity/types_tests.rs#L160) | Yield and quantity defaults, explicit quantity | 3 |
| C09 | [valuations/rates/tests/deposit/edge_cases.rs 35, 309](../../../finstack-quant/valuations/rates/tests/deposit/edge_cases.rs#L35) | [valuations/rates/tests/deposit/pricing.rs 12](../../../finstack-quant/valuations/rates/tests/deposit/pricing.rs#L12)<br>[valuations/rates/tests/deposit/metrics/par_rate.rs 6](../../../finstack-quant/valuations/rates/tests/deposit/metrics/par_rate.rs#L6) | Zero-rate PV and par, retain holder value | 2 |
| C10 | [valuations/rates/tests/deposit/pricing.rs 223](../../../finstack-quant/valuations/rates/tests/deposit/pricing.rs#L223) | [Same 333](../../../finstack-quant/valuations/rates/tests/deposit/pricing.rs#L333) | Exact equality on repeated valuation | 1 |
| C11 | [valuations/rates/tests/deposit/metrics/dv01.rs 75](../../../finstack-quant/valuations/rates/tests/deposit/metrics/dv01.rs#L75) | [valuations/rates/tests/deposit/metrics/year_fraction.rs 103](../../../finstack-quant/valuations/rates/tests/deposit/metrics/year_fraction.rs#L103) | Builder rejects equal dates before DV01 | 1 |
| C12 | [valuations/rates/tests/deposit/metrics/par_rate.rs 126](../../../finstack-quant/valuations/rates/tests/deposit/metrics/par_rate.rs#L126) | [valuations/rates/tests/deposit/metrics/year_fraction.rs 103](../../../finstack-quant/valuations/rates/tests/deposit/metrics/year_fraction.rs#L103) | Same invalid dates before par rate, keep explicit rate case | 1 |
| C13 | [valuations/rates/tests/deposit/integration/market_standards.rs 119](../../../finstack-quant/valuations/rates/tests/deposit/integration/market_standards.rs#L119) | [valuations/rates/tests/deposit/metrics/par_rate.rs 47](../../../finstack-quant/valuations/rates/tests/deposit/metrics/par_rate.rs#L47) | Par rate on the same deposit | 1 |
| C14 | [valuations/rates/tests/fra/validation/market_standards.rs 72, 90, 108](../../../finstack-quant/valuations/rates/tests/fra/validation/market_standards.rs#L72) | [valuations/rates/tests/fra/pricing.rs 75, 126](../../../finstack-quant/valuations/rates/tests/fra/pricing.rs#L75)<br>[valuations/rates/tests/fra/metrics/par_rate.rs 16](../../../finstack-quant/valuations/rates/tests/fra/metrics/par_rate.rs#L16) | Off-market pay and receive signs, par versus forward | 3 |
| C15 | [valuations/rates/tests/ir_future/test_construction.rs 23](../../../finstack-quant/valuations/rates/tests/ir_future/test_construction.rs#L23) | [valuations/rates/tests/ir_future/test_market_standard.rs 350](../../../finstack-quant/valuations/rates/tests/ir_future/test_market_standard.rs#L350) | Default futures specification | 1 |
| C16 | [valuations/rates/tests/irs/cashflows.rs 727](../../../finstack-quant/valuations/rates/tests/irs/cashflows.rs#L727) | [Same 185](../../../finstack-quant/valuations/rates/tests/irs/cashflows.rs#L185) | Strengthen dates and legs first | 1 |
| C17 | [valuations/rates/tests/irs/metrics/theta.rs 99, 122](../../../finstack-quant/valuations/rates/tests/irs/metrics/theta.rs#L99) | [Same 149](../../../finstack-quant/valuations/rates/tests/irs/metrics/theta.rs#L149) | Tighter absolute theta bound implies finiteness | 2 |
| C18 | [valuations/rates/tests/irs/metrics/dv01.rs 429](../../../finstack-quant/valuations/rates/tests/irs/metrics/dv01.rs#L429) | [Same 130](../../../finstack-quant/valuations/rates/tests/irs/metrics/dv01.rs#L130) | 400–455 range, retain signed DV01 | 1 |
| C19 | [valuations/rates/tests/irs/metrics/pv_fixed.rs 89](../../../finstack-quant/valuations/rates/tests/irs/metrics/pv_fixed.rs#L89) | [Same 197](../../../finstack-quant/valuations/rates/tests/irs/metrics/pv_fixed.rs#L197) | Tighter positive fixed-leg PV bounds | 1 |
| C20 | [valuations/rates/tests/cap_floor/metrics/gamma.rs 83](../../../finstack-quant/valuations/rates/tests/cap_floor/metrics/gamma.rs#L83) | [Same 249](../../../finstack-quant/valuations/rates/tests/cap_floor/metrics/gamma.rs#L249) | Cap gamma with finite result | 1 |
| C21 | [valuations/rates/tests/cap_floor/metrics/theta.rs 91](../../../finstack-quant/valuations/rates/tests/cap_floor/metrics/theta.rs#L91) | [Same 184](../../../finstack-quant/valuations/rates/tests/cap_floor/metrics/theta.rs#L184) | Bounded cap theta covers the finiteness check | 1 |
| C22 | [valuations/rates/tests/cap_floor/metrics/vega.rs 83](../../../finstack-quant/valuations/rates/tests/cap_floor/metrics/vega.rs#L83) | [Same 419](../../../finstack-quant/valuations/rates/tests/cap_floor/metrics/vega.rs#L419) | Cap vega with upper bound | 1 |
| C23 | [valuations/rates/tests/swaption/metrics/gamma.rs 7](../../../finstack-quant/valuations/rates/tests/swaption/metrics/gamma.rs#L7) | [Same 89](../../../finstack-quant/valuations/rates/tests/swaption/metrics/gamma.rs#L89) | Payer gamma with finite range | 1 |
| C24 | [valuations/rates/tests/swaption/bermudan_pricing.rs 696](../../../finstack-quant/valuations/rates/tests/swaption/bermudan_pricing.rs#L696) | [Same 729](../../../finstack-quant/valuations/rates/tests/swaption/bermudan_pricing.rs#L729) | Same 500 paths and seed 42, retain tree calculation | 1 |
| C25 | [valuations/fixed-income/tests/inflation_linked_bond/test_edge_cases.rs 32](../../../finstack-quant/valuations/fixed-income/tests/inflation_linked_bond/test_edge_cases.rs#L32) | [valuations/fixed-income/tests/inflation_linked_bond/test_pricing.rs 315](../../../finstack-quant/valuations/fixed-income/tests/inflation_linked_bond/test_pricing.rs#L315) | Same TIPS issue and maturity | 1 |
| C26 | [valuations/fixed-income/tests/inflation_linked_bond/test_pricing.rs 471](../../../finstack-quant/valuations/fixed-income/tests/inflation_linked_bond/test_pricing.rs#L471) | [Same 98](../../../finstack-quant/valuations/fixed-income/tests/inflation_linked_bond/test_pricing.rs#L98) | TIPS PV bounds imply positivity | 1 |
| C27 | [valuations/fixed-income/tests/bond_future/types.rs 33](../../../finstack-quant/valuations/fixed-income/tests/bond_future/types.rs#L33) | [Same 888](../../../finstack-quant/valuations/fixed-income/tests/bond_future/types.rs#L888) | Bond future construction | 1 |
| C28 | [valuations/fixed-income/tests/convertible/test_edge_cases.rs 95](../../../finstack-quant/valuations/fixed-income/tests/convertible/test_edge_cases.rs#L95) | [valuations/fixed-income/tests/convertible/test_pricing_basic.rs 202](../../../finstack-quant/valuations/fixed-income/tests/convertible/test_pricing_basic.rs#L202) | Convertible edge covered by basic pricing | 1 |
| C29 | [valuations/credit/src/cds_tranche/pricing/tests.rs 123](../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/tests.rs#L123) | [valuations/credit/tests/cds_tranche/params_tests.rs 27](../../../finstack-quant/valuations/credit/tests/cds_tranche/params_tests.rs#L27) | Reject Student-t with two degrees of freedom | 1 |
| C30 | [valuations/tests/instruments/cds/test_cds_metrics.rs 1439](../../../finstack-quant/valuations/tests/instruments/cds/test_cds_metrics.rs#L1439) | [Same 629](../../../finstack-quant/valuations/tests/instruments/cds/test_cds_metrics.rs#L629) | Bounded CDS metric already excludes zero | 1 |
| C31 | [valuations/tests/instruments/cds_index/metrics_risk.rs 66](../../../finstack-quant/valuations/tests/instruments/cds_index/metrics_risk.rs#L66) | [Same 650](../../../finstack-quant/valuations/tests/instruments/cds_index/metrics_risk.rs#L650) | Stronger index risk bound | 1 |
| C32 | [valuations/tests/instruments/cds_index/market_conventions.rs 108, 176, 124](../../../finstack-quant/valuations/tests/instruments/cds_index/market_conventions.rs#L108) | [valuations/tests/instruments/cds_index/construction.rs 183, 205](../../../finstack-quant/valuations/tests/instruments/cds_index/construction.rs#L183) | IG and iTraxx conventions, keep distinct HY version | 3 |
| C33 | [valuations/tests/instruments/cds_tranche/market_standards_tests.rs 382, 398](../../../finstack-quant/valuations/tests/instruments/cds_tranche/market_standards_tests.rs#L382) | [valuations/tests/instruments/cds_tranche/expected_loss_tests.rs 109, 124](../../../finstack-quant/valuations/tests/instruments/cds_tranche/expected_loss_tests.rs#L109) | Homogeneous and 50-issuer loss cases, keep 10 issuers | 2 |

### D · Tests of setup and local logic · 21 cases

| ID | Candidate | Retain | Coverage or reason | Cases |
| --- | --- | --- | --- | ---: |
| D01 | [core/src/dates/periods/tests.rs 601](../../../finstack-quant/core/src/dates/periods/tests.rs#L601) | [Same 301](../../../finstack-quant/core/src/dates/periods/tests.rs#L301) | Fiscal year compared to itself | 1 |
| D02 | [core/tests/infrastructure/explain.rs 97](../../../finstack-quant/core/tests/infrastructure/explain.rs#L97) | [Same 5](../../../finstack-quant/core/tests/infrastructure/explain.rs#L5) | Branch in test code, keep disabled default | 1 |
| D03 | [factor/src/risk/types.rs 165, 198](../../../finstack-quant/factor/src/risk/types.rs#L165) | [factor/src/risk/parametric.rs 323](../../../finstack-quant/factor/src/risk/parametric.rs#L323) | Local sums, retain actual parametric decomposition | 2 |
| D04 | [factor/src/primitives/dependency.rs 181, 197](../../../finstack-quant/factor/src/primitives/dependency.rs#L181) | [factor/src/matching/filter.rs 136](../../../finstack-quant/factor/src/matching/filter.rs#L136) | Enum readback, retain matching and serialization | 2 |
| D05 | [factor/src/primitives/definition.rs 120](../../../finstack-quant/factor/src/primitives/definition.rs#L120) | [factor/src/primitives/factor_types.rs 82](../../../finstack-quant/factor/src/primitives/factor_types.rs#L82)<br>[factor/tests/factor/config.rs 14](../../../finstack-quant/factor/tests/factor/config.rs#L14) | Literal fields, retain ID and configuration checks | 1 |
| D06 | [statements/tests/dsl/capital_structure_dsl_tests.rs 89](../../../finstack-quant/statements/tests/dsl/capital_structure_dsl_tests.rs#L89) | [statements/tests/statements/evaluator_tests.rs 64](../../../finstack-quant/statements/tests/statements/evaluator_tests.rs#L64)<br>[statements/tests/builder/builder_tests.rs 293](../../../finstack-quant/statements/tests/builder/builder_tests.rs#L293) | Two scalar nodes never reach capital structure | 1 |
| D07 | [valuations/fx/tests/fx_spot/construction.rs 35, 45, 75, 86, 131, 169, 179, 224](../../../finstack-quant/valuations/fx/tests/fx_spot/construction.rs#L35) | [Same 11, 56, 98](../../../finstack-quant/valuations/fx/tests/fx_spot/construction.rs#L11)<br>[valuations/fx/tests/fx_spot/edge_cases.rs 34, 43](../../../finstack-quant/valuations/fx/tests/fx_spot/edge_cases.rs#L34) | Eight direct field readbacks, retain builders, rejection and pricing | 8 |
| D08 | [valuations/rates/tests/ir_future/test_construction.rs 33, 41](../../../finstack-quant/valuations/rates/tests/ir_future/test_construction.rs#L33) | [valuations/rates/tests/ir_future/test_market_standard.rs 116, 350](../../../finstack-quant/valuations/rates/tests/ir_future/test_market_standard.rs#L116) | Hard-coded SOFR and Eurodollar helper defaults | 2 |
| D09 | [valuations/tests/instruments/cds_tranche/market_standards_tests.rs 22, 56](../../../finstack-quant/valuations/tests/instruments/cds_tranche/market_standards_tests.rs#L22) | [Same 267, 288](../../../finstack-quant/valuations/tests/instruments/cds_tranche/market_standards_tests.rs#L267) | Tuple arithmetic, retain real tranche constructors | 2 |
| D10 | [Wasm/src/api/core/currency.rs 131](../../../finstack-quant-wasm/src/api/core/currency.rs#L131) | [core/src/currency.rs 333](../../../finstack-quant/core/src/currency.rs#L333)<br>[Wasm/tests/facade/core_rust_owned.test.mjs 28, 431](../../../finstack-quant-wasm/tests/facade/core_rust_owned.test.mjs#L28) | Rust parser bypasses JS wrapper, retain both owners | 1 |

### E · Python and repository checks · 7 cases

| ID | Candidate | Retain | Coverage or reason | Cases |
| --- | --- | --- | --- | ---: |
| E01 | [Py/tests/test_valuations_rust_owned_boundaries.py 74](../../../finstack-quant-py/tests/test_valuations_rust_owned_boundaries.py#L74) | [Py/tests/test_valuations_typed_instruments.py 152](../../../finstack-quant-py/tests/test_valuations_typed_instruments.py#L152) | TermLoan rejected by Bond.from_json | 1 |
| E02 | [Py/tests/test_typed_rates_instruments.py 161](../../../finstack-quant-py/tests/test_typed_rates_instruments.py#L161) | [Py/tests/test_typed_instruments_roundtrip.py 56](../../../finstack-quant-py/tests/test_typed_instruments_roundtrip.py#L56) | Swap factory round trip, retain hand-written pricing | 1 |
| E03 | [Py/tests/test_models_rates_dtsm.py 25](../../../finstack-quant-py/tests/test_models_rates_dtsm.py#L25) | [Py/tests/parity/test_contract_topology.py 508](../../../finstack-quant-py/tests/parity/test_contract_topology.py#L508) | Removed DTSM import and attribute | 1 |
| E04 | [Py/tests/test_schema_registry.py 82, 252, 145](../../../finstack-quant-py/tests/test_schema_registry.py#L82) | [Py/tests/test_schema_access.py 161, 173](../../../finstack-quant-py/tests/test_schema_access.py#L161) | Canonical bond and invalid JSON, keep field diagnostics | 3 |
| E05 | [scripts/tests/test_check_python_materialization_regressions.py 94](../../../scripts/tests/test_check_python_materialization_regressions.py#L94) | [Same 101](../../../scripts/tests/test_check_python_materialization_regressions.py#L101) | Materialization checker with stronger path assertion | 1 |
