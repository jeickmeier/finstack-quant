# Structured credit structuring and trading desk roadmap

30 December 2026 · **Proposed** · Implementation and qualification open ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md)

| Section | Specification and implementation plan | Owning crates | First deliverable |
| --- | --- | --- | --- |
| Immediate (`S0`) | [Economic and indenture fixes](STRUCTURED-CREDIT-DESK-2026-12-30-IMMEDIATE-FIXES.md) | `valuations/structured-credit` | Facility draws limited to the borrowing base and commitment |
| Priority 1 (`S1`) | [Composable 80/20 waterfalls and tranche primitives](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY1-CUSTOM-WATERFALLS.md) | `valuations/structured-credit`, `core`, `covenants` | Template-plus-patch waterfall builder and conditional tiers |
| Priority 2 (`S2`) | [Private structures: NAV, warehouses, whole loans and SRT](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY2-PRIVATE-STRUCTURES.md) | `valuations/structured-credit`, `valuations`, `margin`, `scenarios` | `FundCollateralAsset` with LTV sweep ladder and PIK toggle |
| Priority 3 (`S3`) | [Asset-class depth, multi-currency and deal hedges](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY3-ASSET-CLASS-DEPTH.md) | `valuations/structured-credit`, `valuations`, `valuations/rates` | `DealHedge` wrapping `CapFloor` and `XccySwap` |
| Priority 4 (`S4`) | [Desk workflows: sizing, yield matrix and look-through risk](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY4-DESK-WORKFLOWS.md) | `valuations/structured-credit`, `portfolio` | Parallel single-pass multi-tranche yield matrix and spread-to-price quoting |

All new names, defaults, tolerances and policies below are proposals. Existing
[financial decisions](../../decisions/financial/README.md) retain their status
until updated through review. Approval, implementation and independent
qualification are separate milestones; track delivery outside these dated
plans.

## Relationship to existing roadmaps and accepted records

These five specifications complement — and do not duplicate — the
[Practitioner and credit roadmap](PRACTITIONER-CREDIT-2026-12-30.md)
(specifically
[Group 4](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md)). Shared
extension points align as follows:

| Existing slice / record | Companion slice here | Relationship |
| --- | --- | --- |
| `G4.1` `risk_weighted_diversity` (log-HHI) | `S0.3` `effective_obligor_count`, `S3.2` `industry_diversity_score` | Separates balance-weighted effective obligor count and caller-configured industry-grouped diversity from PD-weighted log-HHI |
| `G4.2` `tranche_rating_scenario_grid` (EL vs. TL) | `S4.2` `deal_scenario_matrix` | Pairs rating-test EL/TL grids with a parallel multi-tranche trading yield matrix (DM, Z/I/G-spread, payment window, first breach, equity IRR) |
| `G4.3` `synthesize_stress_pool` (LP worst-case pool) | `S3.2` live CQTs, `S4.1` `size_capital_structure` | Reuses stress pools as sizing inputs alongside live reinvestment collateral-quality enforcement |
| `G4.4` `cre_underwriting_summary` & `G4.5` `cmbs_proceeds_sizing` | `S3.3` `PropertyBalloonModel`, A/B notes, rake bonds, defeasance | Pairs static underwriting/proceeds sizing with dynamic NOI/cap-rate balloon refi failure and ARA/ASER inside CMBS simulation |
| [VALUATIONS-STRUCTURED-CREDIT-02](../../decisions/financial/valuations-structured-credit/02-pool-normalization-and-statistics.md) (#5, #6) | `S0.3`, `S1.5` | Reconciles effective obligor labeling, identified-par fraction and genuine pari-passu loss bands |
| [VALUATIONS-STRUCTURED-CREDIT-12](../../decisions/financial/valuations-structured-credit/12-coverage-and-cures.md) (#3) | `S0.2` | Reconciles lowest-market-value Excess-CCC allocation and single-lowest carrying value without double-haircutting |
| [VALUATIONS-STRUCTURED-CREDIT-19](../../decisions/financial/valuations-structured-credit/19-borrowing-base-facility.md) (#1, #4, #6) | `S0.0`, `S0.1` | Reconciles draw capacity, zero-drawn commitments, a drawn balance at or above the collateral, removal of the 1.0 draw threshold, and intra-period commitment fees inside the waterfall. `S2.2` needs a decision that amends items #1–#3 before it starts. |
| [SHAPLEY-2026-12-30-CHANGES.md](SHAPLEY-2026-12-30-CHANGES.md) (`C7`) | `S0`–`S4` | Downstream consumer: `C7` (stochastic/structured-credit Shapley attribution in `pricing_methods.rs` with CRN) runs only after the relevant engines qualify |

## Strict non-proprietary methodology policy

Per
[credit scorecards ADR 14](../../decisions/financial/statements-analytics-valuation/14-credit-scorecards.md)
and [`rating_scales.rs`](../../../finstack-quant/core/src/rating_scales.rs),
Finstack ships **zero** proprietary rating-agency grids, thresholds, diversity
lookup tables, rating multipliers, idealized default/loss tables, LTV
schedules or methodology prose. Every agency-style table (including the
industry diversity table and CQT schedules in `S3.2`, and external
ratings lookup tables in `S2.5`) is strictly **caller-configured** and
validated at construction and deserialization. Worked reference pins use
clearly labeled synthetic illustrative tables prepared outside test execution.
Basel securitization capital formulas (`SEC-IRBA`, `SEC-SA`, `SEC-ERBA`) in
`S2.5` follow public BCBS CRE40–CRE44 standards.

## Architectural boundaries and existing launchpads

Follow the [crate map](../../../ARCHITECTURE.md) and its dependency direction.
In particular, `valuations/structured-credit` depends on `valuations/core`,
`valuations/fixed-income`, `valuations/rates`, `core`, `cashflows`, `models`
and `valuations/macros` — it **must not** depend on `valuations/equity` or
`valuations/credit`:

- **Rates hedges directly in `valuations/structured-credit`:** `CapFloor`
  ([`cap_floor/types.rs`](../../../finstack-quant/valuations/rates/src/cap_floor/types.rs)),
  `XccySwap`
  ([`xccy_swap/types.rs`](../../../finstack-quant/valuations/rates/src/xccy_swap/types.rs))
  and `InterestRateSwap`
  ([`irs/types.rs`](../../../finstack-quant/valuations/rates/src/irs/types.rs))
  are already reachable dependencies.
- **Expression and covenant reuse:** `core::expr`
  ([`expr/mod.rs`](../../../finstack-quant/core/src/expr/mod.rs)) is already a
  dependency of `valuations/structured-credit`; `covenants`
  ([`covenants/src/lib.rs`](../../../finstack-quant/covenants/src/lib.rs))
  depends only on `core`, so `valuations/structured-credit` can depend on it
  without creating a cycle.
- **Cross-family adapters in `valuations` umbrella:** Bridges from
  `PrivateMarketsFund`
  ([`private_markets_fund/types.rs`](../../../finstack-quant/valuations/equity/src/private_markets_fund/types.rs))
  to `FundCollateralAsset` (`S2.1`) and from `RealEstateAsset`
  ([`real_estate/types.rs`](../../../finstack-quant/valuations/equity/src/real_estate/types.rs))
  to `PropertyBalloonModel` (`S3.3`) belong in the `valuations` umbrella crate,
  mirroring `sculpt_term_loan_from_real_estate` in
  [`levered.rs`](../../../finstack-quant/valuations/src/instruments/levered_real_estate/levered.rs).
- **Synthetic credit & regulatory capital:** Bespoke SRT/CRT cashflow deals
  live in `valuations/structured-credit` alongside `CdsTranche`
  ([`cds_tranche/types.rs`](../../../finstack-quant/valuations/credit/src/cds_tranche/types.rs))
  for standardized index tranches. Basel `SEC-IRBA`/`SEC-SA`/`SEC-ERBA` live in
  `margin/src/regulatory/securitization/` alongside `frtb/` and `sa_ccr/`
  ([`regulatory/mod.rs`](../../../finstack-quant/margin/src/regulatory/mod.rs)).
- **Scenarios and book-level risk:** `AssetBackedFacility` and NAV shocks
  extend
  [`scenarios/src/adapters/structured_credit.rs`](../../../finstack-quant/scenarios/src/adapters/structured_credit.rs).
  Shared-deal caching and cross-book look-through JTD live in `portfolio`
  ([`portfolio/src/lib.rs`](../../../finstack-quant/portfolio/src/lib.rs)).

Existing structured-credit launchpads:

- Deal, tranches, pool and waterfall specs:
  [`structured_credit_impl.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/structured_credit_impl.rs),
  [`tranches.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/tranches.rs),
  [`tranche_view.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/tranche_view.rs),
  [`asset.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/asset.rs),
  [`asset_pool.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/asset_pool.rs),
  [`config.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/config.rs),
  [`analytics.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/analytics.rs),
  [`borrowing_base.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/borrowing_base.rs),
  [`cmbs.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/cmbs.rs),
  [`hedges.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/hedges.rs),
  [`call.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/call.rs),
  [`waterfall/spec.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/waterfall/spec.rs),
  [`waterfall/rules.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/waterfall/rules.rs),
  [`waterfall/coverage.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/waterfall/coverage.rs),
  [`waterfall/builder.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/waterfall/builder.rs).
- Simulation, coverage and metrics:
  [`execute.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/waterfall/execute.rs),
  [`evaluator.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/coverage/evaluator.rs),
  [`conservation.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/simulation_engine/conservation.rs),
  [`step.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/simulation_engine/simulate_period/step.rs),
  [`period_waterfall.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/simulation_engine/simulate_period/period_waterfall.rs),
  [`summary.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/summary.rs),
  [`scenario.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/scenario.rs),
  [`oas.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/risk/oas.rs),
  [`breakeven_cdr.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/risk/breakeven_cdr.rs),
  [`spreads.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/risk/spreads.rs),
  [`register.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/register.rs).
- Warehouse facilities:
  [`asset_backed_facility/types.rs`](../../../finstack-quant/valuations/structured-credit/src/asset_backed_facility/types.rs),
  [`asset_backed_facility/pricing.rs`](../../../finstack-quant/valuations/structured-credit/src/asset_backed_facility/pricing.rs).

## Review order

Review one methodology choice at a time and record accepted choices in the
owning financial ADR before implementing each slice.

1. **Immediate reconciliations (`S0`).** Confirm what happens to a draw above
   capacity, commitment-fee payer default and intra-period accrual split, CCC
   missing-price handling and single-lowest carrying value, and
   `effective_obligor_count` semantics. Confirm how the residual is represented
   when a facility is drawn at or above its collateral.
2. **Custom waterfall and tranche semantics (`S1`).** Confirm patch ordering,
   expression namespace bounds, stepped diversion targets, named account
   conservation rules, notional-IO loss-stack exclusion, pari-passu allocation
   and split-interest IC reconciliation.
3. **Private structures and regulatory capital (`S2`).** Decide first whether
   to amend record 19 items #1–#3 for `S2.2`. Confirm NAV pacing
   conventions, LTV sweep and margin-call cure ordering, warehouse A/B and
   MTM/VAE exclusion priority, whole-loan behavioral and forward-flow vintage
   clocks, bespoke SRT SES rules, and versioned Basel eligibility, seniority and risk-weight floors.
4. **Multi-currency, hedges and asset-class depth (`S3`).** Make a new
   decision on buying after the reinvestment window. Confirm the caller-table
   industry diversity, `DealHedge`
   upfront/periodic settlement priority, FX haircut policies, CQT
   maintain-or-improve checks, endogenous OAS call rules, CMBS A/B/rake
   allocation and YSOA discount conventions.
5. **Sizing, trading matrix and book look-through (`S4`).** Confirm sizing
   optimizer tie-breaking, deterministic Rayon reduction, I/G-spread benchmark
   interpolation, non-monotone breakeven reporting, shared-deal cache keying
   and trustee-snapshot reconciliation tolerances.
6. **Cross-language wire contracts and parity.** Approve exact Rust / Python /
   WASM triplets, single-struct parameter shapes, JSON schemas, table columns
   and [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml)
   entries before freezing public exports.

## Shared cross-cutting contracts

- **Units and signs.** Rates, spreads (unless `*_bp`), yields, WACC, IRRs,
  PDs, LGDs, haircuts and loss severities are decimals (`0.05` = 5%). `*_bp`
  fields are basis points (`150.0` = 150 bp); `*_pct` fields are percent points
  (`20.0` = 20%). Monetary values use exact `Money` under the
  [money policy](../../decisions/financial/core-conventions/012-money-decimal-precision.md).
  Currencies are always explicit.
- **Missing data.** Absent or undefined observations stay unavailable with an
  explicit reason or trigger a validation error where required by contract.
  Never silently substitute zero, `100%`, or `NaN` for missing prices, ratings
  or grouping keys.
- **Caller-supplied methodology tables.** Every diversity lookup, CQT limit
  schedule, LTV matrix, advance-rate matrix and external-rating RW table is
  strictly validated at construction and deserialization with zero embedded
  proprietary fallbacks.
- **Determinism (`parallel ≡ serial`).** All native Rayon parallel paths
  (`#[cfg(not(target_arch = "wasm32"))]`) use per-cell or per-path
  `PhiloxRng::substream` keys and deterministic index-ordered reductions so
  native parallel, native serial and `wasm32` outputs match bit-for-bit.
- **Naming and parameter shape.** Rust `snake_case`, identical Python
  `snake_case` and WASM `camelCase` triplets. Entry points with more than six
  inputs take one params struct (`too_many_arguments` limit is 7). All inbound
  wire structs carry `#[serde(deny_unknown_fields)]` and
  `schemars::JsonSchema` per [`SERDE_STABILITY.md`](../../SERDE_STABILITY.md).
- **Typed results and tabular exits.** Computation entry points return typed
  structs or handles, never raw JSON strings (except paired `_json` twins).
  Tabular outputs expose `to_table()` returning `TableEnvelope` in Rust and
  `to_arrow()`, `to_pandas()`, `to_polars()` and `to_pyarrow()` in Python.
  WASM uses `crate::utils::to_js_value`, never raw
  `serde_wasm_bindgen::to_value`.
- **No backward-compatibility layers.** Remove obsolete paths, fields and
  compatibility shims in place when replacing contracts before release.

## Delivery sequence

> **Wave sequencing** ([master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md)):
> S0 runs in Wave 0 under Gate 1, with S0.0 first. Wave 3 delivers S4.2, then
> S1, and S2.5 separately under its own regulatory review. Wave 4 delivers
> S2.1–S2.4, S3, S4.1 and S4.3–S4.5. S4.2 precedes PC-G4.2, S3.2, S4.1 and S4.3.
> S2.2 and S3.2 also need the decisions named in their plans. Before extending
> an area, reconcile its accepted records with the code. Serialize waterfall
> edits. Each slice requires its own accepted methodology and wire review.

| Slice | Scope | Depends on | Owning crate(s) | Release evidence |
| --- | --- | --- | --- | --- |
| `S0.0` | Facility draws and re-advances share one capacity limit | Review gate 1 (over-capacity draw) | `valuations/structured-credit` | `85` shared-capacity and `70` commitment pins |
| `S0.1` | ABF commitment fee inside waterfall, intra-period split, draws on their own dates, `drawn == 0`, drawn at or above collateral, remove `1.0` threshold | `S0.0`, Review gate 1 | `valuations/structured-credit` | Waterfall fee deduction, 15d/15d split and drawn-above-collateral pins |
| `S0.2` | Excess-CCC lowest-MV ordering and single-lowest non-double-haircut OC rule | Review gate 1 | `valuations/structured-credit` | Record 12 `938.75` and discount-below-MV `933.75` pins |
| `S0.3` | `effective_obligor_count` labeling and identified-par fraction | Review gate 1 | `valuations/structured-credit` | Equal `4.000000`, unequal `3.571429` and partial `2.666667` pins |
| `S1.1` | `Waterfall::from_standard` and `WaterfallPatch` template-plus-patch builder | Review gate 2 | `valuations/structured-credit` | Patch-equals-manual waterfall identity check |
| `S1.2` | `WaterfallCondition`, `PaymentCalculation::Formula`, `DiversionLadder` | `S1.1` | `valuations/structured-credit`, `core` | 50% band sweep (`200k`/`200k`) pin |
| `S1.3` | `TriggerThreshold` time-varying schedules and permanent/curable memory | Review gate 2 | `valuations/structured-credit`, `covenants` | Month 18 breach / month 24 pass schedule pin |
| `S1.4` | `NamedAccountSpec` ledger and `FeeCapSpec` rollover / fee deferral | `S1.1` | `valuations/structured-credit` | Cash conservation and 80k/50k/30k cap rollover pin |
| `S1.5` | `TrancheKind::NotionalIo`, `pari_passu_group` and split-interest tiers | Review gate 2 | `valuations/structured-credit` | Class X `312,500` and pari-passu `15M`/`10M` pins |
| `S1.6` | `ArdSpec` step-up/hyper-amortization and `CoverageTestType::{Dscr, DebtYield}` | `S1.5`, `S1.2` | `valuations/structured-credit` | Post-ARD sweep and DSCR/DY trigger pins |
| `S2.1` | `FundCollateralAsset`, umbrella `PrivateMarketsFund` bridge, NAV LTV sweep, PIK toggle, NAV shocks | `S1.2`, `S1.4`, Review gate 3 | `valuations/structured-credit`, `valuations`, `scenarios` | 50% sweep (`21.578947%` LTV) and `7.5M` cure pin |
| `S2.2` | Multi-tranche ABF, attribute-matrix AR, MTM/VAE margin calls, ramp/takeout, scenarios wiring | Decision amending record 19 #1–#3, `S0.1`, `S1.2`, `S1.4` | `valuations/structured-credit`, `scenarios` | Lowest-AR `34.80M` vs. highest-AR `31.40M` BB pins |
| `S2.3` | Whole-loan `BorrowerProfile`, `ArmTerms`, stratification, compression, behavioral prepay, forward-flow, bid-tape pricing | Review gate 3 | `valuations/structured-credit` | Exact recon and `98.148148%` target-yield bid pin |
| `S2.4` | `SyntheticSecuritization` bespoke SRT/CRT deal (SES, pro-rata/seq triggers, CLN) | `S1.3`, Review gate 3 | `valuations/structured-credit` | Homogeneous limit matches `CdsTranche` loss pin |
| `S2.5` | Basel `SEC-IRBA`, `SEC-SA`, `SEC-ERBA` and `srt_capital_relief` | Review gate 3 (independent of `S0`–`S4`) | `margin` | `K_SSFA = 0.3489437058`, RW `436.179632%` pin |
| `S3.1` | `DealHedge` (`CapFloor`, `XccySwap`), multi-currency collateral and hedged foreign tranches | Review gate 4 | `valuations/structured-credit`, `valuations/rates` | Cap `187,500` payoff and FX-hedged OC pins |
| `S3.2` | CLO CQTs with caller-table `industry_diversity_score`, post-reinvest trading, `RefiResetSpec`, endogenous OAS call, long-dated rules, `InstrumentCollateral` metadata | `S0.2`, `S1.1`, `S1.3`, `S4.2`, Review gate 4 (optional `G4.3` input) | `valuations/structured-credit` | Industry diversity `3.0` and `2.700000`, CQT rejection, partial refi and endogenous call pins |
| `S3.3` | `PropertyBalloonModel`, umbrella `RealEstateAsset` bridge, `SplitLoanSpec`/rakes, `Defeasance` | Review gate 4 | `valuations/structured-credit`, `valuations` | `42.0M` max refi, `18.0M` shortfall, `5.0%` severity pin |
| `S3.4` | `YsoaSpec`, `ReserveTarget::TriggerStepped`, time-varying `CardPortfolioSpec` curves | `S1.2`, `S1.3`, Review gate 4 | `valuations/structured-credit` | YSOA `833.036668` / adjusted pool `9,166.963332` pin |
| `S4.1` | `size_capital_structure` top-down sizing and arbitrage optimizer | `S1.5`, `S4.2`, Review gate 5 | `valuations/structured-credit` | All constraints met on final sized deal |
| `S4.2` | Parallel single-pass `deal_scenario_matrix`, parallel `tranche_oas`, spread-to-price, I/G-spread | S0, Review gate 5 | `valuations/structured-credit` | `parallel ≡ serial` and `99.44963867` bullet pin |
| `S4.3` | Generalized `tranche_breakeven` (axes, target events, non-monotone guard) | `S4.2` | `valuations/structured-credit` | Curve-multiplier and interest-shortfall pins |
| `S4.4` | Shared-deal portfolio cache, cross-book look-through JTD, `BasisDv01` curve-pair shock | Review gate 5 | `portfolio`, `valuations/core`, `valuations/structured-credit` | Single-pass cache hit, collateral loss and independently pinned tranche and portfolio PV changes |
| `S4.5` | `TrusteeSnapshot` reconciliation and `AssetPool::from_table` / `to_table` Arrow tape I/O | Review gate 5 | `valuations/structured-credit` | Exact round-trip and factor/OC variance check |

## Common acceptance criteria for every public slice

1. Follow
   [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md),
   [ADR 0014](../../decisions/project/0014-financial-reference-evidence.md),
   [ADR 0048](../../decisions/project/0048-reference-provenance-and-version-pinning.md)
   and
   [ADR 0021](../../decisions/standards/0021-reproducibility-guarantees.md).
   Prepare fixed reference values independently outside test execution. Call
   real production code and assert unmodified outputs and errors against
   declared tolerances. Keep stochastic seeds reproducible across native and
   WASM targets.
2. Register every new wire type in the owning crate's schema registry, enforce
   strict JSON deserialization and replay checks, add Rustdoc `# Arguments`
   and [`REFERENCES.md`](../../REFERENCES.md) citations, and update PyO3
   wrappers, `.pyi` stub fragments, WASM exports, JS facades and
   [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml)
   in the same slice.
3. Run scoped checks during implementation:
   - `mise run rust-lint-crate -- <package>`
   - `mise run rust-test-crate -- <package>`
   - `mise run gen-write && mise run gen-check` after schema or binding edits
   - `mise run python-build`, focused `mise run python-test-file -- <target>`
     and `mise run python-lint`
   - `mise run wasm-test` and `mise run wasm-lint`
4. Run `mise run slice-gate` before committing each slice, and `mise run all`
   once at the end of an uncommitted batch. Record skipped checks and blockers
   separately from passed gates.
