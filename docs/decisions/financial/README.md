# Financial methodologies

A reference explains a method. A decision records why we use it, where it
applies, and what behavior callers can rely on.

**Audit date:** 2026-11-05. **Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

The current catalogue maps **2,155 Rust file entries** to **642 detailed methodology
records across 35 source scopes**. Scope ledgers distinguish original audit
fingerprints from later source-ownership additions. Accepted scopes are
identified below; remaining choices retain their stated Proposed or Draft status.

- [Shared financial conventions](conventions/README.md): units, defaults, missing data, monetary arithmetic, perspectives and clocks.
- [Methodology governance](governance/README.md): documentation policy and the [record template](governance/METHODOLOGY_TEMPLATE.md).
- [Algorithm follow-ups](FOLLOW_UPS.md): observed discrepancies, investigations, pending decisions and missing evidence.
- [Central follow-ups](../FOLLOW_UPS.md#financial-methodology-audit): cross-domain coordination.
- [Audit boundaries](AUDIT_BOUNDARY.md) and [canonical references](../../REFERENCES.md).

## Coverage

Each scope contains its calculation inventory, detailed records and source
ledger. Relevant ADRs live beside their owning catalogue; cross-family
overviews are linked from the other affected scopes. Shared policies live in
`conventions/` and `governance/`, which are not additional source-audit scopes.

| Scope and inventory | Calculations | Rust files | Detailed records | Source ledger |
| --- | --- | ---: | ---: | --- |
| [Core: dates, cashflows, money and conventions](core-conventions/README.md) | Day counts, calendars, schedules, FX dates/quotation, monetary representation, NPV/IRR, ratings | 57 | 20 | [Coverage](core-conventions/coverage.json) |
| [Core: numerical and expression methods](core-numerics/README.md) | Interpolation, roots/least squares, quadrature, matrix/correlation methods, distributions, statistics, RNGs, grids and expression evaluation | 64 | 26 | [Coverage](core-numerics/coverage.json) |
| [Core: market representations and transformations](core-market/README.md) | Discount/forward/hazard/CPI/price curves, volatility representations, FX quotes, shocks, rolls and market-state semantics | 60 | 22 | [Coverage](core-market/coverage.json) |
| [Cashflow construction and analysis](cashflows/README.md) | Schedule compilation, event ordering, fixed/floating/overnight coupons, PIK, amortization, fees, default/recovery, accrual and aggregation | 35 | 16 | [Coverage](cashflows/coverage.json) |
| [Models: analytic pricing, volatility and rates](models-analytic/README.md) | Closed forms, inverse volatility, Heston/rough Fourier, COS/jumps, SABR/SVI/local volatility, rate models and empirical term structures | 78 | 28 | [Coverage](models-analytic/coverage.json) |
| [Models: trees and finite differences](models-numerical/README.md) | CRR/LR, Ho–Lee/BDT/BK/HW, joint rates-credit lattices, grids/stencils, theta/ADI stepping, obstacles and PDE bridges | 53 | 17 | [Coverage](models-numerical/coverage.json) |
| [Models: simulation, payoffs and estimation](models-monte-carlo/README.md) | RNG/QMC, process-specific stepping, rough drivers, monitoring, path-dependent payoffs, regression/exercise, Greeks and uncertainty | 120 | 28 | [Coverage](models-monte-carlo/coverage.json) |
| [Models and valuations: credit and liquidity](models-and-valuations-credit/README.md) | Structural/intensity/default/recovery/prepayment models, copulas/correlation, loss distributions, liquidity, CDS/index/options/tranches and risk | 172 | 21 | [Coverage](models-and-valuations-credit/coverage.json) |
| [Valuations: shared framework and risk](valuations-framework/README.md) | Market/convention resolution, lifecycle, projection, listed products, model controls, risk bumps/recalibration, Greeks, historical risk and reporting | 162 | 21 | [Coverage](valuations-framework/coverage.json) |
| [Valuations: rates](valuations-rates/README.md) | Deposits/FRAs, swaps/basis/XCCY, futures, inflation, repo, CMS, vanilla/early-exercise rate options and their metrics | 126 | 17 | [Coverage](valuations-rates/coverage.json) |
| [Valuations: bonds](valuations-bonds/README.md) | Settlement/quotes, discount/hazard/tree/joint/Merton pricing, yield/spread/OAS inverses, exercise/return floors and bond risk/returns | 110 | 20 | [Coverage](valuations-bonds/coverage.json) |
| [Valuations: other fixed income](valuations-other-fixed-income/README.md) | Loans/revolvers, convertibles, inflation bonds, MBS/TBA/dollar rolls, futures and fixed-income TRS | 124 | 17 | [Coverage](valuations-other-fixed-income/coverage.json) |
| [Valuations: equity, property and composition](valuations-equity-and-composition/README.md) | Equity/options/path products, DCF/private equity, real estate, baskets, composite sizing/history and selected-model risk | 117 | 24 | [Coverage](valuations-equity-and-composition/coverage.json) |
| [Valuations: FX, commodity and exotic products](valuations-fx-and-exotics/README.md) | FX linear/option/barrier/touch/variance contracts; commodity curves/averages/options; Asian/barrier/lookback/range/snowball/TARN calculations | 157 | 22 | [Coverage](valuations-fx-and-exotics/coverage.json) |
| [Valuations: structured credit](valuations-structured-credit/README.md) | Statistical/instrument collateral, waterfall claims/triggers, servicing/recovery/reinvestment, stochastic pools/OAS, CMO and facilities | 135 | 22 | [Coverage](valuations-structured-credit/coverage.json) |
| [Calibration: orchestration, solvers and replay](calibration-framework/README.md) | Plan validation and dependencies, quote/build materialization, bootstrap/global solvers, acceptance/reporting, quote risk and recalibration | 57 | 23 | [Coverage](calibration-framework/coverage.json) |
| [Calibration: quotes and curve/smile targets](calibration-targets/README.md) | Discount/forward/hazard/CPI/XCCY curves, parametric term structures, SABR/SVI/swaption surfaces, base correlation and tail calibration | 25 | 17 | [Coverage](calibration-targets/coverage.json) |
| [Calibration: Hull–White and LMM](calibration-rate-models/README.md) | Contractual/synthetic option targets, scalar/piecewise Hull–White fits, objectives and schedules, LMM covariance and parameter fits | 12 | 9 | [Coverage](calibration-rate-models/coverage.json) |
| [Analytics](analytics/README.md) | Returns and windows, wealth/ratios, drawdowns and tail risk, rolling statistics, benchmarks/capture, regression and multifactor estimation | 23 | 15 | [Coverage](analytics/coverage.json) |
| [Statements: contracts, formulas and checks](statements-contracts/README.md) | Model and builder validation, DSL compilation, built-in financial metrics, input/registry conventions and statement checks | 36 | 16 | [Coverage](statements-contracts/coverage.json) |
| [Statements: evaluation, forecasting and adjustments](statements-evaluation/README.md) | Dependency/evaluation ordering, formula/time-series semantics, forecast sampling, periods/rollups, FX/capital integration and normalization | 28 | 15 | [Coverage](statements-evaluation/coverage.json) |
| [Statements: capital structure](statements-capital/README.md) | Dated debt and hedge flows, principal/PIK balances, residual schedules, funding/prepayment waterfalls and capital results | 19 | 11 | [Coverage](statements-capital/coverage.json) |
| [Statements analytics: valuation and analysis](statements-analytics-valuation/README.md) | Corporate/LBO valuation, comparable companies, goal seek and scenarios, backtesting/reports, scorecards and operating templates | 33 | 16 | [Coverage](statements-analytics-valuation/coverage.json) |
| [Statements analytics: credit and financial checks](statements-analytics-credit/README.md) | ECL/CECL projection/staging/reversion, credit measures, covenant adapters and financial consistency/reconciliation checks | 31 | 19 | [Coverage](statements-analytics-credit/coverage.json) |
| [Scenarios](scenarios/README.md) | Scenario composition and ordered execution, market, statement and instrument actions, carry, horizon attribution and replay | 57 | 17 | [Coverage](scenarios/coverage.json) |
| [Portfolio: execution, risk and aggregation](portfolio-execution/README.md) | State/dependency reuse, materialization and valuation, cashflows/FX/metrics, sensitivity/scenarios, margin aggregation and replay | 41 | 17 | [Coverage](portfolio-execution/coverage.json) |
| [Portfolio: attribution, allocation and optimization](portfolio-attribution/README.md) | Attribution composition, Brinson/fixed-income/factor/excess-return analysis, return measures, allocation, optimization and factor aggregation | 23 | 17 | [Coverage](portfolio-attribution/coverage.json) |
| [Attribution: instrument P&L decomposition](attribution/README.md) | Waterfall/parallel/Taylor/metric attribution, factor shocks and interactions, carry/roll, cashflow/FX translation and reconciliation | 29 | 16 | [Coverage](attribution/coverage.json) |
| [Margin: collateral and initial margin](margin-collateral-im/README.md) | SIMM/schedule/CCP calculations, CSA/variation-margin and collateral rules, registry versions and tabular sensitivity contracts | 32 | 22 | [Coverage](margin-collateral-im/coverage.json) |
| [Margin: regulatory risk and XVA](margin-regulatory-xva/README.md) | SA-CCR stages, FRTB sensitivities/curvature/default/residual risk, CVA/DVA/FVA/MVA integration and exposure profiles | 29 | 23 | [Coverage](margin-regulatory-xva/coverage.json) |
| [Factor models](factor/README.md) | Matching and factor identity, covariance/PSD handling, risk/tail allocations, credit-factor calibration and forecasts, decomposition and validation | 54 | 19 | [Coverage](factor/coverage.json) |
| [Covenants](covenants/README.md) | Metric/window resolution, threshold amendments, waiver/cure and consequence state, deterministic/stochastic forecasts and reporting | 21 | 13 | [Coverage](covenants/coverage.json) |
| [Panel features](features/README.md) | Panel indexing and pipelines, cross-sectional transforms/weights, time-series windows and moments, regression and multivariate transforms | 10 | 23 | [Coverage](features/coverage.json) |
| [Curve fitting](curve-fit/README.md) | Penalized additive curve fits: natural cubic knot-value spline and curvature penalty, sum-to-zero categorical coding, raw and Kish-rescaled weights, Huber reweighting, checked dense solve with an identifiability gate, tabulation and serving of the published curve, joint fits with shared terms, the constrained minimum of a solved problem by a library solver, comparisons and ladders over grids with the fit under their rows, knots chosen for each cohort by the support of its rows (Accepted 2026-12-13, [USD choices and qualification](curve-fit/qualification.md) 2027-01-01) | 24 | 10 | [Coverage](curve-fit/coverage.json) |
| [Arrow interchange](arrow-interchange/README.md) | Tabular type/schema mapping, typed-array conversion, null/nonfinite behavior, metadata and record-batch validation | 1 | 3 | [Coverage](arrow-interchange/coverage.json) |

The current ledgers classify **1,571 algorithm-bearing**, **405 support**,
**174 dedicated test**, and **5 generated** Rust files. These counts include
ownership changes since the audit. Each scope's `coverage.json` links every source to its records or
explains its non-algorithm responsibility. A source can implement several
choices; several sources can implement one coherent choice. File counts are
coverage evidence, not a measure of financial correctness.

## Existing financial conventions

These accepted records constrain methodology decisions within their stated
scope; they do not independently adopt every implementation that uses the
convention.

| Record | Accepted scope |
| --- | --- |
| [0007](conventions/0007-units-and-sign-conventions.md) | Financial units and signs are public contracts. |
| [0008](conventions/0008-financial-defaults-and-cagr.md) | Explicit financial defaults; dated-window CAGR uses Actual/365 Fixed. |
| [0009](conventions/0009-missing-and-invalid-data.md) | Distinguish invalid inputs, permitted gaps, and undefined results. |
| [0010](valuations-framework/0010-metric-identifiers.md) | Preserve metric identity and attribution. |
| [0011](valuations-bonds/0011-bond-cs01-without-hazard-curve.md) | Supported no-hazard bond CS01 (including qualified fixed-strip option-bearing bonds) uses instrument-keyed settlement z-spread bump-and-reprice (reconciled 2027-01-01). |
| [0020](conventions/0020-numerical-representation-and-rounding.md) | Distinguish model numerics, monetary precision, and explicit rounding. |
| [0044](conventions/0044-financial-perspectives-and-boundary-conversions.md) | Name financial perspectives and convert explicitly; retain the dividend magnitude default with an explicit signed alternative, and distinguish total collateral from its components. Implementation and regulatory qualification remain open. |
| [0045](conventions/0045-financial-clocks-and-date-boundaries.md) | Preserve separate clocks, explicit volatility mapping, dated-use/variance and publication-eligibility requirements. Operation-specific defaults and implementation/verification remain separately owned. |
| [Core market: discount sources and rate extraction](core-market/discount-evaluation.md#accepted-decision-explicit-discount-sources-and-checked-rate-extraction) | Complete explicit clock/style/tail, normalized positive-pillar/signed-query, negative-rate admission, fallible relative/zero/interval/analytic-local-rate and strict state/host package. |
| [Core market: index projection factors](core-market/forward-projection.md#accepted-decision-explicit-index-projection-factors-and-contractual-rates) | Complete positive-factor source, authoritative index association, resolved index-period growth/contractual accrual, removal of seed/grid/mean inference and strict caller/state/host package. |
| [Core market: rate shocks and conditioning](core-market/rate-shocks.md#accepted-decision-explicit-zero-rate-shocks-and-dated-conditioning) | Complete additive continuous-zero shock, explicit units/exact bucket geometry, retained complete evaluator and original-clock dated conditioning package. |
| [Core market: intensity and default probabilities](core-market/hazard-survival.md#accepted-decision-explicit-intensity-sources-and-local-probability-evaluation) | Complete strict ending-intensity source, explicit clock, local survival/default integration, probability-versus-finite-J range, no cap/origin repair and dated conditioning package. |
| [Core market: CDS quotes, hazard risk and recovery](core-market/hazard-quotes-and-risk.md#accepted-decision-explicit-cds-observations-hazard-risk-and-recovery) | Complete removal of ambiguous quote/triangle views, explicit observations/pricing, direct intensity versus quote-recalibrated risk, exact targets and separate recovery operations. |
| [Core market: construction records and replay](core-market/calibration-provenance.md#accepted-decision-lossless-construction-records-and-request-time-replay-qualification) | Complete lossless effective history, calibration-owned semantics, atomic quote bindings, explicit source/target dependencies and request-time replay qualification. |
| [Core market: NS/NSS analytic factors](core-market/parametric-discount.md#accepted-decision-validated-nsnss-sources-and-analytic-factor-queries) | Complete validated NS/NSS parameter/source, explicit clock/domain, stable coefficient-aware evaluation, analytic trait queries and retained-model conditioning/overlay package. |
| [Core market: quoted levels and price parameters](core-market/price-curves.md#accepted-decision-explicit-level-pillars-and-parameter-shocks) | Complete explicit quoted-level source without spot anchoring, checked units/domains, native/relative source-parameter risk and original-clock frozen reuse. |
| [Core market: dated zero-rate differences](core-market/basis-spreads.md#accepted-decision-source-derived-dated-zero-rate-differences) | Complete standalone basis-curve/byproduct removal, explicit dated source-pair/common-clock diagnostic, checked log arithmetic and source-versus-quote-risk boundaries. |
| [Core market: CPI sources and annual parameter risk](core-market/inflation-projection.md#accepted-decision-explicit-cpi-levels-and-anchored-annual-parameter-shocks) | Complete explicit positive anchored CPI source, checked source-clock growth, stable original-anchor annual-parameter shocks and frozen absolute dated reuse; remove core lag/implicit indexation conveniences. |
| [Core market: monthly CPI fixings and knowledge](core-market/inflation-observations.md#accepted-decision-exact-monthly-fixing-snapshots-and-explicit-availability) | Complete exact monthly fixing snapshots, explicit version/knowledge cutoff and actual-versus-expected release facts, raw observed-source semantics and shared contractual reference resolution. |
| [Core market: scalars, series and exact fixings](core-market/scalar-series-and-fixings.md#accepted-decision-validated-values-literal-sampling-and-qualified-exact-fixings) | Complete validated scalar owner, strict explicit sampled series, native/factor transforms and exact observed-index/CMS fixing identity with publication qualification and fixing-history bump refusal. |
| [Core market: identified cash dividends](core-market/dividend-events.md#accepted-decision-identified-cash-per-share-events-with-explicit-dates) | Complete cash-only per-share event source, explicit identity/ex/pay dates and underlying/share/currency basis, immutable reuse and qualified financial adapters; remove stock/yield event variants. |
| [Core market: volatility grids and sigma risk](core-market/volatility-grids-and-shocks.md#accepted-decision-explicit-annual-volatility-sources-and-exact-grid-shocks) | Complete explicit quote/axis/clock grid, positive expiry and convention domains, native sigma shocks with exact targets, zero admission and exact scoped scratch restoration. |
| [Core: actual-day conventions](core-conventions/001-actual-day-counts.md#accepted-decision-actual-day-conventions) | Complete explicit seven-variant formula, AFB interpretation, Bus252 count/context, validation, signed/zero and numerical/error package. |
| [Core: coupon-dependent day counts](core-conventions/002-coupon-context-day-counts.md#accepted-decision-coupon-context-day-counts) | Complete explicit contained ICMA reference/frequency, schedule-owned stub composition, ISDA end-year ACT/365L and context/tenor/host boundary package. |
| [Core: synthetic day counts](core-conventions/003-thirty360.md#accepted-decision-synthetic-day-count-conventions) | Complete five-variant 30/360 selection/formulas, explicit termination status, canonical interval API, signed/zero and numerical/error package. |
| [Core: holiday engine](core-conventions/004-holiday-engine.md#accepted-decision-holiday-engine-and-data-boundaries) | Complete rule/nominal-year/transform semantics, fallible coverage boundaries, exact cache equivalence, strict frozen inputs and provenance package. |
| [Core: jurisdiction calendars](core-conventions/005-jurisdiction-calendars.md#accepted-decision-jurisdiction-calendar-purposes-and-coverage) | Complete purpose/coverage/correction package for all 28 audited IDs: 26 retained, generic CME/mainland-banking IDs retired, bounded annual-data/forecast permissions and legal epochs. |
| [Core: rolling and joint calendars](core-conventions/006-business-day-adjustments.md#accepted-decision-rolling-and-joint-calendar-conventions) | Complete explicit selection, six roll definitions, checked unbounded-by-100 search, identity/offset/count and strict joint/error/persistence package. |
| [Core: tenor and date arithmetic](core-conventions/007-tenor-date-arithmetic.md#accepted-decision-tenor-and-date-arithmetic-conventions) | Complete unit-preserving tenor/technical limits, checked calendar/completed-month arithmetic, explicit rolling/context, named approximations, nominal payment/compounding boundaries, epoch and host-domain package. |
| [Core: schedule grids and events](core-conventions/008-schedule-generation.md#accepted-decision-schedule-grids-events-and-failure-boundaries) | Complete explicit anchored grid/stub/EOM/IMM selection, CDS-mode removal, separate payment/fixing recipes, strict atomic failure, final-output limit, nominal-reference and validated state/host package. |
| [Core: unadjusted roll dates](core-conventions/009-contractual-roll-dates.md#accepted-decision-unadjusted-roll-dates-and-product-boundaries) | Complete all-month/quarterly/semiannual lattice, strict/inclusive search, option-expiry-helper removal and date/error/host package. |
| [Core: published SIFMA settlement](core-conventions/010-sifma-settlement.md#accepted-decision-published-settlement-dates-classes-and-coverage) | Complete explicit-class exact/strict-next lookup, required-data errors, unmodified Settlement cells, estimator/class-inference removal and frozen coverage/provenance/refresh/host package. |
| [Core: FX quote and value-date conventions](core-conventions/011-fx-date-and-quote-conventions.md#accepted-decision-explicit-fx-quote-metadata-and-value-dates) | Complete ordered explicit quote/pip metadata, checked reciprocal, generic spot/default-lag removal and explicit-calendar Natural/conditional business-EOM forward-date package. |
| [Core: monetary precision, rounding and currency identity](core-conventions/012-money-decimal-precision.md#accepted-decision-monetary-precision-rounding-and-currency-identity) | Complete exact admission/wire, shortest-text float conversion, exact sums, bounded transform/model-view accuracy, explicit financial rounding, Decimal-rate FX and alphabetic currency/frozen metadata package. |
| [Core: FX resolution, state and shocks](core-conventions/013-fx-resolution-and-shocks.md#accepted-decision-fx-resolution-state-and-relative-shocks) | Complete explicit point-policy/routing, average-policy removal, scoped authority, directed cache, missing-only fallback, coherent complete snapshots, atomic fresh restoration and frozen directional pair-shock package. |
| [Core: reporting periods, fiscal context and LTM](core-conventions/014-fiscal-periods-ltm.md#accepted-decision-reporting-periods-fiscal-context-and-ltm-windows) | Complete Gregorian/fiscal partitions, explicit context, strict grammar/stepping/total ordering, separate statistical factors, validated state and reporting-period/calendar-day LTM with exact completeness and weekly exclusion. |
| [Core: cash settlement, principal effects and accrual](core-conventions/015-cashflow-semantics.md#accepted-decision-cash-settlement-principal-effects-and-accrual-metadata) | Complete cash-only amount/zero-cash noncash representation, explicit paired balance effects/dates, exhaustive kinds/predicates, complete single-slice context, immutable validated state and faithful event/cash export package. |
| [Core: dated NPV and continuous discounting](core-conventions/016-discounting.md#accepted-decision-dated-npv-selection-arithmetic-and-continuous-discounting) | Complete explicit same-day/input/empty/zero selection, source-owned dated factors, strict numeric failures, 012 Money arithmetic, ordered checked scalar compensation and positive continuous flat-factor package with stated accuracy/currency limits. |
| [Core: IRR/XIRR timing, eligibility and acceptance](core-conventions/017-irr.md#accepted-decision-irr-and-xirr-timing-eligibility-and-numerical-acceptance) | Complete per-period/fixed-ACT365F return, canonical rounded date-netting, one-switch eligibility, guess removal, finite log-bracket/shared Brent and common finite rate/residual package with explicit numerical/product limits. |
| [Core: Rate and Bps units/admission](core-conventions/018-rate-units.md#accepted-decision-rate-and-bps-units-admission-and-precision) | Complete finite model Rate/exact whole-i32 Bps, checked fractional unit conversion, single-final text admission, quantizer removal, exact integer division, truthful display and host/wire/product-boundary package. Reconciled 2026-11-08 in core, hosts and the term-loan step-up consumer. |
| [Core: generic ratings and explicit scorecard scales](core-conventions/019-credit-ratings.md#accepted-decision-generic-ratings-and-explicit-scorecard-scales) | Complete NR-outside-quality/strict-symbol/default-marker package, fallible Moody rendering, removal of numeric defaults/fallbacks and explicit immutable custom scale snapshots with complete bands, self-membership, strict references and validated state. |
| [Core: barrier classification and conditional payment timing](core-conventions/020-barrier-classification.md#accepted-decision-barrier-classification-touch-and-conditional-payment-timing) | Complete explicit relevant choices/default removal, exact inclusive eligible-observation touch, direction/history/conditional entitlement/settlement separation and strict wire/host/consumer-boundary package. |
| [Core numerics: explicit compounding and periodic spreads](core-numerics/compounding.md#accepted-decision-explicit-compounding-conversion-and-periodic-spreads) | Complete explicit convention/integer-frequency, fallible finite-domain/time-zero/limiting conversion, stable direct log calculation, instantaneous versus finite spread semantics, periodic z-helper identities and strict precision/wire/host/caller-boundary package. |
| [Core numerics: validated scalar interpolation](core-numerics/value-interpolation.md#accepted-decision-validated-scalar-interpolation-and-boundary-semantics) | Complete one-owned-API, explicit Linear/LogLinear/PCHIP and Flat/Extend/Error policy, no gap floor/ValidationPolicy, exact knots/derivative sides, stable fallible arithmetic, strict restored state and helper-removal/owner-constant package. |
| [Core numerics: natural/Hagan-West interpolation](core-numerics/forward-interpolation.md#accepted-decision-natural-log-discount-and-hagan-west-interpolation) | Complete fixed natural log-discount spline/scaled solve and unsmoothed uncollared Hagan-West, exact region/axis semantics, actual one-sided derivatives, source-anchored tails and stable checked state/evaluation package with explicit continuity/positivity/precision/owner limits. |
| [Core numerics: checked quadrature](core-numerics/quadrature.md#accepted-decision-checked-quadrature-budgets-and-measures) | Complete fixed/adaptive/scalar/pair/Gaussian/grid definitions, fallible callbacks, oriented finite integrals, independent absolute component budgets/global estimator gates, depth/evaluation limits, stable checked arithmetic, explicit measures/provenance and true-error/owner limits. |
| [Core numerics: checked Brent solving and bounded search](core-numerics/brent-root.md#accepted-decision-checked-brent-solving-and-bounded-search) | Complete canonical fallible callback, explicit validated controls/search, ordered finite sampling, deterministic expansion, stable coordinate termination/work diagnostics and separate financial acceptance package. |
| [Core numerics: checked damped least squares and outcomes](core-numerics/levenberg-marquardt.md#accepted-decision-checked-damped-least-squares-and-outcomes) | Complete augmented pivoted-QR step, explicit residual/step/attempt controls, fallible residual/Jacobian and checked derivative/norm/scaling/resource contracts, honest outcome/work diagnostics and separate financial acceptance package. |
| [Core numerics: checked matrix factors, solves and correlation admission](core-numerics/matrix-factorization.md#accepted-decision-checked-matrix-factors-solves-and-correlation-admission) | Complete exact-symmetry, positive-pivot/nonzero-diagonal solve, explicitly truncated generic PSD, original shock ordering, strict correlation structure, bounded sorted eigen and checked arithmetic/error/host package. |
| [Core numerics: explicit nearest-correlation projection and repair limits](core-numerics/nearest-correlation.md#accepted-decision-explicit-nearest-correlation-projection-and-repair-limits) | Complete unweighted Higham/Dykstra projection, finite-input preprocessing, six explicit controls, three stopping tests/strict numerical admission, original-input distance refusal and separate financial permission/provenance package. |
| [Core numerics: checked sums, moments, quantiles and mean uncertainty](core-numerics/sample-statistics.md#accepted-decision-checked-sums-moments-quantiles-and-mean-uncertainty) | Complete ordered checked aggregation, explicit Result/Option availability, shifted/scaled atomic centered state/exact counts, normalized paired ratios, checked R7/filters and explicit-alpha Student-t package. |
| [Core numerics: explicit log returns and realized variance](core-numerics/realized-variance.md#accepted-decision-explicit-log-returns-and-realized-variance) | Complete checked positive-price/log transforms, explicit method/annualization, all-bar anchored OHLC coverage, precise range/YZ variants and availability, nonnegative stable arithmetic and separate product/host/schema boundaries. |
| [Core numerics: checked scaled-identity covariance shrinkage](core-numerics/covariance-shrinkage.md#accepted-decision-checked-scaled-identity-covariance-shrinkage) | Complete centered population/Frobenius estimator, genuine ties/cap, stable centering/mixed-scale moments/complement, checked result/errors and existing host/credit-owner reconciliation package. |
| [Core numerics: checked special functions and distribution domains](core-numerics/distribution-functions.md#accepted-decision-checked-special-functions-and-distribution-domains) | Complete checked scalar domains/extended limits, positive-real log-Gamma, stable normal/log-tail evaluation, bounded private Student-t beta machinery, truthful errors/precision and coordinated host/caller ownership package. |
| [Core numerics: checked full binomial probability mass](core-numerics/binomial-mass.md#accepted-decision-checked-full-binomial-probability-mass) | Complete strict-domain/one-million-trial resource, exact-mode/FMA relative recurrence, compensated normalization/mass gate, scratch/error and Rust-only/conditional-credit ownership package. |
| [Core numerics: checked beta and Gamma sampling](core-numerics/beta-gamma-sampling.md#accepted-decision-checked-beta-and-gamma-sampling) | Complete shape/RNG/zero contract, stable bounded MT acceptance and deferred component ratio, smaller-tail restoration, truthful failures/state advancement and Rust-only/model-owner package. |
| [Core numerics: checked chi-squared log-tail inversion](core-numerics/chi-squared-inversion.md#accepted-decision-checked-chi-squared-log-tail-inversion) | Complete closed-endpoint/interior numerical domain, bounded preserved-log Gamma kernels, stable normalizers/bracket/shared Brent, actual-returned-positive-quantile tail gate and Rust-only/copula-owner package. |
| [Core numerics: strict correlated Bernoulli laws](core-numerics/correlated-bernoulli.md#accepted-decision-strict-correlated-bernoulli-laws) | Complete required-nullable correlation/strict feasibility, preserved cell/conditional/sampling geometry, qualified numerical views, canonical getters/hosts and separate financial/multivariate ownership package. |
| [Core numerics: checked random draws, bridge and Poisson counts](core-numerics/pseudorandom-and-bridge.md#accepted-decision-checked-random-draws-bridge-and-poisson-counts) | Complete explicit PCG/grid, checked reflected transform/fallible cached normals, capped stable bridge, bounded u64 Poisson inverse and complete caller/owner reconciliation package. |
| [Core numerics: finite-period Sobol points and prefix hash scrambling](core-numerics/sobol-sequences.md#accepted-decision-finite-period-sobol-points-and-prefix-hash-scrambling) | Complete fixed direction/order and explicit seed, honest deterministic net versus randomization, exact midpoint/normal limits, checked finite-period state/buffers, adapter removal and Rust-only/estimator-owner package. |
| [Core numerics: checked fractional increment covariance](core-numerics/fractional-covariance.md#accepted-decision-checked-fractional-increment-covariance) | Complete unit-normalized typed-Hurst, validated interval/grid, stable direct/touching/scaled general arithmetic with explicit cancellation refusal, atomic mirrored covariance and caller/schema/financial-owner package. |
| [Core numerics: checked simulation grids and exact event knots](core-numerics/time-grids.md#accepted-decision-checked-simulation-grids-and-exact-event-knots) | Complete canonical-knot/actual-dt, explicit-count/zero-grid, exact event/lookup, checked access/resources, honest uniform-layout and financial-snapping removal/caller/host ownership package. |
| [Core numerics: checked piecewise coefficients and exponential integration](core-numerics/piecewise-coefficients.md#accepted-decision-checked-piecewise-coefficients-and-exponential-integration) | Complete right-continuous validated coefficient/query state, exact zero identities without deadbands, sign-stable analytic kernel/deferred scales/positive-total accumulation and OU/Hull–White/tree/host error-chain/financial-owner package. |
| [Core numerics: checked scalar expressions and decimal quantization](core-numerics/expression-evaluation.md#accepted-decision-checked-scalar-expressions-missing-values-and-decimal-quantization) | Complete bounded eager DAG/static syntax, explicit exact rows, NaN-only missing/three-valued logic/invalid-math errors, exact binary-input rational quantization/checked clamp and caller/statements/host/financial-owner package. |
| [Core numerics: explicit config, local tolerances and producer metadata](core-numerics/rounding-and-config.md#accepted-decision-explicit-rounding-config-local-tolerances-and-producer-metadata) | Complete accepted-Money config/snapshot reconciliation, retired global-zero authority with owner-local comparisons, fixed embedded validation and optional actual-producer metadata without request overlays, plus host/replay qualification. |
| [Core numerics: strict numeric wire and canonical content identity](core-numerics/numeric-wire-and-canonical.md#accepted-decision-strict-numeric-wire-and-canonical-content-identity) | Complete symmetric count/exact Decimal/strict date/sentinel boundaries, checked finite variants, independent version axes, UTF-8/serialized c2 byte identity, duplicate/private-token/lossy-ingress rejection, bounded single-pass SHA-256 and actual host/cache reconciliation. |
| [Core numerics: bounded contracts, validation and diagnostics](core-numerics/contracts-and-diagnostics.md#accepted-decision-bounded-contract-loading-validation-and-diagnostics) | Complete bounded/lossless loading and owner validation, guarded fatal reports/pointers, exact Money/recovery/registry/table boundaries, nullable/exact host exports, bounded hints/causes/traces, ordered execution and fail-closed lock package. |
| [Core numerics: canonical schemas, compact views and publication](core-numerics/schema-publication.md#accepted-decision-canonical-schemas-compact-views-and-bounded-publication) | Complete explicit2020-12 original-graph/offline-corpus, exact-example/identity, deterministic owned staged publication, description-only compact replacement and bounded root-context validation/report package. |
| [Cashflows: contractual periods, calendars and day-count context](cashflows/01-schedule-periods.md#accepted-decision-contractual-periods-calendars-and-day-count-context) | The period builder retains nominal references, accrual dates, reset dates and payment dates separately. |
| [Cashflows: coupon and payment program compilation](cashflows/02-program-compilation.md#accepted-decision-coupon-and-payment-program-compilation) | The compiler validates program windows and applies the innermost payment split. A rejected edit leaves the builder unchanged. |
| [Cashflows: dated opening principal, signed cash and atomic event phases](cashflows/03-principal-and-emission-order.md#accepted-decision-dated-opening-principal-signed-cash-and-atomic-event-phases) | Principal events carry signed cash and dated balance changes. Replay applies same-day changes together. |
| [Cashflows: explicit amortization laws and live-balance installments](cashflows/04-amortization.md#accepted-decision-explicit-amortization-laws-live-balance-installments-and-monetary-boundaries) | Installments use live balances and contractual payment dates. Unfunded targets fail explicitly. |
| [Cashflows: parent-coupon accrual, exact splits and capitalization](cashflows/05-coupon-cash-and-pik.md#accepted-decision-parent-coupon-accrual-exact-splits-and-capitalization) | Each parent coupon allocates cash once and capitalizes the residual on its economic end date. |
| [Cashflows: resolved term observations and exact rate controls](cashflows/06-floating-rate-projection.md#accepted-decision-resolved-term-observations-exact-rate-controls-and-strict-failures) | Term coupons resolve the observed index separately from the projection curve and apply rate controls in order. |
| [Cashflows: overnight blocks, cumulative growth and parent allocation](cashflows/07-overnight-compounding.md#accepted-decision-resolved-overnight-blocks-cumulative-growth-and-parent-allocation) | An observation shift keeps one conversion factor for the full coupon across paydowns. |
| [Cashflows: parent-bound floating replay and full settlement](cashflows/08-floating-replay.md#accepted-decision-parent-bound-replay-exact-full-settlement-and-explicit-timing-ownership) | Replay retains parent observations and checks the requested interval against that parent. |
| [Cashflows: explicit fee parents, exact amounts and literal tier selection](cashflows/09-fees.md#accepted-decision-explicit-fee-parents-exact-amounts-and-literal-tier-selection) | Fees use their own periods, balance bases and explicit tier boundaries. |
| [Cashflows: checked mortality and prepayment assumptions](cashflows/10-prepayment-and-mortality.md#accepted-decision-checked-monthly-mortality-explicit-model-clocks-and-benchmark-boundaries) | Prepayment models validate monthly mortality, age, lockout, vector tails and depletion. |
| [Cashflows: explicit default targets, strict capacity and recovery authority](cashflows/11-default-and-recovery-assumptions.md#accepted-decision-explicit-default-targets-strict-capacity-and-one-recovery-authority) | Default targets check available capacity. Recovery uses one source and an explicit lag. |
| [Cashflows: complete schedules, balances and explicit cash views](cashflows/12-schedule-lifecycle.md#accepted-decision-validated-complete-schedules-explicit-balances-and-separate-cash-views) | Tracked schedules declare opening stock and coverage. Settlement views preserve separate economic dates. |
| [Cashflows: cash-coupon quotation and inclusive first-ex boundaries](cashflows/13-accrued-interest.md#accepted-decision-original-parent-cash-quotation-and-inclusive-first-ex-dates) | Accrued cash uses the original parent and includes the first ex-coupon date in the ex period. |
| [Cashflows: exact nominal reporting and explicit repayment life](cashflows/14-aggregation-and-life.md#accepted-decision-exact-nominal-reporting-and-explicit-repayment-life) | Nominal totals retain currency and period boundaries. Repayment life can be unavailable. |
| [Cashflows: product-owned credit valuation and qualified PV reporting](cashflows/15-credit-adjusted-pv.md#accepted-decision-product-owned-credit-valuation-and-qualified-pv-reporting) | Products own credit cashflow assumptions and valuation. Reporting distinguishes nominal cash from discounted value. |
| [Cashflows: qualified hypothetical fixing materialization](cashflows/16-fixing-materialization.md#accepted-decision-qualified-hypothetical-fixing-materialization) | Materialized projections preserve hypothetical provenance and reject conflicting observations. |
| [Analytic models: checked spot BSM prices and native Greeks](models-analytic/spot-vanilla-and-greeks.md#accepted-decision-checked-spot-prices-native-derivatives-and-explicit-composite-results) | Complete checked constant-coefficient spot pricing, explicit boundary price/whole-Greek availability, native derivative units and stable error semantics, guarded state and explicit composite calculation with actual product/host/UI reconciliation. Accepted2026-11-09; runtime and independent complete-path qualification remain open. |
| [Analytic models: unit forward prices and native model Greeks](models-analytic/forward-normal-shifted.md#accepted-decision-unit-forward-prices-and-native-model-greek-bundles) | Complete common unit-price/Greek scale for Black, normal and shifted models, preserved original displacement/payoff, checked singular availability and output-range limits, with product-owned multipliers and actual consumer/calibration/host/UI reconciliation. Accepted2026-11-09; runtime and independent complete-path qualification remain open. |
| [Analytic models: explicit bounded volatility inversion](models-analytic/implied-volatility-solvers.md#accepted-decision-explicit-bounded-model-inversion-and-paired-premium-acceptance) | One checked model inverse with native premium units, strict bounds, explicit Brent controls, two final premium checks and coordinated consumer reconciliation. Accepted 2026-11-10. Runtime and independent qualification remain open. |
| [Analytic models: discrete Asian pricing](models-analytic/asian-moments.md#accepted-decision-for-discrete-asian-pricing) | Checked observed and projected fixing slots, prepared expectations and independent payment discount, exact geometric pricing and future-only arithmetic moment matching with dated consumer reconciliation. Accepted 2026-11-10. Runtime and independent qualification remain open. |
| [Analytic models: continuous barrier premiums and cash](models-analytic/barriers-and-rebates.md#accepted-decision-for-continuous-barrier-premiums-and-cash) | Checked direct hit/survival premiums, independent tails, explicit conditional cash timing and scaled bounded first-passage integration with dated history and outstanding cash ownership. Accepted 2026-11-10. Runtime and independent qualification remain open. |
| [Analytic models: continuous lookback premiums](models-analytic/lookback-extrema.md#accepted-decision-for-continuous-lookback-premiums) | Checked fixed/floating payoffs with qualified extrema, explicit net carry and independent discount, positive reflection assembly and exact carry limits with dated consumer reconciliation. Accepted 2026-11-10. Runtime and independent qualification remain open. |
| [Analytic models: fixed-conversion quanto pricing](models-analytic/quanto-drift.md#accepted-decision-for-fixed-conversion-quanto-premiums) | Checked prepared foreign carry and payout discount, explicit ordered FX orientation and scaled covariance, pre-conversion premium and dated cash ownership. Accepted 2026-11-10. Runtime and independent qualification remain open. |
| [Analytic models: checked Heston transform](models-analytic/heston-characteristic-function.md#accepted-decision-for-the-checked-heston-transform) | Immutable checked Heston parameters, inclusive Feller diagnostic, two normalized real-frequency contours, decaying affine logarithm and exact limits. Accepted 2026-11-10. Runtime and independent qualification remain open. |
| [Analytic models: bounded Heston Fourier pricing](models-analytic/heston-fourier-integration.md#accepted-decision-for-bounded-heston-fourier-pricing) | Checked scalar expiry, deterministic and stochastic prices with normalized OTM inversion, analytic truncation enclosure, bounded mesh work and explicit time-value resolution. Accepted 2026-11-10. Runtime and independent qualification remain open. |
| [Analytics: explicit frequency](analytics/01-panels-windows-and-wire.md#accepted-decision-explicit-observation-frequency) | Caller-supplied observation frequency for annualized risk; no date-index inference. |
| [Analytics: explicit tail confidence](analytics/01-panels-windows-and-wire.md#accepted-decision-explicit-tail-confidence) | Caller-supplied finite `0.5 < c < 1` for tail metrics and affected summaries, without an implicit 95% default. |
| [Analytics: panels, windows, wire and summary](analytics/01-panels-windows-and-wire.md#accepted-decision-panels-windows-wire-and-summary) | Complete actual valuation-grid admission, explicit context/unit selection, atomic active windows, validated state/wire and fixed-summary inputs, provenance and result/failure contract. |
| [Analytics: terminal losses](analytics/02-wealth-and-annualization.md#accepted-decision-terminal-investment-losses) | Exact terminal wipeouts and the supported nonnegative-wealth return domain. |
| [Analytics: cash rates](analytics/02-wealth-and-annualization.md#accepted-decision-cash-rates) | Explicit annual effective decimal cash wherever used, geometric period conversion and explicit validation errors. |
| [Analytics: wealth, means and dated growth](analytics/02-wealth-and-annualization.md#accepted-decision-wealth-means-cagr-relative-wealth-and-cash-series) | Complete compounding/means, empty/terminal outcomes, actual dated CAGR/context, relative positive-benchmark domain, paired dates, aligned annual-effective cash and requested-result numerical contract. |
| [Analytics: calendar grouping, lookbacks and win-loss statistics](analytics/03-periods-lookbacks-and-win-loss.md#accepted-decision-calendar-grouping-lookbacks-and-win-loss-statistics) | Complete explicit bucket-frequency, partial/occupied calendar-fiscal grouping, observed streaks, dated lookback coverage, conditional means, profit-factor/CPC/loss-normalized Kelly and numerical/wire contract. |
| [Analytics: insufficient history and zero risk](analytics/04-return-risk-ratios.md#accepted-decision-insufficient-history-and-zero-risk) | Distinct unavailable sample risk, measured zero risk, undefined reward/risk `0/0` and valid signed infinities. |
| [Analytics: volatility and Sharpe](analytics/04-return-risk-ratios.md#accepted-decision-sample-volatility-and-sharpe) | Sample SD, arithmetic excess-return Sharpe and unadjusted square-root frequency scaling, with stated aggregation limits. |
| [Analytics: explicit MAR](analytics/04-return-risk-ratios.md#accepted-decision-explicit-per-observation-mar) | Caller-supplied per-observation MAR for Sortino, rolling Sortino, downside deviation and affected summaries. |
| [Analytics: downside deviation and Sortino](analytics/04-return-risk-ratios.md#accepted-decision-downside-deviation-and-sortino) | All-observation downside denominator, frequency scaling and estimator-specific sample/zero-downside outcomes. |
| [Analytics: Omega](analytics/04-return-risk-ratios.md#accepted-decision-empirical-omega-and-explicit-threshold) | Empirical unannualized gain/shortfall ratio with explicit finite per-observation threshold and defined boundary outcomes. |
| [Analytics: gain-to-pain](analytics/04-return-risk-ratios.md#accepted-decision-arithmetic-gain-to-pain) | Arithmetic net return sum divided by negative-return magnitudes, without annualization, and explicit zero-loss outcomes. |
| [Analytics: modified Sharpe](analytics/04-return-risk-ratios.md#accepted-decision-observation-period-modified-sharpe) | Observation-period excess numerator, total-return CF loss denominator, no annualization, and estimator-specific availability/error rules. |
| [Analytics: standalone scalar domains and numerical failures](analytics/04-return-risk-ratios.md#accepted-decision-standalone-scalar-domains-and-numerical-failures) | Complete standalone total-investment domain, any-finite MAR, validation order, stable requested scalar evaluation, genuine zero-risk and calculation-error contract. |
| [Analytics: drawdown paths and episodes](analytics/05-drawdown-paths-and-episodes.md#accepted-decision-drawdown-paths-and-episodes) | Complete rebased drawdown path, scalar measures, strict episode recovery, dates/durations, nullable availability, selection and metadata-removal package. |
| [Analytics: drawdown reward and CDaR](analytics/06-drawdown-reward-and-cdar.md#accepted-decision-drawdown-reward-and-cdar) | Complete seven-metric package, with explicit Sterling count, return-observation-normalized all-episode modified Burke, endpoint weighting, CDaR and availability/error rules. |
| [Analytics: signed tail outputs](analytics/07-historical-tail-risk.md#accepted-decision-signed-tail-outputs) | Signed decimal-return VaR/ES without absolute values or a zero floor; nonpositive CDaR and distinct modified-Sharpe availability. |
| [Analytics: historical VaR and ES](analytics/07-historical-tail-risk.md#accepted-decision-historical-var-and-fractional-empirical-es) | R-7 interpolated VaR paired with exact fractional empirical ES, explicitly using different finite-sample conventions. |
| [Analytics: historical availability](analytics/07-historical-tail-risk.md#accepted-decision-historical-availability-and-small-tails) | Any nonempty valid return sample, undefined for empty history, and no hard tail-count cutoff; computability does not qualify accuracy. |
| [Analytics: tail ratio](analytics/07-historical-tail-risk.md#accepted-decision-empirical-tail-ratio) | Unannualized R-7 quantile magnitude ratio for nonempty history, with exact-zero outcomes and explicit same-sign interpretation limits. |
| [Analytics: historical-tail numerical evaluation and failures](analytics/07-historical-tail-risk.md#accepted-decision-historical-tail-numerical-evaluation-and-failures) | Complete rank/mass residuals, scaled R-7/ES, empirical support, joint tail-ratio evaluation, requested-output representability and error propagation. |
| [0033: Analytics tail-method selection](analytics/0033-value-at-risk-method-selection.md#accepted-decision-fixed-historical-tail-selection) | Fixed historical scalar/summary VaR and ES, with Gaussian/CF as explicit alternatives and no automatic substitution. |
| [Analytics: reported moments](analytics/08-moments-gaussian-and-cornish-fisher.md#accepted-decision-reported-skewness-and-excess-kurtosis) | Fisher-adjusted Type 2 skewness/excess kurtosis; three/four observations and positive variance required, otherwise undefined. |
| [Analytics: CF plug-in](analytics/08-moments-gaussian-and-cornish-fisher.md#accepted-decision-classical-plug-in-cf) | Classical quantile approximation using sample mean/SD and Type 2 shape coefficients, with availability checks and no moment-matching calibration. |
| [Analytics: CF ordering](analytics/08-moments-gaussian-and-cornish-fisher.md#accepted-decision-global-cf-quantile-ordering) | Global analytic quantile-ordering check, finite requested estimate and explicit rejection without automatic repair or substitution. |
| [Analytics: tail horizons](analytics/08-moments-gaussian-and-cornish-fisher.md#accepted-decision-observation-period-horizons) | Whole observation periods, omitted horizon one, additive i.i.d. scaling and explicit invalid-horizon errors; historical estimates stay native-period. |
| [Analytics: Gaussian VaR availability](analytics/08-moments-gaussian-and-cornish-fisher.md#accepted-decision-gaussian-var-availability-and-failures) | Two-return minimum, sample variance, constant-history point-mass quantiles and explicit numerical-failure errors after request validation. |
| [Analytics: model support, numerical evaluation and exact horizons](analytics/08-moments-gaussian-and-cornish-fisher.md#accepted-decision-model-support-numerical-evaluation-and-exact-horizons) | Complete unbounded/additive model-output interpretation, scaled requested-output refinement, exact shared horizon counts, same-polynomial global gate and error propagation. |
| [Analytics: rolling return-risk calculations](analytics/09-rolling-return-risk.md#accepted-decision-rolling-return-risk-calculations) | Complete explicit count-window, output/date, estimator, terminal-loss, numerical-rebuild, availability and failure package for four rolling metrics. |
| [Analytics: single-factor benchmark regression](analytics/10-benchmark-regression.md#accepted-decision-single-factor-benchmark-regression) | Complete intercept OLS/alignment, field-wise point/uncertainty availability, Jensen alpha, fit, fixed 95% interval and numerical/error package. |
| [Analytics: benchmark-relative metrics](analytics/11-benchmark-relative-metrics.md#accepted-decision-benchmark-relative-metrics) | Complete paired-span TE/IR, strict batting/capture populations, signed geometric capture, Treynor, absolute M-squared, availability and numerical/error package. |
| [Analytics: rolling alpha and beta](analytics/12-rolling-regression.md#accepted-decision-rolling-alpha-and-beta) | Complete explicit-window paired OLS/Jensen point estimates, dated availability, terminal-history, numerical-rebuild/error and validated result-carrier contract. |
| [Analytics: multifactor regression](analytics/13-multifactor-regression.md#accepted-decision-multifactor-regression) | Complete canonical raw OLS/Total-only panel adapter, explicit return interpretation, factor alignment, field-wise availability, residual risk, invariance and numerical/result contract. |
| [Analytics: normalized SVD and constrained regression](analytics/14-svd-and-constrained-regression.md#accepted-decision-normalized-svd-and-constrained-regression) | Complete roundoff-based full-rank SVD, bounded/scaled computation, unweighted single holdings identity, weighted-gross closure, final optimality and numerical-error contract. |
| [Analytics: common-sample Pearson correlation](analytics/15-correlation-alignment-and-repair.md#accepted-decision-common-sample-pearson-correlation) | Complete common-sample Pearson, all-column availability, singular-PSD acceptance, bounded numerical normalization, repair/flag removal and compact validated provenance contract. |

The linked analytics scopes were accepted on 2026-11-06–2026-11-07, with exact
dates in their owning sections. They complete methodology adoption for all
15 analytics records. Their 2026-11-08 implementation and bounded
[validation evidence](analytics/README.md#implementation-evidence) are recorded
separately; other financial catalogues retain their separately stated statuses.

Statements waterfall prepayments were made opt-in on 2026-11-15. The default
stack covers fees, interest, scheduled principal and equity. Each prepayment
requires an explicit priority and sizing input in a capital structure composed
of term loans and revolvers. [STATEMENTS-CAPITAL-001](statements-capital/01-instrument-construction.md#accepted-decision-for-opt-in-waterfall-prepayments).

Explicit bond and swap construction was accepted on 2026-11-15. Callers
construct instruments through canonical Valuations with authored terms or a
deliberately selected qualified dated convention, then attach them through
`add_debt` or `addDebt`. The four Statements helpers are removed and their
callers reconciled; attachment and replay are qualified. [STATEMENTS-CAPITAL-001](statements-capital/01-instrument-construction.md#accepted-decision-for-explicit-bond-and-swap-construction).

Statements per-instrument coupon netting was accepted on 2026-11-15.
Signed coupon settlements net within each instrument and reporting period.
Expense and income are summed separately across instruments, and positive net
expense supplies the scheduled Interest claim. [STATEMENTS-CAPITAL-002](statements-capital/02-cashflow-classification.md#accepted-decision-for-per-instrument-coupon-netting).

Separate Statements distress reporting was accepted on 2026-11-15. It keeps
identified signed distress settlements visible outside scheduled debt service
and recognizes explicit company-liability changes on their economic dates.
Implementation remains pending. [STATEMENTS-CAPITAL-002](statements-capital/02-cashflow-classification.md#accepted-decision-for-separate-distress-reporting).

The full Statements cashflow classification contract was accepted on
2026-11-15. It covers period admission, native currency and source perspective,
dated cash and principal effects, and contract-based fee and hedge
classification. Period admission, the stated perspective, exhaustive signed
classification, separate dated distress cash, fee rebates, repayment refunds
and separate funding proceeds are implemented and qualified;
company-perspective schedules, hedge settlement cash, distress totals and
ledger qualification remain.
[STATEMENTS-CAPITAL-002](statements-capital/02-cashflow-classification.md#accepted-decision-for-period-admission-and-cashflow-classification).

Statements opening principal reconciliation was accepted on 2026-11-15. The
canonical debt schedule and stateful ledger must agree at the same economic
boundary and currency before calculating debt service for carried debt.
It is implemented and qualified: a mismatch is an error and nothing is rescaled. [STATEMENTS-CAPITAL-003](statements-capital/03-funding-and-balances.md#accepted-decision-for-opening-principal-reconciliation).

Statements contractual accrued cash interest was accepted on 2026-11-15. It
covers interest earned through period close and due afterward. Overdue arrears
and issue-discount amortization are reported separately from this measure.
It is implemented and qualified on the instrument's own earning terms, with
arrears reported as `interest_arrears`. [STATEMENTS-CAPITAL-003](statements-capital/03-funding-and-balances.md#accepted-decision-for-contractual-accrued-cash-interest).

The Statements dated principal contract was accepted on 2026-11-15. It covers
stable dated claims, separate reporting of economic principal and unsettled
payments, advance reserves, scheduled principal priority and exact atomic
reconciliation. It is implemented and qualified; exact payment sizing belongs
to the waterfall allocation contract.
[STATEMENTS-CAPITAL-004](statements-capital/04-dated-principal.md#accepted-decision-for-dated-principal-claims).

The Statements residual coupon rebuilding contract was accepted on 2026-11-15.
It uses canonical terms to rebuild affected coupon parents, principal and fees
after dated balance changes while preserving earned interest, settled cash and
dated claims. It is implemented and qualified: term loans and revolvers
recompile their schedules from the waterfall's dated principal postings.
[STATEMENTS-CAPITAL-005](statements-capital/05-residual-coupons.md#accepted-decision-for-residual-coupon-rebuilding).

The Statements waterfall allocation and conservation contract was accepted on
2026-11-15. It covers pre-debt-service cash, priority and seniority, exact or
authorized-quantum payments, arrears, and terminal distributions or retained
cash. It is implemented and qualified, with the currency minor unit as the
payment quantum.
[STATEMENTS-CAPITAL-006](statements-capital/06-priority-allocation.md#accepted-decision-for-waterfall-cash-allocation-and-conservation).

The Statements prepayment and ECF sweep contract was accepted on 2026-11-15.
It covers explicit agreement terms and eligible facilities, dated sizing,
payment limits and requested, paid and unpaid reporting. The same-period
contract is implemented and qualified; the separately elected measurement,
trigger, payment and principal-effective dates remain open.
[STATEMENTS-CAPITAL-007](statements-capital/07-prepayments-and-ecf.md#accepted-decision-for-agreement-defined-prepayments-and-ecf-sweeps).

The Statements PIK election and carried-claims contract was accepted on
2026-11-15. It covers contractual coupon elections, threshold and duration
rules, dated capitalization, separate arrears and atomic replay.
The modeled forecast exercise is implemented and qualified; notice dates,
amendments and authorized capitalization of arrears remain open.
[STATEMENTS-CAPITAL-008](statements-capital/08-pik-and-carry-state.md#accepted-decision-for-contractual-pik-elections-and-carried-claims).

The Statements capital reporting and FX contract was accepted on 2026-11-15.
It covers native and consolidated views, explicit period-close FX, component
totals, exact chronological exports and atomic period replacement.
It is implemented and qualified, including exact-decimal table exports and
typed host accessors. The capital contracts are also reconciled to
independent hand ledgers over eight quarters and across dated FX.
[STATEMENTS-CAPITAL-009](statements-capital/09-reporting-and-fx.md#accepted-decision-for-capital-reporting-and-fx).

The Statements model timeline, explicit value and readiness contract was
accepted on 2026-11-15. It covers canonical reporting plans, typed observations,
missing cells and the common validation boundary for runnable models.
It is implemented and qualified.
[STATEMENTS-CONTRACTS-001](statements-contracts/01-model-timeline-and-values.md#accepted-decision-for-model-timelines-values-and-readiness).

The Statements authoring, import and observation availability contract was
accepted on 2026-11-15. It covers named atomic edits, validated period-label
imports, dated publication snapshots and full-snapshot mode. It is
implemented and qualified.
[STATEMENTS-CONTRACTS-002](statements-contracts/02-authoring-and-availability.md#accepted-decision-for-authoring-imports-and-observation-availability).

The Statements typed forecast and validation staging contract was accepted
on 2026-11-15. It covers explicit method parameters, shared static checks,
runtime history and horizon checks, and exact stochastic seeds.
The typed specification, static and runtime checks and exact seeds
are implemented and qualified; since 2026-12-11 a JavaScript seed is its
decimal wire text and a `bigint` is rejected.
[STATEMENTS-CONTRACTS-003](statements-contracts/03-forecast-parameter-contract.md#accepted-decision-for-typed-forecasts-and-validation-staging).

The Statements formula grammar and dispatch contract was accepted on
2026-11-15. It covers canonical syntax and rendering, shared identifiers,
checked signatures and bounded validation of text and caller-built trees.
These are implemented and qualified, including the typed `cs` selectors.
[STATEMENTS-CONTRACTS-004](statements-contracts/04-dsl-syntax-and-lowering.md#accepted-decision-for-formula-grammar-function-dispatch-and-ast-validation).

The Statements formula units and currency contract was accepted on
2026-11-15. It covers resolved dimensions, monetary and scalar operations,
decimal scales, the forecast boundary and capital reporting currencies.
Unit resolution, the unit rules and the capital reporting scopes are
implemented and qualified; exact monetary arithmetic remains pending.
[STATEMENTS-CONTRACTS-005](statements-contracts/05-currency-dimensions.md#accepted-decision-for-formula-units-and-currency).

The Statements metric registry and model import contract was accepted on
2026-11-15. It covers atomic registration, pinned formula bindings,
historical dependencies, same-period cycle checks and atomic model import.
It is implemented and qualified across Rust, Python and WASM.
[STATEMENTS-CONTRACTS-006](statements-contracts/06-registry-and-dependencies.md#accepted-decision-for-metric-registration-and-dependencies).

The Statements bundled earnings and margin contract was accepted on
2026-11-15. It covers reported costs, the included D&A add-back, signed
expenses, revenue eligibility and recomputed ratios at coarser periods.
It is implemented and qualified across Rust, Python and WASM.
[STATEMENTS-CONTRACTS-007](statements-contracts/07-earnings-and-margins.md#accepted-decision-for-reported-cost-earnings-and-margins).

The Statements bundled leverage and coverage contract was accepted on
2026-11-15. It covers gross debt, reported-cost EBITDA, complete TTM windows,
positive denominators and scheduled cash service on contractual due dates.
It is implemented and qualified.
[STATEMENTS-CONTRACTS-008](statements-contracts/08-leverage-and-coverage.md#accepted-decision-for-bundled-leverage-and-coverage).

The Statements bundled period returns contract was accepted on 2026-11-15.
It covers same-period earnings, average comparable capital, explicit
operating tax and invested capital, and coarser-period recomputation.
It is implemented and qualified; ROIC reads the explicit `operating_tax` and
`operating_invested_capital` inputs.
[STATEMENTS-CONTRACTS-009](statements-contracts/09-returns-on-capital.md#accepted-decision-for-bundled-period-returns-on-capital).

The Statements balance-sheet articulation contract was accepted on
2026-11-15. It covers disjoint account groups, checked arithmetic,
explicit tolerance and completeness at every model close.
It is implemented and qualified.
[STATEMENTS-CONTRACTS-010](statements-contracts/10-balance-sheet-articulation.md#accepted-decision-for-balance-sheet-articulation).

The Statements cash roll-forward and component reconciliation contract was
accepted on 2026-11-15. It covers first-period opening cash, sourced adjustments,
independent component checks and complete comparisons across periods.
It is implemented and qualified.
[STATEMENTS-CONTRACTS-011](statements-contracts/11-cash-reconciliation.md#accepted-decision-for-cash-roll-forward-and-component-reconciliation).

The Statements retained-earnings reconciliation contract was accepted on
2026-11-15. It covers dated opening balances, same-scope net income, dividend
signs, direct movements and completeness. It is implemented and
qualified.
[STATEMENTS-CONTRACTS-012](statements-contracts/12-retained-earnings-reconciliation.md#accepted-decision-for-retained-earnings-reconciliation).

The Statements data-quality contract was accepted on 2026-11-15. It covers
required observation scope, missing and unavailable values, invalid inputs
and advisory sign diagnostics. It is implemented and qualified.
[STATEMENTS-CONTRACTS-013](statements-contracts/13-data-quality-checks.md#accepted-decision-for-data-quality-coverage-and-validity).

The Statements numerical comparison and check-suite contract was accepted on
2026-11-15. It covers typed tolerances, unfiltered coverage verdicts, advisory
filters, ordered suites and supplied-result provenance.
The tolerance rule, four-state verdicts, advisory-only filters, unique ordered
identifiers, compatible merges, verified result provenance, typed comparison
values and coverage findings in the analytics checks are implemented and
qualified.
[STATEMENTS-CONTRACTS-014](statements-contracts/14-comparison-and-suite-policy.md#accepted-decision-for-numerical-comparisons-and-check-suites).

The Statements formula-check contract was accepted on 2026-11-15.
It covers explicit modes and scope, typed residual comparisons, eligibility,
lazy observation consumption and execution errors. It is implemented and
qualified; the residual and its tolerance are recorded as floats until
comparison values are typed.
[STATEMENTS-CONTRACTS-015](statements-contracts/15-formula-checks.md#accepted-decision-for-formula-checks-and-coverage).

The Statements wire admission, schema and error contract was accepted on
2026-11-15. It covers bounded loading, exact wire values, validated model
identity, canonical schemas and structured errors. It is reconciled and
qualified across Rust, Python and WASM on one shared document set.
[STATEMENTS-CONTRACTS-016](statements-contracts/16-wire-schema-and-errors.md#accepted-decision-for-statements-wire-admission-schemas-and-errors).

The Statements dependency graph, cell precedence and prepared evaluation
contract was accepted on 2026-11-15. It covers closed dependencies, distinct
mask states, explicit snapshots, forecast eligibility and checked plan reuse.
Cell states, dependency edges, plan reuse, published run provenance and the
check suite at finalization are implemented and qualified.
[STATEMENTS-EVALUATION-001](statements-evaluation/01-graph-precedence-and-prepared-plans.md#accepted-decision-for-dependency-graphs-cell-precedence-and-prepared-evaluation).

The Statements scalar formulas and unavailable-value contract was accepted on
2026-11-15. It covers checked arithmetic, exact comparisons, lazy Boolean
controls, complete aggregates, rounding and explicit annualization.
It is implemented and qualified across Rust, Python and WASM.
[STATEMENTS-EVALUATION-002](statements-evaluation/02-scalar-formulas-and-undefined-values.md#accepted-decision-for-scalar-formulas-and-unavailable-values).

The Statements historical offsets, growth and reporting-window contract was
accepted on 2026-11-15. It covers exact calendar offsets, signed changes,
Actual/365 Fixed dated growth and complete additive windows. It is
implemented and qualified across Rust, Python and WASM.
[STATEMENTS-EVALUATION-003](statements-evaluation/03-temporal-operators-and-period-windows.md#accepted-decision-for-historical-offsets-growth-and-reporting-windows).

The Statements historical statistics and EWM contract was accepted on
2026-11-15. It covers canonical slot windows, available samples, exact
rank ties, cumulative prefixes and slot-based EWM decay.
It is implemented and qualified across Rust, Python and WASM.
[STATEMENTS-EVALUATION-004](statements-evaluation/04-historical-statistics-and-ewm.md#accepted-decision-for-historical-statistics-and-ewm).

The Statements forecast segment, anchoring and bounds contract was accepted
on 2026-11-15. It covers one forecast suffix per node and run or path,
method-specific anchors and history, and output-only bounds.
The suffix, the start level or preceding-slot base, the typed unavailable
forecast and recorded output clipping are implemented and qualified.
[STATEMENTS-EVALUATION-005](statements-evaluation/05-forecast-segments-and-bounds.md#accepted-decision-for-forecast-segments-anchoring-and-output-bounds).

The Statements deterministic forecast and fade contract was accepted on
2026-11-15. It covers signed per-slot growth, keyed carry, stable fade
domains and validation on empty horizons. It is implemented and
qualified.
[STATEMENTS-EVALUATION-006](statements-evaluation/06-deterministic-forecasts-and-fades.md#accepted-decision-for-deterministic-forecasts-and-fades).

The Statements stochastic forecast kernel contract was accepted on
2026-11-15. It covers checked per-step kernels, unclipped lognormal
restoration, explicit bootstrap and versioned PCG64 replay. It is
implemented and qualified; recording the stream version on a Monte Carlo
result is tracked with the Monte Carlo contract.
[STATEMENTS-EVALUATION-007](statements-evaluation/07-stochastic-forecast-kernels.md#accepted-decision-for-stochastic-forecast-kernels-and-replay).

The Statements latent one-peer correlation contract was accepted on
2026-11-15. It covers active Monte Carlo eligibility, exact zero and endpoint
behavior, deterministic peer ordering and latent-shock replay. It is
implemented and qualified; the reason on a follower whose peer is unavailable
is qualified with typed Monte Carlo samples.
[STATEMENTS-EVALUATION-008](statements-evaluation/08-correlated-shocks.md#accepted-decision-for-latent-one-peer-correlation).

The Statements trend extrapolation contract was accepted on 2026-11-15.
It covers aligned supplied history, centered linear trend, damped Holt
and centered moving-average forecasts. It is implemented and qualified.
[STATEMENTS-EVALUATION-009](statements-evaluation/09-trend-extrapolation.md#accepted-decision-for-trend-extrapolation).

The Statements seasonal decomposition and projection contract was accepted
on 2026-11-15. It covers aligned seasonal history, centered trend estimates,
additive and multiplicative phase effects and per-slot projection.
It is implemented and qualified.
[STATEMENTS-EVALUATION-010](statements-evaluation/10-seasonal-decomposition.md#accepted-decision-for-seasonal-decomposition-and-projection).

The Statements Monte Carlo path, quantile and breach contract was accepted on
2026-11-15. It covers bounded complete paths, typed metric samples, exact R-7
quantiles, path export and strict-upper breach probability.
It is implemented and qualified, with one entry point that takes the
evaluation context.
[STATEMENTS-EVALUATION-011](statements-evaluation/11-monte-carlo-evaluation.md#accepted-decision-for-monte-carlo-paths-quantiles-and-breach-probabilities).

The Statements capital-state orchestration contract was accepted on
2026-11-15. It covers dated obligations, dependency validation, one waterfall
allocation, native and consolidated reporting, and atomic period snapshots.
It is implemented and qualified.
[STATEMENTS-EVALUATION-012](statements-evaluation/12-capital-state-orchestration.md#accepted-decision-for-capital-state-orchestration-and-period-snapshots).

The Statements typed result and export contract was accepted on 2026-11-15.
It covers exact money, distinct cell states, long and wide tables,
dated anchors, pricing admission and replay provenance.
It is implemented and qualified across Rust, Python and WASM.
[STATEMENTS-EVALUATION-013](statements-evaluation/13-result-units-and-exports.md#accepted-decision-for-typed-results-and-exports).

The Statements period rollup contract was accepted on 2026-11-15. It covers
explicit methods, complete coarser periods, typed flow sums, closing cells,
formula reevaluation and source provenance.
It is implemented and qualified, including check suites over a rolled result.
[STATEMENTS-EVALUATION-014](statements-evaluation/14-period-rollup.md#accepted-decision-for-period-rollup).

The Statements normalization bridge contract was accepted on 2026-11-15.
It covers ordered signed adjustments, individual caps, checked bridge
arithmetic and separate publication of adjusted metrics.
It is implemented and qualified across Rust, Python and WASM.
[STATEMENTS-EVALUATION-015](statements-evaluation/15-normalization-adjustments.md#accepted-decision-for-normalization-bridges).

The Statements corporate DCF contract was accepted on 2026-11-15. It covers
valuation-date and statement-snapshot admission, eligible forecast cashflows,
an explicit terminal basis, WACC, the equity bridge and pricing provenance.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-01](statements-analytics-valuation/01-corporate-dcf.md#accepted-decision-for-statements-corporate-dcf).

The Statements DCF sensitivity contract was accepted on 2026-11-15.
It covers a verified baseline, explicit independent shocks, endpoint
availability and ranking of complete enterprise-value ranges.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-02](statements-analytics-valuation/02-dcf-sensitivity.md#accepted-decision-for-statements-dcf-sensitivity).

The Statements LBO contract was accepted on 2026-11-15. It covers dated
transaction and earnings inputs, checked sponsor funding, the exit equity
bridge, funded and implied MOIC, and required-check coverage.
Independent qualification remains pending.
[STATEMENTS-ANALYTICS-VALUATION-03](statements-analytics-valuation/03-lbo.md#accepted-decision-for-statements-lbo-funding-and-returns).

The Statements corporate-analysis and typed reporting contract was accepted
on 2026-11-15. It covers explicit analysis selection, check coverage, matched
LTV and debt-to-EV, complete TTM ratios and consistent typed report values.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-04](statements-analytics-valuation/04-analysis-reports-units.md#accepted-decision-for-corporate-analysis-and-typed-reporting).

The Statements comparable-company population, multiples and statistics
contract was accepted on 2026-11-15. It covers peer admission, matched dates
and bases, eleven canonical metrics, coverage and matched-peer regression.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-05](statements-analytics-valuation/05-comps-population-statistics.md#accepted-decision-for-comparable-company-populations-and-statistics).

The Statements comparable-company scoring contract was accepted on 2026-11-15.
It covers explicit dimensions and directions, sample residual scores,
composite weight coverage and fit diagnostics.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-06](statements-analytics-valuation/06-comps-scoring.md#accepted-decision-for-comparable-company-scoring).

The Statements goal-seek contract was accepted on 2026-11-15. It covers a
selected forecast assumption, explicit bounded solving, typed forward
verification and replay evidence.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-07](statements-analytics-valuation/07-goal-seek.md#accepted-decision-for-statements-goal-seek).

The Statements forecast-error contract was accepted on 2026-11-15. It
covers as-issued forecast pairing, checked equal-weight errors, exact-zero
denominator rules and per-metric coverage.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-08](statements-analytics-valuation/08-forecast-errors.md#accepted-decision-for-forecast-error-pairing-and-metrics).

The Statements scenario inheritance and comparison contract was accepted
on 2026-11-15. It covers validated overrides, root-to-child cell precedence,
fresh evaluation and explicit typed baselines.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-09](statements-analytics-valuation/09-scenario-inheritance.md#accepted-decision-for-scenario-inheritance-and-comparisons).

The Statements sensitivity and tornado contract was accepted on 2026-11-15.
It covers verified baselines, distinct typed levels, bounded evaluation
and tornado ranking by complete tested responses.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-10](statements-analytics-valuation/10-sensitivity-grids.md#accepted-decision-for-statement-sensitivity-grids-and-tornado-reports).

The Statements variance and additive bridge contract was accepted on
2026-11-15. It covers matched typed inputs, signed changes, ordered
nonoverlapping components and coverage-aware residuals.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-11](statements-analytics-valuation/11-variance-bridges.md#accepted-decision-for-statement-variances-and-additive-bridges).

The Statements dependency traversal and formula explanation contract was
accepted on 2026-11-15. It covers validated graph relationships, original run
provenance, time-aware operands and explicit trace completeness.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-12](statements-analytics-valuation/12-dependency-explanations.md#accepted-decision-for-dependency-traversal-and-formula-explanations).

The Statements account roll-forward and articulation contract was accepted on
2026-11-15. It covers typed movements, checked opening continuity and closing
balances, explicitly selected articulation, and coverage-based verdicts.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-13](statements-analytics-valuation/13-corkscrew.md#accepted-decision-for-account-roll-forwards-and-articulation).

The Statements credit-scorecard contract was accepted on 2026-11-15. It
covers verified inputs and explicit scales, typed scoreable bands, weight
coverage and complete minimum-rating gates.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-14](statements-analytics-valuation/14-credit-scorecards.md#accepted-decision-for-credit-scorecard-bands-and-coverage).

The Statements roll-forward and vintage template contract was accepted on
2026-11-15. It covers validation before node insertion, typed openings and
movements, checked convolution and explicit cohort coverage.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-15](statements-analytics-valuation/15-recurrence-templates.md#accepted-decision-for-roll-forward-and-vintage-templates).

The Statements lease projection and unlevered property statement contract was
accepted on 2026-11-15. It covers calendar-slot lease timing, renewal and
concession attribution, typed property cashflows and validated node insertion.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-VALUATION-16](statements-analytics-valuation/16-real-estate-templates.md#accepted-decision-for-lease-projections-and-property-statements).

The Statements mapped check-suite contract was accepted on 2026-11-15. It
covers full and scoped three-statement reviews, explicit credit checks and
screening thresholds, preserved LBO thresholds and coverage-based gates.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-01](statements-analytics-credit/01-suite-selection.md#accepted-decision-for-mapped-check-suites-and-coverage).

The Statements stock-flow reconciliation contract was accepted on 2026-11-15.
It covers cash CapEx, net PPE, paid dividends and operating working capital,
with explicit adjustments and typed comparisons.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-02](statements-analytics-credit/02-stock-flow-reconciliation.md#accepted-decision-for-stock-flow-reconciliations).

The Statements interest-reconciliation contract was accepted on 2026-11-15.
It covers explicit direct recognition or advisory balance-based estimates,
required coverage and typed comparisons.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-03](statements-analytics-credit/03-interest-reconciliation.md#accepted-decision-for-interest-reconciliation-and-estimates).

The Statements period-change screening contract was accepted on 2026-11-15.
It covers signed change relative to prior magnitude, verified adjacency,
explicit forecast transitions and inclusive period bounds.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-04](statements-analytics-credit/04-growth-plausibility.md#accepted-decision-for-signed-period-change-relative-to-prior-magnitude).

The Statements effective-tax-rate screening contract was accepted on
2026-11-15. It covers signed recognized tax expense, a positive pretax
denominator, sourced informational bounds and explicit inapplicability.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-05](statements-analytics-credit/05-tax-plausibility.md#accepted-decision-for-informational-effective-tax-rates).

The Statements leverage and coverage screening contract was accepted on
2026-11-15. It covers bundled TTM metrics, named custom checks, explicit
nested thresholds and per-period coverage.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-06](statements-analytics-credit/06-leverage-and-coverage.md#accepted-decision-for-bundled-ttm-leverage-and-coverage-checks).

The Statements liquidity runway contract was accepted on 2026-11-15.
It covers spendable cash, signed cash use, supported month conversions,
immediate shortfalls and explicit threshold outcomes.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-07](statements-analytics-credit/07-liquidity-runway.md#accepted-decision-for-liquidity-runway-in-reporting-months).

The Statements sequential credit signals contract was accepted on 2026-11-15.
It covers negative FCF streaks, strict adverse transitions, gap handling,
forecast boundary policy and explicit thresholds.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-08](statements-analytics-credit/08-sequential-credit-signals.md#accepted-decision-for-negative-fcf-streaks-and-adverse-trends).

The Statements capital structure summary contract was accepted on 2026-11-15.
It covers period-end economic principal, native and consolidated amounts,
through-rank ratios, final maturity grouping and exact currency-tagged reporting.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-09](statements-analytics-credit/09-capital-structure-summary.md#accepted-decision-for-capital-structure-summaries-and-maturity-walls).

The Statements instrument credit context contract was accepted on 2026-11-15.
It covers verified instrument ratios, selected debt-service bases, dated
collateral and valuation references, and observed and full-path minima.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-10](statements-analytics-credit/10-credit-context.md#accepted-decision-for-instrument-credit-ratios-and-path-coverage).

The Statements covenant adapter contract was accepted on 2026-11-15. It
covers verified observations, exact fiscal or calendar test dates, elected
forecast periods, distinct applicability results and read-only delegation.
Implemented, reconciled, and closed on 2026-12-28.
[STATEMENTS-ANALYTICS-CREDIT-11](statements-analytics-credit/11-covenant-statement-adapter.md#accepted-decision-for-verified-statement-covenant-assessments).

The Statements exposure and cumulative default probability contract was
accepted on 2026-11-15. It covers an explicit EAD basis, sourced LGD and
discount assumptions, anchored schedules and cumulative PD, and interval
and conditional probabilities.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-12](statements-analytics-credit/12-ecl-exposure-and-pd.md#accepted-decision-for-exposure-and-cumulative-default-inputs).

The Statements impairment staging and cure contract was accepted on
2026-11-15. It covers matched conditional default comparisons, explicit
triggers, default priority and separate dated probation for stage transitions.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-13](statements-analytics-credit/13-ecl-staging.md#accepted-decision-for-impairment-staging-and-cure).

The Statements impairment policy selection contract was accepted on
2026-11-15. It covers exact immutable revisions, reporting-date and cutoff
eligibility, method-level validation, named overrides and replay provenance.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-14](statements-analytics-credit/14-ecl-policy-defaults.md#accepted-decision-for-resolved-impairment-policy-snapshots).

The Statements stage-specific impairment measurement contract was accepted
on 2026-11-15. It covers performing horizons and knot-aligned buckets,
explicit LGD, dated Stage 3 recovery and currency and policy provenance.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-15](statements-analytics-credit/15-ecl-bucket-measurement.md#accepted-decision-for-stage-specific-impairment-measurement).

The Statements impairment scenario weighting contract was accepted on
2026-11-15. It covers shared verified inputs, exact weights, scenario LGD
or recovery evidence, and complete aggregate coverage with per-scenario
provenance. Implementation reconciliation and independent qualification
remain pending.
[STATEMENTS-ANALYTICS-CREDIT-16](statements-analytics-credit/16-ecl-scenario-weighting.md#accepted-decision-for-weighted-impairment-scenarios).

The Statements lifetime CECL forecast and reversion contract was accepted
on 2026-11-15. It covers explicit historical hazard and forecast inputs,
fixed-lookback reversion, survival across boundaries and direct impaired
recovery evidence. Implementation reconciliation and independent
qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-17](statements-analytics-credit/17-cecl-forecast-reversion.md#accepted-decision-for-lifetime-cecl-forecast-and-reversion).

The Statements WARM exposure-years contract was accepted on 2026-11-15. It
covers verified performing-pool eligibility, a sourced annual net loss rate,
knot-aligned exposure-years and undiscounted measurement.
Implementation reconciliation and independent qualification remain pending.
[STATEMENTS-ANALYTICS-CREDIT-18](statements-analytics-credit/18-cecl-warm.md#accepted-decision-for-warm-exposure-years-and-annual-loss-rates).

The [invariant-to-decision map](../INVARIANT_MAP.md) records the detailed
cross-crate conventions covered by these decisions. The methodology record table
shows the status and scope of each model-selection overview.

## Methodology records

All 68 core decisions are accepted. The inventories preserve the November
audit. The December review retired three stale entries and closed the
remaining 41 core items. The records link the implementation and describe
what the checks establish.

| Core scope | Accepted records | Open items |
| --- | ---: | ---: |
| [Conventions](core-conventions/README.md) | 20 | [0](FOLLOW_UPS.md#core-conventions) |
| [Numerics](core-numerics/README.md) | 26 | [0](FOLLOW_UPS.md#core-numerics) |
| [Market data](core-market/README.md) | 22 | [0](FOLLOW_UPS.md#core-market-data) |

On 2026-12-30 the core suite passed 2,534 tests with one skipped. All four
Arrow tests passed. Product-specific models, settlement choices and
calibration acceptance retain their own records. Closing the core inventory does not certify all
downstream economic results.

The [16 accepted cashflow records](cashflows/README.md#methodology-inventory)
cover the implementation and its evidence limits.

The model inventories link the 94 detailed decisions to their implementation,
independent examples and limits. The credit inventory includes the December
[liability management recovery decision](models-and-valuations-credit/21-lme-recovery.md).

| Model scope | Detailed records | Evidence |
| --- | ---: | --- |
| [Analytic models](models-analytic/README.md#decision-index) | 28 | [Price, sensitivity and fit checks](models-analytic/README.md#evidence-boundaries) |
| [Trees and finite differences](models-numerical/README.md#methodology-inventory) | 17 | [Exercise, boundary and cost choices](models-numerical/README.md#production-choices-and-cost) |
| [Monte Carlo](models-monte-carlo/README.md#methodology-inventory) | 28 | [Simulation budgets](models-monte-carlo/README.md#simulation-acceptance-budgets) |
| [Credit models and valuations](models-and-valuations-credit/README.md#inventory) | 21 | [Contracts and limits](models-and-valuations-credit/README.md#source-and-evidence-boundary) |

The seven valuation inventories link all 143 detailed decisions to their
reconciled Rust, Python, and WASM implementations, independent/golden checks,
and remaining external-evidence boundaries as of 2027-01-01 (168 of 170 scoped
follow-ups closed; 2 external-evidence items remain open).

| Valuation scope | Detailed records | Open follow-ups | Status and evidence |
| --- | ---: | ---: | --- |
| [Shared valuation framework](valuations-framework/README.md) | 21 | 0 | [Reconciled 2027-01-01](FOLLOW_UPS.md#shared-valuation-framework) |
| [Rates valuations](valuations-rates/README.md) | 17 | 0 | [Reconciled 2027-01-01](FOLLOW_UPS.md#rates-valuations) |
| [Bond valuations](valuations-bonds/README.md) | 20 | 0 | [Reconciled 2027-01-01](FOLLOW_UPS.md#bond-valuations) |
| [Other fixed income](valuations-other-fixed-income/README.md) | 17 | 0 | [Reconciled 2027-01-01](FOLLOW_UPS.md#other-fixed-income) |
| [Equity, property and composition](valuations-equity-and-composition/README.md) | 24 | 1 | [Reconciled 2027-01-01; rough-vol external fixtures open](FOLLOW_UPS.md#equity-and-composition) |
| [FX, commodity and exotic products](valuations-fx-and-exotics/README.md) | 22 | 0 | [Reconciled 2027-01-01](FOLLOW_UPS.md#fx-commodities-and-exotics) |
| [Structured credit](valuations-structured-credit/README.md) | 22 | 1 | [Reconciled 2027-01-01; agency CMO deal benchmarks open](FOLLOW_UPS.md#structured-credit) |

Calibration-framework record 001 was accepted on 2026-11-15. It covers
bounded typed envelopes, explicit identities and financial choices,
solver-free drafts, checked restoration and Rust-owned publication.
[CALIBRATION-FRAMEWORK-001](calibration-framework/01-wire-and-authoring.md#accepted-decision-for-strict-calibration-envelopes-and-explicit-authoring).

Calibration-framework record 002 was accepted on 2026-11-15. It covers
explicit target controls, distinct acceptance gates, exact freshness,
optional quote-side metadata and atomic initial market validation.
[CALIBRATION-FRAMEWORK-002](calibration-framework/02-controls-and-market-context.md#accepted-decision-for-calibration-controls-freshness-and-initial-market).

Calibration-framework record 003 was accepted on 2026-11-15. It covers
typed dependencies, target preflight, authored-order execution,
failure reporting and atomic installation.
[CALIBRATION-FRAMEWORK-003](calibration-framework/03-dependencies-and-execution.md#accepted-decision-for-calibration-dependencies-preflight-and-ordered-execution).

Calibration-framework record 004 was accepted on 2026-11-15. It covers
dated deposit and FRA construction, exact fixing and curve roles,
trade and projection residuals, and prepared quote replay.
[CALIBRATION-FRAMEWORK-004](calibration-framework/04-deposit-fra-materialization.md#accepted-decision-for-deposit-and-fra-materialization-and-prepared-clocks).

Calibration-framework record 005 was accepted on 2026-11-15. It covers
listed contract identity and reference windows, benchmark observations,
explicit convexity, quote-point and cash residuals, and prepared replay.
[CALIBRATION-FRAMEWORK-005](calibration-framework/05-futures-materialization.md#accepted-decision-for-listed-rate-futures-calibration-and-reference-periods).

Calibration-framework record 006 was accepted on 2026-11-15. It covers
resolved IRS leg schedules, term and overnight observations, the actual
final-payment pillar, raw residuals and prepared quote replay.
[CALIBRATION-FRAMEWORK-006](calibration-framework/06-swap-materialization.md#accepted-decision-for-term-and-overnight-swap-calibration).

Calibration-framework record 007 was fully accepted on 2026-11-15.
It covers single-name CDS dates, clean and dirty quote forms,
the hazard pillar and exact observation replay.
[CALIBRATION-FRAMEWORK-007](calibration-framework/07-cds-materialization.md#accepted-decision-for-single-name-cds-calibration-and-quote-settlement).

Calibration-framework record 008 was accepted on 2026-11-15.
It covers index tranche dates, original and outstanding notionals,
explicit upfront basis, shared raw residuals and exact provenance.
[CALIBRATION-FRAMEWORK-008](calibration-framework/08-tranche-materialization.md#accepted-decision-for-index-tranche-calibration-and-quote-settlement).

Calibration-framework record 009 was accepted on 2026-11-15.
It covers cross-currency quote orientation, sizing and valuation FX,
dated cash, foreign-curve support and exact replay.
[CALIBRATION-FRAMEWORK-009](calibration-framework/09-xccy-materialization.md#accepted-decision-for-cross-currency-swap-calibration-and-fx-authority).

Calibration-framework record 010 was accepted on 2026-11-15.
It covers exact quote and knot admission, private local checks,
complete final repricing and truthful work reporting.
[CALIBRATION-FRAMEWORK-010](calibration-framework/10-sequential-bootstrap.md#accepted-decision-for-sequential-bootstrap-and-final-repricing).

Calibration-framework record 011 was accepted on 2026-11-15.
It covers deterministic bounded scans, typed feasibility gaps,
Brent candidate evidence and independent financial acceptance.
[CALIBRATION-FRAMEWORK-011](calibration-framework/11-scalar-root-search.md#accepted-decision-for-bounded-scalar-search-and-candidate-evidence).

Calibration-framework record 012 was accepted on 2026-11-15.
It covers free solver coordinates, weighted residuals and
derivatives, and final gating before candidate ranking.
[CALIBRATION-FRAMEWORK-012](calibration-framework/12-weighted-global-solve.md#accepted-decision-for-weighted-global-solve-and-final-candidate-gates).

Calibration-framework record 013 was accepted on 2026-11-15.
It covers exact Halton proposals, ordered execution, full fit
gates, deterministic selection and all-start work.
[CALIBRATION-FRAMEWORK-013](calibration-framework/13-deterministic-multi-start.md#accepted-decision-for-deterministic-multi-start-and-final-selection).

Calibration-framework record 014 was accepted on 2026-11-15.
It covers exact fit rows, native tolerances, ratio-only plan
summaries, staged outcomes, typed work and report restoration.
[CALIBRATION-FRAMEWORK-014](calibration-framework/14-fit-reports.md#accepted-decision-for-fit-acceptance-and-report-semantics).

The complete calibration sensitivity and conditioning package was accepted
on 2026-11-15. It covers final-artifact probes, signed derivatives, typed
partial results, direct weighted-Jacobian conditioning and bounded work.
[CALIBRATION-FRAMEWORK-015](calibration-framework/15-sensitivity-diagnostics.md#accepted-decision-for-calibration-sensitivities-and-conditioning).

The complete curve validation and publication package was accepted
on 2026-11-15. It covers source and pricing support, elected economic
checks in native units, bounded coverage claims and final publication.
[CALIBRATION-FRAMEWORK-016](calibration-framework/16-curve-validation.md#accepted-decision-for-curve-validation-and-publication).

The complete surface validation and publication package was accepted
on 2026-11-15. It covers qualified calendar overlap, anchored call
constraints, native tolerances, required coverage and delivery policy.
[CALIBRATION-FRAMEWORK-017](calibration-framework/17-surface-validation.md#accepted-decision-for-surface-validation-and-publication).

The complete dated Hull–White calibration adapter was accepted
on 2026-11-15. It covers contractual swaptions and term cap strips,
native fit gates and atomic scalar or scheduled fitted parameters.
[CALIBRATION-FRAMEWORK-018](calibration-framework/18-hull-white-market-adapter.md#accepted-decision-for-dated-hull-white-quote-preparation-and-publication).

The complete rate quote replay package was accepted on 2026-11-15.
It covers source reproduction, exact quote actions, target refit and
atomic publication of the accepted evaluator and provenance.
[CALIBRATION-FRAMEWORK-019](calibration-framework/19-rate-quote-replay.md#accepted-decision-for-exact-rate-quote-replay-and-publication).

The complete linked single-curve OIS replay package was accepted
on 2026-11-15. It covers explicit shared binding, one shared target
fit, exact dated overnight projection and atomic publication.
[CALIBRATION-FRAMEWORK-020](calibration-framework/20-linked-ois-replay.md#accepted-decision-for-linked-single-curve-ois-replay-and-publication).

The complete hazard quote replay package was accepted on 2026-11-15.
It covers original-source reproduction, exact par-risk actions, original
observations for dependency and recovery replay, and the final fit gate.
[CALIBRATION-FRAMEWORK-021](calibration-framework/21-hazard-quote-replay.md#accepted-decision-for-qualified-hazard-quote-replay-and-publication).

The complete deal override and horizon replay package was accepted
on 2026-11-15. It covers exact deal bindings, model-derived horizon
quotes, a bounded dated survival gate and atomic delivery.
[CALIBRATION-FRAMEWORK-022](calibration-framework/22-hazard-deal-and-horizon.md#accepted-decision-for-deal-overrides-and-horizon-hazard-replay).

All 23 calibration framework records are accepted. The final cache
package was accepted on 2026-11-15 and covers request/state lifetime,
exact source and target identity, bounded retention and typed retry.
[CALIBRATION-FRAMEWORK-023](calibration-framework/23-recalibration-cache.md#accepted-decision-for-exact-request-local-recalibration-caching).

The calibration quote package was accepted on 2026-11-15. It covers
checked admission, exact typed identities and date roles, native units,
product domains and validated quote shifts.
[CALIBRATION-TARGETS-001](calibration-targets/01-quote-contracts.md#accepted-decision-for-exact-typed-calibration-quotes-and-native-units).

The rate preparation package was accepted on 2026-11-15. It covers
explicit clocks, prepared quote and knot identity, isolated candidate
bindings, native residuals and weights, and final all-quote repricing.
[CALIBRATION-TARGETS-002](calibration-targets/02-rate-preparation-and-residuals.md#accepted-decision-for-explicit-rate-preparation-and-native-fit-residuals).

The discount calibration package was accepted on 2026-11-15. It covers
prefix-qualified bootstrap, explicit bounded simultaneous fitting,
exact discount output binding and delivered-curve fit and validation.
[CALIBRATION-TARGETS-003](calibration-targets/03-discount-calibration.md#accepted-decision-for-explicit-discount-calibration-and-delivered-curve-fit).

The projection calibration package was accepted on 2026-11-15. It covers
exact index binding, live native residuals, independently declared knots,
bounded simultaneous fitting and delivered-source repricing and replay.
[CALIBRATION-TARGETS-004](calibration-targets/04-forward-calibration.md#accepted-decision-for-simultaneous-calibration-of-index-projection-factors).

The single-name hazard calibration package was accepted on 2026-11-15.
It covers exact live CDS terms and recovery, explicit intensity fitting,
delivered-market repricing and separate par-spread qualification.
[CALIBRATION-TARGETS-005](calibration-targets/05-hazard-calibration.md#accepted-decision-for-explicit-single-name-hazard-calibration-and-par-risk-qualification).

The CPI calibration package was accepted on 2026-11-15. It covers
independent source and contract anchors, frozen fixing availability,
bounded positive level fitting and delivered-market swap repricing.
[CALIBRATION-TARGETS-006](calibration-targets/06-inflation-calibration.md#accepted-decision-for-explicit-cpi-anchors-and-delivered-inflation-calibration).

The cross-currency calibration package was accepted on 2026-11-15. It
covers collateral-qualified quote selection, dated FX authority, bounded
foreign discount fitting and delivered-market repricing. The dated zero-rate
difference is an explicitly requested diagnostic.
[CALIBRATION-TARGETS-007](calibration-targets/07-xccy-calibration.md#accepted-decision-for-collateral-qualified-foreign-discount-calibration).

The NS/NSS calibration package was accepted on 2026-11-15. It covers
analytic pricing throughout the fit, named parameter bounds and
identification, native quote gates and analytic model delivery.
[CALIBRATION-TARGETS-008](calibration-targets/08-parametric-calibration.md#accepted-decision-for-calibration-on-the-analytic-nsnss-discount-source).

The equity smile forward package was accepted on 2026-11-15. It covers
exact European quotes, dated spot, explicit carry and funding, and dividend
entitlement at fixing with actual payment-date discounting.
[CALIBRATION-TARGETS-009](calibration-targets/09-equity-forward-inputs.md#accepted-decision-for-explicit-equity-spot-carry-and-dated-smile-forwards).

The equity surface materialization package was accepted on 2026-11-15.
It covers fixed-strike total variance, explicit fitted tails, exact
delivered-grid quote fit and scoped surface diagnostics.
[CALIBRATION-TARGETS-010](calibration-targets/10-total-variance-materialization.md#accepted-decision-for-explicit-total-variance-materialization-and-delivered-surface-fit).

The equity SABR calibration package was accepted on 2026-11-15.
It covers fixed beta, explicit Black quotes, distinct optimizer strikes,
native slice gates and complete delivered-grid acceptance.
[CALIBRATION-TARGETS-011](calibration-targets/11-equity-sabr.md#accepted-decision-for-fixed-beta-equity-sabr-and-native-slice-acceptance).

The equity SVI calibration package was accepted on 2026-11-15.
It covers the seeded raw fit, native slice gates, mandatory fitted-slice
density checks and strict acceptance on the delivered grid.
[CALIBRATION-TARGETS-012](calibration-targets/12-equity-svi.md#accepted-decision-for-raw-equity-svi-and-mandatory-fitted-slice-density).

The swaption calibration forward package was accepted on 2026-11-15.
It covers dated reference contracts, explicit expiry and tenor
coordinates, contractual observations, cash-based par rates and
construction-forward provenance.
[CALIBRATION-TARGETS-013](calibration-targets/13-swaption-forwards.md#accepted-decision-for-dated-swaption-coordinates-and-calibration-forwards).

The SABR swaption cube package was accepted on 2026-11-15.
It covers exact dated smiles, explicit fit and quote controls,
checked node construction and strict native delivered-cube replay.
[CALIBRATION-TARGETS-014](calibration-targets/14-swaption-cube.md#accepted-decision-for-exact-sabr-swaption-smiles-and-strict-cube-publication).

The base-correlation calibration package was accepted on 2026-11-15.
It covers exact dated tranche inputs, fixed attachment, identified
bounded roots, elected ordering, native quote gates and atomic
publication of the curve and rebound index.
[CALIBRATION-TARGETS-015](calibration-targets/15-base-correlation.md#accepted-decision-for-identified-base-correlation-bootstrap-and-atomic-publication).

The single-tranche Student-t calibration package was accepted on 2026-11-15.
It covers exact dated preparation, a fixed flat correlation, bounded root
and sensitivity checks, native repricing and typed scalar publication.
[CALIBRATION-TARGETS-016](calibration-targets/16-student-t.md#accepted-decision-for-identified-single-tranche-student-t-calibration).

The rate and hazard construction and replay package was accepted on
2026-11-15. It covers exact canonical construction records, native and
par-risk quote bases, explicit source qualification and atomic target
refit publication. This completes the calibration targets review.
[CALIBRATION-TARGETS-017](calibration-targets/17-calibration-replay.md#accepted-decision-for-exact-rate-and-hazard-construction-and-qualified-replay).

The Hull–White calibration entry and quote package was accepted on
2026-11-15. It covers explicit dated and numeric profiles, fit origins
and curve roles, native quote clocks, fit controls and complete fitted state.
[CALIBRATION-RATE-MODELS-001](calibration-rate-models/01-curve-entry-and-quote-domains.md#accepted-decision-for-explicit-hull-white-calibration-entry-and-quote-domains).

The Hull–White cap and floor strip package was accepted on 2026-11-15.
It covers exact live strips, benchmark and payment roles, bounded
flat Normal inversion and separate gross, time-value and native fit gates.
[CALIBRATION-RATE-MODELS-002](calibration-rate-models/02-cap-schedules-and-quote-inversion.md#accepted-decision-for-checked-cap-and-floor-strips-and-implied-normal-inversion).

The Hull–White ATM swaption target package was accepted on 2026-11-15.
It covers exact dated and synthetic preparation, cash-based par,
native quote clocks and checked analytic price-to-volatility inversion.
[CALIBRATION-RATE-MODELS-003](calibration-rate-models/03-atm-swaption-quotes.md#accepted-decision-for-exact-atm-swaption-targets-and-native-quote-reconstruction).

The synthetic Jamshidian pricing package was accepted on 2026-11-15.
It covers the exact regular payoff including its negative-rate branch,
bounded exercise solving, a root-price allowance and checked bond put
aggregation.
[CALIBRATION-RATE-MODELS-004](calibration-rate-models/04-jamshidian-decomposition.md#accepted-decision-for-checked-synthetic-jamshidian-decomposition).

The contractual Gaussian swaption package was accepted on 2026-11-15.
It covers explicit coupon laws, signed exercise-date cash terms,
weighted tails, bounded integration and missed-exercise checks.
[CALIBRATION-RATE-MODELS-005](calibration-rate-models/05-contractual-gaussian-integration.md#accepted-decision-for-checked-contractual-gaussian-swaption-integration).

The free two-parameter Hull–White fit was accepted on 2026-11-15.
It covers tolerance-scaled premiums, bounded checked least squares,
explicit deterministic starts, local identification and native
fit acceptance before candidate ranking.
[CALIBRATION-RATE-MODELS-006](calibration-rate-models/06-two-parameter-fit.md#accepted-decision-for-bounded-identified-two-parameter-hull-white-fitting).

The fixed-κ Hull–White cap and floor fit was accepted on 2026-11-15.
It covers raw unit-notional premiums, explicit bounded golden-section
minimization on a qualified branch, resolved local price response,
native Normal quote acceptance and actual fit reporting.
[CALIBRATION-RATE-MODELS-007](calibration-rate-models/07-fixed-kappa-cap-fit.md#accepted-decision-for-bounded-fixed-kappa-cap-and-floor-premium-fitting).

The piecewise Hull–White sigma bootstrap was accepted on 2026-11-15.
It covers live-fixing support, bounded per-segment branches, local
identification, final quote checks and atomic schedule publication.
[CALIBRATION-RATE-MODELS-008](calibration-rate-models/08-piecewise-sigma-bootstrap.md#accepted-decision-for-live-fixing-hullwhite-sigma-bootstrapping).

The single-slice LMM loading-scale fit was accepted on 2026-11-15.
It covers exact co-terminal target selection, explicit displacement
and shape, strict native Black lookup, checked ATM premium conversion,
returned-scale replay and explicit fit consumption.
[CALIBRATION-RATE-MODELS-009](calibration-rate-models/09-lmm-rebonato-calibration.md#accepted-decision-for-single-slice-lmm-loading-scale-calibration).

Scenario specification and composition were accepted on 2026-11-15.
The package covers checked ingress, stable immediate-block order,
explicit IDs and units, exact active targets and roll admission.
[SCENARIOS-001](scenarios/01-specification-and-composition.md#accepted-decision-for-checked-scenario-specifications-and-ordered-composition).

Ordered and atomic scenario execution was accepted on 2026-11-15.
It covers preflight, serial phases and failure order, checked statement
evaluation, atomic publication and request-local replay state.
[SCENARIOS-002](scenarios/02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution).

Scenario hierarchy expansion and overlap were accepted on 2026-11-15.
The package covers opening selection, typed precedence, execution-stage
binding and ordered retained or suppressed selection evidence.
[SCENARIOS-003](scenarios/03-hierarchy-resolution.md#accepted-decision-for-typed-scenario-hierarchy-expansion-and-overlap).

FX and equity scenario shocks were accepted on 2026-11-15. The
package covers frozen directional FX pairs, scoped cross-rate
advisories and checked scaling of exact price-qualified equity targets.
[SCENARIOS-004](scenarios/04-fx-and-equity-shocks.md#accepted-decision-for-frozen-fx-and-checked-equity-scenario-shocks).

Direct rate and CPI scenario shocks were accepted on 2026-11-15.
The package covers exact typed sources, continuous-zero factor
changes, original clocks and anchors, and CPI pillar growth changes.
[SCENARIOS-005](scenarios/05-direct-rate-shocks.md#accepted-decision-for-typed-direct-rate-and-cpi-parameter-shocks).

Scenario tenor matching and node delivery were accepted on 2026-11-15.
The [2026-12-20 amendment](scenarios/06-node-delivery-solve.md#amendment-2026-12-20-linear-shock-curve)
replaced the inverse solve and residual gates with a linear shock curve
over eligible native pillars. Exact mode still requires exact coordinates.
[SCENARIOS-006](scenarios/06-node-delivery-solve.md#accepted-decision-for-exact-scenario-coordinates-and-checked-node-delivery).

Native hazard shocks and exact CDS scenario replay were accepted on
2026-11-15. The package covers exact native or par-risk selection,
bound original and staged markets, explicit replay elections and
atomic delivery with fit evidence.
[SCENARIOS-007](scenarios/07-hazard-quote-shocks.md#accepted-decision-for-native-hazard-shocks-and-exact-cds-scenario-replay).

Commodity and volatility-index scenario shocks were accepted on
2026-11-15. The package covers explicit percent and point units,
source-owned level domains, and checked exact or evaluated delivery.
[SCENARIOS-008](scenarios/08-commodity-and-vol-index.md#accepted-decision-for-typed-commodity-and-volatility-index-scenario-shocks).

Scenario volatility grid shocks were accepted on 2026-11-15.
The package covers exact typed buckets, one checked sigma change,
separately elected diagnostics and actual effect evidence.
[SCENARIOS-009](scenarios/09-volatility-surface-shocks.md#accepted-decision-for-exact-scenario-volatility-grid-shocks).

Scenario correlation shocks were accepted on 2026-11-15.
The package covers exact detachment and model-parameter selection,
whole-candidate validation and actual effect evidence.
[SCENARIOS-010](scenarios/10-correlation-shocks.md#accepted-decision-for-checked-scenario-correlation-shocks).

Scenario instrument overrides were accepted on 2026-11-15.
The package covers exact selectors, checked mark multipliers and
settlement Z-spread shocks, frozen composite routing and atomic effects.
[SCENARIOS-011](scenarios/11-instrument-overrides.md#accepted-decision-for-checked-scenario-instrument-overrides).

Scenario statement shocks and rate bindings were accepted on
2026-11-15. The package covers existing typed inputs, dated
factor conversion and atomic publication with the evaluated result.
[SCENARIOS-012](scenarios/12-statement-bindings.md#accepted-decision-for-checked-scenario-forecast-shocks-and-rate-bindings).

Scenario time rolls were accepted on 2026-11-15. The package covers
explicit date resolution, exact fixing dependencies, retained source
conditioning, the [volatility aging election](scenarios/13-market-time-roll.md#accepted-amendment-on-volatility-clocks-2027-01-01)
and expressly elected horizon replay.
[SCENARIOS-013](scenarios/13-market-time-roll.md#accepted-decision-for-checked-scenario-time-rolls-and-horizon-replay).

Scenario roll carry was accepted on 2026-11-15. The package covers
shared endpoint pricing, phase-consistent settlement cash, native
aggregation and optional measurement coverage.
[SCENARIOS-014](scenarios/14-carry-aggregation.md#accepted-decision-for-checked-scenario-roll-carry-and-native-aggregation).

Scenario horizon attribution and returns were accepted on 2026-11-15.
The package covers one-instrument market horizons, checked attribution
and residuals, complete contributions and ACT/365F return normalization.
[SCENARIOS-015](scenarios/15-horizon-attribution-and-returns.md#accepted-decision-for-checked-scenario-horizon-attribution-and-returns).

Event-inspired stress templates were accepted on 2026-11-15.
The package covers fixed shock parameters, strict ordered
composition, exact typed bindings and run lineage.
[SCENARIOS-016](scenarios/16-historical-template-parameters.md#accepted-decision-for-checked-event-inspired-stress-templates).

Scenario application reports and replay were accepted on 2026-11-15,
completing all 17 scenario decisions. The package covers distinct
execution counts, ordered effects, state-based invalidation, scoped
identities and bounded restoration.
[SCENARIOS-017](scenarios/17-reports-and-replay.md#accepted-decision-for-checked-scenario-reports-and-replay).

Portfolio holding identity and signed sizing were accepted on
2026-11-15. The package covers explicit quantities, checked scaling,
reference validation and atomic construction and edits.
[PORTFOLIO-EXECUTION-001](portfolio-execution/01-position-sizing-and-validation.md#accepted-decision-for-checked-portfolio-holdings-and-signed-sizing).

Portfolio book hierarchy and rollups were accepted on 2026-11-15.
The package covers bounded graph admission, matched valuations,
deterministic Money reduction and unassigned holding coverage.
[PORTFOLIO-EXECUTION-002](portfolio-execution/02-book-hierarchy-and-rollups.md#accepted-decision-for-checked-book-hierarchy-and-nav-rollups).

Portfolio valuation profiles and failures were accepted on 2026-11-15.
The package covers explicit metric requests, qualified canonical PV,
atomic enrichment and typed coverage in strict and best-effort risk modes.
[PORTFOLIO-EXECUTION-003](portfolio-execution/03-valuation-profiles-and-failures.md#accepted-decision-for-checked-portfolio-valuation-profiles-and-failures).

Portfolio execution and NAV reduction were accepted on 2026-11-15.
The package covers checked request identities, logical work and error
order, checked Money NAV and qualified raw factor endpoints.
[PORTFOLIO-EXECUTION-004](portfolio-execution/04-execution-order-and-reduction.md#accepted-decision-for-checked-portfolio-execution-and-nav-reduction).

Portfolio dependencies and selective repricing were accepted on 2026-11-15.
The package covers typed active coverage, authoritative change evidence,
fresh valuation when needed and independent reporting FX refresh.
[PORTFOLIO-EXECUTION-005](portfolio-execution/05-dependencies-and-selective-reuse.md#accepted-decision-for-checked-portfolio-dependencies-and-selective-repricing).

Portfolio materialization and validation were accepted on 2026-11-15.
The package covers explicit formats, bounded admission, canonical
instrument artifacts and shared host diagnostics.
[PORTFOLIO-EXECUTION-006](portfolio-execution/06-materialization-validation.md#accepted-decision-for-checked-portfolio-materialization-and-validation).

Portfolio decode caching and load reporting were accepted on 2026-11-15.
The package covers immutable input retention, synchronized misses,
checked counts and explicit phase timing status.
[PORTFOLIO-EXECUTION-007](portfolio-execution/07-artifact-cache-and-load-reporting.md#accepted-decision-for-bounded-portfolio-decode-caching-and-load-reporting).

Portfolio NAV and cashflow FX were accepted on 2026-11-15. The package
covers qualified valuation-date cash FX, matched-basis covered interest
parity for prospective cash and separate checked Money and raw endpoints.
[PORTFOLIO-EXECUTION-008](portfolio-execution/08-spot-and-forward-fx.md#accepted-decision-for-checked-portfolio-nav-and-cashflow-fx).

Portfolio cashflow ladders were accepted on 2026-11-15. The package covers
explicit settlement selection, signed holding sizing, whole-holding partial
coverage, checked Money netting and prospective FX by native bucket.
[PORTFOLIO-EXECUTION-009](portfolio-execution/09-cashflow-ladders.md#accepted-decision-for-checked-portfolio-cashflow-ladders).

Portfolio metric aggregation and reporting were accepted on 2026-11-15.
The package covers compatible linear measures, frozen FX, checked ordered
reductions, scoped coverage and report provenance.
[PORTFOLIO-EXECUTION-010](portfolio-execution/10-metric-aggregation-and-reporting.md#accepted-decision-for-checked-portfolio-metric-aggregation-and-reporting).

Portfolio primitive exposures were accepted on 2026-11-15. The package
covers a shared valuation tree, canonical leaf identity, ordered FX,
strict risk coverage and checked pathwise net and gross exposure.
[PORTFOLIO-EXECUTION-011](portfolio-execution/11-primitive-exposures.md#accepted-decision-for-checked-portfolio-primitive-exposures).

Portfolio factor shocks and routing were accepted on 2026-11-15. The
package covers exact typed targets, explicit factor magnitudes, proven
native and reporting effects, assignment dispatch and provenance.
[PORTFOLIO-EXECUTION-012](portfolio-execution/12-factor-shocks-and-routing.md#accepted-decision-for-checked-portfolio-factor-shocks-and-routing).

Portfolio factor deltas and P&L profiles were accepted on 2026-11-15. The
package covers qualified raw endpoints, declared factor secants, explicit
symmetric grids, verified common draws and checked report provenance.
[PORTFOLIO-EXECUTION-013](portfolio-execution/13-factor-deltas-and-pnl-profiles.md#accepted-decision-for-checked-portfolio-factor-deltas-and-profiles).

Portfolio scenario revaluation and MTM were accepted on 2026-11-16. The
package covers independent scenario states, fixed holding identity,
strict PV endpoints, proven reuse, exact MTM and atomic batch ordering.
[PORTFOLIO-EXECUTION-014](portfolio-execution/14-scenario-application-and-pnl.md#accepted-decision-for-checked-portfolio-scenario-revaluation-and-mtm).

Portfolio replay and drawdown were accepted on 2026-11-16. The package
covers fixed-book timeline admission, independent risk and attribution,
typed coverage, interval MTM and exact-mark drawdown selection.
[PORTFOLIO-EXECUTION-015](portfolio-execution/15-replay-mtm-and-drawdown.md#accepted-decision-for-checked-portfolio-replay-and-drawdown).

Portfolio netting and initial margin were accepted on 2026-11-16. The
package covers qualified scope, explicit method dispatch, complete
risk and exposure inputs, and checked totals and coverage.
[PORTFOLIO-EXECUTION-016](portfolio-execution/16-margin-netting-and-initial-margin.md#accepted-decision-for-checked-portfolio-netting-and-initial-margin).

Portfolio VM, collateral accounts and report validation were accepted on
2026-11-16. The package covers authorized call scope, explicit balances,
desk outflow, segregated accounts and exact Money result admission.
All 17 portfolio execution records are accepted.
[PORTFOLIO-EXECUTION-017](portfolio-execution/17-margin-collateral-and-wire.md#accepted-decision-for-checked-portfolio-vm-and-collateral-reports).

Equal, fixed and inverse-volatility strategy allocation was accepted on
2026-11-16. The package covers exact fixed fractions, aligned observations,
scaled sample volatility and the same shares for reporting and capital quotas.
[PORTFOLIO-ATTRIBUTION-001](portfolio-attribution/01-allocation-weights.md#accepted-decision-for-checked-strategy-allocation-weights).

The long-only covariance risk-budget solver was accepted on 2026-11-16.
The package covers exact targets, ordered covariance, the positive-definite
active block, bounded coordinate descent and final risk-share verification.
[PORTFOLIO-ATTRIBUTION-002](portfolio-attribution/02-risk-budget-solver.md#accepted-decision-for-checked-covariance-risk-budgeting).

Exact scalar capital apportionment was accepted on 2026-11-16. The package
covers explicit precision, nearest-even total rounding, exact remainder
order and exact Decimal result admission.
[PORTFOLIO-ATTRIBUTION-003](portfolio-attribution/03-capital-apportionment.md#accepted-decision-for-exact-capital-apportionment).

Portfolio performance returns were accepted on 2026-11-16. The package
covers dated Modified Dietz, geometric linking, annualized reporting and
investor-stream preparation for canonical XIRR.
[PORTFOLIO-ATTRIBUTION-004](portfolio-attribution/04-performance-returns.md#accepted-decision-for-checked-portfolio-performance-returns).

Single-period Brinson–Fachler attribution was accepted on 2026-11-16.
The package covers exact dated sector partitions, the centered formula,
one-sided sector effects and checked reconciliation before projection.
[PORTFOLIO-ATTRIBUTION-005](portfolio-attribution/05-brinson-fachler.md#accepted-decision-for-checked-single-period-brinsonfachler-attribution).

Continuous-factor attribution was accepted on 2026-11-16. The package
covers dated input provenance, benchmark completeness, independent factor
and specific effects, and the one-hot sector reduction.
[PORTFOLIO-ATTRIBUTION-006](portfolio-attribution/06-continuous-factor-brinson.md#accepted-decision-for-checked-continuous-factor-attribution).

Campisi-style fixed-income attribution was accepted on 2026-11-16. The
package covers dated coupon carry, matched Treasury and Z-spread effects,
residual, signed sectors and reconciliation before projection.
[PORTFOLIO-ATTRIBUTION-007](portfolio-attribution/07-fixed-income-campisi.md#accepted-decision-for-checked-fixed-income-attribution).

Portfolio P&L attribution was accepted on 2026-11-16. The package covers
frozen valuation endpoints, prepared leaf reduction, composable reporting
FX and exact-money reconciliation and reporting.
[PORTFOLIO-ATTRIBUTION-008](portfolio-attribution/08-portfolio-pnl-endpoints.md#accepted-decision-for-checked-portfolio-pl-attribution).

Duration-matched excess returns were accepted on 2026-11-16. The package
covers shared cell bounds, reference provenance, dated zero-coupon proxies
and signed position-first excess aggregation.
[PORTFOLIO-ATTRIBUTION-009](portfolio-attribution/09-duration-cell-excess-returns.md#accepted-decision-for-checked-duration-matched-excess-returns).

Optimization decision-space construction was accepted on 2026-11-16. The
package covers frozen valuation inputs, explicit coordinates, signed
trade eligibility and unit-qualified strict feature preparation.
[PORTFOLIO-ATTRIBUTION-010](portfolio-attribution/10-optimization-decision-space.md#accepted-decision-for-checked-optimization-decision-space).

Continuous linear optimization was accepted on 2026-11-16. The package
covers net, gross and turnover controls, scoped positive-denominator
averages and independent verification of reconstructed solutions.
[PORTFOLIO-ATTRIBUTION-011](portfolio-attribution/11-linear-program-formulation.md#accepted-decision-for-checked-linear-optimization).

Factor assignment and assignment-driven credit exposures were accepted
on 2026-11-16. The package covers selected-pricer dependencies, complete
coverage for numerical publication, two-endpoint par-quote exposures
and checked first-order factor loadings.
[PORTFOLIO-ATTRIBUTION-012](portfolio-attribution/12-factor-assignment-and-credit-exposures.md#accepted-decision-for-checked-factor-assignment-and-credit-exposures).

Issuer residual risk and hierarchy reporting were accepted on 2026-11-16.
The package covers named issuer exposure and coverage, one forecast
horizon, issuer-netted variance and a checked measure-aware report.
[PORTFOLIO-ATTRIBUTION-013](portfolio-attribution/13-credit-residual-risk-and-reporting.md#accepted-decision-for-checked-issuer-residual-risk-and-hierarchy-reporting).

Factor stress and position what-if were accepted on 2026-11-16. The
package covers simultaneous shocks, qualified full-product repricing,
conditional stressed risk, absolute target sizing and checked reports.
[PORTFOLIO-ATTRIBUTION-014](portfolio-attribution/14-factor-stress-and-position-what-if.md#accepted-decision-for-checked-factor-stress-and-position-what-if).

Duration-cell and sector attribution was accepted on 2026-11-16. The
package covers a shared dated grid, exact signed weights, one-sided
effects, cell and portfolio closure and verified period detail.
[PORTFOLIO-ATTRIBUTION-015](portfolio-attribution/15-hierarchical-grid-attribution.md#accepted-decision-for-checked-duration-cell-and-sector-attribution).

Optimization results and rebalance were accepted on 2026-11-16. The
package covers verified absolute quantities, original-unit diagnostics,
quantity-based trade suggestions and solve-bound rebalance previews.
[PORTFOLIO-ATTRIBUTION-016](portfolio-attribution/16-optimization-results-and-rebalance.md#accepted-decision-for-checked-optimization-results-and-rebalance).

Carino linking was accepted on 2026-11-16, completing adoption in all
17 portfolio attribution records. The package covers contiguous verified
periods, positive growth, stable coefficients, compounded active return
and checked linked results.
[PORTFOLIO-ATTRIBUTION-017](portfolio-attribution/17-carino-linking-and-reconciliation.md#accepted-decision-for-checked-carino-linking-and-reconciliation).

Shared instrument attribution execution was accepted on 2026-11-16.
The package covers explicit method selection, qualified endpoints and
dated reporting FX, ordered execution and checked host results.
[ATTRIBUTION-001](attribution/01-execution-and-endpoints.md#accepted-decision-for-checked-instrument-attribution-execution-and-endpoints).

Shared economic factor families and market restoration were accepted on
2026-11-16. The package covers qualified typed dependencies, exact
captured replacements, atomic rebinding and dated state and FX evidence.
[ATTRIBUTION-002](attribution/02-market-factor-restoration.md#accepted-decision-for-checked-economic-factor-families-and-market-restoration).

Period cash, gross carry and funding were accepted on 2026-11-16.
The package covers cash eligibility at each cut, held versus closing
cash, qualified fixed-yield partition and explicit signed funding.
[ATTRIBUTION-003](attribution/03-total-return-carry.md#accepted-decision-for-checked-period-cash-gross-carry-and-funding).

Ordered Waterfall revaluation was accepted on 2026-11-16. The package
covers explicit stage order and coverage, qualified marks and cash,
independent terminal checks and nested credit detail.
[ATTRIBUTION-004](attribution/04-ordered-waterfall.md#accepted-decision-for-checked-ordered-waterfall-revaluation).

Parallel repricing and cross-factor effects were accepted on 2026-11-16.
The package covers closing-cut restorations, exact cash reconciliation,
explicit rate grouping and pair selection, and checked result evidence.
[ATTRIBUTION-005](attribution/05-parallel-and-cross-factor.md#accepted-decision-for-checked-parallel-repricing-and-cross-factor-effects).

Taylor curve sensitivities and directional gamma were accepted on 2026-11-16.
The package covers qualified opening repricing, native rate clocks and triangular
grids, exact credit quote pairing, and verified full within-curve move delivery.
[ATTRIBUTION-006](attribution/06-taylor-curve-risk.md#accepted-decision-for-checked-taylor-curve-sensitivities-and-directional-gamma).

Taylor volatility, restored factors and cash theta were accepted on 2026-11-16.
The package covers full native-grid directions, disjoint opening and closing
experiments, typed failures, cash realization and checked result evidence.
[ATTRIBUTION-007](attribution/07-taylor-volatility-and-restoration.md#accepted-decision-for-checked-taylor-volatility-restored-factors-and-cash-theta).

Metric selection, horizon matching and market-move pairing were accepted on
2026-11-16. The package covers qualified opening profiles and endpoints,
exact producer directions, actual held carry and independently qualified
closing cash.
[ATTRIBUTION-008](attribution/08-metric-inputs-and-move-pairing.md#accepted-decision-for-checked-metric-selection-horizon-matching-and-market-move-pairing).

Metric rate and credit P&L was accepted on 2026-11-16. The package covers
signed bucket and directional scalar effects, distinct producer axes and
centers, and checked totals and diagnostics.
[ATTRIBUTION-009](attribution/09-metric-rates-and-credit.md#accepted-decision-for-checked-metric-rate-and-credit-pl).

Metric spot, FX, volatility, inflation and mixed-factor P&L were accepted on
2026-11-16. The package covers exact producer directions and units,
continuous-yield dividend risk, explicit registered pairs and checked working.
[ATTRIBUTION-010](attribution/10-metric-other-factors.md#accepted-decision-for-checked-metric-spot-fx-volatility-inflation-and-mixed-factor-pl).

Credit hierarchy and spread-replay allocation were accepted on 2026-11-16.
The package covers exact issuer and quote scope, ordered replay or opening
sensitivity allocation, separate curve shape and bridges, and parent closure.
[ATTRIBUTION-011](attribution/11-credit-factor-hierarchy.md#accepted-decision-for-checked-credit-hierarchy-and-spread-replay-allocation).

Rates benchmark and credit carry allocation were accepted on 2026-11-16.
The package covers a qualified no-future-default benchmark, separate cash
ledgers, signed gross carry and elected opening-spread hierarchy detail.
[ATTRIBUTION-012](attribution/12-credit-carry-partition.md#accepted-decision-for-checked-rates-benchmark-and-credit-carry-allocation).

Reporting FX, sizing, aggregation and residual qualification were accepted
on 2026-11-16. The package extends the earlier portfolio FX rule to the
shared translator and covers atomic reduction, report-basis materiality
and exact-zero share availability.
[ATTRIBUTION-013](attribution/13-target-currency-and-scaling.md#accepted-decision-for-checked-reporting-fx-sizing-aggregation-and-residual-qualification).

Single-period return contributions were accepted on 2026-11-16. The package
covers a common dated basis, explicit signed weights, widened contributions,
complete group partitions and an elected factor view.
[ATTRIBUTION-014](attribution/14-return-contribution-weights.md#accepted-decision-for-checked-single-period-return-contributions).

Detail identities, report projections and schemas were accepted on 2026-11-16.
The package covers ordered typed detail, checked exact amounts and partitions,
carry and pricing evidence, and separate restoration and replay qualification.
[ATTRIBUTION-015](attribution/15-detail-and-reporting-contracts.md#accepted-decision-for-checked-detail-identities-report-projections-and-schemas).

Grouped benchmark-relative returns were accepted on 2026-11-16. The package
covers exact side weights, an explicit common partition, qualified absent-side
comparators and centered closure before projection. All 16 attribution
methodology records are accepted.
[ATTRIBUTION-016](attribution/16-benchmark-relative-return.md#accepted-decision-for-checked-grouped-benchmark-relative-returns).

Margin parameter snapshots and contractual terms were accepted on 2026-11-16.
The package covers explicit immutable parameters, unified validation, elected
calculation routes, actual agreement terms and exact effective provenance.
[MARGIN-COLLATERAL-IM-001](margin-collateral-im/01-registry-and-defaults.md#accepted-decision-for-explicit-margin-parameter-snapshots-and-contractual-terms).

SIMM parameter and correlation validation was accepted on 2026-11-16. The
package covers complete canonical profiles, field-specific domains, read-only
admission of fixed and effective dependence, and checked variance arithmetic.
[MARGIN-COLLATERAL-IM-002](margin-collateral-im/02-simm-parameter-validation.md#accepted-decision-for-checked-simm-parameter-profiles-and-correlation-validation).

SIMM sensitivity identity, scaling and netting were accepted on 2026-11-16.
The package covers qualified factor and FX bases, signed checked aggregation,
expiry-resolved curvature inputs and canonical restoration.
[MARGIN-COLLATERAL-IM-003](margin-collateral-im/03-sensitivity-inputs.md#accepted-decision-for-checked-simm-sensitivity-identity-scaling-and-netting).

SIMM interest-rate delta and vega aggregation was accepted on 2026-11-16.
The package covers ordinary yield subcurves, expiry-based vega, signed
currency concentration and checked reference-horizon aggregation.
[MARGIN-COLLATERAL-IM-004](margin-collateral-im/04-simm-interest-rate.md#accepted-decision-for-checked-simm-interest-rate-delta-and-vega-aggregation).

SIMM qualifying-credit delta and vega were accepted on 2026-11-16. The
package covers exact factor netting, expiry-based ordinary vega, raw group
concentration and checked bucket and residual aggregation.
[MARGIN-COLLATERAL-IM-005](margin-collateral-im/05-simm-qualifying-credit.md#accepted-decision-for-checked-simm-qualifying-credit-delta-and-vega).

SIMM nonqualifying-credit delta and vega were accepted on 2026-11-16. The
package covers all three historical buckets, tranche concentration, ordinary
vega expiry and separately qualified correlation groups.
[MARGIN-COLLATERAL-IM-006](margin-collateral-im/06-simm-nonqualifying-credit.md#accepted-decision-for-checked-simm-nonqualifying-credit-delta-and-vega).

SIMM equity delta and vega were accepted on 2026-11-16. The package covers
all 12 numbered buckets and explicit residual, qualified index treatment,
proxy-weighted vega and checked bucket and residual aggregation.
[MARGIN-COLLATERAL-IM-007](margin-collateral-im/07-simm-equity.md#accepted-decision-for-checked-simm-equity-delta-and-vega).

SIMM FX delta and pair vega were accepted on 2026-11-16. The package covers
directed USD shocks, exact unordered vega pairs, both-leg proxy weights and
checked signed dependence and concentration.
[MARGIN-COLLATERAL-IM-008](margin-collateral-im/08-simm-fx.md#accepted-decision-for-checked-simm-fx-delta-and-pair-vega).

SIMM commodity delta and vega were accepted on 2026-11-16. The package covers
qualified exposures in all 17 buckets, exact factor concentration, checked
within-bucket dependence and signed cross-bucket aggregation.
[MARGIN-COLLATERAL-IM-009](margin-collateral-im/09-simm-commodity.md#accepted-decision-for-checked-simm-commodity-delta-and-vega).

SIMM expiry scaling and curvature aggregation were accepted on 2026-11-17.
The package covers signed inputs, class-specific expiry grids, scaling before
netting, squared dependence, separate residual charges and checked replay.
[MARGIN-COLLATERAL-IM-010](margin-collateral-im/10-simm-curvature.md#accepted-decision-for-checked-simm-expiry-scaling-and-curvature-aggregation).

SIMM total assembly and horizon selection were accepted on 2026-11-17.
The package covers complete component coverage, separate product-class
aggregation, the supported ten-business-day historical profile and checked
results with provenance. [MARGIN-COLLATERAL-IM-011](margin-collateral-im/11-simm-total-and-mpor.md#accepted-decision-for-product-class-simm-assembly-and-supported-horizons).

Gross schedule initial margin was accepted on 2026-11-17. The package
requires a complete elected profile, qualified trade inputs, exact maturity
cutoffs and checked Decimal amounts at the reference horizon.
[MARGIN-COLLATERAL-IM-012](margin-collateral-im/12-schedule-notional.md#accepted-decision-for-checked-gross-schedule-initial-margin).

Schedule netting was accepted on 2026-11-17. The package binds the eligible
scope, applies one checked reduction and retains full gross IM when a
nonempty set has zero gross replacement cost.
[MARGIN-COLLATERAL-IM-013](margin-collateral-im/13-schedule-net-gross.md#accepted-decision-for-checked-schedule-netting-and-reduction).

Cleared initial margin was accepted on 2026-11-17. Elect a qualified
reported account requirement or a complete indicative exposure profile
and preserve the selected scope, horizon and coverage.
[MARGIN-COLLATERAL-IM-014](margin-collateral-im/14-ccp-external-and-proxy.md#accepted-decision-for-elected-cleared-initial-margin-routes).

Collateral eligibility and credited value were accepted on 2026-11-17.
The package binds one strict schedule, qualified asset evidence and
governing FX terms, and applies a bounded additive haircut in checked Money.
[MARGIN-COLLATERAL-IM-015](margin-collateral-im/15-collateral-eligibility-and-haircuts.md#accepted-decision-for-checked-collateral-eligibility-and-credited-value).

Collateral pool concentration was accepted on 2026-11-17. Apply each
elected cap to its complete group on the same value basis as the eligible
pool and preserve coverage, exclusions and exact comparison results.
[MARGIN-COLLATERAL-IM-016](margin-collateral-im/16-collateral-concentration.md#accepted-decision-for-checked-collateral-pool-concentration).

CSA elections and one-way IM account terms were accepted on 2026-11-17.
The package binds actual agreement terms, qualified account inputs, one
threshold allocation, elected transfer boundaries and custody evidence.
[MARGIN-COLLATERAL-IM-017](margin-collateral-im/17-csa-selection-and-im-terms.md#accepted-decision-for-checked-csa-elections-and-one-way-im-account-terms).

Signed variation margin was accepted on 2026-11-17. The package uses
explicit side thresholds and credited balances, tests the elected MTA
before rounding and carries one signed transfer and its evidence.
[MARGIN-COLLATERAL-IM-018](margin-collateral-im/18-variation-margin.md#accepted-decision-for-checked-signed-variation-margin-and-transfers).

VM call schedules and settlement replay were accepted on 2026-11-17. Use
explicit effective slots and calendars, event order and credited balances
that reflect authorized agreements and confirmed settlements.
[MARGIN-COLLATERAL-IM-019](margin-collateral-im/19-margin-dates-and-replay.md#accepted-decision-for-checked-vm-schedules-and-settlement-replay).

Repo cash margin and interest were accepted on 2026-11-17. The cash-only
route uses a dated collateral target, caps refunds by settled cash and
keeps agreed transfers, actual settlements and margin interest distinct.
[MARGIN-COLLATERAL-IM-020](margin-collateral-im/20-repo-margin-cashflows.md#accepted-decision-for-checked-repo-cash-margin-and-interest).

Collateral metrics were accepted on 2026-11-17. The package uses exact
adequacy comparisons, optional ratios, signed static funding cost and
the reduction in credited collateral for an admissible one-basis-point step.
[MARGIN-COLLATERAL-IM-021](margin-collateral-im/21-collateral-metrics.md#accepted-decision-for-checked-collateral-metrics).

Margin tables, wire state and provenance were accepted on 2026-11-17,
completing adoption of all 22 collateral and initial-margin records.
The package requires typed bases, unique snapshots, checked restoration
and explicit result source and qualification.
[MARGIN-COLLATERAL-IM-022](margin-collateral-im/22-wire-tables-and-provenance.md#accepted-decision-for-checked-margin-tables-wire-state-and-provenance).

FRTB sensitivity inputs and provenance were accepted on 2026-11-17.
The package binds the selected profile, sensitivity units, full factor
identity, reporting-currency basis, coverage and checked restoration.
[MARGIN-REGULATORY-XVA-001](margin-regulatory-xva/01-frtb-inputs-and-wire.md#accepted-decision-for-checked-frtb-inputs-and-provenance).

FRTB scenario aggregation was accepted on 2026-11-17. The package
uses one binding full-capital scenario, separates selected SBA
diagnostics and requires checked weighted reductions and retry evidence.
[MARGIN-REGULATORY-XVA-002](margin-regulatory-xva/02-frtb-scenarios-and-aggregation.md#accepted-decision-for-checked-frtb-scenarios-and-aggregation).

GIRR delta was accepted on 2026-11-17. The package preserves full
yield, inflation and cross-currency basis factors, explicit weight
relief, and the curve and scenario correlations within currency buckets.
[MARGIN-REGULATORY-XVA-003](margin-regulatory-xva/03-frtb-girr-delta.md#accepted-decision-for-checked-girr-delta).

Credit spread delta was accepted on 2026-11-17. The package uses
class-specific factor and bucket identity, qualified index and covered-bond
elections, and the prescribed dependence and other-sector aggregation.
[MARGIN-REGULATORY-XVA-004](margin-regulatory-xva/04-frtb-credit-delta.md#accepted-decision-for-checked-credit-spread-delta).

Equity spot and repo delta was accepted on 2026-11-17. The package uses
exact factors and qualified name associations, dated bucket and index
evidence, distinct weight scales and the prescribed other-sector treatment.
[MARGIN-REGULATORY-XVA-005](margin-regulatory-xva/05-frtb-equity-delta.md#accepted-decision-for-checked-equity-spot-and-repo-delta).

Commodity delta was accepted on 2026-11-17. The package uses qualified
commodity and legal delivery-location identity, the full tenor grid with
`0Y` for spot, and the prescribed weights and correlations for all 11
buckets.
[MARGIN-REGULATORY-XVA-006](margin-regulatory-xva/06-frtb-commodity-delta.md#accepted-decision-for-checked-commodity-delta).

FX delta was accepted on 2026-11-17. The package uses canonical buckets
against the reporting currency, complete relative-shock legs, explicit
pair relief and the checked linear-time scenario norm.
[MARGIN-REGULATORY-XVA-007](margin-regulatory-xva/07-frtb-fx-delta.md#accepted-decision-for-checked-fx-delta).

GIRR vega was accepted on 2026-11-17. The package uses prepared
volatility-scaled amounts, the prescribed five-point grids for ordinary
vega, qualified expiry-only treatment and checked currency aggregation.
[MARGIN-REGULATORY-XVA-008](margin-regulatory-xva/08-frtb-girr-vega.md#accepted-decision-for-checked-girr-vega).

Credit, equity and commodity vega was accepted on 2026-11-17. The package
uses qualified underliers and index treatment, five expiry vertices,
pairwise tranche evidence, and class-specific weights and other-sector
aggregation.
[MARGIN-REGULATORY-XVA-009](margin-regulatory-xva/09-frtb-bucketed-vega.md#accepted-decision-for-checked-credit-equity-and-commodity-vega).

FX vega was accepted on 2026-11-17. The package uses qualified option
pairs, five expiry vertices, prepared volatility scaling, and distinct
within-pair and cross-pair correlation rules.
[MARGIN-REGULATORY-XVA-010](margin-regulatory-xva/10-frtb-fx-vega.md#accepted-decision-for-checked-fx-vega).

FRTB curvature was accepted on 2026-11-17. The package uses prepared
full-shock losses after removing delta, selects directions per bucket
and scenario, and applies squared correlations to raw signed sums with
the prescribed residual rules.
[MARGIN-REGULATORY-XVA-011](margin-regulatory-xva/11-frtb-curvature.md#accepted-decision-for-checked-frtb-curvature).

Non-securitisation default risk capital was accepted on 2026-11-17. The
package uses prepared gross JTD, live exposure and maturity qualification,
constrained obligor offsets and checked bucket hedge benefit.
[MARGIN-REGULATORY-XVA-012](margin-regulatory-xva/12-frtb-default-risk.md#accepted-decision-for-checked-non-securitisation-default-risk-capital).

The residual risk add-on was accepted on 2026-11-17. The package uses
qualified eligibility and exemptions, one gross reporting-currency
contribution per chargeable trade and the checked additive total.
[MARGIN-REGULATORY-XVA-013](margin-regulatory-xva/13-frtb-residual-risk.md#accepted-decision-for-checked-residual-risk-add-on).

SA-CCR trade inputs and supervisory delta were accepted on 2026-11-17.
The package requires a qualified legal set and effective rulebook, agreement
and lifecycle evidence, and checked Rust calculation from typed risk and
trade terms.
[MARGIN-REGULATORY-XVA-014](margin-regulatory-xva/14-saccr-inputs-and-supervisory-delta.md#accepted-decision-for-checked-sa-ccr-trade-inputs-and-supervisory-delta).

SA-CCR maturity factors and supervisory duration were accepted on
2026-11-17. The package uses qualified contractual clocks, the
ten-business-day IR and credit duration floor, per-contribution maturity
factors and applied factor reporting.
[MARGIN-REGULATORY-XVA-015](margin-regulatory-xva/15-saccr-maturity-and-duration.md#accepted-decision-for-checked-sa-ccr-maturity-factors-and-supervisory-duration).

The SA-CCR interest-rate add-on was accepted on 2026-11-17. It uses
qualified signed effective notionals, typed hedging sets, underlying
maturity buckets, prescribed partial offsets and checked set charges.
[MARGIN-REGULATORY-XVA-016](margin-regulatory-xva/16-saccr-ir-addon.md#accepted-decision-for-the-checked-sa-ccr-interest-rate-add-on).

All 13 [Covenants methodology records](covenants/README.md) were accepted on
2026-11-17 and implemented, reconciled, and closed on 2026-12-28. They cover
explicit terms and metric bindings, assessment and breach history, consequence
execution, forecast methods, and checked reporting and host contracts. Verification
evidence is recorded in the [Covenants inventory](covenants/README.md#implementation-evidence).

The [ADR 0044 collateral-input representation package](conventions/0044-financial-perspectives-and-boundary-conversions.md#accepted-amendment-explicit-collateral-components)
was accepted on 2026-11-07. Its explicit VM/NICA components supplement the
accepted perspective/sign contracts; broader margin methodology retains its
own status.

The complete [ADR 0045 volatility-mapping and information-cutoff package](conventions/0045-financial-clocks-and-date-boundaries.md#accepted-amendment-volatility-clocks-and-fixing-eligibility)
was accepted on 2026-11-07. This completes adoption of all six shared financial
convention ADRs within their stated scopes. Instrument defaults, aging models
and product-specific cutoffs retain their own owners; implementation and
independent qualification remain open.

The governance policy and the scoped model-selection overviews (ADRs 0027–0033)
are accepted within their stated scopes. Detailed algorithms and broader
policies retain their status in the owning catalogues.

| Record | Decision status | Implementation status | Validation status |
| --- | --- | --- | --- |
| [0026: Methodology inventory and decisions](governance/0026-methodology-decisions-and-inventory.md) | Accepted policy | Source catalogues established for the declared crates; exclusions explicit | Evidence mapped; no model certification |
| [0027: Vanilla equity and FX options](valuations-equity-and-composition/0027-vanilla-option-model-selection.md) | Accepted (2027-01-01) | Implemented and reconciled across Rust, Python, and WASM (`black_scholes`, `tree`, `black76`, PDE, Heston, and rough adapters) | QuantLib equity-option `[50, 100, 200]` and FX vanilla goldens pass; external rough-volatility academic fixtures remain open under record 11 |
| [0028: Callable bond model selection](valuations-bonds/0028-callable-bond-model-selection.md) | Accepted | Implemented and reconciled across native/registry routing, `HullWhite`/`BDT`/`BK` (`TreeGridPolicy`), joint LSMC, and quote marks | QuantLib, Bloomberg, published amortizing ASW, and interior-boundary BK/2F-OU LSMC benchmarks pass (2027-01-01) |
| [0029: Rate-option exercise and volatility](valuations-rates/0029-rate-option-exercise-and-volatility.md) | Accepted | Implemented and reconciled across cap/floor, European swaption, and Hull–White/LMM Bermudan swaption dispatch | Rust, Python, WASM, and QuantLib/vendor swaption and cap/floor suites pass (2027-01-01) |
| [0030: CDS survival and integration](models-and-valuations-credit/0030-cds-survival-and-integration.md) | Accepted | Single-name CDS engine selection; detailed contract in CREDIT-12 | Independent date, integral and quote checks; runtime reconciliation pending |
| [0031: Tranche loss model selection](models-and-valuations-credit/0031-tranche-loss-model-selection.md) | Accepted | Explicit finite-pool and copula selection, source identity, and reuse across valuation and risk. Runtime reconciliation pending. | Production pricing, calibration replay, and host qualification pending |
| [0032: Curve interpolation and calibration](calibration-targets/0032-curve-interpolation-and-calibration.md#accepted-decision-for-explicit-rate-curve-interpolation-and-calibration) | Accepted | Explicit factor interpolation, tails, fit selection and final artifact admission | Independent factor, tail and PCHIP checks; production qualification pending |
| [0033: Return-series VaR and ES](analytics/0033-value-at-risk-method-selection.md) | Accepted fixed historical selection | Historical scalar/summary dispatch; explicit inputs and invalid-CF errors reconciled | [Scoped implementation evidence](analytics/README.md#implementation-evidence) |

Use [ADR 0026's independent statuses](governance/0026-methodology-decisions-and-inventory.md#independent-statuses)
to distinguish agreement, observed implementation and validation evidence.
Accepted contracts and prior agreed directions retain their stated scope.
The [15 accepted analytics records](analytics/README.md#accepted-scopes-in-detailed-records)
define the implemented analytics methods; acceptance does not adopt unrelated
Draft algorithms or selection choices.

## Boundary and evidence

The [audit boundary](AUDIT_BOUNDARY.md) defines source inclusion, excluded
surfaces and the limits of inspected evidence. The catalogue records observed
algorithms, controls, branch differences and discrepancies. Remaining
implementation and qualification work is scoped in its owning records.
Numerical suites, simulations and vendor comparisons were not rerun in the
original documentation audit; subsequent analytics implementation checks are
recorded in its [inventory evidence](analytics/README.md#implementation-evidence).

The [algorithm backlog](FOLLOW_UPS.md) owns detailed reconciliation, investigation,
decision and evidence items. The [central follow-ups](../FOLLOW_UPS.md#financial-methodology-audit)
own broader work. Each action has one authoritative register entry linked back
to its record; records and inventories link to those entries or their scoped
sections instead of repeating task lists. Records retain formulas, observed
behavior, material limitations, evidence qualifications, and concise adoption
uncertainties. Neither documentation coverage nor an open item authorizes a
runtime change.

## Checking and maintaining coverage

The per-scope `coverage.json` files own classification and record mapping.
For a material methodology change, update the calculation row, owning records
and ledger alongside code, tests and references. State the intended choice,
effective caller behavior and independent implementation/validation statuses;
link unresolved work to the registers above. Source hashes describe the
audited snapshot; updating a hash alone is not an audit. The ledgers record
documentation coverage. They do not approve methods or certify numerical
correctness. [ADR 0026](governance/0026-methodology-decisions-and-inventory.md)
defines adoption and evidence requirements.
