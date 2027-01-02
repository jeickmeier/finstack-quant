# Scenario execution and horizon methodologies

All 17 decisions are accepted. The [Scenarios register](../FOLLOW_UPS.md#scenarios)
tracks implementation and validation separately. The inventory below compares
the 2027-01-01 working tree with the reconciliation baseline
`54cce58c9851d1eb25a100d695e210ac7b4084ae`. The integration base is `91fc5882d1e7da861ccf7a814a3a478274c5de0f`.
The source hashes refer to the merged tree. The shared source list covers
the Scenarios delta against that integration base.

## Verification results

The independent reviews covered the Rust owners and their inline and
integration tests, host bindings, fixtures, generated contracts, notebooks,
benchmarks and test selection against the baseline above. The review found
no change to runner selection or CI configuration. The [register](../FOLLOW_UPS.md#scenarios)
retains the items that lack complete evidence.

| Check | Observed result on 2027-01-01 |
|---|---|
| Rust Scenarios | All 511 tests passed together after the live hazard fit correction. The 700 bp CDX case passed in 34.215 seconds in the workspace rerun after intermittent timeouts. |
| Focused controls | All 21 hazard recalibration tests, 18 statement cases and 101 Money unit tests passed. Independent rational arithmetic reproduced all 2,076 addition and subtraction controls, including the two approved half-even corrections in [core conventions](../core-conventions/README.md). |
| Downstream Rust | Portfolio passed 804 tests. The opt-in reference exporter was skipped. All 365 attribution cases passed. The correlation case passed in 17.108 seconds in the standard run and 35.044 seconds in release. |
| Default goldens | All 257 Rust, 271 Python and 251 WASM cases passed in their respective host suites. The Rust run includes the six-month published theta case that timed out in the earlier standalone run. |
| Slow goldens | 8 Rust and 202 Python cases passed. The Python runner reported 135 expected unresolved Bloomberg metrics. These include 127 CDS option, three bond, two cap or floor, two swap and one swaption warnings. These comparisons remain unresolved. |
| Hosts | All 238 focused Python cases and 153 notebooks passed on the rebuilt extension, including eight Scenarios notebooks and seven affected downstream examples. All 242 wasm-bindgen tests passed after two helpers switched to the production JSON reader. All 2,744 Node tests passed, including the unchanged Recovery01 case after regeneration with numerical live fit checks and exact report evidence. |
| Benchmark smoke | Criterion test mode passed 22 Scenarios, 19 scaling, 19 attribution, 31 attribution scaling and 10 portfolio workflow cases with optimization disabled. Attribution scaling also passed optimized. The unoptimized materialization probe exceeded its time limit. The optimized run passed all four cases. Cold loading 5,000 distinct instruments took 636.528 ms at p95, under the 1,000 ms hard limit and over the 500 ms target. Warm p95 was 11.625 ms against 250 ms. |

Review corrections included duplicate fields in nested templates, mandatory
target rollback, host key ordering, archived hazard and carry evidence,
and attribution labels that could reconcile while claiming a move in an
undeclared factor. The [repeated IG46 par fit](07-hazard-quote-shocks.md)
caught drift on a second zero shock. Both fits now pass the original quote
and pricing controls with fresh evidence. The independent controls in each
record distinguish the economic results from agreement among hosts. The
checks above record individual runs. Separate product qualification is
required below.

Before integration with master, `mise run gen-write` and the standard
`mise run all` stages passed, using the prescribed stage resumes. Rust
passed all 20,912 selected tests with 194 skipped. The full Python stage
passed 9,992 tests with one worker followed by 153 notebooks. Earlier
runs had credit timeouts and lost a Python worker during restored tranche
pricing. The reruns kept the original deadlines, selections and tolerances.

After integration with `91fc5882d1`, regeneration and the Python build
succeeded. All 511 Rust Scenarios tests, the Rust exact portfolio Money
control, 175 focused Python tests and 154 focused WASM tests passed.
The full workspace results above apply to the Scenarios parent. The
merge retained master's product methods. The integrated cases explicitly
provide the original zero-day settlement calendar, persistent Gaussian
factor and COPULA seed for January 15, 2025 (`13538627617570133540`).
The [range accrual](13-market-time-roll.md#range-accrual-integration-with-master),
[deposit](14-carry-aggregation.md#approved-separate-principal-and-interest-controls),
[FX payment cut](14-carry-aggregation.md#same-day-fx-forward-settlement-after-integration)
and [cross-gamma](15-horizon-attribution-and-returns.md) records describe
the approved paired checks and reference changes.

The [single-name accrual discrepancy](07-hazard-quote-shocks.md#open-single-name-accrual-on-default-discrepancy)
remains material even where current CDS controls pass.

The original 2026-11-05 audit at `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`
assigned 28 Rust files. The reconciliation baseline listed 42.
The [source inventory](coverage.json) maps
**57 assigned production-source files** under [Scenarios](../../../../finstack-quant/scenarios/src)
to their decisions, with **35 algorithm-bearing, 17 support, 5 dedicated test and 0 generated**.
Each `files` entry fingerprints the working source. The prior inventory and
its fingerprints remain available at the reconciliation baseline.
`shared_sources` separately fingerprints changes in other Rust source trees.
Its `ledger_scope` identifies the existing owner when the path appears in a
financial ledger. A null scope means no matching path was found. Those
dependencies and the five embedded JSON assets are outside the Scenarios
Rust count.

## Valuation boundary

On 2027-01-01 the owner reserved valuation changes for the separate
valuation PR. Earlier checks on withdrawn product code give no evidence
of current product qualification. Open dependencies include single-name
CDS accrual (007), positive live index-futures marks (008), full
credit deal preparation (010), spread consumption
and composite reconciliation (011), reset discovery and dated volatility
eligibility (013), holder marks, lifecycle cash and native settlement
coverage (014–015). Replay under 017 checks the captured method and
its results. It cannot establish that a product method is correct. No product
methodology or protected valuation reference is amended here.

## Algorithm inventory

Every register item was **partially implemented** at baseline. The second
column identifies the parts already present, missing or in conflict. Paths
in the next two columns start at [src](../../../../finstack-quant/scenarios/src)
and [tests](../../../../finstack-quant/scenarios/tests) unless otherwise indicated.
The cited tests are evidence locations. Their strength depends on their
inputs, independent references and observed behavior.

| Decision | Reconciliation baseline | Working implementation and consumer | Evidence and qualification boundary |
|---|---|---|---|
| [SCENARIOS-001](01-specification-and-composition.md#accepted-decision-for-checked-scenario-specifications-and-ordered-composition) Specification | Stable priority sort, single-roll checks and distinct commodity units existed. Composition synthesized IDs and node mode could default to interpolation. | `spec/scenario.rs`, `spec/validation.rs` and `spec/operations.rs` bind caller IDs, checked operation domains, match mode and hierarchy policy for both direct and template inputs. | `scenarios/spec_validation_test.rs`, `engine/tests.rs` in src and host admission cases cover empty and nested composition, duplicate fields, zero actions and omitted elections. |
| [SCENARIOS-002](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution) Execution | Market and instrument staging existed. Native replacement batches could change failure order. The engine published before statement execution. | `engine/runner.rs`, `effects.rs` and `statements.rs` stage the roll, serial market and inventory changes, bindings and checked evaluation. A provider factory scopes replay state to each run, including portfolio use. | `engine/unresolved_targets_test.rs`, `integration/statement_test.rs` and `scenarios/par_cds_bump.rs` exercise prerequisite errors, late rollback and first failure. Optional carry has its own completeness rules. |
| [SCENARIOS-003](03-hierarchy-resolution.md#accepted-decision-for-typed-scenario-hierarchy-expansion-and-overlap) Hierarchy | Opening expansion, family filtering and depth precedence existed. Reports omitted the authored index, matched path and suppression evidence. | `engine/hierarchy.rs` uses core hierarchy resolution, verifies the retained typed target at dispatch and records the selection for restore. | `hierarchy_targeting/mod.rs` and `data/hierarchy_overlap.json` cover repeated selectors and mixed families. Host hierarchy cases also check duplicate keys and conditioning. |
| [SCENARIOS-004](04-fx-and-equity-shocks.md#accepted-decision-for-frozen-fx-and-checked-equity-scenario-shocks) FX and equity | Pair shocks used a fixed cashflow-date reference. Missing equity targets could yield partial success, conflicting with the exact-target contract. | `adapters/fx.rs`, `equity.rs` and `report/prices.rs` bind ordered FX quotes and diagnostic observations, qualify equity currencies and preserve delivered levels for repricing. | `scenarios/market_shock_targets.rs` covers both quote directions, missing cross legs, fixed observations and Money and binary64 limits. `engine/unresolved_targets_test.rs` checks rollback. |
| [SCENARIOS-005](05-direct-rate-shocks.md#accepted-decision-for-typed-direct-rate-and-cpi-parameter-shocks) Rates and CPI | Continuous-zero and annual CPI shocks existed. Conditioned grids and earlier adjustments needed source-based checks. | `adapters/curves.rs` uses core discount and projection bucket times and CPI pillar bumps. `report/curves.rs` retains source and delivery state. | `shocks/curve_invariants_test.rs` and `curve_variants_test.rs` cover mixed projection moves, original clocks, CPI annual growth and the fixed anchor. |
| [SCENARIOS-006](06-node-delivery-solve.md#accepted-decision-for-exact-scenario-coordinates-and-checked-node-delivery) Nodes | The [linear shock curve](06-node-delivery-solve.md#amendment-2026-12-20-linear-shock-curve) already replaced the inverse solve. Approximate matching, simple-tenor fallback and the `0Y` alias remained. | `spec/coordinates.rs` and `adapters/curves.rs` resolve native time, dates and tenors for exact selection or an explicitly interpolated shock curve. | `shocks/tenor_shocks_test.rs`, `curve_invariants_test.rs` and `adapters/tests/curves.rs` in src cover close coordinates, clock differences, collisions, zero and off-grid nodes. The superseded inverse rank and residual tests do not apply. |
| [SCENARIOS-007](07-hazard-quote-shocks.md#accepted-decision-for-native-hazard-shocks-and-exact-cds-scenario-replay) Credit curves | Par-CDS discount selection was already explicit. Native intensity and independent recovery elections were missing. A later spread request could trigger horizon replay. | `adapters/curves.rs`, `engine/runner.rs` and calibration's `recalibration/hazard.rs` distinguish intensity, par quotes, original observations and recovery. `report/curves.rs` retains fit and source evidence. | `scenarios/par_cds_bump.rs` and calibration's `recalibration/tests/hazard.rs` address quote identity, basis, mixed order, zero and horizon coverage. The host replay cases use `data/hazard_replay.json` with the calibration example `03_single_name_hazard.json` to check delivered par spreads and survival. |
| [SCENARIOS-008](08-commodity-and-vol-index.md#accepted-decision-for-typed-commodity-and-volatility-index-scenario-shocks) Commodity and volatility index | Dedicated percent and point operations existed. Core already separated observed spot from the price strip. Signed and zero outcomes needed end-to-end confirmation. | `adapters/curves.rs` and core `price_curve.rs` preserve the native grid and interpolation. Commodity forwards and volatility-index futures apply their own quotation, settlement and delivery rules. | `shocks/curve_invariants_test.rs` and `scenarios/market_shock_targets.rs` check signed prices, zero levels, positive log domains and contract quote precedence. Standalone curve identity alone cannot establish a product's units. |
| [SCENARIOS-009](09-volatility-surface-shocks.md#accepted-decision-for-exact-scenario-volatility-grid-shocks) Volatility | Exact surface lookup and wipeout support existed. The automatic fixed-strike calendar warning conflicted with the separately elected diagnostic. | `spec/types.rs`, `adapters/vol.rs` and `report/volatility.rs` select a typed Cartesian grid, change annual sigma and reconcile the resulting cells. The caller selects any subsequent diagnostic. | Inline `adapters/vol.rs` tests and `shocks/bucket_filtering_test.rs` exercise empty and exact selections, zero, clocks and axes. Fixed-strike variance checks establish only the stated grid diagnostic. |
| [SCENARIOS-010](10-correlation-shocks.md#accepted-decision-for-checked-scenario-correlation-shocks) Correlations | Conversion through `TrancheStrike` and removal of the prepay-default operation were already present. An inventory scan could edit an inactive correlation. | `adapters/basecorr.rs`, `structured_credit.rs` and `report/credit.rs` check index dependencies, detachments and selected stochastic copulas against the pricing owner. | Inline `engine/tests.rs` and host cases cover the 700 bp detachment, selected IDs and rejection boundaries. The scalar route rejects a sector or matrix reduction even at zero. Its tests do not establish support for pricing those structures. |
| [SCENARIOS-011](11-instrument-overrides.md#accepted-decision-for-checked-scenario-instrument-overrides) Instruments | Price factors compounded and composite descent stopped on a match. Attribute matching ignored case, and absent matches could warn and continue. | `adapters/instruments.rs` and `engine/instrument_shocks.rs` select occurrences, check spread and price routes and record paths. Valuations owns settlement Z-spread dispatch, composite contributions and signed marks. | `shocks/instrument_shocks_test.rs` and `scenarios/composite_shocks.rs` cover branch order, repeated definitions, warmed valuations, breakdowns and rollback. A recorded override alone cannot prove pricing consumption. |
| [SCENARIOS-012](12-statement-bindings.md#accepted-decision-for-checked-scenario-forecast-shocks-and-rate-bindings) Statements | Money scaling existed. Generated forecasts became overrides and bindings reconstructed tenor dates. | `adapters/statements.rs`, `engine/statements.rs` and `report/statements.rs` use stored cells, resolved source dates, explicit accrual and compounding, ordered edits and one statement evaluation. | `integration/statement_test.rs` and `integration/fx_and_bindings_test.rs` cover growth preservation, Decimal changes, dated quotes, cutoff, missing inputs and late failure. |
| [SCENARIOS-013](13-market-time-roll.md#accepted-decision-for-checked-scenario-time-rolls-and-horizon-replay) Rolls | Curve conditioning and projected observations existed. Hazard replay was automatic. Carry and subsequent pricing could see different volatility clocks. | `adapters/time_roll.rs` coordinates exact or adjusted dates, fixing elections, surface aging and explicit hazard requotes with core, cashflows and calibration. Horizon analysis shares the roll. | `integration/time_roll_test.rs`, `adapters/tests/time_roll.rs` in src and `scenarios/par_cds_bump.rs` exercise identity, calendar and endpoint errors, fixing coverage and hazard dates. |
| [SCENARIOS-014](14-carry-aggregation.md#accepted-decision-for-checked-scenario-roll-carry-and-native-aggregation) Carry | Endpoint pricing could bypass an unregistered pricer. Settlement cash was converted to the opening mark currency. | `adapters/carry.rs` and `report/carry.rs` use product cash APIs, checked endpoint marks, per-slot native Money and portfolio sizing. Failed rows contribute no currencies. | `integration/time_roll_carry_test.rs`, `data/roll_inventory.json` and portfolio's `src/tests/scenarios.rs` cover cuts, repeated holdings, signed sizing and incomplete coverage. |
| [SCENARIOS-015](15-horizon-attribution-and-returns.md#accepted-decision-for-checked-scenario-horizon-attribution-and-returns) Horizon | Shared attribution existed. The method could default and inconsistent derived returns or marks could survive restoration. | `horizon.rs` and attribution's `pnl_support/horizon.rs` bind endpoint marks and settlement cash to the attribution controls and result, including ACT/365F normalization. | `integration/horizon.rs`, `scenarios/horizon_theta_parity.rs` and both risk-horizon host suites cover normalization, residuals, restoration and crossed fixings. Theta parity checks agreement only. |
| [SCENARIOS-016](16-historical-template-parameters.md#accepted-decision-for-checked-event-inspired-stress-templates) Templates | Five assets and component selection existed. Independent composite priority and warning-only retarget failures conflicted with ordered mandatory selection. | `templates/json.rs` and `templates/registry.rs` admit the catalogue, derive ordered blocks through composition and retain binding lineage for execution and replay. | `templates/mod.rs` and `data/templates_built.json` pin catalogue behavior. Explicit subsets and full stresses have distinct prerequisites. These parameters are stylized, without a historical calibration claim. |
| [SCENARIOS-017](17-reports-and-replay.md#accepted-decision-for-checked-scenario-reports-and-replay) Reporting | Counts, changes and a state envelope existed. Authored, active and changed effects, cancellations and executable input identity were not independently established. | `report/actions.rs`, `standalone.rs`, `invalidation.rs` and `envelope/snapshot.rs` reconcile ordered effects and net invalidation. Portfolio uses the manifest for reuse. Replay requires captured inputs and the producing build. | Inline engine and envelope tests, `scenarios/canonical_contract.rs` and `scenarios/report_serialization.rs` cover cancellation, identity, tampering and inventory presence. `data/canonical/scenario.*` pins the historical specification bytes and digest separately from application replay. |

## Evidence and discrepancy boundaries

The original audit recorded detachment unit mismatches, commodity percentages
in basis-point fields and requested shocks without corresponding measured
changes. The baseline already routed detachment basis points through
`TrancheStrike` and exposed dedicated commodity operations. In the current
contract, 10 percent is a relative change of 0.10, one basis point is
0.0001 and a correlation increment of 0.01 adds one percentage point.
Volatility-index points are absolute index levels. Price percentages
compound in execution order. Spread changes add in basis points.

The [template inputs](../../../../finstack-quant/scenarios/data/templates)
cover LTCM 1998, GFC 2008, COVID 2020, the 2022 rate shock and SVB 2023.
The [scenario benchmarks](../../../../finstack-quant/scenarios/benches)
exercise application and scaling. [Portfolio scenarios](../../../../finstack-quant/portfolio/src/scenarios.rs)
and [exposure](../../../../finstack-quant/portfolio/src/exposure.rs) also consume
the engine. Full repricing, native holding size, reporting FX refresh and
warning handling require checks in those callers.

### Host and artifact coverage

[PyO3](../../../../finstack-quant-py/src/bindings/scenarios) and
[WASM](../../../../finstack-quant-wasm/src/api/scenarios) delegate to Rust.
The [Python declarations](../../../../finstack-quant-py/finstack_quant/scenarios),
[parity ledger](../../../../finstack-quant-py/parity_contract.toml),
[facade](../../../../finstack-quant-wasm/exports/scenarios.js),
[wire schemas](../../../../finstack-quant/scenarios/schemas) and
[generated TypeScript types](../../../../finstack-quant-wasm/types/generated/scenarios)
describe the transport. The [notebooks](../../../../finstack-quant-py/examples/notebooks/06_scenarios)
exercise composition, tagged curves, credit, event stresses and horizon returns.

| Surface | [Python tests](../../../../finstack-quant-py/tests) | [WASM facade tests](../../../../finstack-quant-wasm/tests/facade) |
|---|---|---|
| Admission, hierarchy and cancellation | `test_scenario_admission.py`, `test_scenario_hierarchy.py`, `test_scenario_resolution_mode.py` | `scenario_admission.test.mjs`, `scenario_hierarchy.test.mjs` |
| Market, inventory, composition, templates and restore | `test_scenario_curve_coordinates.py`, `test_scenarios_engine_parity.py`, `test_scenarios_wasm_parity.py` | `scenarios.test.mjs`, `scenarios_parity.test.mjs` |
| Hazard replay | `test_scenarios_hazard.py` | `scenarios_hazard.test.mjs` |
| Portfolio admission and effective dates | `test_portfolio_scenario_spec_validation.py`, `test_application_report_effective_as_of_parity.py` | `portfolio_scenario_validation.test.mjs`, `application_report_effective_as_of_parity.test.mjs` |
| Statements, roll, carry and horizon | `test_scenario_carry.py`, `test_risk_horizon.py`, `test_plots_scenarios.py` | `scenario_carry.test.mjs`, `risk_horizon.test.mjs` |

Shared cases include `tests/data/scenarios_wasm_parity.json` and
`tests/fixtures/application_report_effective_as_of.json` under Python,
and `tests/fixtures/host_parity.json` under Portfolio.
Schema conformance, host agreement and round trips test representation.
Financial qualification requires the independent controls described by
each decision, including unchanged inputs on mandatory failure.

Shared owners include [core market lifecycle](../core-market/context-lifecycle.md),
[fixing materialization](../cashflows/16-fixing-materialization.md),
[rate shocks](../core-market/rate-shocks.md) and [attribution](../attribution/README.md).
