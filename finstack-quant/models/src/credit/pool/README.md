# Structured-credit pool models

`finstack_quant_models::credit::pool` owns monthly rates and conditional
default kernels. Structured credit selects the eligible balances, calendar,
factor dynamics, recovery method and cash allocation.

## Monthly default and prepayment

Select a `StochasticDefaultSpec` and a `StochasticPrepaySpec` explicitly.
Check both with `build()`. A deterministic default model delegates to the
cashflow curve. A deterministic prepayment election yields `None` so the
caller applies the selected cashflow curve directly.

Applied model months are one-based. On a deterministic original-balance
target, call `target_mdr` with the eligible fraction of original exposure.
Conditional curves use `conditional_mdr` without this fraction. A default
shock acts on a monthly default rate and requires a monthly cap. A
prepayment shock acts on annual CPR before conversion to monthly SMM.
Both use the same standardized factor in a pool simulation.

```rust
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec};
use finstack_quant_models::credit::pool::{StochasticDefaultSpec, StochasticPrepaySpec};

let prepay = StochasticPrepaySpec::factor_correlated(
    PrepaymentModelSpec::constant_cpr(0.12)?,
    0.4,
);
let default = StochasticDefaultSpec::factor_correlated(
    DefaultModelSpec::constant_cdr(0.03)?,
    0.5,
    0.3,
);
let factor = [-1.0];
if let Some(model) = prepay.build()? {
    let smm = model.conditional_smm(1, &factor, 0.05, 1.0)?;
    assert!(smm > 0.0);
}
let mdr = default.build()?.conditional_mdr(1, &factor)?;
assert!(mdr > 0.0);
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Conditional states and expectations

A `RegimeSwitching` request specifies `RegimeInitialization`. An observed
Low or High regime supplies the prior state. Age-only initialization
assumes Low at origination and no conditioning on pool survival. Request
one independent uniform only where `needs_initial_draw` or
`needs_transition_draw` is true. Advance one month at a time with
`sample_smm`. `expected_next_smm` averages transitions from the carried
state. `expected_smm` gives the low-origin age reference.

For `RefinancingBurnout`, `expected_refinancing_smm` holds the market
rate and remaining propensity fixed. Feedback uses `expected_smm` at
the pool coupon with unit propensity. Nontrivial integrations require
`MonthlyControls`. Inspect the omitted mass, interior estimator and
evaluation count on the returned `MonthlyEstimate`.

## Period defaults

Choose `PoolGranularity::PerName` for realized name events or
`PoolGranularity::ConditionalFraction` for conditional probabilities.
`PerNameCopulaDefault` prepares each period's shared mixing state once.
The product assigns idiosyncratic draws to original asset identities.
`CorrelationStructure` preserves flat, sectored or labelled matrix inputs.
A matrix requires an explicit PSD pivot tolerance in `[0,1)`. Shocks retain that threshold and validate the entire candidate.
A route requiring a single pair coefficient accepts only an explicit
flat structure.
