# Algorithm methodology follow-ups

**Status:** open review and implementation backlog. Accepted methodology is
identified in linked records; runtime-change authorization is not implied. **Audit:** 2026-11-05, source revision
`7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

This backlog consolidates **207 review items across 12 source scopes with open items**
in the [algorithm catalogue](README.md). Accepted methodology is identified
in the owning records; other pending decisions retain their labels.
Owning records provide formulas, source/test/reference evidence and scope
limits. The [central follow-ups](../FOLLOW_UPS.md#financial-methodology-audit)
retain cross-domain coordination.

This register owns mutable algorithm work. Records and inventories retain
formulas, observed behavior, material limitations and evidence qualifications,
and link here for action details. Each action has one authoritative entry; use
links for work owned by the central register. Record progress and completion
evidence with the owning entry instead of duplicating task lists in records.

The labels distinguish the work required:

- **Observed** (14): a static implementation, contract, dispatch or
  documentation difference. Its financial impact is not necessarily reproduced.
- **Investigate** (2): a source-derived numerical or economic concern
  requiring targeted reproduction, an independent reference or convergence
  study before a defect conclusion.
- **Decision** (7): a financial convention, supported domain, approximation,
  failure policy or result meaning requiring explicit agreement.
- **Reconciliation** (164): implementation and verification work against an
  accepted contract, including items labelled **Accepted, implementation pending**.
- **Evidence** (20): a particular primary-reference, empirical-calibration,
  independent-fixture or numerical-qualification gap.

These categories are not severity rankings. A decision can expose implementation
work, and an observed difference can require numerical investigation. Earlier
agreed directions remain implementation reconciliation requirements; they are
not reopened as optional choices. The [audit boundary](AUDIT_BOUNDARY.md) records
the source and evidence limits; [ADR 0026](governance/0026-methodology-decisions-and-inventory.md)
defines adoption and independent statuses.

Record closure in this register, linking to the agreed scope/rationale and
appropriate implementation or validation evidence in the owning methodology.
Applied documentation corrections are excluded unless an underlying policy or
runtime question remains. Shared-kernel issues appear at their owner; distinct
product consequences remain in their product scope.

## Scope index

| Source scope | Open items |
| --- | ---: |
| [Core conventions](#core-conventions) | 0 |
| [Core numerics](#core-numerics) | 0 |
| [Core market data](#core-market-data) | 0 |
| [Cashflows](#cashflows) | 0 |
| [Analytic models](#analytic-models) | 0 |
| [Trees and finite differences](#trees-and-finite-differences) | 0 |
| [Monte Carlo models](#monte-carlo-models) | 0 |
| [Credit models and valuations](#credit-models-and-valuations) | 0 |
| [Shared valuation framework](#shared-valuation-framework) | 0 |
| [Rates valuations](#rates-valuations) | 0 |
| [Bond valuations](#bond-valuations) | 0 |
| [Other fixed income](#other-fixed-income) | 0 |
| [Equity and composition](#equity-and-composition) | 1 |
| [FX, commodities and exotics](#fx-commodities-and-exotics) | 0 |
| [Structured credit](#structured-credit) | 1 |
| [Calibration: orchestration, solvers and replay](#calibration-orchestration-solvers-and-replay) | 24 |
| [Calibration: quotes and curve/smile targets](#calibration-quotes-and-curvesmile-targets) | 17 |
| [Calibration: Hull–White and LMM](#calibration-hullwhite-and-lmm) | 15 |
| [Margin: collateral and initial margin](#margin-collateral-and-initial-margin) | 28 |
| [Statements: capital structure](#statements-capital-structure) | 0 |
| [Statements analytics: valuation, comparisons and templates](#statements-analytics-valuation-comparisons-and-templates) | 0 |
| [Statements analytics: credit checks and impairment](#statements-analytics-credit-checks-and-impairment) | 0 |
| [Scenarios](#scenarios) | 17 |
| [Portfolio execution](#portfolio-execution) | 20 |
| [Portfolio attribution](#portfolio-attribution) | 19 |
| [Attribution](#attribution) | 19 |
| [Margin regulatory capital and XVA](#margin-regulatory-capital-and-xva) | 30 |
| [Factor models](#factor-models) | 0 |
| [Features](#features) | 0 |
| [Curve fit](#curve-fit) | 16 |
| [Arrow interchange](#arrow-interchange) | 0 |

## Core conventions

[20 accepted records](core-conventions/README.md). No active items.
The records document the dated cashflow, currency, return and barrier checks.

## Core numerics

[26 accepted records](core-numerics/README.md). No active items.
The records link the checked numerical APIs, input boundaries and regression cases.

## Core market data

[22 accepted records](core-market/README.md). No active items.
The records distinguish market source identity, transformations and consumer behavior.
[Scenario execution](#scenarios) retains its own dispatch and rollback checks.

## Cashflows

The [16 accepted records](cashflows/README.md#methodology-inventory) cover
the implementation and its [evidence limits](cashflows/README.md#evidence-limits).
The [shifted SOFR paydowns](cashflows/07-overnight-compounding.md#paydowns-inside-shifted-coupons-confirmed-2026-12-30)
keep one conversion factor per coupon. The [prepayment](cashflows/10-prepayment-and-mortality.md)
and [default and recovery](cashflows/11-default-and-recovery-assumptions.md)
records identify the tested model assumptions and their scope.

## Analytic models

The [28 accepted records](models-analytic/README.md) cover analytic
premiums and sensitivities, inversion, volatility quotes and surfaces,
rate projections and statistical models. Each record identifies the
tested inputs and the limits of the comparison.

## Trees and finite differences

The [17 accepted records](models-numerical/README.md) cover the
tree and finite-difference methods. The [American exercise decision](models-numerical/pde-exercise-projection.md)
records the cost of three projected grids. The [Heston boundary comparison](models-numerical/black-scholes-and-heston-pde-bridges.md#reconciliation-on-2026-12-30)
documents the limiting equation at zero variance.

## Monte Carlo models

The [28 accepted records](models-monte-carlo/README.md) identify the
process, payoff, estimator and replay contracts. The [simulation budgets](models-monte-carlo/README.md#simulation-acceptance-budgets)
specify which parameter regimes and grids the evidence covers. The
[autocallable decision](models-monte-carlo/20-autocallable.md) distinguishes
decimal contract triggers from low-level binary inputs.

## Credit models and valuations

The [21 accepted records](models-and-valuations-credit/README.md) cover
credit models, pool dependence, CDS legs and options, daily tranche
cash and risk, liquidity and liability management. The records separate
contract checks from market calibration and external reference evidence.

## Shared valuation framework

The [21 accepted records](valuations-framework/README.md) cover valuation
dispatch (`PricingDispatch::Model`, `ValuationProvenance`), unrounded raw PV
kernels, model and volatility resolution, listed products, overnight, TRS and
observation engines, `BumpConfig::is_standard()`, paired Monte Carlo spot
Greeks, the documented `1D` default horizon on `MetricId::Theta`, directional
Taylor VaR, dated conventions, margin risk repricing, and `FinancialBuilder`
validation. All 20 scoped follow-ups were reconciled and closed on 2027-01-01.

## Rates valuations

The [17 accepted records](valuations-rates/README.md) and
[ADR 0029](valuations-rates/0029-rate-option-exercise-and-volatility.md) cover
deposits, FRAs (with explicit opt-in `use_quote_replay`), swaps, basis swaps,
cross-currency swaps (with required `MtMFxResetSpec`), caps and floors,
European and Bermudan swaptions (Hull–White and LMM two-phase train-then-price
LSMC with consistent physical co-terminal gates), rate futures, CMS convexity
and smile-replication chord laws (`CmsOption`/`CmsSwap` retaining
`default_model() -> Black76` with strict surface validation), inflation swaps
(`AnnualGridShortFront`) and options (`InflationCapFloor` retaining
`default_model() -> Black76` with strict surface validation), and repo. All 29
scoped follow-ups were reconciled and closed on 2027-01-01.

## Bond valuations

The [20 accepted records](valuations-bonds/README.md),
[ADR 0011](valuations-bonds/0011-bond-cs01-without-hazard-curve.md), and
[ADR 0028](valuations-bonds/0028-callable-bond-model-selection.md) cover bond
schedules (`CashflowSpec::{ZeroCoupon, Custom}`, `SettledCashHistory`),
settlement clocks, PV models, rates trees (`TreeGridPolicy::{ExactNodes, SnappedSteps}`,
Black–Karasinski and 2-factor OU LSMC interior-boundary benchmarks), structural
Merton simulation and calibration (`MertonMcConfig` signed shortfall
`J(θ) - F·Q` and mandatory `calibration_validation_tolerance_pv`), quoted
yields and spreads (`as_of`-anchored OAS when the curve covers `as_of`,
distinct from settlement-origin vendor screens), multi-curve `AswSwapLegSpec`
(with the standalone amortizing ASW golden and documented Bloomberg `bhccn`
scheduled-maturity difference), no-hazard z-spread CS01, and risk/return
analytics. All 29 scoped follow-ups were reconciled and closed on 2027-01-01.

## Other fixed income

The [17 accepted records](valuations-other-fixed-income/README.md) cover bond
futures, convertibles (defaultable-equity and Tsiveriotis–Fernandes
Pelsser–Vorst centered grid), inflation-linked bonds (31 CFR Part 356 Appendix B
TIPS rounding), loans (`OidEirSpec`), revolving credit (weekly inner grids and
explicit `Recovery01` modes), agency MBS (`MbsPaymentRule`), TBA and dollar
rolls (`surviving_face_financing_rate` and updated published golden), and
fixed-income index TRS. All 19 scoped follow-ups were reconciled and closed on
2027-01-01.

## Equity and composition

[Scope inventory](valuations-equity-and-composition/README.md). Twenty-five of
26 scoped follow-ups were reconciled and closed on 2027-01-01, including
[ADR 0027](valuations-equity-and-composition/0027-vanilla-option-model-selection.md)
adoption, QuantLib equity-option strike-space `[50, 100, 200]` parity,
zero-arbitrage compounded equity TRS carry, `EquityFuture` carry to
`settlement_date`, `CompositeSettledCashflow`, `PrivateMarketsFund` `Nav01` and
schedule separation, required `Equity.quantity`, and `VolIndexFuture` `Dv01`
with required `discount_curve_id`. All Rust, Python, and WASM code for rough
Heston and rough Bergomi adapters is implemented and passes internal and parity
suites; one external-evidence item remains open:

- **Evidence — Independent rough Heston and rough Bergomi reference fixtures.** Obtain independent published or academic rough Heston and rough Bergomi golden reference fixtures to complement the implemented Rust, Python, and WASM adapters and internal finite-grid checks. [Accepted record 11](valuations-equity-and-composition/11-rough-volatility-adapters.md#accepted-decision-for-checked-equity-rough-volatility-adapters).

## FX, commodities and exotics

The [22 accepted records](valuations-fx-and-exotics/README.md) cover
deliverable FX (two-leg `FxSpot` verified against `eurusd_spot_quantlib.json`,
optional booked `quote_amount` on `FxForward` and `FxSwap`), NDFs, listed FX,
vanilla, digital, barrier, touch, variance and quanto FX options, commodities
(mandatory observation calendar on `CommoditySwap`, undiscounted cashflow
export on `CommodityFuture`), and asset and rate exotics (including
`RangeAccrual` `lower_bound <= 0` outer call spreads, callable range accruals,
snowballs, and TARNs). All 22 scoped follow-ups were reconciled and closed on
2027-01-01.

## Structured credit

[Scope inventory](valuations-structured-credit/README.md). Twenty-four of 25
scoped follow-ups were reconciled and closed on 2027-01-01, including agency CMO
discounting on `discount_curve.day_count()` with `SEMI_ANNUAL` compounding,
tranche coupon accrual on opening pre-writedown balance, exact two-branch
`target_oc_required_paydown`, `OasPathFlowSource`, `validate_delinquency`, and
`early_amortization_reason`. All Rust, Python, and WASM code for agency CMO
waterfalls and PAC schedules is implemented and passes synthetic reference and
host parity suites; one external-evidence item remains open:

- **Evidence — Agency CMO deal benchmarks.** Obtain external FNMA/FHLMC/GNMA REMIC prospectus decrement tables or INTEX/Bloomberg deal and PAC benchmarks for the authorized agency pool, class and support rules, seasoned distributions and varying prepayment paths. Qualify endpoint-PSA schedule limits on actual deals. [Accepted record 18](valuations-structured-credit/18-agency-cmo-and-pac.md#accepted-decision-for-agency-cmo-waterfalls-and-dated-pac-contracts).

## Calibration: orchestration, solvers and replay

[Scope inventory](calibration-framework/README.md).

- **Reconciliation — Financial fit acceptance and report semantics.** Implement exact ordered fit rows and native tolerances, complete ratio-only plan summaries, typed stage outcomes, actual work and shared report admission. Qualify the reproduced omitted-ratio case, mixed bases, identity collisions, incomplete and extreme numeric populations, diagnostic-only failure, restoration, replay and host rows. [Accepted record 014](calibration-framework/14-fit-reports.md#accepted-decision-for-fit-acceptance-and-report-semantics).

- **Reconciliation — Weighted global solve and final candidate gates.** Implement exact prepared rows and weights, one checked coordinate map, fallible QR LM and consistent supplied derivatives, and complete final gating before rank. Qualify exact fixed endpoints, near-bound transforms, missing-slot and typed failures, zero-weight rows, final rebuilds, complete work counts, replay and host paths. [Accepted record 012](calibration-framework/12-weighted-global-solve.md#accepted-decision-for-weighted-global-solve-and-final-candidate-gates).

- **Reconciliation — Calibration sensitivities and conditioning.** Implement final-artifact probes and represented stencils, signed derivative bases, typed partial results and bounded direct weighted-Jacobian conditioning. Qualify failed and one-sided probes, exact identities, rank loss, work limits, and existing host and restore paths. [Accepted record 015](calibration-framework/15-sensitivity-diagnostics.md#accepted-decision-for-calibration-sensitivities-and-conditioning).

- **Reconciliation — Dated Hull–White market adapter and fitted state.** Implement exact quote and curve binding, contractual Gaussian swaption pricing, explicit Normal term cap strips, effective mode controls, final native quote fit and atomic scalar or original fixing-date sigma support. Reconcile method labels, schema, restoration and existing consumers and hosts. Qualify first-coupon inclusion, dated payment and index basis, and scalar-to-schedule replacement. [Accepted record 018](calibration-framework/18-hull-white-market-adapter.md#accepted-decision-for-dated-hull-white-quote-preparation-and-publication).

- **Reconciliation — Index tranche materialization and quote settlement.** Implement qualified dated terms, original tranche sizing and seasoned pool state, explicit upfront basis, shared raw buyer residuals and exact model and source bindings. Qualify both calibration targets, dated convention fixtures, replay, publication and existing host paths. [Accepted record 008](calibration-framework/08-tranche-materialization.md#accepted-decision-for-index-tranche-calibration-and-quote-settlement).

- **Reconciliation — Sequential bootstrap admission and final repricing.** Implement exact quote and knot admission, bounded scalar evidence, private local residual checks, complete final quote coverage, and fit and output gates. Qualify custom-target identity collisions, approximate-knot election, nonlocal interpolation drift, exact work accounting, replay and host paths. [Accepted record 010](calibration-framework/10-sequential-bootstrap.md#accepted-decision-for-sequential-bootstrap-and-final-repricing).

- **Reconciliation — Exact rate quote replay and publication.** Implement lossless rate construction, exact quote actions, native requested and represented moves, final fit and curve checks on the delivered target evaluator and atomic related refits. Retire default controls and approximate targeting. Qualify zero shocks, changed dependencies, publication, restoration and existing hosts. [Accepted record 019](calibration-framework/19-rate-quote-replay.md#accepted-decision-for-exact-rate-quote-replay-and-publication).

- **Reconciliation — Linked single-curve OIS replay and publication.** Implement explicit shared-role binding, original-source reconstruction, one shared target fit and direct dated discount-backed projection. Retire resampling, date inversion and inferred links. Qualify accrual, eligible fixings, tails, off-knot results, complete fit, atomic dependencies and existing host paths. [Accepted record 020](calibration-framework/20-linked-ois-replay.md#accepted-decision-for-linked-single-curve-ois-replay-and-publication).

- **Reconciliation — Qualified hazard quote replay and publication.** Implement complete original-source reproduction, exact typed conventions, derived par-risk binding and spread targeting, original-quote recovery and dependency replay, and required gates on the delivered fit. Qualify clock and off-knot identity, native upfront and par residuals, bad-fit refusal, restoration and existing host paths. [Accepted record 021](calibration-framework/21-hazard-quote-replay.md#accepted-decision-for-qualified-hazard-quote-replay-and-publication).

- **Reconciliation — Deal overrides and horizon hazard replay.** Implement exact bound deal scenarios with qualified centers, explicit horizon requoting on original-clock conditional survival, literal live CDS maturities and bounded civil-date integrated-hazard checks. Qualify off-probe errors, scope and work limits, final fit, atomic publication, restoration and existing host paths. [Accepted record 022](calibration-framework/22-hazard-deal-and-horizon.md#accepted-decision-for-deal-overrides-and-horizon-hazard-replay).

- **Reconciliation — Bounded scalar search and candidate evidence.** Implement explicit scan controls, retained feasibility gaps, qualified boundary refinement, one fallible Brent path and matching candidate evidence with hard work limits. Qualify bootstrap and Student-t against isolated remote-crossing and infeasible-gap regressions, discontinuities, tangent samples, multiple roots and exact-coordinate reuse. [Accepted record 011](calibration-framework/11-scalar-root-search.md#accepted-decision-for-bounded-scalar-search-and-candidate-evidence).

- **Reconciliation — Deterministic multi-start and final selection.** Implement the elected indexed Halton proposals and checked seed admission, ordered independent execution, complete target gates before weighted ranking, exact ties and all-start work. Qualify Hull–White quote-space gating, near-bound and multimodal cases, replay and host paths. [Accepted record 013](calibration-framework/13-deterministic-multi-start.md#accepted-decision-for-deterministic-multi-start-and-final-selection).

- **Reconciliation — Final Black surface validation and publication.** Reuse the canonical model diagnostic with qualified carry, exact overlap, anchored call prices, native tolerances and typed coverage and disposition. Qualify gaps, between-node shape, publication, restoration and existing hosts, and retire duplicate standalone calibration checks. [Accepted record 017](calibration-framework/17-surface-validation.md#accepted-decision-for-surface-validation-and-publication).

- **Reconciliation — Final curve validation and publication.** Implement mandatory source validity and pricing support, elected native economic checks, complete bounded coverage and typed advisory or hard outcomes across execution and replay. Qualify negative rates, index accrual versus source time, hazard cells and tails, CPI deflation, correlation limits, coupled index publication and existing host paths. [Accepted record 016](calibration-framework/16-curve-validation.md#accepted-decision-for-curve-validation-and-publication).

- **Reconciliation — Calibration envelope admission and authoring.** Implement bounded semantic load, explicit authoring identities and choices, ordered quote-set admission, checked result restoration and the shared host and schema contract. Qualify wire-to-financial fixtures and stored diagnostic status. [Accepted record 001](calibration-framework/01-wire-and-authoring.md#accepted-decision-for-strict-calibration-envelopes-and-explicit-authoring).

- **Reconciliation — Calibration dependencies, preflight and execution.** Implement exact typed reads and writes, ordered replacements, target preflight, deterministic batches and first failure, common fit gates and atomic installation. Qualify stale dependencies, complete output transactions, replay, error stages and existing host paths. [Accepted record 003](calibration-framework/03-dependencies-and-execution.md#accepted-decision-for-calibration-dependencies-preflight-and-ordered-execution).

- **Reconciliation — Calibration controls, freshness and initial market.** Implement target-specific controls and independent fit gates, checked effective overrides, exact elapsed quote-age comparison and optional side metadata, and atomic initial-market construction on actual typed keys. Qualify solver and fit independence, fractional and wide age bounds, FX and typed collision cases, and existing host paths. [Accepted record 002](calibration-framework/02-controls-and-market-context.md#accepted-decision-for-calibration-controls-freshness-and-initial-market).

- **Reconciliation — Exact request-local recalibration caching.** Implement request and immutable-state scope, separate complete source and target keys, exact hit qualification, bounded successful retention and failed-slot retirement. Qualify cache-on/off equivalence, collisions, concurrency, capacity, teardown and existing scenario, valuation and host paths. [Accepted record 023](calibration-framework/23-recalibration-cache.md#accepted-decision-for-exact-request-local-recalibration-caching).

- **Reconciliation — Deposit and FRA materialization and clocks.** Implement exact dated convention and curve bindings, one-time dates, benchmark and target clocks, and typed live upfront FRA pricing. Qualify registry terms, quote and calendar fixtures, prepared replay and existing host paths. [Accepted record 004](calibration-framework/04-deposit-fra-materialization.md#accepted-decision-for-deposit-and-fra-materialization-and-prepared-clocks).

- **Reconciliation — Listed rate-futures construction and calibration.** Implement qualified venue terms, four reference-period profiles, dated observation blocks, frozen convexity, quote-point and cash residuals, and reference-end preparation. Qualify venue calendars, clearing phases, exact replay and existing host paths. [Accepted record 005](calibration-framework/05-futures-materialization.md#accepted-decision-for-listed-rate-futures-calibration-and-reference-periods).

- **Reconciliation — Term and overnight swap materialization and replay.** Implement the shared resolved pay-fixed ledger, checked term and overnight observation reuse, exact spread and typed bindings, latest actual payment pillars and raw residuals. Qualify payment and observation calendars, overrides, curve dependence, exact replay and existing host paths. [Accepted record 006](calibration-framework/06-swap-materialization.md#accepted-decision-for-term-and-overnight-swap-calibration).

- **Reconciliation — Single-name CDS materialization and quote settlement.** Implement exact dated elections and source bindings, distinct accrual, modeled protection and settlement roles, clean and dirty par, and maturity on the explicit hazard clock. Qualify shared raw fit values, exact recovery, replay and existing host paths. [Accepted record 007](calibration-framework/07-cds-materialization.md#accepted-decision-for-single-name-cds-calibration-and-quote-settlement).

- **Reconciliation — Cross-currency swap materialization and FX authority.** Implement exact quote-leg and exchange terms, separate FX sizing and valuation, qualified dated observations and cash, the fitted foreign-curve pillar, shared raw residuals and exact replay. Qualify dated market terms, trial and final source coverage, and existing host paths. [Accepted record 009](calibration-framework/09-xccy-materialization.md#accepted-decision-for-cross-currency-swap-calibration-and-fx-authority).

- **Evidence — Quote construction and replay need independent dated market fixtures.** Builder records document registry-defined date, pillar and quote-unit conversions, but inspected convention JSONs and version labels do not certify market-standard compliance. Same-kernel replay, direct-fit and quote-repricing checks establish consistency. Obtain independent instrument/convention fixtures and solver stress evidence scoped to the adopted methods. Pin convention-data versions and retain deposit/FRA settlement/reset-holiday examples; listed-futures sizing, reference-period calendars and final settlement; swap holiday/EOM/stub/payment-delay/lookback/shift/cutoff/spread and override-domain cases, including pillar effects on interpolation and coupled fits; CDS standard-date boundaries, negative upfront, accrual rebates, step-in and cash settlement; an external tranche term sheet; and XCCY quote orientation, exchange type and joint-calendar examples. Qualify XCCY coverage of final lagged cashflows and all dates used by the fitted foreign curve. Records: [CALIBRATION-FRAMEWORK-004](calibration-framework/04-deposit-fra-materialization.md#accepted-decision-for-deposit-and-fra-materialization-and-prepared-clocks), [CALIBRATION-FRAMEWORK-005](calibration-framework/05-futures-materialization.md#accepted-decision-for-listed-rate-futures-calibration-and-reference-periods), [CALIBRATION-FRAMEWORK-006](calibration-framework/06-swap-materialization.md#accepted-decision-for-term-and-overnight-swap-calibration), [CALIBRATION-FRAMEWORK-007](calibration-framework/07-cds-materialization.md#accepted-decision-for-single-name-cds-calibration-and-quote-settlement), [CALIBRATION-FRAMEWORK-008](calibration-framework/08-tranche-materialization.md#accepted-decision-for-index-tranche-calibration-and-quote-settlement), [CALIBRATION-FRAMEWORK-009](calibration-framework/09-xccy-materialization.md#accepted-decision-for-cross-currency-swap-calibration-and-fx-authority), [CALIBRATION-FRAMEWORK-011](calibration-framework/11-scalar-root-search.md#accepted-decision-for-bounded-scalar-search-and-candidate-evidence), [CALIBRATION-FRAMEWORK-012](calibration-framework/12-weighted-global-solve.md#accepted-decision-for-weighted-global-solve-and-final-candidate-gates), [CALIBRATION-FRAMEWORK-013](calibration-framework/13-deterministic-multi-start.md#accepted-decision-for-deterministic-multi-start-and-final-selection), [CALIBRATION-FRAMEWORK-019](calibration-framework/19-rate-quote-replay.md#accepted-decision-for-exact-rate-quote-replay-and-publication), [CALIBRATION-FRAMEWORK-020](calibration-framework/20-linked-ois-replay.md#accepted-decision-for-linked-single-curve-ois-replay-and-publication), [CALIBRATION-FRAMEWORK-021](calibration-framework/21-hazard-quote-replay.md#accepted-decision-for-qualified-hazard-quote-replay-and-publication), [CALIBRATION-FRAMEWORK-022](calibration-framework/22-hazard-deal-and-horizon.md#accepted-decision-for-deal-overrides-and-horizon-hazard-replay).

## Calibration: quotes and curve/smile targets

[Scope inventory](calibration-targets/README.md).

- **Reconciliation — Bind discount calibration to the fitted output role.** Remove the separate pricing discount ID and use the exact candidate for each trial, probe and final reprice. Preserve independent projection dependencies and apply only qualified shared overnight links. Qualify exact returned-artifact repricing and external dependency isolation against the observed stale-alias path. [Accepted record 003](calibration-targets/03-discount-calibration.md#accepted-decision-for-explicit-discount-calibration-and-delivered-curve-fit).

- **Reconciliation — Explicit single-name CDS hazard calibration and par-risk qualification.** Reconcile exact live CDS preparation and recovery, signed buyer residuals, explicit bounded intensity fitting, delivered-market repricing and paired original and model-implied par observations. Qualify trial bounds independently of elected economic checks. Qualify distressed and near-zero-LGD fits, irregular maturities, maturity versus settlement and valuation cut, zero-par spread eligibility, solver conditioning, dependency and recovery replay, restoration and hosts. [Accepted record 005](calibration-targets/05-hazard-calibration.md#accepted-decision-for-explicit-single-name-hazard-calibration-and-par-risk-qualification).

- **Reconciliation — Explicit CPI source anchors, live swap fitting and publication.** Separate the source origin from the contractual starting CPI, freeze fixing vintages and release facts, and resolve actual projected support for each eligible swap. Reconcile explicit positive bounds and seeds, prefix-qualified bootstrap and identified simultaneous fits, and delivered native repricing. Remove the inverted clamp path and qualify extreme rebasing, nonlinear interpolation, mixed ZC and YoY identification, contractual reference months and scheduled releases, observed and projected reference continuity, restoration and hosts. [Accepted record 006](calibration-targets/06-inflation-calibration.md#accepted-decision-for-explicit-cpi-anchors-and-delivered-inflation-calibration).

- **Reconciliation — Consistent foreign-factor construction and delivered fit.** The bootstrap target now maps configured annual continuous zero-rate bounds to factor bounds, rejects non-local interpolation and enforces the convention-base currency; focused regressions cover the former hard-cap case. Reconcile trial and delivered construction, explicit source clock, interpolation and tails. Keep the valuation cut separate from the curve origin. Qualify negative rates, actual dated pricing support, native residual gates, elected economic checks, atomic publication and restoration. [Accepted record 007](calibration-targets/07-xccy-calibration.md#accepted-decision-for-collateral-qualified-foreign-discount-calibration).

- **Reconciliation — Collateral-qualified cross-currency quote selection and fit.** Reconcile eligible XCCY and mixed quote sets, explicit collateral, sizing and valuation FX authorities, the actual foreign support pillar, prefix-qualified bootstrap and identified bounded simultaneous fitting. Qualify independent pair-specific spot and basis orientation, pending and published FX resets, benchmark instruments and dated market data. Preserve lossless construction evidence for separately qualified quote replay. Link diagnostic removal and reporting to the [dated zero-rate diagnostic contract](core-market/basis-spreads.md#accepted-decision-source-derived-dated-zero-rate-differences). [Accepted record 007](calibration-targets/07-xccy-calibration.md#accepted-decision-for-collateral-qualified-foreign-discount-calibration).

- **Reconciliation — Exact dated swaption references and calibration forwards.** Reuse the checked IRS coupon and European swaption preparation with explicit curve and fixing roles, native volatility clock, canonical nominal tenor, and eligible cash on actual payment dates. Qualify required published fixings, overnight observation transforms, swap and payment lags, tenor collisions, permitted spread mappings and exact references for synthetic targets. Retire rounded-month and index-default reconstruction. Retain source and construction provenance through restoration and existing hosts. [Accepted record 013](calibration-targets/13-swaption-forwards.md#accepted-decision-for-dated-swaption-coordinates-and-calibration-forwards).

- **Reconciliation — Explicit rate preparation, native residuals and objective weights.** Implement frozen prepared contracts and clocks, distinct quote and knot identity, isolated role binding, explicit cash scales and native residual definitions, mixed-unit weights and exact final repricing. Qualify signed rates, contractual cash rounding, near or collapsed coordinates, objective scales, zero-weight fit gates and restoration. Target-specific grids, bounds and weighting outside the shared rate fit retain their owners. [Accepted record 002](calibration-targets/02-rate-preparation-and-residuals.md#accepted-decision-for-explicit-rate-preparation-and-native-fit-residuals) · [Accepted hazard calibration](calibration-targets/05-hazard-calibration.md#accepted-decision-for-explicit-single-name-hazard-calibration-and-par-risk-qualification) · [Accepted CPI calibration](calibration-targets/06-inflation-calibration.md#accepted-decision-for-explicit-cpi-anchors-and-delivered-inflation-calibration) · [Accepted parametric calibration](calibration-targets/08-parametric-calibration.md#accepted-decision-for-calibration-on-the-analytic-nsnss-discount-source).

- **Reconciliation — Explicit rate-curve interpolation and calibration.** Implement positive factor construction, explicit interpolation and literal tails. For discount calibration reconcile dependency-qualified standalone bootstrap with explicit factor-space search and root evidence, bounded simultaneous zeros, elected seeds and correctly labeled weighted derivatives. Retire automatic polishing and seed promotion. For projection calibration reconcile the independently declared grid, exact index and discount bindings, live native quote residuals, identified bounded simultaneous factor fitting and exact output replay. Qualify overlapping FRA, futures and swap support, finite-difference conditioning, holiday and stub grids, negative-rate accrual-factor domains and off-benchmark interpolation. Qualify actual pricing support, off-pillar and tail behavior, final native fit, curve checks, restoration and host paths. [Accepted ADR 0032](calibration-targets/0032-curve-interpolation-and-calibration.md#accepted-decision-for-explicit-rate-curve-interpolation-and-calibration) · [Accepted record 003](calibration-targets/03-discount-calibration.md#accepted-decision-for-explicit-discount-calibration-and-delivered-curve-fit) · [Accepted record 004](calibration-targets/04-forward-calibration.md#accepted-decision-for-simultaneous-calibration-of-index-projection-factors).

- **Reconciliation — Exact equity smile quote, spot and dated carry inputs.** Reconcile explicit live quote selection, exact spot authority, carry and funding bindings, actual fixing phases and dividend entitlement with payment-date discounting. Retire implicit spot, yield, schedule and SVI zero-rate defaults. Qualify native share and currency identity, distinct clocks, same-strike call and put rows, delayed dividend payments, near-zero prepaid forwards, and fit and restoration on frozen dates and sources against independent dividend and forward-market data. [Accepted record 009](calibration-targets/09-equity-forward-inputs.md#accepted-decision-for-explicit-equity-spot-carry-and-dated-smile-forwards).

- **Reconciliation — Explicit equity surface materialization and delivered fit.** Reconcile exact dated annual sigma grids, each source smile's forward, fixed-strike total variance, and explicit fitted-slice tails separately from grid lookup. Qualify extreme sigma and near-expiry geometry, short-end behavior, delivered-grid native fit, common-support calendar diagnostics, discrete carry applicability, sampled coverage, independent smile data, and state and host parity. Model-specific fitting remains with [accepted equity SABR](calibration-targets/11-equity-sabr.md#accepted-decision-for-fixed-beta-equity-sabr-and-native-slice-acceptance) and [equity SVI](calibration-targets/12-equity-svi.md#accepted-decision-for-raw-equity-svi-and-mandatory-fitted-slice-density). [Accepted record 010](calibration-targets/10-total-variance-materialization.md#accepted-decision-for-explicit-total-variance-materialization-and-delivered-surface-fit).

- **Reconciliation — Exact SABR swaption smiles and strict cube publication.** Reconcile exact dated grouping, quote convention and displacement, fixed beta, fit mode and native smile gates. Remove rounded grouping, geometric floors, parameter clipping and corner substitutions. Qualify genuine fitted support, exact node references, near-zero nu, both evaluation modes, native delivered replay, omitted interior smiles, atomic admission, restoration and existing hosts. [Accepted record 014](calibration-targets/14-swaption-cube.md#accepted-decision-for-exact-sabr-swaption-smiles-and-strict-cube-publication).

- **Reconciliation — Identified base-correlation bootstrap and atomic publication.** Reconcile exact dated quote preparation, fixed attachment, one informative quote per detachment, qualified root evidence and elected correlation ordering. Remove fuzzy maturity and detachment matching, approximate knots, the fixed native budget and synthetic anchors. Qualify endpoint laws, thin and seasoned layers, dated loss and recovery, native final fit, preservation of the rebound pool and existing host restoration. [Accepted record 015](calibration-targets/15-base-correlation.md#accepted-decision-for-identified-base-correlation-bootstrap-and-atomic-publication).

- **Reconciliation — Identified single-tranche Student-t calibration.** Reconcile exact dated buyer preparation, private flat correlation, bounded qualified roots and distinct sensitivity and native price gates. Retire discount-base-date inference, template replacement, tolerance-only seed success and opaque pricing errors. Qualify df and copula endpoints, near-flat response, integration allowances, typed scalar provenance and existing host restoration. [Accepted record 016](calibration-targets/16-student-t.md#accepted-decision-for-identified-single-tranche-student-t-calibration).

- **Reconciliation — Analytic NS/NSS instrument fitting and publication.** Route actual instrument roles through the checked analytic source, retire daily sampling, default seeds and decay repair, and reconcile named parameter bounds, identified free fits and exact native acceptance. Qualify delayed payments, offsets and source clocks, fixed and near-collinear decay cases, overdetermined fits, derivatives and elected economic coverage. Preserve complete model provenance and qualify restoration and hosts. [Accepted record 008](calibration-targets/08-parametric-calibration.md#accepted-decision-for-calibration-on-the-analytic-nsnss-discount-source).

- **Reconciliation — Exact rate and hazard construction and qualified replay.** Reconcile canonical immutable construction history, original rate quote forms and atomic CDS par-risk bindings. Qualify the complete evaluator on its original market even at zero. Apply only the selected action on the target and publish its admitted refit and evidence. Retire generated IDs, missing-zero inputs, approximate time identity, independent CDS pairing and overlays. Qualify lifecycle, exact cache keys, typed failures and restoration across hosts. [Accepted record 017](calibration-targets/17-calibration-replay.md#accepted-decision-for-exact-rate-and-hazard-construction-and-qualified-replay).

- **Reconciliation — Exact typed calibration quote admission.** Implement checked quote construction, exact typed identities and date roles, explicit native units and product domains, validated shocks, qualified mixed-set selection and complete consumption reporting. Qualify standalone and wire admission, futures bp moves, upfront representations, volatility law and FX units, provenance, restoration and host paths. Target-specific fit eligibility is tracked with [accepted equity SABR](calibration-targets/11-equity-sabr.md#accepted-decision-for-fixed-beta-equity-sabr-and-native-slice-acceptance) and [equity SVI](calibration-targets/12-equity-svi.md#accepted-decision-for-raw-equity-svi-and-mandatory-fitted-slice-density). [Accepted record 001](calibration-targets/01-quote-contracts.md#accepted-decision-for-exact-typed-calibration-quotes-and-native-units).

- **Evidence — Calibration references do not yet establish independent market qualification.** The Bloomberg-named USD OIS fixture is attributed in source to 2025-12-10, but its provenance and a current run were not independently verified. Other inspected tests mainly use hand formulas, same-kernel quotes, round trips and invariants. Obtain independent dated curves, surfaces and credit benchmarks for the selected target formulations. For equity SABR, qualify sparse and extreme strikes, literal beta endpoints on the unshifted Black domain, tiny positive quoted vol, exact ATM branches, same-strike companion checks, multistart reproducibility, source calendar ordering and delivered-grid accuracy. For equity SVI, qualify distinct-strike support, flat and nonlinear slices, native errors, finite scan coverage, fitted tails and independent delivered-grid replay. For swaption forwards, qualify independent dated term and overnight market fixtures, including publication cut, observation transforms, delayed payment, spread mapping and cross-calendar parity. For the swaption SABR cube, qualify independent native-law market smiles, exact and interpolated nodes, sparse support, signed shifts and delivered-all-quote replay. For base correlation, qualify independent tranche prices, loss quadrature, local root sensitivity, attachment support and both ordering policies on the delivered curve. For single-tranche Student-t fitting, qualify independent dated tranche benchmarks, root sensitivity relative to pricing allowances, and final fit on the exact published df. For rate and hazard replay, qualify independent prepared quote bindings, full evaluator reproduction, native action repricing, transformation invalidation and restoration. Under ADR 0032, review independent inputs, provenance and tolerances for linked Hagan–West formula, failed-fit and attributed Bloomberg OIS cases, then run the relevant scoped suites. Records: [CALIBRATION-TARGETS-003](calibration-targets/03-discount-calibration.md#accepted-decision-for-explicit-discount-calibration-and-delivered-curve-fit), [CALIBRATION-TARGETS-005](calibration-targets/05-hazard-calibration.md#accepted-decision-for-explicit-single-name-hazard-calibration-and-par-risk-qualification), [CALIBRATION-TARGETS-008](calibration-targets/08-parametric-calibration.md#accepted-decision-for-calibration-on-the-analytic-nsnss-discount-source), [CALIBRATION-TARGETS-011](calibration-targets/11-equity-sabr.md#accepted-decision-for-fixed-beta-equity-sabr-and-native-slice-acceptance), [CALIBRATION-TARGETS-012](calibration-targets/12-equity-svi.md#accepted-decision-for-raw-equity-svi-and-mandatory-fitted-slice-density), [CALIBRATION-TARGETS-013](calibration-targets/13-swaption-forwards.md#accepted-decision-for-dated-swaption-coordinates-and-calibration-forwards), [CALIBRATION-TARGETS-014](calibration-targets/14-swaption-cube.md#accepted-decision-for-exact-sabr-swaption-smiles-and-strict-cube-publication), [CALIBRATION-TARGETS-015](calibration-targets/15-base-correlation.md#accepted-decision-for-identified-base-correlation-bootstrap-and-atomic-publication), [CALIBRATION-TARGETS-016](calibration-targets/16-student-t.md#accepted-decision-for-identified-single-tranche-student-t-calibration), [ADR 0032](calibration-targets/0032-curve-interpolation-and-calibration.md#accepted-decision-for-explicit-rate-curve-interpolation-and-calibration).

## Calibration: Hull–White and LMM

[Scope inventory](calibration-rate-models/README.md).

- **Observed — HW control descriptions have inconsistent units.** The vega floor is numerically 1e-8 but described as one basis point of annuity-year; restart half-width 0.5 is additive in log parameters, implying natural factors about 0.61–1.65 rather than literal ±50%. Reconcile the source descriptions with the implemented controls. Records: [CALIBRATION-RATE-MODELS-006](calibration-rate-models/06-two-parameter-fit.md).

- **Observed — Cap vega diagnostic prose differs from calculation.** Market vega is evaluated at each quote's actual strike, although metadata commentary calls it ATM. Clarify the meaning wherever this diagnostic is exposed. Record: [CALIBRATION-RATE-MODELS-006](calibration-rate-models/06-two-parameter-fit.md).

- **Observed — HW construction is not a numerical arbitrage certificate.** Swaption source prose says model construction eliminates the need for output arbitrage checks; actual gates inspect individual prices, roots and residuals. Narrow the guarantee and distinguish mathematical-model assumptions from the computed surface and synthetic decomposition. No arbitrage failure was reproduced. Records: [CALIBRATION-RATE-MODELS-004](calibration-rate-models/04-jamshidian-decomposition.md).

- **Reconciliation — Bounded fixed-κ cap and floor premium fitting.** Reconcile equal-weight unit-notional premiums, qualified sigma branch selection and checked golden-section work. Retire inherited vega admission, the unused seed, hardcoded bounds, relative moneyness and the fixed iteration label. Qualify delayed-payment branches, low-volatility and endpoint identification, complete native fit gates and evidence, restoration and host paths. [Accepted record 007](calibration-rate-models/07-fixed-kappa-cap-fit.md#accepted-decision-for-bounded-fixed-kappa-cap-and-floor-premium-fitting).

- **Reconciliation — Bounded identified two-parameter Hull–White fitting.** Reconcile dimensionless tolerance-scaled premium errors, checked open parameter maps, augmented QR, elected Halton starts and local identification. Apply native fit and output gates before ranking, preserve exact quote IDs and distinct objective and native evidence, and qualify restored and host paths. [Accepted record 006](calibration-rate-models/06-two-parameter-fit.md#accepted-decision-for-bounded-identified-two-parameter-hull-white-fitting).

- **Reconciliation — Exact Hull–White ATM swaption targets and native quote reconstruction.** Reconcile dated par and benchmark roles, the exact synthetic grid, independent quote clocks, the analytic inverse and checked premium agreement on the returned volatility. Retire the small-annuity and vega fallbacks. Qualify exercise/fixing chronology, irregular dates, both Black premium boundaries, and native fit and restoration across hosts. [Accepted record 003](calibration-rate-models/03-atm-swaption-quotes.md#accepted-decision-for-exact-atm-swaption-targets-and-native-quote-reconstruction).

- **Evidence — Qualify local identification on independent Hull–White baskets.** Compare the accepted sensitivity gate with noisy and repeated-economic quotes, mixed laws, parameter stability, explicit bounds and restart coverage. Quantify pricing resolution and derivative uncertainty on the fitted objective scale. [Accepted record 006](calibration-rate-models/06-two-parameter-fit.md#accepted-decision-for-bounded-identified-two-parameter-hull-white-fitting).

- **Observed — Final HW reports retain optimizer-scale metadata.** Main residuals are replaced with exact reconstructed quote-vol errors, but inherited final_* optimizer statistics still describe vega-linearized residuals. Preserve that distinction in field interpretation and inspect consumers before treating mixed-scale metadata as a numerical defect. Records: [CALIBRATION-RATE-MODELS-006](calibration-rate-models/06-two-parameter-fit.md).

- **Reconciliation — Bounded live-fixing Hull–White sigma bootstrap.** Reconcile exact strip identity and fixing support, explicit per-segment branch controls, symmetric endpoint admission, local response and native quote gates. Reprice and re-invert on the final schedule, report actual work, and coordinate exact dated or numeric state, atomic publication and schema wording with the adapter. Qualify both delayed-payment branches, noisy or adjacent pillars, bound sensitivity, market references, restoration and host paths. [Accepted record 008](calibration-rate-models/08-piecewise-sigma-bootstrap.md#accepted-decision-for-live-fixing-hullwhite-sigma-bootstrapping).

- **Reconciliation — Single-slice LMM loading-scale calibration.** Share product-owned contractual accruals, original period indices, explicit displacement and two-lane profile. Reconcile strict native Black query and clocks, checked analytic ATM conversion, returned-scale replay and native acceptance, exact fit evidence and explicit host and pricing consumption. Correct the Rust reference to the accepted 2002 sections and qualify shifted premium caps and basis restoration. [Accepted record 009](calibration-rate-models/09-lmm-rebonato-calibration.md#accepted-decision-for-single-slice-lmm-loading-scale-calibration).

- **Reconciliation — Checked synthetic Jamshidian decomposition.** Reconcile the exact regular signed coupon profile, standardized exercise state, explicit Brent bracket, PV root allowance and checked weighted bond puts. Retire Newton and heuristic fallback brackets, small-variance shortcuts and price clipping. Qualify both coupon signs, loading differences near saturation, strike cancellation, deterministic limits, independent premium references and final fit behavior. [Accepted record 004](calibration-rate-models/04-jamshidian-decomposition.md#accepted-decision-for-checked-synthetic-jamshidian-decomposition).

- **Reconciliation — Checked contractual Gaussian swaption integration.** Reconcile the selected dated coupon laws, payment covariance, checked signed payoff, explicit tail and quadrature allowances and whole-panel missed-exercise checks. Preserve the distinction between analytic bounds, the operational estimator and native quote acceptance. Qualify multiple exercise regions, long horizons, near-zero premiums, pricing resolution at low vega, independent references and restored host behavior. [Accepted record 005](calibration-rate-models/05-contractual-gaussian-integration.md#accepted-decision-for-checked-contractual-gaussian-swaption-integration).

- **Reconciliation — Checked Hull–White cap and floor strips and implied Normal inversion.** Reconcile exact live and synthetic schedules, benchmark accrual, separate clocks, actual payment-measure prices, bounded strip inversion and paired gross and time-value acceptance. Remove automatic bracket expansion and blanket vega admission. Qualify irregular periods, signed rates, low vega, early and delayed payment, near-intrinsic pricing, independent reference provenance and restoration across hosts. [Accepted record 002](calibration-rate-models/02-cap-schedules-and-quote-inversion.md#accepted-decision-for-checked-cap-and-floor-strips-and-implied-normal-inversion).

- **Evidence — Quantify the multi-forward LMM approximation.** Frozen-formula round trips and the independent one-forward premium case leave multi-forward error unmeasured. Compare the accepted single-target European approximation with independently converged multi-forward European prices and qualify dated market and host fit consumption. The Bermudan pricing scope owns separate exercise and simulation qualification. [Accepted record 009](calibration-rate-models/09-lmm-rebonato-calibration.md#accepted-decision-for-single-slice-lmm-loading-scale-calibration).

- **Reconciliation — Explicit Hull–White calibration entry and quote domains.** Reconcile explicit dated and synthetic profiles, exact curve roles and clocks, typed quote laws, elected fit controls and native repricing. Preserve complete fitted state and original knot support. Qualify irregular calendars, independent curve adaptation, payment lags, mixed quote units, fit identification, restore and host behavior. [Accepted record 001](calibration-rate-models/01-curve-entry-and-quote-domains.md#accepted-decision-for-explicit-hull-white-calibration-entry-and-quote-domains).

## Statements: capital structure

[Scope inventory](statements-capital/README.md).
No active items. See the [capital reconciliation closeout](../../plans/complete/STATEMENTS-RECONCILIATION-REMAINDER.md)
for the supported scope and verification.

## Margin: collateral and initial margin

[Scope inventory](margin-collateral-im/README.md).

- **Reconciliation — Complete SIMM parameters and checked dependence.** Require canonical profiles with positive denominators, an immutable reference horizon and every consumed pair. Apply the read-only core gate with the accepted normalized pivot tolerance. Qualify effective currency, issuer and concentration-adjusted dependence, signed coefficients, typed variance failures and host restoration. Cover missing pairs, zero thresholds and indefinite in-range coefficients. [Accepted SIMM parameter contract](margin-collateral-im/02-simm-parameter-validation.md#accepted-decision-for-checked-simm-parameter-profiles-and-correlation-validation).

- **Reconciliation — One checked immutable margin parameter snapshot.** Require an elected bundled or complete custom snapshot. Make schema and version tags required and reject duplicate interpreted keys. Reconcile loader, direct constructor, consumer and restored validation, including schedule rate bounds and model horizon checks. Carry selected profile identity through callers and hosts, cache the bundled result or error, and remove recursive overlay and fallback paths. Field-specific rules remain with [collateral](margin-collateral-im/15-collateral-eligibility-and-haircuts.md) and [CSA/IM terms](margin-collateral-im/17-csa-selection-and-im-terms.md). [Accepted registry contract](margin-collateral-im/01-registry-and-defaults.md#accepted-decision-for-explicit-margin-parameter-snapshots-and-contractual-terms).

- **Reconciliation — Explicit dated margin terms and calculation routes.** Replace inferred amounts, roles and clocks with actual allocated currency-bearing terms and explicit method, collateral and funding inputs. Preserve the selected source when changing agreement terms. Qualify missing versus explicit zero or no IM, scoped external CCP versus proxy routing, and time metadata versus implemented behavior. Calculation and lifecycle rules remain with [CSA/IM terms](margin-collateral-im/17-csa-selection-and-im-terms.md) and the route owners. [Accepted contractual terms](margin-collateral-im/01-registry-and-defaults.md#accepted-decision-for-explicit-margin-parameter-snapshots-and-contractual-terms).

- **Reconciliation — Checked collateral pool concentration.** Reconcile eligible lot coverage, the selected gross or credited basis, complete cap groups and exact comparisons with distinct zero, no-limit and input-error results. Retire implicit class caps and carry scope, exclusions and all rule evidence through Rust and hosts. [Accepted concentration contract](margin-collateral-im/16-collateral-concentration.md#accepted-decision-for-checked-collateral-pool-concentration).

- **Reconciliation — Checked collateral eligibility and credited value.** Reconcile the helper and calculator paths around one exact eligible-asset lookup. Verify issuer identity, maturity endpoints, reference schedule coverage, rating, FX policy, bounded additive rates and checked credit and deduction. Replace generic haircut IM and its fixed horizon through collateral account consumers and hosts. [Accepted collateral valuation contract](margin-collateral-im/15-collateral-eligibility-and-haircuts.md#accepted-decision-for-checked-collateral-eligibility-and-credited-value).

- **Observed — CCP external-source contract and proxy conservativeness are unqualified.** Define the external-source contract. Specify source-date provenance and qualify the empirical meaning of the proxy being conservative; no bound or CCP-reference accuracy has been established. Records: [MARGIN-COLLATERAL-IM-014](margin-collateral-im/14-ccp-external-and-proxy.md).

- **Observed — ICE name resolution selects different clearing houses.** for_ccp("ICE") selects ClearUS, while the registry alias ice selects ClearCredit. Reconcile identity/default routing before applying clearing-house-specific parameters. Also document and adopt unknown-name routing explicitly. Records: [MARGIN-COLLATERAL-IM-014](margin-collateral-im/14-ccp-external-and-proxy.md).

- **Reconciliation — Checked repo cash margin and interest.** Reconcile one elected cash-only ratio route, dated collateral and opening balances, the full shortfall at a strict trigger, refund reservations and the settled cash cap. Verify due and actual settlement dates, contractual close, signed interest and exact cash and principal effects through existing valuation, portfolio and host routes. [Accepted repo margin contract](margin-collateral-im/20-repo-margin-cashflows.md#accepted-decision-for-checked-repo-cash-margin-and-interest).

- **Reconciliation — Checked margin tables, wire state and provenance.** Reconcile typed bases and closed coordinates, snapshot and contribution admission, whole-payload validation, checked result restoration and host/schema fidelity. Correct registry units, schema examples and GMRA/ISDA scope descriptions. Preserve actual qualification and provenance. Effective source-version and file-count corrections stay with the [methodology pins](../FOLLOW_UPS.md#methodology-pins). [Accepted margin wire contract](margin-collateral-im/22-wire-tables-and-provenance.md#accepted-decision-for-checked-margin-tables-wire-state-and-provenance).

- **Reconciliation — Qualified, checked SIMM sensitivity state.** Require complete factor, scope, unit and FX basis. Remove scalar vector rebasing and unchecked mutation. Reconcile exact vertices, pair normalization, signed scaling, ordered accumulation, zero and expiry semantics, additive contribution rows and unique canonical snapshots through valuation, portfolio and host paths. Qualify mixed units and currencies, missing coordinates, same-currency pairs and failures before commit. [Accepted SIMM sensitivity contract](margin-collateral-im/03-sensitivity-inputs.md#accepted-decision-for-checked-simm-sensitivity-identity-scaling-and-netting).

- **Reconciliation — Checked SIMM ordinary IR delta and vega.** Carry ordinary yield subcurve and vertex identity, exact currency groups and qualified vega source coordinates through adapter and model paths. Verify signed raw concentration, subcurve and expiry dependence, signed currency caps, effective correlation, range failures and separate reference-horizon charges through MVA, portfolio and hosts. [Accepted IR contract](margin-collateral-im/04-simm-interest-rate.md#accepted-decision-for-checked-simm-interest-rate-delta-and-vega-aggregation).

- **Reconciliation — Checked SIMM qualifying-credit delta and vega.** Carry exact issuer, seniority, payment currency and component vertex or qualified index volatility identity and dated bucket classification. Verify constituent delta, index vega, raw concentration, signed bucket caps, effective dependence and linear residual addition through the valuation, portfolio and host paths. [Accepted qualifying-credit contract](margin-collateral-im/05-simm-qualifying-credit.md#accepted-decision-for-checked-simm-qualifying-credit-delta-and-vega).

- **Reconciliation — Checked SIMM nonqualifying-credit delta and vega.** Supply all three buckets and the qualified tranche or index-volatility identity, separate classified correlation group and applicable spread vertex or option expiry. Verify raw concentration, signed caps, effective dependence and residual addition through valuation, portfolio, MVA and host paths. Track required curvature and assembly separately. [Accepted nonqualifying-credit contract](margin-collateral-im/06-simm-nonqualifying-credit.md#accepted-decision-for-checked-simm-nonqualifying-credit-delta-and-vega).

- **Reconciliation — Checked SIMM equity delta and vega.** Carry all 12 numbered buckets and explicit residual, dated classification, direct or constituent index treatment and the source-qualified volatility proxy. Verify signed concentration, historical and custom effective dependence, bucket 12 vega and linear residual addition through valuation, portfolio, MVA and host paths. [Accepted equity contract](margin-collateral-im/07-simm-equity.md#accepted-decision-for-checked-simm-equity-delta-and-vega).

- **Reconciliation — Checked SIMM FX delta and pair vega.** Supply qualified directed USD-basis delta and distinct canonical vega pairs with expiry and volatility evidence. Verify the two-group proxy table, three concentration categories, six pair thresholds, HVR order, signed high/high dependence and effective matrix failures through valuation, portfolio, MVA and host paths. [Accepted FX contract](margin-collateral-im/08-simm-fx.md#accepted-decision-for-checked-simm-fx-delta-and-pair-vega).

- **Reconciliation — Checked SIMM commodity delta and vega.** Qualify exact commodity factors, the parallel forward-curve projection and index and basket treatment. Verify expiry-weighted proxy vega, per-factor concentration, within-bucket dependence, signed caps, bucket 16 quadrature and checked errors through valuation, portfolio, MVA and host paths. [Accepted commodity contract](margin-collateral-im/09-simm-commodity.md#accepted-decision-for-checked-simm-commodity-delta-and-vega).

- **Reconciliation — Checked SIMM expiry scaling and curvature.** Qualify the signed perspective, exact factor and class-specific expiry mapping, scale before netting, and square base dependence coefficients across admitted classifications. Verify residual charge routing, commodity Other, equity bucket 12, the quantile, IR adjustment and complete ordered replay through model and host paths. [Accepted curvature contract](margin-collateral-im/10-simm-curvature.md#accepted-decision-for-checked-simm-expiry-scaling-and-curvature-aggregation).

- **Reconciliation — Checked SIMM assembly, horizon and result.** Qualify netting and class correlation within each product and additive product totals. Require complete applicability, calculation side and USD basis. Verify unsupported risks and horizons, checked arithmetic and zero evidence. Retire generic scaling and the parts helper, and carry one qualified result through portfolio, MVA and hosts. [Accepted assembly contract](margin-collateral-im/11-simm-total-and-mpor.md#accepted-decision-for-product-class-simm-assembly-and-supported-horizons).

- **Evidence — Independent SIMM portfolio comparison at the supported horizon.** Obtain a licensed or independent reference comparison at the historical ten-business-day horizon. Cover mixed product classes and perspectives, high-concentration mixed-sign CQ, same-name multi-tenor and residual-plus-nonresidual credit, concentrated multi-name equity, FX dependence and mixed curvature factors, tenors and buckets. The 289 commodity matrix cells match the historical table and implied unit diagonals. Qualify mixed-bucket portfolios and HVR diagnostic replay. Records [004](margin-collateral-im/04-simm-interest-rate.md), [005](margin-collateral-im/05-simm-qualifying-credit.md), [006](margin-collateral-im/06-simm-nonqualifying-credit.md), [007](margin-collateral-im/07-simm-equity.md), [008](margin-collateral-im/08-simm-fx.md), [009](margin-collateral-im/09-simm-commodity.md), [010](margin-collateral-im/10-simm-curvature.md) and [011](margin-collateral-im/11-simm-total-and-mpor.md).

- **Reconciliation — Checked gross schedule initial margin.** Reconcile immutable complete grids, exact Decimal rates, qualified effective notional and class, strict maturity endpoints, checked gross Money and supported reference horizons. Verify the shared calculation and provenance through netting, portfolio and hosts. [Accepted gross schedule contract](margin-collateral-im/12-schedule-notional.md#accepted-decision-for-checked-gross-schedule-initial-margin).

- **Reconciliation — Checked schedule netting and one reduction.** Reconcile eligible scope, signed replacement marks, gross trade and class charges, one bounded Decimal net charge and reasoned zero results. Verify the zero-denominator rule, complete coverage and exact ratio evidence through portfolio and hosts. Compare independent schedule portfolios and qualify the elected profile's applicability. [Accepted schedule netting contract](margin-collateral-im/13-schedule-net-gross.md#accepted-decision-for-checked-schedule-netting-and-reduction).

- **Reconciliation — Elected cleared IM routes.** Replace name routing, embedded guesses, proxy fallback and horizon rescaling with qualified scope, reported amount admission or a complete indicative profile. Verify account-level consumption, checked gross sizing, typed failures and coverage and qualification through portfolio and hosts. [Accepted cleared IM contract](margin-collateral-im/14-ccp-external-and-proxy.md#accepted-decision-for-elected-cleared-initial-margin-routes).

- **Reconciliation — Checked CSA elections and IM account terms.** Require complete dated terms, exact one-way scope, explicit route and group allocation, supported horizon and credited balance. Reconcile cleared target handling, elected MTA and rounding boundaries, custody, transfer reasons and checked Money through portfolio and hosts. [Accepted IM account terms](margin-collateral-im/17-csa-selection-and-im-terms.md#accepted-decision-for-checked-csa-elections-and-one-way-im-account-terms).

- **Reconciliation — Checked signed variation margin.** Reconcile dated signed inputs, side thresholds, separate independent amounts, MTA boundary and rounding order in one checked calculation. Verify returns, side changes, transfer reasons and faithful portfolio, replay and host evidence. [Accepted VM contract](margin-collateral-im/18-variation-margin.md#accepted-decision-for-checked-signed-variation-margin-and-transfers).

- **Reconciliation — Checked VM call dates, settlement and replay.** Reconcile elected calendars, cutoffs and effective slot coverage, explicit opening balances, ordered events, partial settlements and eligible pending credit. Correct the calendar-day settlement diagnostic and verify forecast and realized cash dates, noncash collateral events and evidence through portfolio and hosts. [Accepted VM replay contract](margin-collateral-im/19-margin-dates-and-replay.md#accepted-decision-for-checked-vm-schedules-and-settlement-replay).

- **Reconciliation — Checked collateral metrics.** Reconcile same-basis exact Money adequacy, zero-requirement ratios, signed static funding cost and the full one-basis-point haircut step. Expose credit reduction and exact Money through checked Rust state and existing Python, WASM and report surfaces. [Accepted collateral metrics](margin-collateral-im/21-collateral-metrics.md#accepted-decision-for-checked-collateral-metrics).

- **Evidence — Margin reference provenance needs qualification beyond the checked tables.** Historical source comparisons cover the specified CQ and commodity entries. Complete parameter coverage, the recorded historical PDF digest and independent portfolio and host qualification remain open. Inspected formula, transcription and transport fixtures retain their own evidence scope. Records: [MARGIN-COLLATERAL-IM-001](margin-collateral-im/01-registry-and-defaults.md), [MARGIN-COLLATERAL-IM-002](margin-collateral-im/02-simm-parameter-validation.md), [MARGIN-COLLATERAL-IM-022](margin-collateral-im/22-wire-tables-and-provenance.md).

- **Investigate — Margin aggregation under extreme and offsetting inputs.** Quantify overflow, cancellation and insertion-order effects in ordinary sensitivity sums, concentration-adjusted SIMM quadratics and schedule gross-by-class/notional totals. Include large cancelling IR/FX inputs and floored quadratic sums; deterministic serialization alone does not establish numerical accuracy or invariance. Qualify affected outputs against independent scaled/offsetting cases before drawing an impact conclusion. Records: [MARGIN-COLLATERAL-IM-003](margin-collateral-im/03-sensitivity-inputs.md), [MARGIN-COLLATERAL-IM-004](margin-collateral-im/04-simm-interest-rate.md), [MARGIN-COLLATERAL-IM-008](margin-collateral-im/08-simm-fx.md), [MARGIN-COLLATERAL-IM-010](margin-collateral-im/10-simm-curvature.md), [MARGIN-COLLATERAL-IM-011](margin-collateral-im/11-simm-total-and-mpor.md), [MARGIN-COLLATERAL-IM-013](margin-collateral-im/13-schedule-net-gross.md).

## Statements analytics: valuation, comparisons and templates

[Scope inventory](statements-analytics-valuation/README.md).
No active items. See the [analytics closeout](../../plans/complete/STATEMENTS-ANALYTICS-REMAINDER.md)
for the supported scope and verification.

## Statements analytics: credit checks and impairment

[Scope inventory](statements-analytics-credit/README.md).
No active items. See the [analytics closeout](../../plans/complete/STATEMENTS-ANALYTICS-REMAINDER.md)
for the supported scope and verification.

## Scenarios

[Scope inventory](scenarios/README.md).

- **Reconciliation — Checked scenario correlation shocks.** Qualify credit-index dependency rebinding. Reconcile exact top-level structured-credit selection, full-delta rejection at range boundaries, same-delta sector shifts and strict matrix feasibility. The prepay-default shock was removed on 2026-12-22. Qualify zero/empty selection, typed before/after evidence, rollback, host parity and model-owned tranche repricing. [Accepted record 010](scenarios/10-correlation-shocks.md#accepted-decision-for-checked-scenario-correlation-shocks).

- **Reconciliation — Ordered and atomic scenario execution.** Reconcile serial action order and typed first failures, private statement state, checked statement outcomes, complete publication, and advisory or optional carry outcomes. Bind replay to qualified source and current candidate and move financial caching to request-local market states. Qualify rollback after required failures and equivalent direct Rust, Python and WASM boundaries. [Accepted record 002](scenarios/02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution).

- **Reconciliation — Checked scenario roll carry and native aggregation.** Replace direct instrument valuation with shared strict endpoint pricing and a qualified phase-consistent settlement ledger. Retain inventory occurrence and actual portfolio sizing, checked native Money, atomic currency rows and typed coverage. Qualify configuration-sensitive pricing, pending claims, all cash boundary cuts, partial results, rollback and host parity. [Accepted record 014](scenarios/14-carry-aggregation.md#accepted-decision-for-checked-scenario-roll-carry-and-native-aggregation).

- **Reconciliation — Checked scenario forecast shocks and rate bindings.** Reconcile exact eligible typed cells, checked signed and Decimal transforms, explicit dated source and accumulation-preserving quote conversion, ordered configured and inline actions, and atomic publication of the checked evaluation with per-period input effects. Qualify empty or actual-only targets, overflow, cutoff and clock boundaries, rollback, host parity and report linkage. [Accepted record 012](scenarios/12-statement-bindings.md#accepted-decision-for-checked-scenario-forecast-shocks-and-rate-bindings).

- **Reconciliation — Checked scenario instrument overrides.** Reconcile exact selection, signed mark factors, admitted settlement Z-spread dispatch and explicit centers, first-match composite traversal, consistent repeated definitions and matching headline and breakdown bases. Qualify near-wipeout representation, selected pricer consumption, rollback, actual per-occurrence evidence and host parity. [Accepted record 011](scenarios/11-instrument-overrides.md#accepted-decision-for-checked-scenario-instrument-overrides).

- **Reconciliation — Checked scenario reports and replay.** Reconcile exact authored, active, changed and unchanged counts, ordered delivered effects, typed coverage and opening-to-final invalidation. Separate specification, applied snapshot and complete replay identities. Qualify cancellation, FX-dependent repricing, missing or mismatched immutable inputs, bounded restore, atomic wire publication and host parity. [Accepted record 017](scenarios/17-reports-and-replay.md#accepted-decision-for-checked-scenario-reports-and-replay).

- **Reconciliation — Exact scenario node delivery and identified inverse.** Reconcile exact coordinate resolution and collisions. (The evaluated-delivery items — target-centered factor shapes, native free pillars, joint solve, rank and per-row residual gates — are superseded by the [2026-12-20 linear shock curve](scenarios/06-node-delivery-solve.md#amendment-2026-12-20-linear-shock-curve), implemented.) Qualify leap dates, narrow brackets, mixed exact and off-pillar or zero rows, complete evaluator retention, native domains, actual work and host parity. [Accepted record 006](scenarios/06-node-delivery-solve.md#accepted-decision-for-exact-scenario-coordinates-and-checked-node-delivery).

- **Reconciliation — Typed direct rate and CPI parameter shocks.** Reconcile exact source and index bindings, signed bp conversion and original source coordinates, complete rate-factor composition and pinned CPI annual-growth parameters. Retire the unused discount dependency and preserve typed output evidence and applicable construction history. Qualify mixed parallel and bucket effects on nonflat adjusted sources, effective-date and source-clock differences, CPI origin admission and host parity. [Accepted record 005](scenarios/05-direct-rate-shocks.md#accepted-decision-for-typed-direct-rate-and-cpi-parameter-shocks).

- **Reconciliation — Native hazard shocks and exact CDS scenario replay.** Reconcile typed native parameters, exact par-risk bindings, qualified original and staged markets, explicit zero and horizon actions, and admitted fit evidence. Retire off-pillar splitting and the first-order proxy (heuristic discount selection was removed on 2026-12-21: a ParCDS bump requires `discount_curve_id`). Qualify original upfront and recovery bases, mixed rate/credit order, restore and host parity. [Accepted record 007](scenarios/07-hazard-quote-shocks.md#accepted-decision-for-native-hazard-shocks-and-exact-cds-scenario-replay).

- **Reconciliation — Exact scenario volatility grid shocks.** Reconcile exact typed surface and axis binding, admitted source-clock selectors, a single checked native-sigma replacement and before-and-after evidence. Qualify same-ID isolation, exact and empty buckets, zero and range boundaries, separately elected diagnostics, replay and host parity. [Accepted record 009](scenarios/09-volatility-surface-shocks.md#accepted-decision-for-exact-scenario-volatility-grid-shocks).

- **Reconciliation — Checked scenario time rolls and horizon replay.** Reconcile explicit endpoint admission, exact fixing dependencies and retained hypothetical provenance, original-clock curve conditioning, qualified held-FX coverage and expressly elected hazard requotes. Replace the automatic re-anchoring of volatility clocks with an explicitly selected aging contract, as ADR0045 requires. Qualify backward and identity dates, holiday/calendar cases, missing required observations, original-tail use, replay coverage, atomic graph rebinding and host parity. [Accepted record 013](scenarios/13-market-time-roll.md#accepted-decision-for-checked-scenario-time-rolls-and-horizon-replay).

- **Reconciliation — Checked scenario horizon attribution and returns.** Reconcile market-only preflight, shared endpoint pricing, phase-eligible cash, explicit attribution controls and checked residual admission. Publish the complete non-overlapping bucket summary and exact Money provenance. Qualify same-day identity, return-domain and near-wipeout cases, nonlinear factor completeness, restoration and host parity. [Accepted record 015](scenarios/15-horizon-attribution-and-returns.md#accepted-decision-for-checked-scenario-horizon-attribution-and-returns).

- **Reconciliation — Checked event-inspired stress templates.** Reconcile explicit stylized classification, strict exact catalogue admission, canonical ordered composition, owner-qualified rate, credit, FX and instrument bindings, and complete template lineage. Qualify all five assets, explicit component selection, missing targets, SVB inventory admission, atomic failure, restoration and host parity. [Accepted record 016](scenarios/16-historical-template-parameters.md#accepted-decision-for-checked-event-inspired-stress-templates).

- **Reconciliation — Checked scenario specification and composition.** Reconcile explicit composed IDs, complete Rust and host ingress, exact active targets, typed hazard operations, and roll-only validation. Qualify checked restoration, host parity and intentional no-ops. [Accepted record 001](scenarios/01-specification-and-composition.md#accepted-decision-for-checked-scenario-specifications-and-ordered-composition).

- **Reconciliation — Typed scenario hierarchy expansion and overlap.** After [core selection](core-market/hierarchy-selection.md), verify mixed-family filtering, repeated selectors, mixed-mode rejection, deepest-match precedence, ordered state, schema and duplicate-key handling through conditioning. Preserve the exact target through effect dispatch and report each compatible candidate's authored position, selector, matched path and depth, and retained or suppressed outcome. Reconcile checked host ingress and qualify typed execution-stage admission and atomic rollback. [Accepted record 003](scenarios/03-hierarchy-resolution.md#accepted-decision-for-typed-scenario-hierarchy-expansion-and-overlap).

- **Reconciliation — Frozen FX and checked equity scenario shocks.** Reconcile the explicit FX reference policy, common frozen candidate for application and scoped diagnostic, dimensionless advisory outcomes, exact price-qualified equity targets and checked wipeout. Qualify authoritative pins, unavailable comparisons, Money and numeric boundaries, protected fixings, and typed evidence and host parity. [Accepted record 004](scenarios/04-fx-and-equity-shocks.md#accepted-decision-for-frozen-fx-and-checked-equity-scenario-shocks).

- **Reconciliation — Typed commodity and volatility-index scenario shocks.** Reconcile checked signed and zero outcomes, original grid and interpolation, and actual level evidence. Retire near-origin spot synchronization. Qualify exact and evaluated delivery, log-linear boundaries, product quote separation and host parity. [Accepted record 008](scenarios/08-commodity-and-vol-index.md#accepted-decision-for-typed-commodity-and-volatility-index-scenario-shocks).

## Portfolio execution

[Scope inventory](portfolio-execution/README.md).

- **Reconciliation — Checked portfolio holdings and signed sizing.** Reconcile explicit Units and Percentage, checked Decimal scaling, immutable lot and instrument identity, exact attributes, and atomic admission of references and indices across native edits and hosts. Qualify signed and zero holdings, precision, malformed state and complete restorable export. Keep artifact-size, hash/version, dependency and bounded diagnostics qualification at [record 006](portfolio-execution/06-materialization-validation.md). [Accepted record 001](portfolio-execution/01-position-sizing-and-validation.md#accepted-decision-for-checked-portfolio-holdings-and-signed-sizing).

- **Reconciliation — Checked portfolio valuation profiles and failures.** Reconcile explicit menus and risk policy, structural applicability, qualified canonical PV, atomic metric enrichment and ordered typed coverage. Remove the alternate retry. Qualify configuration-sensitive marks, base and risk-only failures, PV-only admission, signed sizing, required FX, reuse and host parity. [Accepted record 003](portfolio-execution/03-valuation-profiles-and-failures.md#accepted-decision-for-checked-portfolio-valuation-profiles-and-failures).

- **Reconciliation — Checked portfolio execution and NAV reduction.** Reconcile request-local state identities and caches, exact coalescing, seed conflicts, explicit scheduling, logical error order, checked Money NAV and qualified raw endpoints. Qualify identifier exhaustion, conflicting controls, threshold boundaries, thread-count behavior and host parity. [Accepted record 004](portfolio-execution/04-execution-order-and-reduction.md#accepted-decision-for-checked-portfolio-execution-and-nav-reduction).

- **Reconciliation — Checked portfolio dependencies and selective repricing.** Reconcile actual typed coverage, opening and target credit constituents, verified prior rows and authoritative changes. Qualify omitted changes, date and configuration mismatches, source precedence, native versus reporting FX refresh, raw endpoint proof, fresh equivalence and host parity. [Accepted record 005](portfolio-execution/05-dependencies-and-selective-reuse.md#accepted-decision-for-checked-portfolio-dependencies-and-selective-repricing).

- **Reconciliation — Checked book hierarchy and NAV rollups.** Reconcile single-authority book and membership assignments, whole-forest validation, exact valuation pairing, deterministic Money reduction and unassigned value. Qualify deepest accepted and rejected trees, duplicate or stale rows, insertion order, signed position values, restored provenance and host graph admission. [Accepted record 002](portfolio-execution/02-book-hierarchy-and-rollups.md#accepted-decision-for-checked-book-hierarchy-and-nav-rollups).

- **Reconciliation — Apply the accepted portfolio metric aggregation contract.** Reconcile owner-declared linearity and qualified coordinates, frozen valuation FX, complete contribution scaling, ordered Money and raw reductions, and typed strict and partial coverage. Qualify unit and factor collisions, zero PV, required conversion failures, cancellation and intermediate range. [Accepted record 010](portfolio-execution/10-metric-aggregation-and-reporting.md#accepted-decision-for-checked-portfolio-metric-aggregation-and-reporting).

- **Reconciliation — Apply the accepted primitive exposure contract.** Reconcile the shared prepared valuation tree, verified ordered leaf paths, dated FX at each edge, strict compatible risk, checked net and gross and bounded report restore. Qualify mixed-sign cancellation, gross overflow, rounding evidence and host path identity. [Accepted record 011](portfolio-execution/11-primitive-exposures.md#accepted-decision-for-checked-portfolio-primitive-exposures).

- **Reconciliation — Apply the accepted portfolio netting and initial margin contract.** Reconcile qualified legal and clearing scope, dated terms, explicit method dispatch, SIMM product-class and calculation-currency basis, complete Schedule and CCP inputs, checked reductions and strict coverage. Qualify missing factors, zero denominator profiles, proxy provenance, incompatible horizons and host results. [Accepted record 016](portfolio-execution/16-margin-netting-and-initial-margin.md#accepted-decision-for-checked-portfolio-netting-and-initial-margin).

- **Reconciliation — Checked portfolio materialization and validation.** Reconcile exact wire markers, bounded lossless ingress, canonical artifact digests and declarations, holding and graph assignments, shared validation-only admission and fully restorable export. Qualify duplicate keys, alias and unused artifacts, bounded diagnostics, round trips and host parity. [Accepted record 006](portfolio-execution/06-materialization-validation.md#accepted-decision-for-checked-portfolio-materialization-and-validation).

- **Reconciliation — Bounded portfolio decode caching and load reporting.** Reconcile checked immutable retention and LRU, synchronized misses and uncached bypass, known-good poison recovery, per-load distinct-content counts and exact timing status. Qualify competing keys, alias and warm reuse, encoded versus live memory, large counters and host reporting. [Accepted record 007](portfolio-execution/07-artifact-cache-and-load-reporting.md#accepted-decision-for-bounded-portfolio-decode-caching-and-load-reporting).

- **Reconciliation — Apply the accepted NAV and cashflow FX contract.** Bind query purpose, quote provenance, effective date, and explicit basis and curve roles. Reconcile the valuation-date cash bridge, prospective relative factors, same-date and past-date admission, and exact Money and raw arithmetic. Qualify quote orientation and paths, matched-basis PV identity, errors and host diagnostics. Records: [008](portfolio-execution/08-spot-and-forward-fx.md#accepted-decision-for-checked-portfolio-nav-and-cashflow-fx).

- **Reconciliation — Apply the accepted factor-shock and routing contract.** Reconcile explicit units and magnitudes, typed owner actions, exact or conservative routing, native and reporting FX evidence, separate assignment dispatch and host provenance. Qualify duplicate IDs, bucket geometry, source collisions, credit-index changes, bridge-only FX effects and common admission across engines. [Accepted record 012](portfolio-execution/12-factor-shocks-and-routing.md#accepted-decision-for-checked-portfolio-factor-shocks-and-routing).

- **Reconciliation — Apply the accepted factor delta and profile contract.** Reconcile shared raw pricing and endpoint FX, checked factor secants and complete signed P&L, explicit symmetric grids, qualified stochastic coupling, deterministic strict failure and bounded report restoration. Qualify cancellation, intermediate range, empty axes, unit and currency preservation, covariance pairing, convergence and existing host consumers. [Accepted record 013](portfolio-execution/13-factor-deltas-and-pnl-profiles.md#accepted-decision-for-checked-portfolio-factor-deltas-and-profiles).

- **Reconciliation — Apply the accepted portfolio replay and drawdown contract.** Reconcile fixed holdings and qualified dated states, explicit visible profiles and output modes, exact skipped-date coverage and typed failure, strict attribution endpoints, interval MTM, independent exact-mark drawdown maxima and bounded restore. Qualify gaps, one or no surviving dates, exact ties, nonpositive peaks, attribution eligibility and host transport. [Accepted record 015](portfolio-execution/15-replay-mtm-and-drawdown.md#accepted-decision-for-checked-portfolio-replay-and-drawdown).

- **Reconciliation — Apply the accepted portfolio VM and collateral contract.** Reconcile authorized call scope, explicit dated current balances, signed desk outflow, one-way account terms, checked native and reporting Money, dated directed FX and bounded checked restoration. Qualify double-counted balances, custody, positive versus net outflow, partial coverage, structural identity and mixed-currency host results. [Accepted record 017](portfolio-execution/17-margin-collateral-and-wire.md#accepted-decision-for-checked-portfolio-vm-and-collateral-reports).

- **Decision — Margin result validation is narrower than full economic consistency.** Deserialization checks closure at absolute 1e-9, but cross-currency CSA accounts skip portfolio-collateral reconciliation without FX evidence. It does not validate every date, breakdown, sensitivity currency or count; helper unknown fields are accepted, and public mutation/serialization bypasses deserialize checks. Define the validated boundary and currency-aware reconciliation/materiality contract; no roundtrip failure was reproduced. Qualify absolute wire tolerance across scales and reorderings because canonical output order differs from runtime map traversal. Records: [017](portfolio-execution/17-margin-collateral-and-wire.md).

- **Reconciliation — Apply the accepted portfolio scenario revaluation and MTM contract.** Reconcile exact holding occurrence replacement, caller controls and effective cut, separate native and reporting reuse, state-local caches, checked Money holding reconciliation and ordered atomic batch failures. Qualify no-ops, unproved changes, staged error order, optional carry scope and host restore. [Accepted record 014](portfolio-execution/14-scenario-application-and-pnl.md#accepted-decision-for-checked-portfolio-scenario-revaluation-and-mtm).

- **Reconciliation — Apply the accepted portfolio cashflow ladder contract.** Reconcile complete owner schedules, explicit settlement selection, typed whole-holding outcomes, checked native Money netting, qualified prospective FX and bounded report restoration. Qualify successful empty and partial empty coverage, duplicate and zero rows, conversion errors and exact host projections. [Accepted record 009](portfolio-execution/09-cashflow-ladders.md#accepted-decision-for-checked-portfolio-cashflow-ladders).

- **Reconciliation — Apply the accepted portfolio metric reporting contract.** Reconcile durable valuation and metric provenance, checked report restore, typed lookup and series results, exact Money tables and scoped coverage in the existing hosts, tear sheet and UI. Qualify mismatched report pairs, ambiguous keys, unavailable and partial totals, actual unit and role labels, and schema parity. [Accepted record 010](portfolio-execution/10-metric-aggregation-and-reporting.md#accepted-decision-for-checked-portfolio-metric-aggregation-and-reporting).

- **Evidence — Execution and factor tests need scoped independent interpretation.** Existing failure, cache, reduction and replay tests and synthetic drawdown arithmetic establish their named invariants. Factor DV01 comparisons against a production metric are same-kernel reconciliation. Add independently sourced product, failure, FX and margin examples for the adopted contracts. Execute thread-count and platform checks within the claimed deterministic tier. Qualify structural applicability and canonical PV versus risk-only failure admission. [003](portfolio-execution/03-valuation-profiles-and-failures.md#accepted-decision-for-checked-portfolio-valuation-profiles-and-failures) · [007](portfolio-execution/07-artifact-cache-and-load-reporting.md) · [010](portfolio-execution/10-metric-aggregation-and-reporting.md) · [013](portfolio-execution/13-factor-deltas-and-pnl-profiles.md) · [015](portfolio-execution/15-replay-mtm-and-drawdown.md) · [016](portfolio-execution/16-margin-netting-and-initial-margin.md) · [017](portfolio-execution/17-margin-collateral-and-wire.md).

## Portfolio attribution

[Scope inventory](portfolio-attribution/README.md).

- **Reconciliation — Apply the accepted strategy weights contract.** Require scheme-specific inputs, exact fixed fractions, complete aligned return histories and positive unannualized sample volatility even for one sleeve. Reconcile effective shares across capital and display. Qualify checked arithmetic, all validation paths including zero capital, and Rust/Python/WASM restoration. [Accepted record 001](portfolio-attribution/01-allocation-weights.md#accepted-decision-for-checked-strategy-allocation-weights).

- **Reconciliation — Reconcile the accepted average objective and constraint domain.** Replace the observed excluded-weight numerator with the true scoped objective over a fixed positive denominator. Enforce nonnegative target base-currency PV and the positive scoped denominator inside every average constraint. Qualify a fixed basket value other than one and a signed book in which the denominator requirement changes the feasible set. [Accepted record 011](portfolio-attribution/11-linear-program-formulation.md#accepted-decision-for-checked-linear-optimization).

- **Reconciliation — Qualify the accepted nested portfolio FX reduction.** Apply the shared composition-preserving FX transform along the authored prepared tree. Qualify both endpoint marks, inherited and outer FX, signed holdings, closing-equivalent cash, embedded pricing FX and rounding diagnostics. [Accepted portfolio record 008](portfolio-attribution/08-portfolio-pnl-endpoints.md#accepted-decision-for-checked-portfolio-pl-attribution). [Shared translator requirement](attribution/13-target-currency-and-scaling.md#accepted-portfolio-requirement-for-composable-reporting-fx).

- **Reconciliation — Apply the accepted optimization decision-space contract.** Reconcile frozen unit valuations, explicit share reference or target scale, strict per-expression features, signed physical bounds, held constraint intersection and zero-PV fixed risk. Qualify negative-only candidates, zero opening quantity, percentage bounds and amount coefficients across hosts. [Accepted record 010](portfolio-attribution/10-optimization-decision-space.md#accepted-decision-for-checked-optimization-decision-space).

- **Reconciliation — Apply the accepted factor assignment and credit exposure contract.** Resolve selected-pricer source roles and exact issuer and index lineage, use strict publication coverage, and reject conflicting betas on a shared source. Replace the current sensitivity overlay and first-beta stress handoff with the admitted mapping. Qualify exact two-sided replays, complete nested dependency coverage, checked signed first-order loadings, request-local reuse and checked host results. Exact finite stress remains owned by [record 014](portfolio-attribution/14-factor-stress-and-position-what-if.md). [Accepted record 012](portfolio-attribution/12-factor-assignment-and-credit-exposures.md#accepted-decision-for-checked-factor-assignment-and-credit-exposures).

- **Reconciliation — Apply the accepted issuer residual and hierarchy report contract.** Bind a common factor and residual horizon, reject missing named coverage and isolate shared-source member exposure. Reconcile authoritative issuer variance, removal of the near-flat cutoff, checked signed allocation, the measure transform and exact hierarchy rollups. Qualify zero and fractional horizons, opposing and shared-source exposures, all measures, covariance and issuer-state authority, and restored host reports. [Accepted record 013](portfolio-attribution/13-credit-residual-risk-and-reporting.md#accepted-decision-for-checked-issuer-residual-risk-and-hierarchy-reporting) · [Factor forecast owner](factor/credit-horizons.md).

- **Reconciliation — Apply the accepted single-period Brinson–Fachler contract.** Reconcile dated sector partitions, exact signed weight sums, named rows and explicit absence. Qualify the centered formula, one-sided effects, exact closure before projection, range errors and source-backed host restoration. [Accepted record 005](portfolio-attribution/05-brinson-fachler.md#accepted-decision-for-checked-single-period-brinsonfachler-attribution).

- **Reconciliation — Apply the accepted covariance risk-budget contract.** Reconcile exact budgets, named covariance axes, full PSD and active SPD checks, scaled coordinate descent, final relative residuals and source-bound host restoration. Qualify rescaling, negative starting contributions, zero budgets, singular active blocks, narrow positive pivots, exact result ordering and bounded exhaustion. [Accepted record 002](portfolio-attribution/02-risk-budget-solver.md#accepted-decision-for-checked-covariance-risk-budgeting).

- **Reconciliation — Apply the accepted portfolio performance contract.** Reconcile end-of-day dates and exact NAV/flows, Dietz ratio and loss validation, contiguous log linking, anniversary reporting and investor-stream preparation for core XIRR. Qualify sign and date netting, terminal and near-terminal results, long and mixed-sign linking, short-window MWR and caller migration. [Accepted record 004](portfolio-attribution/04-performance-returns.md#accepted-decision-for-checked-portfolio-performance-returns).

- **Reconciliation — Apply the accepted continuous-factor attribution contract.** Reconcile dated named inputs, exact signed weights, coefficient units and fit provenance, explicit benchmark residual tolerance, direct factor and specific effects and checked host restoration. Qualify cancellation, scale, output range and the conditions for one-hot equivalence. [Accepted record 006](portfolio-attribution/06-continuous-factor-brinson.md#accepted-decision-for-checked-continuous-factor-attribution).

- **Reconciliation — Apply the accepted duration-cell and sector attribution contract.** Reconcile the dated return basis, exact grid and sector identity, weighted contributions, absence and offsetting-portfolio cases, defined benchmark comparators and checked closure before projection. Qualify one-sided effects, small nonzero benchmark nets, restored detail and the validated aggregate handoff to the linker. [Accepted record 015](portfolio-attribution/15-hierarchical-grid-attribution.md#accepted-decision-for-checked-duration-cell-and-sector-attribution).

- **Reconciliation — Apply the accepted Carino linking and reconciliation contract.** Reconcile dated contiguous intervals, verified period details and stable axes, positive-growth admission, range-safe coefficients and independently computed compounded active return. Qualify equal and near-loss growth, long horizons, offsetting effects, calculation-specific closure and source-backed host restoration. [Accepted record 017](portfolio-attribution/17-carino-linking-and-reconciliation.md#accepted-decision-for-checked-carino-linking-and-reconciliation).

- **Reconciliation — Apply the accepted fixed-income attribution contract.** Qualify first-order error by tenor and shift. [Accepted record 007](portfolio-attribution/07-fixed-income-campisi.md#accepted-decision-for-checked-fixed-income-attribution).

- **Reconciliation — Apply the accepted duration-matched excess-return contract.** Reconcile shared cell boundaries and identity, source and fill provenance, dated midpoint maturities, relative factors on the selected curve clocks, exact opening weights and checked restoration. Qualify common-edge coverage, extreme means and interpolation, curve dates and maturity boundaries, gaps and signed closure. [Accepted record 009](portfolio-attribution/09-duration-cell-excess-returns.md#accepted-decision-for-checked-duration-matched-excess-returns).

- **Reconciliation — Apply the accepted LP and result verification contract.** Lower explicit signed net, gross and full L1 turnover on the qualified basis. Assess model size and status handling and check reconstructed targets against the original row units, held quantities and unrelaxed limits with stable diagnostic IDs. Qualify each unsuccessful result and host mapping. [Accepted record 011](portfolio-attribution/11-linear-program-formulation.md#accepted-decision-for-checked-linear-optimization).

- **Reconciliation — Apply the accepted optimization result and rebalance contract.** Reconcile backend status and independent acceptance, checked absolute quantities and original-unit diagnostics, exact quantity-based suggestions and application to the verified solve basis. Qualify small trades, signed and held sizes, archived versus live verified evidence, stale inputs, atomic materialization and host restore. [Accepted record 016](portfolio-attribution/16-optimization-results-and-rebalance.md#accepted-decision-for-checked-optimization-results-and-rebalance).

- **Reconciliation — Apply the accepted factor stress and position what-if contract.** Reconcile unique simultaneous shocks, compatible overlaps and delivered credit moves, the elected comparison center, checked raw reporting P&L and provenance-bound reuse. Qualify both stress entry points, stressed exposures on a fixed forecast, absolute signed sizing, activation and removal, issuer re-netting, finite result bounds and source-backed host results. [Accepted record 014](portfolio-attribution/14-factor-stress-and-position-what-if.md#accepted-decision-for-checked-factor-stress-and-position-what-if).

- **Reconciliation — Apply the accepted portfolio P&L endpoint and reporting contract.** Reconcile role-specific endpoint reuse and MetricsBased carry horizon, shared dispatch, checked Money closure, invalid constituent propagation, exact-zero shares and bounded source-backed restoration. [Accepted record 008](portfolio-attribution/08-portfolio-pnl-endpoints.md#accepted-decision-for-checked-portfolio-pl-attribution).

- **Reconciliation — Apply the accepted exact capital apportionment contract.** Require scalar Decimal capital and explicit precision, round the total nearest-even, use exact scores with quota and remainder checks, and preserve exact ordered results across Rust, Python and WASM. Qualify signed zero, precision admission, near ties, large unit counts, final Decimal ranges and checked restoration. [Accepted record 003](portfolio-attribution/03-capital-apportionment.md#accepted-decision-for-exact-capital-apportionment).

## Attribution

[Scope inventory](attribution/README.md).

- **Reconciliation — Implement composable reporting FX in the shared translator.** Preserve inherited reporting FX at closing FX and add the current edge's opening-value FX. Preserve the economic residual, cash basis and date-matched marks, and track traceable rounding independently. Qualify two-hop translation before portfolio integration. [Shared translator requirement](attribution/13-target-currency-and-scaling.md#accepted-portfolio-requirement-for-composable-reporting-fx). [Accepted portfolio record 008](portfolio-attribution/08-portfolio-pnl-endpoints.md#accepted-decision-for-checked-portfolio-pl-attribution).

- **Reconciliation — Apply the accepted Taylor restored-factor and cash theta rules.** Reconcile exact closing restore scopes, frozen FX authority, qualified model parameters, typed failure behavior, event-level cash allocation and checked Rust outputs. Qualify the required FX failure path, held and closing cash differences, mixed-anchor price residual and host evidence. [Accepted record 007](attribution/07-taylor-volatility-and-restoration.md#accepted-decision-for-checked-taylor-volatility-restored-factors-and-cash-theta).

- **Reconciliation — Apply the accepted Taylor volatility experiment and restore partition.** The bump uses the native quote unit since 2026-12-22. Reconcile exact native annual-sigma directions, source clocks, verified delivery and common repricing, and disjoint scope for remaining volatility. Qualify term or smile twists, duplicate source roles, unsupported delivery, and active scalar, SABR, FX-delta and volatility-index stores. [Accepted record 007](attribution/07-taylor-volatility-and-restoration.md#accepted-decision-for-checked-taylor-volatility-restored-factors-and-cash-theta).

- **Reconciliation — Apply the accepted other metric factors and mixed P&L contract.** Reconcile exact spot and directed FX axes, native Vega and Volga increments, projected CPI growth, continuous-yield Dividend01 under Market Scalars and elected registered mixed pairs. Qualify unequal moves, nonoverlapping pair coverage, checked small amounts, missing required inputs and host evidence. Align comments and exposed support with the selected metric and Parallel pair plans and the [accepted settlement phases](attribution/03-total-return-carry.md#accepted-decision-for-checked-period-cash-gross-carry-and-funding). [Accepted record 010](attribution/10-metric-other-factors.md#accepted-decision-for-checked-metric-spot-fx-volatility-inflation-and-mixed-factor-pl).

- **Reconciliation — Apply the accepted ordered Waterfall contract.** Reconcile explicit order and eligible omissions, actual reprices and stage cash, independent terminal bindings and endpoints, native and reporting FX, nested credit detail and checked host results. Qualify order interactions, offsetting marks, unsupported cash changes and required or advisory failures. [Accepted record 004](attribution/04-ordered-waterfall.md#accepted-decision-for-checked-ordered-waterfall-revaluation).

- **Reconciliation — Apply the accepted Parallel repricing and cross-factor contract.** Observed levels and realized cash follow their own family since 2026-12-22. Reconcile the common closing anchor and exact restorations, eligible cash differences, independent rate grouping and pair selection, checked reduction, native and reporting FX, and nonadditive credit detail. Qualify zero singles with nonzero pairs, one-sided availability, exact cash closure, omitted and higher-order price effects and checked host replay. [Accepted record 005](attribution/05-parallel-and-cross-factor.md#accepted-decision-for-checked-parallel-repricing-and-cross-factor-effects).

- **Reconciliation — Apply the accepted Taylor curve sensitivities and directional gamma contract.** Reconcile opening repricing, shared physical source identity, native rate clock mapping and triangular grids, exact CDS quote pairing and the zero-shock center, atomic directional replay, checked delivery and evidence. Qualify twists, large notionals, cross-curve remainder, bump sensitivity and host projections. [Accepted record 006](attribution/06-taylor-curve-risk.md#accepted-decision-for-checked-taylor-curve-sensitivities-and-directional-gamma).

- **Reconciliation — Apply the accepted metric rate and credit P&L contract.** Reconcile signed bucket products, direction-matched scalar effects, distinct CDS, intensity, zero-rate and Z-spread axes, and curvature units and centers. Qualify twists, zero opening PV, large notionals, overlapping cross terms, checked working and host evidence. [Accepted record 009](attribution/09-metric-rates-and-credit.md#accepted-decision-for-checked-metric-rate-and-credit-pl).

- **Reconciliation — Apply the accepted period cash, gross carry and funding contract.** Cash fixed inside the window and the opening-yield split are implemented since 2026-12-22. Still open: dividends that an equity total return swap pays on the dividend date, range accruals across an observation date, and Snowball and TARN windows that contain a coupon. Reconcile complete held and closing ledgers and cash phases, qualified FX and cash differences, product-owned yield split, signed funding and exact MetricsBased carry evidence. Qualify floating, multi-curve, optional and non-bond examples, coupon boundaries and required versus advisory failures. [Accepted record 003](attribution/03-total-return-carry.md#accepted-decision-for-checked-period-cash-gross-carry-and-funding).

- **Reconciliation — Apply the accepted MetricsBased input, pairing and horizon contract.** A declared source that moved without a sensitivity is flagged since 2026-12-22. Reconcile explicit opening profiles, unified prepared and fresh valuation evidence, exact risk and move identities, model-parameter counterfactuals, held carry horizons and event-level closing cash. Qualify credit replay providers, native rate clocks, joint move directions, required failures and host projections. [Accepted record 008](attribution/08-metric-inputs-and-move-pairing.md#accepted-decision-for-checked-metric-selection-horizon-matching-and-market-move-pairing).

- **Reconciliation — Apply the accepted credit hierarchy and spread-replay allocation contract.** Reconcile the frozen model, issuer and quote scope, measured factors and reference move, canonical hierarchy order, par-risk replay centers and matched opening sensitivities. Qualify multi-curve scope, missing active inputs, separate shape, curvature and bridges, exact parent and cash closure, and host evidence. [Accepted record 011](attribution/11-credit-factor-hierarchy.md#accepted-decision-for-checked-credit-hierarchy-and-spread-replay-allocation).

- **Reconciliation — Apply the accepted rates benchmark and credit carry allocation contract.** Reconcile selected zero-future-intensity sources, separately qualified marks and cash ledgers, signed gross and funding views, opening spread reconstruction and atomic publication. Qualify multi-source benchmarks, low and negative yields, signed hierarchy weights, zero and near-cancelled denominators, advisory unavailability and host evidence. [Accepted record 012](attribution/12-credit-carry-partition.md#accepted-decision-for-checked-rates-benchmark-and-credit-carry-allocation).

- **Reconciliation — Apply the accepted sizing, aggregation and residual contract.** Reconcile signed Decimal sizing, atomic ordered reductions, independent endpoint checks, constituent detail and invalidity, report-basis materiality and exact-zero share availability. Qualify negative and zero sizing, large and small amounts, late failures, traceable representation rounding and host status. [Accepted record 013](attribution/13-target-currency-and-scaling.md#accepted-decision-for-checked-reporting-fx-sizing-aggregation-and-residual-qualification).

- **Reconciliation — Apply the accepted single-period return contribution contract.** Reconcile exact dated basis and position identities, elected signed weights, widened contributions, direct and complete grouping, factor rows and specific return, and strict host ingress. Qualify tiny and negative denominators, exact-zero boundaries, offsetting groups, duplicate inputs, range and closure. [Accepted record 014](attribution/14-return-contribution-weights.md#accepted-decision-for-checked-single-period-return-contributions).

- **Reconciliation — Apply the accepted grouped benchmark-relative return contract.** Reconcile qualified side identities and exact unit sums, explicit taxonomy and grouping, genuine absence and zero-net failure, one-sided comparators, centered effects and exact closure before projection. Qualify benchmark-only rows, near-cancellation, exact market-value ratios, small active returns and host restoration. [Accepted record 016](attribution/16-benchmark-relative-return.md#accepted-decision-for-checked-grouped-benchmark-relative-returns).

- **Reconciliation — Apply the accepted attribution detail and reporting contract.** Reconcile typed row identities and partitions, exact Money and statuses, carry and credit working, Waterfall and sensitivity evidence, bounded restoration and deterministic schema publication. Qualify duplicate identities, overlapping detail, currency and amount basis, offsetting children, host projections and replay limits. [Accepted record 015](attribution/15-detail-and-reporting-contracts.md#accepted-decision-for-checked-detail-identities-report-projections-and-schemas).

- **Evidence — External fixture coverage remains method and branch specific.** Stored QuantLib parity fixtures exist for bond, IRS and FX-forward attribution; the sampled bond fixture pins QuantLib 1.43. They are external-reference expectations, unlike same-library reconstruction checks, but were not executed or regenerated here. Preserve that provenance distinction and qualify unsupported products, alternative methods and the newly identified failure/translation branches independently. Records: [001](attribution/01-execution-and-endpoints.md#accepted-decision-for-checked-instrument-attribution-execution-and-endpoints), [003](attribution/03-total-return-carry.md#accepted-decision-for-checked-period-cash-gross-carry-and-funding), [005](attribution/05-parallel-and-cross-factor.md#accepted-decision-for-checked-parallel-repricing-and-cross-factor-effects), [013](attribution/13-target-currency-and-scaling.md).

- **Reconciliation — Apply the accepted attribution execution and endpoint contract.** Reconcile explicit dispatch and effective pricing settings, ordered valuation cuts, exact endpoint scope and reuse, dated marks and FX, method-specific admission, typed failures and bounded native and host results. Qualify same-date and reversed comparisons, rounding overrides, empty batches, real pricing attempts and verified restore. [Accepted record 001](attribution/01-execution-and-endpoints.md#accepted-decision-for-checked-instrument-attribution-execution-and-endpoints).

- **Reconciliation — Apply the accepted exact market restoration contract.** Reconcile selected dependency and source ownership, capture and absence semantics, atomic staged substitutions and rebinds, historical cuts, and frozen FX authority. Qualify changing source eligibility, one-sided availability and required failures, source-kind changes, index rebinding and host replay. [Accepted record 002](attribution/02-market-factor-restoration.md#accepted-decision-for-checked-economic-factor-families-and-market-restoration).

## Margin regulatory capital and XVA

[Scope inventory](margin-regulatory-xva/README.md).

- **Reconciliation — Checked FRTB sensitivity inputs and provenance.** Reconcile the elected profile and exact source basis, delta and vega scales, prepared curvature, complete factor identities and reporting FX legs. Carry coverage, checked ordered contributions and unique snapshots through all restoration and host paths. Verify class and tenor admission, exact currency and unit evidence, and reported provenance. [Accepted input contract](margin-regulatory-xva/01-frtb-inputs-and-wire.md#accepted-decision-for-checked-frtb-inputs-and-provenance) · [Margin wire contract](margin-collateral-im/22-wire-tables-and-provenance.md#accepted-decision-for-checked-margin-tables-wire-state-and-provenance).

- **Observed — FRTB source narratives lag current formulas.** The equity-vega parameter-test comment predates the bucket 9–11 cap. Reconcile it with the existing weight branch. The curvature overview and scenario comments describe different rules from the existing square-before-scenario and raw-sum behavior. The checked curvature reconciliation owns those comment updates. [Equity vega record](margin-regulatory-xva/09-frtb-bucketed-vega.md#accepted-decision-for-checked-credit-equity-and-commodity-vega) · [Accepted FRTB curvature](margin-regulatory-xva/11-frtb-curvature.md#accepted-decision-for-checked-frtb-curvature).

- **Reconciliation — Checked SA-CCR maturity factors and supervisory duration.** Reconcile the qualified ACT/365F and business-day conversions, lifecycle gates, duration floor and stable calculation, effective MPOR and per-contribution factors. Verify cash versus physical settlement, daily reset versus margining, checked effective notional and applied-factor evidence through Rust, wire and the existing hosts. [Accepted SA-CCR maturity and duration](margin-regulatory-xva/15-saccr-maturity-and-duration.md#accepted-decision-for-checked-sa-ccr-maturity-factors-and-supervisory-duration).

- **Accepted, implementation pending — Checked SA-CCR collateral, RC, PFE, and margined EAD cap.** Apply eligible haircut-adjusted collateral and preserve signed VM and NICA on each basis, including bank-only posting. Apply the dedicated mixed-agreement and shared-collateral rules. Check multiplier and EAD arithmetic and recalculate the cap on a separately qualified unmargined basis. Report pre-cap components, cap and binding state, final EAD, and rulebook and collateral provenance. Qualify cap replay, mixed agreements, and host behavior. Record: [018](margin-regulatory-xva/18-saccr-rc-pfe-ead.md).

<a id="saccr-collateral-qualification"></a>

- **Observed — SA-CCR collateral methodology needs qualification.** The [central sign-conversion entry](../FOLLOW_UPS.md#sign-conversion-boundaries) owns the [accepted ADR 0044 component-input package](conventions/0044-financial-perspectives-and-boundary-conversions.md#accepted-amendment-explicit-collateral-components) and subsequent public-field/shared-C reconciliation. Numeric values alone cannot prove upstream economic non-overlap. Qualify the full margined and unmargined methodologies separately, including collateral recognition, eligibility, adjustments, and the unmargined NICA extension in `max(V - C, 0)`. Preserve the held-by-bank positive sign and accepted margined RC formula; this work does not reopen those conventions. Records: [018](margin-regulatory-xva/18-saccr-rc-pfe-ead.md).

- **Observed — Effective EPE is not an input to this SA-CCR engine.** XVA updates its running EPE maximum before integrating each preceding interval through min(maturity,1). The inspected SA-CCR engine consumes neither that statistic nor exposure profiles. Reconcile field and reference descriptions with the accepted XVA diagnostic and opening-node contract. Records: [019](margin-regulatory-xva/19-xva-profile-and-epe.md).

- **Observed — Positive DVA denotes a benefit.** Actual composition is CVA−DVA+FVA+MVA, with positive DVA representing own-default benefit. Reconcile the generic result overview that says positive adjustments are costs with the field and composition contract. Records: [021](margin-regulatory-xva/21-xva-funding-and-composition.md).

- **Observed — Direct IM decay helper inputs are unvalidated.** `ImDecayProfile::factor` accepts any time without validation and is exposed to hosts. Qualify low-level direct-helper inputs separately from the validated bridge. Records: [020](margin-regulatory-xva/20-xva-credit-adjustments.md), [022](margin-regulatory-xva/22-simm-deterministic-im-profile.md), [023](margin-regulatory-xva/23-mva-spread-and-quadrature.md).

- **Evidence — Regulatory parameter provenance and applicability.** Fixed Rust tables and default result metadata do not identify an effective jurisdictional rulebook. The source’s historical verification assertion was not independently re-certified. Attach authoritative version/perimeter evidence and approved overrides before treating parameter or method names as compliance; independent mixed-sign, mixed-basis and multi-position benchmark books remain needed. Include mixed long/short equity spot-repo, issuer-assignment and index-bucket examples; commodity location/tenor cases; negative and cross-bucket vega, GIRR joint maturities and same-pair/multi-expiry FX vega; curvature ties, zero quadratics and other buckets; and DRC seniority offsets, rating/sector stresses across several simultaneous positions. SA-CCR books must cover exact 1/5-year IR boundaries, forward starts, multi-currency classification, cancellation within/across buckets and mixed sign/entity/category non-IR cases. Records: [001](margin-regulatory-xva/01-frtb-inputs-and-wire.md), [004](margin-regulatory-xva/04-frtb-credit-delta.md), [008](margin-regulatory-xva/08-frtb-girr-vega.md), [012](margin-regulatory-xva/12-frtb-default-risk.md), [014](margin-regulatory-xva/14-saccr-inputs-and-supervisory-delta.md#accepted-decision-for-checked-sa-ccr-trade-inputs-and-supervisory-delta), [018](margin-regulatory-xva/18-saccr-rc-pfe-ead.md), [005](margin-regulatory-xva/05-frtb-equity-delta.md), [006](margin-regulatory-xva/06-frtb-commodity-delta.md), [009](margin-regulatory-xva/09-frtb-bucketed-vega.md), [010](margin-regulatory-xva/10-frtb-fx-vega.md), [011](margin-regulatory-xva/11-frtb-curvature.md), [016](margin-regulatory-xva/16-saccr-ir-addon.md), [017](margin-regulatory-xva/17-saccr-non-ir-addons.md).

- **Reconciliation — Checked FRTB scenarios and aggregation.** Reconcile separately scoped full capital and selected SBA diagnostics, fixed tie order, prescribed scenario coefficients, conditional capped-S retry and scaled checked quadratics. Verify failure and zero cases, complete component totals and retry evidence through Rust and existing hosts. [Accepted aggregation contract](margin-regulatory-xva/02-frtb-scenarios-and-aggregation.md#accepted-decision-for-checked-frtb-scenarios-and-aggregation) · [Accepted curvature rules](margin-regulatory-xva/11-frtb-curvature.md#accepted-decision-for-checked-frtb-curvature).

- **Reconciliation — Checked GIRR delta.** Reconcile qualified yield-curve, inflation and basis identities, exact assigned vertices, optional weight relief and prescribed pair coefficients. Carry checked currency charges, raw bucket sums and scenario evidence through Rust, wire and existing hosts. Verify distinct same-tenor curves, tenor floors and basis admission. [Accepted GIRR delta](margin-regulatory-xva/03-frtb-girr-delta.md#accepted-decision-for-checked-girr-delta).

- **Reconciliation — Checked credit spread delta.** Reconcile non-sec issuers, CTP reference names and indices, and non-CTP tranches. Verify dated classification, exact vertices, covered-bond elections, pairwise overlap, the sector and rating correlations and separate other-sector rules. Preserve coverage, factor weights and scenario diagnostics through checked Rust and existing hosts. [Accepted credit spread delta](margin-regulatory-xva/04-frtb-credit-delta.md#accepted-decision-for-checked-credit-spread-delta).

- **Reconciliation — Checked equity spot and repo delta.** Reconcile exact equity and index factors, issuer associations, dated bucket assignment, index elections and both sensitivity and weight scales. Verify class boundaries, mixed-pair correlations and bucket 11 aggregation. Preserve coverage, weighted factors and scenario evidence through Rust, wire and the existing hosts. [Accepted equity spot and repo delta](margin-regulatory-xva/05-frtb-equity-delta.md#accepted-decision-for-checked-equity-spot-and-repo-delta).

- **Reconciliation — Checked commodity delta.** Reconcile exact commodity and legal delivery-location identity, spot at `0Y` and the full tenor grid, signed relative-shock preparation and qualified classification and spread decomposition. Verify weight scales, the combined pair correlation and ordinary bucket 11 aggregation. Preserve source, factor, weight and scenario evidence through Rust, wire and the existing hosts. [Accepted commodity delta](margin-regulatory-xva/06-frtb-commodity-delta.md#accepted-decision-for-checked-commodity-delta).

- **Reconciliation — Checked FX delta.** Reconcile canonical risk currencies and the direct reporting basis, exact relative shocks and complete reporting legs, qualified aliases and the elected pair-relief schedule. Verify eligible first-order crosses, mixed-sign scenario norms and coverage states. Carry the applied weights to curvature and preserve factor and scenario evidence through Rust, wire and the existing hosts. [Accepted FX delta](margin-regulatory-xva/07-frtb-fx-delta.md#accepted-decision-for-checked-fx-delta).

- **Reconciliation — Checked GIRR vega.** Reconcile prepared volatility-scaled amounts and both five-point maturity axes. Verify joint mappings, individual caplets, maturityless assignment and required expiry-only coverage. Preserve the one-time correlation transform, checked currency aggregation and source and scenario evidence through Rust, wire and the existing hosts. [Accepted GIRR vega](margin-regulatory-xva/08-frtb-girr-vega.md#accepted-decision-for-checked-girr-vega).

- **Reconciliation — Checked credit, equity and commodity vega.** Reconcile qualified underliers, the five expiry vertices, prepared volatility-scaled amounts and separate index treatment. Verify tranche overlap and exact netting, Table 13 weights, ordinary and residual aggregation and the elected non-CTP outside-root rule. Preserve source, coverage and scenario evidence through Rust, wire and the existing hosts. [Accepted credit, equity and commodity vega](margin-regulatory-xva/09-frtb-bucketed-vega.md#accepted-decision-for-checked-credit-equity-and-commodity-vega).

- **Reconciliation — Checked FX vega.** Reconcile qualified option-pair and reciprocal quote mapping, five expiry vertices and prepared lognormal vega across Rust, wire and existing hosts. Verify within-pair expiry decay, scenario cross-pair coefficients, mixed-expiry charges, checked retries and coverage evidence. [Accepted FX vega](margin-regulatory-xva/10-frtb-fx-vega.md#accepted-decision-for-checked-fx-vega).

- **Reconciliation — Checked FRTB curvature.** Reconcile qualified loss-positive full-shock inputs, delta deductions, coverage and relief. Verify direction selection per bucket and scenario, including opposite directions across FX pairs, pairwise tranche eligibility, residual treatment and checked zero floors. Align the curvature overview and scenario comments with square-before-scenario and raw signed sums. Preserve factor, shock and directional evidence through Rust, wire and existing hosts. [Accepted FRTB curvature](margin-regulatory-xva/11-frtb-curvature.md#accepted-decision-for-checked-frtb-curvature).

- **Reconciliation — Checked non-securitisation default risk capital.** Reconcile prepared signed gross JTD, including zero-notional calls, LGD treatment and qualified default direction. Verify lifecycle, contractual maturity and cash-equity horizon, legal rank and guarantees, rating and sector evidence, eligible offsets and checked hedge benefit. Carry coverage, residuals and bucket evidence through Rust, wire and existing hosts. [Accepted default risk capital](margin-regulatory-xva/12-frtb-default-risk.md#accepted-decision-for-checked-non-securitisation-default-risk-capital).

- **Reconciliation — Checked residual risk add-on.** Reconcile explicit eligibility and scope exceptions, verified exemptions and lifecycle evidence, transaction identity and gross reporting-currency notionals. Verify one weight per chargeable trade, checked totals, replay evidence and full-capital assembly through Rust, wire and existing hosts. [Accepted residual risk add-on](margin-regulatory-xva/13-frtb-residual-risk.md#accepted-decision-for-checked-residual-risk-add-on).

- **Investigate — Finite regulatory inputs do not ensure finite outputs.** FRTB products/aggregates and SA-CCR sums can overflow despite finite input checks, with no uniform final-finite guard. Sorted JSON also does not establish floating-point charge invariance under insertion order. Reproduce extreme-scale and reordered equivalent portfolios, then reconcile the accepted finite-result/reproducibility requirements; no financial impact has been measured here. Define and reproduce numerical bounds for NaN interaction with `max(0)`, positive-charge filtering and RRAO gross-notional accumulation before claiming safe behavior. Records: [001](margin-regulatory-xva/01-frtb-inputs-and-wire.md), [002](margin-regulatory-xva/02-frtb-scenarios-and-aggregation.md#accepted-decision-for-checked-frtb-scenarios-and-aggregation), [011](margin-regulatory-xva/11-frtb-curvature.md), [018](margin-regulatory-xva/18-saccr-rc-pfe-ead.md), [013](margin-regulatory-xva/13-frtb-residual-risk.md).

- **Reconciliation — Checked SA-CCR trade inputs and supervisory delta.** Reconcile effective rulebook and legal set, reporting-currency marks and qualified size, transaction identity and lifecycle, and agreement-derived margin status and MPOR. Verify the four contractual clocks, linear and option deltas, signed collateral, shifted rates, prescribed special payoffs, and fail-closed reconstruction through Rust, wire and the existing hosts. [Accepted SA-CCR inputs and supervisory delta](margin-regulatory-xva/14-saccr-inputs-and-supervisory-delta.md#accepted-decision-for-checked-sa-ccr-trade-inputs-and-supervisory-delta).

- **Accepted, implementation pending — Checked SA-CCR hedging sets and add-on aggregation.** Derive risk identities from admitted trades and retain signed effective notionals, rulebook parameters, set assignments and charges for replay. For IR, verify qualified nominal, inflation, basis and volatility sets, exact underlying maturity buckets, ordered signed sums, scaled partial offsets and prescribed weights. For non-IR, qualify pair orientation, entity and commodity grouping, offsets, rejected assignments and special sets. Qualify coverage, checked aggregation and existing host behavior. [Accepted SA-CCR interest-rate add-on](margin-regulatory-xva/16-saccr-ir-addon.md#accepted-decision-for-the-checked-sa-ccr-interest-rate-add-on) · [Non-IR record](margin-regulatory-xva/17-saccr-non-ir-addons.md#accepted-decision).

- **Accepted, implementation pending — XVA exposure profiles and curve alignment.** Require checked curve clocks and survival admission. Qualify clock alignment. Record: [019](margin-regulatory-xva/19-xva-profile-and-epe.md).

- **Accepted, implementation pending — Checked unilateral and bilateral CVA/DVA.** Require qualified collateral-aware exposure. Correct the `CreditXvaRow` documentation (and its generated schema description) that still describes DVA exposure as ENE net of posted IM; the calculation no longer deducts it. Qualify grid convergence and exposure handoff. Record: [020](margin-regulatory-xva/20-xva-credit-adjustments.md).

- **Accepted, implementation pending — Funding balances, elective legs, and additive XVA.** Require explicit funding balances and spreads, standalone and bilateral survival conventions, independent FVA and MVA elections, and checked signed composition. Qualify funding and own-credit non-overlap and common valuation, currency, and netting scope. Record: [021](margin-regulatory-xva/21-xva-funding-and-composition.md).

- **Evidence — Deterministic future IM needs qualification.** Compare the accepted deterministic proxy against path-consistent expected IM for its intended uses, including terminal runoff. Record: [022](margin-regulatory-xva/22-simm-deterministic-im-profile.md).

- **Accepted, implementation pending — Full-product MVA integration and replay.** Qualify nonflat factors, convergence, and bilateral replay. Record: [023](margin-regulatory-xva/23-mva-spread-and-quadrature.md).

- **Evidence — XVA quadrature and convergence targets.**** MVA evaluates linearly interpolated/flat-extrapolated spreads at IM-bucket midpoints and multiplies separate endpoint averages; spread knots do not refine the grid. Existing flat-hazard CVA/DVA examples use 2% tolerance, FVA 3%, and MVA simple hand integrations. Establish nonflat-curve/spread, coarse-opening-interval and joint-survival convergence targets beyond these special cases; replay and invariant tests are not independent model certification. Records: [019](margin-regulatory-xva/19-xva-profile-and-epe.md), [020](margin-regulatory-xva/20-xva-credit-adjustments.md), [021](margin-regulatory-xva/21-xva-funding-and-composition.md), [023](margin-regulatory-xva/23-mva-spread-and-quadrature.md).

## Factor models

[19 accepted records](factor/README.md). No active items.

All 22 entries were reconciled on 2027-01-01. The [baseline inventory](factor/verification.md#baseline-and-implementation-trace)
links the original findings to implementations, consumers and controls.
The [qualification results](factor/verification.md#verification-and-limits)
record independent checks, scope limits and the [sovereign study](factor/sovereign-study.md).

## Features

All 30 entries were resolved on 2027-01-01. The
[baseline inventory](features/README.md#baseline-review) distinguishes the
four implemented entries, one obsolete description, 23 partial entries
and two missing evidence sets. The [verification record](features/README.md#verification)
covers the checked pipeline, statistical estimators, EWMA state, allocation,
regression and cross-host evidence. The separate recheck of
[FEATURES-023](features/23-combining-columns.md) also closed a loss of
small weights in the divisor of a column average.

## Curve fit

[Scope inventory](curve-fit/README.md).

The owner accepted every record of the scope on 2026-12-13. That closed the entries that asked for confirmation of the toolkit's open choices, the flat range rule, the identifiability gate, the node-merge tolerance with the served rule and the published contract, the joint-fit rules, the solver with its rules, the rules constraints are built on, and the details of the support-knot rule. It also decided four entries, each built the same day: no prepared or batch read of a published curve; a non-finite `x` in a WASM query stays a type error; a failed constrained solve is a cohort's outcome, with an equality's `max_violation` measured at its own points; and a published curve says which constraints held. The two clauses the entries promised are in `INVARIANTS.md` section 1.95. What remains:

- **Decision — Choose the production Huber settings.** The owner confirmed the procedure of notes N3 and N4; the specification leaves `burn_in`, `multiple`, `floor` and `max_iterations` to the spec with no default. The measurements show a burn-in that is too short freezes a contaminated scale while the cohort reports `converged`, that the burn-in needed grows with the logarithm of the contamination, and that a small heavily contaminated cohort needs a budget in the hundreds at a tolerance of `1e-8`. Decide what production specs set, and whether a reported scale far above the spread of the data should be flagged. Records: [004](curve-fit/04-huber-scale-threshold-and-reweighting.md).

- **Decision — Choose what the production order compares and where.** The owner confirmed the design of open decision D9: every template and grid states it and the crate has no default. D9 leaves two choices for the production ladder: whether its template is each cohort's own average mix or a like-for-like observation, and whether its grid spans the overlap of two ranges or their union. The two templates give different fits when the mixes differ. Record: [009](curve-fit/09-comparisons-ladders-and-constrained-fits.md).

- **Decision — Supply the production knot candidates and count.** The owner stated the four points of note N1 and confirmed the details the record adds. The candidate list and the count in the crate's example are illustrative and come from no methodology; the production values are not chosen. Record: [010](curve-fit/10-support-based-knots.md).

- **Decision — Decide whether an existing implementation is a parity target.** Open decision D8 of the specification has two parts. The owner confirmed the first: the reference fixtures come from R (`mgcv`, base R and `mgcv::pcls`). The second is open: whether fits of an implementation that exists outside this repository are to be reproduced, on what data and to what tolerance. No such comparison was made, and every fixture is synthetic. Records: [README](curve-fit/README.md).

- **Decision — Review the remaining solver rules and qualify the conditioning cutoff.** Pivoting by the largest share of a whitened normal and naming the last qualifying equality in an infeasibility certificate remain open for review. The `1e-5` cutoff still limits which pins can be solved; since 2026-12-28 an unresolved pair no longer aborts the fit as contradictory, but ends the affected solve as `stopped`. The scaling choices from 2026-12-22 remain unapproved: a library tolerance factor of `1e-4`, accepting an answer within ten times the library target subject to the original-unit check, and treating a row whose coefficients cancel to `1e-12` of its sides as zero. Records: [008](curve-fit/08-constrained-minimum-and-solver-choice.md) and [009](curve-fit/09-comparisons-ladders-and-constrained-fits.md).

- **Decision — Decide whether the specification is brought in line with the accepted records.** The [toolkit specification](../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) was not edited: it still lists D3 to D9 and the notes as open, shows fixed knots in its example, asks for the largest violation on a finer grid for every constraint, names a computation error for a failed constrained solve, and does not list the published curve's knots, comparison outcomes and shared degrees of freedom, the outcome `solve_failed`, or the fields `binding_rows` and `knots` of a cohort's summary. The records and the crate's documentation state what is built. Decide whether the specification is updated, retired to an archive, or left as the proposal it was.

- **Evidence — The Huber scale and the weight rescaling have no independent reference.** The R loop the Huber fixture compares with follows the same written procedure; only the minimizer of the objective at the frozen threshold is independent, and it says nothing about the scale. The Kish rescaling is checked against its definition. An independent robust-regression implementation with a matching scale rule, or a published worked example, would qualify both. Records: [003](curve-fit/03-observation-weights.md), [004](curve-fit/04-huber-scale-threshold-and-reweighting.md).

- **Evidence — The fit is qualified on synthetic data only.** The identifiability threshold is calibrated on synthetic designs of up to sixty coefficients, and the iteration counts and burn-in table come from synthetic cohorts. Neither has been checked on real cohorts, whose knot placement, weight spread and contamination set the pivots and the solve counts. Records: [004](curve-fit/04-huber-scale-threshold-and-reweighting.md), [005](curve-fit/05-penalized-solve-and-identifiability.md).

- **Evidence — Serving has one independent reference, on one synthetic fit.** The served values are compared with base R's natural spline interpolation of an R fit, for one pooled cohort of five knots under the identity transform. The merge-tolerance table is one synthetic fit of four knots. Neither covers a transform other than identity, which the crate does not yet have, or knots far outside a cohort's data on real cohorts. Records: [006](curve-fit/06-tabulation-node-merge-and-serving.md).

- **Observed — Core's table has no typed column reader.** `TableEnvelope::column` finds a column by name. The curve-fit crate's `data.rs` reads a numeric or a text column, nullable or not, and reports a missing column, a wrong type, a null and a non-finite value by column and row. The statements crate reads its Monte Carlo path table in two places and the analytics crate checks its summary table in `validate_summary`; each matches on the column type itself, for one fixed layout. A typed reader in core would serve all three. Their error types and messages differ, so none was written in the reuse audit of 2026-12-13.

- **Observed — The scale's consistency factor is not the features crate's.** The Huber scale multiplies the weighted median absolute deviation by `1.4826`, the factor of the accepted rule and of R's `mad`. The features crate's robust z-score and Hampel filter multiply an unweighted, interpolated median absolute deviation by `1 / Phi^-1(0.75) = 1.482602218505602`. The factors differ by 1.5 parts in a million and the medians by definition, so neither crate uses the other's code and core holds neither. One shared factor would move every robust fit and its R fixture, or every robust feature. Record: [004](curve-fit/04-huber-scale-threshold-and-reweighting.md).

- **Observed — The specification's bound for a robust joint fit is not a constant above one.** The specification says a joint fit with no shared term equals the independent fits under a robust loss "to the stated multiple of the tolerance" and describes the multiple as above one. The two fits take the same reweighting steps and stop at different ones, so they differ by at most `rho / (1 - rho)` times the tolerance, with `rho` the contraction rate of the slowest cohort: below one for a fast loop and unbounded as `rho` approaches one. The crate's test measures `rho` and asserts that bound (0.501 and a multiple of 1.005 on its data, with 0.69 of the bound used). The specification's wording should state the bound in that form. Record: [007](curve-fit/07-joint-fits-and-shared-terms.md).

- **Evidence — A joint fit has one reference, of two cohorts and one shared effect.** The direct constrained solve in R covers the layout, the shared coding, the single entry of the shared penalty and the split of the degrees of freedom for two cohorts under squared loss. The per-cohort scale of the robust loop is compared with a second implementation of the same written procedure, as for the independent Huber fit. A shared spline has no reference beyond the crate's own pooled fit, and no fit of more than three cohorts is compared with anything. The pivot threshold was calibrated on single cohorts of up to sixty coefficients: it carries over to a joint matrix with no shared term, and is uncalibrated for one with a shared term, where one pivot decides every fitted cohort. The cost table is one unprofiled run on a loaded machine. Record: [007](curve-fit/07-joint-fits-and-shared-terms.md).

- **Evidence — The constrained minimum is qualified on 31 synthetic programs of its own, eleven equality programs through the hosts and four reference fits.** The checks are the conditions of optimality and an enumeration of active sets, both written in the crate's tests. An outside quadratic programming routine, R's `mgcv::pcls`, agrees on four programs built by fits, of at most 12 coefficients and 40 rows (2026-12-13, recorded with the evidence item of record 009 below); no published example was compared, and no outside solver saw an infeasible program, one near the pivot threshold or an equality grid denser than the spline. The comparison of native and wasm32 bits on the 31 programs predates the changes of 2026-12-13 to the equalities and was not repeated; after them, eleven programs with equalities gave the same bits and the same refusals through the Python and WASM hosts, from scripts that are not in the repository. The floor, the dependence threshold and the share of a certificate's weight that names a row are each the one value tried; the tolerance factor, the length the program is scaled to and the multiple of the target within which an answer is accepted (all 2026-12-22) were chosen among a few values on synthetic fits drawn by scripts that are not in the repository. Times are one unprofiled run on a loaded machine. The computation error that remains, for a program the library rejects, is raised by no test and no input is known to cause it. A wasm32 host without a JavaScript clock was not tried. Record: [008](curve-fit/08-constrained-minimum-and-solver-choice.md).

- **Evidence — Constrained fits have an outside reference on four synthetic cases, all on fixed grids.** On 2026-12-13 three cohorts held in order, one curve held rising, capped and pinned on two grids, and a Huber fit held rising were compared with R's `mgcv::pcls`: values, slacks and binding rows agree to a few parts in `1e13` and unique multipliers to three parts in `1e11`. Still without a reference: the stepped grid and its merge rule, the expansion of a ladder, a template with a level or a mix, a shared term under rows, and more than three cohorts, which are checked against direct evaluation of the served curves and against the unconstrained fit. Under the Huber loss the reference loop follows the same written procedure, the scale kept from the fit without rows included (note N13); only the barrier minimizer at the frozen threshold is independent, and it says nothing about that scale. The iteration counts are two synthetic designs; the rate at which the constrained reweighting contracts was counted and not derived, and close to the pivot threshold it needed 7,745 solves at a tolerance of `1e-10` where a well-conditioned design needs 33. Public Rust, Python and WASM tests exercise `row_outside_tolerance` with extreme pins and `stopped` with an unresolved close pair; no production cohort is qualified by these cases. An equality on a grid denser than the spline is checked against the constant curve it implies, not against an outside solver. Cost was measured at 5 and 20 cohorts on one machine, without a warm start. Record: [009](curve-fit/09-comparisons-ladders-and-constrained-fits.md).

- **Evidence — Knots chosen by support have no outside reference, and their stability is measured on one synthetic table.** The rule is checked against counts made by hand, and a fit on chosen knots is shown equal to the fixed-knot fit on the same knots, which carries the earlier reference evidence. No other implementation of the rule was compared. One row added or removed can keep or drop a knot, which changes the number of coefficients and the curve at once; leaving one row out of the golden's rows (2026-12-13) changed the kept knots in up to 7 of a cohort's 48 data sets, moved the curve then by four to fifteen times the median move of an unchanged set, and at a count of eight removed the curve in 8 data sets of each cohort. Real cohorts, and a change of more than one row, were not measured. The pivot threshold was calibrated on fixed-knot designs and not on chosen knots. Record: [010](curve-fit/10-support-based-knots.md).

## Arrow interchange

[Three accepted records](arrow-interchange/README.md). No active items.
The [adapter tests](../../../finstack-quant/arrow-interchange/src/lib.rs) cover
the UTF-8 byte limit, all twelve variants and metadata. The
[consumer tests](../../../finstack-quant-py/tests/test_arrow_interchange.py)
check exact monetary text, repeated streams and IPC restoration.
