# Structural model register · 30 December 2026

The reference is the public `Presets` module in the
[pinned MacroEconometricModels.jl release](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/structural).
Its public Julia help entries give the full keyword specifications.
The 30 structural guides name 32 economy constructors. Julia also
publishes `sims_2003` and seven composable equation blocks.

The [routine Julia study](../../../../goldens/data/econ/julia/structural.md) checks the types of all
40 default constructors. The [offline study](../../../../goldens/data/econ/julia/structural_presets_check.jl)
compares public Julia numerical results with fixed analytical targets
and independent scalar root calculations. The tables below identify
the scope of each comparison. These checks qualify selected properties of
the reference models only. Complete replication of published calibrations
and cross-host agreement on those models remain open. See
[the exceptions](#unresolved-reference-results) before using a result.
The separate three-equation monetary study uses its own calibration.

Calibration entries are selected public defaults or explicitly identified
guide examples. Greek letters denote model parameters. Probabilities,
discount factors, elasticities and shares are dimensionless. Rates and
shock standard deviations are decimals per model period unless otherwise
marked. In discrete time stocks enter the period before decisions and
innovations arrive on impact. Annualization requires a separately specified
frequency. Asset, income and debt grids are in each model's own output or
income units. Grid counts denote nodes. A solver column describes the
applicable public workflow, independent of which methods ran here.

## Aggregate dynamics, preferences and default

| Preset | Origin and variables | Selected calibration | Solver | Independent control |
| --- | --- | --- | --- | --- |
| `smets_wouters_2007` | Smets & Wouters (2007), quarterly output, inflation, interest, wages and investment with seven observables | Depreciation 0.025, inflation coefficient ≈2.02947, rate persistence ≈0.81532 | First-order policy, ABCD, likelihood | Steady nominal rate, inflation and growth |
| `caldara_ez_rbc` | Caldara et al. (2012), accumulated capital, consumption and recursive continuation utility | β 0.99, risk aversion 40, intertemporal elasticity 1.5 | Recursive perturbation | Consumption, capital, output and investment |
| `bansal_yaron_2004` | Bansal & Yaron (2004), persistent consumption growth, risk and equity payoffs | β 0.998, risk aversion 10, elasticity 1.5 | Third-order perturbation and pricing moments | Growth, variance and log discount |
| `rudebusch_swanson_2012` | Rudebusch & Swanson (2012), nominal bonds at distinct maturities and sticky-price inflation | β 0.99, risk aversion 75, elasticity 0.5 | Higher-order solution and yields | Marginal cost and two log discounts |
| `basu_bundick_2017` | Basu & Bundick (2017), output and pricing under uncertainty shocks | β 0.994, risk aversion 80, elasticity 0.95 | Higher-order perturbation | Rental cost, marginal cost, gross inflation and rate |
| `arellano_2008` | Arellano (2008), income and maturing debt before the default and issuance decision | β 0.953, risk aversion 2, risk-free rate 0.017 | Discrete debt and price iteration | One-period price on a small discrete grid |
| `hatchondo_martinez_2009` | Hatchondo & Martinez (2009), outstanding long debt, default, rollover and price | β 0.95, risk aversion 2, risk-free rate 0.01 | Interpolated issuance and price iteration | Default penalty and discrete long-bond price |
| `chatterjee_eyigungor_2012` | Chatterjee & Eyigungor (2012), long debt and within-period income shocks | β 0.954, risk aversion 2, risk-free rate 0.01 | Integrated discrete choice | Default penalty and discrete long-bond price |

## Households, firms and intermediaries

| Preset | Origin and variables | Selected calibration | Solver | Independent control |
| --- | --- | --- | --- | --- |
| `krusell_smith` | Krusell & Smith (1998), wealth, employment, aggregate capital and productivity | Capital share 0.36, β 0.99, depreciation 0.025 | Household grid, stationary distribution, sequence space | Earnings law and asset clearing |
| `huggett` | Huggett (1993), end-of-period riskless saving under idiosyncratic earnings risk | Borrowing limit −2, upper bound 4, 300 nodes | Household grid and bond clearing | Income law and zero net bond supply |
| `one_asset_hank` | Release's single-asset heterogeneous New Keynesian model, savings, income and rates | Capital share 0.36, β 0.986, depreciation 0.025 | Endogenous grid and sequence space | Earnings law and asset clearing |
| `two_asset_hank` | Kaplan, Moll & Violante (2018), liquid debt and illiquid capital with portfolio adjustment | Capital share 0.36, β 0.986. Guide uses 50 nodes per asset | Two-asset household grid and sequence space | Earnings law only |
| `khan_thomas` | Khan & Thomas (2008), installed plant capital and lumpy investment | 16 capital nodes, 3 productivity states, depreciation 0.069 | Stationary plant policies and sequence space | Plant productivity law only |
| `bewley_banks` | Jamilov & Monacelli (2026), intermediary net worth, returns and loan supply | 25 wealth nodes, 3 shocks, β 0.99 | Invariant distribution and credit clearing | Return shock law and credit clearing |
| `dcegm_retirement` | Iskhakov et al. (2017), wealth and discrete retirement before terminal consumption | 100 wealth nodes, 20 periods, β 0.98 | Discrete-continuous grid and nonlinear transition | Competitive wage, terminal consumption and retirement choice |

## Labour search and generations

| Preset | Origin and variables | Selected calibration | Solver | Independent control |
| --- | --- | --- | --- | --- |
| `dmp_shimer_2005` | Shimer (2005), unemployment, vacancies and Nash wages | Bargaining weight 0.72, benefit 0.40, separation 0.034 | Matching flow and first-order solution | Nine steady labour market outcomes |
| `dmp_hagedorn_manovskii_2008` | Hagedorn & Manovskii (2008), matching and bargaining with high outside value | Weight 0.052, benefit 0.955, separation 0.034 | Matching flow and first-order solution | Nine steady labour market outcomes |
| `cet_2016_sam` | Christiano, Eichenbaum & Trabandt (2016), employment and alternating wage offers alongside monetary policy | β 0.99, matching parameter 1.27 | Search blocks and linear solution | Steady marginal cost, inflation and rate |
| `hank_sam_gkn` | Gornemann, Kuester & Nakajima (2021) and Ravn & Sterk (2017), assets and time-varying job transition rates | Endogenous risk, β 0.985, risk aversion 2 | Endogenous-transition sequence space | Employment law without immediate rematching |
| `blanchard_olg` | Blanchard (1985), survival, annuity wealth, public debt and capital | β 0.96, survival 0.98, depreciation 0.08 | Stationary root and saddle path | Ramsey capital, consumption, rate and wage |
| `lifecycle_olg` | Auerbach–Kotlikoff and İmrohoroğlu et al. finite ages, pensions, survival and age-specific asset policies | 60 ages, retirement age index 45, survival 0.99 | Backward policies and forward distribution | Terminal consumption and zero saving |
| `continuous_aiyagari` | Continuous-time Aiyagari model, wealth drift, idiosyncratic jumps and invariant density | Annual discount rate 0.05, depreciation 0.05, risk aversion 2 | Upwind HJB and stationary Kolmogorov equation | Income density, labour and asset clearing |
| `kmv_two_asset` | Kaplan, Moll & Violante (2018) and Achdou et al. (2022), liquid and illiquid wealth in continuous time | Discount rate 0.06, asset rates 0.05 and 0.02 | Two-dimensional HJB and Kolmogorov equation | Stationary income probabilities only |

## Information and expectations

| Preset | Origin and variables | Selected calibration | Solver | Independent control |
| --- | --- | --- | --- | --- |
| `sims_2003` | Sims (2003), noisy tracking of a persistent target | Persistence 0.9, innovation SD 1, capacity 0.5 bit | Shannon channel and Kalman filtering | Default prior and posterior variance |
| `luo_2008` | Luo (2008), permanent income and consumption tracking | Persistence 0.9, β 0.99, capacity 0.5 bit | Linear-quadratic attention | Default prior and posterior variance |
| `mackowiak_wiederholt_2009` | Maćkowiak & Wiederholt (2009), price decisions with aggregate and idiosyncratic signals | Aggregate persistence 0.9, SD 0.01 | Shared-capacity attention | One-bit allocation and price impulse under white noise |
| `mackowiak_wiederholt_2015` | Maćkowiak & Wiederholt (2015), strategic attention and aggregate cycles | Capacity 3 bits, complementarity 0.85, β 0.99 | Multi-block attention fixed point | Full-information price, output and inflation paths |
| `woodford_2003` | Woodford (2003), higher-order beliefs and private signals | Precision 1, complementarity 0.85, persistence 0.9 | Dispersed-information moving average | Equal-variance signal extraction on impact |
| `afrouzi_yang_2021` | Afrouzi & Yang (2021), demand and price-setting under information costs | Cost 1e−6 per nat, β 0.99, slope 0.15 | Dynamic attention and equilibrium | Costless-information monetary impact |
| `hank_ri` | Release's inattentive household extension, asset decisions and endogenous signal gain | Capacity 0.5 bit | Sequence space with endogenous gain | Earnings law and asset clearing |
| `mankiw_reis_2002` | Mankiw & Reis (2002), price cohorts updating at random dates | Update probability 0.25, monetary persistence 0.5 | Sticky-information moving average | Inflation and output impact |
| `mankiw_reis_2007` | Mankiw & Reis (2007), price, wage and consumer information vintages | Each update probability 0.25 | Multi-cohort moving average | Three-period shock paths and flexible-price monetary impact |
| `trabandt_2007` | Trabandt (2007), lagged consumption, inertial rate rule and delayed price information | Price updating 0.25, β 0.99, habit 0.65 in the guide | Sticky-information moving average | Three-period shock paths and flexible-price monetary impact |

## Composable blocks

These are simultaneous equations or market-clearing residuals.
The offline study checks every listed output on an explicit one-period path.

| Block | Origin and variables | Selected default |
| --- | --- | --- |
| `asset_market_block` | Aggregate wealth and capital clearing in a production economy | Exogenous labour |
| `bond_market_block` | Huggett bond clearing | Net supply 0 |
| `cobb_douglas_firm_block` | Competitive production and factor payments | Capital share 0.36, depreciation 0.025 |
| `credit_market_block` | Jamilov & Monacelli loan-market residual | Capital share 0.36 |
| `kt_wage_clearing_block` | Hansen–Rogerson wage condition in Khan & Thomas | Consumption coefficient 2.4 |
| `two_asset_firm_block` | Production, asset returns and fiscal payments in a two-asset model | Capital share 0.36, liquid supply 2 |
| `two_asset_market_block` | Simultaneous bond and capital clearing | Liquid supply 2 |

## Offline numerical study

Run `mise run econ-julia-test --stage 12` from the repository root.
The final process checks every public preset and fails if a constructor
lacks a numerical control. The study uses no Quant outputs as targets.

Julia 1.13.5 with MacroEconometricModels 2.1.0 passed 67 scalar or
array comparisons across all 33 economies and seven blocks on 30 December
2026. The largest absolute errors below are rounded up in model units.

| Scope | Comparisons | Tolerance | Largest error |
| --- | ---: | ---: | ---: |
| Analytical values and scalar roots | 46 | 1e−10 | 1.35e−11 |
| Equation blocks | 13 | 1e−12 | 1.12e−16 |
| Iterative capacity allocation | 2 | 1e−8 | 4.02e−10 |
| Heterogeneous market clearing | 6 | 1e−6 | 1.11e−7 |

Clearing tolerances concern aggregate residuals only. Deterministic aggregate
steady states additionally require convergence and residual at most 1e−9.
The discrete debt fixed points require 1e−10. Impulses start on impact
with one standard deviation of the named innovation.

### Independent targets

The following calculations were made outside the runner. The script
stores their numerical values explicitly. All unmentioned parameters
retain the pinned defaults.

- **Balanced growth.** In Smets–Wouters, gross nominal interest is
  `(1 + inflation/100)(1 + constebeta/100)(1 + growth/100)^csigma`.
  The net rate in percentage points is 1.589136486. In Caldara and the
  survival-one, zero-debt Blanchard limit,
  `K = [α/(1/β − 1 + δ)]^(1/(1−α))`, `Y = K^α`, `I = δK`,
  `C = Y − I` and `w = (1−α)Y`. The two capital levels are 37.989254
  and 5.446807, respectively.
- **Preferences.** In deterministic Bansal–Yaron, the variance state is
  0.0078² and log discount is `log(0.998) − 0.0015/1.5`. Elasticity 6 gives
  marginal cost 5/6 in Rudebusch–Swanson and Basu–Bundick. Real and
  nominal log discounts are `log β` and `log(β/1.005)` in the former.
  The latter has rental cost `1/β − 1 + δ` and nominal return `1.005/β`.
  Higher-order risk corrections and premia remain untested here.
- **Matching.** Free entry and Nash bargaining imply
  `κ(1−β(1−s)) = q(θ)(1−w)` and `w = (1−η)b + η(1+κθ)`. A separate
  base R `uniroot` solve on [0.00001, 3] with tolerance 1e−14 and
  filling functions `0.45 θ^(−0.72)` and `(1+θ^1.27)^(−1/1.27)`
  gives θ of 0.9641996795 and 0.7096770052. With `f = θq`,
  employment is `f/(s+(1−s)f)`, pre-match unemployment is
  `1−(1−s)n`, vacancies are `θu`, matches are `sn` and job value
  is `κ/q`. The separate CET control checks unit marginal cost,
  zero inflation and a 1/β−1 rate. It does not identify bargaining dynamics.
- **Debt.** All three discrete cases use a 9 × 5 grid with net foreign
  assets from −0.01 to 0.01, a 4% rate and heavy default penalties.
  The Arellano output cap fraction and Hatchondo–Martinez loss fraction
  are both 0.5. Chatterjee–Eyigungor uses quadratic coefficients 0 and
  0.5. With full repayment, prices satisfy
  `q(1+r) = δ + (1−δ)(coupon + q)`. Every cell has target 25/26
  for full maturity and 157/180 for δ = 0.05 and coupon = 0.03.
  At unit income the default penalties at the original calibrations leave
  0.95 and `1 − (−0.18819 + 0.24558) = 0.94261` in the long-debt cases.
- **Income and markets.** Symmetric Rouwenhorst chains have binomial
  stationary probabilities with success probability 1/2 and one fewer
  trial than states. Huggett uses a two-state flow balance with exit
  probabilities 0.075 and 0.5. In HANK-SAM the unemployed share is
  `0.034/(0.034+0.45)`. Both continuous models have equal jump rates,
  hence equal income probabilities. Aiyagari labour is then 0.15.
  The six tested equilibrium residuals must vanish by the named clearing
  conditions. This leaves two-asset policies, distributional transitions
  and endogenous attention gains unverified.
- **Retirement.** With capital rental 0.30 and depreciation 0.06, the
  retirement model's competitive capital/labour ratio is one and wage
  is 0.64. At terminal cash 8 and zero bequests each conditional policy
  spends 8. A retiree stays retired and an active worker avoids the unit
  work cost when future earnings no longer matter. For the life-cycle
  model, unit pension and zero interest imply final consumption
  `1 + a/0.99` with annuity insurance at asset endpoints 0 and 60.
  Final saving vanishes at all 200 × 5 nodes.
- **Information.** A half bit halves prior variance in Sims and Luo.
  The stationary posterior solves `2V = 0.9²V + 1`. For the 2009
  Maćkowiak–Wiederholt white-noise case, both innovation variances are one.
  With complementarity 0.85, the unobserved aggregate target has weight
  0.15², below the residual idiosyncratic variance 1/4 after one bit.
  All capacity goes to the idiosyncratic signal and the price gain is
  3/4. Under infinite capacity in the 2015 model aggregate prices track
  nominal demand, output is neutral and inflation equals price changes.
  For Woodford with zero persistence and complementarity, unit signal
  and noise variances give equal price and output responses of 0.5.
- **Monetary impacts.** With free information, zero smoothing and
  transitory policy in Afrouzi–Yang, `π=0.15y`, `y=−i` and
  `i=1.5π+0.125y+0.01`. In Mankiw–Reis (2002), predetermined
  expectations give `0.75π=0.025y` and `π+y=0.01` on impact.
  For the 2007 and Trabandt models the default productivity and policy
  paths use the AR(1) responses `σρ^h` at h = 0, 1 and 2. With all
  agents updating, no habit, no policy smoothing and a transitory
  policy shock, flexible prices neutralize real activity. The Taylor
  rule requires inflation of `−σ_m/1.5`. The default endogenous
  response paths remain outside these controls.
- **Blocks.** Unit capital, productivity and fixed labour yield output
  one, wage 0.64 and net return 0.335. Liquid interest of 5% on supply
  two costs 0.1 in taxes. The separate residuals use wealth 3 less
  capital 1, wealth 3 less zero bond supply, liquid assets 5 less
  supply 2, loans 2 less demand 1 at a rental rate of 0.36 and wage 2
  less 2.4 times unit consumption.

### Unresolved reference results

These four diagnostics use the unmodified Julia 1.13.5 project and
MacroEconometricModels 2.1.0 at commit `6df1a431`. They are excluded
from the successful comparisons above. After preparing the project
with `mise run econ-julia-test --stage 12`, reproduce the diagnostics
from the repository root. All unspecified keywords take the pinned
[household and firm defaults][ha] or [debt defaults][debt].

```sh
export JULIA_DEPOT_PATH="$PWD/target/econ-julia/depot:" JULIA_LOAD_PATH='@:@stdlib'
export OPENBLAS_NUM_THREADS=1
project=goldens/data/econ/julia
"$(mise where julia@1.13.5)/bin/julia" --startup-file=no --threads=1 \
  --project="$project" - <<'JULIA'
using MacroEconometricModels
const P = MacroEconometricModels.Presets
try
    @show steady_state(P.two_asset_hank())
catch err
    showerror(stdout, err, catch_backtrace())
    println()
end
kt = steady_state(P.khan_thomas())
@show kt.converged kt.block_states[:plants].iterations kt.aggregates kt.residual_norm
common = (n_b=9, n_y=5, b_min=-0.01, b_max=0.01, r_f=0.04, tol=1e-10, max_iter=1200)
ce = solve(P.chatterjee_eyigungor_2012(; d0=0., d1=0.5, common...))
hm = solve(P.hatchondo_martinez_2009(; loss_fraction=0.5, common...))
for x in (ce, hm)
    @show x.block.mode x.converged x.iterations x.residual x.q x.default_prob x.default_policy
end
@show ce.block.income.states ce.block.income.transition[5, :] ce.V ce.b_policy[3, 5]
JULIA
```

#### Two-asset HANK

The [two-dimensional preset branch][dispatch] calls
`_two_asset_steady_state` at line 694, which raises `UndefVarError`
before any equilibrium iteration. The pinned [two-asset implementation][two]
defines `_ha_two_asset_steady_state`. The [general solver][general]
uses that longer name. The preset needs upstream dispatch repair before
its default 50 × 50 asset grid can be qualified through this public API.
The earnings distribution comparison exercises only the income process.

#### Khan–Thomas

The [public entry point][entry] and [multi-block dispatcher][multi] forward
a 1e−10 tolerance and 60 iterations to the [wage iteration][wage]. It
keeps the best point seen and returns `converged=false`. Output 0.5078665625
less investment 0.1011340535 gives consumption 0.4067325090. The household
condition requires `w = 2.4 C = 0.9761580215`. The reported wage
1.0119658879 misses by 0.0358078664.

The reported wage coincides within 6e−10 with the frictionless starting
wage. In the [frictionless initializer][frictionless], optimal capital,
output and consumption all scale with `w^(−ν/(1−α−ν))`. The half-damped
wage update therefore has local slope `(1−ν/(1−α−ν))/2 = −2.576923`
at the frictionless fixed point for α = 0.256 and ν = 0.64. This explains
why damping alone offers no convergence guarantee. The lumpy plant
economy has a different response. Its result exposes no iterate history
to identify the failure mechanism more precisely.

#### Chatterjee–Eyigungor

The integrated backend stopped after 1,200 iterations with residual
4.7419341e−5. All 45 prices agree with 157/180 within 3e−16 and all
default probabilities vanish. The [solver][ce-update] measures the
Bellman residual before its 20 Howard corrections. The returned value
array includes those corrections.

An independent lower bound also rules out convergence of that returned
array. In Julia cell `[3,5]`, assets are −0.005 and income is
1.2925891702376642. Repaying and choosing −0.0025 for every transitory
shock is feasible. The [budget][budget] gives consumption `c + m` with
`c = y + 0.0785 b − q(b′,y)(b′−0.95 b) = 1.2902341702376641`.
Multiplying row 4 of the returned value array by 0.954 and weighting
with row 5 of the income transition matrix gives 3.5911849281972605.
For risk aversion two, the uniform average of `1−1/(c+m)` is
`1−log((c+0.006)/(c−0.006))/0.012`. Adding the continuation gives
3.81612623602425, already 6.11e−6 above the reported 3.81612012385409.
This proves a value-function error even without optimizing over actions.
At zero transitory shock the same choice gives 3.8161318231 against
3.8161224778 for the stored choice +0.0025 with the returned continuation.
It does not isolate the cause of the iteration failure.

#### Hatchondo–Martinez

The interpolated backend converged in 189 iterations with residual
9.64017e−11. Every default indicator is false and every default
probability is zero. The price at `[1,1]` is 0.8716964578. The gap
from 157/180 comes from the [repayment quadrature][hm-update].
Nonnegative positions receive the risk-free price directly. For debt,
the no-default branch integrates the normal density over ±5 standard
deviations with [12 Gauss–Legendre nodes][nodes] and no normalization.

Independently forming the 12-point Legendre rule by diagonalizing the
symmetric tridiagonal matrix with zero diagonal and off-diagonals
`j/√(4j²−1)` for j = 1,…,11 gives normal mass `M = 0.999944147166`.
For eigenvalues x and orthonormal eigenvectors U, the mass is the sum
of `10 U[1,j]² ϕ(5x[j])`, where ϕ is the standard normal density.
The exact truncated mass is 0.999999426697. Even a constant risk-free
continuation therefore yields at most `M × 157/180 = 0.8721735061`.
Using the minimum continuation throughout gives the lower fixed-point
bound `0.0785 M/(1.04−0.95 M) = 0.8716596125`. The observed debt prices
lie within these bounds. Convergence here certifies the discretized
iteration only. The analytical no-default target stays unchanged.

[ha]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/presets/ha_presets.jl#L170-L310
[debt]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/presets/sovereign_presets.jl#L148-L282
[dispatch]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/dsl/agent_solvers.jl#L681-L700
[two]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/dsge/heterogeneous/two_asset_ge.jl#L225-L252
[general]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/dsge/heterogeneous/steady_state.jl#L847-L866
[entry]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/dsl/solvers.jl#L1086-L1099
[multi]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/dsl/agent_solvers.jl#L917-L937
[wage]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/dsge/heterogeneous/firms.jl#L707-L765
[frictionless]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/dsge/heterogeneous/firms.jl#L138-L224
[ce-update]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/dsge/heterogeneous/sovereign_default.jl#L1708-L1786
[budget]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/dsge/heterogeneous/sovereign_default.jl#L1571-L1592
[hm-update]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/dsge/heterogeneous/sovereign_default.jl#L1356-L1421
[nodes]: https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/structural/dsge/heterogeneous/sovereign_default.jl#L896-L907
