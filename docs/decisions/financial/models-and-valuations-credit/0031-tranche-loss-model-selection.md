# ADR 0031: Synthetic tranche loss and copula selection

**Decision status:** Accepted 2026-11-17 as the synthetic tranche model-selection overview. The linked detailed decisions govern valuation, calibration, and risk.

**Implementation status:** The instrument requires an explicit copula or a
fitted Student-t reference. The registered pricer and instrument resolve it from
the same contract. Standalone construction names the Gaussian law or accepts a
validated specification. The dated projection uses literal correlations.

**Validation status:** The scoped native checks exercised literal correlation,
daily settlement, work exhaustion and confirmed balances. Remaining
performance, source and host qualification is tracked in CREDIT-17 and
CREDIT-18.

**Audit date:** 2026-11-05

**Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`

## Accepted decision

1. Explicitly choose a homogeneous or named finite pool and an admitted copula of Gaussian, Student-t, random factor loading, or shared two-factor Gaussian. Apply the same election across direct, registered, and prepared pricing. [Finite-pool losses](17-tranche-loss-distribution.md#accepted-decision-for-checked-finite-pool-tranche-losses) · [Copula laws](09-copula-kernels.md#accepted-decision-for-checked-copula-laws-and-latent-factors).
2. Bind the base-correlation source to the exact pool and version, hazard and recovery basis, copula and parameters, market origin, and contractual maturity. Keep the base-correlation bootstrap and single-tranche Student-t fit within their accepted scopes. [Base-correlation calibration](../calibration-targets/15-base-correlation.md#accepted-decision-for-identified-base-correlation-bootstrap-and-atomic-publication) · [Student-t calibration](../calibration-targets/16-student-t.md#accepted-decision-for-identified-single-tranche-student-t-calibration).
3. Reuse the checked loss and recovery state for cashflows and expected loss. Keep the selected copula in risk repricing. Infeasible or numerically unresolved losses fail qualification, including at interim dates. [Tranche cashflows and settlement](18-tranche-projection.md#accepted-decision-for-checked-tranche-cashflows-and-settlement) · [Tranche risk](19-tranche-risk.md#accepted-decision-for-checked-tranche-risk-and-default-scenarios).

## Observed choice and rationale

[TrancheCopula](../../../../finstack-quant/valuations/credit/src/cds_tranche/basis.rs)
requires either an explicit law or a fitted Student-t identifier. The fitted
route checks index, series, version, strikes, maturity and discount source
before selecting degrees of freedom and correlation. The valuation
date must reach the fitted market origin.
The [market lookup](../../../../finstack-quant/core/src/market_data/context/getters.rs)
requires a curve election for the exact series, version and maturity.
The pricing engine then checks the selection date and fingerprint of
the entire copula specification. Numeric inputs use explicit elections
with empty quote lists. A fitted source retains its calibration close and
quote identities. The original hazard roles and recoveries belong to
the enclosing index. A new calibration binds its own target ID before
trying any candidate knots.

## Observed scope and selection

[The instrument](../../../../finstack-quant/valuations/credit/src/cds_tranche/types.rs)
uses `CdsTranchePricer::for_tranche` for PV, raw PV and cashflow export.
The [registered route](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/registry.rs)
uses the same resolution. Standalone callers can explicitly create a
Gaussian pricer with `gaussian()`, or select `with_copula` or
`with_fixed_correlation`. A prepared snapshot retains the selected law.
The instrument model key alone cannot determine this selection.

Marginals run from valuation close on each active hazard source's clock.
The pool selection determines whether to use a homogeneous count or named
exposures. The detailed owner records below document the daily settlement
election, conditional distributions, work budgets and residual quote.

## Methodology ownership

| Choice or algorithm | Detailed owner |
| --- | --- |
| Conditional distributions, factor representations and generic quadrature | [Copula kernels](09-copula-kernels.md) |
| Finite-pool dispatch, realized-state erosion, correlation endpoints, resource and accuracy controls | [Tranche loss distribution](17-tranche-loss-distribution.md) |
| Premium and protection timing, realized settlement and the native valuation trace | [Accepted tranche projection](18-tranche-projection.md#accepted-decision-for-checked-tranche-cashflows-and-settlement) |
| Quote and payoff risk, selected-model propagation and named default scenarios | [Accepted tranche risk](19-tranche-risk.md#accepted-decision-for-checked-tranche-risk-and-default-scenarios) |
| Stored correlation interpolation, shocks and shape diagnostics | [Base-correlation representation](../core-market/base-correlation.md) |
| Fixed-maturity correlation fitting and single-tranche tail-parameter fitting | [Accepted base-correlation calibration](../calibration-targets/15-base-correlation.md#accepted-decision-for-identified-base-correlation-bootstrap-and-atomic-publication) and [Accepted Student-t calibration](../calibration-targets/16-student-t.md#accepted-decision-for-identified-single-tranche-student-t-calibration) |

The owners retain formulas, units, numerical settings, failure branches and
evidence. Generic copula integration and its tranche-specific integration
override are distinct methods; neither record's settings supersede the other's.
The calibration owners define admitted fit objectives, source identity, and publication.

## Alternatives and tradeoffs

Student-t adds tail dependence; random loadings and multiple factors add latent
structure and integration cost. Their existence does not establish intended
instrument uses or sufficient calibration inputs. A large homogeneous pool
approximation would reduce finite-name cost but discard concentration; Monte
Carlo could support other joint dynamics but introduce sampling error. Neither
is an automatic fallback at this engine's resource or integration limits. Grid
convolution has discretization error avoided by sufficiently small exact pools.

## Limitations and evidence

Loss and senior writedown must stay nonnegative, nondecreasing and jointly
within tranche capacity on every requested close. Violations fail valuation.
Agreement at sampled barriers or one set of strikes does not qualify every
base-correlation surface. A standalone law is an explicit caller election.
Coverage of fit lineage and all host routes requires separate verification.

The [loss reference evidence](17-tranche-loss-distribution.md#evidence)
retains its independent-generator descriptions and unqualified provenance/domain
limits under [ADR 0014](../../project/0014-financial-reference-evidence.md).
