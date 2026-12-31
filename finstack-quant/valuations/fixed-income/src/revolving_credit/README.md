# Revolving Credit Facility

Corporate revolving credit facilities (revolvers) with deterministic or
stochastic utilization, fixed or floating base rates, tiered fees, and optional
hazard-curve survival weighting. A single cashflow engine drives both modes so
deterministic and stochastic pricing cannot drift apart.

Where [`term_loan`](../term_loan/) has a funded balance and a draw calendar, a
revolver has a commitment that is drawn and repaid over its life, with fees on
both the drawn and the undrawn portion.

## Public surface

Import path:
`finstack_quant_valuations::instruments::fixed_income::revolving_credit`
(`RevolvingCredit` is also re-exported at
`finstack_quant_valuations::instruments`).

| Item | Purpose |
|------|---------|
| `RevolvingCredit` | The instrument. Build with `RevolvingCredit::builder()` or start from `RevolvingCredit::example()`. Use `Instrument::price_with_metrics` with capture options for Monte Carlo paths and `CashflowScheduleSource::raw_cashflow_schedule` for the contractual or path-averaged schedule. |
| `RateSpec` | The cashflows `finstack_quant_cashflows::builder::RateSpec`: `Fixed { rate }` (decimal) or `Floating(FloatingRateSpec)` (floors, caps, gearing, reset lag). |
| `RevolvingCreditFees` | `upfront_fee`, `commitment_fee_tiers`, `usage_fee_tiers`, `facility_fee_bp`. Helper: `flat(..)`. |
| `DrawRepaySpec`, `DrawRepayEvent` | `Deterministic(Vec<DrawRepayEvent>)` or `Stochastic(Box<StochasticUtilizationSpec>)`. |
| `CommitmentStep`, `MarginStep`, `FeeStep` (from `loan_terms`) | Dated commitment, margin and fee changes; see "Dated terms". |
| `LetterOfCreditSpec`, `LcEvent` (from `loan_terms`) | LC sublimit, outstanding face, issuances/expiries, LC and fronting fees, LC draw at default. |
| `UpfrontFee`, `ScheduledFee`, `OidEirSpec` (from `loan_terms`) | Upfront fee as amount or percentage, dated fixed fees, effective-rate reporting switch. |
| `StochasticUtilizationSpec`, `UtilizationProcess` | Utilization process and optional `McConfig`. |
| `RevolvingCreditMcRun` | Estimator count, derived seed and antithetic flag resolved from `instrument_pricing_overrides.model_config`. |
| `McConfig`, `CreditSpreadProcessSpec`, `InterestRateProcessSpec` | Optional multi-factor dynamics: correlation matrix, credit-spread and short-rate processes. |
| `ValuationDetails::RevolvingCredit` | Full-run PV and draw option cost estimates, available even when capture is disabled. |
| `cashflow_engine::{PathAwareCashflowSchedule, ThreeFactorPathData}` | Cashflow schedule carrying the simulated factor path. |
| `INTERPOLATION_TOLERANCE`, `MAX_RECOVERY_RATE`, `MC_CLOCK_DAY_COUNT` | Module numerical constants; the last is the ACT/365F Monte Carlo clock. |

Note that `pricer` and `types` are `pub(crate)` submodules — import the names
above from the module root, not from `revolving_credit::types::…`.

## Module layout

```
revolving_credit/
├── mod.rs                # re-exports, numerical constants, module overview
├── types.rs              # RevolvingCredit, fees, rate/draw specs, MC config, Instrument impl
├── cashflow_engine.rs    # single engine for both deterministic and path-driven schedules
├── utils.rs              # calendar-aware schedules, reset dates, floating projection, balance evolution
├── pricing/
│   ├── unified.rs                    # RevolvingCreditPricer: registry entry, mode dispatch
│   ├── path_pricing.rs               # single-path PV: discounting, survival, default leg (recovery + LEQ)
│   ├── stochastic.rs                 # MC orchestration, statistics, expected cashflows
│   ├── components.rs                 # upfront-fee PV
│   ├── path_generator.rs             # 3-factor path generation (Philox, optional antithetic)
└── metrics/              # utilization_rate, available_capacity, weighted_average_cost, CS01
```

## Construction

```rust
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
    DrawRepayEvent, DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::money::Money;
use time::macros::date;

let facility = RevolvingCredit::builder()
    .id("RC-001".into())
    .commitment(Money::new(10_000_000.0, Currency::USD)?)
    .drawn(Money::new(5_000_000.0, Currency::USD)?)
    .issue_date(date!(2025 - 01 - 01))
    .maturity(date!(2028 - 01 - 01))
    .rate(RateSpec::Fixed { rate: 0.05 })
    .day_count(DayCount::Act360)
    .frequency(Tenor::quarterly())
    .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0)?)   // commitment / usage / facility, bp
    .draw_repay_spec(DrawRepaySpec::Deterministic(vec![
        DrawRepayEvent {
            date: date!(2025 - 03 - 01),
            amount: Money::new(1_000_000.0, Currency::USD)?,
            is_draw: true,
        },
        DrawRepayEvent {
            date: date!(2025 - 06 - 01),
            amount: Money::new(500_000.0, Currency::USD)?,
            is_draw: false,
        },
    ]))
    .discount_curve_id("USD-OIS".into())
    // Optional credit inputs:
    // .credit_curve_id("BORROWER-HZ".into())
    .recovery_rate(0.4)
    .build()?;
```

Notes that bite:

- Builder setters follow the **field names**: `maturity` (not `maturity_date`),
  `frequency` (not `payment_frequency`).
- `RateSpec::Floating` is a **tuple variant** wrapping the canonical
  `finstack_quant_cashflows::builder::FloatingRateSpec` — not a struct variant
  with `forward_curve_id` / `spread_bp` fields.
- `RevolvingCreditFees::flat` returns `Result` (non-finite bp are rejected).
- `recovery_rate` is required and must be a finite decimal in `[0, 1]`.
- Schedule conventions are typed fields: `business_day_convention` (default
  Modified Following, payment dates only), `calendar_id` (`None` = weekends
  only; an unknown id fails validation), `payment_lag_days` and
  `settlement_days` (quote metrics only). Attributes metadata is never read
  by the schedule builders.
- `drawn` is the balance at the **simulation anchor**, the later of the
  commitment date and the valuation date, in both modes. Deterministic
  draw/repay events describe the future only; an event dated on or before the
  anchor is rejected by the cashflow engine. The accrual period containing the
  valuation date accrues on the anchor balance from its accrual start.
- `leq` (loan-equivalent exposure, Basel CCF) is the fraction of the undrawn
  commitment assumed drawn at default, in `[0, 1]`; it defaults to `0.0`. A
  positive `leq` (or LC `leq`) needs a default model: the standalone pricer
  rejects it without a `credit_curve_id` or a moving stochastic spread
  process, because the draw at default would be silently inert. Inside a
  structured-credit pool the deal model supplies default probabilities.
- A facility `credit_curve_id` on a stochastic facility requires a
  `CreditSpreadProcessSpec::MarketAnchored` process on that same curve (the
  synthesized default already is). An explicit `Cir`/`Constant` process
  ignores the curve, so hazard CS01 would silently report zero; `validate()`
  rejects the combination.
- `model_config.mc_paths` requires at least two independent estimators;
  `model_config.mc_antithetic` controls paired Philox paths.

## Cashflow engine and sign conventions

Lender perspective:

- Principal draws are negative (capital deployed).
- Principal repayments are positive.
- Interest and every fee are positive, posted at period end.

**Deterministic mode** slices each period around intra-period draw/repay
events, accrues interest and fees on the exact drawn balance in each sub-period,
and posts principal on the contractual event dates.

**Stochastic mode** consumes simulated factor paths observed on the
facility's observation grid of accrual boundaries, resets, contractual
steps and delayed payments.
Accruals use the average of start and end utilization; the matching principal
delta is posted at the **midpoint of the simulated interval** (`[period start,
period end]`, or `[as_of, period end]` for the period containing the valuation
date), which is the unbiased timing for a change occurring uniformly within the
interval and keeps the funding leg consistent with the average-utilization
accrual. Outstanding principal retires at legal maturity and settles on
the adjusted payment date. Term-index coupons are
re-fixed at every reset date inside the period, so a reset frequency shorter
than the payment frequency is honoured in both engines.

For a stochastic facility `CashflowScheduleSource::raw_cashflow_schedule` (and
therefore theta carry and the JSON cashflow exporters) returns the **expected
schedule**: the per-path schedules averaged flow by flow, which is well
defined because every path books its flows on the same dates.

Same-date flow ordering is deterministic: interest/reset → fees →
amortization/PIK → notional.

Both modes emit a `CashFlowSchedule`, so metrics and exporters see one shape.

### Dated terms: commitment, margin and fee steps

Three schedules, all optional and all shared with `TermLoan` through
`instruments::fixed_income::loan_terms`, let a term sheet be entered without
custom code:

- `commitment_steps: Vec<CommitmentStep { date, amount, reduction_fee_bp }>` — the
  commitment in force from each date (amortizing commitments, availability
  expiries, accordions). Utilization is always drawn over the commitment in
  force, so a stochastic facility books the implied principal at a step. A
  step down pays the one-off `reduction_fee_bp` on the reduced amount on the step date. The drawn
  balance must never exceed the commitment in force: the analyst dates the
  repayment.
- `margin_steps: Vec<MarginStep { date, delta_bp }>` — cumulative shifts of
  the floating spread or the fixed rate: leverage or ratings grids the
  analyst has forecast, scheduled step-ups, default-rate margins.
- `fees.steps: Vec<FeeStep { date, commitment_delta_bp, usage_delta_bp,
  facility_delta_bp }>` — cumulative shifts of every tier of the named fee.

Both engines slice accrual on every step date, so a step inside an accrual
period is exact. After a `term_out` conversion the loan follows the term-loan
rule instead: a margin step applies from the first coupon period starting on or
after its date, and no coupon date moves. `commitment_at(date)`, `margin_delta_bp_at(date)` and
`fees.deltas_at(date)` expose the terms in force.

A leverage grid recipe: forecast the covenant ratio per test date, map each
ratio to the grid margin, and enter one `MarginStep` per date the mapped
margin changes (`delta_bp` = new margin − previous margin).

### Letters of credit

`lc: Option<LetterOfCreditSpec { sublimit, outstanding, events, fee_bp,
fronting_fee_bp, leq }>` models an LC sublimit. Outstanding letters of credit
reduce availability and the commitment-fee base, count as usage for fee
tiers, accrue the LC fee (`fee_bp`, or the floating margin including margin
steps when unset; a fixed-rate facility must set it) plus the fronting fee,
and enter the default leg as `leq × LC` funded at par and recovered at the
facility recovery rate. `outstanding` is the LC face at the simulation
anchor; `events` are future issuances and expiries. LC usage is deterministic
in both modes, and the utilization process is capped at `1 − LC(t) / C(t)`.
The fees are emitted as `CFKind::LcFee` and `CFKind::FrontingFee`.

### Upfront fee, scheduled fees and the effective rate

`fees.upfront_fee` is `UpfrontFee::Amount(Money)` or
`UpfrontFee::FractionOfCommitment(0.02)`, paid on the commitment date; it enters
the present value only while that date lies after the valuation date.
`scheduled_fees: Vec<ScheduledFee { date, amount }>` are dated fixed fees
(amendment, waiver, extension, consent) emitted as `CFKind::Fee`.
`EffectiveInterestAdjustment` reports the origination effective interest
rate (`oid_eir_rate`, the XIRR of the full flow set from the commitment date
including the upfront fee and, unless `oid_eir.include_fees` is false, every
running fee) with the dated `effective_interest_adjustment` and
`oid_eir_carrying_value` series.

### Recipes for customized deals

No new fields are needed for these; each is a combination of the schedules
above and is pinned by an executed test in
`fixed-income/tests/revolving_credit/analyst_coverage.rs`:

- **Term-out**: a `CommitmentStep` to the drawn balance on the term-out date
  (availability ends, commitment fee stops) plus dated repayments for the
  amortization.
- **Clean-down**: a repayment event into the clean-down window and a redraw
  event out of it; the balance, interest and usage fee are zero inside the
  window while the commitment fee runs on the full commitment.
- **Extension**: move `maturity` and add the extension fee as a
  `ScheduledFee` on the extension date.
- **Default margin**: a `MarginStep` on the default date (and one back on
  the cure date).
- **Amendment or waiver fee**: a `ScheduledFee`.

### Fee math

For a sub-period `[t_i, t_{i+1}]` with accrual factor `dt`, commitment `C` and
drawn balance `B`:

```text
interest (fixed)    = B * r * dt
interest (floating) = B * (max(index, floor) + margin) * dt
commitment fee      = (C - B) * commitment_bp * 1e-4 * dt
usage fee           = B       * usage_bp      * 1e-4 * dt
facility fee        = C       * facility_bp   * 1e-4 * dt
```

Tiered fees select the highest tier whose threshold is at or below the current
utilization. Fee tiers must be sorted by threshold ascending — `validate()`
enforces it.

### Survival weighting and the default leg

```text
PV = Σ_i CF_i * DF(t_i) * SP(t_i)
   + Σ_k PD(t_{k-1}, t_k) * DF(t_k) * [ R * E_drawn(t_k) + LEQ * U(t_k) * (R − 1) ]
   + PV(upfront fee)
```

The second line is the default leg on a monthly-or-finer grid: recovery `R` on
the drawn balance `E_drawn`, plus the loan-equivalent draw `LEQ · U` of the
undrawn commitment `U`, which the lender funds at par and recovers at `R`.

- With `credit_curve_id` and no path data, `SP(t)` comes from the hazard curve
  at each cashflow date.
- On a stochastic credit path, recovery must be below 100% to map spread to hazard via
  `λ_t ≈ s_t / (1 − R)`, integrated cumulatively with linear interpolation
  between grid points to give `SP(t) = exp(−∫λ)`. Survival extends through
  the last contractual payment, including any settlement lag. Recovery
  exposure ends at legal maturity.

## Stochastic utilization

```rust
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
    DrawRepaySpec, StochasticUtilizationSpec, UtilizationProcess,
};

let stochastic = DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
    utilization_process: UtilizationProcess::MeanReverting {
        theta: 0.5,
        kappa: 1.0,
        sigma: 0.15,
        spread_sensitivity: 0.0, // > 0 links the target to the simulated spread
    },
    mc_config: None,     // Some(McConfig { .. }) enables rate and credit dynamics
}));
```

Sampling is a pricing setting on `instrument_pricing_overrides.model_config`:
`mc_paths` independent estimators (default 10,000 from the
`rust.revolving_credit` block of the pricer-defaults registry), `mc_antithetic`
(default `false`; each estimator then simulates a mirrored pair of paths) and
`mc_seed_scenario` (the seed label).

Factors, when `McConfig` is supplied:

- **Utilization** — clamped Ornstein-Uhlenbeck. Each step uses the exact OU
  transition and is then clamped to `[0, 1]`. Keep the stationary standard
  deviation `sigma / sqrt(2 * kappa)` small relative to the distance from
  `theta` to the nearest boundary, or the clamp biases the simulated mean
  toward the interior. With `spread_sensitivity` β > 0 the target follows the
  simulated spread, `θ(t) = clamp(theta + β · (s(t)/s(0) − 1), 0, 1)`:
  a borrower whose spread doubles draws toward `theta + β`. This is the
  "draw on spread level" channel, on top of the shock correlation below; it
  requires a positive initial spread for nonzero sensitivity. Zero `sigma`
  preserves deterministic reversion and the opening spread response.
- **Rate** — fixed facilities retain the contract level. Floating facilities use
  dated index forwards unless `InterestRateProcessSpec::HullWhite1F` is set.
  The fitted model reads the initial short rate and shift from the discount
  curve, including at zero volatility. Its joint endpoint and integral draw
  uses the correlated rate normal and an independent fourth bank normal.
- **Credit spread** — `CreditSpreadProcessSpec::{Cir, Constant, MarketAnchored}`.
  `MarketAnchored` requires an ACT/365F hazard curve and a simulation
  anchor strictly before legal maturity. The initial spread
  uses the intensity immediately after the anchor, including at a curve
  knot. The mean level uses integrated hazard over the forward window.

Correlation across the three factors comes from `McConfig::correlation_matrix`
(3×3, symmetric, positive semi-definite) or from the
`util_credit_corr` shortcut, which builds
`[[1, 0, ρ], [0, 1, 0], [ρ, 0, 1]]`.

**Adverse selection by default**: when the facility carries a hazard curve and
no explicit `McConfig` is supplied, the synthesized config uses a positive
utilization–credit correlation and a genuinely stochastic credit spread, so
spread up ⇒ utilization up ⇒ higher exposure at default. Pass an explicit
`McConfig` with `util_credit_corr: Some(0.0)` to disable it.

The seed is `derive_seed(facility_id, mc_seed_scenario)` (label `"base"`
when unset). Bump-and-reprice sensitivities reuse common random numbers
on matching grids and draw layouts. Sampling error remains.

**Clock**: simulation time, pathwise survival and the pathwise bank account run
on the ACT/365F model clock (`MC_CLOCK_DAY_COUNT`), the clock the rate and
credit processes are calibrated on; interest and fee accrual keep the
facility's `day_count`. Seasoned facilities simulate from the valuation date
with `drawn` as the known t₀ state, the same anchor balance the
deterministic engine starts from.

## Pricing

`RevolvingCreditPricer` is registered under both `ModelKey::Discounting` and
`ModelKey::MonteCarloThreeFactor` (utilization, short rate, credit spread) in
[`../family.rs`](../family.rs) (`FIXED_INCOME`):

| Mode | Behavior |
|------|----------|
| Deterministic | Single schedule, discounted and survival-weighted. |
| Monte Carlo | Path generation, per-path deterministic pricing, MC aggregation; PV is the mean estimate. |

`Instrument::value(&market, as_of)` picks the mode from `draw_repay_spec`
(`Deterministic` vs `Stochastic`) rather than from the requested model key, so a
stochastic facility has one canonical value regardless of which public entry
point invokes it. Setting `attributes.meta["pricing_model"]` to a `ModelKey`
string routes through the registry instead.

For per-path detail, request capture on the base valuation.

```rust
use finstack_quant_models::capture::{CaptureRequest, PathRequest};
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::results::ValuationDetails;

let options = PricingOptions::default().with_capture(CaptureRequest {
    paths: Some(PathRequest::all()),
    tree: None,
});
let result = facility.price_with_metrics(&market, as_of, &[], options)?;
if let Some(ValuationDetails::RevolvingCredit(details)) = result.details {
    let mean_pv = details.pv.mean;
    let option_cost = details.draw_spread_attribution.mean;
}
if let Some(paths) = result.capture.and_then(|data| data.paths) {
    let outcomes = paths.outcomes_table()?;
    let observations = paths.points_table()?;
    let simulation = paths.simulation_table()?;
    let cashflows = paths.cashflows_table()?;
}
```

Each retained path contains the full typed schedule and dated discount
factors when fitted rates apply. The three coordinates follow contractual
observation dates, including term resets, with ACT/365F times measured
from commitment. When state capture is enabled, `simulation_times` starts
at zero on the valuation date (`paths.as_of`). Each row of
`simulation_states` follows `paths.simulation_factors` and records the
actual utilization, rate and spread at each refined model knot. For
seasoned facilities the contractual series still includes past reset
dates. These rows do not represent simulated history.

Path parameters include `model_days_per_year` (365 on ACT/365F) and
`normals_per_step` (three latent normals plus an independent fourth for
the fitted rate integral, even at zero volatility). The three correlated
coordinates follow utilization, rate and spread order.
The `rate_type` parameter identifies a fixed rate (0), Hull–White (1)
or a deterministic forward curve (2). Fitted Hull–White reports the
curve-implied `rate_initial`, `rate_kappa` in inverse years and
`rate_sigma` in annualized decimal rate units.

For a smaller reproducible chart, use
`PathRequest::sample(20, 42)` on a run with at least 20 physical paths.
`RevolvingCreditPricer::price_single_path` accepts a borrowed
`PathAwareCashflowSchedule` and returns the PV and draw cost in commitment
currency. The caller retains all original schedule and factor data.

**Draw option cost.** Each simulated draw `ΔD` at observation `t_d` is a
forward loan to maturity at the contractual margin against the path's fair
spread. The fair spread is anchored to the margin at the valuation date,
`fair(t_d) = margin + (s(t_d) − s(t₀))`, so a private-credit margin that
carries illiquidity and funding premia over a CDS-style spread does not bias
the cost; only spread changes since the valuation date count. The draw is
worth `−ΔD · (s(t_d) − s(t₀)) · A(t_d, T)` to the lender, with `A` the risky
annuity of the remaining accrual periods on the path (`Σ DF · SP · dt`).
`CapturedPath::draw_option_cost` sums the path's draws,
`RevolvingCreditValuationDetails::draw_spread_attribution` is the antithetic-aware Monte
Carlo estimate, and `MetricId::custom("draw_spread_attribution")` reports its mean.
The cost is negative when the spread has widened since the valuation date,
the opportunity cost the lender bears on fixed-margin commitments; any
constant spread process gives exactly zero. Loan-equivalent draws at default
are priced in the default leg, not here.

### Rate conventions

Fixed rates are annual decimal strings. Floating facilities select simple term
or overnight compounding explicitly. A term facility sets its independent
reset cadence in the facility-level `reset_frequency` field. Omitting it gives
one reset per payment period. One term observation applies to every coupon
covered by its reset. Registered indices determine their own deposit tenor.
For a custom variable-term index the deposit runs to the next reset.

Overnight coupons explicitly select daily or period index bounds. Daily bounds
clamp each observation before compounding and period bounds clamp the completed
index once. Gearing, spread and all-in bounds then determine the annual rate.

## Metrics

Registered for `InstrumentType::RevolvingCredit` in `metrics/mod.rs`:

| `MetricId` | Meaning |
|-----------|---------|
| `Dv01`, `BucketedDv01` | Parallel and key-rate curve risk |
| `Cs01`, `BucketedCs01` | Par-spread rebootstrap CS01 with a replayable credit curve; direct hazard-rate bump with an analyst-built (knot) curve; z-spread CS01 without a credit curve, which sees the undrawn commitment only through its fee annuity |
| `custom("exposure_at_default")` | Drawn + `leq` × undrawn + LC `leq` × LC face on the valuation date |
| `custom("expected_loss")` | Value removed by the default model: PV without the credit curve and contingent draws less the base PV (`0` without a credit curve) |
| `custom("utilization_rate")` | Drawn / commitment at the valuation date |
| `custom("available_capacity")` | Commitment − drawn |
| `custom("weighted_average_cost")` | Approximate all-in cost of the facility |
| `custom("draw_spread_attribution")` | Monte Carlo mean draw spread attribution of a stochastic facility (`0` for deterministic schedules) |
| `DiscountMargin` | Floating facilities: constant spread over the discount curve repricing the settlement schedule to the quoted clean price on the drawn balance plus accrued (LSTA), else to the model value; decimal |
| `custom("price_from_dm")` | Clean price per 100 of the drawn balance at settlement implied by `market_quotes.quoted_discount_margin` (decimal) |
| `Ytm` | IRR of the holder-view flows after settlement against the quoted or model price, on the facility day count |
| `AllInRate` | Running cash cost: interest plus every fee after the valuation date over the time-weighted drawn balance |
| `custom("accrued_interest")` | Cash interest accrued to the settlement date, in the facility currency |
| `OidEirRate` | Origination effective interest rate, decimal; one solve shared with `effective_interest_adjustment` |
| `EffectiveInterestAdjustment` | Total effective interest adjustment (EIR amortization); stores `oid_eir_rate` and the dated amortization and carrying-value series |

`Theta` is registered universally by `pricer::STANDARD.metrics()`.

## Bindings

- **Python**: the typed `finstack_quant.valuations.instruments.RevolvingCredit`
  class (`builder()`, `example()`, `from_json` / `to_json` / `to_dict`,
  one getter per Rust field, `raw_cashflow_schedule(market, as_of)` returning a
  `CashFlowSchedule`). Pass `extras={"capture":{"paths":{"mode":"all"}}}`
  when pricing to access `result.capture.paths`. Instances are accepted by
  `price_instrument`, `instrument_cashflows` and
  `AssetPool.with_instruments`.
- **WASM**: the JSON-first `valuations.instruments.RevolvingCredit` class
  (`fromJson`, `example`, `toJson`, `id`); price with
  `valuations.instruments.priceInstrument` and the other generic entry points.

Notebooks:
[`revolvers.ipynb`](../../../../../../finstack-quant-py/examples/notebooks/02_pricing/credit/revolvers.ipynb)
and, for pools of facilities tranched into notes,
[`loan_pool_tranching.ipynb`](../../../../../../finstack-quant-py/examples/notebooks/02_pricing/structured/loan_pool_tranching.ipynb).

## Limitations

- CSA/funding adjustments are external; discounting is curve-driven with no
  embedded FVA/CVA/DVA.
- Covenant modeling is out of scope here — see `finstack-quant-covenants`.
- Single currency per facility throughout the lifecycle.
- No PIK or amortization on the revolver itself; those belong to
  [`../term_loan/`](../term_loan/).
- No ABR or prime sub-tranche: a facility accrues on one base rate. Model a
  mixed borrowing as two facilities.
- No borrowing base: availability is the commitment schedule, not a
  collateral formula. Encode a forecast borrowing base as commitment steps.
- Extension options are not priced as options: model the exercised or the
  unexercised contract, not the choice.

## Verification

```bash
# Revolving-credit unit + integration tests (incl. deterministic/MC parity)
cargo nextest run -p finstack-quant-valuations --test valuations instruments::revolving_credit::

# Whole workspace (never `cargo test` — it runs doctests)
mise run rust-test

# Lints
mise run rust-lint
```

`tests/instruments/revolving_credit/revolving_credit_parity.rs` asserts that a
zero-volatility stochastic configuration reproduces the deterministic PV;
`revolving_credit_properties.rs` covers utilization bounds, undrawn arithmetic,
event/balance consistency, cashflow ordering and fee non-negativity.

## See also

- [`../../README.md`](../../README.md) — instrument module map and how to add one
- [`../term_loan/README.md`](../term_loan/README.md) — the funded-balance sibling
- [`INVARIANTS.md`](../../../../../../INVARIANTS.md) — Decimal/f64, determinism and serde invariants
