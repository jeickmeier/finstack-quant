# MODELS-MONTE-CARLO-15: Rough Heston Volterra-history hybrid discretization

- Decision status: **Accepted — complete checked rough Heston paths and pricing package, 2026-11-11. Clauses 4–7, 9, 10 and 13 amended by the owner, 2026-12-22: moment-matched variance step**.
- Implementation status: The hybrid plan binds the complete model and knots, checks the 8,000-cell ceiling and exponential moment before draws and indexes history by the engine interval.
- Validation status: The existing independent references below remain the qualification basis. Wing bias, tail and host qualification remain open.
- Audit date: 2026-11-05. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope and coverage: [slice inventory](README.md), [file ledger](coverage.json).

## Accepted decision for checked rough Heston paths and pricing

1. **Select the fractional square-root variance law and its domain.**
   Set `alpha=H+1/2` and `K(u)=u^(alpha-1)/Gamma(alpha)`.
   Under the declared pricing measure, convolve drift
   `kappa*(theta-V)` and diffusion `sigma_v*sqrt(V)` with
   this kernel from origin, with initial variance `v0`.
   Keep typed `0<H<1/2`, finite positive `v0`, `kappa`,
   `theta` and `sigma_v`, finite `-1<rho<1` and positive
   finite spot, including subnormals. Both correlation signs
   are eligible. Use a checked immutable rough parameter
   record and validate strict restoration. Keep fractional
   `kappa` and `sigma_v` in model-years to power `-alpha`
   when variance rates are per model year. Apply no classical
   Feller or mean-reversion-to-leverage admission test.
   [Affine Volterra law](../../../REFERENCES.md#rough-heston-hybrid-paths-and-projection),
   [accepted Fourier domain](../models-analytic/rough-heston-riccati.md#accepted-decision-for-checked-rough-heston-pricing).

2. **Bind the model, carry and complete history to one actual grid.**
   Use the exact stored zero-origin knots `t_0,...,t_n` and
   widths `h_j=t_(j+1)-t_j`, including on irregular grids.
   Prepare the dedicated `rough_heston_hybrid` for the complete
   immutable model, typed Hurst and actual knots. A same-count
   grid or a changed model requires new preparation. Require
   finite signed flat rates with `C_j=(r-q)*h_j` or a checked
   cumulative carry increment at the actual endpoints. Bind
   the declared clocks and coverage. Keep carry distinct from
   the payoff settlement discount. The path starts from its
   qualified origin with empty history. An admitted origin-only
   raw grid returns its origin state without draws. Remove
   regenerated grids, reconstructed receiving times and hidden
   substeps or partial-history restart.
   [Accepted grids](../core-numerics/time-grids.md),
   [accepted carry](04-lognormal-diffusions.md#accepted-decision-for-checked-gbm-and-local-volatility-paths).

3. **Use checked normalized kernel weights on actual cells.**
   At receiving node `k` and cell `j<k`, let
   `A=t_k-t_j`, `B=t_k-t_(j+1)`. The drift weight is
   `D_kj=(A^alpha-B^alpha)/Gamma(1+alpha)` and the shared
   normal load is `Q_kj=D_kj/sqrt(h_j)`. At the newest cell
   `j=k-1`, use `B=0` exactly. For older cells evaluate
   the power divided difference using the actual width,
   `log1p` and `expm1` for close lags, preserving positive
   `B` near unit relative width. Retain the original H and
   `beta=1/2-H` so rounded `alpha` cannot select a limiting
   law. Use the accepted positive log-Gamma kernel. Carry
   scale through complete required products, with one kernel
   normalization. Propagate unresolved required weights.
   [Accepted special functions](../core-numerics/distribution-functions.md),
   [kernel references](../../../REFERENCES.md#rough-heston-hybrid-paths-and-projection).

4. **Sample the next variance from two non-negative draws.**
   For newest cell `j` let `D=D_(j+1)j` and
   `R_j=h_j^H*beta/[Gamma(1+alpha)*sqrt(2H)]`, the residual load
   of the singular kernel. Evaluate the residual directly without
   subtracting rounded variances or recovering `2H` from rounded
   `alpha`. The loads satisfy
   `D^2/h_j+R_j^2=h_j^(2H)/[2H*Gamma(alpha)^2]`. With
   `g=1/(1+kappa*D)` and conditional mean `xi` from clause 5, set
   `V_(j+1)=X_1+X_2`. Each part is an Andersen quadratic or
   exponential draw with mean `xi/2` and switch `psi_c=1.5`. Their
   variances are `(sigma_v*g)^2*xi*D^2/h_j` and
   `(sigma_v*g*R_j)^2*xi`. Use the shared QE kernel of
   [record 09](09-heston-qe.md): each part is its step without
   mean reversion over `2*(g*load)^2`. `X_1` carries the Brownian
   increment and gives
   `sigma_v*Chi_j=(X_1-xi/2)*h_j/(g*D)`, the sampled
   `sigma_v` times the integral of `sqrt(V)` against the variance
   driver. `X_2` is independent of it. Older cells retain only their
   projection onto the same increment.
   [Moment-matched step](../../../REFERENCES.md#gatheral-2022-hqe).

5. **Use full chronological drift and noise history.** For each
   completed cell `m` store the rate
   `y_m=kappa*(theta-V_(m+1))+sigma_v*Chi_m/h_m`. The conditional
   mean at node `k=j+1` is
   `xi=[v0+sum_(m<j) D_km*y_m+kappa*theta*D]/(1+kappa*D)`.
   Mean reversion is implicit on every cell. The deterministic
   recursion then stays between `v0` and `theta` on any grid,
   where an explicit step overshoots once `kappa*D` exceeds one.
   Retain every cell. `X_2` affects later cells through the state
   and is not in the noise history. Use deterministic checked
   signed accumulation in scale. Bind history to a checked integer
   interval index and fresh state per leg. Remove the
   floating-point step counter and NaN sentinel.

6. **Match conditional moments and reach zero only as a limit.**
   For positive `xi` the draw has conditional mean `xi` and
   conditional variance
   `(sigma_v*g)^2*xi*(D^2/h_j+R_j^2)`. The mean of the variance
   therefore follows the implicit recursion of clause 5 while `xi`
   stays positive. Do not floor a Gaussian variance: that raises
   the mean on every step where it binds. The conditional mean
   itself can be negative, when mean reversion acts on a spike
   whose `X_2` part the history does not carry. Then set
   `V_(j+1)=0` and `Chi_j=0`, the limit in law of both draws as
   `xi` falls to zero. Prior history stays active, so zero does not
   absorb. Reject invalid opening state and unresolved numerical
   results before the draw. Remove input clamping, variance floors
   above zero, redraws and path dropping.

7. **Advance spot with the trapezoidal variance and exact step mean.**
   Set `I_j=h_j*(V_j+V_(j+1))/2`. The log spot moves by
   `C_j+L_1+L_2-(1-rho^2)*I_j/2+sqrt((1-rho^2)*I_j)*Z_independent`
   with `L_i=A_i*X_i-log E[exp(A_i*X_i)|F_j]`,
   `A_2=-rho^2*h_j/4` and
   `A_1=rho*h_j/(sigma_v*g*D)-rho^2*h_j/4`. This is
   `rho*Chi_j-I_j/2` with its exponential mean divided out, so
   `E[S_(j+1)|F_j]=S_j*exp(C_j)` exactly. The moment of `X_1`
   exists in every state when `5*rho*sigma_v*g*D<3`. That always
   holds for `rho<=0`. For `rho>0` check it for every cell before
   any draw and reject the grid otherwise. Preserve ordered normals
   `(Z_independent,Z_1,Z_2)` in every positive cell and negate all
   three on an antithetic leg. Apply correlation once inside the
   scheme. Commit both coordinates and the history position
   together, or fail with the estimator, leg, cell and operation.
   [Accepted engine](01-engine-and-estimation.md#accepted-decision-for-checked-monte-carlo-execution-and-estimation),
   [accepted Philox](02-random-streams.md#accepted-decision-for-checked-philox-streams-and-seed-derivation).

8. **Apply the resource guard through every caller.** Retain
   the existing inclusive `8,000` actual interval limit in
   the shared plan. Preflight triangular entry counts, all
   coefficient tables, residual and history buffers, capture,
   byte layouts, concurrent storage and aggregate work
   across legs using checked arithmetic and fallible
   reservation. Report quadratic setup and history work per
   path. The ceiling is a resource admission rule. The caller
   qualifies feasible work and accuracy within it. Remove
   the warning-only split between low-level and raw routes.
   Fail before draws on inadmissible resources. No memory
   window or alternate approximation on failure.

9. **Use direct European estimators with an exact first moment.**
   Clause 7 gives `E[S_T]=S_0*exp(sum C_j)` on every admitted grid,
   so discounted spot is a grid martingale and call and put
   expectations satisfy parity. Use direct call and put
   observations, with complete antithetic pair means when selected
   and the accepted fixed-budget inference. Put payoffs are bounded.
   Squared-normal and exponential draws have exponential tails,
   so the subquadratic growth bound of a Gaussian recursion does not
   apply. No bound on powers of spot above one is claimed. A call
   standard error is a sample diagnostic until its second moment is
   qualified. Continuum moment explosions, refinement-uniform
   inference, finite normal support and rounded range are separate
   questions.
   [Continuum moment references](../../../REFERENCES.md#rough-heston-hybrid-paths-and-projection).

10. **Use classical and deterministic laws as qualification limits.**
    As `H` approaches `1/2` on a fixed grid the residual load
    vanishes, `X_2` tends to `xi/2` and the history becomes the
    previous variance. The step then has the mean
    `xi=(V_j+kappa*theta*h_j)/(1+kappa*h_j)` and the variance
    `sigma_v^2*h_j*xi/(1+kappa*h_j)^2` of an implicit square-root
    step. Its law is not the classical QE law: the variance cannot
    fall below `xi/2` in one step. The stochastic domain stays open
    at that boundary. For vanishing `sigma_v`, compare grid
    convergence with deterministic fractional relaxation
    `theta+(v0-theta)*E_(alpha,1)(-kappa*t^alpha)` and
    integrated variance `theta*T+(v0-theta)*T*E_(alpha,2)(-kappa*T^alpha)`.
    The implicit recursion converges to both at first order.
    Use exact endpoint and zero-volatility values in independent
    references. Preserve separate rough Fourier, classical
    QE-M and rough Monte Carlo admissions and methods.
    [Accepted Fourier limit references](../models-analytic/rough-heston-riccati.md#independent-bounded-reference-checks).

11. **Reconcile the existing raw and host contracts.** Require
    explicit `rough_heston_hybrid` selection. Use the model
    block's `v0` once, with only initial spot in the raw
    request. Build internal `[spot,v0]` and publish checked
    spot and variance at actual nodes. Retire
    duplicate bitwise initial-variance checks and generic
    Markov stepping. Reconcile existing Rust, Python and WASM
    raw and pricing paths, model state, strict wire schemas,
    declarations, errors and parity. Keep kernel preparation
    and stepping Rust-owned.
    [Raw simulation owner](28-capture-and-simulation-contracts.md).

12. **Reconcile the equity pricing owner.** Preserve dated
    exercise and settlement resolution and live European
    eligibility without future cash dividends. Resolve only
    the active model and market dependencies. Share the
    qualified rough market scalars on the overlap with Fourier,
    with separate numerical controls and admission. Use one
    actual grid and explicit estimator count, seed, pairing
    and execution selection under records 01 and 02. Apply
    the qualified native payoff discount once. Preserve signed
    quantity, currency and truthful sampled zero uncertainty.
    Market fit, settlement, model selection and risk acceptance
    stay with the product owner.
    [Equity rough-volatility adapters](../valuations-equity-and-composition/11-rough-volatility-adapters.md).

13. **Qualify the scheme, estimator and pricing use independently.**
    Check kernel and conditional moments, same-count binding
    failures, the zero boundary, the exact step mean, replay and
    resource behavior. Use independent one- and two-cell
    references and compare grid prices and fractional means with
    separately qualified finite-H continuum evidence. Measure grid
    bias, numerical and tail failures separately from sampling
    uncertainty. Price and monitoring accuracy remain
    product-specific. Existing MC/Fourier agreement is
    cross-method evidence within the workspace.

## Implementation and numerical evidence

The process validates the full rough parameter record on restoration.
Setup now checks every cell before sampling and shares coefficient
tables across legs. History stores the innovations alone. The engine
supplies the integer interval index. Direct calls and puts retain the
moment-matched law of the December amendment. In particular, a sampled
call standard error is still only a diagnostic. The wing evidence
below does not support a blanket accuracy claim at 100 steps.

The equity route uses the [rough pricing controls](14-rough-bergomi.md#implementation-and-numerical-evidence)
on its uniform grid. It applies the dated discount to the signed European
payoff in the engine. All seven ATM comparisons passed with 200,000
antithetic groups and 100 steps per case. These comparisons use the
finite-H Riccati references in the [discretization tests](../../../../finstack-quant/models/src/monte_carlo/discretization/tests/rough_heston.rs).
The host replay cases use independent Philox draws, gamma-normalized
weights and exponential moments of the two conditional variance draws.

## Historical audit observations and limitations

The scheme uses the stored knots for kernel weights and requires
identical knots and Hurst exponent from the engine. It uses a
floating-point step counter. Raw dispatch defaults to the hybrid and
builds internal variance from the model's `v0`. The equity route uses a
fixed uniform budget of 100 steps and 100,000 paths.

The scheme follows the author's published HQE code in the half-and-half
split of the mean, the switch at 1.5 and the trapezoidal spot variance.
It departs from that code on purpose:

- The noise variance uses `xi` alone. HQE averages it with the current
  variance `V_j`, weight `2H/(1+2H)`. That average leaves the ratio of
  variance to mean unbounded, so with `rho>0` the conditional spot mean is
  infinite in some states. With `rho=.6` and `sigma_v=.5`, 4% to 6% of paths
  met such a state. Prices with negative correlation are as accurate either way.
- Mean reversion is implicit in the drift history. HQE puts it in a
  Mittag-Leffler kernel.
- Older cells use average kernel weights, as clause 3 states, not
  root-mean-square weights. At-the-money prices differ by less than 0.03%.
- The spot step divides out the exact exponential mean. HQE subtracts half the
  realized variance.
- A non-positive conditional mean gives exact zero variance. HQE floors the
  variance at `1e-10`.

The remaining bias is largest for small `H` and out-of-the-money calls. At
100 steps case A below overprices the 110 call by 1.9% (0.016 on spot 100) and
the 120 call by 8.6% (0.019, standard error 0.002). More steps remove it
slowly: at 200 steps the 120 call is 5.5% too high and the 110 call has not
measurably improved. Cases B and D stay within 0.6% at strikes from 80 to 120.

## Independent examples and qualification

| Example | Expected result or limitation |
| --- | --- |
| `H=.25`, unit newest cell, unit diffusion amplitude | The shared load is `1.08806525213`, residual `.38468915908`, and noise variance `1.33187174201`. At node 2 the old load for `[0,1]` is `.74183508803`. |
| `H=.25`, older cell `[0,2^-60]` at node `1` | The two individually rounded lags coincide. The actual width gives a drift weight about `7.078096261e-19` and shared load `7.600047990e-10`. |
| `H=nextDown(.5)` and newest width `1` | `alpha` rounds to one. The newest residual remains positive, about `5.551115123e-17`. |
| Stored interval `[2^-53,1+2^-52]` | Its width rounds to one. Reconstructing the endpoint loses a representable increment. Kernel geometry uses the stored receiving time. |
| `H=.25,kappa=1,theta=v0=.04,sigma_v=.2`, unit intervals, `Z_1=-1` then zero, `Z_2=0` | The first cell has mean `.04`, variance `4.887584e-4` and `psi` of `1.08613` and `.13577` for its two parts. The variances are `.02058878494` and `.02666424243`. |
| `H=.1,kappa=2,theta=v0=.04,sigma_v=.3`, first cell of 1% of a year | Quadrature over both draws gives mean `.04` and variance `.00248099`. The two parts are zero with probability `.550139` and `.467611`, so the variance is zero with probability `.257251`. |
| Formal `H=1/2` reference, `kappa=1,theta=v0=.04,sigma_v=.5`, one unit cell | Mean `.04` and variance `.0025`, with a variance floor of `.02` from the degenerate second part. |
| Two cells `[0,.5,1]`, `H=.25,kappa=1,theta=v0=.04,sigma_v=.2,rho=-.7,S0=100,K=102`, total carry `.03`, discount `.97` | Quadrature over the four variance draws gives put PV `7.0186` and call PV `8.0327`. The grid forward is `103.045453395`, equal to `100*exp(.03)`. |
| Deterministic reference `H=.25,v0=.09,theta=.04,kappa=.5,T=1` | Continuum integrated variance is about `.07757589337`. The implicit recursion with trapezoidal areas gives `.07926040924` on two equal cells and `.07758718784` on 256 cells. |

At-the-money calls at 100 steps against an independent fractional Adams
solution with Lewis inversion. Zero rates, spot and strike 100, one year,
24 independent runs of 100,000 antithetic paths of an independent NumPy
implementation. The last column floors a Gaussian variance at zero, the
method this record accepted before 2026-12-22 (six runs).

| Case: `H, kappa, theta=v0, sigma_v, rho` | Reference | Error (standard error) | Floored Gaussian |
| --- | --- | --- | --- |
| A: `.05, 1e-6, .0256, .40, -.65` | `4.5471` | `-0.92% (0.08%)` | `+42.9%` |
| B: `.10, .3, .04, .30, -.70` | `6.9239` | `-0.29% (0.07%)` | `+8.2%` |
| C: `.12, .1, .04, .33, -.68` | `6.6202` | `-0.31% (0.06%)` | `+8.3%` |
| D: `.20, 1, .04, .30, -.70` | `7.3388` | `-0.18% (0.07%)` | `+1.1%` |

Bayer and Breneis publish the largest implied-volatility error of HQE over 16
log strikes from -0.1 to 0.05, for `H=.1`, `T=1`, `kappa=.3`,
`theta=.0667`, `v0=.02`, `sigma_v=.3` and `rho=-.7`. They report 8.12%,
4.59%, 2.24%, 1.16% and 0.73% on 4, 8, 16, 32 and 64 steps. The same measure
for this step is 6.88%, 3.85%, 1.97%, 0.99% and 0.51%, with standard errors up
to 0.10%, so it halves with each doubling of steps. This is evidence of
similar accuracy, not of an identical scheme.

## Evidence

Existing source and selected tests were inspected.
[Process](../../../../finstack-quant/models/src/monte_carlo/process/rough_heston.rs),
[hybrid](../../../../finstack-quant/models/src/monte_carlo/discretization/rough_heston.rs) and
[tests](../../../../finstack-quant/models/src/monte_carlo/discretization/tests/rough_heston.rs),
[raw dispatch](../../../../finstack-quant/models/src/monte_carlo/simulate/runner.rs),
[equity MC route](../../../../finstack-quant/valuations/equity/src/equity_option/pricing/rough_heston_mc.rs),
[market scalars](../../../../finstack-quant/valuations/equity/src/equity_option/pricing/rough_heston_market.rs),
[Python raw route](../../../../finstack-quant-py/src/bindings/models/monte_carlo/engine.rs),
[WASM raw route](../../../../finstack-quant-wasm/src/api/models/monte_carlo.rs).
