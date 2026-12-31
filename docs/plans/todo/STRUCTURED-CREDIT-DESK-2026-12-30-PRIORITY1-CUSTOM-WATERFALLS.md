# Priority 1 (`S1`) · Composable 80/20 waterfalls and tranche primitives

30 December 2026 · **Proposed** · [Roadmap and shared contracts](STRUCTURED-CREDIT-DESK-2026-12-30.md)
· [Immediate (`S0`): Economic fixes](STRUCTURED-CREDIT-DESK-2026-12-30-IMMEDIATE-FIXES.md)
· [Priority 2: Private structures](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY2-PRIVATE-STRUCTURES.md)
· [Priority 3: Asset-class depth](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY3-ASSET-CLASS-DEPTH.md)
· [Priority 4: Desk workflows](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY4-DESK-WORKFLOWS.md)

## Objective

Make the "80% on-the-run, 20% bespoke" workflow fast and safe: start from a
validated standard template, apply explicit declarative diffs, express
conditional/stepped tiers and time-varying trigger curves without custom forks,
and lift the structural tranche limits blocking notional-only IO/Class X
strips, true pari-passu groups, split-interest claims, ARD step-ups and
trust-level DSCR/Debt Yield tests.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Template-plus-patch waterfall | `Waterfall::from_standard`, `WaterfallPatch` | `Waterfall.from_standard`, `WaterfallPatch` | `structured_credit.waterfallFromStandard` |
| Conditional tier & formula | `WaterfallCondition`, `PaymentCalculation::Formula` | `WaterfallCondition`, `PaymentCalculation.formula(...)` | `WaterfallCondition`, `kind: "formula"` |
| Stepped diversion ladder | `DiversionLadder`, `CoverageTestAction::{PayDownTranches, TrapToAccount}` | `DiversionLadder`, `CoverageTestAction` | `DiversionLadder`, `CoverageTestAction` |
| Time-varying triggers | `TriggerThreshold`, `TriggerPersistence` | `TriggerThreshold`, `TriggerPersistence` | `TriggerThreshold`, `TriggerPersistence` |
| Named cash accounts & fee caps | `NamedAccountSpec`, `FeeCapSpec` | `NamedAccountSpec`, `FeeCapSpec` | `NamedAccountSpec`, `FeeCapSpec` |
| Notional IO / pari-passu / split interest | `TrancheKind`, `Tranche::pari_passu_group`, `PaymentCalculation::{TrancheCurrentInterest, TrancheDeferredInterest, TrancheStepUpInterest}` | Matching snake_case constructors/fields | Matching camelCase / tagged unions |
| ARD & DSCR/DY coverage | `ArdSpec`, `CoverageTestType::{Dscr, DebtYield}` | `ArdSpec`, `CoverageTestType` | `ArdSpec`, `"dscr"` / `"debt_yield"` |

All names above are proposals. Inbound wire structs carry
`#[serde(deny_unknown_fields)]` and `schemars::JsonSchema`.

## S1.1 · Template-plus-patch waterfall builder

### Gap

In
[`structured_credit_impl.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/structured_credit_impl.rs),
attaching `StructuredCredit::waterfall` conflicts with `deal.fees` and forces
callers to hand-author every tier even when a deal differs from the standard
template by one bespoke clause.

### Specification

1. Add
   `Waterfall::from_standard(deal_type, tranches, fees, coverage_tests, principal_covers_senior_interest)`
   on
   [`waterfall/builder.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/waterfall/builder.rs)
   exposing the exact synthesized template used by `create_waterfall`.
2. Add fluent tier-editing methods (`insert_tier_before(anchor_id, tier)`,
   `insert_tier_after(anchor_id, tier)`, `replace_tier(id, tier)`,
   `remove_tier(id)`) that renumber priorities `1..=n` deterministically.
3. Add declarative `WaterfallPatch` (`InsertBefore`, `InsertAfter`, `Replace`,
   `Remove`) and `StructuredCredit::waterfall_patches: Vec<WaterfallPatch>`,
   applied in order onto the synthesized template inside `create_waterfall`
   **before** `WaterfallRules` resolution. Reject combining `waterfall` and
   non-empty `waterfall_patches`.
4. Reuse the full `validate_custom_waterfall` checks after patching: unknown
   anchor IDs, duplicate tier IDs and ambiguous interest claims all fail with
   `Error::Validation`.

## S1.2 · Conditional tiers, formulas and stepped diversion ladders

### Gap

[`WaterfallTier`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/waterfall/spec.rs)
executes unconditionally, and coverage-test tiers in
[`execute.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/waterfall/execute.rs)
can only divert with one flat `divert_pct` to `earliest_principal_tier` or
`Reinvest`.

### Specification

1. Reuse `finstack_quant_core::expr`
   ([`expr/mod.rs`](../../../finstack-quant/core/src/expr/mod.rs)) to define
   bounded, deterministic `WaterfallCondition` (boolean AST / expression) and
   `WaterfallFormula` evaluated against a frozen per-period
   `PeriodStateVariables` namespace:
   - Pool & timing: `seasoning_months`, `pool_factor`,
     `cumulative_loss_fraction`, `delinquency_rate`, `delinq_60p`,
     `delinq_90p`, `excess_spread_3m`, `wac`, `was_bp`, `warf`.
   - Ratios & tests: `oc_ratio::<tranche>`, `ic_ratio::<tranche>`,
     `bb_ratio::<tranche>`, `ltv`, `dscr`, `debt_yield`.
   - Balances: `account_balance::<name>`, `account_target::<name>`,
     `tranche_balance::<id>`.
2. Add `condition: Option<WaterfallCondition>` to `WaterfallTier` (a false
   condition skips the tier and records a zero allocation) and
   `PaymentCalculation::Formula { expr, rounding }` (validated for finite
   non-negative output; disallowed for debt tranche interest/principal claims
   so claims stay unambiguous).
3. Generalize `CoverageTestAction`:
   - `PayDownSenior` (existing earliest principal tier).
   - `PayDownTranches { tranche_ids: Vec<String>, mode: AllocationMode }`.
   - `Reinvest`.
   - `TrapToAccount { account_id: String }`.
4. Add `DiversionLadder { metric: String, bands: Vec<LadderBand> }` where each
   band specifies `{ max_exclusive_or_min_inclusive, divert_pct, action }`,
   validated for strictly ordered non-overlapping bands covering the domain
   without gaps.

### Worked reference pin

Stepped cash-trap ladder on `oc_ratio::CLASS_B`: `>= 1.12` → `0%`;
`[1.08, 1.12)` → `50%` `TrapToAccount { account_id: "cash_trap" }`;
`< 1.08` → `100%` `PayDownTranches { tranche_ids: ["CLASS_A"], mode: Sequential }`.
At `oc_ratio::CLASS_B = 1.10` with `USD 400,000.00` undistributed interest,
`USD 200,000.00` transfers to `cash_trap` and `USD 200,000.00` flows
downstream.

## S1.3 · Time-varying trigger schedules and persistence modes

### Gap

`EarlyAmortizationSpec::max_cumulative_loss` and `StepDownTrigger` in
[`waterfall/rules.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/waterfall/rules.rs)
only accept flat `f64` scalars, whereas auto/consumer ABS and warehouses use
seasoning-stepped CNL and delinquency curves.

### Specification

1. Define `TriggerThreshold` (aligned with `covenants::ThresholdSchedule`
   semantics in
   [`covenants/src/lib.rs`](../../../finstack-quant/covenants/src/lib.rs)):
   - `Flat(f64)`
   - `Schedule { steps: Vec<TriggerStep>, interpolation: StepInterpolation }`
     with `TriggerStep { months_from_closing: u32, level: f64 }` (non-empty,
     strictly ascending months) and `StepInterpolation::{Step, Linear}`.
2. Replace flat scalars in `StepDownTrigger` and `EarlyAmortizationSpec` in
   place (no compatibility alias per
   [`SERDE_STABILITY.md`](../../SERDE_STABILITY.md)). Validate fractions in
   `[0, 1]` and ratios `>= 0`.
3. Add `TriggerPersistence::{Curable { cure_level: Option<TriggerThreshold> }, Permanent}`
   on triggers so step-downs and cash traps explicitly distinguish reversible
   vs. latched breaches.

### Worked reference pin

CNL step schedule `[(12, 0.02), (24, 0.045), (36, 0.07)]` (`Step`):

- At month `18` with cumulative loss `2.2%`, active limit is `0.02` → breach.
- At month `24` with cumulative loss `4.0%`, active limit is `0.045` → passes
  under `Curable`, remains breached under `Permanent`.

## S1.4 · Named cash accounts and fee caps with rollover / deferral

### Gap

Simulation state hardcodes three accounts (`reserve`, `spread`, `funding`).
Deals routinely carry distinct Liquidity, Expense, Interest, Unfunded
Exposure, CapEx/TI-LC and Cash Trap accounts, annual caps on senior
administrative expenses with overflow to a junior tier, and deferrable
subordinated management fees.

### Specification

1. Add `StructuredCredit::accounts: Vec<NamedAccountSpec>`:
   - `id`, `opening_balance: Money`, `target: ReserveTarget`, `rate: f64`,
     `interest_destination: ReserveInterestDestination`,
     `draw_tiers: Vec<String>`, `replenish_priority: usize`,
     `release_excess: bool`, `terminal_policy: TerminalAccountPolicy`.
   - Every movement is tracked in `PeriodDiagnostics::account_balances` and
     included in `assert_cash_conserved`
     ([`conservation.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/simulation_engine/conservation.rs)).
2. Add `FeeCapSpec { annual_cap: Option<Money>, bps_cap: Option<f64>, excess_rollover_tier_id: Option<String> }`
   on fee recipients (pro-rating `annual_cap` by accrual period) and
   `deferrable: bool` / `deferral_accrual_rate: Option<RateSpec>` on junior
   management fee recipients. Senior IC deductions reflect only the capped
   senior claim; excess rolls cleanly into `excess_rollover_tier_id`.

### Worked reference pin

Quarterly admin/trustee expense `USD 80,000.00` due with quarterly cap
`USD 50,000.00` (`excess_rollover_tier_id: Some("junior_admin_expenses")`):

- Senior tier pays `USD 50,000.00` (deducted from IC numerator).
- Remaining `USD 30,000.00` queues into `junior_admin_expenses` ahead of
  equity.

## S1.5 · Notional-only IO / Class X, true pari-passu groups & split interest

### Gap

[`TrancheStructure::validate_structure`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/tranches.rs)
requires every tranche to have `original_balance > 0`, contiguous `[0, 100]`
attachment/detachment matching balance shares within `0.5%`, and strictly
distinct `payment_priority` `1..=n`. Meanwhile,
`validate_custom_waterfall` forbids multiple interest recipients referencing
the same tranche.

### Specification

1. Add `TrancheKind` on `Tranche`:
   - `Principal` (existing balance-bearing notes in the `0–100%` loss stack).
   - `NotionalIo { reference: IoReference, strip_rate: IoStripSpec }`: excluded
     from the `0–100%` principal loss partition (`attach_pct = None`,
     `detach_pct = None`, zero principal balance); `notional_balance` tracks
     either `PoolPerforming`, `TrancheIds(Vec<String>)` or `Schedule`.
     `IoStripSpec` supports `Fixed { rate }` or
     `WacExcess { fee_load_bp, floor_zero: bool }` (CMBS Class X-A/X-B, CLO
     Class X, excess servicing IO).
   - `AmortizingFeeStrip { schedule: Vec<(Date, Money)> }`: fixed amortizing
     notional strip outside the principal stack.
2. Add `Tranche::pari_passu_group: Option<String>` reconciling
   [VALUATIONS-STRUCTURED-CREDIT-02](../../decisions/financial/valuations-structured-credit/02-pool-normalization-and-statistics.md)
   item #6:
   - Members share identical `payment_priority` and one group
     attachment/detachment band (no disjoint individual bands).
   - Interest, principal and loss allocations split pro-rata by current balance
     (or explicit `weight`).
   - `senior_to` strictly excludes group peers; OC/IC denominators include all
     group members jointly.
3. Replace single-recipient-only interest validation with explicit split-claim
   variants:
   - `PaymentCalculation::TrancheCurrentInterest { tranche_id, rounding }`
   - `PaymentCalculation::TrancheDeferredInterest { tranche_id, rounding }`
   - `PaymentCalculation::TrancheStepUpInterest { tranche_id, rounding }`
   Each claim kind may appear at most once per tranche, allowing base coupon,
   carried arrears and step-up/ARD additional interest to occupy separate
   waterfall tiers without ambiguity.

### Worked reference pins

1. **Class X WAC-IO:** Referenced `CLASS_A` balance `USD 100,000,000.00`,
   live net WAC `6.50%`, `CLASS_A` coupon `5.25%`, 90-day ACT/360:
   - IO interest = `100,000,000 × (0.065 - 0.0525) × 90 / 360 = USD 312,500.00`.
2. **Pari-passu senior group:** `A-1A` (`USD 60M`) and `A-1B` (`USD 40M`) in
   group `"SENIOR_A"` above `B` (`USD 40M`), total `USD 140M`:
   - Shared senior band = `[28.571429%, 100.0%]`;
     `senior_balance("A-1A") == senior_balance("A-1B") == 0`.
   - With `USD 25M` principal available, `A-1A` receives `USD 15M` and `A-1B`
     receives `USD 10M`.

## S1.6 · ARD step-up coupons and trust DSCR / Debt Yield coverage tests

### Gap

Notes cannot trigger an automatic coupon step-up plus 100% hyper-amortization
cash sweep at an Anticipated Repayment Date (ARD) — standard in whole-business
ABS, data-center/fiber ABS and CMBS — and `CoverageTestType`
([`waterfall/coverage.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/waterfall/coverage.rs))
lacks `Dscr` and `DebtYield`.

### Specification

1. Add `ArdSpec`:
   - `anticipated_repayment_date: Date`
   - `coupon_step_up_bp: f64` (additive decimal/bp increase post-ARD)
   - `hyper_amortization_sweep_pct: f64` (fraction of excess cash swept to
     principal post-ARD, typically `100.0%`)
   - `defer_step_up_interest: bool` (routes step-up interest to
     `TrancheStepUpInterest` junior to principal when `true`).
2. Add `CoverageTestType::Dscr` and `CoverageTestType::DebtYield`:
   - `Dscr`: annualized eligible NOI (or net interest collections) over
     annualized scheduled debt service (interest + scheduled principal on
     tested and senior notes).
   - `DebtYield`: annualized eligible NOI over outstanding balance of tested and
     senior notes.
   - Both reuse positional tier diversion and `DiversionLadder` (`S1.2`).

## Binding, schema and verification checklist

- Regenerate schemas and contract types via `mise run gen-write && mise run gen-check`.
- Update PyO3 wrappers, `.pyi` stub fragments, WASM exports, JS facades and
  [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml).
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-valuations-structured-credit`
  - `mise run rust-test-crate -- finstack-quant-valuations-structured-credit`
  - `mise run python-build && mise run python-lint`
  - `mise run wasm-test && mise run wasm-lint`
