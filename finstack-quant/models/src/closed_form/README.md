# models::closed_form

Closed-form and semi-analytical pricing formulas for European-style options:
Black-Scholes/Garman-Kohlhagen vanillas and Greeks, Asian, barrier, lookback,
quanto, and Heston Fourier pricing. Every formula carries an academic citation
in its module doc comment.

The module serves two roles:

1. Production pricing where an analytical solution exists and is appropriate.
2. Reference values against which the Monte Carlo, tree, and PDE engines are
   validated.

## Position in the stack

Within the crate, `closed_form` owns the Black-family `d1`/`d2` helpers
(`closed_form::{d1_d2, d1_d2_black76}`, in [`black.rs`](black.rs)) and uses
`crate::types::OptionType` on every call/put-selecting entry point. From core it uses `math::special_functions`
(`norm_cdf`, `norm_pdf`), `math::summation::NeumaierAccumulator`,
`math` special functions and neutral types such as `BarrierType`. Black and
Bachelier pricing formulas are owned directly by this module.

The functions take prepared inputs. The valuation owner supplies market
data, fixing schedules, forwards and discount factors.

Consumed by `valuations::instruments` — `equity/equity_option`,
`equity/variance_swap`, `exotics/{asian,barrier,lookback}_option`,
`fx/fx_barrier_option`, `fx/quanto_option`, and the shared
`instruments::pricing` helpers — by `models::pde` as a convergence anchor, and
by the Python and WASM bindings.

## Layout

| File | Contents |
|------|----------|
| [`mod.rs`](mod.rs) | The `closed_form::` facade (children are private) and module-level references |
| [`black.rs`](black.rs) | `d1_d2`, `d1_d2_black76`, unit-annuity Black-76 price and Greeks kernels |
| [`bachelier.rs`](bachelier.rs) | Unit Bachelier premium and Greeks kernels |
| [`vanilla.rs`](vanilla.rs) | Black-Scholes/Garman-Kohlhagen price, Greeks, payoff and finiteness guards |
| [`delta_hedge.rs`](delta_hedge.rs) | Dated ledger of a financed delta hedge, over `bs_price` and `bs_greeks` |
| [`forward.rs`](forward.rs) | Checked Black-76, shifted Black and Bachelier premiums and Greeks |
| [`asian.rs`](asian.rs) | Discrete Asian options with observed levels, projected forwards and payment discount |
| [`barrier/`](barrier/) | All eight continuously monitored barrier types, touch probabilities, rebates |
| [`lookback.rs`](lookback.rs) | Fixed- and floating-strike lookbacks |
| [`quanto.rs`](quanto.rs) | Cross-currency drift-adjusted vanillas |
| [`heston/`](heston/) | Heston stochastic volatility via Gil-Pelaez Fourier inversion |
| [`implied_vol.rs`](implied_vol.rs) | Bounded annual-volatility inversion and premium replay |
| [`calculation.rs`](calculation.rs) | Model selection, solve requests and checked option results |
| [`dispatch.rs`](dispatch.rs) | Host selector parsing for barrier and lookback models |

The scalar and batch Black-Scholes functions in `vanilla.rs` share the same
pricing and Greek formulas. Batches precompute discount factors, drift and
volatility terms once, then evaluate one spot and strike pair per row.
A singleton broadcasts and an omitted axis uses its market value.

## Black-Scholes / Garman-Kohlhagen (`vanilla.rs`)

```text
C = S·e^(-qT)·N(d₁) - K·e^(-rT)·N(d₂)
P = K·e^(-rT)·N(-d₂) - S·e^(-qT)·N(-d₁)

d₁ = [ln(S/K) + (r - q + σ²/2)T] / (σ√T)
d₂ = d₁ - σ√T
```

| Item | Signature sketch |
|------|------------------|
| `bs_price` | `(&OptionMarketParams) -> Result<f64>` |
| `bs_price_many` | `(market, spots, strikes) -> Result<Vec<f64>>` |
| `bs_greeks` | `(&OptionMarketParams, theta_days_per_year) -> Result<Option<BsGreeks>>` |
| `bs_greeks_many` | `(market, spots, strikes, theta_days_per_year) -> Result<Vec<Option<BsGreeks>>>` |
| `vanilla_expiry_payoff` | `(spot, strike, OptionType) -> Result<f64>` |
| `checked_closed_form_value` | `(value, what) -> Result<f64>` — the shared finiteness guard |

`BsGreeks` carries `delta`, `gamma`, `vega`, `theta`, `rho_r` (domestic /
risk-free) and `rho_q` (dividend yield or foreign rate), so the same struct
serves equity and FX. At zero expiry or volatility the price remains defined
and the Greek bundle is `None`. `is_valid()` checks that gamma and vega
are strictly positive, that delta and domestic rho have matching nonzero
signs and that foreign rho has the opposite sign. The true delta bound
`|Δ| ≤ e^{−qT}` can exceed one under negative carry.

Both Greek entry points reject nonfinite or nonpositive `theta_days_per_year`.

References: Black & Scholes (1973); Merton (1973); Garman & Kohlhagen (1983).

## Delta-hedge ledger (`delta_hedge.rs`)

`delta_hedge(market, quantity, as_of, closes) -> Result<DeltaHedgeLedger>` runs a
long or short option and its share hedge through dated closing levels. One cash
account earns simple interest at the option's rate, the shares earn the dividend
yield, and the hedge is rebalanced at each close with volatility held at its
opening value. On every row `cash + shares × spot + quantity × option_value` is
the cumulative P&L.

## Asian options (`asian.rs`)

`asian_option_price(&AsianPriceParams)` prices an equally weighted discrete
average per unit of quantity. Supply the call or put direction, averaging
method, positive strike, nonnegative annual decimal volatility, observed
levels and projected `(time, forward)` rows. At least one fixing is required.
Times are positive model-year fractions in nondecreasing order through
`payment_time`. Ties share a Brownian shock and retain every observation.
Each forward is a positive expected fixing level under the payment measure.
The caller supplies a positive `payment_df`, applied once at settlement.

For example, one observed fixing of 100 and a projected level of 110 at zero
volatility give an arithmetic average of 105. A call struck at 103 with a
payment discount factor of 0.98 is worth 1.96.

**Geometric averaging.** Observed levels must be positive. For `N` total
observations, let `Δt_i` run from the previous projected time (initially zero)
to projected time `t_i`. Let `w_i` be the number of projections from row `i`
onward divided by `N`. The Gaussian log law gives an exact Black expectation
using the following moments.

```text
Var[ln G] = σ² Σᵢ Δtᵢ wᵢ²
ln E[G]   = (Σⱼ ln Hⱼ + Σᵢ ln Fᵢ)/N − (σ²/2) Σᵢ Δtᵢ wᵢ (1−wᵢ)
```

**Arithmetic averaging.** Observed levels may be signed. Their contribution
`Σ H_j/N` reduces the strike to `K*`. Match the future contribution to a
lognormal with mean `M = Σ F_i/N`. Using `a_i = F_i / Σ F_j`, the relative
variance and fitted log variance are

```text
R = Σᵢ aᵢ (aᵢ + 2 Σⱼ>ᵢ aⱼ) expm1(σ² tᵢ)
v = log1p(R)
```

For `K* ≤ 0`, a call pays the discounted `M − K*` in expectation and a put
is worth zero. The two-moment approximation is exact for one shared future
time. It is generally approximate for distinct stochastic times. Fully
observed contracts and zero volatility give discounted intrinsic on the
realized or deterministic average. A single projected fixing with no history
reduces both methods to the corresponding discounted vanilla option.

See [MODELS-ANALYTIC-04](../../../../docs/decisions/financial/models-analytic/asian-moments.md),
Kemna & Vorst (1990) and Turnbull & Wakeman (1991).

## Barrier options (`barrier/pricing.rs`)

Reiner-Rubinstein continuous-monitoring formulas via the reflection principle,
with `λ = (r - q + σ²/2) / σ²`.

| Item | Notes |
|------|-------|
| `barrier_price` | `(&BarrierParams, BarrierType, OptionType) -> f64`; all eight up/down, in/out, call/put variants |
| `barrier_touch_probability` | `(spot, barrier, time, rate, div_yield, vol, is_up) -> f64` |
| `barrier_rebate` | explicit `PayoutTiming::{AtHit, AtExpiry}` |

`BarrierType` is `finstack_quant_core::types::BarrierType`, not a type defined
here. `BarrierParams` groups `spot`/`strike`/`barrier`/`time`/`rate`/
`div_yield`/`vol`; `BarrierParams::with_df` is the discount-factor-first
constructor and returns `Result` — it rejects a non-positive or non-finite `df`
rather than coercing it to `rate = 0.0`. There are no `*_df` function variants
for barriers.

Knock-out rebates paid at the hit have value
`rebate · E[e^{-r·τ} 1{τ≤T}]`. When the closed-form discriminant is negative,
the implementation uses quadrature. Knock-in no-hit rebates settle at expiry.
Requesting `AtHit` for a knock-in returns `NaN`.

For zero volatility the price, hit probability and rebates share a comparison
of cumulative drift with log barrier distance. Near a tie, rational bounds
resolve the comparison or the formula returns `NaN`. The checked pricing
wrapper reports this as a validation error. At expiry, realized barrier
settlement requires the path history held by the instrument.

**Discrete monitoring.** These formulas assume continuous monitoring and
underestimate discretely monitored barriers. Apply the Broadie-Glasserman-Kou
(1997) shift `H_adj = H · exp(±0.5826·σ·√Δt)` at the caller; it is not applied
inside this module.

References: Reiner & Rubinstein (1991); Merton (1973); Broadie, Glasserman &
Kou (1997); Gobet (2000); Fusai & Recchioni (2007); Haug (2007) ch. 4.

## Lookback options (`lookback.rs`)

| Item | Payoff | Trailing argument |
|------|--------|-------------------|
| `fixed_strike_lookback_call` | `max(S_max - K, 0)` | `spot_max` |
| `fixed_strike_lookback_put` | `max(K - S_min, 0)` | `spot_min` |
| `floating_strike_lookback_call` | `S_T - S_min` | `spot_min` (no `strike` argument) |
| `floating_strike_lookback_put` | `S_max - S_T` | `spot_max` (no `strike` argument) |

Floating-strike call (Goldman, Sosin & Gatto 1979; Haug 2007 ch. 6), with
`b = r - q`:

```text
C = S·e^(-qT)·N(a₁) - S_min·e^(-rT)·N(a₁ - σ√T)
  + S·e^(-rT)·(σ²/(2b))·[(S/S_min)^(-2b/σ²)·N(-d₃) - e^(bT)·N(-a₁)]

a₁ = [ln(S/S_min) + (b + σ²/2)T] / (σ√T)
d₃ = a₁ - 2b√T/σ
```

At zero carry the reflection premium uses the L’Hôpital limit. For nonzero
carry the calculation uses standardized drift `b√T/σ`, with a local expansion
of the normal density when the two Gaussian arguments nearly coincide.
Fixed-strike prices combine locked-in discounted intrinsic, a vanilla option
at the extremum threshold and the corresponding reflection premium.

References: Goldman, Sosin & Gatto (1979); Conze & Viswanathan (1991); Cheuk &
Vorst (1997); Haug (2007) ch. 6.

## Quanto options (`quanto.rs`)

```text
μ_quanto = (r_for - q) - ρ·σ_S·σ_X
F_adj    = S · exp(μ_quanto · T)
C        = e^(-r_dom·T) · [F_adj·N(d₁) - K·N(d₂)]
```

`quanto_option_price(market, rate_foreign, vol_fx, correlation)` takes the
domestic rate, asset dividend yield and asset volatility in `market`.
Correlation is with the FX quote in domestic currency per foreign unit.
The return value is discounted at the domestic rate. The product applies
the contractual FX conversion and quantity once.

References: Garman & Kohlhagen (1983); Derman, Karasinski & Wecker (1990);
Brigo & Mercurio (2006) §13.16.

## Heston (`heston/`)

Pass an `OptionContractParams` with the required `option_type` and a
checked `HestonParams` to `heston_price(&contract, &model)`. The result is
a discounted European premium per unit. Expiry uses the requested payoff
directly. At exactly zero vol-of-vol the price uses the integrated
deterministic variance.

For positive vol-of-vol, the [normalized share and cash transforms](../volatility/heston.rs)
supply a paired Gil-Pelaez inversion. The [scalar pricer](heston/fourier_prices.rs)
computes out-of-the-money time value and adds any intrinsic value at the
end. This preserves the small premium when pricing puts.

An analytic tail bound determines the frequency cutoff before mesh
refinement. At that fixed cutoff, the pricer doubles the panel count of
the order-16 Gauss–Legendre rule. The cumulative budget is 1,048,576
nodes. Three consecutive eligible estimates must pass the mesh and
arithmetic checks against time value. A deep wing can fail even when the
intrinsic value alone would round to a plausible price. The error names
the failed cutoff, work budget or time-value check.

See Heston (1993), Albrecher et al. (2007) and
[MODELS-ANALYTIC-09](../../../../docs/decisions/financial/models-analytic/heston-fourier-integration.md).

## Implied volatility (`implied_vol.rs`)

`implied_vol(&model, price, &controls)` takes the spot premium for Black-Scholes
and the unit forward premium for Black-76, shifted Black and Bachelier.
Normal volatility has the forward's units per square root year. The other
laws use annual decimal volatility. A zero expiry cannot identify volatility.

`IvControls::new(max_vol, vol_tol, max_iterations, price_abs_tol, price_rel_tol)`
defines a bounded Brent search on `[0,max_vol]`. The exclusive Black upper
bound is checked before exact intrinsic equality, the sole zero-volatility
case. The solver works with the out-of-the-money premium and checks both
that premium and the full price at the returned volatility. Each absolute
error must be within `price_abs_tol + price_rel_tol * target`. Poor conditioning
near either bound can limit the accuracy of recovered volatility.

`option_calculation` also computes the full Greek bundle and returns
`price`, `vol` and `greeks`. The last field is null at zero volatility or expiry.
The price on an inverse is the original target.

## Exotic pricing entry points

Python and WASM call the checked Rust functions below. Barrier and lookback
selectors share their parsing in `dispatch.rs`.

- `barrier_option_price(market, barrier, direction, knock)`
- `asian_option_price(params)`
- `lookback_option_price(market, extremum, strike_type)`
- `quanto_option_price(market, rate_foreign, vol_fx, correlation)`

| Function | Selectors |
|----------|-----------|
| `barrier_option_price` | `direction ∈ {"up","down"}`, `knock ∈ {"in","out"}` |
| `asian_option_price` | Required `averaging` field, either `"arithmetic"` or `"geometric"` |
| `lookback_option_price` | `strike_type ∈ {"fixed","floating"}`; hosts default to `DEFAULT_LOOKBACK_STRIKE_TYPE` (`"fixed"`) |
| `quanto_option_price` | call/put only |

## Checked forward-measure entry points (`forward.rs`)

`black76_price`, `bachelier_price` and `black_shifted_price` return unit
forward premiums. The product owner multiplies by a discount factor or
annuity once. `black76_greeks`, `bachelier_greeks` and `black_shifted_greeks`
return the corresponding unit forward delta, gamma and vega per unit annual
volatility. The displacement is fixed in a shifted Black derivative.

## Conventions

| Convention | Value |
|------------|-------|
| Compounding | Continuous throughout (`exp(-r·t)`) |
| Dividends | Continuous yield `q`; also used as the foreign rate for FX |
| Vega | Black-Scholes vega per percentage point of volatility (0.01 absolute change) |
| Rho | Black-Scholes rho per percentage point of domestic or foreign rate (0.01 absolute change) |
| Theta | Per day; divide the annualized value by `theta_days_per_year` (365 calendar, 252 business) |
| Time | Year fractions; day-count basis is the caller's choice |
| Scaling | Per unit of underlying — never multiplied by contract size |
| Rates | Decimals (`0.05` = 5%), never basis points |

Checked Black-Scholes prices return intrinsic value at zero expiry and
discounted deterministic payoff at zero volatility. Negative time or
volatility produces a validation error.

## Example

```rust
use finstack_quant_core::types::BarrierType;
use finstack_quant_models::types::{OptionMarketParams, OptionType};
use finstack_quant_models::closed_form::{
    BarrierParams, barrier_price, bs_greeks, implied_vol, IvControls, OptionModel, bs_price, heston_price,
};

let (spot, strike, r, q, vol, t) = (100.0, 100.0, 0.05, 0.02, 0.20, 1.0);

// Vanilla price and Greeks on a 365-day theta basis.
let market = OptionMarketParams {
    spot,
    strike,
    rate: r,
    volatility: vol,
    time_to_expiry: t,
    dividend_yield: q,
    option_type: OptionType::Call,
};
let price = bs_price(&market)?;
let greeks = bs_greeks(&market, 365.0)?;
assert!(greeks.is_some_and(|g| g.is_valid()));

// Invert the same price back to the input vol.
let model = OptionModel::BlackScholes {
    spot, strike, rate: r, div_yield: q, expiry: t, is_call: true,
    theta_days_per_year: None,
};
let controls = IvControls::new(5.0, 1e-13, 120, 0.0, 1e-9)?;
let iv = implied_vol(&model, price, &controls)?;
assert!((iv - vol).abs() < 1e-8);

// Knock-out barrier below spot: worth strictly less than the vanilla.
let params = BarrierParams::new(spot, strike, 90.0, t, r, q, vol);
let ko = barrier_price(&params, BarrierType::DownAndOut, OptionType::Call);
assert!(ko < price);

// Heston with a model-selected frequency cutoff.
let model = finstack_quant_models::volatility::heston::HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7)?;
let heston = heston_price(&market.contract(), &model)?;
assert!(heston > 0.0 && heston < spot);
# Ok::<(), finstack_quant_core::Error>(())
```

## Binding exposure

Both hosts (Python `finstack_quant.models`, WASM `models` namespace) bind
`bs_price`, `bs_price_many`, `vanilla_expiry_payoff`, `bs_greeks_many`, `delta_hedge`, `bs_greeks` (default
`DEFAULT_THETA_DAYS_PER_YEAR`), `implied_vol`,
`black76_price`, `black76_greeks`, `bachelier_price`, `bachelier_greeks`,
`black_shifted_price`, `black_shifted_greeks`, `barrier_option_price`,
`asian_option_price`, `lookback_option_price`, `quanto_option_price` and
`heston_price` under the same names (camelCase in WASM). A function whose
Rust signature takes `&OptionMarketParams` takes its serde form as one
`market` dict / object (`option_type` `"call"` or `"put"`), `heston_price`
takes `OptionContractParams` and `HestonParams`, and `asian_option_price`
takes a single `AsianPriceParams` request including its discrete schedule.

## Verification

```bash
mise run rust-test-filter -- finstack-quant-models closed_form::
mise run rust-test-filter -- finstack-quant-models option_contract::
mise run rust-lint-crate -- finstack-quant-models
```

Tests are colocated in each file (`heston/` keeps its in
[`heston/tests.rs`](heston/tests.rs)) and cover non-negativity sweeps, put-call
parity, barrier in+out=vanilla, monotonicity in vol and strike, Greek bounds,
zero-vol / zero-time / `r=q` / deep-moneyness edge cases, DF-first versus
rate-based agreement, Heston-to-Black-Scholes convergence as `σ_v → 0`, and
literature reference values.

## Adding a formula

1. Create the file, declare it in [`mod.rs`](mod.rs), and re-export the public
   names.
2. Use `OptionMarketParams` for spot pricing and specify the rate, time
   and volatility conventions. Forward premiums use unit discounting.
3. Validate the complete input before any shortcut. Where supported,
   evaluate exact expiry and zero volatility separately. Reject negative
   time or volatility and any unresolved price.
4. Reuse the shared Black pricing primitives. Include a test against an
   independent reference at the relevant numerical boundary.
5. For Black-Scholes vega and rho, divide unit derivatives by `DECIMAL_TO_PERCENT` to quote sensitivity per percentage point.
6. Document the formula in a ```` ```text ```` block with a full citation
   (author, year, journal, pages) and a `docs/REFERENCES.md#anchor` where one
   exists — see [`.agents/rules/rust/documentation.md`](../../../../.agents/rules/rust/documentation.md).
7. Test non-negativity, the model's parity identity, convergence to
   Black-Scholes in the appropriate limit, expiry intrinsic, and edge cases.

## References

Foundational: Black & Scholes (1973), *JPE* 81(3), 637-654; Merton (1973),
*Bell J. Econ.* 4(1), 141-183.

Asian: Kemna & Vorst (1990), *JBF* 14(1), 113-129; Turnbull & Wakeman (1991),
*JFQA* 26(3), 377-389; Levy (1992), *JIMF* 11(5), 474-491; Curran (1994),
*Mgmt. Sci.* 40(12), 1705-1711; Rogers & Shi (1995), *J. Appl. Prob.* 32(4),
1077-1088.

Barrier: Reiner & Rubinstein (1991), *Risk* 4(8), 28-35; Broadie, Glasserman &
Kou (1997), *Math. Finance* 7(4), 325-349; Gobet (2000), *SPA* 87(2), 167-197;
Fusai & Recchioni (2007), *JEDC* 31(3), 826-860.

Lookback: Goldman, Sosin & Gatto (1979), *J. Finance* 34(5), 1111-1127; Conze &
Viswanathan (1991), *J. Finance* 46(5), 1893-1907.

Quanto: Garman & Kohlhagen (1983), *JIMF* 2(3), 231-237; Brigo & Mercurio
(2006), *Interest Rate Models* (2nd ed.), §13.16.

Stochastic volatility: Heston (1993), *RFS* 6(2), 327-343; Carr & Madan (1999),
*J. Comp. Finance* 2(4), 61-73; Albrecher, Mayer, Schoutens & Tistaert (2007),
*Wilmott*, Jan, 83-92; Lord & Kahl (2010), *Math. Finance* 20(4), 671-694.

Texts: Haug (2007), *The Complete Guide to Option Pricing Formulas* (2nd ed.);
Hull (2018), *Options, Futures, and Other Derivatives* (10th ed.).

Full bibliography with stable anchors: [docs/REFERENCES.md](../../../../docs/REFERENCES.md).
