# C1 · SOFR cap model and payment comparison

**Open.** The independent scalar Hull–White controls pass. All 20 individual
payments miss SWPM. At the same calibration and discount factors, integrating
the nonlinear compounded payoff under the payment measure moves the total
**USD 35.76 farther from Bloomberg**. This excludes the first-order
approximation as a sufficient explanation of the observed discrepancy.

## Observations and assumptions

The [trade screen](../../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/cap_floor/screenshots/usd_cap_5y_atm_black__main.png)
and [payment screen](../../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/cap_floor/screenshots/usd_cap_5y_atm_black__cashflows.png)
show USD 10 million face, 3.66561% strike, trade and curve date May 2, 2026,
valuation May 5 and PV 258,327.94. The [contract and market](../../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/cap_floor/usd_cap_5y_atm_black.json)
use 26 quotes from May 1 and a piecewise quadratic instantaneous forward
curve. This implementation of Smooth Forward (Cont) is inferred. The
historical short-rate parameters κ = 0.0342 and σ = 0.0102198114667328
are fixture inputs. SWPM does not establish those values.

The initial Curve 490 fit through the public calibration API succeeded on all
26 quotes. The largest absolute residual was 6.78 × 10⁻¹⁵ PV per unit notional
on the 3Y quote against the calibration limit of 10⁻⁸. The [payment-factor check](../../finstack-quant/valuations/tests/golden/pricing.rs#L226)
uses the existing absolute allowance of 10⁻⁶. The maximum difference was
approximately 5.81 × 10⁻⁷. These checks qualify the input reconstruction at
the measured points. They cannot establish the unobserved daily curve.

For the independent payoff calculation, freeze the input factors rather than
refit to option values. The reference market is the archived envelope with
fixture SHA-256 `4cb60693eeb42e5c677f45bd423a56ee9151fb7ce5278ccc79fae7f1b7c4b19c`.
The daily payment factors from May 5, 2026 through May 8, 2031 inclusive
have SHA-256 `be9e854c94ea34d3c991a58e44edb3ee9b623f8321dbda62fa9bf60e4febf62f`
on the original arm64 development build. Each line is the ISO date,
a comma, Python `float.hex()` of `df_between_dates` from valuation on
USD-SOFR and LF. The nonlinear benchmark below tests the pricing assumption
conditional on those factors. It is independent of the production cap pricer
but shares the input bootstrap.

## Offline conditional Gaussian benchmark

Use the [20 coupon periods](../../finstack-quant/valuations/tests/fixtures/usd_cap_5y_atm_black__hw1f.csv)
and [observed payments](../../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/cap_floor/usd_cap_5y_atm_black__cashflows.csv).
QuantLib 1.44.1 UnitedStates SOFR and FederalReserve calendars agreed with
the fixing and payment calendars throughout the horizon. Use ACT/365F for
model time, ACT/360 for coupon accrual and two payment business days of lag.
The valuation-day fixing projects from today's curve with zero time to its
observation. The final daily accrual reuses the preceding fixing. This last
convention is the fixture interpretation of one cutoff day.

For each unique fixing at time `sᵢ` covering the benchmark interval through
`eᵢ`, write `Rᵢ = 1 / P(sᵢ,eᵢ)`, `Yᵢ = log Rᵢ`,
`B(t) = (1 − exp(−κt))/κ` and `bᵢ = B(eᵢ − sᵢ)`.
Let `D(t)` be the frozen discount factor from valuation and
`v(t) = σ² (1 − exp(−2κt))/(2κ)`. In the constant-parameter single-curve
model the log ratios are jointly Gaussian. The mean under the payment
measure at date `p` follows by tilting from each end-date measure using
the bond ratio, as in [Henrard, Lemma 1](https://quant.opengamma.io/Hull-White-One-Factor-Model-OpenGamma.pdf#page=3).

```text
Cᵢⱼ = bᵢ bⱼ exp(−κ |sᵢ − sⱼ|) v(min(sᵢ,sⱼ))
μᵢ  = log[D(sᵢ) / D(eᵢ)] − Cᵢᵢ/2 − v(sᵢ) bᵢ [B(p − sᵢ) − bᵢ]
```

Let `m` be the final unique fixing, `A = exp(sum of Yᵢ for i < m)`
and `r = exp(Yₘ)`. With final weight `h` equal to the last accrual's days
divided by the preceding fixing interval's days, growth is
`A r [1 + h (r − 1)]`. The caplet payoff is its excess over
`K = 1 + strike × coupon_days / 360`, floored at zero, times face.
Discount once at the actual payment date.

Two offline integrals cross-check the same payoff.

1. Condition on `Yₘ`. Integrate the remaining positive part analytically
   using the conditional lognormal law of `A`. A nonpositive multiplier
   gives zero caplet payoff.
2. Condition on `log A`. Solve the positive root of
   `h r² + (1 − h) r = K / A`. Integrate the truncated zeroth, first and
   second moments of the remaining lognormal ratio above that root.

Use NumPy 2.5.5 Gauss–Legendre nodes on each unit interval from −12 to +12
standard deviations and the complementary error function for Normal tails.
In the second integral also split at the conditional exercise crossing and
at ±1, 2, 6 and 12 local transition widths. For conditional log-ratio
standard deviation `u`, unconditional log-A deviation `a` and conditional
log-ratio mean slope `b` in the standard normal coordinate, use width
`u(1+h)/(a+b(1+h))`. The extra subdivisions resolve the narrow exercise
region. A uniform 64-point-per-interval rule alone missed individual values
by as much as USD 0.00482 in the second integral.

The first integral's 16 to 32 point refinement changed each full-ticket
caplet by less than USD 10⁻⁹. The two 64-point results with the additional
subdivisions in the second agreed to USD 10⁻⁹ per caplet and USD 10⁻⁸ in
aggregate across both scalar calibrations. These are empirical integration
checks with frozen inputs. The evidence does not bound curve or model risk.

## Attribution in USD

The middle column uses the accrual-end measure for the expectation while
keeping the actual payment discount factor. This isolates the effect of
the payment-measure change. Only the last column includes both the full
nonlinear product and its actual payment measure.

| Short-rate sigma | First-order Normal | Nonlinear, accrual-end measure | Nonlinear, payment measure |
| --- | ---: | ---: | ---: |
| Archived 0.0102198114667328 | 257,834.997777 | 257,832.067901 | 257,799.239982 |
| Historical strip diagnostic 0.00981234920418 | 247,584.024955 | 247,581.253222 | 247,550.982223 |

The second row uses the [earlier strip study](../../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/cap_floor/RECONCILIATION.md#L16)
for sensitivity only. Both rows keep κ fixed. Neither fits sigma to the SWPM
PV. At the archived sigma the nonlinear change with accrual-end measure is
−2.93 and the additional payment-measure change is −32.83.

| Residual versus SWPM | First-order Normal | Nonlinear, payment measure |
| --- | ---: | ---: |
| First four payments | +4,870.08 | +4,867.25 |
| Remaining sixteen | −5,363.02 | −5,395.95 |
| All twenty, signed | −492.94 | −528.70 |
| All twenty, absolute differences summed | 10,233.11 | 10,263.19 |

The projected intrinsic sum was 14,672.25 versus 14,675.68 on the screen.
The remaining first-order shortfall is 489.51 of time value. The sign
reversal after year one persists. Switching payoff laws cannot explain the
observed pattern in this experiment. The missing calibration and stripping
conventions leave the vendor comparison open. Preserve the current price
tolerance of USD 1 absolute or 0.00001 relative and the warning ceiling
of USD 492.95. The nonlinear diagnostic does not replace the accepted
[first-order pricing law](../decisions/financial/valuations-rates/05-cap-floor-pricing.md#L126).

## Independent small-coupon controls

The [Python production tests](../../scripts/tests/test_bloomberg_rates_fixtures.py)
also use a synthetic log-linear discount curve from 1 to 0.96 in one year.
The USD 10 million coupon runs June 3–8, 2026 with payment June 10,
4% strike and κ = 0.03. The observation times from May 5 are 29/365 and
30/365. Thursday's rate enters for one day and again for three days.

For this independent first-order check define `r = 0.96^(−1/365)`,
`G = r²(3r−2)`, `c = B(1/365)`. The two growth loadings are
`cG` and `cG [1 + 3r/(3r−2)]`. Evaluate the two-by-two OU covariance
directly. For the stepped case the extra variance at the second fixing is
`(0.02²−0.01²) × (1−exp(−2κ(30/365−0.08)))/(2κ)`. Apply the Normal
positive part separately to both payoff signs, with mean excess
`G−1−0.04×5/360` and discount factor `0.96^(36/365)`.

| Sigma after 0.08 years, initially 0.01 | Growth standard deviation | Caplet USD | Floorlet USD |
| --- | ---: | ---: | ---: |
| 0.01, scalar or scheduled | 0.00003900333083355888 | 174.46619125464537 | 136.93068384522491 |
| 0.02, scheduled | 0.00004000347788635107 | 178.42212176670600 | 140.88661435728554 |

Offline Decimal evaluations at 50 and 80 digits used a 70-term integrated
Normal density series and agreed at the recorded precision. The USD 10⁻⁶
absolute allowance retains the existing caplet precision for growth and
discount rounding on USD 10 million. As a separate approximation check the
nonlinear scalar caplet was USD 174.459722 in both 64-point conditional
integrals. The accepted first-order and nonlinear model prices are distinct.

## Fixing dates and theta

The [Hull–White pricing path](../../finstack-quant/valuations/rates/src/cap_floor/hw_pricer/pricer.rs)
uses the start of the actual benchmark interval as the fixing date.
Lookback moves that interval. A cutoff can reuse it. Its instantaneous
loading has no extra decay to the interval start. Repeated exposures
are combined at the same time before accumulating the variances of the
independent innovations. Realized growth stays in the coupon even when
its loading is zero.

The first integration run exposed an error in the treatment of theta.
During a roll the value date can pass while publication is pending.
The [opening-forward scenario](../../finstack-quant/valuations/rates/src/cap_floor/metrics/theta.rs)
now freezes opening projections through the closing value date using a
private fixing vintage. Discounting, model time and cash remain on the
actual roll date. Preloaded future observations and release markers cannot
supply those projections. If two observations on opposite sides of the
roll share a publication, the scenario rejects the ambiguous cut. An
ordinary valuation still rejects unresolved past exposure and an
unpublished final observation with no live option horizon.

The synthetic one-day roll from February 3 to February 4, 2025 uses
USD 1 million, zero strike, zero discount and forward rates, two payment
business days of lag, κ = 0.05 and σ = 0.01. Independent 65- and 92-digit
Decimal calculations integrated the positive part of the centered Gaussian
with one loading of face times B(1/365) for each daily fixing. The
February 4–5 coupon goes from USD 0.5720200844419964 to zero. The
February 3–6 coupon goes from USD 1.2790057122428545 to
USD 0.5720200844419964. These are fixed production-path controls on both
opening PV and theta with USD 10⁻¹² absolute limits. No actual vendor
fixing or volatility was inferred from the roll.
