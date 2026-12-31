# Structured Credit

ABS, RMBS, CMBS and CLO deals modeled as one instrument (`StructuredCredit`):
a collateral pool, a tranche capital structure, a payment waterfall with
coverage tests, and deal-type behavioral assumptions.

Deterministic pricing runs a period-by-period simulation of the pool and the
waterfall; stochastic pricing runs the same engine over simulated prepayment
and default paths.

## Public surface

Import path:
`finstack_quant_valuations_structured_credit::structured_credit` (or
`finstack_quant_valuations::instruments::fixed_income::structured_credit`
through the umbrella).
There is **no `prelude` module** — import the names you need directly.

| Item | Purpose |
|------|---------|
| `StructuredCredit` | The instrument. `new_standard(deal_type, params)` apply deal-type defaults; `builder()` for full control; `example()` for a canonical deal. |
| `DealType`, `AssetType`, `TrancheSeniority` | `DealType::{Clo, Cbo, Abs, Rmbs, Cmbs, Auto, Card}` and pool/tranche taxonomy. Only `Abs`, `Clo`, `Cmbs` and `Rmbs` have `new_*` constructors and registry profiles. |
| `standard_deal_families`, `StandardDealFamily` | Each family `StructuredCredit::new_standard` accepts, with its registry profile id and an example of its inputs. `new_standard` rejects a `pool.deal_type` that contradicts the family. |
| `AssetPool`, `PoolAsset`, `RepLine`, `PoolStats`, `calculate_pool_stats`, `PoolReport`, `PoolConcentrationEntry`, `pool_report` | Collateral pool and its aggregates. `pool_report` is the one call for a pool screen: `PoolStats`, WARF and concentration tables by obligor, industry and rating. Floating rows (`forward_curve_id` + `spread_bp`) may carry `index_floor_bp`, a floor on the index in basis points applied before the spread. |
| `Tranche`, `TrancheBuilder`, `TrancheStructure` | Capital structure; tranche coupons are the cashflows `RateSpec`. |
| `Waterfall`, `WaterfallTier`, `Recipient`, `RecipientType`, `PaymentType`, `PaymentCalculation`, `AllocationMode` | Waterfall construction. |
| `WaterfallRules`, `AfcSpec`, `StepDownSpec`, `StepDownTrigger`, `ShiftingInterestSpec`, `ShiftMode` | Declarative rules layered onto the base waterfall per period (`pricing/resolve.rs`). |
| `CoverageTestSpec`, `CoverageTestAction`, `CoverageTestType`, `CoverageTrigger` (tranche-level), `TriggerConsequence` | OC/IC tests as waterfall positions — see [Coverage tests](#coverage-tests). |
| `DealFees`, `IncentiveFeeSpec` | Fee schedule the template turns into senior, junior and incentive fee tiers. |
| `CoverageRules`, `DefaultedValuation`, `CccBucketRule`, `DiscountObligationRule` | Collateral valuation rules for the OC tests (rating haircuts, defaulted-asset value, excess-CCC bucket, discount obligations); `CoverageRules::clo_standard()` from the registry. |
| `PrepaymentModelSpec`, `DefaultModelSpec`, `RecoveryModelSpec`, `PrepaymentCurve`, `DefaultCurve` | Deterministic behavioral models. |
| `StructuredCreditPricingMode` | Valuation-owned stochastic pricing mode — see [`pricing/stochastic/README.md`](pricing/stochastic/README.md). |
| `StochasticPrepaySpec`, `StochasticDefaultSpec`, `CorrelationStructure`, `PoolGranularity` | Models-owned stochastic inputs; import from `finstack_quant_models::credit::pool`. |
| `StochasticPricingResult`, `TranchePricingResult` | Stochastic output. |
| `ReinvestmentPeriod`, `ReinvestmentCriteria`, `ReinvestmentAssumptions` | Deal-level reinvestment contract: window, eligibility, notes that amortize inside the window, and the replacement-collateral terms — see [Collection accounts and current-state inputs](#collection-accounts-and-current-state-inputs). |
| `LossAllocationPolicy` | `Tranche` loss treatment per deal type: `WriteDown` (RMBS/CMBS default) allocates realized losses to the notes, `ParPreserving` (CLO/CBO/ABS default) carries par and realizes the shortfall at legal final; override with `StructuredCredit.loss_allocation`. |
| `LossRecognition` | When a loss is booked: `AtDefault` (CLO/CBO/ABS/card default; expected net loss on the default date) or `AtLiquidation` (RMBS/CMBS default; defaulted par less recovery when the claim settles after the recovery lag). Drives write-downs and every cumulative-loss trigger; override with `StructuredCredit.loss_recognition`. |
| `EarlyAmortizationSpec`, `ControlledAccumulationSpec`, `ExcessSpreadSpec` | ABS/credit-card structural features. `EarlyAmortizationSpec { max_cumulative_loss: Option<fraction>, min_excess_spread_3m }`: either test ends the revolving period; the event's payment date is reported as `SimulationDiagnostics::early_amortization_date`. |
| `TrancheDraw`, `TrancheReadvance` | Lender draws on a note after closing (`StructuredCredit::tranche_draws`, ascending by date) and a per-period re-advance up to `min(commitment, borrowing base)` while revolving (`tranche_readvance`, needs `coverage_rules.borrowing_base`): the note's balance rises and the cash joins principal proceeds; every draw is reported in `SimulationDiagnostics::tranche_draws`. |
| `TargetOcSpec` | Targeted-overcollateralization amortization on `WaterfallRules.target_oc`: notes paid down each period to hold `pool − notes` at `max(fraction_of_current × pool, floor_fraction_of_original × original)`, from interest first, with the excess released to the residual — see [Targeted OC amortization](#targeted-oc-amortization). |
| `ReserveAccountSpec`, `ReserveTarget` | Reserve account rules on `WaterfallRules.reserve`: per-period target (`Fixed`, `FractionOfCurrent`, `FractionOfOriginal`, `Max`), replenishment from interest after the note coupons and junior fees, excess release into interest proceeds, draws for fees and coupons, and note principal cover at legal final — see [Reserve account rules](#reserve-account-rules). |
| `CardPortfolioSpec`, `DelinquencyModel`, `AdvancingPolicy`, `ModificationSpec` | Card master-trust portfolio model and roll-rate delinquency with servicer advancing — see [Behavioral models](#behavioral-models). |
| `BalloonSpec`, `PrepaymentPenalty`, `SpecialServicingSpec` | Commercial-mortgage loan terms on `PoolAsset` — see [CMBS collateral terms](#cmbs-collateral-terms). |
| `LiquidationSpec` | NPL/RPL resolution timeline on `PoolAsset.liquidation` — see [NPL / RPL resolution](#npl--rpl-resolution). |
| `BorrowingBaseRules`, `AdvanceRate`, `EligibilityRule`, `ConcentrationLimit`, `ConcentrationScope`, `BorrowingBaseReport`, `LiveCollateral` | Advance rates, eligibility (`exclude_defaulted`, `max_maturity`, `max_days_past_due` on the live delinquency buckets, `exclude_non_performing` for unresolved NPL timelines) and concentration limits behind the borrowing-base coverage test and the `asset_backed_facility` instrument; `evaluate_live` reads the live buckets and NPL flags. |
| `HedgeSwap`, `SwapNotional`, `SwapPriority` | Interest-rate hedges paid through the waterfall as senior or junior fee recipients. |
| `CallAssumption`, `CallScope` | Deal or tranche call for price-to-call analytics (`TrancheMetrics.wal_to_call`, `z_spread_to_call_bp`, `dm_to_call_bp`) — see [Calls and clean-up calls](#calls-and-clean-up-calls). |
| `SimulationRun`, `SimulationDiagnostics`, `PeriodDiagnostics`, `CoverageTestDiagnostic`, `StructuredCredit::equity_metrics`, `EquityMetrics` | Period-by-period deal record and equity analytics — see [Deal diagnostics and equity analytics](#deal-diagnostics-and-equity-analytics). |
| `StructuredCredit::run_simulation` | Deterministic projection returning tranche cashflows and accounting in one `SimulationRun`. |
| `execute_waterfall`, `WaterfallContext`, `WaterfallDistribution` | Waterfall execution. |
| `CoverageTest`, `TestContext`, `TestResult` | Coverage-test evaluation. |
| `tranche_metrics`, `TrancheMetrics`, `tranche_scenario_table`, `ScenarioTable`/`ScenarioGrid`/`ScenarioCell` | The one per-tranche API (clean/dirty price, accrued, WAL, yield, z-spread, CS01, spread duration and convexity, effective duration and convexity from ±1 bp re-projection, discount margin for floaters, plus requested registry metrics valued on the note) and scenario grids (one projection per cell, clean settlement price per current face). |
| `tranche_discount_margin`, `tranche_oas` (+ `OasConfig`, `OasResult`), `tranche_breakeven_cdr` | Individual tranche analytics, bound under the same names in Python and (camelCase) in WASM. Every spread has the deal's `quote_compounding`: quarterly in the standard CLO profile and semiannual in the ABS, RMBS and CMBS ones, for US securities. Set annual (`{"periodic": 1}`) on most European deals. `model_config.oas_quote_compounding` changes the OAS alone. |
| `calculate_tranche_wal`, `_duration`, `_convexity`, `_spread_convexity`, `_z_spread`, `_cs01` | Individual tranche analytics used by `tranche_metrics` (Rust-only). |
| Cashflow rate helpers | Import `annual_to_monthly`, `monthly_to_annual`, and `PrepaymentModelSpec` from `finstack_quant_cashflows::builder`. |
| `validate_tiers` | Waterfall validation (returns diagnostic messages). |
| Constants | Solver tolerances stay crate-internal (basis-point conversion is `finstack_quant_core::math::units`). The pool-balance cleanup threshold is read from the embedded assumptions registry. |

## Module layout

```
structured_credit/
├── mod.rs         # re-exports and module-level rustdoc
├── pricer.rs      # StructuredCreditDiscountingPricer
├── assumptions.rs # embedded assumption registry loader
├── types/
│   ├── instrument.rs / structured_credit_impl.rs  # the StructuredCredit struct and its impls
│   ├── constructors.rs   # new_standard / example
│   ├── pricing_methods.rs# advanced-only value_tranche / price_stochastic; hosts use ModelKey
│   ├── stochastic.rs     # is_stochastic, disable_stochastic
│   ├── constants.rs enums.rs pool.rs pool_state.rs tranches.rs waterfall.rs
│   ├── results.rs setup.rs
├── pricing/
│   ├── simulation_engine/ # the deterministic period loop, pool flows, conservation checks
│   ├── waterfall.rs       # execute_waterfall(_with_explanation), WaterfallContext
│   ├── resolve.rs         # layer WaterfallRules onto the period waterfall in place
│   ├── coverage_tests.rs  # OC/IC test evaluation
│   └── stochastic/        # calibration presets and Monte Carlo orchestration
├── metrics/
│   ├── pricing/       # clean/dirty price, accrued, WAL
│   ├── risk/          # duration, convexity, YTM, z-spread, OAS, CS01, breakeven CDR, *01 sensitivities
│   ├── pool/          # WAM, CPR, CDR, WARF, WAS
│   ├── deal_specific/ # ABS charge-off & credit enhancement, CMBS DSCR
│   ├── scenario.rs    # tranche_scenario_table
│   └── summary.rs     # tranche_metrics
└── utils/             # rate conversions, floating-rate helpers, recovery queue, validation
```

## Deal types

| Deal type | Collateral | Registry defaults | Deal-specific metrics |
|-----------|-----------|-------------------|-----------------------|
| `DealType::Abs` | Auto loans, credit cards (`credit_model.card`) | `abs_auto_standard` | `AbsChargeOff`, `AbsCreditEnhancement`, `AbsExcessSpread`, `AbsPaymentRate`, `AbsDelinquency` |
| `DealType::Clo` | Leveraged loans | `clo_standard` | `CloWarf`, `CloWas` |
| `DealType::Cmbs` | Commercial mortgages | `cmbs_standard` | `CmbsDscr` |
| `DealType::Rmbs` | Residential mortgages, NPL/RPL pools (`PoolAsset.liquidation`) | `rmbs_standard` | — (use `WAL`) |

`new_*` constructors pull their frequency, prepayment, default and recovery defaults from the
embedded registry in
[`data/assumptions/structured_credit_assumptions.v1.json`](../../data/assumptions/structured_credit_assumptions.v1.json)
(fee defaults, constructor defaults, SDA parameters, stochastic calibrations).
They return `Result<StructuredCredit>` and reject closing dates whose first
registry payment period exceeds the supported calendar range.

## Constructing a deal

```rust
use finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCredit;

// Deal-type constructors take (id, pool, tranches, closing_date, maturity, discount_curve_id)
// and apply the registry defaults for that deal type.
let clo = StructuredCredit::example()?;

// Or start from the canonical example.
let deal = StructuredCredit::example().expect("example");
```

For full control use `StructuredCredit::builder()` and set `deal_type`, `pool`,
`tranches`, `waterfall` and the credit model explicitly.

### Instrument collateral

A pool can hold real instruments instead of asset rows or rep lines:
`AssetPool::instruments = Some(InstrumentCollateral { bonds, term_loans,
revolvers, .. })` accepts any `Bond` (fixed, floating, step-up, amortizing,
callable/puttable, custom cashflows), `TermLoan` (including delayed draws and
PIK) and `RevolvingCredit` in the pool base currency. Each instrument's own
`raw_cashflow_schedule` is bucketed by legal payment period; defaults come
from the instrument's `credit_curve_id` when present, else from the deal
`DefaultModelSpec`, and behavioural prepayment from the deal
`PrepaymentModelSpec`. Call and put exercise follow
`InstrumentCollateral::call_exercise` / `put_exercise`
(`CallExercisePolicy::{Contractual, FirstCall, Worst, RefinancingIncentive}`,
`PutExercisePolicy::{Never, FirstPut, ReinvestmentIncentive{threshold_bp}}`) with per-instrument `overrides`.

Collateral draws (revolver utilization increases, delayed draws and
loan-equivalent draws at default) are funded from `AssetPool::reserve_account`,
then from the period's principal collections; revolver repayments replenish
the reserve up to `reserve_target`. The reserve earns `reserve_account_rate`
(annual decimal, ACT/360 on the opening balance) routed per
`reserve_interest_destination`: the waterfall (default), a named tranche, or
retained in the reserve. A deterministic run refuses a draw calendar the
reserve cannot fund; stochastic runs cap the draw and report the affected
paths (`StochasticPricingResult::unfunded_draw_path_fraction`).
`run_simulation` returns the reserve path and draw funding
alongside the tranche cashflows.

Stochastic pricing (`price_stochastic*`, OAS) drives the same instrument
engine path by path: per-name defaults through the deal's copula (or the
period's realized pool rate), and for stochastic revolvers a spread process
and a utilization process whose target can follow the spread
(`UtilizationProcess::MeanReverting::spread_sensitivity`), so draws rise on
the stress paths where names default. `StochasticPricingResult::draw_option_cost`
(and each tranche's share) values those draws at the contractual margin
against the path's fair spread; see
[`pricing/stochastic/README.md`](pricing/stochastic/README.md).

## Valuation

```rust
use finstack_quant_valuations::instruments::fixed_income::structured_credit::tranche_metrics;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::metrics::MetricId;

// Deal-level NPV (sum over tranches).
let pv = deal.value(&context, as_of)?;

// Deal-level NPV plus metrics. Note the fourth argument.
let result = deal.price_with_metrics(
    &context,
    as_of,
    &[MetricId::WAL, MetricId::DurationMod, MetricId::Cs01],
    PricingOptions::default(),
)?;

// Per-tranche.
let tranche_pv = deal.value_tranche("CLASS_A", &context, as_of)?;
// Prices, yield, spreads and durations of one note, plus registry metrics
// (DV01, Default01, ...) valued on that note.
let class_a = tranche_metrics(
    &deal,
    "CLASS_A",
    &context,
    as_of,
    None,
    &[MetricId::Dv01, MetricId::Default01],
)?;
```

Deterministic cashflows without pricing:

```rust
let per_tranche = deal.run_simulation(&context, as_of)?.tranches;          // HashMap<String, TrancheCashflows>
let class_a = deal.run_simulation(&context, as_of)?.tranches.remove("CLASS_A");
```

## Waterfall

```text
Pool collections → Fees → Senior interest → Subordinate interest → Principal → Equity
                          ↓ (OC/IC failure)
                          divert to senior principal (turbo)
```

```rust
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    execute_waterfall, AllocationMode, PaymentType, Recipient, Waterfall, WaterfallContext,
    WaterfallTier,
};

let waterfall = Waterfall::new(Currency::USD)
    .add_tier(
        WaterfallTier::new("fees", 1, PaymentType::Fee).add_recipient(Recipient::fixed_fee(
            "trustee",
            "Trustee",
            Money::new(25_000.0, Currency::USD)?,
        )),
    )
    .add_tier(
        WaterfallTier::new("interest", 2, PaymentType::Interest)
            .allocation_mode(AllocationMode::Sequential)
            .add_recipient(Recipient::tranche_interest("A_INT", "CLASS_A")),
    )
    .validated()?;

// Execution takes the whole period state as a WaterfallContext.
let distribution = execute_waterfall(&waterfall, &tranches, &pool, context)?;
```

`Waterfall::new(..)...validated()` validates the tiers and returns `Result<Waterfall>`. `WaterfallContext`
carries the full period state: `available_cash`, `interest_collections`,
`principal_collections`, `payment_date`, `period_start`, `valuation_date`,
`pool_balance`, the `MarketContext`, plus optional current tranche/asset
balances, deferred interest, reserve and restricted cash, recovery proceeds and
an OAS floating-rate shift.

`Waterfall::standard_sequential` gives every note its own interest tier, in
seniority order, so a coverage-test position can sit between any two coupons;
principal and the residual follow. Coverage tests are inserted after the
interest tier of the class they are placed on (`insert_coverage_test`).

Interest and principal proceeds are separate accounts. Each tier draws on the
account matching its `PaymentType` unless it sets a `FundingSource`:
`InterestThenPrincipal` lets a fee or interest tier top up from principal
proceeds, and the cash taken is reported as
`WaterfallDistribution::principal_used_for_interest`. The template applies
this to senior fees and every non-deferrable coupon when
`StructuredCredit::principal_covers_senior_interest` is in force (the default
for CLO/CBO deals, off for every other deal type; explicit `Some(_)`
overrides), via `Waterfall::fund_senior_interest_from_principal`. A coupon is
non-deferrable by seniority convention (senior notes only) unless the class
sets `Tranche::non_deferrable`; the CLO standard profile makes mezzanine and subordinated
notes defer with accretion (`pik_enabled`). Custom waterfalls set
`WaterfallTier::funding` per tier.

Hedge swaps (`StructuredCredit::hedge_swaps`, `HedgeSwap { swap, notional,
priority }`) settle through the waterfall rather than as an NPV overlay: each
period the swap's net flow from the deal's side is bucketed, a net receipt
joins interest proceeds and a net payment becomes a `SwapCounterparty` fee
recipient in the senior fee tier (`SwapPriority::SeniorFee`, so it nets out of
the IC numerator) or in a fee tier ahead of the residual (`JuniorFee`).
`SwapNotional::TranchePar`/`PoolPar` rescale the flows each period to the note
or performing pool balance (balance-guaranteed swaps); `Contractual` uses the
swap's own notional.

Fees (`DealFees`, `TemplateFees`): the trustee, senior management and
servicing fees form the leading `fees` tier; `subordinated_mgmt_fee_bp` forms a
`junior_fees` tier after every note coupon and ahead of principal; and
`incentive_fee` (`IncentiveFeeSpec { hurdle_irr, share }`, 12% / 20% in the
standard CLO registry) places a `PaymentCalculation::IncentiveFee` recipient
in the principal tier ahead of `equity_principal` and in an `incentive_fee`
tier ahead of the residual. Each pays `share` of the cash reaching equity
above its hurdle: the equity IRR to date (`WaterfallContext::equity_history`,
capital at closing against every equity distribution, plus what equity has
already received in the same run) is solved for the cash that lifts it
exactly to `hurdle_irr` (`EquityHistory::hurdle_shortfall`); that much passes
to equity and the manager shares only in the excess, so the crossing period
is split rather than all-or-nothing. The terminal sweeps and the call
residual apply the same share (booked as a fee of the last simulated
period); while a revolving period recycles principal the principal-tier
recipient is dropped. The junior fee always draws on interest proceeds.

Non-PIK deferred interest is a carried claim paid from later interest
collections. It does not compound. Interest coverage uses the same
denominator as the waterfall claim (current coupon plus those arrears).

Shifting-interest blends scheduled (pro-rata) and unscheduled (lock-out
schedule) principal by the period's unscheduled fraction; that blend is
equivalent to a two-bucket split when juniors share the remainder
pro-rata. The schedule is read per `ShiftingInterestSpec.mode`: under
`ShiftMode::ShiftOfSubordinate` (the default, the prospectus form) each step
is the share of the subordinates' pro-rata unscheduled principal that shifts
to the senior, so the senior's unscheduled share is
`senior_decimal + step × (1 − senior_decimal)` on live balances (`1.0` lockout,
`0.7`/`0.6`/... release, `0.0` pro-rata); under `SeniorShare` each step is
the senior's share outright. `triggers` (the `StepDownTrigger` tests) gate
the schedule: while any fails the shift reverts to the full lockout.

Declarative rules (`WaterfallRules`: available-funds cap, step-down triggers,
shifting interest) are layered onto the base waterfall each period (`pricing/resolve.rs`),
which is the identity when no rules are configured.

The available-funds cap (`AfcSpec { capped_tranches, net_wac_fee_bp,
carryover }`) caps each named class's coupon at the collateral's net WAC.
With `carryover: false` (the default) the capped-off coupon is never owed.
With `carryover: true` the interest the cap withholds each period accrues as
a net-WAC carryover balance (no interest on it) that a `net_wac_carryover`
tier — after principal, ahead of the incentive fee and the residual — repays
from excess interest in later periods; the repayment is recorded as interest
on the class outside its capped claim and never enters the interest-coverage
numerator or the excess-spread sizing.

### Targeted OC amortization

`WaterfallRules.target_oc: Option<TargetOcSpec { fraction_of_current,
floor_fraction_of_original }>` is the auto/consumer ABS principal convention. Each
period the required principal distribution is
`max(0, notes − max(pool − target, 0))` with
`target = max(fraction_of_current × pool, floor_fraction_of_original × original)` on
the pool balance after the period's collections. The notes receive exactly
that amount by priority — from interest proceeds first, then principal, so a
requirement above the period's collections turbos from excess spread — and
every dollar of collections above it is released to the residual holder
through the residual tier instead of being carried forward. Suspended while
controlled accumulation holds principal in the funding account.

### Reserve account rules

`WaterfallRules.reserve: Option<ReserveAccountSpec>` turns the deal reserve
(`AssetPool::reserve_account` at the start) into a rules-driven account. Every
period the engine resolves `target` (`ReserveTarget::{Fixed, FractionOfCurrent,
FractionOfOriginal, Max}`; `FractionOfCurrent` uses the performing pool plus any
accumulation funding account, `FractionOfOriginal` the cut-off balance) and then:

- releases any balance above the target into the period's interest proceeds
  (`release_excess`, default on), so it flows down the waterfall to the
  residual holder once fees and coupons are covered;
- draws the shortfall of senior fees and note coupons against interest
  proceeds (always, as with any funded reserve);
- replenishes the account through a `reserve_replenishment` recipient in
  the `junior_fees` tier — after every note coupon and the subordinated fee,
  ahead of principal, from interest proceeds only (`replenish`, default on);
- at legal final applies the balance to unpaid note principal by priority
  (`covers_principal_at_final`, default on) or releases it to the residual
  holder.

The excess-spread account (`WaterfallRules.excess_spread`,
`ExcessSpreadSpec`) is narrower: it captures residual interest up to
`target_balance` and draws only to cover debt coupon shortfalls. At legal
final it pays deferred debt coupons and releases the rest to the residual
class. It repays note principal only when `trap_loss_decimal` is set and
cumulative losses reach it (or a coverage trigger stays breached); without a
trap a written-down note gets nothing from it, and the residual class
receives the captured interest later rather than less of it.

`pool.reserve_target` (revolver repayments replenishing the reserve) and
`reserve_account_rate` / `reserve_interest_destination` are unchanged and
compose with these rules.

### Attachment points

`Tranche.attach_pct` / `detach_pct` are `Option<f64>` percents.
`Tranche::from_balance(...)` (and a `TrancheBuilder` without points) leaves
them `None`; `TrancheStructure::new` derives them from the original-balance
shares in payment-priority order (first-loss class at 0, most senior class
detaching at exactly 100) and validates any declared points against those
same shares within 0.5%. `TrancheStructure::from_balances(tranches)` discards
declared points and derives all of them. The stochastic pricer's
`TranchePricingResult.attach_pct` / `detach_pct` (percent) read the resolved
points, so a derived structure prices exactly like its declared twin
(`unit/attachment_derivation_tests.rs`).

### Coverage tests

An OC/IC test is a *position* in the waterfall: a `PaymentType::CoverageTest`
tier carrying one or more `CoverageTestSpec`s. While any test at that position
fails, the interest still undistributed there — never the coupons already paid
above it — is diverted up to the binding cure (the largest failing cure, not
the sum; an OC cure is `denominator − numerator / trigger`, the paydown that
restores the ratio when the diverted interest is not itself in the numerator)
to the earliest principal tier's recipients in order
(`CoverageTestAction::PayDownSenior`), or retained as principal proceeds
(`CoverageTestAction::Reinvest`). A Class D test placed after D's own coupon
therefore traps only the residual; a Class A test placed after A's coupon traps
the mezzanine coupons and the residual. `after_junior_fees()` places a test
after the subordinated management fee, ahead of the residual, and
`divert_pct: Some(50.0)` caps what a failure diverts at that share of the
interest remaining at the test (`CoverageTestSpec::placement` /
`divert_pct` on the wire). Every failing `PayDownSenior` test also suspends
reinvestment for the period; the pre-waterfall evaluation that makes that
decision runs on the same cash and waterfall the executor sees — hedge
payments ranked as fees, hedge receipts, call premia and reserve interest in
the interest proceeds — so the two never disagree.

```rust
// Deal-level: placed after the tested class's interest tier by `create_waterfall`.
use finstack_quant_valuations::instruments::fixed_income::structured_credit::CoverageTestSpec;

deal.coverage_triggers = vec![
    CoverageTestSpec::oc("CLASS_B", 1.20),
    CoverageTestSpec::ic("CLASS_B", 1.15).after_tranche("CLASS_A"),
];
// Validated with the rest of the deal by `validate_invariants` / at pricing.
deal.validate_invariants()?;
```

```rust
// Custom waterfall: an explicit test position between two interest tiers.
let waterfall = Waterfall::new(Currency::USD)
    .add_tier(WaterfallTier::new("a_interest", 1, PaymentType::Interest)
        .add_recipient(Recipient::tranche_interest("a_int", "CLASS_A")))
    .add_tier(WaterfallTier::coverage_tests("a_coverage", 2, vec![
        CoverageTestSpec::oc("CLASS_A", 1.25),
        CoverageTestSpec::ic("CLASS_A", 1.20),
    ]))
    // ... junior interest, principal, residual ...
    .validated()?;
```

Tranche-level `CoverageTrigger`s (`Tranche::oc_trigger` / `ic_trigger`) are the
stateful variant: a threshold, a cure level and a `TriggerConsequence`. A
breached `DivertCashFlow` trigger inserts the same test position after that
tranche's interest tier for the period; the other consequences act on
reinvestment and amortization.

```rust
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    CoverageTrigger, TriggerConsequence,
};

let trigger = CoverageTrigger {
    cure_level: Some(1.25),
    ..CoverageTrigger::new(1.20, TriggerConsequence::DivertCashFlow)
};
```

#### Borrowing-base tests

`CoverageTestSpec::borrowing_base(tranche_id, trigger_level)` is a third
test kind (`CoverageTestType::BorrowingBase`): its numerator is the
`BorrowingBaseRules` on `CoverageRules.borrowing_base` evaluated on the live
asset balances (advance rates by `AssetType` wire name or `"*"`, eligibility,
concentration limits that scale each over-cap obligor/industry/class down to
its cap) plus the collection and funding-account cash, its denominator the
tested class's balance plus everything senior. It diverts and cures like an
OC test and is what the `asset_backed_facility` instrument synthesizes; any
deal can carry one. `BorrowingBaseRules::evaluate` returns the
`BorrowingBaseReport` (eligible collateral, concentration excess, base).

#### Coverage rules

`CoverageRules` (`StructuredCredit::coverage_rules`, or `Waterfall::coverage_rules`
on a custom waterfall) decide what the OC numerator counts. Without rules
collateral is carried at par and defaulted assets at their modeled recovery.
`CoverageRules::clo_standard()` is the indenture par-value convention (performing collateral at par, no rating haircuts);
each rule can also be set individually:

| Rule | Effect on the OC numerator |
|------|----------------------------|
| `rating_haircuts` (`CreditRating` → decimal fraction) | Each asset is carried at `par × (1 − haircut)` for its `rating`, looked up by rating bucket (`B+`/`B`/`B-` read the `B` entry). The `NR` entry covers unrated asset rows the caller supplied; reinvestment purchases and materialized instrument collateral are unrated by construction and stay at par. Empty in `clo_standard()`: the indenture par-value test carries performing collateral at par. |
| `defaulted_valuation` | `Recovery` (default) carries pending defaulted par at its modeled recovery; `MarketValue { pct }` carries it at `pct`% of par. |
| `ccc_bucket { threshold_pct, carry_at_market_value }` | CCC-and-below par above `threshold_pct`% of performing par is carried at the CCC assets' balance-weighted `PoolAsset::market_price_pct` (or excluded). |
| `discount_obligation { price_threshold_pct }` | An asset whose `purchase_price` is below the threshold (percent of closing par) is carried at that purchase price. |

An asset is always carried at the lowest of the applicable values, never above
par. Percent fields are percents (`7.5`, `80.0`, `60.0`); haircuts are decimal
fractions. `unit/coverage_rules_tests.rs` hand-computes each rule.

## Behavioral models

Deterministic (single path, `PrepaymentModelSpec` / `DefaultModelSpec` /
`RecoveryModelSpec`, all re-exported at the module root):

| Model | Kind | Use |
|-------|------|-----|
| PSA | Prepayment | RMBS standard ramp |
| Constant CPR | Prepayment | Flat annual rate |
| CMBS lockout | Prepayment | Zero for `lockout_months`, then constant CPR |
| ABS speed (`PrepaymentModelSpec::abs`) | Prepayment | Auto/consumer ABS: `SMM_t = ABS / (1 − ABS·(t − 1))` (Fabozzi); the ABS standard profile uses the registry's 1.5% ABS |
| Vector (`PrepaymentModelSpec::vector`) | Prepayment | Explicit annual CPR per seasoning month, last value held |
| SDA age profile (`DefaultModelSpec::sda_age`) | Default | Age ramp, plateau and decline without mortgage liquidation-window rules |
| Constant CDR | Default | Flat annual rate |
| Vector (`DefaultModelSpec::vector`) | Default | Explicit annual CDR per seasoning month, last value held |
| Cumulative loss (`DefaultModelSpec::cumulative_loss`) | Default | Monthly net-loss targets in percent of explicit original par. Reference severity converts each increment to gross demand. The rate uses available eligible capacity and rejects shortfalls. |
| Timing (`DefaultModelSpec::timing`) | Default | Lifetime cumulative default rate spread by relative annual weights (e.g. 15/30/30/15/10), linear within each year |
| Constant recovery | Recovery | Fixed rate with resolution lag |
| Severity vector (`RecoveryModelSpec::vector`) | Recovery | Loss severity by month of default, last value held |

Cumulative-loss and timing curves and severity vectors are deterministic-only:
stochastic pricing rejects them at validation because the path engines size
defaults from a per-month rate on the surviving balance.

### Delinquency, advancing and modification

`credit_model.delinquency: Option<DelinquencyModel>` (asset and rep-line pools
only) turns the default model into the *entry* into 30 days delinquent.
Balances then roll bucket to bucket (`roll_rates`, monthly), cure back to
current (`cure_rates`) or stay; the roll out of the last bucket is the
charge-off, which enters the recovery queue like any default. Delinquent
balances remain in the pool's par (OC tests, step-down metrics and the
cleanup-call factor all count them) but pay no interest or scheduled
principal until they cure; balances still delinquent at the loan's maturity
charge off.

With a constant, SDA or vector default model the rate is read as the entry
rate itself. With a cumulative-loss or timing curve the curve states the
*charge-offs* by month of the pool's life, so the engine sizes each month's
entry from the curve `k` months ahead (`k` = number of buckets) grossed up
by the roll probabilities (`entry_t = charge_off_curve(t + k) / Π roll_b`)
on the performing balance: the charge-offs then reproduce the curve exactly
when each bucket fully rolls or cures every month, and arrive later when a
`stay` share lingers. The curve's first `k` months can only come from loans
already in the pipeline, so on a pool without seeded buckets the first entry
carries them too (their charge-offs land `k` months late; the lifetime loss
is preserved). Every roll rate must be positive under a charge-off curve.

- Delinquent balances owe the P&I they miss as arrears. A curing balance
  brings its loan current: it repays its arrears (interest as interest
  collections, scheduled principal as principal, amortizing the loan); a
  modified balance has them forgiven; a charged-off balance takes them with
  it.
- `AdvancingPolicy::PrincipalAndInterest { recoverability_cap_pct,
  reimburse_from_collections }` makes the servicer advance the interest and
  scheduled principal the delinquent balance misses, while advances
  outstanding on the loan stay within the cap (percent of its delinquent
  balance). Advances are reimbursed from the loan's own collections first —
  the arrears a cure repays, then the liquidation proceeds of a charge-off.
  What a charge-off's proceeds do not cover is non-recoverable: the servicer
  absorbs it by default, or with `reimburse_from_collections` the trust
  repays it off the top of that period's pool collections.
  `PeriodDiagnostics::servicer_advances_outstanding` reports the balance.
- `ModificationSpec { rate_reduction_bp, term_extension_months,
  share_of_delinquent }` modifies a share of every bucket back to current each
  month; on a rep line the concession blends into the line's coupon (spread
  for floaters) and, for level-pay collateral, the recast payment over the
  extended term. The line's maturity is unchanged.
- `PoolAsset::delinquency_buckets` seeds the buckets of a seasoned pool (one
  amount per bucket) and drives the `abs_delinquency` metric.
- `StepDownTrigger::MaxDelinquency(max)` passes while the delinquent share of
  the pool is at or below `max`.

`unit/delinquency_tests.rs` checks the bucket recursion, cures, advancing and
the trigger against hand computations.

### Card master trusts

`credit_model.card: Option<CardPortfolioSpec>` (asset and rep-line pools
only) prices a credit-card master trust. The pool is the investor interest in
the receivables and the spec replaces the collateral's behavioral inputs:

| Field | Replaces | Effect |
|-------|----------|--------|
| `monthly_payment_rate` | prepayment model | Principal collections are the payment rate on the receivables; the revolving period (`pool.reinvestment_period`) recycles them into new receivables, controlled accumulation or amortization then pays the notes. |
| `portfolio_yield` | asset coupons | Interest collections are the annual yield (finance charges and fees) on the performing receivables. |
| `charge_off_rate` | default model | Annual charge-offs (an asset `mdr_override` still wins); recoveries follow `recovery_spec`. |
| `seller_interest` | — | Seller's share of the trust receivables at the valuation date (pool currency); `None` = no seller interest. |
| `fixed_allocation_decimal` | — | Investor allocation of trust collections fixed at the end of the revolving period; `None` freezes the floating share `investor / (investor + seller)`. |

`EarlyAmortizationSpec::min_excess_spread_3m` adds the excess-spread test:
every period the engine records the annualized excess spread realized on the
opening pool balance (interest collections less debt coupons due, fees paid
and net charge-offs), and once the three-period trailing average falls below
the floor the revolving period ends for good. `abs_excess_spread` reports
the static excess spread (yield − balance-weighted debt coupon − servicing fee
− charge-off rate, percent per annum) and `abs_payment_rate` the monthly
payment rate in percent.

While the deal revolves the investor interest floats with the pool. The
first period that opens outside the revolving period (its scheduled end, an
early-amortization event, or a redemption) fixes the investor allocation on
the receivables held at that point: the trust receivables (investor interest
plus `seller_interest`) are held level by the seller, and from then on the
investor's principal collections, finance charges and charge-offs are the
fixed allocation of the flows on that level balance. Without a seller
interest or a supplied allocation this is the payment rate on the investor
interest at the freeze, so a 100M interest at a 15% payment rate collects
15M a month until it is retired (`⌈1 / MPR⌉` months under early
amortization). Cardholder purchases are outside the model: while revolving,
purchases are whatever the revolving period recycles.
`unit/card_master_trust_tests.rs` hand-computes the metrics, the
early-amortization timing and the accumulation bullet.

### CMBS collateral terms

Commercial mortgages carry their terms on the `PoolAsset`:

- `origination_date: Option<Date>` — anchors the row's age. Dated rows read
  the seasoning-dependent prepayment and default curves (PSA, ABS, vector;
  SDA, vector) at their own age each period instead of the pool's
  balance-weighted average; undated rows fall back to `acquisition_date`,
  then to the closing date (new collateral) and the pool-level rate.
  Cumulative-loss and timing default curves stay pool-level. The pool WALA
  (`seasoning_months`) uses the same anchor.
- `amortization_term_months: Option<u32>` — schedule length in months from
  origination (`origination_date`, else `acquisition_date`, else closing):
  the level payment is sized
  over `term − age` and the unamortized balance pays as the balloon at
  maturity (a 30-year schedule on a 10-year loan). `None` amortizes fully
  by maturity; `contractual_payment` still wins when set. Must be at least
  the months from origination to maturity.
- `io_months: Option<u32>` — interest-only window in months from
  origination: no scheduled principal while the loan is younger, then the
  level payment over the remaining schedule. Must not exceed the months to
  maturity or reach the amortization term. `RepLine` carries the same two
  fields plus `contractual_payment`; a seasoned line amortizes over
  `term − seasoning_months`.
- `balloon: Option<BalloonSpec { extension_prob, extension_months,
  extension_rate, loss_prob, severity_pct, workout_months }>` — at the loan's
  maturity the share `loss_prob` of the balance defaults into a workout
  (booked as a default recovering `100 − severity_pct` percent, released
  `workout_months` after maturity, the deal's recovery lag when `0`), the
  share `extension_prob` is extended `extension_months` at `extension_rate`
  (the loan's coupon when `None`; a value is an all-in fixed rate that
  replaces a floating loan's index and spread), and the rest pays as the
  balloon. One extension per loan; the extended balance pays at the extended
  maturity, an interest-only loan stays interest-only through it and a
  level-pay loan keeps its schedule scaled by `extension_prob`.
- `prepayment_penalty: Option<PrepaymentPenalty>` — `Lockout { through }`
  blocks voluntary prepayment (the deal CPR does not apply to the loan) until
  `through`; `Fixed { pct, through }` charges `pct` percent of prepaid
  principal; `StepDown { schedule }` charges the step in force
  (`PenaltyStep { through, pct }`, ascending); `YieldMaintenance {
  discount_curve_id, reinvestment_rate, floor_pct, through }` charges the
  lost coupon `prepaid × max(0, coupon − reinvestment rate)` per remaining
  year — discounted as annual installments on `discount_curve_id` when
  given (the curve's zero rate to maturity is the reinvestment rate when
  `reinvestment_rate` is omitted), undiscounted otherwise — floored at
  `floor_pct` of the prepaid balance. Premiums are collected as interest;
  nothing is charged after `through`.
- `special_servicing: Option<SpecialServicingSpec { appraisal_reduction_pct }>`
  — the appraisal reduction (ASER) cuts the interest advanced on the loan to
  `1 − pct/100` of the balance; the shortfall falls on the most junior
  classes through the sequential interest waterfall. A loan is specially
  serviced from closing when it carries the spec, and from the period after
  it defaults (any charge-off) or takes a balloon loss. `DealFees` carries
  the special servicer's compensation: `special_servicer_fee_bp` per annum on
  the specially serviced balance, `workout_fee_pct` of the P&I collected on
  specially serviced loans (taken off the top of those collections) and
  `liquidation_fee_pct` of liquidation proceeds (taken before the recovery
  reaches the waterfall); the last two are reported in `fees_paid`. The
  template's `special_servicer_fee_bp` accrues only on specially serviced balances via
  `PaymentCalculation::PercentageOfSpecialServiced` (custom waterfalls can use
  the same calculation).
- `noi: Option<Money>` — net operating income per annum, the only NOI input:
  `MetricId::CmbsDscr` is pool NOI over pool debt service on each loan's
  live terms as of the valuation date: a floating coupon is resolved through
  the market's forward curves (index plus spread, floored), a loan inside its
  `io_months` window or a non-amortizing row pays interest only, and an
  amortizing row pays the level payment over its remaining schedule
  (`contractual_payment` when supplied), at the deal's payment frequency.
  Defaulted loans are excluded; a pool with no loan-level `noi` is an error.

`unit/cmbs_tests.rs` covers the balloon extension, the ASER shortfall
ordering, both penalties, the special fee base and the loan-level DSCR.

### NPL / RPL resolution

A non-performing loan carries `liquidation: Option<LiquidationSpec {
months_to_resolution, proceeds_pct, carry_cost_pct, reperformance_prob,
modified_rate }>` on its `PoolAsset` and stays `defaulted: false` (the
timeline replaces the default flag; `recovery_amount` / `default_date` must be
unset). It pays nothing until the first payment date at or after
`months_to_resolution` months from its origination (`acquisition_date`, else
closing). There the share `1 − reperformance_prob` liquidates — booked as a
default whose recovery is `(proceeds_pct − carry_cost_pct)%` of the
liquidated balance, released on the resolution date itself rather than after
the deal's `lag_months` (the workout is the timeline) — and the share
`reperformance_prob` re-performs at `modified_rate` (the loan's coupon when
`None`) on its original amortization terms from the next period on, with the
level payment recast on the re-performing balance. Coverage tests carry the
loan at par until resolution unless a coverage rule (`discount_obligation`,
`rating_haircuts`) says otherwise, so NPL deals bought at a discount size
their notes on price with `LossAllocationPolicy::ParPreserving` or add a
`discount_obligation` rule. Asset rows only; stochastic pricing rejects
liquidation terms. `unit/npl_tests.rs` covers the timeline, the net proceeds
and the modified coupon.

### Calls and clean-up calls

- `StructuredCredit::call_assumption: Option<CallAssumption { date, price_pct,
  scope, after_early_amortization_months }>` prices the deal to an assumed
  optional redemption; `after_early_amortization_months` also redeems on the
  first payment date that many months after an early-amortization event when
  that comes before `date` (a facility term-out clock). `CallScope::Deal`
  liquidates the collateral on the first payment date at or after `date` and
  redeems every note at `price_pct` of its balance plus stub accrued and
  deferred interest (a premium over par is interest, a discount is a principal
  write-down); the projection ends there and equity takes the residual.
  `CallScope::Tranche(id)` leaves the deal's cashflows unchanged and prices
  only that class to its refinancing.
- `TrancheMetrics` reports `wal`, `z_spread_bp` and the other figures
  to maturity (projected without the call) and adds `wal_to_call`,
  `z_spread_to_call_bp` and, for floaters, `dm_to_call_bp` when a call covers
  the tranche. WAL measures ACT/365F years to payment weighted by retired
  par. An eligible same-day repayment has zero time. Without eligible
  repayments WAL is absent. Stochastic results report the mean life over
  paths with future repayments, their count (`paths_with_principal`) and
  their share of all physical paths (`principal_path_fraction`).
- `liquidation_price_pct` (percent of par, `None` = par) is the price the
  collateral realizes in a deal call or clean-up call. Proceeds are the
  liquidated pool plus pending recoveries and every cash account (funding,
  reserve, spread, undistributed). The clean-up call (`cleanup_call_decimal`) is
  exercised only when those proceeds cover the debt notes' claims; a call
  assumption redeems regardless, bounded by the proceeds.

`unit/call_tests.rs` covers the redemption, the twins and the proceeds test.

**Legal final.** The schedule ends at `StructuredCredit::maturity`. Collateral
still outstanding after that payment date (an extended balloon, an asset
maturing after the notes) is realized on it at `liquidation_price_pct`, valued
like a deal call, and paid by note priority with the surplus to the residual
class (`NonWaterfallSource::LegalFinalLiquidation`). Recovery claims already
pending keep settling at their lagged dates after legal final; only a note
balance left unpaid after both is written down.

### Deal diagnostics and equity analytics

`run_simulation` returns `SimulationRun { tranches,
diagnostics }`. Besides the reserve fields, `SimulationDiagnostics::periods`
holds one `PeriodDiagnostics` per payment date: end-of-period pool balance and
factor, balance-weighted coupon / spread / WARF of the performing collateral,
the period's interest and principal collections, defaults, released
recoveries, reinvested par and fees paid, the reserve, spread and funding
account balances, the delinquent balance, the realized excess spread, and
every coverage test as the executor evaluated it (`CoverageTestDiagnostic {
test_id, ratio, trigger_level, cushion, passing }`; a single source, not a
recomputation). `ratio` and `cushion` are `None` when the test has no claim
outstanding: the notes it covers are retired or owe no interest, and it passes.
`wac`, `weighted_avg_spread_bp` and `warf` are `None` where their population is
empty.

`PeriodDiagnostics::waterfall` (`WaterfallDistribution`) says who was paid: the tier
allocations, each recipient's `PaymentRecord` (requested, paid, shortfall,
`diverted`, `is_principal`), the coverage ratios as the executor computed them,
the diversions and what was carried forward. Per-recipient totals are
`WaterfallDistribution::distributions` and `principal_distributions`, summed from
the payment records. Cash that reaches a tranche outside the waterfall is on
`PeriodDiagnostics::non_waterfall_payments` (`NonWaterfallPayment`, tagged with a
`NonWaterfallSource`): reserve interest routed to a tranche on the period that
earned it, and the redemption and terminal releases on the deal's last period.
Per tranche and date the two sum to the tranche's `cashflows`, and to its
`interest_flows` plus `principal_flows`. Residual cash a custom waterfall pays a
debt class is a turbo: principal, capped at the balance the class has left, with
the excess passing to the next recipient or tier, and it does not repay deferred
interest first. A custom waterfall may pay a debt class only its own interest,
capped interest, net-WAC carryover and principal, and residual cash; validation
rejects a fixed, percentage, incentive-fee or reserve calculation paid to one, or
an amount calculated for another tranche. A recovery settling after the last
period carries its own later `payment_date`; a deal with no payment period left
that still settles cash has one record holding that settlement. Monte Carlo and OAS paths build the same
record and discard it with the path.

`PeriodDiagnostics::credit_enhancement` holds each tranche's end-of-period share
of collateral beneath it, a decimal `(C − N) ÷ C`, with `C` the collateral plus
the funding account and `N` the balances of the tranche and every tranche paid
ahead of it. The `MinCreditEnhancement` step-down trigger reads the senior value
from the same function on the next payment date, before that date's principal.
`SimulationDiagnostics::first_breaches` lists each coverage test once, sorted by
id, with its first failing payment date or `None`: the tests the waterfall
carries and every tranche `oc_trigger` / `ic_trigger` (`OC_<tranche>_trigger`),
including the ones that divert nothing and so never appear on `coverage_tests`.
A test the waterfall carries is listed only if a period evaluated it, so a
settlement with no waterfall run lists none of those.

`PeriodDiagnostics::excess_spread` is the realized number the early-amortization
test reads: pool interest less the debt coupons due, the service-provider and
manager fees paid through the waterfall and the period's net charge-off, as an
annual decimal of the opening pool balance. `AbsExcessSpread` is a different,
static card-trust metric in percent. `simulation_field_units(currency)` states
the units of these charted series for a host.

`deal.equity_metrics(market, as_of, purchase_price_pct)` reports the
deal's first equity-seniority class. `invested` is its current balance times the
price, par when omitted. `irr` is the annual XIRR (ACT/365F, decimal) of `-invested`
on `as_of` against every later distribution, interest and principal alike. `moic`
is total distributions over `invested`. `nav_pct` is those distributions discounted
from `as_of` on `deal.discount_curve_id`, as a percent of current balance, and does
not move with the price. `cash_on_cash` is each distribution as an unannualized
decimal share of `invested`. A class that receives nothing has `irr: None` and a true
zero MOIC and NAV. With nothing invested `irr`, `moic` and each `cash_on_cash` share
are `None`, as each divides by `invested`. A deal with no equity
class is a validation error. `equity_metrics_field_units(currency)` (in `results`)
states these units for a host.

`SimulationDiagnostics::to_table()` owns the nineteen-column period export used
by Python `to_dataframe()`. It retains period order and duplicate dates, joins
the first reserve-interest entry matching each payment date, and uses zero for
missing matches. Amounts retain their recorded currency-unit magnitudes without
FX conversion. Empty exports retain the string date column and all eighteen
Float64 columns.

`deal.equity_metrics(market, as_of, purchase_price_pct)` returns
`EquityMetrics { invested, irr, moic, nav_pct, cash_on_cash }` for the residual
class: `−invested` on the valuation date against every projected distribution
(reserve interest routed to equity included), solved with `xirr`.
`unit/diagnostics_tests.rs` checks the coverage record, the IRR and the JSON
round-trip.

Stochastic (multi-path, `pricing::stochastic`): copula-based and
intensity-process defaults, factor-correlated / Richard-Roll /
regime-switching prepayment. Details in
[`pricing/stochastic/README.md`](pricing/stochastic/README.md).

Use deterministic for day-to-day valuation and regulatory reporting; use
stochastic for VaR / expected shortfall, correlation risk, and stress work that
needs a loss distribution.

### Rate conversions

```rust
use finstack_quant_cashflows::builder::{annual_to_monthly, PrepaymentModelSpec};

let smm = annual_to_monthly(0.06)?; // 6% annual CPR -> monthly SMM
let mdr = annual_to_monthly(0.02)?; // 2% annual CDR -> monthly MDR
let smm = PrepaymentModelSpec::psa(1.5)?.smm(30)?;        // 150% PSA at month 30 (capped at 1.0)
```

Use `annual_to_monthly` and `monthly_to_annual` when invalid rates should produce an error; `PrepaymentModelSpec::psa` validates the speed multiplier and caps annual CPR at one. Query monthly mortality with `smm(month)` for positive loan months.

## Metrics

Registered for `InstrumentType::StructuredCredit`:

| Group | `MetricId` |
|-------|-----------|
| Pricing | `Accrued`, `CleanPrice`, `DirtyPrice` in native cash, `CleanPricePct`, `DirtyPricePct` per 100 of positive face at settlement and `WAL` in years |
| Risk | `DurationMac`, `DurationMod`, `Convexity`, `Ytm`, `ZSpread`, `SpreadDuration` |
| Rates | `Dv01`, `BucketedDv01` |
| Credit | `Cs01`, `BucketedCs01` |
| Pool | `WAM`, `CPR`, `CDR`, `CloWarf`, `CloWas` |
| Deal-specific | `CmbsDscr`, `AbsChargeOff`, `AbsCreditEnhancement` |
| Sensitivities | `Recovery01`, `Prepayment01`, `Default01`, `Severity01` |

`Theta` is registered universally by `pricer::STANDARD.metrics()`.

The registry reports `dirty_price` and `clean_price` in settlement currency.
Subtract signed accrued cash from dirty cash to obtain clean cash. Divide
each amount by positive current face and multiply by 100 for
`dirty_price_pct` and `clean_price_pct`. A note at factor 0.5 that is worth
par still quotes at 100. A deal uses the sum of current balances. The
yield and spread solvers take the dirty cash amount directly.

The face is taken at settlement. The projection starts from
`Tranche.current_balance` and, on a payment date, still projects the period
paying that day; that cash belongs to the seller and is excluded from PV, so
the quote face is `current_balance` moved by every principal event
(repayment, write-down, PIK, draw) dated on or before settlement, and
`TrancheMetrics::factor` is that face over the original balance. A seasoned
note valued on its own payment date therefore quotes on its post-payment
face; `equity_metrics` invests on the same basis.

**Metric time basis**: every structured-credit risk metric measures time on
Act/365F (the crate-internal `structured_credit::metrics::METRIC_TIME_BASIS`),
so duration and convexity are quoted
against the same yield unit the bump metrics define their shocks in. Do not
introduce a metric on the discount curve's own day count.

**Yield convention**: a note's `ytm` (`TrancheMetrics::ytm`, the `Ytm`
metric) compounds at the note's coupon frequency and measures time in the
note's own day count, so a par 5% quarterly 30/360 note yields 5.00%; the
`valuations.structured_credit.ytm.v1` extension's `compounding` overrides the
frequency. A note with no current face retains its monetary claims and
reports null per-100 quotes. A note with positive face and zero surviving
cash has a zero dirty quote. Both cases have no yield. `TrancheMetrics::effective_duration` /
`effective_convexity` are EFFECTIVE: the note is re-projected with every discount and forward curve
bumped ±1 bp, so a floater's resets shorten its duration while
`spread_duration` / `spread_convexity` keep the spread-DV01 life; `dm_bp` is
the floater's discount margin to maturity at `target_price_pct`.

`Cs01` measures the signed change in settlement currency when the Z-spread,
on the deal's `quote_compounding`, widens by 1 bp. Both the deal and standalone notes hold their own
projected payments fixed. A clean or dirty quote sets the starting spread.
Unquoted instruments start at zero incremental spread over the model's
discount curve. The registry still requires a quote for `ZSpread` and
`SpreadDuration`. Stochastic valuations do not support this deterministic
spread shock.

`cs01::<instrument_id>` identifies the deal or note that carries the risk.
`bucketed_cs01::<instrument_id>::<tenor>` allocates each payment's contribution
between adjacent standard tenors by time from settlement. These components
sum to the parallel change. There is no separate credit curve to shock.

For a standalone note, `CloWarf` and `CloWas` describe the originating pool.
`DurationMac`, `DurationMod` and `Convexity` use the selected note's payments.

## Market conventions

- **Tranche interest** accrues on each tranche's own `day_count` (typically
  ACT/360) over the deal's payment schedule: every class pays on
  `StructuredCredit::frequency` (business days per `calendar_id`,
  adjusted `ModifiedFollowing` unless `business_day_convention` says
  otherwise). `Tranche::frequency` is the note's quoted coupon frequency and
  sets the compounding of its yield, not a separate payment schedule.
- **Pool interest collections** use asset-level day count when available,
  defaulting to ACT/360 for loans.
- **Coverage tests** use the deal payment frequency for the IC calculation.
- Typical frequencies: ABS monthly, CLO quarterly, CMBS monthly, RMBS monthly.

## Bindings

Instrument collateral is typed in Python: `AssetPool.with_instruments(bonds=,
term_loans=, revolvers=, call_exercise=, put_exercise=, overrides=)` accepts
the typed `Bond`, `TermLoan` and `RevolvingCredit` classes,
`AssetPool.with_reserve(...)` configures the reserve account and its interest
destination, `StructuredCredit.run_simulation(market, as_of).diagnostics`
returns the reserve path and draw funding (`SimulationDiagnostics`) and
`StructuredCredit.price_stochastic(market, as_of, num_paths=, antithetic=, capture=)`
returns a `StochasticPricingResult` with the tranche shares of the draw
option cost and its per-path distribution (`draw_option_cost_dataframe()`).
WASM carries the same fields in the deal JSON.

Structured-credit Monte Carlo requires at least two independent estimators.
The `num_paths` argument and `model_config.mc_paths` count those estimators;
an antithetic estimator averages a mirrored pair, so the result's `num_paths`
reports twice that many simulated scenarios when pairing is enabled. Present-value
sampling uncertainty uses the sample standard deviation divided by the square
root of the independent-estimator count, and a two-sided 95% Student-t interval
with one fewer degree of freedom. These calculations use pair averages when
antithetics are enabled.

Both bindings expose structured credit under their `instruments` namespace:

- **Python** (`finstack_quant.valuations.instruments`): typed
  `StructuredCredit`, `StructuredCreditBuilder` (one setter per settable Rust
  field: credit model specs, `delinquency`, `card`, `coverage_triggers`,
  `coverage_rules`, `call_assumption`, `cleanup_call_decimal`,
  `liquidation_price_pct`, `loss_allocation`,
  `principal_covers_senior_interest`, `waterfall`, `hedge_swaps`, `fees`,
  `waterfall_rules`, `attributes` ...), `AssetPool`
  (`with_assets`, `with_rep_lines`, `with_instruments`, `with_reserve`,
  `with_reinvestment_period`, `with_accounts`), `PoolAsset` (one constructor
  keyword per Rust field, `fixed_rate_bond` / `floating_rate_loan`),
  `RepLine`, `Tranche`, `TrancheBuilder` (`current_balance`,
  `deferred_interest`, `rating`, `pik_enabled`, `non_deferrable`, `oc_trigger`, `ic_trigger`,
  `attributes`), `TrancheStructure`, `CallAssumption`, `CoverageRules`,
  `HedgeSwap`, `Waterfall` (`StructuredCredit.create_waterfall()`
  introspection); deal methods `with_standard_fees`,
  `tranche_cashflows` (`TrancheCashflows`),
  `equity_metrics` (`EquityMetrics`), `run_simulation`
  (`SimulationRun`, whose `.tranches` contains cashflows and `.diagnostics`
  contains the per-period record and coverage-test frame), `price_stochastic`; tranche analytics
  `tranche_metrics` (with the `*_to_call` twins),
  `tranche_oas`, `tranche_discount_margin`,
  `tranche_breakeven_cdr`,
  `tranche_scenario_table` and the result types
  `TrancheMetrics`, `OasResult`, `ScenarioTable`. Generic pricing via
  `price_instrument(...)`. `tests/parity/test_structured_credit_fields.py`
  checks every schema field of the five core types against the getters and
  setters; `tests/test_typed_structured_credit_surface.py` rebuilds the CLO
  regression golden from typed calls alone.
- **WASM** (`valuations.instruments`): `trancheMetrics`
  (its `TrancheMetrics` shape carries the optional `wal_to_call`,
  `z_spread_to_call_bp`, `dm_to_call_bp`), `trancheOas`,
  `trancheDiscountMargin`,
  `trancheBreakevenCdr`,
  `trancheScenarioTable`, plus `priceInstrument` and
  `instrumentCashflows` on the `InstrumentJson::StructuredCredit` envelope.

Deep sub-configs (`WaterfallRules`, the stochastic specs, `DealFees`,
`DelinquencyModel`, `CardPortfolioSpec`, `CoverageTestSpec`,
`CoverageTrigger`, the CMBS `PoolAsset` sub-specs, floating tranche `RateSpec`)
stay dict / JSON sub-fields in Python and everything stays JSON in WASM.

## Verification

```bash
# Structured-credit unit, feature, waterfall-golden and simulation tests
cargo nextest run -p finstack-quant-valuations --test valuations instruments::structured_credit::

# Whole workspace (never `cargo test` — it runs doctests)
mise run rust-test

# Lints
mise run rust-lint
```

The registry JSON is embedded with `include_str!` and parsed at load, so a
malformed or renamed profile fails the tests above rather than silently
defaulting. `python3 scripts/checks/audit_hardcoded_assumptions.py` is a *separate* scan: it reports
hard-coded assumptions elsewhere in the workspace that should move into a
registry — it does not validate this file's contents.

## See also

- [`pricing/stochastic/README.md`](pricing/stochastic/README.md) — stochastic models and pricing modes
- [`../../README.md`](../../README.md) — instrument module map and how to add one
- [`../../../metrics/README.md`](../../../metrics/README.md) — metric ids and calculators
- [`INVARIANTS.md`](../../../../../../INVARIANTS.md) — Decimal/f64, determinism and serde invariants
- [`docs/REFERENCES.md`](../../../../../../docs/REFERENCES.md) — bibliography

### Collection accounts and current-state inputs

The waterfall keeps interest and principal in separate accounts. Fees and coupons
consume interest; principal pays capital or buys replacement collateral. A coverage
cure or acceleration explicitly transfers interest into debt principal. Equity
interest distributions do not retire its loss-absorbing balance. Undistributed cash
carries forward by account and is distributed at termination; a cash trap cannot
extinguish the balance.

Supply current collateral and note balances. For an already-defaulted asset,
`balance` is its defaulted par, `default_date` is its economic default date, and
`recovery_amount` is the outstanding, unreceived claim. Performing collateral excludes
that par. The claim enters the recovery queue once, with payment at the default date
plus the canonical recovery lag. Current note balances must already reflect past
losses; those losses inform cumulative triggers without another write-down.

`pool.reinvestment_period` is the sole reinvestment configuration; it is not
available for instrument-collateral pools. Both `is_active` and its inclusive end
date control purchases. Every note is held flat during the period except those named
in `amortizing_tranches`, which are paid down first; only the principal left after
their paydown is recycled. Principal that cannot be invested stays in the principal
account until eligible placement or the end of the revolving period. Without
`assumptions`, replacements preserve the surviving collateral profile pro rata,
including credit-quality weights, maturities, and level payments. With
`ReinvestmentAssumptions { spread_bp, price_pct, maturity_months, forward_curve_id,
all_in_floor_bp }`, each period's purchases are booked as a synthetic `REINVEST-{n}`
first-lien bullet row (ACT/360, maturity capped at legal final) at the stated
terms, so the replacement spread, price and tenor drive WAS, par build and
excess spread. `max_price_pct` is percent of par; `min_yield` is annual decimal current
yield (coupon divided by price fraction). Floating replacement coupons use the
current projection. No unspecified eligibility filter is assumed.
Without `assumptions`, surviving collateral is replicated pro rata at par.

Tranche coverage triggers retain their first breach date until the cure ratio is
reached. `divert_cash_flow` places a coverage-test position after the tranche's
interest tier and pays the cure from the interest below it;
`trap_excess_spread` holds residual interest until cure; `stop_reinvestment` suspends
purchases; `accelerate_amortization` also uses residual interest to repay debt below
revolving targets. A subsequent breach starts a new breach date. Configure an OC or IC
test either as a tranche trigger or as a deal/waterfall coverage test, avoiding
duplicate definitions of the same test. Removed fields include duplicate reinvestment end dates, expected maturity,
tranche credit-enhancement balances, and consequences without executable parameters.
