# Independent model benchmark controls

These files contain input data and numerical targets prepared offline. Criterion loads them before timing. They are independent of Finstack prices, calibration results and random streams. Keep their provenance and units with any replacement data. Never regenerate a target from the benchmark output.

| Data | Independent basis |
| --- | --- |
| `closed.json` | QuantLib 1.43 analytic European, Black, Bachelier, barrier and Hull–White engines. Each European row contains price, delta, gamma, vega per volatility point, daily theta, and rate and dividend rhos per percentage point. Lookbacks use 96-node quadrature of reflected Brownian extrema. The 252 projected Asian fixings use continuous carry of 3%. |
| `yield_panel.json` | Synthetic Nelson–Siegel rates at ten tenors over 250 observations, with deterministic sinusoidal innovations. NumPy eigvalsh of the sample covariance of daily changes gives the ordered eigenvalues and variance shares. |
| `fourier.json` | Black and analytic Heston calls from QuantLib 1.43. Merton uses 30 Poisson components. Variance Gamma uses 160 generalized Laguerre nodes over the gamma clock. Every grid has prepaid-spot lower bounds by strike. |
| `volatility.json` | QuantLib 1.43 smile and implied-volatility quotes. SSVI implied panels use Gatheral–Jacquier square-root skew with sigma 20%, rho −0.5 and eta 0.6. Dupire controls use independent central differences in log-moneyness and time. Volatilities are decimal annual rates. |
| `heat.json` | Discrete first sine eigenmode under a single implicit Euler step for the 200- and 1,000-point Dirichlet heat grids. |
| `execution.json` | Decimal arithmetic with 56 digits for discrete inventory samples, quantities, cost and variance. The underlying continuous Almgren–Chriss solution uses 250,000 shares over five days. |
| `tree.json` | Decimal worksheet at 56 digits. Each row gives time in years, log-linearly interpolated discount factor and survival under 2.5% hazard through year two and 3% thereafter. The three-year grid uses 12 steps. Five-year grids use 50 and 100. |
| `migration.json` | NumPy matrix-exponential series through order 63 for 5- and 10-state chains. Annual and five-year probabilities are dimensionless. Monte Carlo tolerances correspond to six binomial deviations plus six observations for each sample size. |
| `pool.json` | Flat-barrier reflection probabilities at twenty horizons. Richard–Roll baseline monthly rates use 60-node Gaussian integration with zero refinancing incentive and unit burnout. Workout rows contain net proceeds, recovery fraction and loss fraction at each exposure. |
| `paths.json` | Independent covariance matrices and displaced lognormal terminal paths for the supplied two- and three-factor LMM innovations. The Volterra rows include NumPy PCG64 seed 42 innovations and the complete increment vectors from direct convolution at each grid size. |
| `fbm64.json`, `fbm128.json` | NumPy lower Cholesky factors of fractional Gaussian increments with H = 0.1, stored by column starting at each diagonal entry. |

The companion Rust assertions state the individual budgets. Grid and quadrature checks allow finite approximation error. Analytic checks use floating-point tolerances. Simulation checks use fixed external sampling budgets and separate uncertainty checks where the production API exposes an estimate. The seed, path count and event grid are part of each scenario.
