# Pairs, baskets and mean reversion

Use an aligned security panel to estimate a hedge, score later observations and generate direction targets. The [worked example](README.md#pairs-and-baskets) follows a three-leg basket from exposure limits to holdout spreads. The [coverage matrix](#coverage-matrix) compares the choices available in Rust, Python and WASM.

The [proposed specifications](../../docs/plans/todo/ECON-2026-12-29-PAIRS-AND-BASKETS.md) cover sizing, portfolio risk budgets, stopping policies and copula extensions. Backtesting belongs to a future crate.

**Recommendation.** Use similarity to narrow a universe. Test the proposed economic relationship separately. Start with cointegration rank for integrated levels and minimum predictability for stationary candidate spreads. Freeze weights before testing later observations. A fast-reverting spread can be too small to cover costs.

## From signals to positions

[Targets](src/baskets/formation.rs) become known after observing a score. [Forward returns](src/signals/forward.rs) link dated signals to outcomes. Neither records fills for individual legs. Crediting the preceding price change to a new signal or counting hedge rebalancing as profit can reverse a backtest conclusion.

The examples measure statistical behavior only. To estimate net performance, specify execution times, trade units, borrow, capital and terminal treatment. [Reconcile cash and holdings](#validation-before-making-a-performance-claim) at each decision. [Do and Faff](https://research.monash.edu/en/publications/are-pairs-trading-profits-robust-to-trading-costs/) study commissions, impact and short fees. [Bowen and colleagues](https://papers.ssrn.com/sol3/papers.cfm?abstract_id=1611623) study execution delay.

## Coverage matrix

**Direct** means a public statistic or estimator. **Compose** requires additional inputs or decisions. **Open** identifies an extension without a direct implementation. [Krauss](https://onlinelibrary.wiley.com/doi/10.1111/joes.12153) surveys the major families. [Rad, Low and Faff](https://ideas.repec.org/a/taf/quantf/v16y2016i10p1541-1558.html) compare distance, cointegration and copulas on a common market.

| Question | Library coverage | Decision and limit |
| --- | --- | --- |
| 1. Which securities belong together? | **Direct** [pair_clusters](src/baskets/nonlinear.rs). **Compose** dated universe filters, [PCA](src/lib.rs), return correlation and [DCC](src/correlation.rs). | Align market hours, currencies, sector, tenor, liquidity and short availability. Highly correlated returns can still accumulate an unbounded price difference. |
| 2. Which paths track closely? | **Direct** [pair_distances](src/baskets/formation.rs), following [Gatev, Goetzmann and Rouwenhorst](https://www.nber.org/papers/w7032). | Rank off-diagonal entries once per unordered pair. Set overlap and tie rules before testing. Normalize positive total-return indices on the same formation window. Zero distance can mean zero opportunity. |
| 2. What is the hedge? | **Direct** [basket_spread](src/baskets/formation.rs), [linear and rolling_linear](src/regression/) and [engle_granger](src/cointegration.rs). | A price difference, a log ratio and a regression residual have different units. Prespecify the dependent leg. Reversing OLS generally changes the relationship. |
| 2. Do integrated legs share a trend? | **Direct** [Engle–Granger and Johansen](src/cointegration.rs), [Phillips–Ouliaris, Gregory–Hansen, Hansen and Park](src/coint/residual.rs), [DOLS, FMOLS and CCR](src/coint/estimation.rs), [panel cointegration](src/coint/panel.rs). | Long-run slope estimation and testing no cointegration answer different questions. Match deterministic terms, lag selection and break assumptions. A panel rejection cannot select every pair. |
| 2. Which shocks can persist permanently? | **Direct** [partial_cointegration](src/baskets/partial.rs). | A fitted transient shock fraction does not establish a stationary spread. Compare both boundary models before interpreting an interior solution. |
| 2. Which leg adjusts? | **Direct** [ECM and VECM](src/correction.rs), [system VECM and structural restrictions](src/equilibrium/). | In Δxₜ = αβ′xₜ₋₁ + ΓΔxₜ₋₁ + …, β defines the spread space and α the adjustment. Compare αβ′ and spaces across normalizations. |
| 2. Which combination is least forecastable? | **Direct** [least_predictable_basket](src/baskets/formation.rs) for an unconstrained VAR(1). **Direct** [constrained_basket](src/baskets/grid.rs) for exact signed grid selection with joint limits. [sparse_basket](src/baskets/sparse.rs) searches continuous weights on selected supports. | [Predictability, portmanteau and crossing objectives](https://proceedings.mlr.press/v28/cuturi13.pdf) differ. Pure noise can score very well. Use variance, costs and held-out behavior to assess economic relevance. |
| 2. Can common factors explain the divergence? | **Compose** `pca`, `project_pca`, `reconstruct_pca`, `linear` and `ou_fit`. | [Avellaneda and Lee](https://math.nyu.edu/~avellane/AvellanedaLeeStatArb20090616.pdf) model cumulative residuals from PCA or ETF return regressions. Freeze factor selection and loadings. A residual return and a cumulative residual are different series. |
| 2. Does the hedge drift? | **Direct** [dynamic_regression](src/switching/dynamic.rs) for random-walk coefficients with fixed or training-prefix fitted variances and [rolling_linear](src/regression/inference.rs) for windowed OLS. | For a [dynamic intercept and slope](https://portfoliooptimizationbook.com/book/15.6-kalman-pairs-trading.html) supply dated rows [1, xₜ]. After training, evaluate the one-step error yₜ − predictedₜ relative to √varianceₜ. The filtered coefficient already includes the observation and the smoother also uses future rows. |
| 2. Is the signal a cross-sectional reversal? | **Compose** [pairwise rolling and EWMA correlation, beta, neutralize and risk_scaled_weights](../features/src/multi.rs), [cross-sectional ranks and capped long–short weights](../features/README.md), [signal_study and Fama–MacBeth](src/signals/). | Rank lagged residual returns across peers on each date, then evaluate future returns. A cross-sectional reversal need not imply that any one price spread is stationary. Cross-sectional recentering can alter an estimated hedge. |
| 3. Does the spread revert? | **Direct** [reversion_report](src/diagnostic.rs), [unit_root](src/roots/) and [panel roots](src/panel_roots/). | Compare ADF and KPSS, Phillips–Perron, DF-GLS, ERS and Ng–Perron. Consider HEGY for seasonal roots, Zivot–Andrews, two-break, minimum LM or Fourier tests for changing deterministic terms. |
| 3. Does behavior persist across horizons? | **Direct** [hurst](src/series/reversion.rs), [variance_ratio](src/persistence/statistics.rs), [variance_tests](src/bubbles/variance.rs) and [correlogram](src/series/correlogram.rs). | Compare ACF/PACF and Ljung–Box with overlapping variance ratios, joint horizons, Wright signs/ranks and Kim wild bootstrap. A Hurst slope below ½ describes increment scaling, insufficient to establish a stationary level. |
| 3. How long does decay take? | **Direct** [mean_reversion](src/series/reversion.rs), [ou_fit and half_life_interval](src/persistence/). | Retain unbounded upper intervals and distinguish parameter uncertainty from uncertainty in selecting the spread. State the observation interval. |
| 3. Did the relationship change? | **Direct** [Chow and CUSUM](src/regression/inference.rs), [stability](src/stability.rs), [multiple breaks](src/structural_change/breaks.rs), [threshold and switching models](src/switching/). | A searched split needs a different reference law from a prespecified split. [Gregory–Hansen](https://www.sciencedirect.com/science/article/pii/0304407669416857) permits a shifted relationship. SETAR permits different dynamics on opposite sides. |
| 4. How far from equilibrium? | **Direct** [spread_study](src/diagnostic.rs), [spread_scores and rolling_spread_scores](src/baskets/formation.rs). | Frozen normalization tests the original premise. Rolling normalization can absorb a permanent break. A single later level can be scored without fitting a holdout model. |
| 4. Is the target unusual given peers? | **Direct** [vine_scores](src/baskets/vine/gaussian.rs), [mixed_vine](src/baskets/vine/mixed.rs) and [kernel_residuals](src/baskets/nonlinear.rs). | All three require observed contemporaneous peers. Evaluate calibration separately from subsequent reversal. |
| 4. How sensitive are extreme scores? | **Direct** [rolling, EWMA and median/MAD feature scores](../features/src/timeseries.rs). | The feature rolling score includes the current print and uses sample dispersion. With six observations its absolute maximum is about 2.04. The new prior-only population score has no such cap. Never transfer a threshold between these conventions without revalidation. |
| 5. When does a target change? | **Direct** [band_positions](src/baskets/formation.rs). **Direct** [ou_passage and ou_thresholds](src/baskets/passage.rs) for a continuous OU model. **Open** for general stopping policies and sizing. | The band rule gives direction only. Optimal boundaries depend on the objective and stopping assumptions. See [Bertram](https://www.sciencedirect.com/science/article/abs/pii/S0378437110001019) and [Leung and Li](https://arxiv.org/abs/1411.5062). |
| 6. Does performance survive a search? | **Direct** [joint metrics](src/joint.rs), [Reality Check, SPA and deflated Sharpe](src/selection.rs). **Compose** with independently recorded net outcomes. | Separate pairwise multiplicity from the global null in [White's Reality Check](https://users.ssc.wisc.edu/~behansen/718/White2000.pdf). Resample dates jointly across candidates sharing legs. |
| 6. What risks remain? | **Compose** [conditional volatility](src/volatility.rs), [risk replay and backtests](src/risk/), portfolio exposures and scenarios. | Aggregate shared legs. Stress borrow recall, liquidity shocks, a missing leg and common deleveraging. VaR coverage alone says little about an entry rule. |

## Statistical contracts

### Formation

For positive indices, set uᵢₜ = Pᵢₜ / Pᵢ₀. The distance Dᵢⱼ = Σₜ(uᵢₜ − uⱼₜ)² is invariant to changes in quote units. Use signed linear combinations directly for levels that can cross zero.

For an ordered pair estimate yₜ = a + b xₜ + eₜ. The uncentered spread uses [1, −b]. With a constant, subtracting the training mean removes the fitted intercept. Use the [cointegration reference law](https://www.statsmodels.org/stable/generated/statsmodels.tsa.stattools.coint.html) for fitted residuals. An ordinary ADF on the same residuals uses the wrong law. Evaluate a previously frozen hedge on later data.

For k integrated legs inspect both [Johansen tests](https://www.statsmodels.org/stable/generated/statsmodels.tsa.vector_ar.vecm.coint_johansen.html). Levels order p corresponds to p − 1 lagged differences. Rank zero offers no evidence for a stationary combination. Interior rank identifies a space, potentially with many candidate vectors. Full rank calls the integrated premise into question. The spread study uses Engle–Granger for two legs and the leading Johansen vector for three through twelve. Overriding weights leaves the original training tests intact. Those tests cannot certify the supplied hedge.

For minimum predictability, let A and B be separately centered lagged and current blocks. Minimize ‖PₐBw‖² / ‖Bw‖², where Pₐ projects onto the columns of A. After scaling columns, form thin decompositions A = UₐSₐVₐ′ and B = UᵦSᵦVᵦ′. For the last right singular vector v of Uₐ′Uᵦ, undo the response transform using VᵦSᵦ⁻¹v, restore units and divide by the signed largest absolute coefficient. This avoids covariance inversion. Require at least 2k + 2 rows, full column rank on both sides and, for the unconstrained direction, a separated minimum. The row floor leaves residual dimensions after centering and projection. It offers no power guarantee.

### Constrained formation

[Cuturi and d’Aspremont](https://arxiv.org/abs/1509.05954) discuss why a sparse spread should retain enough variance. Here the caller specifies a finite set of signed holdings for every leg. This allows an exact comparison under simultaneous limits on risk, holdings and trading.

- Set positive gross units G. Each holding uᵢ belongs to the supplied grid, which must include zero and both signs. Use wᵢ = uᵢ / G. Require Σ|uᵢ| = G, |Σuᵢ| ≤ max_net_units and between two and max_legs nonzero positions. A net limit below G forces both long and short holdings. The grid can be asymmetric.
- A linear bound tests lower ≤ Σwᵢ loadingᵢ ≤ upper. For example, supply sector indicators, individual leg indicators or dollar sensitivities in matching units. A zero signed sum means dollar neutrality only when the inputs represent dollar weights.
- Turnover counts Σ|uᵢ − previous_unitsᵢ|. Supply previous holdings in the same units, even if they fall outside today's grid. A one-unit transfer costs two units of turnover. This constraint applies at formation. Reversing the resulting hedge changes its exposures and trading requirements.
- Dispersion is the population standard deviation of the weighted levels on the response rows, excluding the first observation. Both bounds are inclusive and unannualized. This measures variation in spread levels, distinct from the volatility of daily P&L.
- Minimize the same one-step fitted variance share as above. Every lagged column remains a predictor, including legs held at zero. The squared smallest singular value gives a continuous unconstrained lower bound. The difference from the winning score reflects all restrictions together.

Search proceeds in descending holdings order, pruning prefixes that cannot meet the limits. Feasible counts distinguish opposite signs. Exact score ties favor the lexicographically largest holdings in column order. Integer budgets are exact. Continuous constraints and objectives use floating-point comparisons. The global guarantee applies to the supplied grid. Worst-case work grows exponentially with the number of securities. Infeasibility, unresolved arithmetic and work-limit exhaustion return errors without a partial winner.

### Persistence and scores

[ADF and KPSS](https://www.statsmodels.org/stable/examples/notebooks/generated/stationarity_detrending_adf_kpss.html) reverse the null. ADF alone rejecting supports stationarity under the chosen deterministic terms. KPSS alone rejecting argues against it. Both rejecting gives conflict and neither rejecting leaves the question open. Trend stationarity requires a changing baseline.

For stationary AR(1) persistence φ and intercept c the center is c/(1−φ). Half-life in periods is −log(2)/log|φ|, with zero at φ = 0. Negative persistence alternates sign. The exact scalar OU mapping requires 0 < φ < 1 and time step Δ, giving κ = −log(φ)/Δ and diffusion volatility equal to stationary spread volatility times √(2κ). Half-life describes conditional shock decay. Time to hit a target also depends on initial distance, boundary and diffusion.

Frozen scores use the training mean and population standard deviation. Rolling scores at t use t−w through t−1 only. Constant histories fail explicitly. Within `spread_study`, `holdout_z_scores` uses training moments. The separate `holdout.z_score` uses a retrospective holdout AR fit and stationary volatility.

| Prior target | Event | New target |
| --- | --- | --- |
| First observation | Any finite score | 0 |
| Flat | Previous < +entry and current ≥ +entry | −1 |
| Flat | Previous > −entry and current ≤ −entry | +1 |
| Long | Current ≥ −exit | 0 |
| Short | Current ≤ +exit | 0 |
| Any | Otherwise | Unchanged |

Require 0 ≤ exit < entry. When flat, test only the threshold being crossed. With entry 2, a move from −3 to +2 qualifies for a short target. If already long, the same move closes the position without reversing. Reentry needs a new crossing. There is no forced liquidation. Supply the score path through the current decision to preserve state. Passing each score separately restarts flat.

## Validation before making a performance claim

1. Reconstruct point-in-time membership, release cutoffs and the common grid. Include distributions, corporate actions and delistings. Check asynchronous closes, stale quotes and bid–ask bounce. Forward filling can manufacture apparent reversion.
2. Use an inner split for screens, hedge direction, lags, factor dimension, windows and thresholds. Freeze choices before the outer test. Remove training outcomes that overlap evaluation. Prespecify refit dates and treatment of open trades.
3. Compare a fixed hedge, distance, Engle–Granger, Johansen and factor residuals on the same eligible dates. Compare minimum predictability on a stationary panel. Record failures, rank disagreement, weight stability, unbounded intervals, time underwater, crossings and open trades. A rule chosen on the test set needs a fresh test.
4. Translate targets into units with gross capital, factor, sector, currency and liquidity constraints. A log-price slope is an elasticity. A spread in basis points needs a price sensitivity and sign convention. A normalized hedge need not have zero dollar, beta, DV01 or CS01 exposure.
5. Mark previously held units through the next executable price, count distributions once and debit bid–ask, commissions, impact, financing and borrow. Record cash paid to rebalance. A change in weights alone earns no price P&L. Stress delayed fills, partial fills, forced covers and terminal unwind.
6. Report uncertainty using common-date blocks. Adjust cointegration claims across the declared family separately from performance selection. Include all candidates for SPA or Reality Check. A deflated Sharpe needs justified effective trials and cannot repair serial dependence. Report turnover, drawdown, capacity and net spread capture by subperiod.

## Alternatives to constant persistence

Choose the alternative on the formation sample and evaluate it on the same held-out dates as the fixed hedge.

| Observed pattern | Candidate model | What to compare |
| --- | --- | --- |
| Changing observation loadings | [`linear_states`](src/linear_states/inference.rs) with dated loadings | Use the filtered estimate at each decision. Smoothing conditions on later measurements. |
| Slow correlation decay | [`memory_test`](src/fractional/memory.rs) with GPH or local Whittle estimation, then stationary [`arfima`](src/fractional/arfima.rs) | Compare the full impulse response with geometric AR(1) decay before reporting a single half-life. |
| Adjustment depends on an observed variable | [`threshold_test`](src/regimes/threshold.rs) or [`smooth_transition`](src/regimes/smooth.rs) | Check support on both sides of a threshold and how quickly the response changes between regimes. |
| The regime is latent | [`markov_switching`](src/markov/filter.rs) | Compare filtered regime probabilities at the decision date with subsequent spread changes. Freeze model estimates before evaluation. |

## Specialized methods and limits

### 1. Permanent and transient shocks

[Partial cointegration](https://doi.org/10.1080/14697688.2017.1370122) writes yₜ − βxₜ = Rₜ + Mₜ, where R follows a driftless random walk and M is a zero-mean AR(1) with coefficient ρ. The independent Gaussian innovations have variances (1−q)σ² and qσ². The share q measures **shock variance**. It differs from the fraction of variance of the changes attributable to M.

`partial_cointegration` conditions on the first spread. Its permanent level absorbs the intercept. Initial M has mean zero and variance qσ²/(1−ρ²). In units of σ², the variance of the next spread change given the past is F = 1 + (ρ−1)²P. The state gain is [ρ(ρ−1)P + q]/F because the same shock enters the change and the new state. Whiten both series and profile β by GLS and σ² by Gaussian maximum likelihood on each supplied (ρ,q) combination. The largest training likelihood wins. Include q=0 and q=1 for comparison with a pure walk and a stationary deviation around a fixed level. At q=0 persistence is unidentified and reported as zero.

Only the training prefix determines parameters. Filtered components start at row zero, innovations at row one. A training state uses parameters fitted through the training cutoff. Use later rows for causal evaluation. At q=1 the estimated constant level can update as uncertainty falls. There is no calibrated likelihood-ratio p-value or automatic grid refinement. Inspect boundary choices and rerun with denser grids before interpreting a decomposition.

### 2. Conditional pair and basket probabilities

`vine_scores` fits an ordered [Gaussian C-vine](https://hudsonthames.org/copula-for-statistical-arbitrage-a-c-vine-copula-trading-strategy/) with the target in the last column. At training size n, assign (count below + half the ties + ½)/(n+1) on both training and later rows. Convert to normal quantiles. Center and scale the training scores to unit variance for partial correlation estimation because ties can give margins different dispersions. Use the original normal quantiles on held-out rows. For each root r, estimate the correlation c with each remaining column z using formation rows only. Apply the [conditional transformation](https://vinecopulas.readthedocs.io/en/latest/bivariatecopulas.html) (z−cr)/√(1−c²) before fitting the next tree. The final normal CDF gives the held-out target percentile. For a pair, reverse the columns to condition the other way.

A low percentile means unusually low relative to observed peers. It gives no reversal probability or trade size. Check empirical tail frequencies and lag dependence on held-out rows, especially with ties. Gaussian edges cannot model asymmetric tail dependence. Choose an accumulation and reset policy separately.

#### Mixed-family conditional pairs

`mixed_vine` uses the same frozen empirical margins and caller-specified root order. With k legs it fits k(k−1)/2 [conditional pairs](https://vinecopulas.readthedocs.io/en/latest/bivariatecopulas.html). Tree i connects root i to every later column given all previous roots. For four names A, B, C and D, supply these family rows in `per_edge` mode.

| Tree | Edges in order |
| --- | --- |
| 1 | A–B, A–C, A–D |
| 2 | B–C given A, B–D given A |
| 3 | C–D given A and B |

The target is D. For each root value u and child v, replace v by ∂C(u,v)/∂u for the next tree. The simplified vine holds each pair parameter fixed across values of the previous roots. Intermediate probabilities are clipped to [10⁻¹², 1−10⁻¹²] for later quantiles. The final conditional CDF receives no further clipping.

| Family | Meaning and fitted range |
| --- | --- |
| `independence` | Passes through the child percentile, with zero free parameters. |
| `gaussian` | Correlation in [−0.999, 0.999]. Likelihood-based estimates can differ from the normal-score correlations used by `vine_scores`. |
| `student_t` | Correlation in [−0.999, 0.999]. Supply a common fixed `student_df` above two whenever requested. Conditional t has one additional degree of freedom. |
| `clayton` | Lower-tail dependence, strength in [0, 30]. Zero is independence. |
| `gumbel` | Upper-tail dependence, strength in [1, 30]. One is independence. |
| `frank` | Symmetric signed dependence in [−35, 35]. Zero is independence. |

For Clayton and Gumbel, suffix `90` reflects the root, `180` both uniforms and `270` the child. For example, `clayton90` links high root values with low child values. Reported strengths are nonnegative even for those opposite-tail rotations. The [pair kernels](src/baskets/vine/pair.rs) use log densities and explicit conditional distributions.

Both modes maximize formation pseudo-likelihood numerically over bounded parameters. The scalar search compares 33 evenly spaced points including endpoints and refines the best neighborhood by golden section. Inspect `at_bound` before treating a parameter as well determined. In `automatic` mode, compare [AIC](https://search.r-project.org/CRAN/refmans/VineCopula/help/BiCopSelect.html) = 2p − 2ℓ on each edge. Here p is one except for independence. Exact ties favor the first supplied candidate. Selection is local to each edge and tree order. No global structure or degrees-of-freedom search is implied. Include independence to allow an edge to disappear. Compare holdout calibration across target orderings and family sets on unseen data.

### 3. First passage and symmetric OU cycles

For dX = κ(μ−X)dt + σdW let L = σ/√κ. For an upward crossing standardize start and target as (X−μ)/L. Reflect both for a downward crossing. `ou_passage` integrates √π exp(u²) erfc(−u)/κ between the transformed endpoints. The result uses the time unit of κ. The implementation limits endpoint magnitudes to 26 for numerical range.

`ou_thresholds` uses [Bertram's expected reward criterion](https://doi.org/10.1016/j.physa.2010.01.045). Enter long at μ−aL, exit at μ+aL, then wait flat until the next entry. With fixed positive round-trip cost C, expected cycle time is 4√π/κ times the integral of exp(u²) from 0 to a. Solve a − exp(−a²) ∫₀ᵃ exp(u²)du = C/(2L). The objective is (2aL−C) divided by expected cycle time. This is a spread reward per time unit, without a capital denominator. Zero cost has no positive interior optimum.

Assumptions include continuous monitoring, immediate execution, fixed parameters, no discounting and no stop loss. Discrete or delayed execution can change both passage times and the optimal policy. Use these **absolute levels** for that one-sided cycle. Passing them as Z-score bands to `band_positions` would implement a different strategy. [Discounted stopping with a stop loss](https://arxiv.org/abs/1411.5062) remains outside this model.

### 4. Sparse continuous hedges

`sparse_basket` takes a specification with `names`, `max_legs` and an explicit `search`. For every size s from two through the cap, `"exhaustive"` solves the continuous fitted variance minimization independently for each of the C(k,s) supports. The winning support at size s can drop members of the previous winner. [Forward selection](https://arxiv.org/abs/0708.3048) with `"forward"` compares all pairs and then adds only the best next leg. Its guarantee covers the initial pair. Larger supports are heuristic. The work budget is checked before projections. An excessive request returns an error without falling back to forward selection.

The fitted lag space always includes all k securities. The response SVD reduces each candidate to a small matrix. `path`, `supports` and `evaluated` refer to the same sizes. Exact ties retain the first visited subset. The largest absolute coefficient is normalized to +1 and selected columns may have zero weight. Use `constrained_basket` for joint integer weight, exposure, dispersion and turnover limits. A continuous solver with those joint limits remains a separate extension.

### 5. Nonlinear similarity and learned residuals

`pair_clusters` computes biased [sample distance correlation](https://doi.org/10.1214/009053607000000505) from doubly centered absolute distances. It takes the square root of the normalized matrix inner product and connects edges at or above the cutoff. Connected components implement single linkage, so inspect each candidate edge separately. The screen is unsigned and bounded by quadratic sample memory per leg.

`kernel_residuals` uses [kernel ridge regression](https://scikit-learn.org/stable/modules/kernel_ridge.html) with Gaussian kernel exp(−‖xᵢ−xⱼ‖²/(2h²)), training-only population scaling, an unpenalized intercept and positive diagonal penalty. It returns later target minus fitted value. Use a nested chronological split for clustering cutoff, bandwidth and penalty. Keep the final holdout isolated. Check tail behavior beyond the training range and compare with linear residuals after the same costs. A nonlinear residual has no fixed hedge weights. No [deep residual model](https://arxiv.org/abs/2106.04028) or realized performance claim is included.

## Implementation and evidence

Start with the [worked example](README.md#pairs-and-baskets). [Rust](src/baskets/) owns computation. [PyO3](../../finstack-quant-py/src/bindings/econ/spreads.rs), [Python declarations](../../finstack-quant-py/finstack_quant/econ/_spreads.pyi), [WASM](../../finstack-quant-wasm/src/api/econ/spreads.rs), [JS](../../finstack-quant-wasm/exports/econ.js) and the [parity ledger](../../finstack-quant-py/parity_contract.toml) expose the contract.

[Native](tests/diagnostic.rs), [Python](../../finstack-quant-py/tests/test_econ_finance.py) and [shared Node/browser cases](../../finstack-quant-wasm/tests/facade/econ_finance.mjs) use fixed controls. An offline NumPy 2.5.5 least-squares fitted block H and the smallest eigenvector of (B′B)⁻¹H′H yield [0.8015241554693517, −0.306518611947481, 1]. This independently checks the thin-SVD implementation. See [finance](../../goldens/data/econ/finance.md), [roots](tests/reference/roots.md), [cointegration](tests/reference/coint.md) and [equilibrium](tests/reference/equilibrium.md) for earlier case-specific references.

The [three-leg example](README.md#pairs-and-baskets) has five grid choices per leg. An independent NumPy 2.5.5 calculation enumerated all 125 ordered triples. It regressed the response block on a column of ones and the lagged block with `numpy.linalg.lstsq`. Dividing the population variance of each fitted spread by the variance of its observed spread gave the following controls. The unrestricted lower bound from the smallest generalized eigenvalue was 0.00005656469250114321.

| Limits with gross 4 | Feasible | Selected units | Fitted variance share | Spread deviation |
| --- | ---: | --- | ---: | ---: |
| Net zero | 12 | [2, −2, 0] | 0.1257213938 | 2.0610516452 |
| Net zero plus example exposure, dispersion and turnover | 2 | [2, −1, −1] | 0.1762225188 | 1.9402223609 |
| Same limits with at most two legs | 1 | [2, 0, −2] | 0.2783098957 | 1.9813177016 |

### Independent controls for the five extensions

Offline R 4.6.1 calculations supplied the fixed values in the native and host tests. The panel is the 12-row worked example above. Calculations use double precision.

| Method | Independent construction | Selected references |
| --- | --- | --- |
| Partial cointegration | Regress C on A using rows 1–10. Compare ρ in [−0.5, 0, 0.5, 0.8] and q in [0, 0.25, 0.5, 0.75, 1]. With first-difference matrix D and stationary covariance Vᵢⱼ = qρ^abs(i−j)/(1−ρ²), solve GLS against DVD′ + (1−q)I. Condition the joint Gaussian vector directly for each prefix. | β = −0.8045834295, ρ = −0.5, q = 0.5, last filtered M = −2.5578732167 |
| Gaussian vine | Transform ranks with R qnorm using eight training rows. Condition the trivariate normal directly by a Schur complement and evaluate pnorm. | First held-out percentile 0.0324093077, last 0.00002864147 |
| OU cycle | For μ = 0, κ = σ = 1, C = 0.5 use R integrate and uniroot on the unscaled derivative. Separately integrate the passage density factor using pnorm. | Half-width 0.7786247197, cycle 6.8718904621, passage from −0.5 to 1 takes 4.7313927611 |
| Sparse | Fit all responses with R lm on all lagged legs plus intercept. For every support solve the generalized eigenproblem using sample covariances of fitted and realized responses. | Best pair A and C, share 0.03634877357. All three attain 0.00005656469 |
| Nonlinear | Form distances with R dist and multiply on both sides by I−11′/n. For ridge, use the first eight rows, h=1 and penalty 0.1. Solve a single bordered linear system with an intercept constraint. | A–C distance correlation 0.5014455373. First held-out residual −0.9110789200 |

### Four-leg reference study

The [fixed four-leg panel](tests/relative_value.rs) uses 16 rows. Independent R 4.6.1 controls used the first 12 for the vine. R `optimize` maximized direct bivariate log densities, using ordinary powers for Clayton and Gumbel and `qt`, `pt` and the joint t density for five degrees of freedom. The assigned family rows were [Student t, Gaussian, Frank], [Student t, Clayton], [Gumbel]. The first two holdout percentiles were 0.9909265944 and 0.3530410738. With all 12 candidates, AIC chose [Gumbel, independence, Clayton90], [independence, Clayton], [independence]. The corresponding percentiles were 0.9850987994 and 0.2242181104. The tests also check each individual family and holdout prefix invariance.

For sparse selection the full panel is a separate formation example. R fitted the four responses on the lagged panel with an intercept, enumerated every subset with `combn` and solved the generalized eigenproblem on the corresponding covariance blocks. Both methods chose A and D first. Forward selection added B for a fitted share of 0.0294045490. Exhaustive selection compared all four trios and chose B, C and D at 0.0118652884. All four legs reach 0.0059720472. These are in-sample predictability measures. They provide no trading-return evidence.
