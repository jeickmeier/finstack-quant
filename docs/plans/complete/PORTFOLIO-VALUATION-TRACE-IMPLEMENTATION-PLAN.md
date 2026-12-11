# Portfolio valuation and risk implementation plan

**December 8, 2026 · Proposed work · Correctness → performance → architectural simplification**

Start by making selective and fresh valuations agree and making reported risk financially interpretable. Then remove repeated model work. Finish by removing redundant ownership, validation and reporting paths. Each numbered item below is a reviewable change with a regression test and an exit condition. The plan is a sequence for implementation. No changes or results are claimed here.

| Phase | Start with | Exit evidence |
|---|---|---|
| [1. Correctness](#1-correctness) | C1 selective reuse, C2–C3 false zeroes | All six audit probe groups have permanent tests. Changes in value, units, eligibility and coverage are explained and visible to callers. |
| [2. Performance](#2-performance) | P1 direct-hazard tranches, P2 American Greeks | Instrumented work counts fall, full-reprice comparisons hold and repeatable timings support the changes. |
| [3. Simplification](#3-architectural-simplification) | A1 instrument ownership, A2 composite traversal | One authoritative path per decision, with equivalent public results, failure ordering and workload coverage. |
| [Qualification](#verification-and-release) | Run after each affected batch and once on the final tree | Comparable baselines, no unexplained numerical changes, generated outputs and gate results recorded. |

## Baseline and overlapping work

The local December 8 audit is in `docs/audits/2026-12-08-valuation-trace/`. Its archived release revision is `976754b803`. The planning checkout was `master` at `6ec21e5813` with concurrent changes to the executor, results, benchmarks and bindings. Source paths below are relative to `finstack-quant/` unless specified. The audit directory is Git-ignored. Move the **cases and assertions** into maintained test and benchmark modules during implementation. No test, build or documentation generator should depend on local audit files.

**Reconcile the destination first.** Record the implementation SHA, dirty paths and any merged fixes. The separate `fix/portfolio-audit-remediation` branch at `6bd53cf392` contains work from the December 6 plan. Inspect its relevant diffs and tests against the chosen base. Integrate the applicable changes in dependency order, preserving the current executor's deterministic merge and shared-lot behavior. Avoid pulling unrelated margin, optimization or attribution changes into this effort. Leave the existing plan and its work log intact.

| Existing work to reuse | Where to finish it |
|---|---|
| S16 `cd7f95db0d` expands discount sources to overnight aliases in portfolio and factor routing | C1 verifies it on the audit swap, then covers changed linkage, both market states and incomplete evidence. |
| S4 `1b95bbd275`, S3 `b70ffae250`, S2 `bf6dcd44cd`, follow-up `ab5f4fd07b` supply frozen FX, signed sizing, basis metadata and bucketed vega | C4 preserves these tests, adds actual shock identity and propagates composite bases. The branch still consults a name allowlist. |
| S6 `87e66bf478` exposes limited coverage and alternate pricing signals | C5–C6 retain useful coverage evidence and enforce one canonical base price. Reconcile callers and fixtures with the final failure policy. |

Run each old case against the actual destination before editing. If it already passes, retain or extend the regression and record the owning change. Require a failing counterexample for remaining defects. Keep the original 250-position fixture and the two failed default-grid cases reproducible. Add only the benchmark scaffolding needed to measure the same cases before and after each change.

Use the accepted [valuation and failure policy](../../decisions/financial/portfolio-execution/03-valuation-profiles-and-failures.md), [selective reuse rules](../../decisions/financial/portfolio-execution/05-dependencies-and-selective-reuse.md), [aggregation rules](../../decisions/financial/portfolio-execution/10-metric-aggregation-and-reporting.md), [valuation lifecycle](../../decisions/financial/valuations-framework/pricing-lifecycle.md) and [metric orchestration](../../decisions/financial/valuations-framework/metric-orchestration.md) as the financial contracts for these cases.

## 1. Correctness

C1–C3 can be developed independently. C4 establishes the units and compatibility checks needed by C5. C6 uses those outcomes to qualify best effort. C7 is independent of portfolio aggregation and must precede P2. Close C8 before comparing bucket timings.

### C1. Invalidate stale selective results

**Owners** — `portfolio/src/{dependencies,scenarios,valuation}.rs`, `evaluation/{plan,state,executor}.rs` under that source tree, `portfolio/src/sensitivity/traits.rs`, `valuations/src/instruments/composite/instrument.rs` and `core/src/market_data/context/{getters,ops_bump}.rs`.

1. Put expansion of typed discount-source changes in one helper used by selective repricing, scenarios and factor routing. Resolve forward aliases and credit-index bindings in the opening and target markets. Union, deduplicate and restore holding order. Cover source removal, replacement and changes in which source is selected.
2. Record internal conversion currencies and actual FX dependencies when valuing composite primitives. A reporting-only FX refresh may reuse a qualified native mark. Native FX exposure requires repricing. Account for inverse, triangulated and newly eligible routes. Keep explicit FX scenarios on their existing full path. Avoid pricing each leg again to discover dependencies.
3. Resolve series, version and maturity through the same tranche-index selection as pricing. Track selected base correlation, aggregate and applicable issuer hazards. If selection cannot be proven, invalidate the affected index users. This is a source-review risk. Prove it with a two-tenor test before changing the selector.
4. At selective admission compare the normalized request, effective sensitivity settings including grid and bump, as-of, model and registry, provider, overrides, reporting basis, ordered holdings and opening state. Reuse existing prepared-state identity where it proves equality. Bind the change evidence to the target. An unverified key list, altered or restored prior, incompatible settings or incomplete required risk cannot alone establish reuse. Recompute unresolved rows, or the whole job when its identity is uncertain. Cover raw endpoints and preserve the original provenance of rows genuinely reused.

**Regression tests** — extend `portfolio/tests/{selective_repricing,evaluation_plan,integration_scenarios}.rs` and the branch's `overnight_alias.rs`. Port `linked.rs` and assert the following.

| Change | Required result |
|---|---|
| USD 10m overnight IRS, independent collateral, +10 bp to USD-OIS | Source alone, source plus alias, scenario P&L and fresh pricing agree. PV moves from −207,489.240504 to −162,015.752774. P&L is **+45,473.487730 USD**. |
| USD 100 plus EUR 100 in a USD composite, EUR/USD 1.10 → 1.20 | Native USD mark moves from 210 to 220. A separate EUR cash holding keeps native PV and updates reporting FX. |
| Same metric IDs, grid switched to 4Y and 6Y | Exactly the fresh qualified keys and values, with no old buckets. Also change only bump size and only the risk policy. |
| Nondefault tranche correlation changes, index relinks, old source disappears | Match fresh valuation or the same missing-input error. Include a default-tenor control and an unrelated holding. |

Compare row identities and order, native and base PV, FX route, every measure and outcome, entity totals, NAV and first error. Use counters to prove a known-clean row stays unpriced with authoritative evidence. Repeat with empty manifests, duplicate keys, shared lots of opposite sign and equal IDs with different terms. Benchmark `portfolio_valuation` selective, shared-lot and dependency groups plus `portfolio_workflows` scenario P&L. Report dirty count and actual pricer calls alongside latency.

### C2. Price and risk the same FX delivery state

In `valuations/fx/src/fx_option/pricer.rs` extract one validated lifecycle decision used by PV and Greeks. Distinguish live options, cash payoff due, confirmed lapse, unknown exercise, outstanding physical exchange and settled delivery. Use the existing FX forward input resolver for the exchange. Differentiate the signed discounted exchange, including quoted spot conversion and foreign discounting. Confirm the semantics of forward and premium-adjusted deltas, rate risk and theta for this state. An unsupported convention must be explicit. Remove the blanket expiry zero for pending deliveries.

**Tests** — in `valuations/fx/tests/fx_option/{test_instrument,test_greeks,test_edge_cases}.rs` and a strict portfolio case, use the audit's EUR 1m call, strike 1.10, spot 1.20, flat zero curves, December 7–9, 2026. On December 8 assert USD 100,000 PV, ±1 pip PVs 100,100 and 99,900, delta 1,000,000 USD per unit and **USD 100/pip**. Cover calls, puts, long, short, nonzero curves, spot settlement conventions, expiry, delivery inclusive and first settled day. Validate cash-at-strike midpoint, missing exercise error and no volatility requirement for a confirmed exchange. Benchmark live and pending cases in `fx_pricing`.

### C3. Resolve IRS cross-gamma by curve role

In `valuations/rates/src/irs/metrics/ir_convexity.rs` use the same discounting resolution as `irs/pricer.rs` and select the actual core bump target for nodal or parametric curves. Resolve the effective projection source. Preserve a deliberate zero for a genuine single source. Propagate missing, invalid or unsupported required inputs. Validate the four independent shock combinations.

**Tests** — extend `valuations/rates/tests/irs/metrics/ir_convexity.rs` and strict portfolio coverage with `rates.rs`. Use a USD 10m 5Y payer, 4% fixed, 4.5% projection, 4% flat nodal and equivalent Nelson–Siegel discounting. Independently bump both curves by ±1 bp and price PV only. Both representations must give the same four corners and **−1.17652466 USD/bp²**. The stored derivative is per decimal rate squared. Multiply it by `1e-8` once for this comparison. Test receiver sign, a non-unit bump, a linked source and missing data. Benchmark both curve representations in `swap_pricing`.

### C4. Aggregate only compatible, correctly sized measures

**Owners** — `valuations/core/src/metrics/registry/engine.rs`, product metric registrations and calculators, `valuations/src/metrics/aggregation.rs`, `portfolio/src/{valuation,metrics,primitive,results}.rs` and `portfolio/src/dataframe/valuation.rs`.

1. Inventory every currently summed base and qualified key against its producer. Extend the existing aggregation declaration with the minimum identity needed for the emitted result. Include linearity, size basis, actual factor and role, unit, currency where monetary, shock convention and width, sign, and horizon or clock when relevant. Supply dynamic facts from the calculator when settings decide the basis. In particular, a bond's selected workout yield, direct curve, quote replay and callable OAS risks can differ under the spelling `dv01`.
2. Keep raw instrument amounts intact. Apply signed lot sizing exactly once to extensive position measures. Ratios and yields remain intensive. Freeze the valuation's conversion evidence for monetary values in their actual currencies. Remove the later market argument and PV-ratio inference from aggregation and its callers. Factor quantities use no FX. Preserve checked products, ordered compensated reductions by entity and portfolio, and exact factor coordinates.
3. Maintain separate typed totals for incompatible bases. A key-only query with multiple bases must expose ambiguity. Do not publish their sum or turn it into zero. Keep undeclared or nonadditive outputs at holding level. Carry the basis through composite results and qualified child keys. Update tables, lookup, series and reporting consumers together. Complete the declaration inventory and regression matrix before deleting the duplicate string rule in the same change.
4. Keep completeness by metric and scope. A published zero counts. Zero qualified contributions give no value. An explicitly partial subtotal must expose its omissions and cannot satisfy a complete-total lookup.

**Tests** — extend `portfolio/tests/{aggregation_metrics,aggregation_grouping_and_df,valuation_fx}.rs`. Direct and wrapped EUR stock at 1.20 both total **one share**. A negative two-lot holding totals −2 shares. EUR 10 of monetary risk at frozen 1.25 remains USD 12.50 at zero PV after spot changes to 1.10. Reject missing required FX. Keep bucketed vega monetary and anonymous leg labels unaggregated. Cover opposite positions, equal and different theta horizons, z-spread versus hazard CS01, equivalent units, cancellation and representable scale × FX products with extreme intermediates.

For the callable pair in `bonds.rs`, preserve individual signed estimates near −432.662567 and +346.027595 under separate bases. The mixed −86.634973 total must disappear. Reprice both under one direct parallel shock and require zero net sensitivity. Confirm matching-basis pairs still net. Benchmark `portfolio_metrics` with 250 and 3,000 holdings, many qualified keys and mixed currencies. Update synthetic fixtures to declare real bases so a fast empty reduction cannot pass.

### C5. Make eligibility and execution use the same product facts

- **Bond coupons.** In `valuations/fixed-income/src/bond/types/traits.rs` and `metrics/price_yield_spread/dm.rs` share the calculator's structural floating-coupon predicate. Exclude DiscountMargin before enrichment for fixed-only schedules. Keep required quote, fixing and projection validation for eligible trades. Preserve the existing model-specific BucketedCs01 rule.
- **Composite legs.** In `valuations/src/instruments/composite/{instrument,reporting}.rs` resolve the same primitive paths, selected child models, registry, multipliers and compatible output bases for admission and reporting. Preserve parent-specific FX01 handling. Validate malformed children even when no metric applies. An applicable child with missing basis or failed inputs cannot silently disappear. Declare the fixed bullet's actual direct DV01 basis at the owner. Only group it with the deposit when the shock and unit match.

**Tests** — port `composite.rs` and the menu half of `bonds.rs` into `valuations/src/instruments/composite/tests.rs`, fixed-income bond tests and `portfolio/tests/evaluation_plan.rs`. Flat and nested two-share AAPL plus deposit must both have PV near 989,516.67 and `delta::AAPL = 2` through direct and portfolio APIs. A compatible deposit and bullet must reconcile to the signed leg sum and independent common curve shocks. Incompatible required child bases need an explicit diagnostic. Check both strict and best effort. For a fixed bullet plus FRN requesting DV01 and DiscountMargin, keep both DV01s and only the FRN margin. Remove a required FRN input to exercise a true failure. Benchmark the mixed menu and `composite_pricing` with equal primitive exposure at different depths.

### C6. Keep canonical PV and metric coverage together

Change `valuations/core/src/pricer/{registry/dispatch,enrichment}.rs`, `instruments/lifecycle.rs` under that core crate and `portfolio/src/evaluation/executor.rs`. Separate admission of the validated base result and required details from the atomic enrichment batch. Return the admitted result plus the typed failed metric or dependency when an isolated risk failure can be reported. Remove the second `Instrument::value` call. Strict risk fails on an eligible calculation error. Best effort retains the exact admitted mark, withholds the failed enrichment batch and records the failed and withheld keys. Base validation, pricing, FX, scaling or assembly failures abort either policy.

**Tests** — extend `portfolio/tests/valuation_fallback.rs` and `evaluation_plan.rs` with a counting pricer whose alternate value differs, one failed dependency after a successful sibling, a base failure and a PV-only call. Require one base invocation, no alternate call, stable first error and no leaked partial batch. Distinguish absent, inapplicable, withheld, failed, published zero and no risk requested through reports and restored results. Exercise serial, parallel and shared-lot execution. Benchmark success and handled risk failures separately in `portfolio_valuation`.

### C7. Respect calculator selection regardless of request order

Change `valuations/core/src/metrics/sensitivities/option_greeks.rs`. Keep reusable native numerical values in a private typed context entry, following `valuations/fx/src/fx_option/metrics/delta_conventions.rs`. Only the selected calculator publishes its own metric. Preserve intentional companion outputs such as ThetaPeriodDays when theta actually runs. Respect non-native model dispatch, non-daily rolls, configured widths and the distinction between raw and normalized instruments.

**Tests** — port the custom-registry part of `fx.rs` into equity option and registry tests. A replacement Gamma returning 123 must run exactly once for Gamma alone and either Delta/Gamma order. Delta alone must neither publish Gamma nor invoke its override. Cover replacement failures, duplicates, daily and weekly theta and two separate requests with different markets. Exercise native FX Greeks as a second provider. Compare both orders in `option_pricing` and retain `fd_greeks` as a wider control.

### C8. Make the bucket benchmark exercise valid risk

In `portfolio/benches/bench_common.rs` provide positive discount factors through the longest default shock breakpoint on every curve needed by the bond and tranche cases. Preserve the original in-range knots and distinguish the extended fixture from the audit reproduction. Keep the failing linear extension from 0.78 at 5Y and 0.60 at 10Y as a negative test of `core/src/market_data/term_structures/common/factor.rs`. Its implied 30Y factor is −0.12. Check target and adjacent breakpoints. Leave production validation and requested tenors intact.

Run the bond and tranche cases on both the repaired default grid and the audit grid `[0.25, 0.5, 1, 2, 3, 4, 5, 6, 7, 8, 10]` years under separate case IDs. Assert the actual requested, qualified keys and full-reprice values outside timing. Report fixture-driven changes separately from implementation effects.

**Phase 1 exit** — run the matrix for `linked`, `fx`, `rates`, `bonds`, `composite` and `override` on the integrated tree. Preserve the independent corner and scenario constructions. Require exact IDs, statuses, dates, order and FX provenance. Use exact Money and map equality for equivalent deterministic execution paths. For independent formulas, apply the owner's existing tolerances in the stated units. Compare rounded audit values only at displayed precision, and assert the nonzero magnitude separately. Require strict and best-effort agreement on valid cases. Update the expected-output register for changes in units, coverage and qualified totals before recording new performance baselines.

## 2. Performance

Use the corrected tree as the performance baseline. Capture counters before each optimization, including the source-only estimates below. A discrepancy means the measured path needs investigation. Avoid optimizing a branch the fixture never enters. Reuse the existing `ValuationResult::with_metric_seed`, private `MetricContext` extensions and request-scoped calibration provider. Keep prepared data out of serialized results. Skip preparation or retention when a PV-only request does not need it. No process-wide cache.

### P1. Re-discount direct-hazard tranche rows

**Owners** — `valuations/credit/src/cds_tranche/pricing/{engine,prepared,sensitivities}.rs`, `cds_tranche/metrics/dv01.rs` and `cds/metrics/dv01.rs` within the credit crate.

- Retain the projection actually used for base PV, including accrual, upfront, surviving notional, writedown, premium and true within-period default payment dates. Extend the base pricer's private seed with these rows. Use the existing discount function and curve clock for pure discount shocks. Keep the prepared correlation path, which varies a different input.
- Condition a direct bucket market once. Derive each shock from pristine conditioned state and verify restoration after both success and error. Do not change joint parallel semantics. Re-project when conditioning changes the projection basis or when hazard replay, index binding, correlation, dates, recovery, copula, overrides or selected model can alter the rows.
- Compare every up/down endpoint and qualified bucket with independent full pricing on the exact shocked markets. Include homogeneous 125-name equity and mezzanine tranches, heterogeneous names, alternate copula, different discount clock, seasoned, eroded, upfront and expired cases. Test a calibrated-hazard counterexample where re-discounting alone must disagree.

**Exit** — for the live direct fixture, PV, PV + DV01 and PV + DV01 + 11 buckets each require **one loss projection**, down from 1, 3 and 25. Assert the same positive PMF count as PV alone using `take_pmf_evaluations` in the owning pricing module. Prove rate-only changes still produce nonzero sensitivity. Extend `cds_tranche_pricing` and compare the full book, one tranche and the 248-row control in `portfolio_valuation`.

### P2. Compute only requested option tree shocks

In `valuations/equity/src/equity_option/{types,pricing/black}.rs` use C7's private state to retain prepared market inputs, raw unit PV and only the needed bumped prices. Use the existing grid and model in `models/src/trees/binomial_tree.rs`. Distinguish the ±1% delta stencil from the volatility-dependent gamma width. Keep volatility floors, rate scaling, dividend phases and exercise dates. Roll the grid for daily theta and retain the general dated calculation for other tenors.

| Live American call menu | Source count before | Required tree prices including PV |
|---|---:|---:|
| PV | 1 | 1 |
| Delta | 10 | 3 |
| Daily Theta alone | Verify before editing | 2 |
| Delta then Theta | 20 | 4 |
| Theta then Delta | 11 | 4 |

Add a test-only count at the actual tree price call. Compare individual and combined Greeks with independently rebuilt bumps and dated rolls. Cover puts, Bermudan rights, discrete dividends, zero volatility, near-expiry and alternate model selection. Retain the replacement Gamma regression. Benchmark both orders, single Greeks and the complete bundle with a European closed-form control in `option_pricing`. The audit's 3.19 versus 1.85 ms order gap should disappear within measurement noise.

### P3. Reuse credit source validation across dependency shocks

In `calibration/src/recalibration/{provider,hazard}.rs` route `DependencyMarketReplay` through `recalibrate_from_par_spreads_cached` with the original source identity context and actual target market. Preserve zero-shock identity validation, upfront par centering, original quote treatment and forced target replay. Remove redundant uncached wiring once callers use this path.

Exercise the public provider from module tests and count `HAZARD_REPLAY_CALLS`. For one shared recipe, one direct discount curve and **24 distinct target states**, budget one source validation plus 24 targets for par quotes (**48 → 25 solves**), with one more centering solve for upfront quotes (**72 → 26**). A second identical position in the same request must add no solves. Count unique target dependencies explicitly if two shocks coincide. Test changed source seed, quote override, recovery, clause, convention, discount input and cache lifetime, concurrent duplicates and retry after failure. Compare hazard nodes, calibrated PV and all risk outputs with isolated uncached reference runs. Extend `credit_cs01_pricing` with actual rate-dependency replay and a direct-hazard control. The original mixed book cannot establish this gain.

### P4. Reuse rates schedules, projected legs and swaption inputs

| Change and owners under `valuations/` | Regression and work budget | Criterion target |
|---|---|---|
| Term IRS in `rates/src/irs/{pricer,cashflow,metrics/register,metrics/annuity}.rs`. Seed unsigned fixed and floating PVs and fixed annuity. Make ParRate consume those dependencies. | PV + ParRate + Annuity + PvFloat + PvFixed builds one schedule per leg, previously three each. Verify both sides, leg signs, stubs, fixing cut, unequal maturities, final payment lag and independently discounted flows. | `swap_pricing` |
| OIS in `rates/src/irs/cashflow.rs` and `core/src/instruments/pricing/overnight/projection.rs`. Separate daily coupon arithmetic from building observation exposures. | No exposure-only prefix/suffix buffers on PV. Keep daily multiplication order. Reconcile coupon PV, par rate, DV01 and exported fixings against `rates/tests/irs/validation/ois_performance_baseline.rs`. Include lookback, observation shift, cutoff, holidays and historical fixings. | `swap_pricing` |
| Physical European swaption in `rates/src/swaption/{types/swaption,pricing/black,metrics/*}.rs`. Return the physical annuity with the forward and reuse a lazy analytical bundle. | For PV with Delta, Gamma and Vega, reduce four floating projections and eight fixed builds to one each. Match standalone measures and independent shocks. Keep cash par-yield settlement, SABR, other models and expiry distinct. | `swaption_pricing` |
| Bermudan in `rates/src/swaption/metrics/bermudan_greeks.rs`. Share the identical Hull–White discount shock pair within a request. | First reproduce the source count. Require **five → three** tree prices for PV + Delta + DV01 in either order, with DV01 = Delta × 1e−4. Keep separately configured gamma shocks and changed model parameters distinct. | `swaption_pricing` with a dedicated Hull–White case |

### P5. Reuse bond schedules and spread pins

1. **Contractual dates and projected amounts.** Work in `valuations/fixed-income/src/bond/{pricing/pricer,types/construction,metrics/dv01}.rs` and `cashflows/src/builder/{orchestrator,pipeline}.rs`. Hand the actual base fixed schedule to the existing fixed-bucket path. Reuse the compiled contractual plan for FRNs. Re-project amounts only when projection inputs, cutoff or fixings change. Within each callable scenario share the schedule between mandatory grid construction and tree rollback. Refit the tree when the curve changes.
2. **Quoted bonds.** In `bond/metrics/{risk_view,effective}.rs` resolve the model and quote driver once. Reuse a correctly pinned spread across BucketedDv01, Cs01 and BucketedCs01 even when Oas was omitted. Separate pinning from an optional unshocked reprice. Preserve the selected model, quote date, settlement entitlement and hazard replay errors.
3. **Street yield.** In `bond/pricing/quote_conversions/yield_price/conventions.rs` replace per-flow scans with one payment-date index recording unique versus ambiguous slots. Allow multiple flows on one unique slot. Reject a missing or ambiguous required slot. Reuse timed flows only for identical settlement, workout and compounding.

**Exit** — one eligible fixed schedule including base, one FRN contractual compile across base plus 44 direct bucket reprices, one schedule per callable scenario and one pin per compatible quote request instead of three. Count the builds and solves at their actual owners. Require linear indexing and lookup work on 12, 60 and 360 payments, replacing 129,600 potential comparisons on the longest fixture. Check discount-only versus projection-only shocks, in-arrears resets, past fixings, custom cashflows, clean versus dirty quotes, ex-coupon boundaries, calls, put schedules, irregular periods, duplicate adjusted dates, last-coupon simple compounding and yield/price round trips. Compare full endpoints and permuted menus with and without explicit Oas. Extend `bond_pricing`, `metrics`, `bond_rates_credit` and the umbrella `bucketed_risk` controls.

**Phase 2 exit** — publish the counter and timing matrix described below. P1 and P2 are the first performance milestones. P3–P5 can then proceed by owning crate. Where a second path or cache produces no repeatable gain, retain the regression and simpler implementation, record the measured result and revisit the hypothesized cause. Never claim an unmeasured speedup.

## 3. Architectural simplification

### A1. Borrow instruments through dispatch and retain ownership only where needed

Trace `portfolio/src/evaluation/executor.rs` → `valuations/core/src/instruments/traits/instrument.rs` → `pricer/registry/dispatch.rs` → `pricer/enrichment.rs` → `instruments/lifecycle.rs` under valuations core. Remove the default concrete `clone_box` made only to obtain a borrowed instrument. Keep dispatch object-safe. Pass the existing immutable portfolio Arc into the owned metric context through the same canonical path. Keep true transformed spread equivalents distinct and keep native seeds off them. Avoid introducing a second pricing entry that skips overridden instrument methods.

**Verification** — extend the clone probe in `pricer/enrichment.rs` through the portfolio boundary. On a normal native portfolio call target zero concrete instrument copies for PV and PV + risk, down from one and two. Count Arc increments separately. Exercise a borrowed standalone call, a custom override, mixed normalized and native measures, explain details, errors and multiple signed lots. Check `portfolio_valuation` PV-only, standard, simple positions and shared-lot cases. Record clone counts, allocation evidence and timing. Reject a change that makes the common path simpler only by losing custom dispatch.

### A2. Validate a composite once and share qualified child prices

**Owners** — `valuations/src/instruments/composite/{spec,instrument,reporting}.rs`, `valuations/src/instruments/json_loader.rs` and `valuations/core/src/pricer/enrichment.rs`.

1. Give one bounded traversal responsibility for depth, global leg count, local invariant checks, weighting and ID definitions. Prevent the generic loader from re-entering a full nested walk when the same validator is already descending. Keep independent external loading fully validated. Compare canonical definitions only when an ID recurs. Preserve detection of conflicting duplicates and never trust ID equality alone.
2. Reuse the primitive selection established in C5 for the parent mark, child details, dependencies and risk. Price each economically identical child once per admitted basis. Include date, model, registry, cash basis, controls, FX and scenario state. Keep path quantities, currency translation and parent adjustments at the right level. Preserve raw endpoint precision and required PV-only details. If two bases genuinely differ, keep their calculations separate.
3. Remove the obsolete repeated validation and matching headline/detail valuation paths. Keep the existing registry, model boundaries, checked arithmetic, ordered reductions and protected raw repricing.

**Verification** — in `composite/tests.rs`, cover flat widths 2/8/32/64 and nested depths 1/2/4/8. Count visits, definition comparisons and actual child price calls. First verify the estimated 510 hash calls for a depth-eight, two-legs-per-level chain. Require one visit per 16 leg entries for one root validation and no full-definition hashing for unique IDs. Check the exact depth and count limits plus one beyond, identical and conflicting definitions, invalid children, unusual currencies, negative weights, custom registries and layered scenarios. Compare headline, path quantities, child PVs, measures, FX provenance and first failure with independent primitive valuation. Benchmark validation alone and end-to-end PV and risk in `composite_pricing`.

### A3. Remove superseded paths and verify consumers

Each change above removes the obsolete implementation it replaces. Finish with a caller audit across portfolio metrics, primitive exposure, scenarios, sensitivity, reporting, calibration and host bindings. Search for surviving alternate FX inference, duplicate allowlists, sibling Greek publication, implicit second pricing and copied schedule builders. Keep distinct economic calculations, such as analytical versus dated theta and yield versus curve DV01. Document which crate owns eligibility, basis, calculation, scaling and conversion. Do not add compatibility aliases or a cross-product cache.

## Verification and release

### Reproducible performance comparisons

Use the registered Criterion targets below. Add cases to these targets before capturing their respective baselines. Use existing `portfolio/benches/support/validity.rs` and add independent expectations for key sets, exposure units, nonzero outputs, full-reprice equivalence and successful coverage. The instrument's own applicability filter alone cannot validate the test. Keep fixture construction, reference calculation and counters outside the measured loop. Time result disposal consistently. Do not combine aggregation of an existing result with pricing.

| Cargo package | Targets to run for the affected items |
|---|---|
| `finstack-quant-portfolio` | `portfolio_valuation`, `portfolio_metrics`, `portfolio_workflows` |
| `finstack-quant-valuations-credit` | `cds_tranche_pricing` |
| `finstack-quant-calibration` | `credit_cs01_pricing` |
| `finstack-quant-valuations-equity` | `option_pricing` |
| `finstack-quant-valuations-fx` | `fx_pricing` |
| `finstack-quant-valuations-rates` | `swap_pricing`, `swaption_pricing` |
| `finstack-quant-valuations-fixed-income` | `bond_pricing`, `metrics`, `bond_rates_credit`, `convertible_pricing` as a control |
| `finstack-quant-valuations` | `bucketed_risk`, `fd_greeks`, `composite_pricing` |

**Portfolio controls.** Port the audit driver's 39 cases. Retain the 250 positions, five USD-reporting funds, January 1, 2025, 17 product types and 164 deposits. Include PV-only, Standard (DV01), bucket and targeted packages, every isolated product group, the 248-position subset, adjacent versus separated tranches and aggregation only. Keep the 250-row shared-lot control, sparse to dense 3,000-position repricing, FX-only refresh and one case near each active scheduling threshold. Verify exact priced rows and successful risk coverage. Use the original USD 222,610,776.75 PV and 247 DV01-bearing rows as historical checks for the unchanged fixture. Reconcile any approved differences by row. The old aggregate −79,700.28 needs basis qualification under C4.

**Historical context.** Four-worker median PV + DV01 was 41.11 and 47.92 ms in two runs, versus 8.56 and 10.22 ms for 248 positions. Aggregation took 33.75–34.85 µs. One tranche with parallel plus bounded buckets took 277–329 ms. The book composition, scheduler and shared machine matter. Excluding tranches changed the workload. The 79% elapsed difference is not a speedup target.

**Protocol.** Pin the machine, compiler, lockfile, optimized bench profile, fixtures, case IDs, sample settings and worker count. Use separate named baselines for one and four workers. Retain the same Criterion results directory when switching code. Use `--test` for smoke only. Confirm the filter matched every expected case. Start with this example once P1's cases exist, then repeat for each relevant target and worker count.

```sh
export RAYON_NUM_THREADS=4
export FQ_BENCH_SAMPLE_SIZE=30 FQ_BENCH_WARM_UP_TIME=3
export FQ_BENCH_MEASUREMENT_TIME=10 FQ_BENCH_NRESAMPLES=10000
mise run rust-bench-crate -- finstack-quant-valuations-credit cds_tranche_pricing --test
mise run rust-bench-crate -- finstack-quant-valuations-credit cds_tranche_pricing --save-baseline pre-p1-t4
# Run the comparison on the candidate with the identical benchmark harness.
mise run rust-bench-crate -- finstack-quant-valuations-credit cds_tranche_pricing --baseline pre-p1-t4
```

- Record a pre-correction snapshot for valid cases, a corrected baseline before Phase 2, and the parent and candidate of each optimization. Re-run the end-to-end book after P1, P2 and the final batch. Use test-only counters in the owning module. Thread-local counters require a controlled calling thread or explicit collection across workers.
- **Proposed acceptance rule.** Report medians, confidence intervals, sample count, work counts, absolute and relative differences. Repeat material changes in a second independent comparison. Claim a speedup only when the improvement repeats outside noise and the workload and output contracts agree. Investigate repeatable regressions over 10% in any unaffected control, including PV-only, before sign-off. Use an existing stricter project threshold where applicable. Keep wall-clock assertions out of unit tests.
- For P1 require a repeatable improvement in tranche risk and check that it reaches the mixed book. For P2 require fewer tree prices and no reproducible order penalty. For the remaining changes pair the stated work budgets with the focused target and a control. If time and counters disagree, profile the release path and record the cause. Keep stack samples separate from elapsed-time estimates.

### Regression commands and cross-language checks

Use scoped checks for each touched package. Existing integration binaries are `portfolio`, `valuations`, `fx`, `rates`, `equity`, `credit`, `fixed-income` and `calibration`. A nested test module is selected by filter. The following are examples from the workspace root.

```sh
mise run rust-lint-crate -- finstack-quant-portfolio
mise run rust-test-integration -- finstack-quant-portfolio portfolio
mise run rust-test-filter -- finstack-quant-valuations-rates ir_convexity --integration rates
mise run rust-test-filter -- finstack-quant-valuations-rates ois_baseline --integration rates
mise run rust-test-crate -- finstack-quant-valuations-fx
mise run rust-test-crate -- finstack-quant-valuations-core
mise run rust-test-crate -- finstack-quant-valuations-credit
mise run rust-test-crate -- finstack-quant-calibration
```

For each surface change, update Rust callers and documentation, Python bindings and matching stub fragments, WASM API and facade, parity ledger, serialized contracts, examples and affected downstream reports together. Keep direct selective repricing Rust-only. Verify existing Python and WASM valuation and scenario workflows with the same numerical cases, especially frozen FX, one-share delta, ambiguous totals, strict errors and coverage. Keep business logic in Rust. Regenerate using `mise run gen-write` after wire, generation, binding or facade changes. Review generated schema and UI fixture differences for expected financial changes. Run relevant host tests and documentation checks.

Use `mise run slice-gate` before each intended slice commit. For an uncommitted batch, use scoped checks then `mise run all` once at completion. Benchmark runs are separate. Attach the final SHA, branch reconciliation, failing and passing regression evidence, numerical changes, benchmark comparisons, unresolved limitations and gate results to the implementation review. Keep the plan as the reference and track execution separately.
