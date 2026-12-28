# Methodology audit boundaries and qualification

The [algorithm catalogue](README.md) covers core, cashflows,
models, valuations, calibration, analytics, statements, statements-analytics,
scenarios, portfolio, margin, factor, attribution, covenants, features, curve
fitting and Arrow interchange. The former deferred domains now have detailed records,
source inventories and follow-ups.

## Source boundary

The coverage ledger enumerates all Rust files under the named crates' `src/`
trees and their Rust build generators. It includes every production valuations
family, the valuations umbrella and its builder macro crate, including runtime
items after interleaved test declarations. Embedded data and defaults that
materially select a method are inspected and linked in the owning record.
The SHA-256 ledger covers Rust source; it does not certify external inputs,
registry provenance or future data freshness.

The [root package entrypoints](../../../finstack-quant/src), Python/WASM
bindings, UI adapters and downstream host workflows are separate surfaces.
Selected caller traces may cite these surfaces, but they are outside exhaustive
source enumeration and independent host qualification. Their existence or
delegation to an audited kernel does not establish complete API, serialization
or behavioral parity. Dev-only `valuations/test-support` and `test-utils`, fuzz
targets, examples, benchmarks and external tests are supporting evidence rather
than additional production algorithm owners in this ledger.

## Evidence and adoption boundary

Detailed records distinguish decision, implementation and validation status.
Source inspection documents the implemented algorithm and its controls; it
does not accept the methodology or certify its numerical accuracy. Existing
accepted policies and prior agreed directions retain their stated scope. Across the
[current catalogue](README.md#coverage), choices not explicitly adopted retain
Draft or Proposed status. Accepted scopes are identified in their owning records;
accepting one scope does not adopt the record's remaining choices. All 15
[analytics records](analytics/README.md#accepted-scopes-in-detailed-records)
have complete scoped methodology acceptance as of 2026-11-07, with the
2026-11-08 implementation and its bounded [validation evidence](analytics/README.md#implementation-evidence)
recorded separately from the original documentation audit.
[Core-market record01](core-market/discount-evaluation.md#accepted-decision-explicit-discount-sources-and-checked-rate-extraction),
[record02](core-market/forward-projection.md#accepted-decision-explicit-index-projection-factors-and-contractual-rates),
[record03](core-market/rate-shocks.md#accepted-decision-explicit-zero-rate-shocks-and-dated-conditioning),
[record04](core-market/hazard-survival.md#accepted-decision-explicit-intensity-sources-and-local-probability-evaluation),
[record05](core-market/hazard-quotes-and-risk.md#accepted-decision-explicit-cds-observations-hazard-risk-and-recovery),
[record06](core-market/calibration-provenance.md#accepted-decision-lossless-construction-records-and-request-time-replay-qualification),
[record07](core-market/parametric-discount.md#accepted-decision-validated-nsnss-sources-and-analytic-factor-queries),
[record08](core-market/price-curves.md#accepted-decision-explicit-level-pillars-and-parameter-shocks),
[record09](core-market/basis-spreads.md#accepted-decision-source-derived-dated-zero-rate-differences),
[record10](core-market/inflation-projection.md#accepted-decision-explicit-cpi-levels-and-anchored-annual-parameter-shocks),
[record11](core-market/inflation-observations.md#accepted-decision-exact-monthly-fixing-snapshots-and-explicit-availability),
[record12](core-market/scalar-series-and-fixings.md#accepted-decision-validated-values-literal-sampling-and-qualified-exact-fixings),
[record13](core-market/dividend-events.md#accepted-decision-identified-cash-per-share-events-with-explicit-dates),
[record14](core-market/volatility-grids-and-shocks.md#accepted-decision-explicit-annual-volatility-sources-and-exact-grid-shocks),
[record15](core-market/fx-delta-quotes.md#accepted-decision-one-explicit-fx-quote-profile-and-qualified-forward-inputs),
[record16](core-market/sabr-cube-data.md#accepted-decision-canonical-sabr-sources-and-explicit-evaluated-quote-meaning),
[record17](core-market/forward-variance.md#accepted-decision-nonnegative-variance-sources-and-explicit-model-time-semantics),
[record18](core-market/base-correlation.md#accepted-decision-exact-base-correlation-sources-and-unclipped-native-shocks),
[record19](core-market/credit-index-composition.md#accepted-decision-explicit-credit-pool-composition-and-exact-issuer-contracts),
[record20](core-market/context-lifecycle.md#accepted-decision-typed-targets-and-atomic-context-lifecycle),
[record21](core-market/hierarchy-selection.md#accepted-decision-typed-selection-and-explicit-ordered-overlap),
and [record22](core-market/market-change-measurement.md#accepted-decision-explicit-comparable-quantities-and-ordered-measurement-rows)
have complete scoped acceptance as of 2026-11-08, with runtime/caller/host
reconciliation and independent qualification pending. **All 22 detailed
core-market records are accepted**, completing this area's methodology review.
Detailed reconciliation work stays in the financial register.
All 20 [core-conventions records 001–020](core-conventions/README.md) also have
complete scoped acceptance as of 2026-11-07, with reconciliation and
qualification pending. [Core-numerics record 01](core-numerics/compounding.md#accepted-decision-explicit-compounding-conversion-and-periodic-spreads)
has complete scoped acceptance as of 2026-11-07, with reconciliation and qualification
pending. [Record 02](core-numerics/value-interpolation.md#accepted-decision-validated-scalar-interpolation-and-boundary-semantics)
also has complete scoped acceptance as of 2026-11-07, with reconciliation and
qualification pending. [Record 03](core-numerics/forward-interpolation.md#accepted-decision-natural-log-discount-and-hagan-west-interpolation)
also has complete scoped acceptance as of 2026-11-07, with reconciliation and
qualification pending. [Record 04](core-numerics/quadrature.md#accepted-decision-checked-quadrature-budgets-and-measures)
also has complete scoped acceptance as of 2026-11-07, with reconciliation and
qualification pending. [Record 05](core-numerics/brent-root.md#accepted-decision-checked-brent-solving-and-bounded-search)
has complete scoped acceptance as of 2026-11-07, with runtime/caller
reconciliation and independent qualification pending. [Record 06](core-numerics/levenberg-marquardt.md#accepted-decision-checked-damped-least-squares-and-outcomes)
has complete scoped acceptance as of 2026-11-07, with runtime/caller/host
reconciliation and independent qualification pending. [Record 07](core-numerics/matrix-factorization.md#accepted-decision-checked-matrix-factors-solves-and-correlation-admission)
has complete scoped acceptance as of 2026-11-08, with runtime/caller/host
reconciliation and independent qualification pending. [Record 08](core-numerics/nearest-correlation.md#accepted-decision-explicit-nearest-correlation-projection-and-repair-limits)
has complete scoped acceptance as of 2026-11-08, with runtime/caller/host
reconciliation and independent qualification pending. [Record 09](core-numerics/sample-statistics.md#accepted-decision-checked-sums-moments-quantiles-and-mean-uncertainty)
has complete scoped acceptance as of 2026-11-08, with runtime/caller/host and
independent numerical/statistical qualification pending. [Record 10](core-numerics/realized-variance.md#accepted-decision-explicit-log-returns-and-realized-variance)
has complete scoped acceptance as of 2026-11-08, with runtime/caller/host and
independent numerical/financial qualification pending. [Record 11](core-numerics/covariance-shrinkage.md#accepted-decision-checked-scaled-identity-covariance-shrinkage)
has complete scoped acceptance as of 2026-11-08 for centered population/scaled-identity
shrinkage, stable moment/complement, checked result/error and host/credit-owner
reconciliation, with independent numerical/statistical/financial qualification pending; [Record 12](core-numerics/distribution-functions.md#accepted-decision-checked-special-functions-and-distribution-domains)
has complete scoped acceptance as of 2026-11-08 for checked scalar/distribution
domains, normal/log-tail, bounded Student-t beta and host/caller reconciliation,
with independent numerical/statistical/financial qualification pending;
[Record 13](core-numerics/binomial-mass.md#accepted-decision-checked-full-binomial-probability-mass)
has complete scoped acceptance as of 2026-11-08 for strict binomial domains/
resources, exact-mode/FMA recurrence, normalization, scratch/errors and Rust-only/
credit-owner boundaries, with runtime and independent qualification pending; [Record 14](core-numerics/beta-gamma-sampling.md#accepted-decision-checked-beta-and-gamma-sampling)
has complete scoped acceptance as of 2026-11-08 for checked RNG/shapes, stable
bounded MT/component beta ratios, endpoint/errors and Rust-only/model ownership,
with runtime and independent qualification pending;
[Record 15](core-numerics/chi-squared-inversion.md#accepted-decision-checked-chi-squared-log-tail-inversion)
has complete scoped acceptance as of2026-11-08 for closed endpoints/interior
domain, bounded log-Gamma/Brent, actual-returned-output tail gate and Rust-only/
copula ownership, with runtime and independent qualification pending; [Record 16](core-numerics/correlated-bernoulli.md#accepted-decision-strict-correlated-bernoulli-laws)
has complete scoped acceptance as of2026-11-08 for strict two-event feasibility/
nullable correlation, stable law/conditional/half-open sampling, canonical hosts
and financial ownership, with runtime and independent qualification pending; [Record 17](core-numerics/pseudorandom-and-bridge.md#accepted-decision-checked-random-draws-bridge-and-poisson-counts)
has complete scoped acceptance as of2026-11-08 for explicit PCG/checked normals,
capped stable bridge, bounded Poisson counts and caller/financial ownership,
with runtime and independent qualification pending;
[Record 18](core-numerics/sobol-sequences.md#accepted-decision-finite-period-sobol-points-and-prefix-hash-scrambling)
has complete scoped acceptance as of 2026-11-08 for fixed directions/order,
explicit seed mode, honest prefix hash guarantees, checked whole-point state/
period/buffers, caller reconciliation and estimator ownership, with runtime and
independent qualification pending.
[Record 19](core-numerics/fractional-covariance.md#accepted-decision-checked-fractional-increment-covariance)
has complete scoped acceptance as of 2026-11-08 for typed/unit-normalized fBM,
validated intervals/grids, stable bounded increment arithmetic/cancellation refusal,
checked mirrored matrices and caller/schema/financial ownership, with runtime and
independent qualification pending.
[Record 20](core-numerics/time-grids.md#accepted-decision-checked-simulation-grids-and-exact-event-knots)
has complete scoped acceptance as of 2026-11-08 for canonical knots/actual dts,
strict exact required events, checked lookup/access, bounded geometry/resources,
honest uniform recognition and removal of generic financial snapping with explicit
caller/model/host ownership, with runtime and independent qualification pending.
[Record 21](core-numerics/piecewise-coefficients.md#accepted-decision-checked-piecewise-coefficients-and-exponential-integration)
has complete scoped acceptance as of 2026-11-08 for right-continuous checked
coefficients, stable signed-kappa analytic integration without deadbands, scaled
positive-total range/zero rules and complete model/tree/host error propagation
with explicit financial ownership, with runtime and independent qualification
pending.
[Record 22](core-numerics/expression-evaluation.md#accepted-decision-checked-scalar-expressions-missing-values-and-decimal-quantization)
has complete scoped acceptance as of 2026-11-08 for bounded eager scalar syntax,
explicit exact-shape rows, NaN-only missing/invalid-calculation errors, three-valued
logic, exact binary-input decimal quantization and checked shared helpers with
explicit caller/statements/host/financial boundaries, with runtime and independent
qualification pending.
[Record 23](core-numerics/rounding-and-config.md#accepted-decision-explicit-rounding-config-local-tolerances-and-producer-metadata)
has complete scoped acceptance as of 2026-11-08 for explicit monetary config/
snapshots, local tolerance ownership, fixed embedded validation, optional actual
producer metadata and removal of obsolete global-zero/override/overlay paths,
with coordinated caller/host/replay qualification pending. [Record 24](core-numerics/numeric-wire-and-canonical.md#accepted-decision-strict-numeric-wire-and-canonical-content-identity)
has complete scoped acceptance as of 2026-11-08 for strict symmetric count,
exact monetary/date/sentinel wire boundaries and c2 serialized identity,
including duplicate/lossy-ingress rejection, explicit UTF-8 ordering/byte profile,
bounded single-pass hashing and existing host/cache reconciliation. Runtime and
independent qualification remain pending. [Record 25](core-numerics/contracts-and-diagnostics.md#accepted-decision-bounded-contract-loading-validation-and-diagnostics)
has complete scoped acceptance as of 2026-11-08 for bounded lossless loading,
exact monetary/owner validation, independent fatal-report status, nullable/exact
table values, bounded trace/error diagnostics, ordered execution and fail-closed
locks. Runtime/caller/host/schema reconciliation and independent qualification
remain pending. [Record 26](core-numerics/schema-publication.md#accepted-decision-canonical-schemas-compact-views-and-bounded-publication)
has complete scoped acceptance as of 2026-11-08 for original-graph/offline-corpus
schemas, exact examples, bounded canonical validation, compact authoring views
and staged publication. **All 26 core-numerics records are accepted**, completing
that area's methodology review; none remain Draft or Proposed. Runtime/caller/
host/schema reconciliation and independent qualification remain pending.
[Cashflows record001](cashflows/01-schedule-periods.md#accepted-decision-contractual-periods-calendars-and-day-count-context)
has complete scoped acceptance as of2026-11-08 for explicit contractual schedule
choices, original nominal references, ICMA/365L/termination context, coincident
events and checked immutable period queries. Its narrow core015 clarification
was applied in place: metadata endpoints describe actual calculation dates,
including explicit adjustment, separately from nominal references.
[Cashflows record002](cashflows/02-program-compilation.md#accepted-decision-coupon-and-payment-program-compilation)
has complete scoped acceptance as of 2026-11-08 for independent atomic windows,
explicit settlement/exchange/cutoff, globally valid overrides, atomic fallible
configuration and exact shared build paths.
[Cashflows record003](cashflows/03-principal-and-emission-order.md#accepted-decision-dated-opening-principal-signed-cash-and-atomic-event-phases)
has complete scoped acceptance as of 2026-11-08 for explicit dated opening
stock, signed settlement cash, atomic same-date principal batches, covered
history, paired terminal dates and exact explicit exchanges.
[Cashflows record004](cashflows/04-amortization.md#accepted-decision-explicit-amortization-laws-live-balance-installments-and-monetary-boundaries)
has complete scoped acceptance as of 2026-11-08 for explicit amortization laws,
exact fractions, protected final targets, stateless live-balance installments,
par effects and monetary/payment boundaries. Its removal of the obsolete owner
installment-update slot was clarified in accepted003 without changing the relative
economic phase order.
[Cashflows record005](cashflows/05-coupon-cash-and-pik.md#accepted-decision-parent-coupon-accrual-exact-splits-and-capitalization)
has complete scoped acceptance as of 2026-11-08 for original-parent prefix
weights, once-rounded parent amounts, one exact split share and conserved
cash/PIK allocation, truthful component metadata and capitalization. Accepted003
now explicitly points to005's generated-parent PIK unit/profile, retaining signed
internal contributions and separate explicit events.
[Cashflows record006](cashflows/06-floating-rate-projection.md#accepted-decision-resolved-term-observations-exact-rate-controls-and-strict-failures)
has complete scoped acceptance as of 2026-11-08 for resolved term observations,
publication-qualified exact fixing/projection, explicit exact rate controls and
one shared strict rate path without generic failure substitutes. It inherits
accepted market02/12 and cashflows005;005 now explicitly names006's admitted
Decimal-rate handoff before its separate parent-Money stage.
[Cashflows record007](cashflows/07-overnight-compounding.md#accepted-decision-resolved-overnight-blocks-cumulative-growth-and-parent-allocation)
has complete scoped acceptance as of 2026-11-09 for actual overnight quote
intervals, paired carry/shift blocks, stable frozen-quote growth replay and an
explicit fixed-bridge compound-rate amount allocation with reference-cap limits.
005 now names that overnight contribution/admission authority explicitly.
[Cashflows record008](cashflows/08-floating-replay.md#accepted-decision-parent-bound-replay-exact-full-settlement-and-explicit-timing-ownership)
has complete scoped acceptance as of2026-11-09 for immutable parent-bound state,
independent qualified observation/exact principal capture, shared full-parent
settlement, removal of generic partial/segment monetary paths and explicit
information/event timing ownership.
[Cashflows record009](cashflows/09-fees.md#accepted-decision-explicit-fee-parents-exact-amounts-and-literal-tier-selection)
has complete scoped acceptance as of2026-11-09 for explicit limited fee grids,
opening/integrated original-parent bases, exact whole-parent amounts, literal
fixed cash and strict nullable tier selection.
[Cashflows record010](cashflows/10-prepayment-and-mortality.md#accepted-decision-checked-monthly-mortality-explicit-model-clocks-and-benchmark-boundaries)
has complete scoped acceptance as of2026-11-09 for checked survival conversion,
whole-model admission, one-based monthly assumptions and explicit PSA/ABS/
lockout/vector boundaries, with actual consumer clocks and host reconciliation.
[Cashflows record011](cashflows/11-default-and-recovery-assumptions.md#accepted-decision-explicit-default-targets-strict-capacity-and-one-recovery-authority)
has complete scoped acceptance as of2026-11-09 for explicit conditional/target
interfaces, direct original-reference demand, strict represented capacity,
normalized timing and one recovery authority with truthful source/vintage limits.
[Cashflows record012](cashflows/12-schedule-lifecycle.md#accepted-decision-validated-complete-schedules-explicit-balances-and-separate-cash-views)
has complete scoped acceptance as of2026-11-09 for complete immutable source
schedules, explicit opening/through principal scope, exact closing replay and
separate native cash views without implicit residual normalization. Restricted
composition and actual product/export/host reconstruction retain their owners.
[Cashflows record013](cashflows/13-accrued-interest.md#accepted-decision-original-parent-cash-quotation-and-inclusive-first-ex-dates)
has complete scoped acceptance as of2026-11-09 for original-parent linear cash
quotation, explicit native Money/currency, inclusive first-ex boundaries and one
final restoration, removing generic compounding/PIK/configuration and inference.
[Cashflows record014](cashflows/14-aggregation-and-life.md#accepted-decision-exact-nominal-reporting-and-explicit-repayment-life)
has complete scoped acceptance as of2026-11-09 for exact native Money/PeriodPlan
reporting, typed cash-year ladders with separately owned qualified PV, and an
explicit ACT/365F repayment-stream statistic with owner-selected weights/dates.
Its correction of universal SIFMA WAL attribution does not adopt product WAL.
[Cashflows record015](cashflows/15-credit-adjusted-pv.md#accepted-decision-product-owned-credit-valuation-and-qualified-pv-reporting)
has complete scoped acceptance as of2026-11-09 removing generic credit-kind/FIFO
recovery valuation and schedule PV shortcuts. Actual product owners supply
qualified value attribution; existing core016 discounting/014 aggregation,
explicit unsupported outcomes and canonical-price reconciliation remain.
[Cashflows record016](cashflows/16-fixing-materialization.md#accepted-decision-qualified-hypothetical-fixing-materialization)
has complete scoped acceptance as of2026-11-09 for explicit required observations,
qualified frozen-forward candidates, exact conflicts and persistent hypothetical
source/role state, replacing date-window and unqualified history insertion.
All16 cashflow records are Accepted; the whole-file cashflow review is complete.
[Analytic-model record01](models-analytic/spot-vanilla-and-greeks.md#accepted-decision-checked-spot-prices-native-derivatives-and-explicit-composite-results)
has complete scoped acceptance as of2026-11-09 for checked spot BSM pricing,
raw derivative units, explicit singular Greek availability and composite
calculation behavior. [Analytic-model record02](models-analytic/forward-normal-shifted.md#accepted-decision-unit-forward-prices-and-native-model-greek-bundles)
has complete scoped acceptance as of2026-11-09 for common unit-forward pricing and
native Greek bundles, checked exact boundaries and original displacement identity,
with external product multipliers and explicit unit-output range limits.
[Analytic-model record03](models-analytic/implied-volatility-solvers.md#accepted-decision-explicit-bounded-model-inversion-and-paired-premium-acceptance)
was accepted on 2026-11-10 with one explicit model inverse, five required controls,
strict bounds/identifiable time, bounded core Brent with stable OTM objectives and
paired original-premium/time-value acceptance. Its complete24-point package
retains caller normalization, real product objectives and truthful failures.
[Analytic-model record 04](models-analytic/asian-moments.md#accepted-decision-for-discrete-asian-pricing)
was accepted on 2026-11-10 for one discrete Asian pricing API with prepared
fixing levels and independent payment discount. The decision covers the exact
geometric law, arithmetic moment matching on the future contribution, and
seasoned equity and commodity reconciliation.
[Analytic-model record 05](models-analytic/barriers-and-rebates.md#accepted-decision-for-continuous-barrier-premiums-and-cash)
was accepted on 2026-11-10 for checked continuous barrier premiums,
independent first-passage tails and explicit hit/no-hit cash timing with
bounded numerical work.
[Analytic-model record 06](models-analytic/lookback-extrema.md#accepted-decision-for-continuous-lookback-premiums)
was accepted on 2026-11-10 for checked inclusive continuous lookbacks with
qualified extrema, independent carry and discount, positive payoff components
and exact carry limits.
[Analytic-model record 07](models-analytic/quanto-drift.md#accepted-decision-for-fixed-conversion-quanto-premiums)
was accepted on 2026-11-10 for one checked normalized quanto price,
explicit payout-per-asset FX orientation and signed covariance, with
contractual conversion and quantity at the dated owner.
[Analytic-model record 08](models-analytic/heston-characteristic-function.md#accepted-decision-for-the-checked-heston-transform)
was accepted on 2026-11-10 for checked parameters, normalized cash and
share contours, the decaying affine logarithm and exact boundary laws.
[Analytic-model record 09](models-analytic/heston-fourier-integration.md#accepted-decision-for-bounded-heston-fourier-pricing)
was accepted on 2026-11-10 for one checked Heston price, exact singular
payoffs, stable OTM inversion, conservative tail enclosure and bounded mesh work.
[Analytic-model record 10](models-analytic/cos-inversion.md#accepted-decision-for-checked-cos-pricing)
was accepted on 2026-11-10 for direct bounded COS payoffs with explicit premium tolerance,
separate window and series bounds, and capped work.
[Analytic-model record 11](models-analytic/jump-characteristic-laws.md#accepted-decision-for-checked-characteristic-laws)
was accepted on 2026-11-10 for checked forward-normalized Black, Merton and variance-gamma
laws with selected contours, exact moment domains and support.
[Analytic-model record 12](models-analytic/rough-heston-riccati.md#accepted-decision-for-checked-rough-heston-pricing)
was accepted on 2026-11-10 for checked rough Heston Lewis pricing with explicit tolerances,
an analytic tail enclosure, separate time and mesh checks, and bounded work.
[Analytic-model record 13](models-analytic/sabr-expansions.md#accepted-decision-for-explicit-checked-sabr-quotes)
was accepted on 2026-11-10 for explicit SABR quote conventions, canonical parameter admission,
exact CEV distance, stable skew and Hagan midpoint time correction.
[Analytic-model record 14](models-analytic/sabr-calibration.md#accepted-decision-for-explicit-checked-sabr-calibration)
was accepted on 2026-11-10 for explicit SABR fitting, native quote-error acceptance,
literal shifts and an observed-ATM pin with a checked alpha bracket.
[Analytic-model record 15](models-analytic/sabr-smile-repair.md#accepted-decision-for-checked-sabr-smile-and-finite-grid-repair)
was accepted on 2026-11-10 for the checked ATM delta proxy, unit call grid diagnostics
and exact down-only repair with move and repricing gates.
[Analytic-model record 16](models-analytic/volatility-source-interpolation.md#accepted-decision-for-explicit-volatility-source-evaluation-and-materialization)
was accepted on 2026-11-10 for typed source evaluation, exact support and explicit boundaries,
native sigma and total-variance interpolation, qualified SABR cube modes,
strict materialization and native-unit reference moves.
[Analytic-model record 17](models-analytic/fx-delta-smiles.md#accepted-decision-for-checked-fx-delta-smiles-and-strike-materialization)
was accepted on 2026-11-10 for checked FX delta strikes and labelled pillars, strict-expiry quote
evaluation and explicit strike wings, plus exact-union materialization
with qualified row forwards.
[Analytic-model record 18](models-analytic/svi-fit-and-density.md#accepted-decision-for-checked-raw-svi-and-slice-fit-acceptance)
was accepted on 2026-11-10 for checked raw SVI, exact shape and wing boundaries, a finite density
scan, one seeded checked fit and separate annual-volatility and sampled-density
acceptance.
[Analytic-model record 19](models-analytic/dupire-local-volatility.md#accepted-decision-for-checked-dupire-extraction-and-local-volatility-grids)
was accepted on 2026-11-10 for checked fixed-moneyness Dupire stencils, explicit extraction
support and smoothing, and checked local sigma grids and simulation
consumption.
[Analytic-model record 20](models-analytic/surface-arbitrage-diagnostics.md#accepted-decision-for-checked-surface-arbitrage-diagnostics-and-coverage)
was accepted on 2026-11-10 for checked sampled call-price, common-support calendar and Dupire
sign checks, with explicit coverage and unfiltered status.
[Analytic-model record 21](models-analytic/variance-replication.md#accepted-decision-for-checked-variance-replication-and-explicit-black-wings)
was accepted on 2026-11-10 for checked forward-split variance replication, an explicit mesh
gate and selected finite-strip or full flat-Black wings.
[Analytic-model record 22](models-analytic/atm-volatility-conversion.md#accepted-decision-for-checked-price-equivalent-atm-volatility-conversion)
was accepted on 2026-11-10 for literal at-the-forward conversion using checked analytic
pricing, direct inversion and premium replay in the smaller boundary
component.
[Analytic-model record 23](models-analytic/hull-white-analytic-kernels.md#accepted-decision-for-checked-hullwhite-analytic-kernels-and-payment-measures)
was accepted on 2026-11-10 for checked scheduled Hull–White moments
and affine bonds, explicit payment-measure caplets and coupons,
exact simple futures bias and a price-equivalent term ATM Normal quote.
[Analytic-model record 24](models-analytic/rate-clock-and-projection.md#accepted-decision-for-checked-model-clocks-curve-fit-and-term-projection)
was accepted on 2026-11-10 for checked dated clock mapping, an exact
deterministic curve shift, contractual term-period reconstruction and
active fitted-state rules.
[Analytic-model record 25](models-analytic/hw1f-monte-carlo-discounting.md#accepted-decision-for-exact-joint-hullwhite-paths-and-sampling)
was accepted on 2026-11-10 for exact joint Hull–White state and log-bank
steps, explicit event and stream controls, and pair-based sampling
uncertainty.
[Analytic-model record 26](models-analytic/hw1f-issuer-lsmc.md#accepted-decision-for-checked-issuer-call-policy-training-and-pricing)
was accepted on 2026-11-10 for dated issuer-call cash, checked
continuation regression and independent pricing of a frozen policy.
[Analytic-model record 27](models-analytic/diebold-li-var.md#accepted-decision-for-checked-nelsonsiegel-factors-and-var-forecasts)
was accepted on 2026-11-10 for explicit observation cadence, checked
Nelson–Siegel factor extraction, stable VAR dynamics and marginal
fitted-yield forecasts.
[Analytic-model record 28](models-analytic/yield-pca.md#accepted-decision-for-checked-yield-change-pca-and-scenarios)
was accepted on 2026-11-11 for checked yield-change PCA, full-spectrum
variance accounting and fitted-basis reconstruction and scenarios.
All 28 analytic-model records are Accepted.
[Numerical-model record 001](models-numerical/equity-binomial-construction.md#accepted-decision-for-checked-crr-and-leisenreimer-lattices)
was accepted on 2026-11-11 for checked CRR and Leisen–Reimer
transitions, explicit lattice counts and exact vanilla payoff limits.
[Numerical-model record 002](models-numerical/dividends-and-lattice-exercise.md#accepted-decision-for-checked-escrowed-dividends-and-lattice-exercise)
was accepted on 2026-11-11 for dated ex-claim values, a common escrow
reserve horizon, exact alignment and product-qualified exercise phases.
[Numerical-model record 003](models-numerical/tree-discounting-and-induction.md#accepted-decision-for-checked-tree-discounting-and-rollback)
was accepted on 2026-11-11 for checked interval discounting, explicit
nodewise OAS, validated rollback and genuine terminal state.
[Numerical-model record 004](models-numerical/ho-lee-curve-fit.md#accepted-decision-for-checked-holee-curve-fitting)
was accepted on 2026-11-11 for origin-relative Ho–Lee targets,
checked additive row fits and one repricing gate.
[Numerical-model record 005](models-numerical/bdt-lognormal-curve-fit.md#accepted-decision-for-checked-bdt-curve-fitting)
was accepted on 2026-11-11 for strictly decreasing BDT targets,
unclamped log-rate fits and one inclusive replay gate.
[Numerical-model record 006](models-numerical/black-karasinski-trinomial.md#accepted-decision-for-checked-bk-trinomial-fitting)
was accepted on 2026-11-11 for exact conditional OU moments on a
capped trinomial, positive rate fitting and one inclusive replay gate.
[Numerical-model record 007](models-numerical/hull-white-event-grid-and-affine-bonds.md#accepted-decision-for-checked-hullwhite-event-lattices-and-node-bonds)
was accepted on 2026-11-11 for exact Hull–White event grids,
conditional OU moments, Continuous base fitting and explicit
affine exercise valuation.
[Numerical-model record 008](models-numerical/rates-credit-marginal-calibration.md#accepted-decision-for-checked-rates-credit-marginal-calibration)
was accepted on 2026-11-11 for centered binary marginals,
strict variance retention, local integrated-hazard fitting
and checked replay.
[Numerical-model record 009](models-numerical/rates-credit-coupling-and-sampling.md#accepted-decision-for-checked-rates-credit-coupling-and-path-sampling)
was accepted on 2026-11-11 for strict Bernoulli coupling, indexed
Philox midpoints and bound segment replay.
[Numerical-model record 010](models-numerical/rates-credit-coupon-folding.md#accepted-decision-for-checked-joint-credit-rollback-and-coupon-folding)
was accepted on 2026-11-11 for checked joint survival and recovery,
projection on exact index dates and a full coupon fold with explicit
exercise eligibility.
[Numerical-model record 011](models-numerical/pde-grids-interpolation-and-greeks.md#accepted-decision-for-checked-pde-grids-interpolation-and-coordinate-greeks)
was accepted on 2026-11-11 for validated spatial grids, closed-domain
value extraction and interpolated quadratic nodal derivative estimates.
[Numerical-model record 012](models-numerical/pde-spatial-stencils.md#accepted-decision-for-checked-directional-and-mixed-pde-stencils)
was accepted on 2026-11-11 for checked diffusion admission, an inclusive
central-to-one-sided drift switch and an explicit tensor mixed stencil.
[Numerical-model record 013](models-numerical/pde-boundary-elimination.md#accepted-decision-for-checked-pde-boundary-elimination-and-reconstruction)
was accepted on 2026-11-11 for shared checked edge relations, explicit
x-edge corner ownership and stage-consistent reconstruction and cache reuse.
[Numerical-model record 014](models-numerical/theta-time-march-and-thomas.md#accepted-decision-for-checked-theta-marching-and-tridiagonal-solves)
was accepted on 2026-11-11 for exact event-grid theta steps, full-interval
damping and one checked Thomas kernel with a componentwise residual gate.
[Numerical-model record 015](models-numerical/pde-exercise-projection.md#accepted-decision-for-checked-grid-based-pde-exercise)
was accepted on 2026-11-11 for exact post-step payoff comparison,
exact exercise knots and actual-spot immediate exercise at eligible
equity valuations.
[Numerical-model record 016](models-numerical/mcs-adi-time-march.md#accepted-decision-for-checked-modified-craigsneyd-adi)
was accepted on 2026-11-11 for fixed full MCS, checked factorized startup
and atomic stages with application-specific stability and price qualification.
[Numerical-model record 017](models-numerical/black-scholes-and-heston-pde-bridges.md#accepted-decision-for-checked-pde-coefficient-bridges)
was accepted on 2026-11-11 for checked bridge parameters and diffusion,
explicit edge laws, exact deterministic limits and qualified price and
risk boundaries. All 17 trees and finite differences records are accepted.
Runtime/caller/host/state reconciliation and independent qualification remain pending.

The first Monte Carlo package was accepted on 2026-11-11. Its evidence includes
source and primary references, plus independent arithmetic checks for event
time, correlation, discounting, antithetic counts and optional stopping.
Production execution, host parity and pricing qualification are pending.
[Monte Carlo record 01](models-monte-carlo/01-engine-and-estimation.md#accepted-decision-for-checked-monte-carlo-execution-and-estimation).

The second Monte Carlo package was accepted on 2026-11-11. Independent
checks cover Random123 words, open midpoint and complement arithmetic,
reflected normals, fill capacity, uniform offsets and FNV seed framing.
Runtime, host replay and model qualification are pending.
[Monte Carlo record 02](models-monte-carlo/02-random-streams.md#accepted-decision-for-checked-philox-streams-and-seed-derivation).

The third Monte Carlo package was accepted on 2026-11-11. Independent
checks cover dyadic budget admission, seed and address arithmetic, bridge
geometry, equal weighting and finite-grid limits. Runtime, host and price
qualification are pending.
[Monte Carlo record 03](models-monte-carlo/03-randomized-qmc.md#accepted-decision-for-whole-path-sobol-pricing-and-replicate-diagnostics).

The fourth Monte Carlo package was accepted on 2026-11-11. Independent
checks cover transition range, cumulative carry, log covariance,
dated ATM variance and local-volatility steps. Runtime, host parity
and production pricing qualification are pending.
[Monte Carlo record 04](models-monte-carlo/04-lognormal-diffusions.md#accepted-decision-for-checked-gbm-and-local-volatility-paths).

The fifth Monte Carlo package was accepted on 2026-11-11. Independent
checks cover Euler range, additive Brownian covariance, exact OU limits
and the effect of unequal reversion speeds on step covariance.
Runtime, host parity and model qualification are pending.
[Monte Carlo record 05](models-monte-carlo/05-generic-steppers.md#accepted-decision-for-checked-coordinatewise-euler-and-exact-gaussian-steps).

The sixth Monte Carlo package was accepted on 2026-11-11. Independent
checks cover delayed cash claim values, mixed jump order, adjacent
knots, small positive widths and floor-sensitive forward moments.
Runtime, host parity and financial qualification are pending.
[Monte Carlo record 06](models-monte-carlo/06-cash-dividend-jumps.md#accepted-decision-for-checked-discrete-dividend-jumps-on-exact-grid-knots).

The seventh Monte Carlo package was accepted on 2026-11-11. Independent
checks cover scheduled endpoint moments, exact stored times, extreme
mean and noise arithmetic, and the difference between mean-level fit
and discount replay. Runtime, host and product qualification are pending.
[Monte Carlo record 07](models-monte-carlo/07-hull-white.md#accepted-decision-for-checked-hullwhite-endpoints-and-curve-fit-boundaries).

The eighth Monte Carlo package was accepted on 2026-11-11. Independent
checks cover conditional moments, the switch boundary, the positive
mixture tail, log-moment range, zero atoms and signed CIR++ projection.
Runtime, host and product qualification are pending.
[Monte Carlo record 08](models-monte-carlo/08-cir-qe.md#accepted-decision-for-checked-cir-and-cir-quadratic-exponential-paths).

The ninth Monte Carlo package was accepted on 2026-11-11. Independent Heston checks
cover the QE mixture atom, both moment poles, centered leverage,
deterministic variance and exact carry endpoints. Runtime, host and
product qualification are pending.
[Monte Carlo record 09](models-monte-carlo/09-heston-qe.md#accepted-decision-for-checked-heston-qe-m-paths).

The tenth Monte Carlo package was accepted on 2026-11-11. Independent LMM
examples cover displaced support, checked step arithmetic, exact tenor and
payment-bond identities and finite-step bias in deflated bond moments.
Runtime, host and product qualification are pending.
[Monte Carlo record 10](models-monte-carlo/10-lmm.md#accepted-decision-for-checked-terminal-measure-lmm-paths).

The eleventh Monte Carlo package was accepted on 2026-11-11. Independent checks
cover clipped utilization moments, left-spread coupling, exact limits,
scaled arithmetic and latent-normal and bank covariances. Runtime,
host and product qualification are pending.
[Monte Carlo record 11](models-monte-carlo/11-credit-line.md#accepted-decision-for-checked-revolving-credit-paths).

The twelfth Monte Carlo package was accepted on 2026-11-11. Independent
Schwartz–Smith checks cover covariance and partition moments, near-singular variance,
factor initialization and one-expiry log forward pinning. Runtime, host
and product qualification are pending.
[Monte Carlo record 12](models-monte-carlo/12-schwartz-smith.md#accepted-decision-for-checked-schwartzsmith-paths-and-expectations).

The thirteenth Monte Carlo package was accepted on 2026-11-11. Independent
fractional noise checks cover window covariance, newest-cell conditioning, actual
grid geometry, sampled RL variance and Gaussian compensation. Runtime,
host and product qualification are pending.
[Monte Carlo record 13](models-monte-carlo/13-fractional-noise.md#accepted-decision-for-checked-fractional-noise-and-volterra-drivers).

The fourteenth Monte Carlo package was accepted on 2026-11-11.
Independent rough Bergomi checks cover variance break alignment, numerical scale,
finite-grid moments, parity and a two-cell option benchmark. Runtime,
host and product qualification are pending.
[Monte Carlo record 14](models-monte-carlo/14-rough-bergomi.md#accepted-decision-for-checked-rough-bergomi-spot-and-pricing).

The fifteenth Monte Carlo package was accepted on 2026-11-11.
Independent rough Heston checks cover actual-knot weights, newest-cell
moments, the zero atom and two-cell European pricing. The variance step
was amended on 2026-12-22 to match conditional moments.
Runtime, host and product qualification are pending.
[Monte Carlo record 15](models-monte-carlo/15-rough-heston.md#accepted-decision-for-checked-rough-heston-paths-and-pricing).

The sixteenth Monte Carlo package was accepted on 2026-11-11.
Independent rough Cheyette checks cover amplitude units, coarse-grid
positivity, Gaussian endpoint moments, within-cell covariance and the
discount integration boundary. Runtime, host, grid-convergence and
financial qualification are pending.
[Monte Carlo record 16](models-monte-carlo/16-rough-cheyette.md#accepted-decision-for-checked-rough-cheyette-paths).

The seventeenth Monte Carlo package was accepted on 2026-11-11.
Independent checks cover signed terminal settlements, strict digital
ties, scaled arithmetic, repeated Asian fixings and a tied-grid geometric
control. Runtime, host and product qualification are pending.
[Monte Carlo record 17](models-monte-carlo/17-vanilla-and-asian.md#accepted-decision-for-checked-terminal-and-asian-payoffs).

The eighteenth Monte Carlo package was accepted on 2026-11-11.
Independent barrier checks cover small crossing probabilities, exact
carry breaks, first-passage timing and discounting, and continuous GBM parity.
Runtime, host, Heston refinement and product qualification are pending.
[Monte Carlo record 18](models-monte-carlo/18-barrier-monitoring.md#accepted-decision-for-checked-monte-carlo-barrier-monitoring-and-rebates).

The nineteenth Monte Carlo package was accepted on 2026-11-11.
Independent lookback checks cover terminal eligibility, historical-only
settlement, conditional extrema, small excursions, carry breaks and
continuous GBM prices.
Runtime, host and dated product qualification are pending.
[Monte Carlo record 19](models-monte-carlo/19-lookback-monitoring.md#accepted-decision-for-checked-monte-carlo-lookback-extrema).

The twentieth Monte Carlo package was accepted on 2026-11-11.
Independent autocallable checks cover coupon and call ordering, memory,
exact discrete downside touch, all three redemption formulas and distinct
dated cash. Runtime, host and dated product qualification are pending.
[Monte Carlo record 20](models-monte-carlo/20-autocallable.md#accepted-decision-for-checked-monte-carlo-autocallable-payoffs).

The twenty-first Monte Carlo package was accepted on 2026-11-11.
Independent cliquet checks cover strike setting, both accumulation modes,
fully observed settlement, mixed-scale arithmetic and one- and two-period
prices. Runtime, host and dated product qualification are pending.
[Monte Carlo record 21](models-monte-carlo/21-cliquet.md#accepted-decision-for-checked-monte-carlo-cliquet-payoffs).

The twenty-second Monte Carlo package was accepted on 2026-11-11.
Independent range accrual checks cover tied rows, fixed counts, inclusive
boundaries, scaled coupon arithmetic, dated carry and marginal price benchmarks.
Runtime, host and dated product qualification are pending.
[Monte Carlo record 22](models-monte-carlo/22-range-accrual.md#accepted-decision-for-checked-monte-carlo-range-accrual).

The twenty-third Monte Carlo package was accepted on 2026-11-11.
Independent examples cover the exact exercise clock, antithetic group
admission, frozen origin selection, look-ahead, deterministic exercise
and an optimal two-date GBM put.
Runtime, host and financial qualification are pending.
[Monte Carlo record 23](models-monte-carlo/23-lsmc-exercise.md#accepted-decision-for-checked-holder-exercise-policy-training-and-pricing).

The twenty-fourth Monte Carlo package was accepted on 2026-11-11.
Independent examples cover basis equivalence, shifted standardization,
singular rank, frozen replay and manufactured multivariate continuation.
Runtime, host and financial qualification are pending.
[Monte Carlo record 24](models-monte-carlo/24-regression-policies.md#accepted-decision-for-checked-continuation-regression).

The twenty-fifth Monte Carlo package was accepted on 2026-11-11.
Independent examples cover rounded spot geometry, stored-PV
cancellation, antithetic group uncertainty, work counts and
European GBM finite-stencil targets.
Runtime, host and broader sensitivity qualification are pending.
[Monte Carlo record 25](models-monte-carlo/25-finite-difference-greeks.md#accepted-decision-for-checked-paired-monte-carlo-spot-greeks).

The twenty-sixth Monte Carlo package was accepted on 2026-11-11.
Independent examples cover terminal and joint scores, rounded shock
loss, scaled Greek products and antithetic weighting. Runtime, host and broader
sensitivity qualification are pending.
[Monte Carlo record 26](models-monte-carlo/26-likelihood-ratio-greeks.md#accepted-decision-for-checked-gbm-likelihood-ratio-greeks).

The twenty-seventh Monte Carlo package was accepted on 2026-11-11.
Independent examples cover same-sample bias, grouped fitting, constant
and tiny controls, and the ideal seasoned Asian control expectation
and payment discount.
Runtime, dated product and host qualification are pending.
[Monte Carlo record 27](models-monte-carlo/27-control-variate.md#accepted-decision-for-checked-single-control-monte-carlo-pricing).

The twenty-eighth Monte Carlo package was accepted on 2026-11-11.
Independent examples cover fixed-size membership, storage boundaries,
actual knots, subset quantiles and timed cash export. Runtime, host and
financial qualification are pending.
[Monte Carlo record 28](models-monte-carlo/28-capture-and-simulation-contracts.md#accepted-decision-for-checked-path-capture-and-raw-simulation).

The first credit and liquidity package was accepted on 2026-11-11.
Independent examples cover selected distress-score coefficients,
boundary classification, historical SIZE scaling, leverage basis and
numerical range. Runtime, host and empirical qualification are pending.
[Credit record 01](models-and-valuations-credit/01-financial-distress-scores.md#accepted-decision-for-checked-financial-distress-scores).

The second credit and liquidity package was accepted on 2026-11-11.
Independent examples cover the conditional Gaussian mean, endpoint
and cohort semantics, complete PD bands and exact factor selection.
Runtime, host, empirical and regulatory qualification are pending.
[Credit record 02](models-and-valuations-credit/02-pd-scales-and-rating-data.md#accepted-decision-for-checked-pd-transforms-and-explicit-rating-data).

The third credit and liquidity package was accepted on 2026-11-11.
Independent examples cover two-state incidence, generator correction and
fit residuals, a valid complex-spectrum chain and competing absorbing states.
Runtime, host, sampling and empirical qualification are pending.
[Credit record 03](models-and-valuations-credit/03-rating-migration.md#accepted-decision-for-checked-rating-migration-generator-fitting-and-paths).

The fourth credit and liquidity package was accepted on 2026-11-11.
Independent examples cover first-passage and jump tails, CreditGrades
origin conditioning, equity and PD reprice, multiple CDS proxy roots,
near-par debt loss and asset-path numerical boundaries. Runtime, host,
market and empirical qualification are pending.
[Credit record 04](models-and-valuations-credit/04-structural-default.md#accepted-decision-for-checked-structural-default-models-and-calibrated-outputs).

The fifth credit and liquidity package was accepted on 2026-11-11.
Independent examples cover leverage and range, local hazard and CIR
anchoring, sigmoid tails, origin touch, paired payoffs and discrete
monitoring. Runtime, host, market and issuer-policy qualification are pending.
[Credit record 05](models-and-valuations-credit/05-hazard-and-toggle.md#accepted-decision-for-checked-leverage-hazard-and-pik-election-models).

The sixth credit and liquidity package was accepted on 2026-11-12.
Independent examples cover dilution and EAD range, workout timing,
downturn and beta tails, and pledged-pool and priority conservation.
Runtime, host, empirical and regulatory qualification are pending.
[Credit record 06](models-and-valuations-credit/06-recovery-and-lgd.md#accepted-decision-for-checked-exposure-loss-and-recovery-allocations),
[core beta-quantile amendment](core-numerics/distribution-functions.md#accepted-amendment-checked-rust-beta-quantile).

The seventh credit and liquidity package was accepted on 2026-11-12.
Independent examples cover tiny CDR, Student-t shared scales, lognormal
intensity and capped-rate expectations, persistence, granularity and
draw alignment. Runtime, host and product qualification are pending.
[Credit record 07](models-and-valuations-credit/07-pool-defaults.md#accepted-decision-for-checked-pool-default-rates-and-period-copula-resolution).

The eighth credit and liquidity package was accepted on 2026-11-12.
Independent examples cover nonlinear SMM expectations, refinancing and
burnout, regime persistence and transition limits, and matrix shocks.
Runtime, host, market and product qualification are pending.
[Credit record 08](models-and-valuations-credit/08-prepayment-and-pool-correlation.md#accepted-decision-for-checked-prepayment-and-pool-correlation).

The ninth credit and liquidity package was accepted on 2026-11-12.
Independent examples cover probability tails, random-loading calibration,
fixed quadrature, paired Student-t integration and factor coordinates.
Runtime, host and product qualification are pending.
[Credit record 09](models-and-valuations-credit/09-copula-kernels.md#accepted-decision-for-checked-copula-laws-and-latent-factors).

The tenth credit and liquidity package was accepted on 2026-11-12.
Independent examples cover loading admission, shared scales, recovery on
default, role addressing, empirical tail mass and tranche boundaries.
Runtime, host, calibration and sampling qualification are pending.
[Credit record 10](models-and-valuations-credit/10-portfolio-loss-and-correlated-recovery.md#accepted-decision-for-checked-portfolio-loss-and-correlated-recovery).

The eleventh credit and liquidity package was accepted on 2026-11-12.
Independent examples cover quote geometry, spread and turnover estimators,
execution units and bucket scores, spread stress and liquidation capacity.
Runtime, host and empirical qualification are pending.
[Credit record 11](models-and-valuations-credit/11-liquidity.md#accepted-decision-for-checked-liquidity-and-execution-estimates).

The twelfth credit and liquidity package was accepted on 2026-11-13.
Independent examples cover included maturity, rolled coupons, mixed clocks,
default settlement, stable integration and quote/settlement algebra. Runtime,
host, calibration and external-reference qualification are pending.
[Credit record 12](models-and-valuations-credit/12-cds-legs.md#accepted-decision-for-checked-cds-legs-and-quote-basis).

The thirteenth credit and liquidity package was accepted on 2026-11-13.
Independent examples cover bump normalization, rate and recovery bases,
covered loss, default settlement and the expired margin proxy. Runtime,
host, calibration and margin qualification remain pending.
[Credit record 13](models-and-valuations-credit/13-cds-and-index-risk.md#accepted-decision-for-checked-cds-and-index-risk).

The fourteenth credit and liquidity package was accepted on 2026-11-13.
Independent examples cover original-weight allocation, clean and dirty
quotes, retained earned cash, confirmed events and default timing. Runtime,
host and external-reference qualification remain pending.
[Credit record 14](models-and-valuations-credit/14-index-valuation.md#accepted-decision-for-checked-cds-index-valuation-and-cashflows).

The fifteenth credit and liquidity package was accepted on 2026-11-13.
Independent examples cover the two-root case, the replacement fit and
parity, settlement normalization, front-end protection and strike factors.
Runtime, host and external-reference qualification remain pending.
[Credit record 15](models-and-valuations-credit/15-cds-option-quadrature.md#accepted-decision-for-checked-cds-option-valuation).

The sixteenth credit and liquidity package was accepted on 2026-11-13.
Independent examples cover matched spread stencils, clock decay and
parity, rate and recovery bases, and inversion near structural or numerical
flatness. Runtime, market replay, host and external qualification remain pending.
[Credit record 16](models-and-valuations-credit/16-cds-option-risk-and-inversion.md#accepted-decision-for-checked-cds-option-risk-and-implied-volatility).

The seventeenth credit and liquidity package was accepted on 2026-11-13.
Independent examples cover seasoned geometry, exact and split-grid
expectations, factor endpoints and inconsistent tranchelets. Runtime,
calibration, dated market and host qualification remain pending.
[Credit record 17](models-and-valuations-credit/17-tranche-loss-distribution.md#accepted-decision-for-checked-finite-pool-tranche-losses).

The eighteenth credit and liquidity package was accepted on 2026-11-13.
Independent examples cover daily cash and discount dates, heterogeneous
timing, maturity and partial settlement, and clean versus actual upfront.
Runtime, dated market, calibration and host qualification remain pending.
[Credit record 18](models-and-valuations-credit/18-tranche-projection.md#accepted-decision-for-checked-tranche-cashflows-and-settlement).

The nineteenth credit and liquidity package was accepted on 2026-11-13.
Independent examples cover correlation boundaries, credit and rate stencils,
recovery bases, economic default risk and asymmetric allowances. Runtime,
replay, dated market and host qualification remain pending.
[Credit record 19](models-and-valuations-credit/19-tranche-risk.md#accepted-decision-for-checked-tranche-risk-and-default-scenarios).

The twentieth credit and liquidity package was accepted on 2026-11-13.
Independent examples cover holder PV, hurdle ties, face-value ratios,
exact decimal gain, repurchase prices, fees and gross leverage. Runtime
and host qualification remain pending.
[Credit record 20](models-and-valuations-credit/20-liability-management.md#accepted-decision-for-checked-exchange-and-liability-management-arithmetic).

The first shared valuation framework package was accepted on 2026-11-13.
Independent examples cover composite dispatch, raw risk precision, duplicate
input keys, active volatility source selection and metric identity.
Runtime, replay and host qualification remain pending.
[Valuation framework record 01](valuations-framework/pricing-lifecycle.md#accepted-decision-for-checked-valuation-dispatch-and-lifecycle).

The second shared valuation framework package was accepted on 2026-11-13.
Independent examples cover volatility-clock conversion, Hull–White knot
precision, dated GBM carry and exact seed transport. Runtime, fit replay and
host qualification remain pending.
[Valuation framework record 02](valuations-framework/model-resolution.md#accepted-decision-for-checked-valuation-model-inputs-and-controls).

The third shared valuation framework package was accepted on 2026-11-13.
Independent examples cover reference changes, clearing cash, Black and Normal
pricing, dated lattice discounting and false Gamma stability. Runtime, venue
settlement, lattice accuracy and host qualification remain pending.
[Valuation framework record 03](valuations-framework/listed-products.md#accepted-decision-for-checked-listed-futures-and-options).

The fourth shared valuation framework package was accepted on 2026-11-13.
Independent examples cover full and clipped quote periods, holiday weights,
same-day publication changes, cutoff derivatives and numerical cancellation.
Runtime, dated fixing and host qualification remain pending.
[Valuation framework record 04](valuations-framework/overnight-projection.md#accepted-decision-for-checked-overnight-projection-and-quote-risk).

The fifth shared valuation framework package was accepted on 2026-11-13.
Independent examples cover exact dates, source interpolation, local hazard,
variance retention, recovery and floating coupon normalization. Runtime,
product-price, risk and host qualification remain pending.
[Valuation framework record 05](valuations-framework/rates-credit-grid.md#accepted-decision-for-checked-dated-rates-credit-valuation).

The sixth shared valuation framework package was accepted on 2026-11-13.
Independent examples cover lagged and same-day cash, term and overnight
accrual, signed legs and spread replacement scope. Runtime, dated product
and host qualification remain pending.
[Valuation framework record 06](valuations-framework/trs-legs.md#accepted-decision-for-checked-trs-legs-and-par-spread).

The seventh shared valuation framework package was accepted on 2026-11-13.
Independent examples cover holiday cadence, publication counts, variance
estimators, exact grid lookup and deferred barrier monitoring. Runtime,
product-price and host qualification remain pending.
[Valuation framework record 07](valuations-framework/observation-grids.md#accepted-decision-for-checked-observation-schedules-and-monitoring-grids).

The eighth shared valuation framework package was accepted on 2026-11-13.
Independent examples cover dependency order, key and reporting collisions,
sparse results, unit normalization and signed FX aggregation. Runtime,
reporting and host qualification remain pending.
[Valuation framework record 08](valuations-framework/metric-orchestration.md#accepted-decision-for-checked-metric-orchestration-and-reporting).

The ninth shared valuation framework package was accepted on 2026-11-13.
Independent examples cover represented stencils, direct and quote DV01,
nonlinear bucket sums and volatility shock direction. Runtime,
calibration-replay and host qualification remain pending.
[Valuation framework record 09](valuations-framework/finite-difference-rates.md#accepted-decision-for-checked-finite-differences-and-rate-risk).

The tenth shared valuation framework package was accepted on 2026-11-13.
Independent examples cover the quote, hazard, recovery and settlement bases.
Runtime, calibration-replay and host qualification remain pending.
[Valuation framework record 10](valuations-framework/credit-sensitivities.md#accepted-decision-for-checked-credit-sensitivities).

The eleventh shared valuation framework package was accepted on 2026-11-13.
Independent examples cover represented stencils, quote scales, FX direction,
sparse bucket reconciliation and distinct theta bases. Runtime, financial
accuracy and host qualification remain pending.
[Valuation framework record 11](valuations-framework/option-sensitivities.md#accepted-decision-for-checked-option-and-fx-sensitivities).

The twelfth shared valuation framework package was accepted on 2026-11-13.
Independent examples cover represented stencils, quote replay, relative spot
units and attribution. Runtime, calibration-replay, financial accuracy and
host qualification remain pending.
[Valuation framework record 12](valuations-framework/cross-factor-risk.md#accepted-decision-for-checked-cross-factor-risk).

The thirteenth shared valuation framework package was accepted on 2026-11-14.
Independent examples cover cash cuts, dated conditioning, carry, funding
and quote breakevens. Runtime, product and host qualification remain pending.
[Valuation framework record 13](valuations-framework/carry-theta-breakeven.md#accepted-decision-for-checked-horizon-theta-carry-and-breakeven).

The fourteenth shared valuation framework package was accepted on 2026-11-14.
Independent examples cover tail estimators, scenario FX, aggregation and
represented Taylor stencils. Runtime, replay, financial accuracy and host
qualification remain pending.
[Valuation framework record 14](valuations-framework/historical-risk.md#accepted-decision-for-checked-historical-scenario-risk).

The fifteenth shared valuation framework package was accepted on 2026-11-14.
Independent examples cover settlement, term projection, accrual, credit
probability and reconciliation. Runtime, product and host qualification
remain pending.
[Valuation framework record 15](valuations-framework/cashflow-export.md#accepted-decision-for-checked-cashflow-valuation-and-export).

The sixteenth shared valuation framework package was accepted on 2026-11-14.
Bounded checks cover embedded metadata, exact selection, dated applicability
and selected financial examples. Full row, runtime, replay and host
qualification remain pending.
[Valuation framework record 16](valuations-framework/convention-selection.md#accepted-decision-for-checked-convention-selection-and-dated-sources).

The seventeenth shared valuation framework package was accepted on 2026-11-14.
Bounded checks cover lag geometry, release eligibility, issuer references and
effective rates. Runtime, calibration, product and host qualification remain pending.
[Valuation framework record 17](valuations-framework/inflation-references.md#accepted-decision-for-checked-inflation-references-and-information-dates).

The eighteenth shared valuation framework package was accepted on 2026-11-14.
Bounded checks cover shock definitions, tenor allocation and netting identity.
Runtime, quote replay, margin reporting and host qualification remain pending.
[Valuation framework record 18](valuations-framework/margin-bridge.md#accepted-decision-for-checked-margin-repricing-and-identity).

The nineteenth shared valuation framework package was accepted on 2026-11-14.
Bounded checks cover leg dates and signs, issuer lockout, convertible triggers,
quanto orientation, credit scale, PIK allocation and estimator arithmetic.
Runtime, product, calibration and host qualification remain pending.
[Valuation framework record 19](valuations-framework/shared-contract-controls.md#accepted-decision-for-checked-shared-contract-and-stochastic-controls).

The twentieth shared valuation framework package was accepted on 2026-11-14,
completing adoption of the 20 detailed records. Isolated Rust compiler and
execution probes cover current derive behavior and proposed evaluation order.
Product, workspace and host qualification remain pending.
[Valuation framework record 20](valuations-framework/builder-validation.md#accepted-decision-for-checked-generated-financial-builders).

The first rates valuation package was accepted on 2026-11-14.
Bounded checks cover date resolution, positive simple growth, signed cash,
holder and trade cuts and quote inversion. Runtime, calibration and host
qualification remain pending.
[Rates valuation record 01](valuations-rates/01-deposits.md#accepted-decision-for-checked-deposit-cashflows-and-quote-inversion).

The second rates valuation package was accepted on 2026-11-14.
Bounded checks cover benchmark dates, fixing selection, upfront settlement
and direct risk. Runtime, calibration, reporting and host qualification remain pending.
[Rates valuation record 02](valuations-rates/02-fra.md#accepted-decision-for-checked-fra-fixing-settlement-and-risk).

The third rates valuation package was accepted on 2026-11-14.
Bounded checks cover term and overnight coupons, settlement cuts, par and
direct risk. Runtime, calibration, margin and host qualification remain pending.
[Rates valuation record 03](valuations-rates/03-interest-rate-swaps.md#accepted-decision-for-checked-interest-rate-swap-cashflows-and-risk).

The fourth rates valuation package was accepted on 2026-11-14.
Bounded checks cover leg discounting, contractual spread weights, positive
and zero spread coefficients, absolute and incremental quotes, and direct risk.
Runtime, calibration and host qualification remain pending.
[Rates valuation record 04](valuations-rates/04-basis-swaps.md#accepted-decision-for-checked-basis-swap-cashflows-and-par-spreads).

The fifth rates valuation package was accepted on 2026-11-14.
Bounded checks cover payoff and premium, quote families, Hull–White term
scaling and overnight covariance. Runtime, model, calibration and host
qualification remain pending.
[Rates valuation record 05](valuations-rates/05-cap-floor-pricing.md#accepted-decision-for-checked-cap-and-floor-optionlet-pricing).

The sixth rates valuation package was accepted on 2026-11-14.
Bounded arithmetic checks cover repeated cutoff quote derivatives,
discount risk, signed holder theta and gross premium inversion limits.
Runtime, model, calibration and host qualification remain pending.
[Rates valuation record 06](valuations-rates/06-cap-floor-risk.md#accepted-decision-for-checked-cap-and-floor-risk-and-implied-volatility).

The seventh rates valuation package was accepted on 2026-11-14.
Bounded checks cover forward cashflows, dated settlement annuity and cash,
quote Greeks, discount risk, clock conversion and inverse bounds.
Runtime, model, calibration and host qualification remain pending.
[Rates valuation record 07](valuations-rates/07-european-swaptions.md#accepted-decision-for-checked-european-swaption-pricing-and-risk).

The eighth rates valuation package was accepted on 2026-11-14.
Bounded checks cover exact coupon timing, tree actions and exercise mass,
joint discounting, a bond-option reference, held-out policy and raw risk.
Runtime, numerical, calibration and host qualification remain pending.
[Rates valuation record 08](valuations-rates/08-hull-white-swaptions.md#accepted-decision-for-checked-hull-white-swaption-exercise-and-risk).

The ninth rates valuation package was accepted on 2026-11-14.
Bounded checks cover support and retained loadings, terminal discounting,
a one-forward price reference, sparse exercise and paired risk arithmetic.
Runtime, numerical, calibration and host qualification remain pending.
[Rates valuation record 09](valuations-rates/09-lmm-bermudans.md#accepted-decision-for-checked-lmm-bermudan-pricing-and-risk).

The tenth rates valuation package was accepted on 2026-11-14.
Bounded checks cover weighted observation blocks, early term fixing,
Gaussian covariance, clearing variation and separate option risk axes.
Runtime, numerical, calibration and host qualification remain pending.
[Rates valuation record 10](valuations-rates/10-rate-futures.md#accepted-decision-for-checked-rate-futures-and-futures-option-risk).

The eleventh rates valuation package was accepted on 2026-11-14.
Bounded checks cover the reference forward, signed payment delay and
stubs, payment eligibility, local collar coherence and full mixed risk.
Runtime, model and host qualification remain pending.
[Rates valuation record 11](valuations-rates/11-cms-convexity.md#accepted-decision-for-checked-cms-convexity-pricing-and-risk).

The twelfth rates valuation package was accepted on 2026-11-14.
Bounded checks cover quote geometry, support sensitivity, payment parity
and weighted coupons. Runtime, model, market and host qualification remain pending.
[Rates valuation record 12](valuations-rates/12-cms-replication.md#accepted-decision-for-checked-cms-smile-replication-and-risk).

The thirteenth rates valuation package was accepted on 2026-11-14.
Bounded checks cover lag and index basis, leap stubs, periodic coupon cash,
par and CPI risk. Runtime, calibration and host qualification remain pending.
[Rates valuation record 13](valuations-rates/13-inflation-swaps.md#accepted-decision-for-checked-inflation-swap-cashflows-and-risk).

The fourteenth rates valuation package was accepted on 2026-11-14.
Independent arithmetic covers stub and known payoffs, publication expiry,
ratio parity, Normal vega and CPI growth risk. Runtime, market and host
qualification remain pending.
[Rates valuation record 14](valuations-rates/14-inflation-options.md#accepted-decision-for-checked-inflation-option-cashflows-expiry-and-risk).

The fifteenth rates valuation package was accepted on 2026-11-14.
Independent arithmetic covers overnight settlement and negative interest,
haircut coverage, and the funding and discount reprices. Runtime, market,
margin and host qualification remain pending.
[Rates valuation record 15](valuations-rates/15-repo.md#accepted-decision-for-checked-repo-cashflows-collateral-and-risk).

The sixteenth rates valuation package was accepted on 2026-11-14.
Independent arithmetic covers principal resets, dated FX conversion,
cashflow and covariance differences, spread and directed risk. Runtime,
market, calibration and host qualification remain pending.
[Rates valuation record 16](valuations-rates/16-cross-currency-swaps.md#accepted-decision-for-checked-cross-currency-swap-cashflows-fx-resets-and-risk).

The seventeenth rates valuation package was accepted on 2026-11-14.
Independent arithmetic covers known and reduced payoffs, the zero-strike
exchange law, a fixed-order integration discrepancy and independent
convergence. Runtime, market and host qualification remain pending.
[Rates valuation record 17](valuations-rates/17-cms-spread.md#accepted-decision-for-checked-cms-spread-cashflows-model-and-risk).

The first bond valuation package was accepted on 2026-11-14.
Independent examples cover delayed cash, PIK and principal phases,
and buyer and holder entitlement. Runtime, market and host
qualification remain pending.
[Bond valuation record 01](valuations-bonds/01-schedule-and-holder-cashflows.md#accepted-decision-for-checked-bond-schedules-and-holder-cash).

The second bond valuation package was accepted on 2026-11-14.
Independent examples cover settlement eligibility, detached and
intervening claims, signed accrued and quote carry, and yield and model
time. Runtime, market, model and host qualification remain pending.
[Bond valuation record 02](valuations-bonds/02-settlement-and-clocks.md#accepted-decision-for-checked-bond-settlement-quote-carry-and-clocks).

The third bond valuation package was accepted on 2026-11-14.
Independent examples cover quote marks, signed spread discounting,
fractional recovery, repayment lags and local hazard limits. Runtime,
market, model and host qualification remain pending.
[Bond valuation record 03](valuations-bonds/03-pv-models.md#accepted-decision-for-checked-bond-pv-selection-and-fractional-recovery-of-par).

The fourth bond valuation package was accepted on 2026-11-14.
Independent examples cover exact dated nodes, cash ordering, make-whole
accrued, call thresholds and nodewise OAS. Runtime, fit, convergence,
market and host qualification remain pending.
[Bond valuation record 04](valuations-bonds/04-rates-tree-exercise.md#accepted-decision-for-checked-bond-rates-trees-and-exercise).

The fifth bond valuation package was accepted on 2026-11-14.
Independent examples cover MOIC and XIRR thresholds, actual cash dates,
exercise-phase eligibility, payable accrued and optional par terms.
Runtime, contract, path replay and host qualification remain pending.
[Bond valuation record 05](valuations-bonds/05-return-floors.md#accepted-decision-for-checked-issue-basis-return-floors).

The sixth bond valuation package was accepted on 2026-11-14.
Independent examples cover normalized index gross, overnight blocks,
cash/PIK and entitlement, lagged repayment exposure and affine rollback.
Runtime, stochastic calibration, market, risk and host qualification remain pending.
[Bond valuation record 06](valuations-bonds/06-joint-coupon-replay.md#accepted-decision-for-checked-joint-bond-payoff-and-recovery-replay).

The seventh bond valuation package was accepted on 2026-11-14.
Independent examples cover decision-time continuation, conditioning
before a strike floor, independent-group counts and pricing uncertainty.
Runtime, economic fit, pricing, risk and host qualification remain pending.
[Bond valuation record 07](valuations-bonds/07-lsmc-policy.md#accepted-decision-for-checked-joint-bond-exercise-policy-and-make-whole).

The eighth bond valuation package was accepted on 2026-11-14.
Independent examples cover terminal and bridge default, recovery timing,
PIK phases, paired estimation, fractional loss tails and signed spreads.
Runtime, stochastic convergence, market and host qualification remain pending.
[Bond valuation record 08](valuations-bonds/08-merton-simulation.md#accepted-decision-for-checked-structural-bond-simulation-and-outputs).

The ninth bond valuation package was accepted on 2026-11-14.
Independent examples cover accrued and claim carry, consistent curve
basis, discontinuous trial prices, non-identification and independent
cash validation. Runtime, stochastic fit, market, risk and host
qualification remain pending.
[Bond valuation record 09](valuations-bonds/09-merton-calibration.md#accepted-decision-for-checked-cash-equivalent-structural-calibration).

The tenth bond valuation package was accepted on 2026-11-14.
Independent examples cover final-period formulas, detached and
co-dated cash, inverse uniqueness and the Japanese simple-yield clock.
Runtime, market-specific quote, risk and host qualification remain pending.
[Bond valuation record 10](valuations-bonds/10-quoted-yield.md#accepted-decision-for-checked-settlement-yield-and-price-inversion).

Bond valuation record 11 was accepted on 2026-11-14. Independent
checks cover issuer-controlled branch selection and ties, complete
inverse admission, branch-dependent I-spread ambiguity and phased
redemption. Contractual, market-quote, runtime and host qualification remain pending.
[Bond valuation record 11](valuations-bonds/11-workout-yield.md#accepted-decision-for-checked-bond-workouts-and-yield-to-worst).

Bond valuation record 12 was accepted on 2026-11-14. Independent
examples cover the native discount clock, projected floating cash,
benchmark path consistency, buyer-claim carry and discontinuous OAS.
Runtime, market, workout, risk and host qualification remain pending.
[Bond valuation record 12](valuations-bonds/12-spread-quotes.md#accepted-decision-for-checked-bond-spreads-and-price-inversion).

Bond valuation record 13 was accepted on 2026-11-14. Independent
arithmetic covers par and proceeds cash, ex-coupon accrued and carry,
dated floating projection and singular inverses. Runtime, market,
workout and host qualification remain pending.
[Bond valuation record 13](valuations-bonds/13-asset-swaps.md#accepted-decision-for-checked-bond-asset-swaps-and-price-inversion).

Bond valuation record 14 was accepted on 2026-11-14. Exact arithmetic
and high-precision difference checks cover the quoted-yield factor laws,
with dedicated immediate-cash, detached-anchor and signed-strip examples.
Runtime, market, workout and host qualification remain pending.
[Bond valuation record 14](valuations-bonds/14-yield-risk.md#accepted-decision-for-checked-quoted-yield-bond-risk).

Bond valuation record 15 was accepted on 2026-11-14. Independent
arithmetic compares valuation and settlement anchors, parallel and
bucketed shocks, uneven stencils, exercise switches and paired groups.
Runtime, model, market and host qualification remain pending.
[Bond valuation record 15](valuations-bonds/15-curve-risk.md#accepted-decision-for-checked-bond-curve-and-effective-risk).

Bond valuation record 16 was accepted on 2026-11-14. Independent checks
cover discrete par-CDS replay, exact quote buckets, periodic forward Z,
signed continuous Z and the same-pair spread-duration normalization.
Market replay, model, runtime and host qualification remain pending.
[Bond valuation record 16](valuations-bonds/16-spread-credit-risk.md#accepted-decision-for-checked-bond-spread-and-credit-risk).

Bond valuation record 17 was accepted on 2026-11-14. Independent checks
cover recovery-mode sign reversal, a full one-sided move, repayment phase,
surviving claims, the holder quote bridge and zero-par contingent cash.
Legal-claim, market replay, model, runtime and host qualification remain pending.
[Bond valuation record 17](valuations-bonds/17-default-risk.md#accepted-decision-for-checked-bond-recovery-and-jump-to-default).

Bond valuation record 18 was accepted on 2026-11-14. Independent
checks cover interacting rights, full sigma moves and paired pricing
statistics in the elected currency units. Model, market, runtime
and host qualification remain pending.
[Bond valuation record 18](valuations-bonds/18-embedded-option-risk.md#accepted-decision-for-checked-bond-embedded-option-value-and-vega).

Bond valuation record 19 was accepted on 2026-11-14. Independent
checks cover the holder bridge, explicit funding, exact Simple and
Street closing prices, and repayment-date WAL with retired-par weights.
Product, market, runtime and host qualification remain pending.
[Bond valuation record 19](valuations-bonds/19-carry-and-life.md#accepted-decision-for-checked-bond-carry-and-repayment-life).

Bond valuation record 20 was accepted on 2026-11-14. Independent
checks cover signed returns, distinct minimizing exit paths, the
ACT/365F leap-year rate, failed XIRR admission and retained exit cash.
Historical coverage, contractual path, runtime and host qualification remain pending.
[Bond valuation record 20](valuations-bonds/20-lifetime-returns.md#accepted-decision-for-checked-bond-issue-to-exit-returns).

Other fixed-income record 01 was accepted on 2026-11-14. Independent
checks cover fixed-deliverable carry, eight published CME factor
examples, separate invoice arithmetic and variation accounting.
Venue, market, runtime and host qualification remain pending.
[Other fixed-income record 01](valuations-other-fixed-income/01-bond-futures.md#accepted-decision-for-checked-bond-futures-carry-factors-and-listed-marks).

Other fixed-income record 02 was accepted on 2026-11-14. Independent
checks cover CRR survival and recovery, terminal-only convergence,
exact alignment, exercise comparisons, adjustments and pending claims.
The 2026-12-27 regressions cover coupon entitlement at exercise, payment
lag and ordering collisions. They do not establish exact placement of
every event or qualify all legal terms and market inputs.
[Other fixed-income record 02](valuations-other-fixed-income/02-convertible-lattice.md#accepted-decision-for-checked-convertible-lattice-and-exercise).

Other fixed-income record 03 was accepted on 2026-11-14. Independent
checks cover settlement cash and accrued, nonunique IV and trigger gaps,
and bump and horizon arithmetic. Runtime checks cover undelivered
claims, whole-spread OAS on cash and model selection. General contingent
settlement claims, credit replay and wider risk qualification remain open.
[Other fixed-income record 03](valuations-other-fixed-income/03-convertible-quotes-risk.md#accepted-decision-for-checked-convertible-quotes-and-risk).

Other fixed-income record 04 was accepted on 2026-11-14. Independent
checks reproduce US and UK reference examples and check Japanese
reference geometry, real/nominal cash and hybrid floor arithmetic.
Issue, volatility, model, runtime and host qualification remain pending.
[Other fixed-income record 04](valuations-other-fixed-income/04-inflation-indexation.md#accepted-decision-for-checked-inflation-linked-bond-indexation-and-floors).

Other fixed-income record 05 was accepted on 2026-11-14. Independent
checks reproduce Treasury and AFT quote examples and cover analytic
real duration, Fisher conversion and CPI and nominal risk arithmetic.
Issue, benchmark, runtime and host qualification remain pending.
[Other fixed-income record 05](valuations-other-fixed-income/05-inflation-yields-risk.md#accepted-decision-for-checked-inflation-bond-yields-breakeven-and-risk).

Other fixed-income record 06 was accepted on 2026-11-14. Independent
checks cover margin inversion and nonmonotone signed strips, annual yield
restatement, running cash cost, and EIR with OID and PIK.
Legal, market, runtime and host qualification remain pending.
[Other fixed-income record 06](valuations-other-fixed-income/06-loan-quotes-eir.md#accepted-decision-for-checked-loan-quotes-cash-cost-and-effective-interest).

Other fixed-income record 07 was accepted on 2026-11-14. Independent
checks cover gross draw capacity, settled OID, live principal and PIK,
margin timing and split fee bases. Contract, servicing, runtime and host
qualification remain pending.
[Other fixed-income record 07](valuations-other-fixed-income/07-term-loan-cashflows.md#accepted-decision-for-checked-term-loan-cashflow-compilation).

Other fixed-income record 08 was accepted on 2026-11-14. Independent
checks cover fixing and PIK, buyer financing and delayed cash, exact
grid placement, par recovery, exercise and a discontinuous OAS fit.
Contract, model, market, runtime and host qualification remain pending.
[Other fixed-income record 08](valuations-other-fixed-income/08-term-loan-pricing.md#accepted-decision-for-checked-term-loan-valuation-and-exercise).

Other fixed-income record 09 was accepted on 2026-11-14. Independent
arithmetic covers qualified workout yields, quote financing, Z cash bands,
recovery modes and default phases. Contract, model, market, runtime and
host qualification remain pending.
[Other fixed-income record 09](valuations-other-fixed-income/09-term-loan-risk-yields.md#accepted-decision-for-checked-term-loan-workout-yields-and-risk).

Other fixed-income record 10 was accepted on 2026-11-14. Independent
arithmetic covers elapsed accrual, phase admission, overnight growth,
running fees and modeled funding timing. Contract servicing, model,
runtime and host qualification remain pending.
[Other fixed-income record 10](valuations-other-fixed-income/10-revolver-cashflows.md#accepted-decision-for-checked-revolver-contractual-cashflows).

Other fixed-income record 11 was accepted on 2026-11-14. Independent
arithmetic covers utilization, rate and bank covariance, CIR mean anchoring,
conditional survival, phased pending recovery and estimator units. Contract,
market, model, runtime and host qualification remain pending.
[Other fixed-income record 11](valuations-other-fixed-income/11-revolver-monte-carlo-credit.md#accepted-decision-for-checked-revolver-simulation-and-default-valuation).

Other fixed-income record 12 was accepted on 2026-11-14. Independent
arithmetic covers settlement, DM and XIRR, cost and EIR, credit and rate
risk, prompt default and draw spread attribution. Legal, market, model,
runtime and host qualification remain pending.
[Other fixed-income record 12](valuations-other-fixed-income/12-revolver-quotes-risk.md#accepted-decision-for-checked-revolver-quotes-exposure-and-risk).

Other fixed-income record 13 was accepted on 2026-11-14. Independent
arithmetic covers amortization, monthly interest, age and mortality, dated
remittance, factor-based pending cash and buyer accrued. Issuer, servicing,
market, runtime and host qualification remain pending.
[Other fixed-income record 13](valuations-other-fixed-income/13-mbs-projection.md#accepted-decision-for-checked-agency-mbs-projection-and-cash-ownership).

Other fixed-income record 14 was accepted on 2026-11-14. Independent
arithmetic covers refinancing response, key-rate and effective risk, dated
discounting, the price-fit residual and fixed-strip spread. Borrower-model,
market, runtime and host qualification remain pending.
[Other fixed-income record 14](valuations-other-fixed-income/14-mbs-risk-oas.md#accepted-decision-for-checked-agency-mbs-rate-risk-and-oas).

Other fixed-income record 15 was accepted on 2026-11-14. Independent
arithmetic covers delivered-face invoicing, original-date claim and invoice
PV, phased roll netting and timed surviving-face financing and specialness.
Delivery operations, market, runtime and host qualification remain pending.
[Other fixed-income record 15](valuations-other-fixed-income/15-tba-and-dollar-roll.md#accepted-decision-for-checked-tba-settlement-and-dollar-rolls).

Other fixed-income record 16 was accepted on 2026-11-14. Independent
arithmetic covers exact and projected index returns, financing, payment
phase, spread annuity, par and duration. Market, margin, runtime and host
qualification remain pending.
[Other fixed-income record 16](valuations-other-fixed-income/16-fi-index-trs.md#accepted-decision-for-checked-fixed-income-index-total-return-swaps).

Other fixed-income record 17 was accepted on 2026-12-27. Rust, Python
and WASM passed six independent split-discount PV and DV01 comparisons,
including coupon, call and put cases. The credit-free QuantLib convertible
is a separate `tree` check, not a credit-bearing TF reference. Gamma
remains grid-sensitive; no convergence tolerance was inferred.
[Other fixed-income record 17](valuations-other-fixed-income/17-convertible-tsiveriotis-fernandes.md#independent-qualification).

Equity and composition record 01 was accepted on 2026-11-14. Source and
primary specifications plus independent duplicate-key and example-scale
probes establish the selected convention. Runtime and host qualification
remain pending.
[Equity and composition record 01](valuations-equity-and-composition/01-contract-dispatch.md#accepted-decision-for-checked-instrument-loading-model-dispatch-and-metrics).

Equity and composition record 02 was accepted on 2026-11-14. Independent
arithmetic covers shares, FX, continuous carry and ex-phase entitlement with
actual payment factors. Market, entitlement, runtime and host qualification
remain pending.
[Equity and composition record 02](valuations-equity-and-composition/02-spot-and-carry.md#accepted-decision-for-checked-cash-equity-valuation-and-dividend-carry).

Equity and composition record 03 was accepted on 2026-11-14. Independent
arithmetic covers fixing and payment clocks, quanto correction, resampled
smile risk and clearing variation. Market, venue, runtime and host
qualification remain pending.
[Equity and composition record 03](valuations-equity-and-composition/03-equity-future.md#accepted-decision-for-checked-equity-futures-carry-quanto-and-clearing).

Equity and composition record 04 was accepted on 2026-11-14. Independent
arithmetic covers settlement-adjusted spread clocks, conversion and risk,
final variation and a published exchange comparison. Venue, runtime and host
qualification remain pending.
[Equity and composition record 04](valuations-equity-and-composition/04-total-return-future.md#accepted-decision-for-checked-equity-total-return-futures).

Equity and composition record 05 was accepted on 2026-11-14. Independent
arithmetic covers live quote points and pillar risk, final variation,
option premium styles and exercise-versus-clearing references. Venue,
runtime and host qualification remain pending.
[Equity and composition record 05](valuations-equity-and-composition/05-vol-index-and-listed-options.md#accepted-decision-for-checked-volatility-index-futures-and-listed-futures-options).

Equity and composition record 06 was accepted on 2026-11-14. Independent
arithmetic covers signed cash, remaining stock and strike amounts, and
exercise-to-payment horizon results. Venue, runtime and host qualification
remain pending.
[Equity and composition record 06](valuations-equity-and-composition/06-option-lifecycle.md#accepted-decision-for-checked-equity-option-exercise-and-settlement).

Equity and composition record 07 was accepted on 2026-11-14. Independent
arithmetic covers dated European price and Greeks, finite escrowed trees and
exercise phases. Market, runtime and host qualification remain pending.
[Equity and composition record 07](valuations-equity-and-composition/07-black-tree-and-direct-greeks.md#accepted-decision-for-checked-live-equity-option-pricing-and-greeks).

Equity and composition record 08 was accepted on 2026-11-14. Independent
arithmetic covers a signed-yield sensitivity, the five-node derivative and
gross premium inversion. Market, runtime and host qualification remain pending.
[Equity and composition record 08](valuations-equity-and-composition/08-selected-risk-and-implied-vol.md#accepted-decision-for-checked-selected-model-equity-risk-and-implied-volatility).

Equity and composition record 09 was accepted on 2026-11-14. Independent
checks cover delayed-payment Black premiums, the widened 1D grid, American
stopping and a stochastic Heston Fourier comparator. Production PDE,
selected-model risk and host qualification remain pending.
[Equity and composition record 09](valuations-equity-and-composition/09-equity-pde.md#accepted-decision-for-checked-equity-blackscholes-and-heston-pde-pricing).

Equity and composition record 10 was accepted on 2026-11-14. Independent
checks cover dated Fourier payment, the deterministic-variance limit
and separate QE-M sampling and time-step effects. Production runtime,
Philox replay, risk and host qualification remain pending.
[Equity and composition record 10](valuations-equity-and-composition/10-heston-adapters.md#accepted-decision-for-checked-dated-heston-fourier-and-monte-carlo-pricing).

Equity and composition record 11 was accepted on 2026-11-14. Independent
checks cover exact strip alignment, the parity-call price gate and fixed-grid
rough volatility reference prices. Production pricing, replay, market risk
and host qualification remain pending.
[Equity and composition record 11](valuations-equity-and-composition/11-rough-volatility-adapters.md#accepted-decision-for-checked-equity-rough-volatility-adapters).

Equity and composition record 12 was accepted on 2026-11-14. Independent
checks cover dated carry and quote-clock variance, a deferred payoff,
held reset and initial levels, and responsive ATM delta. Runtime,
Philox replay, product risk and host qualification remain pending.
[Equity and composition record 12](valuations-equity-and-composition/12-path-gbm.md#accepted-decision-for-checked-atm-term-gbm-and-pinned-equity-path-risk).

Equity and composition record 13 was accepted on 2026-11-14. Independent
checks cover coupon memory and call ordering, dated cash and redemption,
holder theta, and a one-observation live risk comparator. Production
pricing, replay, market risk and host qualification remain pending.
[Equity and composition record 13](valuations-equity-and-composition/13-autocallable.md#accepted-decision-for-checked-dated-autocallable-pricing-and-risk).

Equity and composition record 14 was accepted on 2026-11-14. Independent
checks cover additive and compounded clipped returns, dated payment and
holder theta, and one-reset price and delta comparators. Production
pricing, replay, market risk and host qualification remain pending.
[Equity and composition record 14](valuations-equity-and-composition/14-cliquet.md#accepted-decision-for-checked-dated-cliquet-pricing-and-risk).

Equity and composition record 15 was accepted on 2026-11-14. Independent
checks cover seasoned and forward-start forecast arithmetic, dated cash and
sensitivity units. Production pricing, market-source and tail evidence,
discrete-model risk and host qualification remain pending.
[Equity and composition record 15](valuations-equity-and-composition/15-variance-swap.md#accepted-decision-for-checked-equity-variance-swap-pricing-and-risk).

Equity and composition record 16 was accepted on 2026-11-14. Independent
checks cover dated equity carry, dividend payment elections, financing and
replacement par, and exact spot-shock cash. Production pricing, agreement
and margin, risk and host qualification remain pending.
[Equity and composition record 16](valuations-equity-and-composition/16-equity-trs.md#accepted-decision-for-checked-dated-equity-total-return-swaps).

Equity and composition record 17 was accepted on 2026-11-14. Independent
checks cover period midpoint and terminal timing, Gordon, H-model and exit
terminal formulas, common-equity dilution and the full WACC reprice.
Production pricing, statement reconciliation and host qualification remain pending.
[Equity and composition record 17](valuations-equity-and-composition/17-corporate-dcf.md#accepted-decision-for-checked-corporate-dcf-and-dilution).

Equity and composition record 18 was accepted on 2026-11-14. Independent
checks cover event ordering, the partial catch-up discrepancy, stepped
promote, escrow and final clawback. Production allocation, fund terms
and host qualification remain pending.
[Equity and composition record 18](valuations-equity-and-composition/18-private-fund-waterfall.md#accepted-decision-for-checked-private-fund-waterfalls-and-final-clawback).

Equity and composition record 19 was accepted on 2026-11-14. Independent
checks cover NAV and outstanding-cash overlap, mark-based performance,
aggregate carry and prospective shocks. Production valuation, administrator
reconciliation, terminal replay and host qualification remain pending.
[Equity and composition record 19](valuations-equity-and-composition/19-private-fund-valuation.md#accepted-decision-for-checked-private-fund-residual-value-performance-and-risk).

Equity and composition record 20 was accepted on 2026-11-14. Independent
checks cover annual NOI capitalization, dated asset and exit cash,
investment return and cap-rate risk. Production pricing, appraisal and
host qualification remain pending.
[Equity and composition record 20](valuations-equity-and-composition/20-property-valuation.md#accepted-decision-for-checked-property-valuation-and-unlevered-returns).

Equity and composition record 21 was accepted on 2026-11-14. Independent
checks cover obligation-level payoff and equity returns, LTV, aligned
coverage and isolated risk. Production valuation, contractual payoff,
exports and host qualification remain pending.
[Equity and composition record 21](valuations-equity-and-composition/21-levered-property.md#accepted-decision-for-checked-levered-property-value-and-financing).

Equity and composition record 22 was accepted on 2026-11-14. Independent
examples cover mixed-currency basket value, accrued expense, shared and
embedded mark shocks and coefficient reallocations. Production pricing,
scenario, export and host qualification remain pending.
[Equity and composition record 22](valuations-equity-and-composition/22-basket-nav-and-risk.md#accepted-decision-for-checked-basket-value-expenses-and-risk).

Equity and composition record 23 was accepted on 2026-11-14. Independent
checks cover gross notional, matched metric contributions, cross-currency
unit-P&L volatility and adjusted rebalance dates. Runtime sizing, historical
data and host qualification remain pending.
[Equity and composition record 23](valuations-equity-and-composition/23-composite-sizing.md#accepted-decision-for-checked-composite-sizing-and-rebalance-dates).

Equity and composition record 24 was accepted on 2026-11-14. Independent
checks cover nested FX and matched risk, small representable trade changes
and a settled coupon and close-rebalance history. Production valuation,
historical cash data and host qualification remain pending.
[Equity and composition record 24](valuations-equity-and-composition/24-composite-valuation-history.md#accepted-decision-for-checked-composite-valuation-and-financed-history).

The deliverable FX record was accepted on 2026-11-14. Independent
checks cover live delivery before actual spot settlement, booked swap PV,
same-day entitlement, directional FX01 and curve repricing. Runtime,
market-data, cashflow export and host qualification remain pending.
[FX-DELIVERY-CIP](valuations-fx-and-exotics/fx-delivery-cip.md#accepted-decision-for-checked-deliverable-fx-and-covered-interest-parity).

The NDF fixing and settlement record and the core cash-only derivative
settlement classification were accepted on 2026-11-14. Independent checks
cover reciprocal cash, projection-date choice, inverse expectation and
risk before and after fixing. Production fixing, valuation, consumer
classification and host qualification remain pending.
[NDF-FIXING-SETTLEMENT](valuations-fx-and-exotics/ndf-fixing-settlement.md#accepted-decision-for-checked-ndf-fixing-and-settlement).

Listed FX futures and futures options were accepted on 2026-11-14.
Independent checks cover quote scale, live and final variation, separate
delivery value, shared option premiums and futures exercise at zero
intrinsic. Runtime, venue clearing, delivery and host qualification
remain pending.
[FX-LISTED-CONTRACTS](valuations-fx-and-exotics/fx-listed-contracts.md#accepted-decision-for-checked-listed-fx-futures-and-futures-options).

The FX vanilla package was accepted on 2026-11-14. Independent examples
cover dated Black premiums and parity, hedge scaling, delta-neutral strikes
and risk. Runtime, lifecycle and market data, and host qualification
remain pending.
[FX-VANILLA-DELTA](valuations-fx-and-exotics/fx-vanilla-delta.md#accepted-decision-for-checked-fx-vanilla-pricing-and-delta-conventions).

FX digital pricing and settlement were accepted on 2026-11-14.
Independent checks cover dated quote and base payout, strict
deterministic ties and a retained native claim. Runtime, benchmark,
settlement, risk and host qualification remain pending.
[FX-DIGITAL](valuations-fx-and-exotics/fx-digital.md#accepted-decision-for-checked-fx-digital-pricing-and-settlement).

FX barrier monitoring, settlement and pricing were accepted on 2026-11-14.
Independent checks cover eligible observations, unpaid rebate, dated
carry, first passage and parity with delivery-date vanilla. Runtime,
observation data, simulation and host qualification remain pending.
[FX-BARRIERS](valuations-fx-and-exotics/fx-barriers.md#accepted-decision-for-checked-fx-barrier-monitoring-and-settlement).

FX touch pricing and settlement were accepted on 2026-11-14. Independent
calculations cover negative-discriminant first passage, deterministic
crossing and retained quote cash. Runtime, benchmark, risk and host
qualification remain pending.
[FX-TOUCH](valuations-fx-and-exotics/fx-touch.md#accepted-decision-for-checked-fx-touch-pricing-and-settlement).

FX variance swap pricing and risk were accepted on 2026-11-14.
Independent calculations cover the flat Black strip identity, interval
forecast, fixing eligibility, settlement and risk units. Full smile,
runtime, data and host qualification remain pending.
[FX-VARIANCE](valuations-fx-and-exotics/fx-variance.md#accepted-decision-for-checked-fx-variance-swap-pricing-and-risk).

Dated quanto pricing and risk were accepted on 2026-11-14. Independent
calculations cover quote orientation, the priced terminal payoff, known
cash and sensitivity bases. Runtime, market data, risk and host
qualification remain pending.
[QUANTO-DRIFT](valuations-fx-and-exotics/quanto-drift.md#accepted-decision-for-checked-dated-quanto-pricing-and-risk).

Commodity delivery and listed pricing were accepted on 2026-11-14.
Independent calculations cover forward delivery and invoice PV, listed
fixings and variation, signed-price option valuation and exercise. Runtime,
venue clearing, delivery and host qualification remain pending.
[COMMODITY-DELIVERY-LISTED](valuations-fx-and-exotics/commodity-delivery-listed.md#accepted-decision-for-commodity-delivery-and-listed-contracts).

Commodity spot-option pricing and exercise were accepted on 2026-11-14.
Independent calculations cover the dated Black payoff, exact tree exercise,
pinned terminal law and residual physical claims. Runtime, model risk,
exercise data and host qualification remain pending.
[COMMODITY-SPOT-OPTION](valuations-fx-and-exotics/commodity-spot-option.md#accepted-decision-for-commodity-spot-option-pricing-and-exercise).

Commodity averaging swap pricing and settlement were accepted on
2026-11-14. Independent calculations cover regular and stub observations,
fixing publication, net cash and price-pillar risk. Runtime, source,
settlement and host qualification remain pending.
[COMMODITY-AVERAGE-SWAP](valuations-fx-and-exotics/commodity-average-swap.md#accepted-decision-for-commodity-averaging-swap-pricing-and-settlement).

Commodity swaption pricing and exercise were accepted on 2026-11-14.
Independent calculations cover quantity weights, Black pricing and parity,
differentiated curve risk and fixed unpaid cash. Runtime, exercise, market
data and host qualification remain pending.
[COMMODITY-SWAPTION](valuations-fx-and-exotics/commodity-swaption.md#accepted-decision-for-commodity-swaption-pricing-and-exercise).

Commodity Asian pricing and settlement were accepted on 2026-11-14.
Independent calculations cover geometric and arithmetic premiums, the
arithmetic approximation, fixed cash and a source-pillar risk example.
Runtime, sources, approximation and host qualification remain pending.
[COMMODITY-ASIAN](valuations-fx-and-exotics/commodity-asian.md#accepted-decision-for-commodity-asian-pricing-and-settlement).

Commodity spread pricing and settlement were accepted on 2026-11-14.
Independent calculations cover the zero-strike exchange limit, nonzero
strike approximation, dated cash and leg-smile risk. Runtime, data and
host qualification remain pending.
[COMMODITY-SPREAD](valuations-fx-and-exotics/commodity-spread.md#accepted-decision-for-commodity-spread-pricing-and-settlement).

Asset Asian pricing and settlement were accepted on 2026-11-14.
Independent calculations cover dated carry, exact geometric and fitted
arithmetic prices, the pilot control and horizon cash. Runtime, market
data, numerical and host qualification remain pending.
[ASSET-ASIAN](valuations-fx-and-exotics/asset-asian.md#accepted-decision-for-asset-asian-pricing-and-settlement).

Asset barrier pricing and settlement were accepted on 2026-11-14.
Independent calculations cover first passage, immediate and deferred
rebate, continuous parity and discrete PDE finite-grid sensitivity.
Runtime, market data, numerical and host qualification remain pending.
[ASSET-BARRIER](valuations-fx-and-exotics/asset-barrier.md#accepted-decision-for-asset-barrier-pricing-and-settlement).

Asset lookback pricing and settlement were accepted on 2026-11-15.
Independent calculations cover seasoned continuous prices, observation
eligibility, conditional extrema and retained cash. Runtime, market data,
numerical and host qualification remain pending.
[ASSET-LOOKBACK](valuations-fx-and-exotics/asset-lookback.md#accepted-decision-for-asset-lookback-pricing-and-settlement).

Asset range-accrual pricing and settlement were accepted on 2026-11-15.
Independent calculations cover static collar approximation and sampled
convexity, dated quanto marginals, fixed coupon and unpaid cash. Runtime,
market data, numerical and host qualification remain pending.
[ASSET-RANGE-ACCRUAL](valuations-fx-and-exotics/asset-range-accrual.md#accepted-decision-for-asset-range-accrual-pricing-and-settlement).

Callable rate range-accrual pricing and settlement were accepted on
2026-11-15. Independent checks cover count-dependent cash and exercise
and a dated no-call Gaussian reference. Runtime, lifecycle, risk and
host qualification remain pending.
[CALLABLE-RANGE-HW](valuations-fx-and-exotics/callable-range-hw.md#accepted-decision-for-callable-rate-range-accrual).

Snowball and inverse-floater pricing and settlement were accepted on
2026-11-15. Independent checks cover seasoned coupon recursion and cash,
Gaussian reset and payment timing, and inverse-floater optionality.
Runtime, risk and host qualification remain pending.
[SNOWBALL-HW](valuations-fx-and-exotics/snowball-hw.md#accepted-decision-for-snowball-and-inverse-floater-notes).

TARN target and redemption were accepted on 2026-11-15. Independent
checks cover exact threshold cash, separate fixing and payment, and
Gaussian early redemption. Runtime, risk and host qualification
remain pending.
[TARN-TARGET](valuations-fx-and-exotics/tarn-target.md#accepted-decision-for-tarn-target-and-redemption).

Structured-credit dispatch and assumptions were accepted on 2026-11-15.
Independent calculations cover deterministic and stochastic tranche
allocation, collateral-source precedence and assumption data. Production
pricing, reporting and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-01](valuations-structured-credit/01-dispatch-and-assumptions.md#accepted-decision-for-structured-credit-dispatch-and-assumptions).

Structured-credit collateral normalization and statistics were accepted on
2026-11-15. Independent calculations cover original-par reconstruction,
representative-pool approximation, weighted statistics, concentration and
sequential or pari-passu structural bands. Production qualification remains
pending.
[VALUATIONS-STRUCTURED-CREDIT-02](valuations-structured-credit/02-pool-normalization-and-statistics.md#accepted-decision-for-collateral-normalization-and-pool-statistics).

Structured-credit statistical collateral projection was accepted on
2026-11-15. Independent calculations cover stub mortality, strict
target amounts, cohort cash and dated fixing and floor behavior.
Production qualification remains pending.
[VALUATIONS-STRUCTURED-CREDIT-03](valuations-structured-credit/03-statistical-collateral-projection.md#accepted-decision-for-statistical-collateral-projection).

Structured-credit delinquency migration and advancing were accepted on
2026-11-15. Independent calculations cover monthly state conservation,
the target-inversion discrepancy, modified cash timing and servicer
claim balances. Production and calibration qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-04](valuations-structured-credit/04-delinquency-and-advancing.md#accepted-decision-for-delinquency-migration-and-advancing).

Structured-credit NPL resolution was accepted on 2026-11-15. Independent
checks cover resolution and receipt dates, par conservation, carrying-cost
timing and nonlinear waterfall allocation. Production qualification remains
pending.
[VALUATIONS-STRUCTURED-CREDIT-05](valuations-structured-credit/05-npl-resolution.md#accepted-decision-for-npl-resolution-and-reperformance).

Structured-credit CMBS servicing was accepted on 2026-11-15.
Independent calculations cover the balloon split, workout and appraisal
cash, yield-maintenance profiles and DSCR coverage. Production
pricing and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-06](valuations-structured-credit/06-cmbs-servicing.md#accepted-decision-for-cmbs-balloon-and-servicing).

Card master-trust allocation was accepted on 2026-11-15. Independent
calculations cover monthly collections, post-revolving allocation,
replenishment timing and excess-spread and charge-off bases.
Production and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-07](valuations-structured-credit/07-card-master-trust.md#accepted-decision-for-card-master-trust-allocation).

Structured-credit contractual instrument collateral was accepted on
2026-11-15. Independent calculations cover dated liquidity,
credit exposure and recovery, principal and cash, and floating
reprojection. Production and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-08](valuations-structured-credit/08-instrument-collateral.md#accepted-decision-for-instrument-collateral-and-liquidity).

Structured-credit collateral exercise was accepted on 2026-11-15.
Independent calculations cover competing exercise dates, payoff,
yield path selection and incentive thresholds. Production and host
qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-09](valuations-structured-credit/09-collateral-exercise.md#accepted-decision-for-collateral-call-and-put-exercise).

Structured-credit reinvestment, reserves and hedge cash were accepted
on 2026-11-15. Independent calculations cover cost versus acquired par,
qualified reserve uses, accumulation and dated hedge payment priority.
Production and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-10](valuations-structured-credit/10-reinvestment-reserves-and-hedges.md#accepted-decision-for-reinvestment-reserves-and-hedge-cash).

Structured-credit waterfall claims and rounding were accepted on
2026-11-15. Independent calculations cover coupon and cap disposition,
executable capped allocation and dated incentive fees.
Production and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-11](valuations-structured-credit/11-waterfall-claims-and-rounding.md#accepted-decision-for-waterfall-claims-and-rounding).

Structured-credit coverage and cure diversion were accepted on 2026-11-15.
Independent calculations cover overlapping collateral adjustments, IC
claims and available cash, hysteresis and funding-dependent cure sizing.
Production and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-12](valuations-structured-credit/12-coverage-and-cures.md#accepted-decision-for-coverage-tests-and-cure-diversion).

Structured-credit principal regimes and early amortization were accepted
on 2026-11-15. Independent checks cover separate allocation and rounding,
target OC, dated accumulation release and monthly trigger persistence.
Production and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-13](valuations-structured-credit/13-principal-regimes-and-amortization.md#accepted-decision-for-principal-regimes-and-early-amortization).

Structured-credit loss recognition and terminal cash were accepted on
2026-11-15. Independent checks cover incremental loss allocation, funded
cleanup eligibility and dated terminal receipts. Production and host
qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-14](valuations-structured-credit/14-loss-recognition-and-terminal-cash.md#accepted-decision-for-loss-recognition-and-terminal-cash).

The stochastic structured-credit waterfall was accepted on 2026-11-15.
Independent checks cover factor scaling, finite-name nonlinear losses,
draw alignment, pair-mean uncertainty, empirical tail mass and conditional
repayment life. Production calibration, convergence and host qualification
remain pending.
[VALUATIONS-STRUCTURED-CREDIT-15](valuations-structured-credit/15-stochastic-waterfall.md#accepted-decision-for-stochastic-waterfall-pricing-and-estimation).

Structured-credit revolver utilization and draw-spread attribution were
accepted on 2026-11-15. Independent checks cover zero-volatility reversion,
funding, repayment-tag reduction and note-level PV allocation. Empirical
calibration, production replay and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-16](valuations-structured-credit/16-revolver-utilization-and-option-cost.md#accepted-decision-for-revolver-utilization-and-draw-spread-attribution).

Structured-credit OAS was accepted on 2026-11-15. Independent
checks cover intensity modulation, future-settlement normalization,
same-day buyer cash and spread root identification. Production
calibration, convergence and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-17](valuations-structured-credit/17-oas-scenarios.md#accepted-decision-for-structured-credit-oas-and-settlement-spread-fitting).

Agency CMO and PAC terms were accepted on 2026-11-15. Independent
checks cover missed planned principal, endpoint-PSA limits, funded
accretion and settlement ownership. Production deal benchmarks,
pricing and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-18](valuations-structured-credit/18-agency-cmo-and-pac.md#accepted-decision-for-agency-cmo-waterfalls-and-dated-pac-contracts).

Borrowing-base facilities were accepted on 2026-11-15. Independent
checks cover cap order, draw headroom, cure source, dated fees and
lender capital return. Production facility terms, pricing, risk and
host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-19](valuations-structured-credit/19-borrowing-base-facility.md#accepted-decision-for-borrowing-base-facilities-and-lender-cashflows).

Structured-credit settlement and quote inversion were accepted on
2026-11-15. Independent checks cover delivered face, signed accrued,
future settlement, same-day buyer cash, yield and curve spread.
Production deal terms, pricing and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-20](valuations-structured-credit/20-quotes-and-inverse-pricing.md#accepted-decision-for-structured-credit-settlement-quotes-and-inversion).

Structured-credit risk and scenarios were accepted on 2026-11-15.
Independent checks cover curve stencils, fixed-strip spread risk,
recovery moves, breakeven thresholds and affected collateral scope.
Production repricing, convergence and host qualification remain pending.
[VALUATIONS-STRUCTURED-CREDIT-21](valuations-structured-credit/21-risk-bumps-and-scenarios.md#accepted-decision-for-structured-credit-risk-and-scenarios).

Structured-credit diagnostics and reporting were accepted on 2026-11-15.
Independent checks cover signed cash and principal, carried arrears,
repayment life, signed-net equity returns and collateral ratios.
All 22 detailed records are accepted. Production and host qualification
remain pending.
[VALUATIONS-STRUCTURED-CREDIT-22](valuations-structured-credit/22-diagnostics-and-reporting.md#accepted-decision-for-structured-credit-diagnostics-and-reporting).

Calibration envelopes and authoring were accepted on 2026-11-15.
Independent checks cover duplicate decoded names, repeated observations
and explicit futures convexity. Production schema, admission, numerical
and host qualification remain pending.
[CALIBRATION-FRAMEWORK-001](calibration-framework/01-wire-and-authoring.md#accepted-decision-for-strict-calibration-envelopes-and-explicit-authoring).

Calibration controls, freshness and initial market were accepted on
2026-11-15. Independent checks cover solver coordinates versus fit
residuals, fractional quote age and typed context collisions.
Production calibration, market state and host qualification remain pending.
[CALIBRATION-FRAMEWORK-002](calibration-framework/02-controls-and-market-context.md#accepted-decision-for-calibration-controls-freshness-and-initial-market).

Calibration dependencies, preflight and ordered execution were accepted
on 2026-11-15. Independent checks cover typed read identity, stale
dependencies, first failure and atomic index updates. Production execution,
calibration and host qualification remain pending.
[CALIBRATION-FRAMEWORK-003](calibration-framework/03-dependencies-and-execution.md#accepted-decision-for-calibration-dependencies-preflight-and-ordered-execution).

Deposit and FRA calibration materialization was accepted on 2026-11-15.
Independent checks cover synthetic calendar and fixing dates, deposit
trade PV and upfront FRA settlement. Production registry and host
qualification remain pending.
[CALIBRATION-FRAMEWORK-004](calibration-framework/04-deposit-fra-materialization.md#accepted-decision-for-deposit-and-fra-materialization-and-prepared-clocks).

Listed rate-futures calibration was accepted on 2026-11-15.
Independent checks cover Montréal COA date roles and a price, convexity
and sizing example. Production venue data, projection, calibration and
host qualification remain pending.
[CALIBRATION-FRAMEWORK-005](calibration-framework/05-futures-materialization.md#accepted-decision-for-listed-rate-futures-calibration-and-reference-periods).

Term and overnight swap calibration was accepted on 2026-11-15.
Independent checks cover EOM and leg-specific payment dates,
clipped overnight blocks, and pay-fixed PV and quote bumps.
Production pricing, calibration, replay and host qualification remain pending.
[CALIBRATION-FRAMEWORK-006](calibration-framework/06-swap-materialization.md#accepted-decision-for-term-and-overnight-swap-calibration).

Single-name CDS calibration was accepted on 2026-11-15. Independent
checks cover date roles, the hazard clock, accrued rebate and the
negative-upfront residual. Production pricing, calibration,
external-grid, replay and host qualification remain pending.
[CALIBRATION-FRAMEWORK-007](calibration-framework/07-cds-materialization.md#accepted-decision-for-single-name-cds-calibration-and-quote-settlement).

Index tranche calibration was accepted on 2026-11-15. Independent
checks cover Dean Foods tranche erosion, separated payment dates
and signed clean-upfront cash and residuals. Production valuation,
calibration, term-sheet repricing, replay and host qualification remain pending.
[CALIBRATION-FRAMEWORK-008](calibration-framework/08-tranche-materialization.md#accepted-decision-for-index-tranche-calibration-and-quote-settlement).

Cross-currency swap calibration was accepted on 2026-11-15. Independent
checks cover sizing, the valuation FX bridge, reset cash and the
foreign-curve pillar. Production pricing, calibration, replay and
host qualification remain pending.
[CALIBRATION-FRAMEWORK-009](calibration-framework/09-xccy-materialization.md#accepted-decision-for-cross-currency-swap-calibration-and-fx-authority).

Sequential bootstrap and final repricing were accepted on 2026-11-15.
Independent checks cover exact coordinate spacing, candidate-specific
root evidence and earlier-quote drift after a later PCHIP knot.
Production bootstrap, calibration, replay and host qualification remain pending.
[CALIBRATION-FRAMEWORK-010](calibration-framework/10-sequential-bootstrap.md#accepted-decision-for-sequential-bootstrap-and-final-repricing).

Bounded scalar search was accepted on 2026-11-15. Independent
checks cover boundary refinement and exact residual pairing. Isolated
current-source checks reproduced false root evidence from a remote
crossing and an infeasible gap. Production and host qualification remain pending.
[CALIBRATION-FRAMEWORK-011](calibration-framework/11-scalar-root-search.md#accepted-decision-for-bounded-scalar-search-and-candidate-evidence).

Weighted global calibration was accepted on 2026-11-15. Independent
checks cover weighted versus unweighted selection, the transform
derivative, incomplete outputs and stable norm arithmetic.
Production calibration, replay and host qualification remain pending.
[CALIBRATION-FRAMEWORK-012](calibration-framework/12-weighted-global-solve.md#accepted-decision-for-weighted-global-solve-and-final-candidate-gates).

Deterministic multi-start was accepted on 2026-11-15. Independent
checks cover Halton proposals, quote fit versus objective ranking
and all-start work. Production calibration, replay and host
qualification remain pending.
[CALIBRATION-FRAMEWORK-013](calibration-framework/13-deterministic-multi-start.md#accepted-decision-for-deterministic-multi-start-and-final-selection).

Fit acceptance and reporting were accepted on 2026-11-15.
Independent checks cover identity collisions, scaled summaries and
an isolated reproduction of the omitted highest ratio.
Production plan, restoration, replay and host qualification remain pending.
[CALIBRATION-FRAMEWORK-014](calibration-framework/14-fit-reports.md#accepted-decision-for-fit-acceptance-and-report-semantics).

Calibration sensitivity and conditioning checks cover the represented
stencil, final-artifact basis and weighted-Jacobian rank and condition.
Production diagnostic pricing, restoration, replay and host qualification
remain pending.
[CALIBRATION-FRAMEWORK-015](calibration-framework/15-sensitivity-diagnostics.md#accepted-decision-for-calibration-sensitivities-and-conditioning).

Independent curve examples check sampled versus continuous coverage,
contractual rate basis, segment intensity caps, CPI deflation and the
limit of base-correlation monotonicity. Production evaluators, calibration,
replay and hosts remain to be qualified.
[CALIBRATION-FRAMEWORK-016](calibration-framework/16-curve-validation.md#accepted-decision-for-curve-validation-and-publication).

Independent surface calculations cover the missed overlap boundary,
the Black price anchor and the limits of sampled strike constraints.
Production diagnostic, publication, restoration and host qualification
remain pending.
[CALIBRATION-FRAMEWORK-017](calibration-framework/17-surface-validation.md#accepted-decision-for-surface-validation-and-publication).

Independent dated Hull–White checks cover payment-date par rates,
benchmark accrual versus coupon accrual and the effect of rounding
numeric sigma support. Production pricing, fitting, restoration and
hosts remain to be qualified.
[CALIBRATION-FRAMEWORK-018](calibration-framework/18-hull-white-market-adapter.md#accepted-decision-for-dated-hull-white-quote-preparation-and-publication).

Independent rate replay calculations cover exact quote selection, bp
conversions, a missed deposit target under the ratio overlay and a
zero-move refit under changed target dependencies. Production replay,
publication, restoration and hosts remain to be qualified.
[CALIBRATION-FRAMEWORK-019](calibration-framework/19-rate-quote-replay.md#accepted-decision-for-exact-rate-quote-replay-and-publication).

Independent linked OIS calculations cover the contractual overnight
accrual denominator, off-knot resampling and eligible published fixings.
Production replay, publication, restoration and hosts remain to be qualified.
[CALIBRATION-FRAMEWORK-020](calibration-framework/20-linked-ois-replay.md#accepted-decision-for-linked-single-curve-ois-replay-and-publication).

Independent hazard replay calculations cover source-clock identity and
the distinction between original upfront observations and derived par spreads
in recovery. Production replay, publication, restoration and hosts remain
to be qualified.
[CALIBRATION-FRAMEWORK-021](calibration-framework/21-hazard-quote-replay.md#accepted-decision-for-qualified-hazard-quote-replay-and-publication).

Independent deal and horizon replay calculations cover maturity versus
payment, override-centered moves, nonadditive clocks and a gap missed by
the sampled survival check. Production replay, publication, restoration
and hosts remain to be qualified.
[CALIBRATION-FRAMEWORK-022](calibration-framework/22-hazard-deal-and-horizon.md#accepted-decision-for-deal-overrides-and-horizon-hazard-replay).

Independent examples check fixing and horizon policy identity.
An isolated live-helper check covered concurrent reuse, progress on
unrelated keys, retry and retained empty failure slots. Complete replay,
bounded cache, concurrency and hosts remain to be qualified.
[CALIBRATION-FRAMEWORK-023](calibration-framework/23-recalibration-cache.md#accepted-decision-for-exact-request-local-recalibration-caching).

Independent rate-curve calculations cover literal tails, signed projection
rates and a PCHIP prefix changed by a later knot. Production calibration,
market reference, restoration and host qualification remain pending.
[ADR 0032](calibration-targets/0032-curve-interpolation-and-calibration.md#accepted-decision-for-explicit-rate-curve-interpolation-and-calibration).

Independent arithmetic checks cover futures shifts and convexity, tranche
upfront settlement, shifted volatility domains, inflation growth and FX
units. Production quote admission, pricing, replay and host qualification
remain pending.
[CALIBRATION-TARGETS-001](calibration-targets/01-quote-contracts.md#accepted-decision-for-exact-typed-calibration-quotes-and-native-units).

Independent rate preparation calculations cover represented knot collisions,
trial versus delivered bindings, contractual cash rounding and mixed-unit
objective weights. Production calibration, replay and host qualification
remain pending.
[CALIBRATION-TARGETS-002](calibration-targets/02-rate-preparation-and-residuals.md#accepted-decision-for-explicit-rate-preparation-and-native-fit-residuals).

Independent discount calibration calculations cover a changed prefix query,
bounded factor representation, a mapped weighted derivative and exact output
repricing. The alias discrepancy was traced in source. Production
calibration, market references, restoration and host qualification remain
pending.
[CALIBRATION-TARGETS-003](calibration-targets/03-discount-calibration.md#accepted-decision-for-explicit-discount-calibration-and-delivered-curve-fit).

Independent projection calibration calculations cover contractual versus
source-clock accrual, unidentifiable common factor scale and a zero-shock
refit under a changed discount factor. Production, market reference,
restoration and host qualification remain pending.
[CALIBRATION-TARGETS-004](calibration-targets/04-forward-calibration.md#accepted-decision-for-simultaneous-calibration-of-index-projection-factors).

Independent hazard calibration calculations cover clean versus actual
settlement, hazard above the observed hidden cap and a zero-par upfront
fit. Production CDS calibration, market references, restoration, replay
and host qualification remain pending.
[CALIBRATION-TARGETS-005](calibration-targets/05-hazard-calibration.md#accepted-decision-for-explicit-single-name-hazard-calibration-and-par-risk-qualification).

Independent CPI calibration checks cover contractual reference anchors,
blended-level identification, the observed seed-bound inversion and native
residual tolerances. An isolated Rust probe reproduced the clamp panic.
Production calibration, dated market references, restoration and host
qualification remain pending.
[CALIBRATION-TARGETS-006](calibration-targets/06-inflation-calibration.md#accepted-decision-for-explicit-cpi-anchors-and-delivered-inflation-calibration).

Independent cross-currency calibration checks cover the dated FX bridge,
pending reset conversion, an unidentified foreign factor scale, factors
above the observed cap and the dated zero-rate diagnostic. Production
calibration, market references, restoration and hosts remain to be qualified.
[CALIBRATION-TARGETS-007](calibration-targets/07-xccy-calibration.md#accepted-decision-for-collateral-qualified-foreign-discount-calibration).

Independent NS/NSS calibration checks cover the analytic versus sampled
factor, the observed decay repair, equal-decay identification and a native
quote fit limit. Production calibration, dated market references, restoration
and host qualification remain pending.
[CALIBRATION-TARGETS-008](calibration-targets/08-parametric-calibration.md#accepted-decision-for-calibration-on-the-analytic-nsnss-discount-source).

Independent checks cover equity fixing phase, delayed dividend cash,
carry clock and matched call/put fit limits. Production calibration,
market references, restoration and host qualification remain pending.
[CALIBRATION-TARGETS-009](calibration-targets/09-equity-forward-inputs.md#accepted-decision-for-explicit-equity-spot-carry-and-dated-smile-forwards).

Independent surface calculations cover fitted-tail and lookup behavior,
tiny annual sigma, off-node quote repricing and fixed-moneyness calendar
ordering. Production calibration, market references, restoration and
host qualification remain pending.
[CALIBRATION-TARGETS-010](calibration-targets/10-total-variance-materialization.md#accepted-decision-for-explicit-total-variance-materialization-and-delivered-surface-fit).

Independent equity SABR calculations cover beta-zero Black output,
same-strike acceptance, the observed ATM branch and the native error cap.
Production fitting, market references, restoration and host qualification
remain pending.
[CALIBRATION-TARGETS-011](calibration-targets/11-equity-sabr.md#accepted-decision-for-fixed-beta-equity-sabr-and-native-slice-acceptance).

Independent equity SVI calculations cover the annual volatility and
total variance residual units, finite density scan coverage, and
native fit on the delivered grid. Production fitting, market
references, restoration and host qualification remain pending.
[CALIBRATION-TARGETS-012](calibration-targets/12-equity-svi.md#accepted-decision-for-raw-equity-svi-and-mandatory-fitted-slice-density).

Independent swaption-forward calculations cover nominal tenor,
benchmark fixing selection, payment-lag effects and collisions from
rounded expiry reconstruction. Production fitting, market references,
restoration and host qualification remain pending.
[CALIBRATION-TARGETS-013](calibration-targets/13-swaption-forwards.md#accepted-decision-for-dated-swaption-coordinates-and-calibration-forwards).

Independent swaption SABR calculations cover the native residual cap,
interpolation near zero nu and delivered-cube fit when an interior
smile is omitted. Production fitting, market references, restoration
and host qualification remain pending.
[CALIBRATION-TARGETS-014](calibration-targets/14-swaption-cube.md#accepted-decision-for-exact-sabr-swaption-smiles-and-strict-cube-publication).

Independent base-correlation calculations cover attachment sensitivity
to later knots, the 100% detachment identity and an increasing correlation
curve with negative implied layer loss. Production calibration, market
references, restoration and host qualification remain pending.
[CALIBRATION-TARGETS-015](calibration-targets/15-base-correlation.md#accepted-decision-for-identified-base-correlation-bootstrap-and-atomic-publication).

Independent Student-t calculations cover a partial tranche with an
invariant payoff across df and a comparison against operational
pricing allowances. Production calibration, market references,
restoration and host qualification remain pending.
[CALIBRATION-TARGETS-016](calibration-targets/16-student-t.md#accepted-decision-for-identified-single-tranche-student-t-calibration).

Independent rate and hazard replay calculations cover exact coordinate
identity, evaluator differences between knots, futures convexity and
the effect of original and par-risk CDS forms on recovery refits.
Production replay, market benchmarks, restoration and host qualification
remain pending.
[CALIBRATION-TARGETS-017](calibration-targets/17-calibration-replay.md#accepted-decision-for-exact-rate-and-hazard-construction-and-qualified-replay).

Independent Hull–White entry calculations cover model and quote
clock separation, a native Normal premium, relative discount
rebasing and distinct projection factors. Production fitting,
market references, restoration and host qualification remain pending.
[CALIBRATION-RATE-MODELS-001](calibration-rate-models/01-curve-entry-and-quote-domains.md#accepted-decision-for-explicit-hull-white-calibration-entry-and-quote-domains).

Independent cap and floor calculations cover regular synthetic grids,
separate benchmark and coupon accruals, the delayed-payment
intrinsic-bound case and paired premium checks. Production fitting,
market references, restoration and host qualification remain pending.
[CALIBRATION-RATE-MODELS-002](calibration-rate-models/02-cap-schedules-and-quote-inversion.md#accepted-decision-for-checked-cap-and-floor-strips-and-implied-normal-inversion).

Independent ATM swaption calculations cover actual-payment par,
regular synthetic grid admission and Black inverse geometry near
both premium boundaries. Production fitting, market references,
restoration and host qualification remain pending.
[CALIBRATION-RATE-MODELS-003](calibration-rate-models/03-atm-swaption-quotes.md#accepted-decision-for-exact-atm-swaption-targets-and-native-quote-reconstruction).

Independent synthetic Jamshidian calculations cover regular negative
coupons, agreement with direct Gaussian payoff integration, the
exercise residual and a small positive variance case. Production pricing,
market references, restoration and host qualification remain pending.
[CALIBRATION-RATE-MODELS-004](calibration-rate-models/04-jamshidian-decomposition.md#accepted-decision-for-checked-synthetic-jamshidian-decomposition).

Independent contractual Gaussian calculations cover delayed-payment
covariance, weighted tail mass and a narrow exercise region missed
by quadrature nodes. Production pricing, market references,
restoration and host qualification remain pending.
[CALIBRATION-RATE-MODELS-005](calibration-rate-models/05-contractual-gaussian-integration.md#accepted-decision-for-checked-contractual-gaussian-swaption-integration).

Independent free Hull–White calculations cover mixed Normal and
Black quote weighting, deterministic Halton proposals and two
parameter pairs that price the same one-payment swaption.
Production fitting, market references, restoration and host
qualification remain pending.
[CALIBRATION-RATE-MODELS-006](calibration-rate-models/06-two-parameter-fit.md#accepted-decision-for-bounded-identified-two-parameter-hull-white-fitting).

The accepted fixed-κ cap and floor fit has independent delayed-payment
premium and two-branch calculations. Production fitting, market
references, restoration and host qualification remain pending.
[CALIBRATION-RATE-MODELS-007](calibration-rate-models/07-fixed-kappa-cap-fit.md#accepted-decision-for-bounded-fixed-kappa-cap-and-floor-premium-fitting).

The accepted piecewise Hull–White bootstrap has independent
live-fixing variance and delayed-payment two-branch calculations.
Production bootstrap, dated market references, restoration and host
qualification remain pending.
[CALIBRATION-RATE-MODELS-008](calibration-rate-models/08-piecewise-sigma-bootstrap.md#accepted-decision-for-live-fixing-hullwhite-sigma-bootstrapping).

The accepted LMM loading-scale fit has independent quote-clock,
displaced ATM premium and two-factor weight calculations. Production
fitting, independent multi-forward comparison, restoration and host
qualification remain pending.
[CALIBRATION-RATE-MODELS-009](calibration-rate-models/09-lmm-rebonato-calibration.md#accepted-decision-for-single-slice-lmm-loading-scale-calibration).

The accepted scenario specification and composition package has
independent order, compounding and identity checks. Production
execution, restoration and host qualification remain pending.
[SCENARIOS-001](scenarios/01-specification-and-composition.md#accepted-decision-for-checked-scenario-specifications-and-ordered-composition).

The accepted ordered and atomic scenario execution package has
independent state-transition and error-order checks. Production
execution, rollback and host qualification remain pending.
[SCENARIOS-002](scenarios/02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution).

The accepted scenario hierarchy expansion package has independent
overlap arithmetic and JavaScript order checks. Production selection,
rollback and host qualification remain pending.
[SCENARIOS-003](scenarios/03-hierarchy-resolution.md#accepted-decision-for-typed-scenario-hierarchy-expansion-and-overlap).

The accepted FX and equity scenario package has independent directional
FX, cross-rate, equity compounding and multiplier boundary calculations.
Production execution, restoration and host qualification remain pending.
[SCENARIOS-004](scenarios/04-fx-and-equity-shocks.md#accepted-decision-for-frozen-fx-and-checked-equity-scenario-shocks).

The accepted direct rate and CPI scenario package has independent
projected term-rate, off-pillar composition and anchored CPI checks.
Production execution, restoration and host qualification remain pending.
[SCENARIOS-005](scenarios/05-direct-rate-shocks.md#accepted-decision-for-typed-direct-rate-and-cpi-parameter-shocks).

The accepted scenario node delivery package has independent date,
exact-width geometry and linear and log-linear delivery checks.
Production execution, conditioning and host qualification remain pending.
[SCENARIOS-006](scenarios/06-node-delivery-solve.md#accepted-decision-for-exact-scenario-coordinates-and-checked-node-delivery).

The accepted hazard and CDS scenario package has independent native
bucket and one-period intensity and par-spread calculations. Production
replay, pricing, restoration and host qualification remain pending.
[SCENARIOS-007](scenarios/07-hazard-quote-shocks.md#accepted-decision-for-native-hazard-shocks-and-exact-cds-scenario-replay).

The accepted commodity and volatility-index scenario package has
independent signed price, zero index level and interpolation checks.
Production execution, restoration and host qualification remain pending.
[SCENARIOS-008](scenarios/08-commodity-and-vol-index.md#accepted-decision-for-typed-commodity-and-volatility-index-scenario-shocks).

The accepted scenario volatility grid package has independent
selective scaling, range and fixed-forward-moneyness checks.
Production execution, restoration and host qualification remain pending.
[SCENARIOS-009](scenarios/09-volatility-surface-shocks.md#accepted-decision-for-exact-scenario-volatility-grid-shocks).

The accepted scenario correlation package has independent detachment
conversion, sector shift and matrix feasibility checks. Production
execution, tranche pricing, restoration and host qualification remain pending.
[SCENARIOS-010](scenarios/10-correlation-shocks.md#accepted-decision-for-checked-scenario-correlation-shocks).

The accepted scenario instrument override package has independent
mark-factor, representability, settlement Z-spread and composite
contribution checks. Production routing, restoration and host
qualification remain pending.
[SCENARIOS-011](scenarios/11-instrument-overrides.md#accepted-decision-for-checked-scenario-instrument-overrides).

The accepted statement-shock and rate-binding package has independent
signed and Decimal forecast, rate conversion, operation-order and
inclusive-cutoff calculations. Runtime mutation, evaluation, rollback
and host qualification remain pending.
[SCENARIOS-012](scenarios/12-statement-bindings.md#accepted-decision-for-checked-scenario-forecast-shocks-and-rate-bindings).

The accepted time-roll package has independent date resolution,
fixing eligibility, factor-ratio and local survival checks. Production
roll, replay, restoration and host qualification remain pending.
[SCENARIOS-013](scenarios/13-market-time-roll.md#accepted-decision-for-checked-scenario-time-rolls-and-horizon-replay).

The accepted roll-carry package has independent settlement-phase,
signed sizing and currency arithmetic examples. Production pricing,
row isolation, restoration and host qualification remain pending.
[SCENARIOS-014](scenarios/14-carry-aggregation.md#accepted-decision-for-checked-scenario-roll-carry-and-native-aggregation).

The accepted horizon-attribution package has independent cash-aware
return, contribution closure and annualization examples. Production
attribution, restoration and host qualification remain pending.
[SCENARIOS-015](scenarios/15-horizon-attribution-and-returns.md#accepted-decision-for-checked-scenario-horizon-attribution-and-returns).

The accepted event-inspired template package has independent JSON
asset-count, component-order and shock-unit checks. Production use
on bound markets, restoration and host qualification remain pending.
[SCENARIOS-016](scenarios/16-historical-template-parameters.md#accepted-decision-for-checked-event-inspired-stress-templates).

The accepted scenario reporting and replay package has independent
effect-count, cancellation and scoped identity checks, including the
historical c1 fixture. Production replay, restoration and host
qualification remain pending.
[SCENARIOS-017](scenarios/17-reports-and-replay.md#accepted-decision-for-checked-scenario-reports-and-replay).

The accepted portfolio holding package has independent signed sizing,
exact Money and attribute comparison checks. Runtime construction,
valuation, restoration and host qualification remain pending.
[PORTFOLIO-EXECUTION-001](portfolio-execution/01-position-sizing-and-validation.md#accepted-decision-for-checked-portfolio-holdings-and-signed-sizing).

The accepted book hierarchy and rollup package has independent
depth, signed subtotal and Money reduction-order checks. Production
rollup, restoration and host qualification remain pending.
[PORTFOLIO-EXECUTION-002](portfolio-execution/02-book-hierarchy-and-rollups.md#accepted-decision-for-checked-book-hierarchy-and-nav-rollups).

The accepted portfolio valuation profile package has independent menu,
failure-policy and signed scaling checks. Production pricing, restoration
and host qualification remain pending.
[PORTFOLIO-EXECUTION-003](portfolio-execution/03-valuation-profiles-and-failures.md#accepted-decision-for-checked-portfolio-valuation-profiles-and-failures).

The accepted portfolio execution package has independent scheduling
boundary, error order, seed and NAV precision checks. Production execution,
thread-count behavior and host qualification remain pending.
[PORTFOLIO-EXECUTION-004](portfolio-execution/04-execution-order-and-reduction.md#accepted-decision-for-checked-portfolio-execution-and-nav-reduction).

The accepted selective repricing package has independent typed routing,
credit-index replacement, missing change proof and FX refresh checks.
Production equivalence and host qualification remain pending.
[PORTFOLIO-EXECUTION-005](portfolio-execution/05-dependencies-and-selective-reuse.md#accepted-decision-for-checked-portfolio-dependencies-and-selective-repricing).

The accepted portfolio materialization package has independent
duplicate-key, pointer, digest-order and shared-artifact checks.
Production round trips and host qualification remain pending.
[PORTFOLIO-EXECUTION-006](portfolio-execution/06-materialization-validation.md#accepted-decision-for-checked-portfolio-materialization-and-validation).

The accepted portfolio decode cache package has independent eviction,
same-key concurrency, alias-count and timing checks. Production
concurrency, memory behavior and host qualification remain pending.
[PORTFOLIO-EXECUTION-007](portfolio-execution/07-artifact-cache-and-load-reporting.md#accepted-decision-for-bounded-portfolio-decode-caching-and-load-reporting).

The accepted portfolio FX package has independent checks of the cash-to-spot
bridge, matched-basis PV identity, small positive factors and deferred Money
conversion. Production source resolution, arithmetic and host qualification
remain pending.
[PORTFOLIO-EXECUTION-008](portfolio-execution/08-spot-and-forward-fx.md#accepted-decision-for-checked-portfolio-nav-and-cashflow-fx).

The accepted portfolio cashflow ladder package has independent signed sizing,
cutoff, native Money, conversion and partial-coverage checks. Production
providers, restoration and host qualification remain pending.
[PORTFOLIO-EXECUTION-009](portfolio-execution/09-cashflow-ladders.md#accepted-decision-for-checked-portfolio-cashflow-ladders).

The accepted portfolio metric package has independent normalization, frozen
and shocked FX, intermediate range, cancellation and coverage checks.
Production aggregation, report restoration and host qualification remain pending.
[PORTFOLIO-EXECUTION-010](portfolio-execution/10-metric-aggregation-and-reporting.md#accepted-decision-for-checked-portfolio-metric-aggregation-and-reporting).

The accepted primitive exposure package has independent signed lot, nested
FX, net and gross Money, rounding and path identity checks. Production
valuation, report restoration and host qualification remain pending.
[PORTFOLIO-EXECUTION-011](portfolio-execution/11-primitive-exposures.md#accepted-decision-for-checked-portfolio-primitive-exposures).

The accepted portfolio factor-shock package has independent unit, bucket,
directional FX, bridge and magnitude-range checks. Production routing,
pricing and host qualification remain pending.
[PORTFOLIO-EXECUTION-012](portfolio-execution/12-factor-shocks-and-routing.md#accepted-decision-for-checked-portfolio-factor-shocks-and-routing).

The accepted factor delta and profile package has independent secant,
symmetric grid, intermediate-range and draw-alignment checks. Production
repricing, convergence, restoration and host qualification remain pending.
[PORTFOLIO-EXECUTION-013](portfolio-execution/13-factor-deltas-and-pnl-profiles.md#accepted-decision-for-checked-portfolio-factor-deltas-and-profiles).

The accepted portfolio scenario package has independent scenario isolation,
signed FX, Money reconciliation and failure-order checks. Production
pricing, restoration and host qualification remain pending.
[PORTFOLIO-EXECUTION-014](portfolio-execution/14-scenario-application-and-pnl.md#accepted-decision-for-checked-portfolio-scenario-revaluation-and-mtm).

The accepted replay package has independent skipped-date, interval MTM,
drawdown ranking, precision and availability checks. Runtime pricing,
attribution, restoration and host qualification remain pending.
[PORTFOLIO-EXECUTION-015](portfolio-execution/15-replay-mtm-and-drawdown.md#accepted-decision-for-checked-portfolio-replay-and-drawdown).

The accepted portfolio netting and IM package has independent SIMM
partition, calculation-currency, Schedule net-to-gross and gross proxy
checks. Runtime, host and model qualification remain pending.
[PORTFOLIO-EXECUTION-016](portfolio-execution/16-margin-netting-and-initial-margin.md#accepted-decision-for-checked-portfolio-netting-and-initial-margin).

The accepted portfolio VM and collateral package has independent sign,
account FX, outflow, exact Money and structured identity checks. Runtime,
restoration and host qualification remain pending.
[PORTFOLIO-EXECUTION-017](portfolio-execution/17-margin-collateral-and-wire.md#accepted-decision-for-checked-portfolio-vm-and-collateral-reports).

The accepted strategy weight package has independent arithmetic examples
for exact fixed-weight admission, equal quotas and inverse-volatility scale.
Runtime, checked restoration, host and numerical-range qualification remain
pending.
[PORTFOLIO-ATTRIBUTION-001](portfolio-attribution/01-allocation-weights.md#accepted-decision-for-checked-strategy-allocation-weights).

The accepted covariance risk-budget package has independent examples for
negative starting contributions, covariance rescaling and convergence limits.
Runtime, numerical-range and host qualification remain pending.
[PORTFOLIO-ATTRIBUTION-002](portfolio-attribution/02-risk-budget-solver.md#accepted-decision-for-checked-covariance-risk-budgeting).

The accepted scalar apportionment package has independent examples for
signed midpoint rounding, exact remainder order, large unit counts, quota
bounds and result range. Runtime and host qualification remain pending.
[PORTFOLIO-ATTRIBUTION-003](portfolio-attribution/03-capital-apportionment.md#accepted-decision-for-exact-capital-apportionment).

The accepted portfolio performance package has independent handbook Dietz,
dated linking, terminal-loss, netting and short-window MWR checks. Runtime,
caller, host and numerical-range qualification remain pending.
[PORTFOLIO-ATTRIBUTION-004](portfolio-attribution/04-performance-returns.md#accepted-decision-for-checked-portfolio-performance-returns).

The accepted single-period Brinson–Fachler package has independent checks
of the published example, one-sided sectors, signed weights, exact closure
and binary64 projection. Runtime and host qualification remain pending.
[PORTFOLIO-ATTRIBUTION-005](portfolio-attribution/05-brinson-fachler.md#accepted-decision-for-checked-single-period-brinsonfachler-attribution).

The accepted continuous-factor package has independent checks of algebraic
closure, complete and incomplete fits, exposure rescaling, sector reduction
and required output range. Runtime and host qualification remain pending.
[PORTFOLIO-ATTRIBUTION-006](portfolio-attribution/06-continuous-factor-brinson.md#accepted-decision-for-checked-continuous-factor-attribution).

The accepted fixed-income attribution package has independent checks of
dated coupon and shock effects, one-sided sectors, signed net weights,
residual and active-return closure. Runtime, market-data and host
qualification remain pending.
[PORTFOLIO-ATTRIBUTION-007](portfolio-attribution/07-fixed-income-campisi.md#accepted-decision-for-checked-fixed-income-attribution).

The accepted portfolio P&L attribution package has independent endpoint,
nested FX, signed cash, monetary closure and percentage checks. Runtime,
shared translator, integration and host qualification remain pending.
[PORTFOLIO-ATTRIBUTION-008](portfolio-attribution/08-portfolio-pnl-endpoints.md#accepted-decision-for-checked-portfolio-pl-attribution).

The accepted duration-matching package has independent checks of cell
boundaries, fills, dated discount-price normalization and signed excess
closure. Runtime, market-data and host qualification remain pending.
[PORTFOLIO-ATTRIBUTION-009](portfolio-attribution/09-duration-cell-excess-returns.md#accepted-decision-for-checked-duration-matched-excess-returns).

The accepted optimization decision-space package has independent checks
of signed-PV direction, held constraints, gross and net bases, zero-PV
holdings and additive metric scaling. Runtime and host qualification remain
pending.
[PORTFOLIO-ATTRIBUTION-010](portfolio-attribution/10-optimization-decision-space.md#accepted-decision-for-checked-optimization-decision-space).

The accepted linear optimization package has independent checks of net,
gross and turnover arithmetic and average-denominator eligibility.
Production solver, reconstruction and host qualification remain pending.
[PORTFOLIO-ATTRIBUTION-011](portfolio-attribution/11-linear-program-formulation.md#accepted-decision-for-checked-linear-optimization).

The accepted factor assignment package has independent checks of signed
source sensitivities, issuer beta application and the difference between
local loadings and finite stress. Production replay, numerical-range and
host qualification remain pending.
[PORTFOLIO-ATTRIBUTION-012](portfolio-attribution/12-factor-assignment-and-credit-exposures.md#accepted-decision-for-checked-factor-assignment-and-credit-exposures).

The accepted issuer residual package has independent checks of common
fractional-year scaling, signed allocation closure, near-offset exposures
and the need for issuer attribution on shared sources. Runtime forecast,
risk, report and host qualification remain pending.
[PORTFOLIO-ATTRIBUTION-013](portfolio-attribution/13-credit-residual-risk-and-reporting.md#accepted-decision-for-checked-issuer-residual-risk-and-hierarchy-reporting).

The accepted stress and what-if package has independent checks of joint
shock composition, the credit comparison center, reporting-only FX,
issuer re-netting and resize range. Production and host qualification
remain pending.
[PORTFOLIO-ATTRIBUTION-014](portfolio-attribution/14-factor-stress-and-position-what-if.md#accepted-decision-for-checked-factor-stress-and-position-what-if).

The accepted grid attribution package has independent checks of one-sided
effects, an occupied zero-net portfolio cell, signed benchmark nets and
active return before projection. Original appendix verification and
production and host qualification remain pending.
[PORTFOLIO-ATTRIBUTION-015](portfolio-attribution/15-hierarchical-grid-attribution.md#accepted-decision-for-checked-duration-cell-and-sector-attribution).

The accepted optimization result package has independent checks of signed
reconstruction, small-weight trades, original-unit slacks, rounded quantity
deltas and stale-basis application. Solver, replay, construction and host
qualification remain pending.
[PORTFOLIO-ATTRIBUTION-016](portfolio-attribution/16-optimization-results-and-rebalance.md#accepted-decision-for-checked-optimization-results-and-rebalance).

The accepted Carino package has independent checks of ordinary linking,
exactly flat active horizons with offsetting effects, near-loss growth
and range-safe reconciliation. Production and host qualification remain
pending.
[PORTFOLIO-ATTRIBUTION-017](portfolio-attribution/17-carino-linking-and-reconciliation.md#accepted-decision-for-checked-carino-linking-and-reconciliation).

The accepted instrument attribution execution package has independent
checks of dated FX, closing-equivalent cash and the independent identity
of both endpoints. Production pricing, replay and host qualification
remain pending.
[ATTRIBUTION-001](attribution/01-execution-and-endpoints.md#accepted-decision-for-checked-instrument-attribution-execution-and-endpoints).

The accepted market factor restoration package has independent examples
of symmetric replacement, namespace isolation, qualified closing-only
inputs and a changed FX route. Production attribution, replay and host
qualification remain pending.
[ATTRIBUTION-002](attribution/02-market-factor-restoration.md#accepted-decision-for-checked-economic-factor-families-and-market-restoration).

The accepted carry package has independent checks of cash-phase
combinations, fixed-yield closure, cash realization differences,
signed funding and closing-equivalent FX. Production attribution,
pricing and host qualification remain pending.
[ATTRIBUTION-003](attribution/03-total-return-carry.md#accepted-decision-for-checked-period-cash-gross-carry-and-funding).

The accepted Waterfall package has independent checks of order effects,
offsetting marks, price and cash closure, reporting FX and nested
credit details. Production pricing, replay and host qualification
remain pending.
[ATTRIBUTION-004](attribution/04-ordered-waterfall.md#accepted-decision-for-checked-ordered-waterfall-revaluation).

The accepted Parallel package has independent checks of pair signs,
zero singles with nonzero interaction, grouping, higher-order residual,
cash realization and reporting FX. Production pricing, replay and host
qualification remain pending.
[ATTRIBUTION-005](attribution/05-parallel-and-cross-factor.md#accepted-decision-for-checked-parallel-repricing-and-cross-factor-effects).

The accepted Taylor curve risk package has independent checks of rate-clock
mapping, signed credit twists, joint directional gamma, zero-shock credit centers
and unequal-node curvature. Production pricing, replay and host qualification
remain pending.
[ATTRIBUTION-006](attribution/06-taylor-curve-risk.md#accepted-decision-for-checked-taylor-curve-sensitivities-and-directional-gamma).

The accepted Taylor volatility and cash theta package has independent checks
of directional volatility curvature, disjoint restoration, cash realization
and mixed-anchor residual. Production pricing, cash and host qualification
remain pending.
[ATTRIBUTION-007](attribution/07-taylor-volatility-and-restoration.md#accepted-decision-for-checked-taylor-volatility-restored-factors-and-cash-theta).

The accepted MetricsBased input package has independent checks of native
rate-clock mapping, credit twists, directed FX, model-parameter repricing,
exact carry horizons and closing cash reconciliation. Production metric,
pricing, cash and host qualification remain pending.
[ATTRIBUTION-008](attribution/08-metric-inputs-and-move-pairing.md#accepted-decision-for-checked-metric-selection-horizon-matching-and-market-move-pairing).

The accepted metric rate and credit P&L package has independent checks of
credit twists, matched spread and rate curvature, intensity risk and product
scaling. Production metric, pricing and host qualification remain pending.
[ATTRIBUTION-009](attribution/09-metric-rates-and-credit.md#accepted-decision-for-checked-metric-rate-and-credit-pl).

The accepted other metric factor and mixed P&L package has independent checks
of spot units, directed and unequal FX moves, native Normal volatility, CPI
growth, dividend yield, mixed terms and small Money amounts. Production metric,
pricing and host qualification remain pending.
[ATTRIBUTION-010](attribution/10-metric-other-factors.md#accepted-decision-for-checked-metric-spot-fx-volatility-inflation-and-mixed-factor-pl).

The accepted credit hierarchy package has independent checks of signed beta
moves and adder, replay order, measured shape, separate curvature and parent
cash closure. Production model, pricing, replay and host qualification remain
pending.
[ATTRIBUTION-011](attribution/11-credit-factor-hierarchy.md#accepted-decision-for-checked-credit-hierarchy-and-spread-replay-allocation).

The accepted rates benchmark and credit carry package has independent
checks of signed benchmark carry, separate price and cash differences,
signed hierarchy weights and a zero denominator. Production benchmark,
cash, model and host qualification remain pending.
[ATTRIBUTION-012](attribution/12-credit-carry-partition.md#accepted-decision-for-checked-rates-benchmark-and-credit-carry-allocation).

The accepted reporting FX and residual package has independent checks of
composed FX, representation rounding, signed sizing, independent endpoint
reductions and exact-zero tolerance and share behavior. Production arithmetic,
report and host qualification remain pending.
[ATTRIBUTION-013](attribution/13-target-currency-and-scaling.md#accepted-decision-for-checked-reporting-fx-sizing-aggregation-and-residual-qualification).

The accepted single-period return contribution package has independent
checks of small and signed denominators, supplied weights, cancellation,
groups and specific return. Production arithmetic, wire and host
qualification remain pending.
[ATTRIBUTION-014](attribution/14-return-contribution-weights.md#accepted-decision-for-checked-single-period-return-contributions).

The accepted detail and reporting package has independent checks of delimiter
collisions, duplicate keys, partition closure, signed Waterfall cash and Decimal
precision. Production projection, schema and host qualification remain pending.
[ATTRIBUTION-015](attribution/15-detail-and-reporting-contracts.md#accepted-decision-for-checked-detail-identities-report-projections-and-schemas).

The accepted grouped benchmark-relative package has independent checks of
one-sided groups, exact weights, active groups with zero net weight, centered
closure and a small active difference with equal projected side totals.
Production arithmetic, wire and host qualification remain pending.
[ATTRIBUTION-016](attribution/16-benchmark-relative-return.md#accepted-decision-for-checked-grouped-benchmark-relative-returns).

The accepted margin registry and contractual terms package has live source
inspection, primary reference checks and an exact three-rate gross schedule
example. Production registry, calculator, agreement and host qualification
remain pending.
[MARGIN-COLLATERAL-IM-001](margin-collateral-im/01-registry-and-defaults.md#accepted-decision-for-explicit-margin-parameter-snapshots-and-contractual-terms).

The accepted SIMM parameter package has exact positive-pivot checks of four
bundled matrices and primary-source comparisons for the named CQ and commodity
tables. Production arithmetic, portfolio and host qualification remain pending.
[MARGIN-COLLATERAL-IM-002](margin-collateral-im/02-simm-parameter-validation.md#accepted-decision-for-checked-simm-parameter-profiles-and-correlation-validation).

Independent examples for the accepted SIMM sensitivity package tested matching
volatility units, FX translation and pair identity, compensation, distinct
expiry weights and underflow. Source repricing, runtime and host qualification
remain pending.
[MARGIN-COLLATERAL-IM-003](margin-collateral-im/03-sensitivity-inputs.md#accepted-decision-for-checked-simm-sensitivity-identity-scaling-and-netting).

Independent Decimal examples for the accepted SIMM IR package covered
distinct subcurves, tenor and currency offsets, the signed sum cap, and
vega weighting and concentration. Runtime, portfolio and host qualification
remain pending.
[MARGIN-COLLATERAL-IM-004](margin-collateral-im/04-simm-interest-rate.md#accepted-decision-for-checked-simm-interest-rate-delta-and-vega-aggregation).

Independent Decimal examples for the accepted qualifying-credit package
covered signed concentration, payment currency and seniority, volatility
weighting, residual addition and invalid effective dependence. Runtime,
portfolio and host qualification remain pending.
[MARGIN-COLLATERAL-IM-005](margin-collateral-im/05-simm-qualifying-credit.md#accepted-decision-for-checked-simm-qualifying-credit-delta-and-vega).

Independent Decimal examples for the accepted nonqualifying-credit package
covered classified and residual weights, same and different tranche
concentration, cross-bucket vega and linear residual addition. Runtime,
portfolio and host qualification remain pending.
[MARGIN-COLLATERAL-IM-006](margin-collateral-im/06-simm-nonqualifying-credit.md#accepted-decision-for-checked-simm-nonqualifying-credit-delta-and-vega).

Exact-rational checks of the published classified equity correlation matrix
and Decimal examples of classified and residual delta, HVR and bucket 12
vega support the accepted equity package. Runtime, portfolio and host
qualification remain pending.
[MARGIN-COLLATERAL-IM-007](margin-collateral-im/07-simm-equity.md#accepted-decision-for-checked-simm-equity-delta-and-vega).

Independent arithmetic for the accepted FX package covered reciprocal shocks,
signed high-volatility dependence, pair-specific vega proxies, concentration
and invalid custom effective dependence. Runtime, portfolio and host
qualification remain pending.
[MARGIN-COLLATERAL-IM-008](margin-collateral-im/08-simm-fx.md#accepted-decision-for-checked-simm-fx-delta-and-pair-vega).

The accepted commodity package has a comparison of all published inter-bucket
coefficients, positive exact-rational pivots and Decimal examples of exact
factor delta, signed caps, bucket 16 and vega concentration. Runtime,
portfolio and host qualification remain pending.
[MARGIN-COLLATERAL-IM-009](margin-collateral-im/09-simm-commodity.md#accepted-decision-for-checked-simm-commodity-delta-and-vega).

Independent arithmetic for the accepted curvature package covered expiry
weighting, signed perspective, the normal quantile, squared FX dependence,
commodity Other and the IR adjustment. Runtime, portfolio and host
qualification remain pending.
[MARGIN-COLLATERAL-IM-010](margin-collateral-im/10-simm-curvature.md#accepted-decision-for-checked-simm-expiry-scaling-and-curvature-aggregation).

Independent arithmetic for accepted SIMM assembly checked separate product
totals and the historical IR/equity correlation within a product. The
accepted historical profile uses its own ten-business-day horizon. Runtime,
portfolio and host qualification remain pending.
[MARGIN-COLLATERAL-IM-011](margin-collateral-im/11-simm-total-and-mpor.md#accepted-decision-for-product-class-simm-assembly-and-supported-horizons).

The gross schedule decision has an independent comparison of all 18
embedded rate cells to Basel Table 1 and Decimal examples at the two-year
and five-year cutoffs. Runtime, portfolio and host qualification remain
pending.
[MARGIN-COLLATERAL-IM-012](margin-collateral-im/12-schedule-notional.md#accepted-decision-for-checked-gross-schedule-initial-margin).

Independent examples for schedule netting covered partial and exact
offsets, zero gross replacement cost, a repeating ratio and cancellation.
Runtime, portfolio and host qualification remain pending.
[MARGIN-COLLATERAL-IM-013](margin-collateral-im/13-schedule-net-gross.md#accepted-decision-for-checked-schedule-netting-and-reduction).

Primary CCP disclosures and independent gross-sizing arithmetic support
the cleared initial-margin scope and proxy example. Runtime, portfolio,
external source and host qualification remain pending.
[MARGIN-COLLATERAL-IM-014](margin-collateral-im/14-ccp-external-and-proxy.md#accepted-decision-for-elected-cleared-initial-margin-routes).

Independent checks for collateral valuation covered the published
reference rates, exact maturity boundaries, additive haircut bounds and
credited value. Runtime, portfolio and host qualification remain pending.
[MARGIN-COLLATERAL-IM-015](margin-collateral-im/15-collateral-eligibility-and-haircuts.md#accepted-decision-for-checked-collateral-eligibility-and-credited-value).

Independent examples for concentration checked repeated class holdings,
gross and credited shares, exact equality and a large-value comparison.
Runtime and host qualification remain pending.
[MARGIN-COLLATERAL-IM-016](margin-collateral-im/16-collateral-concentration.md#accepted-decision-for-checked-collateral-pool-concentration).

Independent IM account examples covered target and signed transfer
amounts, elected MTA equality and exact subtraction at large values.
Runtime, portfolio and host qualification remain pending.
[MARGIN-COLLATERAL-IM-017](margin-collateral-im/17-csa-selection-and-im-terms.md#accepted-decision-for-checked-csa-elections-and-one-way-im-account-terms).

Independent VM examples covered side thresholds, MTA equality, transfers
rounded after the gate, a change of collateral side and elected full return.
Runtime, replay and host qualification remain pending.
[MARGIN-COLLATERAL-IM-018](margin-collateral-im/18-variation-margin.md#accepted-decision-for-checked-signed-variation-margin-and-transfers).

Independent VM replay examples checked effective window boundaries,
calendar-day versus business-day lag and partial settlement. Runtime,
portfolio and host qualification remain pending.
[MARGIN-COLLATERAL-IM-019](margin-collateral-im/19-margin-dates-and-replay.md#accepted-decision-for-checked-vm-schedules-and-settlement-replay).

Independent repo margin examples checked trigger equality, full
shortfall, credit for elected pending transfers, capped refunds and
signed interest. Runtime, portfolio and host qualification remain pending.
[MARGIN-COLLATERAL-IM-020](margin-collateral-im/20-repo-margin-cashflows.md#accepted-decision-for-checked-repo-cash-margin-and-interest).

Independent collateral metric examples checked zero requirements, small
shortfalls on large balances, signed funding cost and the full haircut-step
boundary. Runtime and host qualification remain pending.
[MARGIN-COLLATERAL-IM-021](margin-collateral-im/21-collateral-metrics.md#accepted-decision-for-checked-collateral-metrics).

Independent margin wire examples checked contribution and snapshot identity,
explicit zero and paired curvature. Runtime, generated schema and host
qualification remain pending.
[MARGIN-COLLATERAL-IM-022](margin-collateral-im/22-wire-tables-and-provenance.md#accepted-decision-for-checked-margin-tables-wire-state-and-provenance).

Independent FRTB input examples checked delta scale, equity repo
weights, reporting-currency legs and snapshot admission. Runtime,
schema, host and regulatory qualification remain pending.
[MARGIN-REGULATORY-XVA-001](margin-regulatory-xva/01-frtb-inputs-and-wire.md#accepted-decision-for-checked-frtb-inputs-and-provenance).

Independent FRTB aggregation examples checked scenario scaling, conditional
capping and its error case, non-CTP addition, tie order and scaled norms.
Runtime, host and regulatory qualification remain pending.
[MARGIN-REGULATORY-XVA-002](margin-regulatory-xva/02-frtb-scenarios-and-aggregation.md#accepted-decision-for-checked-frtb-scenarios-and-aggregation).

Independent GIRR delta examples checked the tenor floor, distinct-curve
correlation, offsetting weighted sensitivities and relief arithmetic.
Runtime, host and regulatory qualification remain pending.
[MARGIN-REGULATORY-XVA-003](margin-regulatory-xva/03-frtb-girr-delta.md#accepted-decision-for-checked-girr-delta).

Independent credit spread delta evidence compared the three weight
schedules and 55 sector-pair coefficients with the published tables,
and checked index assignment, basis correlation and residual addition.
Runtime, host and regulatory qualification remain pending.
[MARGIN-REGULATORY-XVA-004](margin-regulatory-xva/04-frtb-credit-delta.md#accepted-decision-for-checked-credit-spread-delta).

Independent equity delta examples checked the size and index classification
thresholds, repo scaling, mixed-pair correlation and bucket 11 aggregation.
Both weight schedules were compared with Table 10. Runtime, host and
regulatory qualification remain pending.
[MARGIN-REGULATORY-XVA-005](margin-regulatory-xva/05-frtb-equity-delta.md#accepted-decision-for-checked-equity-spot-and-repo-delta).

The commodity delta weights and correlations were compared with Tables 11
and 12. Independent examples checked the relative shock and weight scales,
three-axis pair correlation and mixed-sign bucket 11 aggregation. Runtime,
host and regulatory qualification remain pending.
[MARGIN-REGULATORY-XVA-006](margin-regulatory-xva/06-frtb-commodity-delta.md#accepted-decision-for-checked-commodity-delta).

The FX delta review checked the published pair list and first-order cross
rule. Independent examples verified reciprocal shock direction, both
weight scales and the uniform-correlation quadratic under all three
scenarios. Runtime, host and regulatory qualification remain pending.
[MARGIN-REGULATORY-XVA-007](margin-regulatory-xva/07-frtb-fx-delta.md#accepted-decision-for-checked-fx-delta).

The GIRR vega review checked both prescribed grids, the liquidity-horizon
weight and expiry-only scope. Independent examples covered input scaling,
pairs differing on both axes and the scenario coefficients. Runtime, host
and regulatory qualification remain pending.
[MARGIN-REGULATORY-XVA-008](margin-regulatory-xva/08-frtb-girr-vega.md#accepted-decision-for-checked-girr-vega).

The credit, equity and commodity vega review checked the expiry grid,
weight schedules and pair and bucket rules. Independent arithmetic covered
the equity weight and cap, index and overlap boundaries, and commodity
and non-CTP other-sector aggregation. Runtime, host and regulatory
qualification remain pending.
[MARGIN-REGULATORY-XVA-009](margin-regulatory-xva/09-frtb-bucketed-vega.md#accepted-decision-for-checked-credit-equity-and-commodity-vega).

The FX vega review checked the prescribed expiry grid and liquidity-horizon
weight. Independent examples covered same-pair expiry decay and cross-pair
charges with different expiries and signs. Runtime, host and regulatory
qualification remain pending.
[MARGIN-REGULATORY-XVA-010](margin-regulatory-xva/10-frtb-fx-vega.md#accepted-decision-for-checked-fx-vega).

The curvature review checked the prescribed input, shock, correlation
and direction rules. Independent examples covered delta removal, shock
adjustments, opposite directions across FX buckets, ties, signed sums
and zero floors. Runtime, host and regulatory qualification remain
pending.
[MARGIN-REGULATORY-XVA-011](margin-regulatory-xva/11-frtb-curvature.md#accepted-decision-for-checked-frtb-curvature).

The default risk review checked the nine rating weights and the gross JTD
rules. Independent examples covered zero-notional bond calls, maturity
boundaries, seniority offsets and mixed-rating hedge benefit. Runtime,
host and regulatory qualification remain pending.
[MARGIN-REGULATORY-XVA-012](margin-regulatory-xva/12-frtb-default-risk.md#accepted-decision-for-checked-non-securitisation-default-risk-capital).

The residual risk add-on review checked chargeable scope, the exemptions
and both prescribed weights. Independent examples covered unmatched gross
aggregation and finite-input overflow. Runtime, host and regulatory
qualification remain pending.
[MARGIN-REGULATORY-XVA-013](margin-regulatory-xva/13-frtb-residual-risk.md#accepted-decision-for-checked-residual-risk-add-on).

The SA-CCR trade input review checked Basel eligibility, classification,
delta and MPOR rules and the current Rust validation paths. Independent
examples covered ordinary option deltas, tranche magnitude, physical
exercise maturity, FX leg selection and MPOR floors. Runtime, schema,
host and regulatory qualification remain pending.
[MARGIN-REGULATORY-XVA-014](margin-regulatory-xva/14-saccr-inputs-and-supervisory-delta.md#accepted-decision-for-checked-sa-ccr-trade-inputs-and-supervisory-delta).

The SA-CCR maturity and duration review checked the prescribed floors,
maturity horizons and current Rust and host result paths. Independent
examples covered short and forward-starting duration, cash and physical
exercise, and MPOR factors above one. Runtime, schema, host and regulatory
qualification remain pending.
[MARGIN-REGULATORY-XVA-015](margin-regulatory-xva/15-saccr-maturity-and-duration.md#accepted-decision-for-checked-sa-ccr-maturity-factors-and-supervisory-duration).

The SA-CCR IR add-on review checked prescribed hedging sets, maturity
buckets, offsets and factors. Independent examples covered boundaries,
opposing contributions, set separation and the scaled norm on large finite
amounts. Runtime, schema, host and regulatory qualification remain pending.
[MARGIN-REGULATORY-XVA-016](margin-regulatory-xva/16-saccr-ir-addon.md#accepted-decision-for-the-checked-sa-ccr-interest-rate-add-on).

Selected tests and references were inspected; this does not claim review of
every test body. Numerical suites, simulation experiments and vendor comparisons
were not executed for these documentation audits. Independent semantic reviews
sample records; they do not mathematically certify every implementation or
qualify a release. The first batch's core reference-data consistency check compares
maintained data with generated tables; it does not verify official holidays.
Accounting/regulatory labels and embedded versions do not establish current
compliance. Independent provenance, convergence, domain coverage and justified
tolerances remain specific follow-ups in the
[review register](FOLLOW_UPS.md).

Maintain these boundaries under
[ADR 0026](governance/0026-methodology-decisions-and-inventory.md). Trace actual callers,
update the record and source mapping after substantive changes, and qualify
consumers separately where their units, defaults, state or failure behavior
differ from the shared kernel.
