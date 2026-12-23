# Structured Credit — Stochastic Pricing

Valuations owns structured-credit calibration presets and the Monte Carlo
orchestration that runs each simulated collateral path through the deal
waterfall. Product-independent default, prepayment, correlation, and
finite-pool copula engines live in
`finstack_quant_models::credit::pool`.

## Module layout

```text
stochastic/
├── calibrations.rs  # registry-backed RMBS/CLO/CMBS/ABS presets
└── pricer/
    ├── config.rs    # pricer configuration and the scenario configuration
    │                # (horizon, specs, seed) it carries
    ├── engine.rs    # path generation plus waterfall orchestration
    └── result.rs    # StochasticPricingResult and TranchePricingResult
```

## Configure a deal

```rust
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_models::credit::pool::{CorrelationStructure, PoolGranularity, StochasticDefaultSpec};
use finstack_quant_models::credit::pool::StochasticPrepaySpec;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCredit;

let mut clo = StructuredCredit::example().expect("example");

// Applies valuation-owned, registry-backed presets for the deal type.
clo.enable_stochastic(PoolGranularity::PerName).expect("valid built-in stochastic defaults");

// Or supply explicit models-owned specifications.
clo.instrument_pricing_overrides.model_config.structured_credit_pool_granularity =
    Some(PoolGranularity::PerName);
clo.credit_model.stochastic_prepay_spec = Some(StochasticPrepaySpec::factor_correlated(
    PrepaymentModelSpec::constant_cpr(0.15).expect("valid CPR"),
    0.40,
    0.25,
));
clo.credit_model.stochastic_default_spec =
    Some(StochasticDefaultSpec::gaussian_copula(0.03, 0.20));
clo.credit_model.correlation_structure =
    Some(CorrelationStructure::sectored(0.30, 0.10).expect("valid correlation"));
```

`StochasticPrepaySpec`, `StochasticDefaultSpec`, `CorrelationStructure`, and
`PoolGranularity` are not re-exported by valuations. Import them from models.

## Pricing

```rust
use finstack_quant_valuations::results::structured_credit::StructuredCreditPricingMode;

let result = clo.price_stochastic_with_mode(
    &market,
    as_of,
    StructuredCreditPricingMode::MonteCarlo {
        num_paths: 25_000, // independent estimators: 50,000 antithetic paths
        antithetic: true,
    },
    None, // no path capture
)?;
```

`StructuredCreditPricingMode::default()` uses 5,000 antithetic estimators (10,000 simulated
paths); `num_paths` always counts independent estimators.
`StochasticPricingResult` and `TranchePricingResult` remain valuation-owned
outputs.

The path seed is fixed by the internal scenario configuration, so repeated
runs and bump-and-reprice sensitivities reuse common random numbers.

Pools of real instruments (`AssetPool::instruments`) price through the same
engine. Each path resolves every name's default from its own hazard curve or
the deal model — through the per-name copula when the default model is a
copula — and advances each stochastic revolver's spread (CIR, market-anchored
on its hazard curve) and utilization (exact OU toward the spread-linked
target) with shocks loaded on the period systematic factor, so draws grow on
the stress paths. The result adds `expected_collateral_draws` (mean funded
draws per path) and `unfunded_draw_path_fraction` (paths on which the reserve
and principal collections could not fund a draw). With zero utilization
volatility, zero spread sensitivity and no default probability every path
reproduces the deterministic instrument pool.

For pools with stochastic revolvers the run also reports the **draw option
cost**. It prices the actual contractual margin and the fair spread on
the same draws and random streams. A tranche's share is its actual present
value less its matched fair-interest present value.
`StochasticPricingResult::draw_option_cost` averages the sum of these
shares over every physical path. Spreads widening after draws make the cost
negative. A pass-through single-revolver pool reproduces the standalone
facility's cost in the absence of credit risk. With credit risk, the
two default models agree only in expectation.

Pass a `CaptureRequest` with `PathRequest::all()` or
`PathRequest::sample(count, seed)` to retain individual outcomes. Read
`draw_option_cost` on the selected rows of `capture.paths.outcomes_table()`.
Without stochastic revolvers each row has a null cost. A contractual margin
equal to the fair spread gives a literal zero.

Direct prices carry `capture` on the stochastic result. Registry prices
expose the same data on the valuation envelope. Each selected scenario records
performing collateral and three cash accounts on payment dates (years on
ACT/365F from valuation), modeled period shocks, realized defaults, recoveries
and coverage decisions. Per-tranche outcomes retain both the actual and matched
fair-interest PV. Cashflows are the payments and negative draws used in
the actual PV. Outcome PVs precede the separate scenario price adjustment.

State requests also retain the evolved systematic standard-normal factor
in `simulation_states`. Its monthly model times run from 1/12 year
after valuation through the last simulated period. Unused padding and
post-redemption months are excluded. The period-level `systematic_z` event
is the normalized aggregate of these monthly values.

At every evaluated call, `call_claims` reports the amount owed and
`deal_call`, `cleanup_call_accepted` or `cleanup_call_declined` reports the
realizable proceeds in deal currency. Cashflow components identify their
source and tranche, including redemptions, reserve interest, account releases
and lagged recoveries. The emission step can precede the contractual payment
date. Each signed payment carries the discount factor used in the tranche
PV calculation.

## Calibration ownership

`calibrations.rs` reads the v1 structured-credit assumption registry and
constructs explicit models-owned specs. RMBS, CLO, CMBS, and ABS preset policy
therefore remains in valuations; models has no dependency on the registry or
on instruments.

## Verification

```bash
mise run rust-test-crate -- finstack-quant-valuations-structured-credit
mise run rust-test-crate -- finstack-quant-models
```

## Deterministic-only inputs

`effective_stochastic_specs` rejects, with a named `Validation` error,
deal inputs the path engines do not model: cumulative-loss and timing default
curves (`DefaultCurve::{CumulativeLoss, Timing}`), month-of-default severity
vectors (`RecoveryModelSpec.severity_vector`) and NPL resolution timelines
(`PoolAsset.liquidation`). Price those deals deterministically; the
deterministic engine and the stochastic one otherwise share `pool_flows`,
the waterfall and every coverage test.
