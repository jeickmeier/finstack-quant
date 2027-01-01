# VALUATIONS-EQUITY-AND-COMPOSITION-09: Equity Black–Scholes and Heston PDE adapters

- **Record:** `VALUATIONS-EQUITY-AND-COMPOSITION-09`.
- **Decision status:** Accepted 2026-11-14 — complete equity Black–Scholes and Heston PDE package.
- **Audit date/source:** 2026-11-05, `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- **Implementation status:** Implemented and reconciled on 2027-01-01 (see [Reconciliation on 2027-01-01](#reconciliation-on-2027-01-01)). Audit observations below retain the 2026-11-05 baseline.
- **Validation status:** Rust unit/integration, Python/WASM parity, and independent/golden reference suites pass on 2027-01-01 at revision `2fed2eb963`.

> **Amended 2026-12-22 (owner: read PDE delta and gamma from the solved grid).**
> In item 6, delta and gamma are derivatives of the prepared valuation, taken from
> its solved grid as
> [record 011](../models-numerical/pde-grids-interpolation-and-greeks.md) defines
> them, not record 08 reprices at bumped spots. Item 1 of
> [record 08](08-selected-risk-and-implied-vol.md) allows a derivative of the same
> prepared valuation. An option without a solved grid still reprices: one at zero
> volatility, one with an observed exercise, or one priced by a caller's own
> pricer.
>
> **Amended 2026-12-22 (owner: keep separate grids for speed, charm and color).**
> In item 6, speed, charm and color difference deltas and gammas that each come
> from their own grid, one for each bumped spot or date. They need not share one
> grid.

## Accepted decision for checked equity Black–Scholes and Heston PDE pricing

1. **Select the live model explicitly and resolve the contract first.**
   Keep `pde_crank_nicolson_1d` for European and qualified American
   exercise and `pde_adi_2d` for European Heston. The 1D route
   excludes live Bermudan exercise and American cash-dividend
   detachments during the remaining exercise window. The Heston
   route excludes future cash-dividend detachments through fixing.
   Resolve exercise, expiry and outstanding settlement before
   collecting live inputs. Unsupported terms, unresolved arithmetic
   and solve failures propagate through the selected model.
   [Accepted equity lifecycle](06-option-lifecycle.md),
   [accepted coefficient bridges](../models-numerical/black-scholes-and-heston-pde-bridges.md).

2. **Separate fixing carry, dividend entitlement and payment.**
   Require positive finite fixing time `T` on the declared model
   clock. Use the original dated discount `D(V,E)`, positive and
   finite, and its equivalent continuous rate `r=−log(D(V,E))/T`.
   Use the elected signed continuous yield on that clock, or the
   admitted no-distribution basis. The constant-rate approximation
   matches fixing discounting. Qualify intermediate carry and
   American exercise. The 1D European route also admits record 07's
   expiry-window cash escrow with exact entitlement phases, actual
   dividend payment dates and a positive escrow-adjusted spot. Use
   volatility qualified for that underlying and preserve total
   variance when mapping its admitted source clock. For qualified
   European cash payment at `P`, apply `D(V,P)/D(V,E)` once to the
   fixing-discounted unit premium and both bounds, using checked
   complete arithmetic. Admit physical terms only on qualified
   equivalence to the modeled exercise payoff.
   [Accepted European carry and settlement](07-black-tree-and-direct-greeks.md),
   [accepted clock and fixing rules](../conventions/0045-financial-clocks-and-date-boundaries.md).

3. **Use the 1D damped Crank–Nicolson profile and its wider domain.**
   Use 200 total sinh nodes centered at log strike, with intensity
   `.1`, and 100 uniform base intervals. The log-spot domain spans
   both actual log spot and log strike with margin
   `5w+|(r−q)T|+w²/2` on each side, where `w=σ√T`. Check that
   both coordinates lie strictly inside the actual represented grid.
   Run four full backward-Euler intervals before Crank–Nicolson.
   Admit the fixed immediate intrinsic exercise profile only where
   the prepared receiving knots represent the American eligibility
   phases. **Amended 2026-12-30.** Use the same spatial axis on
   100, 200 and 400 uniform intervals for live American exercise.
   Start each solve with four full backward-Euler intervals and
   project after every step. Combine and reproject the fields
   under [015 item 1](../models-numerical/pde-exercise-projection.md).
   Each American valuation requires 700 theta steps, including
   twelve full startup intervals. The 1D European route retains
   100 intervals. The European-only Heston route retains its
   own MCS startup and has no exercise projection. Check an
   eligible immediate exercise against the interpolated value at
   actual spot before position scaling. At
   exactly zero Black volatility, use the deterministic European
   discounted payoff or the American maximum over admitted
   endpoints and any eligible interior stationary time.
   [Accepted time march](../models-numerical/theta-time-march-and-thomas.md),
   [accepted exercise projection](../models-numerical/pde-exercise-projection.md).

4. **Use Heston's own parameter block, geometry and variance limit.**
   Require the five coherent risk-neutral scalars `v0`, `κ`, `θv`,
   `σv`, `ρ` from the qualified authored or fitted block on
   the declared model clock. Admit `v0=0` and Feller
   violations. Remove the Black-volatility lookup. Exactly
   zero vol-of-vol uses the checked Black expectation with
   deterministic integrated variance. Positive vol-of-vol uses
   200 log-spot nodes, 80 variance nodes and 100 uniform parent
   intervals, with Modified Craig–Sneyd `θ=1/3` and two split
   backward-Euler startup parent intervals. From the span of actual
   log spot and log strike, use lower and upper margins
   `max(log 20,6√I)` and `max(log 10,6√I)`, respectively, plus
   `|(r−q)T|+I/2` on each side, where `I` is mean integrated
   variance. Keep the log-spot sinh center at log spot with intensity
   `.1 log(200)/(x_max−x_min)`, and variance center at
   `min(v0,θv)` with intensity `.025`. Start the variance axis at
   exact zero and end at
   `max(1.5,5θv,1.5v0,max(v0,θv)+6s_v)`, where `s_v` is the
   checked CIR standard-deviation bound from the separate maxima of
   the two variance terms over the horizon. With
   `d=−expm1(−κT)` and `a=d(1−d)` for `d≤.5` or `.25`
   otherwise, its square is `σv²/κ × (v0 a+θv d²/2)`.
   Evaluate the complete geometry and require `v_max>v0`.
   **Amended 2026-12-30.** Solve the limiting equation at zero
   variance with centered log-spot convection and a one-sided
   quadratic variance derivative. Keep Linear reconstruction at
   the upper variance edge and the accepted x-edge corner rule.
   Use custom axes through log spot and initial variance and the
   exact log-spot cell average for the Heston terminal payoff.
   These margins are finite-domain heuristics.
   [Accepted Heston coefficient and variance-edge laws](../models-numerical/black-scholes-and-heston-pde-bridges.md),
   [accepted Heston input resolution](../valuations-framework/model-resolution.md),
   [accepted ADI profile](../models-numerical/mcs-adi-time-march.md),
   [Heston](https://doi.org/10.1093/rfs/6.2.327).

5. **Check the unit price before applying signed quantity.** Use
   the checked grid extraction at actual log spot and, for Heston,
   actual `v0`. Use zero on the out-of-the-money spot edge and
   LinearInExp on the opposite edge. For prepaid equity `A` and
   `B=K D(V,E)`, require a European call in `[(A−B)⁺,A]` or a
   put in `[(B−A)⁺,B]` on the appropriate payment basis. For the
   admitted American route take the greater of the European
   lower bound and eligible immediate intrinsic. The signed-carry
   upper bound is `S exp(max(0,−qT))` for calls and
   `K exp(max(0,−rT))` for puts. An unresolved comparison or
   resolved violation fails pricing. Remove the Heston epsilon
   clamp. Scale once by signed quantity and convert to Money.
   [Accepted boundaries](../models-numerical/pde-boundary-elimination.md),
   [accepted interpolation](../models-numerical/pde-grids-interpolation-and-greeks.md).

6. **Qualify price and risk separately on the selected model.**
   Use the checked record 08 reprices on the admitted risk axis,
   retaining actual bump widths and grid geometry. A defined
   Black-only shock can report structural zero with fixed Heston
   inputs. A missing or unsupported direction is unavailable.
   Heston parameter and recalibration directions are separate.
   Qualify time, spot and variance spacing, finite spot boundaries,
   upper variance truncation and actual bump widths separately,
   including short times, wings, signed carry, starting at and
   reaching zero variance, both correlation signs and eligible
   American stopping. Compare to independent same-law Black,
   Heston and American references with matching clocks, payoffs
   and carry. Retain checked controls, provenance and failures in
   Rust and propagate them through existing Python and WASM routes.
   [Accepted selected-model risk](08-selected-risk-and-implied-vol.md),
   [published Heston ADI benchmark](https://doi.org/10.4208/ijnam.v7.n2.p303).

## Implementation update on 2026-12-12

The Heston adapter applies the section 4 domain, deterministic
variance branch and section 5 unit price bounds. It removes deterministic
carry in the coordinate `log(S_t) − (r−q)t`, retaining the initial spot and
variance as exact grid nodes. The terminal strike becomes `K exp(−(r−q)T)`
and the unit price carries the factor `exp(−qT)`. This avoids transporting
a distant payoff across a fixed number of cells in high-carry cases.

The lower variance edge follows the later
[2026-11-25 refinement study](../../../../goldens/generators/quantlib/pde.py).
It solves the degenerate equation there because linear extrapolation lost
second-order convergence for the Feller-violating reference. The upper
variance edge remains linear. High-carry call and put regressions compare
the default mesh to the Heston Fourier price.

## Implementation update on 2026-12-22

Section 6 asks for grid geometry to be retained across a risk stencil. The
adapters did not do so: each reprice built its own grid, and the change in
interpolation and strike-position error, divided by the squared spot bump,
reached 65% of gamma for a five-year option at 20% volatility and 23% for a
ten-year Heston option with the spot at the strike.

- **Delta and gamma** are derivatives of the prepared valuation itself, read
  from its solved grid as record 011 of the numerical package defines them, at
  the initial spot and, for Heston, the initial variance. The configured spot
  bump no longer enters them.
- **Speed, charm and color** difference those deltas and gammas at bumped spots
  and at the next calendar day. The bump sizes are unchanged.
- **Vanna, volga and the spot-volatility cross gamma** of the one-dimensional
  model solve the up, base and down volatilities on the grid of the up
  volatility. Heston does not read the Black volatility and reports structural
  zero, as before.
- **Prices, vega, theta, rho and dividend risk** are unchanged. They are first
  differences. Vega, theta and rho were within about 0.5% of closed form in the
  same measurements; dividend risk was not measured.

Against closed-form Black-Scholes at 20% and 40% volatility, maturities from 18
days to ten years and spots from 90 to 110, the worst gamma error is 0.13% and
the worst delta error 0.0006. Volga is within 0.4% of its largest value there,
against 7% to 99% before, and within 2% at 2% volatility. In four Heston cases
of five and ten years, with the spot at the strike or 3% above it, the worst
gamma error against Fourier integration is 0.15% and the worst delta error
0.0006. The repriced delta was up to 0.0004 off, so this one is slightly less
accurate; its error falls by four when the grid is doubled. American delta and
gamma agree with a smoothed binomial tree extrapolated from 4,001 steps to
0.0005 and 0.00005 in three cases.

A zero-volatility option and an observed exercise have no grid and keep the
repriced stencil, as does a caller's replacement for either pricer. Cash
dividends lower the solved spot by a fixed amount, so the slope with respect to
the quoted spot is the same.

Section 6 asks for record 08 reprices on one retained grid. The owner approved
both differences, in the amendments above. For the second, speed, charm and
color of the one-dimensional model were compared with the same differences of
closed-form delta and gamma: a call struck at 100, spots from 90 to 110, 20% and
40% volatility, and 90 days, one year and five years. The worst error, as a share
of the Greek's largest value over those spots, is 0.15% for speed, 0.61% for
charm and 0.38% for color. Heston was not part of that comparison.

The original observations below refer to the 2026-11-05 audit baseline.

## Observed behavior

### Choice and rationale

PDE valuation is explicitly selected. The adapters choose concrete domains/grids and interpolation points before calling shared 1D theta or 2D modified Craig–Sneyd solvers; these domain choices materially affect instrument values.

### Scope and input domain

1D Black–Scholes supports European and American options; Bermudan is rejected, as is American exercise with future cash dividends. European discrete dividends use escrowed spot. 2D Heston supports European exercise without future cash dividends and requires strict market Heston parameters.

### Algorithm

For 1D, use a log-spot sinh grid with 200 points concentrated at log strike. The domain spans the lesser/greater log spot/strike plus/minus `5σ√T+|(r−q)T|`. Solve with four Rannacher startup intervals and 100 time steps; American exercise supplies interior intrinsic payoff constraints. Interpolate at log spot and scale by quantity. At zero volatility, bypass the PDE: maximize discounted deterministic payoff at maturity, also at zero and any interior stationary time for American exercise.

For 2D, use 200 log-spot and 80 variance points, 100 time steps and two startup damping intervals. Log tails span at least spot factors 0.05 to 10 and widen to six standard deviations of mean integrated variance. The variance upper bound is the maximum of 1.5, five times long-run variance, 1.5 times initial variance and a six-sigma variance-tail bound; grids concentrate around log spot and min(initial,long-run variance), and each is a custom axis with a node exactly at log spot or at initial variance, built from the sinh map spaced evenly on either side of that node. Solve Heston ADI and read the value at the `(log S,v0)` node. Reject results outside `[0,S exp(-qT)]` for calls or `[0,K exp(-rT)]` for puts except `128×epsilon×max(bound,1)` roundoff, which is clamped.

### Selection, controls and conventions

Registry keys are `PdeCrankNicolson1D` and `PdeAdi2D`. Counts are adapter defaults; ordinary instrument model overrides do not expose these grid sizes. Both use expiry-equivalent constant r/q; lifecycle claims resolve before PDE setup.

### Limitations, failures and alternatives

The 1D adapter does not apply the explicit European arbitrage-bound check used by 2D. Fixed default grids can fail or be inaccurate in extreme tails and short expiries. A bounded result is not convergence evidence. Black/tree, Fourier and MC engines are implemented alternatives; no automatic fallback substitutes them on a PDE failure.

### Evidence

[ADI reference](../../../REFERENCES.md#in-t-hout-welfert-2009); inline cases in [pde.rs](../../../../finstack-quant/valuations/equity/src/equity_option/pricing/pde.rs) and [pde2d.rs](../../../../finstack-quant/valuations/equity/src/equity_option/pricing/pde2d.rs) and [test_alt_models.rs](../../../../finstack-quant/valuations/equity/tests/equity_option/test_alt_models.rs) locate deterministic-limit, grid-bound and cross-engine comparisons. Cross-engine agreement can share input assumptions; production convergence budgets remain unqualified.

## Independent numerical checks

- A European unit call with spot 100, strike 105, half-year horizon,
  volatility .20, a dividend of 3 discounted at .94, fixing discount
  .96 and payment discount .93 gives adjusted spot 97.18 and price
  3.8318908408 analytically. A separate 200-node, 100-interval
  calculation using the accepted 1D margin and startup gives
  3.8322777910. The matching put gives 7.3387658408 analytically and
  7.3389937581 on that grid.
- With spot and strike 100, rate .05, zero continuous yield,
  one-year maturity and volatility .20, a standalone American put
  projection gives 6.0828486268 at 200 by 100 and 6.0896907601 at
  1,200 by 1,000. A separate 3,000-step CRR tree gives 6.0901170825.
  At exactly zero volatility, the American call with spot 180,
  strike 100, rate .10, yield .05 and a four-year horizon has
  interior stationary time 2.1072103132 years with value 81.
- Independent Fourier quadrature reproduces the published Heston
  Case 1 call at 8.8948693601. This is a comparator for the
  stochastic law. The selected 2D domain and edge closure require
  independent PDE refinement.

## Numerical profile verification on 2026-12-30

The scoped equity PDE suite passed 23 ordinary tests in an isolated
checkout. The slow SPX Heston check also passed after joint spatial and
time refinement to the quadrupled grid. See [the exercise
comparison](../models-numerical/pde-exercise-projection.md#reconciliation-on-2026-12-30)
for the three-grid cost and error gates, and [the variance-edge
comparison](../models-numerical/black-scholes-and-heston-pde-bridges.md#reconciliation-on-2026-12-30)
for the independent zero-start prices. The [shared golden](../../../../goldens/data/pricing/quantlib/equity_option/spx_american_atm_put_1y_pde_quantlib.json)
retains the December 5 reference and tolerance. Neither pricing key
changed. These checks cover Rust and leave host execution to the host
suites.

## Reconciliation on 2027-01-01

Reconciled on 2027-01-01 across `finstack-quant/valuations/equity/src/`, `finstack-quant/valuations/src/instruments/`, and Python/WASM bindings to implement the accepted contract above. Rust equity/composition tests, QuantLib goldens, and host parity suites pass at revision `2fed2eb963`.

## Follow-up tracking

Scoped follow-ups were reconciled and closed on 2027-01-01; see the [scope follow-ups](../FOLLOW_UPS.md#equity-and-composition).
