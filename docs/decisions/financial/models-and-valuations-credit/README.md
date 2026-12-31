# Credit models and credit valuation methodologies

The 21 detailed decisions are accepted. The [source inventory](coverage.json)
covers the credit, correlation and liquidity modules of the models crate
and the credit valuation crate. It separates the original audit of
2026-11-05 at `7e82fd03ad98346727769e88dd5ac5d84b56e9fc` from the
2026-12-30 working-tree inventory. The recorded hashes identify the files
reviewed, including uncommitted changes against the inventory base revision.

| Rust source root | Files |
| --- | ---: |
| [Credit models](../../../../finstack-quant/models/src/credit) | 67 |
| [Correlation](../../../../finstack-quant/models/src/correlation) | 13 |
| [Liquidity](../../../../finstack-quant/models/src/liquidity) | 9 |
| [Credit valuations](../../../../finstack-quant/valuations/credit/src) | 83 |
| **Total** | **172** |

The inventory assigns each path once. The 132 algorithm files include
financial validation, dispatch and reporting that affect results. The
remaining files comprise 27 support modules and 13 dedicated test files.
A file can support several decisions. Inline tests stay with the production
owner. Product consumers, host adapters and shared numerical, calendar and
calibration code appear in the linked records outside these counts.

## Governing and overview ADRs

| Accepted ADR | Scope |
| --- | --- |
| [0030](0030-cds-survival-and-integration.md) | Single-name CDS engine selection and survival integration under CREDIT-12 |
| [0031](0031-tranche-loss-model-selection.md) | Finite-pool and copula selection, source identity and shared tranche loss state |

## Inventory

Each record separates the financial decision from its implementation and
evidence. The table describes the current scope. Observations tied to the
November audit in individual records describe that revision.

| Decision | Implemented behavior | Evidence and remaining limits |
| --- | --- | --- |
| [01 · Financial distress](01-financial-distress-scores.md) | Six historical specifications. Altman returns a zone. Ohlson and Zmijewski return native probabilities. | Formula, indicator and statement-basis controls. No automatic grade or current empirical default calibration. |
| [02 · PD and ratings](02-pd-scales-and-rating-data.md) | Gaussian cycle transformations, equal-year cohort means, complete probability bands and explicit rating snapshots. | Boundary and lookup cases. Applicability depends on the chosen snapshot and population coverage. |
| [03 · Rating migration](03-rating-migration.md) | Ordered states, explicit default role, generator recovery with separate correction and projection limits, seeded jump simulation. | Matrix and path controls. An admitted fit does not establish a unique generator or empirical accuracy. |
| [04 · Structural default](04-structural-default.md) | Explicit asset dynamics, payout and barrier. Terminal equity and PD fits report residuals. Survival export and the bracketed CDS proxy use a declared basis. | Probability, equity and spread references. A proxy spread has no contractual CDS schedule. Jump truncation and asset replay need dedicated numerical and host checks. |
| [05 · Hazard and PIK](05-hazard-and-toggle.md) | Leverage maps, local market hazard, CIR conversion, threshold and logistic rules, paired equity comparison on explicit actions. | Origin, tie and monitoring cases. The election concerns one coupon. |
| [06 · LGD, EAD and recovery](06-recovery-and-lgd.md) | Dilution, exposure conversion, discounted workout, downturn and beta assumptions, and recovery by legal entity. | Named illustrative scenarios and allocation controls. No regulatory or empirical calibration claim. |
| [07 · Pool defaults](07-pool-defaults.md) | Explicit model-month offsets, original asset and draw identities, local hazard dates, signed shocks and controlled lognormal intensity integration. | Dated intensity and original draw-address checks cover the specified model months and assets. |
| [08 · Prepayment](08-prepayment-and-pool-correlation.md) | Signed CPR shocks, refinancing, burnout, known-state expectations and original-month draws. Pool default and prepayment share a factor. Matrix tolerances are explicit. | Regime transitions, original-balance targets, signed shocks and PSD tolerance checks cover the stated pool models. |
| [09 · Copulas](09-copula-kernels.md) | Prepared conditional laws, fixed quadrature with a callback budget and labelled draws using the complete latent vector. | Latent ordering, conditional probabilities, random loading and quadrature controls. Agreement depends on the selected law. |
| [10 · Portfolio loss](10-portfolio-loss-and-correlated-recovery.md) | Indexed simulation, explicit severity selection, checked recovery parameters and stored samples with empirical loss tails. | Independent tail and recovery cases include scaled default comparisons and signed systemic recovery. Empirical severity calibration is separate. |
| [11 · Liquidity](11-liquidity.md) | Aligned price and volume histories, Roll, Amihud and Kyle estimates, execution costs, spread stress and liquidation capacity. | Unit, rounding and capacity cases. Market impact and spread inputs require separate calibration. |
| [12 · CDS legs](12-cds-legs.md) | Local survival, accrued premium, default cells and explicit clean and dirty quote conventions. | Dated schedules and named contract regimes remain distinct. External ISDA reconciliation is separate. |
| [13 · CDS and index risk](13-cds-and-index-risk.md) | Quote replay, recovery shocks, economic default jumps, coupon PV01 and covered expected loss. | Live SIMM requests lack qualified issuer, seniority, currency and vertex bindings and are rejected. |
| [14 · Index valuation](14-index-valuation.md) | Original weights and notionals, surviving factor, dated payments and a settlement record at every valuation close. | Confirmed event amounts and remaining contractual cash depend on the supplied ledger. |
| [15 · CDS options](15-cds-option-quadrature.md) | Dated or CDX spread conversion, fixed strike cash, confirmed outcomes and depleted-index exercise. | Forward and lifecycle examples. External quote and vendor reconciliation remain separate. |
| [16 · Option risk and inversion](16-cds-option-risk-and-inversion.md) | Matched hedge ratios or CDX cash delta, parallel spread curvature, rate and recovery replay, and implied volatility repriced against a currency premium. | The cash tolerance controls inversion. Native finite differences carry numerical allowances, flag unresolved signs and reject an unresolved hedge span. Upstream calibration errors are outside these allowances. |
| [17 · Tranche losses](17-tranche-loss-distribution.md) | Finite conditional loss laws, literal correlation inputs and interim loss, recovery and outstanding-balance checks. | Checks include finite pools, extreme probabilities, factor and state limits, and nonnegative erosion at each close. |
| [18 · Tranche projection](18-tranche-projection.md) | Daily opening balances, contractual premium slices, independent settlement terms and confirmed claims. Eligible accrued cash survives exhaustion or maturity. | Independent daily cash examples cover clean and dirty quotes, delayed protection and confirmed settlements. A valid final loss alone cannot qualify an interim path. |
| [19 · Tranche risk](19-tranche-risk.md) | Residual par spread excludes booked upfront. Native risk stencils propagate signed allowances. Live dependencies, direct correlation buckets, recovery replay and named jumps follow the selected law. | The native stencils distinguish numerical allowances from quoted risk. Custom pricers cannot claim the native certificate. |
| [20 · Liability management](20-liability-management.md) | Holder comparisons with an explicit hurdle, typed issuer transactions, signed discount and leverage arithmetic. | Worked arithmetic and filing examples. A transfer fraction alone cannot measure holder impairment. |
| [21 · Post-exercise recovery](21-lme-recovery.md) | Drop-down, uptier, new-debt and double-dip steps applied to legal entities. | Hand-worked amounts. No public transaction replay or opinion on legal capacity and litigation. |

## Source and evidence boundary

The records identify independent examples, regression cases and their
limits. Source coverage and host agreement alone cannot establish model
accuracy, empirical suitability or contractual equivalence. The
[reference catalogue](../../../REFERENCES.md) identifies the cited editions
and data sources.
