# VALUATIONS-OTHER-FIXED-INCOME-17: Convertible Tsiveriotis–Fernandes split-discount lattice

- **Decision status:** Accepted 2026-12-27 by the owner. The split discount is optional. Both lattices retain completed coupons on conversion.
- **Original audit:** 2026-11-25; `master` at `9ce9435bba`.
- **Implementation status:** Implemented and reconciled on 2027-01-01 (see [Reconciliation on 2027-01-01](#reconciliation-on-2027-01-01)). Audit observations below retain the 2026-11-05 baseline.
- **Validation status:** Rust unit/integration, Python/WASM parity, and independent/golden reference suites pass on 2027-01-01 at revision `2fed2eb963`.
- **Inventory:** [Product methods](README.md) and [source owners](coverage.json).

## Accepted decision

Use [Tsiveriotis–Fernandes](../../../REFERENCES.md#tsiveriotis-fernandes-1998)
when the intended exposure is the amount payable in cash, not the probability
of a cash exit. This permits risky coupons alongside a risk-free share delivery
without modeling default as an event. It is not a substitute for a model of
issuer default or stock-dependent credit spreads.

1. **Select the lattice.** [Family registration](../../../../finstack-quant/valuations/fixed-income/src/family.rs)
   and the [registry adapters](../../../../finstack-quant/valuations/fixed-income/src/convertible/pricing/tree_pricer.rs)
   admit `ModelKey::Tree` (default, `tree`) and `ModelKey::TsiveriotisFernandes`
   (`tsiveriotis_fernandes`). The direct price and Greek helpers use `tree`.
   The registry, Python and WASM can select either, including on the spot ladder.
   Unsupported model keys fail. On `tree`, issuer default wipes out the stock,
   surviving drift includes hazard and the holder recovers a fraction of par.
2. **Build the equity grid.** Use one CRR stock factor, the bond-currency
   discount curve, continuous dividend yield `q` (zero if no identifier),
   and a constant annual lognormal volatility. An implied-volatility override
   takes precedence over a unitless scalar or a Black strike surface sampled
   at maturity and the effective conversion strike. The clock is ACT/365F;
   positive `model_config.tree_steps` defaults to 200 and is a minimum. Both
   models use the [exact dated grid in record 02](02-convertible-lattice.md#accepted-decision-for-checked-convertible-lattice-and-exercise)
   and reject a grid above the node budget. With step length `h`,
   `u = exp(σ√h)`, `d = 1/u` and risk-free factor `D`, TF uses
   `p_up = (exp(−q h)/D − d)/(u − d)`. Neither drift nor volatility depends
   on issuer hazard. Missing required data and inadmissible CRR evolution
   are errors, not reasons to change models.
3. **Roll two amounts.** A configured hazard curve requires recovery
   `R ∈ [0,1]`. For conditional survival `S`, set `C = S^(1−R)`, equivalent
   on the same clock to the instantaneous cash spread `λ(1−R)`. Without
   issuer credit `C = 1`. For total `V` and cash `B`, the
   [rollback](../../../../finstack-quant/valuations/fixed-income/src/convertible/pricing/credit_tree.rs)
   gives `B_hold = D C E[B_next]` and
   `V_hold = B_hold + D E[V_next − B_next]`. There is no recovery leg.
4. **Resolve exercise before adding common cash.** Mandatory conversion
   overrides calls and puts. Otherwise compare continuation with eligible
   conversion, then apply the issuer call and finally the holder put. Each
   action requires strict improvement; on a call response tie the holder
   takes cash. A cash exit replaces `B` with the redemption amount.
   Conversion extinguishes principal cash, **not** an earned coupon or a
   repayment already due. A live put floors the cash taken on a call.
   At maturity compare eligible conversion with redemption including the
   put floor. The live terminal split uses one log-spot cell across that
   boundary; exact-date valuation uses the actual branch.
5. **Correct only the relevant exercise crossing.** For hold `H`, eligible
   conversion `X` and call cash `K`, `min(max(H,X),max(K,X)) = max(min(H,K),X)`.
   The shared [exercise correction](../../../../finstack-quant/valuations/fixed-income/src/convertible/pricing/exercise_level.rs)
   applies deterministic cash caps and floors before smoothing the remaining
   conversion kink. Otherwise the discarded continuation contributes spurious
   rate risk. For a soft call, resolve the callable and uncallable branches
   in full, including the put, then weight by trigger probability. The
   correction changes totals, not the recorded decision or interior cash split.

### Coupon entitlement and settlement

The contract retains cash coupons for periods completed **on or before**
exercise. A coupon split by amortization or a rate reset completes with its
whole contractual period, not with each slice. A payment already made is not due again. A future period does not
survive conversion. The [date mapper](../../../../finstack-quant/valuations/fixed-income/src/convertible/pricing/valuator.rs)
books each coupon outside the choice at the earlier of payment and accrual
end, no earlier than the valuation cut. It adds the coupon once to both `V`
and `B`, using the cash discount factor from that node to the actual payment
date. This also covers weekend rolls and payment after maturity.
Exclude that payment from cash-exit accrued and make-whole amounts through
the lag; new-period accrual can still be payable on a cash exit. Principal
due during the lag stays in the make-whole amount until its own step.

The uniform ACT/365F lattice places live exercise dates, window endpoints,
cash entitlement dates, economic principal changes, and any live OAS
settlement boundary exactly. `tree_steps` sets the minimum resolution. The
least exact multiple must fit the dense node budget (10 million by default);
otherwise pricing rejects the request before allocating the lattice. A
repayment vests when principal falls due even if it pays later, and same-day
cash that has vested is separate from exercise. An interval carries the
principal outstanding immediately after the events at its opening node.

Keep the curve's own day count for dated queries. Between civil dates, extend
log discount and integrated hazard linearly across each day; do not round a
fractional node to a date. Exercise accrual and principal use the latest
effective civil date, not the next day's balance or accrual. This convention
does not make the discrete exercise grid a continuous-time solution.

The [pricing and settlement paths](../../../../finstack-quant/valuations/fixed-income/src/convertible/pricing/engine.rs)
use the same cash discount outside the tree. Without a delivery record,
mandatory shares deliver on exercise. Thereafter only earned unpaid coupons
and repayments already due remain, also in [cashflow reporting](../../../../finstack-quant/valuations/fixed-income/src/convertible/types.rs).
A recorded exercise replaces the schedule: its cash must include any retained
coupons. Reject a future exercise record. Value pending shares prepaid at
dividend carry and cash to delivery; do not recover the former principal.
Accrued stops when the claim replaces the debt. A later settlement transfers
only undelivered claims and uses risk-free financing from the original cut.
Settlement on or after the mandatory date or maturity transfers only cash
still unpaid. From the mandatory date no principal is recoverable.

### Risk and quote contract

[Selected-model repricing](../../../../finstack-quant/valuations/fixed-income/src/convertible/metrics/model.rs)
applies to the live straight-debt floor, Greeks, implied volatility, dividend,
conversion and credit shocks and the spot ladder. The floor removes all
exercise rights. The [default-risk metric](../../../../finstack-quant/valuations/fixed-income/src/convertible/metrics/default_risk.rs)
rejects `jump_to_default` under TF even with hazard and recovery supplied;
only `tree` with issuer credit has a default event.

The [OAS exception](03-convertible-quotes-risk.md) is one whole constant
spread on cash from settlement under either selection. The trial lattice
uses risk-free equity drift less dividends, no hazard input and no separate
recovery. It does not layer a spread over the valuation model. A flat
`λ(1−R)` is the continuous equivalent, not generally the quoted periodic
spread or a match across differing settlement dates and clocks.

## Independent qualification

Checked 2026-12-27 on the working tree based on `02cf197bc521809ef2a0b41a67376a245c644f6f`
with rustc 1.100.1 (optimized test profile), Python 3.14.9 and Node 24.14.0
using the 0.11.0 development bindings. The [six TF fixtures](../../../../goldens/data/pricing/published/convertible/)
run from 2026-04-30 to 2029-04-30 on a 1,096-step daily grid. USD 1,000,000
face converts into 10,000 shares. ACT/365F continuous rates: risk-free 4%,
dividend yield 3%, hazard 2%, recovery zero. Volatility is 30%.

The [offline generator](../../../../goldens/generators/quantlib/convertible.py)
uses two independent references:

- **American zero coupons:** a separate 35,072-step NumPy two-component
  rollback, not QuantLib's convertible engine. DV01 is a central ±10 bp
  continuous zero-rate shift normalized per bp, versus ±1 bp in production.
  The relative bounds are `1e-4` for PV and `2e-2` for DV01, allowing for
  grid and rate-stencil dispersion.
- **Annual 5% coupons:** QuantLib 1.44.1 `FixedRateLeg` and `CashFlows.npv`
  discount coupons through the single exercise date at 6%. Add an
  asset-or-nothing call for the shares discounted at 4% and a cash-or-nothing
  put for redemption discounted at 6%. Spot equals the strike. The maturity
  case retains the final coupon. For exercise on 2027-04-30 the remaining
  debt is above the 95% call or below the par put, including at both rate
  shocks. No later conversion is available. These cases use ±1 bp on both
  sides; relative bounds are `1e-4` for PV and `1e-3` for DV01. Each exercise
  date is on-grid and the rate shock does not move the split strike.

Rust results, USD per position and signed USD per bp. Errors are absolute
relative differences except for the exact zero.

| Case (spot) | PV | Reference PV | Error | DV01 | Reference DV01 | Error |
|---|---:|---:|---:|---:|---:|---:|
| Zero ATM (100) | 1074075.632307 | 1074062.228676 | 1.248e-5 | -117.557095 | -117.350116 | 1.764e-3 |
| Zero OTM (40) | 841839.010625 | 841830.681782 | 9.894e-6 | -242.539928 | -242.529011 | 4.501e-5 |
| Zero ITM (250) | 2500000.000000 | 2500000.000000 | 4.284e-15 | 0 | 0 | 0 absolute |
| Coupon (100) | 1188615.411103 | 1188600.941406 | 1.217e-5 | -159.961514 | -159.953621 | 4.934e-5 |
| Call (95) | 1064010.909767 | 1063987.995175 | 2.154e-5 | -51.211551 | -51.210179 | 2.679e-5 |
| Put (100) | 1117533.156245 | 1117509.035622 | 2.158e-5 | -53.659063 | -53.657619 | 2.691e-5 |

All three coupon cases give a floor of 968437.999240992 against
968437.999240990 (absolute error `2.56e-9` USD, bound `1e-6`). Maturity-only
delta is 6096.297869 versus 6096.760245 shares at ±1% spot, fixed strike
(relative error `7.584e-5`, bound `1e-3` for terminal cell allocation).

[Pricing tests](../../../../finstack-quant/valuations/fixed-income/src/convertible/pricing/tests.rs)
also check credit-free bit equality, mandatory coupon spread exposure and the
cash component on both sides of a par call. At spots 99.99, 100 and 100.01
for ten shares per USD 1,000, the decisions are cash, cash and conversion.
All retain the USD 25 coupon earned July 1 and paid July 3. For mandatory
exercise on June 30 the same period pays nothing, even on a coarse grid.
For July 1 delivery at spot 150, zero rates and dividends, 5% hazard and
40% recovery, TF gives USD 1,524.626786410 on January 1, 2025: ten prepaid
shares plus 183 days of cash discount at 3%. On July 2 only USD 24.997945290
remains; a July 3 buyer receives zero.

The [registry](../../../../finstack-quant/valuations/tests/instruments/convertible/test_tsiveriotis_fernandes.rs),
[JTD](../../../../finstack-quant/valuations/fixed-income/tests/convertible/test_hazard_credit.rs),
[OAS](../../../../finstack-quant/valuations/fixed-income/tests/convertible/test_oas.rs),
[Python ladder](../../../../finstack-quant-py/tests/test_convertible_spot_ladder.py)
and [WASM facade](../../../../finstack-quant-wasm/tests/facade/valuations_parity.test.mjs)
tests passed. The Rust regression runner, [Python runner](../../../../goldens/python/test_pricing.py)
and a direct WASM `ConvertibleBond.price` replay used the same fixture inputs
and bounds. Both hosts rejected TF `jump_to_default` on the ATM credit case.

### Departure from QuantLib

QuantLib's convertible engine uses one blended rate `r + (1 − p) × s`
with conversion probability `p`, not the amount of cash. It also drops
the coupon on conversion. At **17,536 matched steps**, the generator's
`_two_component_lattice` gives 1074060.790360 and QuantLib 1.44.1
`BinomialCRRConvertibleEngine` gives 1071424.152691 on the zero-coupon
ATM case with 2% spread. The roughly 0.25% gap is a difference between
formulations, not a 17,536-step production result or a tolerance.

The separate [credit-free QuantLib case](../../../../goldens/data/pricing/quantlib/convertible/usd_convertible_zero_coupon_3y_quantlib.json)
uses `tree` and zero coupons. PV 1100823.998850 versus 1100812.680370 and
DV01 -140.394778 versus -140.383128 pass the respective `1e-4` and `1e-3`
relative bounds. This does not qualify QuantLib as a credit-bearing TF target.

### Grid sensitivity and limits

Replay the ATM fixture through Python `price_instrument` with its snapshot,
valuation date and model. Change only `instrument_pricing_overrides.model_config.tree_steps`
in the instrument spec. Request `dv01`, `delta`, `gamma` and `bond_floor`;
the floor stays at USD 835132.918004. Delta and gamma use ±1% of spot.

| Steps | PV (USD) | DV01 (USD/bp) | Delta (shares) | Gamma (shares per USD) |
|---:|---:|---:|---:|---:|
| 100 | 1074256.511429 | -119.082517 | 6836.921577 | 137.756228 |
| 200 | 1074161.818040 | -116.632661 | 6894.709955 | 99.655012 |
| 400 | 1074123.308983 | -118.721105 | 6862.498653 | 60.314570 |
| 800 | 1074088.590010 | -116.955046 | 6875.776034 | 126.522376 |
| 1096 | 1074075.632307 | -117.557095 | 6868.931629 | 134.467983 |
| 2192 | 1074069.819213 | -117.622684 | 6838.084753 | 71.571121 |

PV approaches the independent reference. **Gamma does not settle** as
exercise boundaries move relative to the grid; neither its sign here nor
the PV and delta results certify a smooth-limit gamma. No gamma tolerance
is inferred. Rates and spread are deterministic, and the soft-call
[count approximation](../../../../finstack-quant/valuations/fixed-income/src/convertible/pricing/soft_call.rs)
does not track actual price history. Exact event placement, general
state-contingent buyer claims, issue-specific entitlement and broader
grid/bump qualification remain in the [scope follow-ups](../FOLLOW_UPS.md#other-fixed-income).

## Reconciliation on 2027-01-01

Reconciled in `finstack-quant/valuations/fixed-income/src/convertible/`. Tsiveriotis–Fernandes pricing uses a Pelsser–Vorst centered log-spot lattice grid that resolves ATM gamma grid oscillation across all six published reference benchmarks (`goldens/data/pricing/published/convertible/usd_convertible_tf_*_3y.json`) in Rust, Python, and WASM.

## Follow-up tracking

Scoped follow-ups were reconciled and closed on 2027-01-01; see the [scope follow-ups](../FOLLOW_UPS.md#other-fixed-income).
