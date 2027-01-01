# Factor algorithm methodology inventory

**Decision status:** All 19 records, FACTOR-001 through FACTOR-019, were accepted on 2026-11-17.

**Implementation inventory on 2027-01-01.** The original audit covered 39 Rust source paths at `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. The December inventory covered 45 after the hierarchy split and additions for factor IDs and schema generation. The [current ledger](coverage.json) maps all 54 Rust source paths to decisions, including 38 algorithm files, 12 supporting files and four dedicated test files. Its source revision and date identify the original audit. The hashes identify the files in this revision.

**Validation status:** The 343 tests at the November 2026 review exercised the earlier behavior. See the [2027-01-01 qualification results and limits](verification.md#verification-and-limits).

**Audit date:** 2026-11-05. [Exact source/hash ledger](coverage.json).

## Scope and boundaries

This scope covers all `finstack-quant/factor/src/**/*.rs`: multi-asset factor contracts and matching, covariance/sensitivity storage, factor and position risk allocation, historical/stress/budget reporting, credit hierarchy calibration, snapshot decomposition, horizon scaling, and artifact/schema boundaries. The inventory distinguishes algorithm owners from support code and dedicated test files. Inline tests remain with the production owner.

Portfolio dependency extraction, market bumping, repricing, FX translation, issuer residual construction and factor stress application belong to the portfolio scopes. The factor crate delegates centered slopes to core `SimpleLinearFit` and uses the shared matrix, projection, shrinkage and normal kernels. Factor outputs do not automatically establish common currency, factor coordinates, covariance horizon or fully captured risk.

The public credit calibrator rejects missing panel observations. Private differencing code can represent missing observations. Public estimation uses complete aligned changes. The generic credit series is caller supplied; no PCA is computed by this crate despite the `pc` terminology. Accepted [ADR 0047](../../architecture/0047-credit-factor-wire-and-validation-contract.md) settles the required typed `schema` marker and its rejection during deserialization, the closed root and explicitly open diagnostics, and current-state semantic-validation boundaries. The typed loader also validates the model at restoration. The [verification inventory](verification.md) traces each follow-up to its implementation and controls.

## Current implementation

Each record retains the original audit separately from current evidence. The [study](sovereign-study.md) documents the sample, holdouts, independent comparisons and limits of statistical inference.

| Decision | Implemented selection | Independent or boundary control |
| --- | --- | --- |
| [FACTOR-001](factor-configuration.md) | Ordered basis, explicit typed bump magnitudes, risk measure and coverage policy | Restoration, unknown overrides, absolute vol points versus relative percent |
| [FACTOR-002](matrix-invariants.md) | Checked IDs, dimensions, finite writes and covariance access | Unknown IDs, mixed-scale PSD, zero variance versus zero correlation |
| [FACTOR-003](dependency-matching.md) | Ordered rules, deepest eligible node, first nonempty cascade | Wildcard overlap, authored ties, bounds and selected path |
| [FACTOR-004](credit-matching.md) | Exact calibrated issuer rows and elected proxies | Signed, zero and folded loadings, canonical IDs and incomplete coverage |
| [FACTOR-005](factor-risk.md) | Scaled covariance allocation and signed normal tails | Hedges, cancellation, finite differences and extreme scales |
| [FACTOR-006](residual-risk.md) | One shared-basis overlay of netted independent residuals | Signed source closure, zero rows and atomic repeat rejection |
| [FACTOR-007](position-normal-risk.md) | Normal position Euler allocation and fixed-weight removal | Rank-one hedge, tiny risk, normal quantile and density |
| [FACTOR-008](position-historical-risk.md) | Empirical boundary and exact fractional tail mass | Tied ES, raw gains, tiny signed allocations and minimum support |
| [FACTOR-009](tail-stress.md) | Shared historical tail, ID ordering and original indices | Fractional weights, permutations and unavailable gain shares |
| [FACTOR-010](risk-budgets-and-reports.md) | Exact decimal targets on signed VaR and one checked report | Hedge credit, zero targets, equality and excess overflow |
| [FACTOR-011](credit-panel.md) | Complete dated panel and common cut, time-local DTS | Daily exchange holidays, monthly and quarterly grids, final anchor |
| [FACTOR-012](credit-buckets.md) | Independent folds at each declared level | BucketOnly members and active children under folded parents |
| [FACTOR-013](credit-beta-peel.md) | Centered slopes and inclusive application of leave-one-out fits | Degenerate fits, elected proxies, signed R² and held-out residuals |
| [FACTOR-014](credit-variance.md) | Sample or zero-mean normalized EWMA on bp changes | Annualization, unavailable history and near-one decay |
| [FACTOR-015](credit-residual-volatility.md) | Override, qualified history, peer pool or elected global substitution | Structural erasure, measured zero, peer concentration and error |
| [FACTOR-016](credit-covariance.md) | Complete-panel covariance with bounded conditional repair | Repair distances, conditioning, shrinkage and held-out covariance error |
| [FACTOR-017](credit-snapshots.md) | Frozen-model level and period decomposition | Population changes, proxy admission, DTS and checked table projection |
| [FACTOR-018](credit-horizons.md) | One year fraction applied to annual systematic and residual variance | Zero and fractional horizons, extreme scales and portfolio handoff |
| [FACTOR-019](credit-artifacts.md) | Checked model, replayable provenance and schema boundary | Edited state and shared artifact replay against NumPy |

[Central methodology index](../README.md) · [Factor follow-ups](../FOLLOW_UPS.md#factor-models) · [Cross-domain coordination](../../FOLLOW_UPS.md#financial-methodology-audit) · [Reference catalogue](../../../REFERENCES.md)
