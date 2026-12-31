# ADR 0030: CDS survival integration and valuation conventions

**Decision status:** Accepted — scoped single-name CDS engine selection, 2026-11-13.

**Implementation status:** The single-name CDS engine supplies analytic
legs to CDS indices. See [current evidence](#current-evidence-2026-12-30)
for the scope of the implemented convention paths.

**Validation status:** The single-name tests cover coupon dates and settlement.
The QuantLib fixtures provide a separate check on the leg values.

**Audit date:** 2026-11-05

**Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`

## Accepted selection

The existing [CREDIT-12 decision](12-cds-legs.md#accepted-decision-for-checked-cds-legs-and-quote-basis) owns the accepted
single-name CDS schedule, coverage, settlement, integration and quote basis.
Retain the reduced-form `HazardRate` engine, with explicit dated terms
and one set of legs for economic PV and matching clean or dirty quotes.
The observed sections below document historical paths and defaults.

## Current evidence, 2026-12-30

The [convention accessor](../../../../finstack-quant/valuations/core/src/market/conventions/defs.rs)
and [pricing kernel](../../../../finstack-quant/valuations/credit/src/cds/pricing/metrics.rs)
agree on the par denominator. Scheduled coupons and accrual on default
enter every convention. `BloombergCdswClean` deducts the clean rebate.
`BloombergCdswCleanFullPremium` retains a clean economic mark while
quoting on full premium. `IsdaDirty` and `QuantLibIsdaParity` both use
full premium. The selected par annuity must be positive and finite.

The [single-name](../../../../goldens/data/pricing/quantlib/cds/cds_quantlib_flat_hazard_decomposition.json)
and [index](../../../../goldens/data/pricing/quantlib/cds_index/cds_index_quantlib_flat_hazard_single_curve.json)
comparisons use QuantLib 1.44.1. Each uses USD 10 million notional.
For the dirty convention, `risky_pv01` uses the magnitude of QuantLib's
`couponLegBPS()`. The original scheduled-only controls are preserved.

| Fixture | Full coupon USD/bp | Scheduled USD/bp | Absolute tolerance USD/bp |
| --- | ---: | ---: | ---: |
| Single name | 4750.472068110411 | 4744.408070298757 | 0.1 |
| Single-curve index | 4578.0522702512735 | 4569.281676165757 | 0.1 |

Both generator drift checks passed. This checks reproducibility of the
external data. Rust, Python and WASM golden comparisons are separate.
The scoped `finstack-quant-valuations-credit` suite passed 330 tests
with two skipped, including the independent dirty-coupon integral and
a low historical survival case. Subsequent edits added source-base and
calendar identity to the prepared-grid key and checked conversion of
hazard times to dates. Those edits postdate the scoped run.

## Observed choice and rationale

`CreditDefaultSwap` selects a reduced-form hazard engine with conditional
survival and piecewise analytical protection and accrual-on-default integration.
`CdsValuationConvention` bundles premium, step-in, clean/dirty and par-spread
policies; its observed default is `BloombergCdswClean`.

The source rationale is screen reconciliation for named convention bundles,
with both curve knot grids retained and discount/hazard clocks kept distinct.
The [CDS leg record](12-cds-legs.md) owns those conventions, integration details
and source evidence. The accepted contract replaces the observed vendor bundles and default.

Rationale for selecting a shared engine: a common reduced-form engine
keeps CDS calibration, pricing and spread risk on compatible cashflow and
recovery assumptions; explicit convention bundles make comparisons with named
reference systems reproducible. This proposed rationale does not establish
a library-wide default.

## Observed scope and selection

The scope is single-name running/upfront CDS, including supported forward
protection starts, and the analytic leg engine reused by `CdsIndex`. Discount
and hazard curves are required; contract and bootstrap recovery must satisfy
the agreement check in the [leg input contract](12-cds-legs.md#scope-and-input-domain).

`Instrument::default_model()` and the registered CDS pricer select
`ModelKey::HazardRate`; `base_value` uses `CdsPricer::npv_full`. The
[typed convention bundles](12-cds-legs.md#selection-and-controls) are explicit
alternatives. Individual Boolean mixtures and alternative numerical integrators
are not exposed selections. Regional `CdsConvention` schedule presets are
distinct: an ISDA regional constructor does not select `IsdaDirty` automatically.

Protection ends at the premium leg's contractual end. Separate protection
termination, stochastic recovery, default contagion and counterparty credit
adjustments are outside this engine. Index weighting and defaulted-name
treatment, hazard calibration, and quote-risk replay are separate choices.

## Methodology ownership

| Choice or algorithm | Detailed owner |
| --- | --- |
| Convention bundles, units, conditional legs, grid, settlement, lifecycle and failure behavior | [CDS legs](12-cds-legs.md) |
| Hazard representation and conditional default probability | [Hazard survival](../core-market/hazard-survival.md) |
| Analytic index aggregation versus informational projected cashflows | [Index valuation](14-index-valuation.md) and [index inputs](../core-market/credit-index-composition.md) |
| Quote-space credit/rate/recovery risk and margin eligibility | [CDS/index risk](13-cds-and-index-risk.md) |
| Quote contracts and fixed-recovery hazard fitting | [Accepted CDS materialization](../calibration-framework/07-cds-materialization.md#accepted-decision-for-single-name-cds-calibration-and-quote-settlement) and [hazard calibration](../calibration-targets/05-hazard-calibration.md) |

The owners retain numerical formulas, settings, source/test/reference evidence
and material limitations. This selection does not adopt adjacent
calibration, index or risk policies.

## Alternatives and tradeoffs

The named convention variants support different reference comparisons. Their
outputs are not interchangeable clean/dirty labels: schedule and accrual
policies can change the legs. Midpoint integration is simpler but loses
within-window discount/default timing; adaptive integration can estimate error
for smooth interpolants but costs more and needs calendar-discontinuity
handling. Neither is an alternative registered CDS engine. A structural default
model changes calibration assumptions and is not a missing-input substitute.

## Limitations and evidence

The dated schedule and the named convention paths remain distinct.
Named grids use whole calendar dates for discount lookups, so exact
integration over arbitrary interpolated curves is outside this evidence.
Positive default settlement delays require an explicit calendar.
Inconsistent recovery, currency conflicts and missing required curves fail.

The named QuantLib and Bloomberg fixtures retain provenance limitations in the
[leg evidence](12-cds-legs.md#evidence); labels alone do not certify equivalence
under [ADR 0014](../../project/0014-financial-reference-evidence.md).
