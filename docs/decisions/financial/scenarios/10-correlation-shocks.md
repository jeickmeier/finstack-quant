# SCENARIOS-010: Base-correlation and structured-credit correlation shocks

- Decision status: **Accepted 2026-11-15 — complete exact base-correlation, validated structured-credit dependence and effect publication package.**
- Implementation status: **Partial.** The scenario owner checks the selected model and live collateral. Valuation-side qualification is deferred.
- Validation status: **Independent analytical references derived.** The Rust selected-copula and inactive-model controls passed after the valuation deferral. The calibrated 700 bp case passed in 29.945 seconds on its own after a 60 second timeout. Deal preparation remains open.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

> **Amended 2026-12-22 (owner: remove the prepay-default correlation).** Item 5 is
> withdrawn. The operation `PrepayDefaultCorrelationPts`
> (`prepay_default_correlation_pts`) and the coefficient it changed no longer
> exist, because the structured-credit pricer moves prepayments and defaults with
> one factor. A scenario that names the operation is rejected as an unknown kind.

## Accepted decision for checked scenario correlation shocks

1. **Bind the exact base-correlation source and match native detachments.**
   Require the qualified pool, maturity and loss-model basis. Divide integer
   detachment bp by 100 to obtain percent of original pool notional.
   Thus `700 bp` selects `7.0`. A native correlation delta of `.01` is one
   correlation percentage point. `None` selects all knots and an explicit
   empty list selects none. Validate the source, finite delta and every
   selector even at zero. Reject duplicate and off-grid detachments.
   [Accepted base-correlation sources](../core-market/base-correlation.md#accepted-decision-exact-base-correlation-sources-and-unclipped-native-shocks).

2. **Admit the complete base-correlation replacement.** Add the delta
   at the selected knots and reject any result outside `[0,1]`.
   Preserve exact endpoints, untouched knots and source identity.
   Rebind affected credit-index dependencies atomically. Keep shape
   findings advisory. The selected tranche pricer owns loss consistency
   and endpoint support.
   [Accepted typed market lifecycle](../core-market/context-lifecycle.md#accepted-decision-typed-targets-and-atomic-context-lifecycle).

3. **Require exact structured-credit inventory targets.** Supply a
   nonempty ordered list of unique top-level IDs. Resolve each target
   and the parameter actually consumed by its selected pricing route
   at the action's execution point. Missing, wrong-kind, composite and
   unsupported targets fail, including for zero. Retire the inventory-wide
   scan and silent skips. Record 011 owns composite price and spread
   overrides.
   [Accepted scenario execution](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution) ·
   [Instrument override record 011](11-instrument-overrides.md).

4. **Apply and validate the selected asset-correlation structure.**
   Flat moves its single coefficient within `[0,1]`. Parallel sectored
   actions add the same delta to intra- and inter-sector coefficients.
   Distinct deltas require explicit targets and a complete candidate
   satisfying `0 ≤ inter ≤ intra ≤ 1`. Matrix actions add the delta
   once to each mirrored off-diagonal pair, preserving ordered labels,
   symmetry and unit diagonal. Check the entry bounds and apply the
   accepted numerical PSD gate with an explicit tolerance. Retire
   half-deltas and clipping. Matrix repair is a separate election.
   [Accepted pool correlation](../models-and-valuations-credit/08-prepayment-and-pool-correlation.md#accepted-decision-for-checked-prepayment-and-pool-correlation) ·
   [Accepted matrix admission](../core-numerics/matrix-factorization.md#accepted-decision-checked-matrix-factors-solves-and-correlation-admission) ·
   [Higham on separate correlation repair](https://eprints.maths.manchester.ac.uk/232/).

5. **Shock the active paired-factor prepayment/default coefficient.**
   Require an explicitly configured and consumed paired-factor
   correlation in `[-1,1]`. Shared-factor and inactive configurations
   fail. An asset matrix supplies no coupling coefficient by itself.
   [Accepted waterfall factor inputs](../valuations-structured-credit/15-stochastic-waterfall.md).

6. **Publish and report represented changes.** Stage the complete
   selected update through the scenario transaction. Preserve
   requested delta, exact target and parameter identity, and typed
   before-and-after values. Count only represented changes as applied.
   Distinguish a valid unchanged result from a failed action.
   Record 017 owns the report representation.
   [Reporting record 017](17-reports-and-replay.md).

## Independent calculation checks

- Detachments `3,7,10` with correlations `.25,.45,.60` receive
  a `+.05` shock at `700 bp` as `.25,.50,.60`. The same
  arithmetic rejects `.98+.03` under the closed domain.
- Starting at intra `.30` and inter `.20`, a parallel delta
  of `.10` gives `.40,.30` and preserves their difference `.10`.
  The earlier half-delta rule gives `.40,.25` and a difference `.15`.
- A 3-by-3 identity matrix with a `−.60` parallel off-diagonal
  change has row sum and eigenvalue `−.20`. Every coefficient
  lies in range and the matrix fails exact PSD admission.

## Implementation evidence

The original source review below remains an account of the audit revision.
The accepted decision and the December withdrawal govern current behavior.

- [Base correlation](../../../../finstack-quant/scenarios/src/adapters/basecorr.rs)
  resolves the unique index owner through
  [market context](../../../../finstack-quant/core/src/market_data/context/getters.rs).
  The owner supplies the exposure fingerprint, dated series, version, maturity,
  quote IDs and copula fingerprint. The operation reports every use of a shared
  numeric source. A calibrated source retains its original fit identity.
  Rebinding checks the pool and construction evidence. The shock makes no
  claim that the shifted curve still fits those quotes.
- [Native selection](../../../../finstack-quant/core/src/market_data/term_structures/base_correlation.rs)
  uses exact percentage knots, in requested order, for application and evidence.
  All and empty selectors remain distinct. The full replacement passes through
  the market's dependency update before publication. An outward shift at one
  fails even when binary addition would round back to one. Shape observations
  remain advisory.
- [Structured-credit routing](../../../../finstack-quant/scenarios/src/adapters/structured_credit.rs)
  binds each exact ID in authored order, including separate occurrences of
  the same holding. The operation explicitly targets stochastic default
  pricing. Selection and restoration check the existing deal validation,
  [normalized collateral](../../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/asset_pool.rs),
  live exposure, distinct name IDs and
  [default model construction](../../../../finstack-quant/models/src/credit/pool/default/spec.rs).
  Both per-name and conditional-fraction applications require a granularity.
  Deterministic notes, composites, missing targets and unconsumed scalars fail
  even for a zero request. Deterministic portfolio revaluation cannot publish
  stochastic dependence P&L.
- **Deferred valuation prerequisite.** The
  [waterfall preparation](../../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/stochastic/pricer/engine/pricer.rs)
  and [stochastic route](../../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pricing_methods.rs)
  own the effective model and contractual simulation periods. Their full
  preparation checks remain private to valuation. The scenario adapter
  cannot certify that an otherwise eligible deal has a consumable period
  under every schedule and model election. Qualification against this
  preparation at execution and restoration remains open under item 3.
- [Waterfall decision 15](../valuations-structured-credit/15-stochastic-waterfall.md)
  separates the default copula from a revolver spread loading and rejects
  unsupported sector or matrix dependence. The current stochastic waterfall
  consumes a scalar Gaussian, Student-t or random-factor-loading copula.
  [Pool dependence](../../../../finstack-quant/models/src/credit/pool/correlation.rs)
  owns checked sector and labelled matrix shifts, including the caller's PSD
  tolerance and rejection of the three-name negative-eigenvalue case.
  No registered waterfall consumes a full matrix or sector pair. Such a
  scenario fails without scalar projection, partial application or repair.
  An additional non-scalar pricing route would need its own qualification.
- [Credit report admission](../../../../finstack-quant/scenarios/src/report/credit.rs)
  checks the authored amounts, targets, selected knots, parameter transitions
  and structured-credit model replacements. The application reader checks
  affected levels against the restored index and instrument inventory.
  Changed market targets, changed instrument slots and individual effects
  have distinct counts. A repeated identical assumption replacement has
  evidence and zero changed effects.

## Production controls and independent references

The [bucket integration tests](../../../../finstack-quant/scenarios/tests/shocks/bucket_filtering_test.rs)
use the CDX 46 calibration example for provenance and rebinding only. Its
quotes came from the same pricing library. The independent quoted ladder
still checks the .005 shift from .210 to .215 at the 700 bp (7%) knot.
Additional controls exercise production prices at both dependence limits.

- A one-day ACT/365F Gaussian index with two equal names, zero recovery,
  .0365 annual hazard and no premium or discounting has integrated hazard
  .0001 per name. Either default exhausts the first-loss half of the pool.
  The USD 1 million buyer receives expected value
  `1,000,000 × (1 − exp(−.0002)) = 199.980001333266669333` under independence
  and `1,000,000 × (1 − exp(−.0001)) = 99.995000166662500083` at perfect
  dependence. The fixed USD 1e-8 allowance covers binary64 and money conversion.
- A one-year USD 100,000 zero-coupon collateral pool with zero recovery,
  no discounting or prepayment and 50% default probability has two equal
  claims. The conditional-fraction waterfall at zero dependence pays the
  senior claim USD 50,000 and the residual zero in every path. At perfect
  dependence, opposite Gaussian draws straddle the median barrier. One
  path in each pair pays both claims in full and the other pays neither.
  Each claim therefore has a USD 25,000 mean, independent of sample fitting.
- In the [inventory regression](../../../../finstack-quant/scenarios/src/engine/tests.rs),
  the approved active default copula uses .20 plus .05 with the original
  .25 reference and 1e-12 tolerance, zero shift and .90 rejection. The
  historical example's separate inactive scalar is retained as a rejection
  case with unchanged .20. These controls qualify the scenario transition,
  without claiming full stochastic calibration or convergence validation.

## Historical audit observations

### Bounds and base-correlation contract

Additive decimal correlation changes are applied strictly without silent clipping. Surface base correlations and structured-credit model correlations are separate targets with distinct valid domains (`[0.0, 1.0]` for base correlations; `[0.0, 0.99]` for flat/sectored model correlations and `[-0.99, 0.99]` for nonzero matrix off-diagonal bumps, with zero-delta validation leaving valid structures unchanged). A change of `0.01` is one correlation percentage point; the scenario spec allows finite changes in `[-2, 2]`.

### Base-correlation algorithm

`BaseCorrParallelPts` passes no detachment filter; `BaseCorrBucketPts` converts each integer `detachment_bp` via `TrancheStrike::from_bp` to percentage of pool notional (`700 bp -> 7.0`), matching core `BaseCorrelationCurve`'s `[0, 100]` detachment coordinate and tranche pricing queries. Core `BaseCorrelationCurve::apply_bucket_bump` rejects unknown detachments, duplicate detachments, non-finite deltas, and resulting correlations outside `[0, 1]`, and `MarketContext` rebinds dependent credit indices atomically. Empty filters select no knots (no-op). Missing surfaces fail with a not-found error rather than falling back to a price scalar.

### Instrument correlation algorithm

Scan the supplied top-level inventory and downcast to `StructuredCredit`; ignore other instruments and structures absent from `credit_model.correlation_structure`. Unlike generic price/spread shocks, this path does not descend into composites. Delegate to the model's structure bump:

- Flat asset correlation adds `delta` and rejects results outside `[0.0, 0.99]`.
- Sectored asset correlation adds the same parallel `delta` to both `intra_sector` and `inter_sector` (preserving their spread), rejects clamping, and enforces `0.0 <= inter_sector <= intra_sector <= 0.99`.
- Matrix asset correlation adds `delta` to every off-diagonal entry, retains diagonal and labels, rejects out-of-range entries, and validates positive semi-definiteness via `validate_correlation_matrix`.
- All asset correlation shocks reject non-finite `delta` and do not silently clamp.

`apply_asset_correlation_shock` is fallible, tracks matched instruments separately from changed indices, and skips updating or counting an instrument when `new_corr == *corr` (zero-delta skip). If no matching instruments exist, emit `CorrelationShockNoMatch`. Applied-shock reports retain requested points.

### Alternatives and evidence

Owning source: [adapters/basecorr.rs](../../../../finstack-quant/scenarios/src/adapters/basecorr.rs), [adapters/structured_credit.rs](../../../../finstack-quant/scenarios/src/adapters/structured_credit.rs). Inspected dependencies: [core base correlation](../../../../finstack-quant/core/src/market_data/term_structures/base_correlation.rs), [model correlation structure](../../../../finstack-quant/models/src/credit/pool/correlation.rs), [tranche query](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/expected_loss.rs). [Core methodology](../core-market/base-correlation.md) states the percentage coordinate. Inspected [bucket fixture](../../../../finstack-quant/scenarios/tests/shocks/bucket_filtering_test.rs) verifies the percentage coordinate; inspected [engine tests](../../../../finstack-quant/scenarios/src/engine/tests.rs) assert strict bounds, PSD rejection, zero-delta skip, and report units.

Loss-space/no-arbitrage recalibration and nearest-correlation projection are alternatives, not behavior implemented by these adapters.

## Relationship to the accepted base-correlation boundary

[CORE-MARKET-18](../core-market/base-correlation.md#accepted-decision-exact-base-correlation-sources-and-unclipped-native-shocks)
owns the exact detachment coordinate, source domain and shape diagnostics.
[CREDIT-08](../models-and-valuations-credit/08-prepayment-and-pool-correlation.md#accepted-decision-for-checked-prepayment-and-pool-correlation)
owns portfolio-model dependence and paired-factor admission.

## Follow-up tracking

Implementation reconciliation and validation work are tracked in the
[scope follow-ups](../FOLLOW_UPS.md#scenarios).
