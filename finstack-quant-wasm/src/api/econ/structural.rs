//! Structural policy, estimation, heterogeneous agents and counterfactuals.

use super::evaluation::keyed_result;
use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Verify or solve a dated structural model and differentiate each residual at equilibrium.
/// @param spec - Declare variables with unique names, finite initial levels, optional strict lower and upper bounds and positive scale (default one). Optional shocks name innovations and parameters give fixed values with the same bound convention. Supply one scalar residual per unknown across equations, dependency-ordered blocks and agents. Each residual is postfix, with operands constant, parameter, lag, current, lead or shock followed by add, sub, mul, div, neg, log, exp or a constant pow. Optional grids supply point and integrate. Use expect with public for known shocks or with a named information set for hidden shocks. Agent objectives net of information costs generate discounted conditions and may include additional laws. Choose newton (default) or trust_region for the solver. Use analytic to verify supplied levels without updating them. Positive scaled residual tolerance and max_iterations default to 1e-10 and 100. Missing data are rejected.
/// @returns Equilibrium levels, labelled residuals, source references, sparsity, iteration and storage diagnostics. Raw lag, current, lead and static Jacobians are flat row-major square matrices. Innovation derivatives have one column per shock.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for undeclared symbols, invalid expressions or bounds, an inconsistent system or failure to find an equilibrium.
/// @see Schmitt-Grohé and Uribe (2004). Solving dynamic general equilibrium models using a second-order approximation to the policy function. https://doi.org/10.1016/S0165-1889(03)00043-5
/// @example
/// ```ts
/// const fit = econ.steadyState({
///   variables: [{ name: "x", initial: 0 }],
///   shocks: ["e"],
///   parameters: [{ name: "rho", value: 0.8 }, { name: "sigma", value: 0.3 }],
///   equations: [
///     {
///       label: "law",
///       residual: [
///         { current: "x" }, { lag: "x" }, { parameter: "rho" }, "mul", "sub", { shock: "e" },
///         { parameter: "sigma" }, "mul", "sub"
///       ]
///     }
///   ]
/// });
/// console.log(fit.levels);
/// ```
#[wasm_bindgen(js_name = steadyState, unchecked_return_type = "generated.econ.SteadyStateFit")]
pub fn steady_state(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.StructuralModelSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::steady_state(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve the linear rational expectations system at a checked equilibrium.
/// @param spec - Supply a dated model with white innovations. Choose klein (default), sims or blanchard_kahn as method and optionally supply state_order with each variable having a nonzero lag derivative exactly once (default declaration order). Set reduce to false to keep inactive lag columns. The boundary field sets a sensitivity band around unit modulus (default 1e-8 in (0,1)) and tolerance bounds normalized residuals (default 1e-9 in (0,1e-4]).
/// @returns Levels in declaration order, root and rank diagnostics and equilibrium status. A successful call may return diagnostics alone. Only unique graphs supply row-major transition and anticipation matrices in model variable order and an impact matrix with shocks in columns. Marginal policies lack stationary moments.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for invalid state ordering or solver controls, a failed equilibrium solve or a numerical factorization failure.
/// @see Blanchard and Kahn (1980). The Solution of Linear Difference Models under Rational Expectations. https://doi.org/10.2307/1912186
/// @see Klein (2000). Using the generalized Schur form to solve a multivariate linear rational expectations model. https://www.sciencedirect.com/science/article/abs/pii/S0165188999000457
/// @see Sims (2002). Solving Linear Rational Expectations Models. https://doi.org/10.1023/A:1020517101123
/// @example
/// ```ts
/// const fit = econ.solvePolicy({
///   model: {
///     variables: [{ name: "x", initial: 0 }],
///     shocks: ["e"],
///     parameters: [{ name: "rho", value: 0.8 }, { name: "sigma", value: 0.3 }],
///     equations: [
///       {
///         label: "law",
///         residual: [
///           { current: "x" }, { lag: "x" }, { parameter: "rho" }, "mul", "sub",
///           { shock: "e" }, { parameter: "sigma" }, "mul", "sub"
///         ]
///       }
///     ]
///   }
/// });
/// console.log(fit.transition);
/// ```
#[wasm_bindgen(js_name = solvePolicy, unchecked_return_type = "generated.econ.PolicyFit")]
pub fn solve_policy(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PolicySpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::solve_policy(&specification(&spec)?).map_err(to_js_err)?)
}

/// Simulate a solved structural model and attribute its history and forecast uncertainty to named shocks.
/// @param spec - Supply policy with a unique solution and at least one named shock, a positive horizon including impact and optional innovations (one row per date, one column per shock in standard deviation units). Empty innovations give no history. Set initial to pre-sample levels in variable order or omit for equilibrium. Supply strictly increasing integer dates, one per row, or omit dates for zero-based time. Each row advances the model one period regardless of gaps in date labels.
/// @returns Steady-state levels, simulated levels by date and forecasts at leads one through horizon. Responses from impact and variance shares from one step are flat in horizon, variable, shock order. A share is null at zero variance. History separates initial deviations from shock contributions. Only stationary policies include unconditional covariance.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for misaligned dates or shock paths, an invalid horizon, an unresolved policy or numerical overflow.
/// @see Sims (1980). Macroeconomics and Reality. https://doi.org/10.2307/1912017
/// @example
/// ```ts
/// const fit = econ.dynamics({
///   policy: {
///     model: {
///       variables: [{ name: "x", initial: 0 }],
///       shocks: ["e"],
///       parameters: [{ name: "rho", value: 0.8 }, { name: "sigma", value: 0.3 }],
///       equations: [
///         {
///           label: "law",
///           residual: [
///             { current: "x" }, { lag: "x" }, { parameter: "rho" }, "mul", "sub",
///             { shock: "e" }, { parameter: "sigma" }, "mul", "sub"
///           ]
///         }
///       ]
///     }
///   },
///   horizon: 3,
///   innovations: [[1], [0], [0]]
/// });
/// console.log(fit.responses);
/// ```
#[wasm_bindgen(js_name = dynamics, unchecked_return_type = "generated.econ.DynamicsFit")]
pub fn dynamics(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DynamicsSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::dynamics(&specification(&spec)?).map_err(to_js_err)?)
}

/// Test whether observations identify unit structural shocks and measure finite-lag VAR response distortion.
/// @param spec - Supply a stationary policy, unique observable names drawn from its variables, positive horizon starting on impact and positive lags for the population VAR. Use levels by default or set differences to true for first differences. Optional measurement_variance adds independent noise after differencing, one nonnegative variance in squared measurement units per observable. Omit for noiseless observations. Set positive subset_size to rank all subsets of that size (at most 2,048 subsets). An empty observation set diagnoses complete loss.
/// @returns Reduced ABCD representation, transmission-zero moduli where identified, innovation covariance, shock information shares by lead and ranked subsets. Includes VAR and recursive responses for full-rank projections and flags unresolved or lost recovery.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for unknown or duplicated observations, invalid variances or lag orders, nonstationarity or numerical failure.
/// @see Fernández-Villaverde, Rubio-Ramírez, Sargent and Watson (2007). ABCs (and Ds) of Understanding VARs. https://doi.org/10.1257/aer.97.3.1021
/// @example
/// ```ts
/// const fit = econ.recoverability({
///   policy: {
///     model: {
///       variables: [{ name: "x", initial: 0 }],
///       shocks: ["e"],
///       parameters: [{ name: "rho", value: 0.8 }, { name: "sigma", value: 0.3 }],
///       equations: [
///         {
///           label: "law",
///           residual: [
///             { current: "x" }, { lag: "x" }, { parameter: "rho" }, "mul", "sub",
///             { shock: "e" }, { parameter: "sigma" }, "mul", "sub"
///           ]
///         }
///       ]
///     }
///   },
///   observables: ["x"], horizon: 3, lags: 1
/// });
/// console.log(fit.recoverable);
/// ```
#[wasm_bindgen(js_name = recoverability, unchecked_return_type = "generated.econ.RecoveryFit")]
pub fn recoverability(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ShockRecoverySpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::recoverability(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve second or third order stochastic policies and simulate pruned responses with common shocks.
/// @param spec - Supply a policy with a checked model, order 2 or 3, nonnegative innovation standard deviation scale (default one), optional initial lag deviations (default zero), impulse in standard deviations by shock, positive horizon including impact, a positive count of paired paths and unsigned 32-bit seed. Supply paths × horizon × shock_count standard innovations in flat path, date, shock order or omit innovations for independent normal draws from the seed.
/// @returns Ordinary monomial coefficients on lag deviations and scaled shocks, variance corrections, stationary mean levels and covariance through the requested order when defined, first baseline path by order, simulated levels and average paired response in date by variable order.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for invalid order, inconsistent innovation dimensions, an unresolved policy or a singular higher-order system.
/// @see Schmitt-Grohé and Uribe (2001 draft). Solving Dynamic General Equilibrium Models Using a Second-Order Approximation to the Policy Function. https://faculty.wcas.northwestern.edu/lchrist/papers/perturbation.pdf
/// @example
/// ```ts
/// const fit = econ.perturbation({
///   policy: {
///     model: {
///       variables: [{ name: "x", initial: 0 }],
///       shocks: ["e"],
///       parameters: [{ name: "rho", value: 0.8 }, { name: "sigma", value: 0.3 }],
///       equations: [
///         {
///           label: "law",
///           residual: [
///             { current: "x" }, { lag: "x" }, { parameter: "rho" }, "mul", "sub",
///             { shock: "e" }, { parameter: "sigma" }, "mul", "sub"
///           ]
///         }
///       ]
///     }
///   },
///   order: 3, scale: 1,
///   impulse: [1], horizon: 3, paths: 1, seed: 42,
///   innovations: [0, 0, 0]
/// });
/// console.log(fit.mean);
/// ```
#[wasm_bindgen(js_name = perturbation, unchecked_return_type = "generated.econ.PerturbationFit")]
pub fn perturbation(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PerturbationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::perturbation(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve an Epstein–Zin endowment economy with long-run growth news and price real and nominal bonds by Gaussian quadrature.
/// @param spec - Set discount in (0,1), positive risk_aversion and elasticity, mean_growth and inflation as per-period log changes in consumption and prices, nonnegative growth_volatility, news_volatility and inflation_volatility, and growth persistence strictly between -1 and 1. Choose odd growth_points of at least three or exactly one without news. Optional volatility specifies index persistence in (-1,1), positive innovation and odd points of at least three, scaling growth risks by exp(tanh(index)). Inflation loads on predictable growth via inflation_loading and on growth and news shocks via inflation_growth and inflation_news. Supply finite leverage as the exponent on gross consumption growth, positive periods as maximum maturity and annualization as periods per year, quadrature order 5, 7, 10, 15 or 20, positive tolerance and max_iterations.
/// @returns Deterministic and risky utility per unit consumption, continuation values and certainty equivalents in growth-fastest order, quadrature kernels, conditional one-period moments, real and nominal prices, annual continuous decimal yields and term premia for maturities one to periods, and recursion diagnostics. Sharpe ratio is null for constant equity returns.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for invalid preferences, incompatible grids, nonpositive consumption or failure of the value recursion.
/// @see Epstein and Zin (1989). Substitution, Risk Aversion, and the Temporal Behavior of Consumption and Asset Returns: A Theoretical Framework. https://people.bu.edu/lepstein/files-research/EZ1989.pdf
/// @see Backus, Routledge and Zin (2009 draft). The cyclical component of US asset returns. https://pages.stern.nyu.edu/~dbackus/GE_asset_pricing/Zin_lausanne/BRZ_returns_latest.pdf
/// @example
/// ```ts
/// const fit = econ.recursiveUtility({
///   discount: 0.98, risk_aversion: 2, elasticity: 1.5, mean_growth: 0, growth_volatility: 0,
///   persistence: 0, news_volatility: 0, growth_points: 1,
///   volatility: null, inflation: 0, inflation_loading: 0, inflation_growth: 0,
///   inflation_news: 0, inflation_volatility: 0, quadrature: 5, periods: 2, annualization: 1,
///   leverage: 1, tolerance: 1e-12, max_iterations: 2000
/// });
/// console.log(fit.deterministic_value);
/// ```
#[wasm_bindgen(js_name = recursiveUtility, unchecked_return_type = "generated.econ.UtilityFit")]
pub fn recursive_utility(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.UtilitySpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::recursive_utility(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve dated structural transitions with anticipated innovations, surprises and optional complementarity bounds.
/// @param spec - Supply a checked model, positive horizon and method perfect_foresight, occ_bin or complementarity. Each optional shock names a shock, a signed innovation value, a zero-based impact date inside the path and an announced date no later than impact. Each bound pairs one variable with an equation and a lower or upper level. Residuals must be nonnegative at floors and nonpositive at ceilings. Use perfect_foresight without bounds and complementarity for nonlinear paths with bounds. Initial lag and fixed terminal lead use variable order and default to steady state, except that OccBin defaults to a stable slack policy at the terminal lead. OccBin requires a strictly slack steady state and return_to_slack from one through horizon (default one). Supply guess as starting levels by date only for nonlinear methods. Set tolerance in (0, 1) and positive max_iterations per announcement, defaulting to 1e-8 and 100.
/// @returns Levels, expected leads and raw and multiplier-adjusted residuals by date, active dates by bound, lower and upper multipliers by date and bound, iteration counts, complementarity and terminal errors.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for invalid dates or bounds, inconsistent equations, cycling regimes or failure to converge within the horizon.
/// @see Guerrieri and Iacoviello (2014). OccBin: A Toolkit for Solving Dynamic Models With Occasionally Binding Constraints Easily. https://www.federalreserve.gov/econres/feds/occbin-a-toolkit-for-solving-dynamic-models-with-occasionally-binding-constraints-easily.htm
/// @example
/// ```ts
/// const fit = econ.transitionPath({
///   model: {
///     variables: [{ name: "x", initial: 0 }],
///     shocks: ["e"],
///     equations: [
///       {
///         label: "law",
///         residual: [
///           { current: "x" }, { lag: "x" }, { constant: 0.5 }, "mul", "sub", { shock: "e" },
///           "sub"
///         ]
///       }
///     ]
///   },
///   method: "occ_bin", horizon: 3,
///   shocks: [{ shock: "e", date: 0, announced: 0, value: -2 }],
///   bounds: [{ variable: "x", equation: "law", lower: -1 }]
/// });
/// console.log(fit.path);
/// ```
#[wasm_bindgen(js_name = transitionPath, unchecked_return_type = "generated.econ.TransitionFit")]
pub fn transition_path(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.TransitionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::transition_path(&specification(&spec)?).map_err(to_js_err)?)
}

/// Find a local constrained optimum using sparse interior-point quadratic subproblems.
/// @param spec - Supply unique variable names, matching finite initial levels and a scalar postfix objective using current variables, constants and model arithmetic. Optional bounds specify a variable and a lower or upper level. Optional constraints specify a label, postfix formula and a lower or upper level. Equal bounds impose equality. Set tolerance in (0, 1) for absolute residuals and max_iterations to a positive limit. Defaults are 1e-8 and 100.
/// @returns Locally optimal levels and bound multipliers in variable order, objective, constraint values and multipliers in constraint order, maximum feasibility violation, stationarity and complementarity residuals. A local solution does not certify global optimality.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for malformed expressions, inconsistent bounds, an infeasible subproblem or failed convergence.
/// @see Goulart and Chen (2024). Clarabel: An interior-point solver for conic programs with quadratic objectives. https://arxiv.org/abs/2405.12762
/// @example
/// ```ts
/// const fit = econ.constrainedMinimum({
///   variables: ["x"],
///   initial: [1],
///   objective: [{ current: "x" }, { constant: 2 }, "add", { pow: 2 }, { constant: 0.5 }, "mul"],
///   bounds: [{ variable: "x", lower: 0 }]
/// });
/// console.log(fit.levels);
/// ```
#[wasm_bindgen(js_name = constrainedMinimum, unchecked_return_type = "generated.econ.MinimumFit")]
pub fn constrained_minimum(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.MinimumSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::constrained_minimum(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve joint sovereign borrowing, default and lender pricing with exclusion and stochastic re-entry.
/// @param spec - Supply strictly increasing positive income levels, a square row-stochastic transition matrix, positive default_output no greater than income and a strictly increasing nonnegative face-value debt grid starting at zero. Set discount and reentry in (0,1) and (0,1] respectively, positive CRRA risk_aversion, nonnegative per-period decimal rate, maturity in (0,1], nonnegative coupon on unmatured claims, recovery in [0,1] on scheduled service and nonnegative lender_risk on log income. Choose method discrete, interpolated, a chatterjee_eyigungor object with a positive uniform shock half-width (width), or a taste_shocks object with positive debt_scale and default_scale. Set price damping in (0,1], positive absolute tolerance and max_iterations. Optional simulation uses zero-based initial_income and initial_debt indices and seed from zero through 2^53 - 1. After discarding burn_in observations, periods must cover the default date plus before and after counts.
/// @returns Income rows and debt columns. Values and default probabilities use inherited debt, while prices and issuance revenue use promised next debt. Conditional mean next debt is null without repayment and per-period decimal yield spreads are null at zero prices. Includes convergence diagnostics and optional simulated event averages.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for invalid probabilities, debt grids or preferences, oversized simulations or failure of the price or policy iteration.
/// @see Arellano (2008). Default Risk and Income Fluctuations in Emerging Economies. https://doi.org/10.1257/aer.98.3.690
/// @see Chatterjee and Eyigungor (2012). Maturity, Indebtedness, and Default Risk. https://doi.org/10.1257/aer.102.6.2674
/// @example
/// ```ts
/// const fit = econ.sovereignDefault({
///   income: [1],
///   transition: [[1]],
///   default_output: [0.5],
///   debt: [0, 0.1], discount: 0.8, risk_aversion: 1, rate: 0.04, maturity: 1, coupon: 0,
///   recovery: 0, reentry: 0.25, lender_risk: 0, method: "discrete", damping: 1,
///   tolerance: 1e-10, max_iterations: 300
/// });
/// console.log(fit.prices);
/// ```
#[wasm_bindgen(js_name = sovereignDefault, unchecked_return_type = "generated.econ.DefaultFit")]
pub fn sovereign_default(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DefaultSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::sovereign_default(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve a discounted continuous decision problem by Chebyshev collocation and damped Newton updates.
/// @param spec - Supply unique state and shock names, one control name, one finite increasing pair of bounds per state and a finite increasing control_bounds pair. Each term of reward or a transition row has a finite coefficient and nonnegative integer powers in states, control, then independent standard normal shocks order. Use one transition row per state. Provide discount in [0,1), grid tensor with degrees 1–12 or smolyak with directional levels 1–5 in orders (one per state, at most 256 grid nodes), quadrature order 5, 7, 10, 15 or 20 per shock (at most 1,024 joint nodes), positive tolerance and max_iterations, interior probe rows and optional adaptive_refinements (Smolyak only). Optional impulse supplies initial levels, shock increments and common paths in draw, time, shock order.
/// @returns Physical nodes, Chebyshev powers and coefficients, quadrature diagnostics, raw probe estimates, refinement history and optional paired impulse responses. Check accurate for the off-grid Euler and Bellman tolerances. The domain_escapes field counts transitions requiring extrapolation.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for inconsistent polynomial dimensions, unsupported quadrature, oversized grids, a singular basis or failed convergence.
/// @see Judd, Maliar, Maliar and Valero (2013). Smolyak Method for Solving Dynamic Economic Models: Lagrange Interpolation, Anisotropic Grid and Adaptive Domain. https://doi.org/10.3386/w19326
/// @example
/// ```ts
/// const fit = econ.collocation({
///   states: ["capital"],
///   shocks: ["innovation"], control: "saving",
///   bounds: [[-2, 2]],
///   control_bounds: [-2, 2],
///   reward: [
///     { coefficient: 0.75, powers: [2, 0, 0] }, { coefficient: 1, powers: [1, 1, 0] },
///     { coefficient: -1, powers: [0, 2, 0] }
///   ],
///   transition: [[{ coefficient: 0.5, powers: [1, 0, 0] }, { coefficient: 0.25, powers: [0, 0, 1] }]],
///   discount: 0.5, grid: "tensor",
///   orders: [2], quadrature: 5, tolerance: 1e-9, max_iterations: 20,
///   probes: [[0.5]]
/// });
/// console.log(fit.quadrature_variance);
/// ```
#[wasm_bindgen(js_name = collocation, unchecked_return_type = "generated.econ.CollocationFit")]
pub fn collocation(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CollocationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::collocation(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate a stationary structural model with missing Gaussian measurements and test local identification.
/// @param spec - Supply model declarations, observables with weighted variable terms (negative shift for lags, positive for conditional expectations), and date-by-observable data with null for missing cells. Entire dates may be missing, but every column needs a finite observation. Offsets, trends, independent error standard deviations and demeaning default to zero or off. Optional shock_scales must cover all innovations, otherwise use unit shocks. List 1–32 distinct free parameters in output order under the model bounds. Omit parameters only for evaluation without sampling or tempering. Set method to evaluate (default), maximum_likelihood or posterior_mode. Posterior modes and optional sampling require proper labelled priors. Supply sampler with chain settings, positive step_size and a kernel of random_walk, hmc with 1 to 1024 leapfrog steps, or nuts with max_depth from 1 to 10. Bridge and Geweke evidence require movement in every chain and at least 20 retained draws. The bridge requires feasible prior support and convergence. Geweke also requires all prior draws feasible and a usable reference distribution. Optional tempering runs adaptive sequential Monte Carlo from the continuous prior. Supply at least two particles, positive max_stages, ess_fraction in (0, 1), positive proposal step_size, unsigned 32-bit seed and retain to select whether to include final draws.
/// @returns Natural parameter values, likelihood, score, curvature, rank and policy derivatives, innovation diagnostics, smoothed levels and standardized shocks, initial and shock contributions, plus requested posterior, evidence and predictive diagnostics. The optional tempered result includes posterior means, log evidence, likelihood powers, effective sample sizes and move rates by stage.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for invalid measurements, innovation scales or priors, a failed policy solve or an unresolved estimation problem.
/// @see Kalman (1960). A New Approach to Linear Filtering and Prediction Problems. https://doi.org/10.1115/1.3662552
/// @see Rauch, Tung and Striebel (1965). Maximum likelihood estimates of linear dynamic systems. https://doi.org/10.2514/3.3166
/// @see Herbst and Schorfheide (2014). Sequential Monte Carlo Sampling for DSGE Models. https://doi.org/10.1002/jae.2397
/// @example
/// ```ts
/// const fit = econ.estimateModel({
///   model: {
///     variables: [{ name: "x", initial: 0 }],
///     shocks: ["e"],
///     parameters: [{ name: "rho", value: 0.5, lower: -1, upper: 1 }],
///     equations: [
///       {
///         label: "law",
///         residual: [
///           { current: "x" }, { lag: "x" }, { parameter: "rho" }, "mul", "sub",
///           { shock: "e" }, "sub"
///         ]
///       }
///     ]
///   },
///   observables: [{ name: "reading", terms: [{ variable: "x", shift: 0, weight: 1 }], error_sd: 0.1 }],
///   data: [[0.2], [null], [-0.1], [0.4]],
///   parameters: [{ name: "rho", prior: "uniform" }],
///   shock_scales: [{ shock: "e", sd: 0.3 }]
/// });
/// console.log(fit.log_likelihood);
/// ```
#[wasm_bindgen(js_name = estimateModel, unchecked_return_type = "generated.econ.EstimationFit")]
pub fn estimate_model(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EstimationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::estimate_model(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate structural parameters by weighted impulse, autocovariance and simulated moment matching.
/// @param spec - Supply a stationary model, one to 32 unique parameter labels with initial values and optional open bounds in the model, at least one target per free parameter in total and a symmetric positive definite weight matrix in target order. Each target has a kind, variable and empirical value. Use impulse with a shock label, horizon starting at zero and strictly positive scale in innovation standard deviations. Use autocovariance or simulated_covariance with other and nonnegative lag. Use simulated_moment with integer power one to four. For simulated targets supply common unit innovations in date by shock order. Omit draws otherwise. Discard burn initial rows (default zero), retaining at least one row and two overlapping rows per simulated covariance. Targets must be complete and identify all free parameters locally.
/// @returns Parameter estimates, fitted moments, fitted minus empirical residuals, weighted loss, target sensitivities, weighted singular values, numerical rank and iteration count.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for missing or incompatible targets, invalid weights, rank deficiency or optimization failure.
/// @see Christiano, Eichenbaum and Evans (2005). Nominal Rigidities and the Dynamic Effects of a Shock to Monetary Policy. https://doi.org/10.1086/426038
/// @example
/// ```ts
/// const fit = econ.matchModel({
///   model: {
///     variables: [{ name: "x", initial: 0 }],
///     shocks: ["e"],
///     parameters: [{ name: "rho", value: 0.5 }, { name: "sigma", value: 0.3 }],
///     equations: [
///       {
///         label: "law",
///         residual: [
///           { current: "x" }, { lag: "x" }, { parameter: "rho" }, "mul", "sub",
///           { shock: "e" }, { parameter: "sigma" }, "mul", "sub"
///         ]
///       }
///     ]
///   },
///   parameters: ["rho"],
///   targets: [{ kind: "impulse", variable: "x", shock: "e", horizon: 1, scale: 1, value: 0.24 }],
///   weight: [[1]]
/// });
/// console.log(fit.rank);
/// ```
#[wasm_bindgen(js_name = matchModel, unchecked_return_type = "generated.econ.MatchFit")]
pub fn match_model(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.MatchSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::match_model(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate a hierarchical DSGE-VAR and identify shocks by the structural impact rotation.
/// @param spec - Supply a stationary model, ordered variables with one series per independent unit shock, complete equally spaced observations in steady-state deviations (one row per date), positive lags below the row count, optional intercept (default false) and horizons giving the last response period (zero is impact). For p lags the first p rows condition the likelihood. Each point in the nonempty prior supplies positive mass and optional parameters by label. A positive strength times the usable date count gives the prior sample size. Subtract the regressor count to obtain prior degrees of freedom, which must exceed the series count minus one. Posterior degrees must exceed the series count plus one. Omit strength for exact population restrictions.
/// @returns Integrated log evidence, highest-mass zero-based index, conditional population moments, orthogonal rotations, posterior probabilities, coefficient and covariance means, root diagnostics and responses at conditional means. Averaged responses are flat by horizon, variable and shock.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for misaligned data, inadmissible prior strength or masses, nonstationarity or a singular posterior system.
/// @see Del Negro and Schorfheide (2004). Priors from General Equilibrium Models for VARs. https://doi.org/10.1111/j.1468-2354.2004.00139.x
/// @example
/// ```ts
/// const fit = econ.dsgeVar({
///   model: {
///     variables: [{ name: "x", initial: 0 }],
///     shocks: ["e"],
///     parameters: [{ name: "rho", value: 0.8 }, { name: "sigma", value: 0.3 }],
///     equations: [
///       {
///         label: "law",
///         residual: [
///           { current: "x" }, { lag: "x" }, { parameter: "rho" }, "mul", "sub",
///           { shock: "e" }, { parameter: "sigma" }, "mul", "sub"
///         ]
///       }
///     ]
///   },
///   variables: ["x"],
///   data: [[0], [0.3], [0.24], [0.192], [0.1536]], lags: 1, horizons: 2,
///   prior: [{ strength: 1, parameters: { rho: 0.8 }, mass: 1 }, { mass: 1 }]
/// });
/// console.log(fit.log_evidence);
/// ```
#[wasm_bindgen(js_name = dsgeVar, unchecked_return_type = "generated.econ.DsgeVarFit")]
pub fn dsge_var(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DsgeVarSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    keyed_result(&econ::dsge_var(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate a structural policy's bootstrap log likelihood and filter its observed level.
/// @param spec - Provide one calibrated policy with unit prior mass. Choose order 1–3, a positive shock scale, one initial deviation per variable in declaration order, a named observable, consecutive observations in levels (null advances the state without a measurement update) and positive measurement_std in level units. At least one observation must be present. Supply at least two particles, resample_fraction in (0, 1] and an unsigned 32-bit PCG64 seed. Set replicates to one, max_particles equal to particles, delayed_acceptance to false and temperatures to [1.0]. The resampling fraction sets the effective sample size threshold relative to particle count.
/// @returns Log evidence, posterior probabilities in model order, prior overlap, an effective sample size warning and per-stage predicted and filtered levels, state and parameter effective sample sizes, counts and acceptance diagnostics.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for incompatible particle counts, invalid observation scales, a failed policy solve or degenerate weights.
/// @see Gordon, Salmond and Smith (1993). Novel approach to nonlinear/non-Gaussian Bayesian state estimation. https://doi.org/10.1049/ip-f-2.1993.0015
/// @example
/// ```ts
/// const spec: Parameters<typeof econ.particleFilter>[0] = {
///   models: [
///     {
///       policy: {
///         model: {
///           variables: [{ name: "x", initial: 0 }],
///           shocks: ["e"],
///           parameters: [{ name: "rho", value: 0.8 }, { name: "sigma", value: 0.3 }],
///           equations: [
///             {
///               label: "law",
///               residual: [
///                 { current: "x" }, { lag: "x" }, { parameter: "rho" }, "mul", "sub",
///                 { shock: "e" }, { parameter: "sigma" }, "mul", "sub"
///               ]
///             }
///           ]
///         }
///       },
///       prior: 1
///     }
///   ],
///   order: 2, scale: 1,
///   initial: [0], observable: "x",
///   observations: [0.2, null, -0.1], measurement_std: 0.4, particles: 64, max_particles: 64,
///   replicates: 1, resample_fraction: 0.5, delayed_acceptance: false,
///   temperatures: [1], seed: 1729
/// };
/// console.log(econ.particleFilter(spec).posterior);
/// console.log(econ.smcSquared(spec).posterior);
/// console.log(econ.temperedSmc(spec).posterior);
/// ```
#[wasm_bindgen(js_name = particleFilter, unchecked_return_type = "generated.econ.ParticleFit")]
pub fn particle_filter(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ParticleSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::particle_filter(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve saving on an asset grid and propagate household income risk and employment across dates.
/// @param spec - Supply at least two strictly increasing asset nodes in goods whose endpoints are hard limits, positive income by state, a current-by-next probability matrix, beta in (0, 1), positive risk_aversion and a decimal net real rate above -1 within the clearing bracket if supplied. Optional initial mass by state and asset selects an invariant mixture. Supply market for bond or capital clearing and search for matching with unemployed then employed states. Set refinements from zero to twelve and horizon to the number of derivative dates. Both default to zero. Supply distinct inputs exactly when horizon is positive. Choose from rate, transfer, wage, finding, separation and productivity as appropriate for the market. The derivative step is at least 1e-9 in level units (default 1e-5). Optional shocks are additive level changes announced together before date zero. With a nonempty path, set curvature_step to at least 1e-6 to request second-order responses along it.
/// @returns Stationary policies and probability mass by income and asset, aggregate assets and consumption, equilibrium and numerical diagnostics, optional employment outcomes, Jacobians by output and input dates, and dated aggregates.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for invalid grids, infeasible consumption, malformed income transitions or failure of the policy or market solver.
/// @see Carroll (2005). The Method of Endogenous Gridpoints for Solving Dynamic Stochastic Optimization Problems. https://doi.org/10.3386/t0309
/// @see Auclert, Bardóczy, Rognlie and Straub (2019). Using the Sequence-Space Jacobian to Solve and Estimate Heterogeneous-Agent Models. https://doi.org/10.3386/w26123
/// @example
/// ```ts
/// const fit = econ.household({
///   grid: [0, 1, 2, 4],
///   income: [1, 1],
///   transition: [[0.82, 0.18], [0.02, 0.98]], beta: 0.9, risk_aversion: 1, rate: 0
/// });
/// console.log(fit.assets);
/// ```
#[wasm_bindgen(js_name = household, unchecked_return_type = "generated.econ.HouseholdFit")]
pub fn household(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.HouseholdSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::household(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve annuitized finite-age pension reform or a perpetual-youth saddle path with public debt.
/// @param spec - Set kind to life_cycle or youth and supply the corresponding economy. For life_cycle, specify age survival probabilities in (0, 1] until a final zero, positive efficiencies for working ages followed by at least one retired age, initial_tax and a nonempty taxes path in [0, 1) whose last rate persists, positive capital bounds, risk aversion and production parameters. For youth, supply a nonnegative mortality hazard, nonnegative real debt per person, ordered disjoint capital brackets, a zero-based root index for multiple candidates, strictly increasing nonnegative times and a nominal policy shift per time in instantaneous rate units.
/// @returns For life_cycle, age masses, initial and terminal steady states and reform accounts in date order. For youth, stationary capital roots, saddle eigenvalues and the stable consumption and capital path with real, nominal and annuity rates.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for invalid demographics or policy paths, ambiguous steady states, invalid brackets or failed convergence.
/// @see Blanchard (1984). Debt, Deficits and Finite Horizons. https://doi.org/10.3386/w1389
/// @example
/// ```ts
/// const fit = econ.cohorts({
///   kind: "life_cycle",
///   economy: {
///     discount: 1, risk_aversion: 1,
///     survival: [0.5, 0],
///     efficiency: [1], productivity: 6, capital_share: 0.5, depreciation: 1, initial_tax: 0,
///     taxes: [0],
///     capital_bounds: [0.3333333333333333, 1], tolerance: 1e-11, terminal_tolerance: 1e-7,
///     max_iterations: 100
///   }
/// });
/// console.log(fit);
/// ```
#[wasm_bindgen(js_name = cohorts, unchecked_return_type = "generated.econ.CohortFit")]
pub fn cohorts(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CohortSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::cohorts(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve continuous-time log-utility saving with Poisson income, sparse upwind policies and forward probability flows.
/// @param spec - Supply at least two strictly increasing liquid assets in consumption units, positive labor efficiencies, a square income generator with nonnegative off-diagonal intensities and zero row sums, and a positive instantaneous discount rate. Set market kind to fixed for a net real rate and wage, or production for Cobb-Douglas technology and capital bounds. An optional illiquid grid adds costly transfers. Under production, shocks are positive productivity multipliers for successive intervals of length step. Omit for steady state. Supply positive step in generator time units even for a stationary solve, positive max_iterations, tolerance in [1e-14, 1e-4] and boundary_tolerance in (0, 0.1] for truncation and terminal mass errors.
/// @returns Grid weights, stationary household values, consumption, asset drifts, probability mass, income margins, clearing and boundary diagnostics and optional transition results. State order runs from income to illiquid to liquid, with liquid fastest.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for invalid asset grids or generators, inconsistent markets, excessive boundary errors or failed convergence.
/// @see Achdou, Han, Lasry, Lions and Moll (2017). Income and Wealth Distribution in Macroeconomics: A Continuous-Time Approach. https://doi.org/10.3386/w23732
/// @example
/// ```ts
/// const fit = econ.continuousEconomy({
///   assets: [1, 2, 3],
///   income: [1, 1],
///   generator: [[-2, 2], [1, -1]], discount: 2,
///   market: {
///     kind: "production", productivity: 1, capital_share: 0.5, depreciation: 0,
///     capital_bounds: [0.5, 1.5]
///   },
///   step: 1, tolerance: 1e-10, boundary_tolerance: 0.000001, max_iterations: 100
/// });
/// console.log(fit.stationary);
/// ```
#[wasm_bindgen(js_name = continuousEconomy, unchecked_return_type = "generated.econ.ContinuousFit")]
pub fn continuous_economy(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ContinuousSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::continuous_economy(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve Gaussian attention, dispersed and sticky expectations, or forecast-revision regressions.
/// @param spec - Choose method gaussian, dynamic, strategic, household, sticky, dispersed, estimate or revisions. For gaussian, use square nested prior and loss matrices in state order. Set budget to full for exact revelation or supply a single bits or price field for nonnegative capacity per period or cost per nat. Omit transition for one decision. For dynamic, supply chronological regimes with a persistent last regime. Strategic blocks share a budget and household types have individual budgets. For sticky and dispersed, horizon counts the impact period and observations, if present, must be complete. For estimate, supply solved systems with identical observable order and units and chronological observations with null for missing cells. For revisions, pair realized, current and previous by target date with a nonnegative HAC lag.
/// @returns The selected method and its solution. Gaussian results include posterior covariance, consensus gain, marginal price and individual state system. Exact revelation has no finite bit count. Moving-average results report equilibrium residuals and a separate truncation flag. Estimation returns log likelihoods in input order and the first maximizing index, starting at zero.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for incompatible covariance matrices, invalid information budgets, misaligned measurements or an unresolved solution.
/// @see Maćkowiak, Matějka and Wiederholt (2023). Rational Inattention: A Review. https://doi.org/10.1257/jel.20211524
/// @example
/// ```ts
/// const fit = econ.information({
///   method: "gaussian",
///   prior: [[4]],
///   loss: [[1]],
///   budget: { bits: 1 }
/// });
/// console.log(fit);
/// ```
#[wasm_bindgen(js_name = information, unchecked_return_type = "generated.econ.InformationFit")]
pub fn information(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.InformationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::information(&specification(&spec)?).map_err(to_js_err)?)
}

/// Project dated policy shifts onto causal responses or enforce a linear policy rule.
/// @param spec - Supply integer decision and vintage (no later than decision), a permutation of consecutive forecast dates beginning at decision + 1, outcome and instrument labels, one physical unit per instrument and a flat baseline in the supplied date order with outcomes varying fastest. Provide one response row per dated outcome with instruments in columns. Alternatively supply source with one key (policy, household, identified or local) and its matching model or fit. Supply one implementation date per instrument or omit implementation to use decision + 1 for all instruments. Optional lower and upper bounds use instrument units. The default loss minimizes squared deviations from zero. Override the target and symmetric weights with a per-period discount in (0, 1] or supply rule equations and set exact to require zero implementation error. Use draws or bank for uncertainty, never both. Supply comparison to test spanning or interval to bound responses while holding shifts fixed. Use chronological revisions to track policy changes.
/// @returns Optimal shifts, projected path, loss, rank, signed implementation errors, active bounds and optional posterior, model-bank, Wold and revision diagnostics in the input order.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for future vintages, mismatched dates or units, infeasible restrictions or numerical failure.
/// @see Wolf and McKay (2022). What Can Time-Series Regressions Tell Us About Policy Counterfactuals?. https://www.nber.org/papers/w30358
/// @see Barnichon and Mesters (2023). A Sufficient Statistics Approach for Macro Policy. https://doi.org/10.1257/aer.20220581
/// @see Caravello, McKay and Wolf (2024). Evaluating Monetary Policy Counterfactuals: When Do We Need Structural Models?. https://www.nber.org/papers/w32988
/// @example
/// ```ts
/// const fit = econ.counterfactual({
///   decision: 0, vintage: 0,
///   dates: [1, 2],
///   outcomes: ["gap"],
///   instruments: ["rate"],
///   units: ["pp"],
///   baseline: [1, 2],
///   responses: [[1], [1]]
/// });
/// console.log(fit.rank);
/// ```
#[wasm_bindgen(js_name = counterfactual, unchecked_return_type = "generated.econ.CounterfactualFit")]
pub fn counterfactual(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CounterfactualSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::counterfactual(&specification(&spec)?).map_err(to_js_err)?)
}

/// Update a finite prior over structural policies by nested sequential Monte Carlo.
/// @param spec - Provide calibrated policies with positive prior masses summing to one and matching variable and shock axes. Choose order 1–3, a positive shock scale, one initial deviation per variable in declaration order, a named observable, consecutive observations in levels (null advances the state without a measurement update) and positive measurement_std for Gaussian noise in level units. At least one observation must be present. Supply at least two particles, resample_fraction in (0, 1], an unsigned 32-bit PCG64 seed, positive replicates per model and temperatures [1.0]. Set max_particles to particles or more. A higher maximum enables adaptive particle doubling and likelihood-ratio exchange. Set delayed_acceptance to true to screen proposals using the zero-shock path. The resampling fraction sets the effective sample size threshold relative to particle count.
/// @returns Log evidence, posterior probabilities in model order, prior overlap, an effective sample size warning and per-stage predicted and filtered levels, state and parameter effective sample sizes, counts and acceptance diagnostics. Reported state ESS follows any exchange. Reliability also depends on pre-exchange ESS. The last stage skips outer resampling and mutation. See particleFilter for a shared example.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for invalid prior masses, counts or replica settings, incompatible model axes or degenerate state or parameter weights.
/// @see Chopin, Jacob and Papaspiliopoulos (2013). SMC²: an efficient algorithm for sequential analysis of state space models. https://doi.org/10.1111/j.1467-9868.2012.01046.x
#[wasm_bindgen(js_name = smcSquared, unchecked_return_type = "generated.econ.ParticleFit")]
pub fn smc_squared(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ParticleSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::smc_squared(&specification(&spec)?).map_err(to_js_err)?)
}

/// Temper structural bootstrap likelihood estimates on the space of model calibrations and filter draws.
/// @param spec - Provide calibrated policies with positive prior masses summing to one and matching variable and shock axes. Choose order 1–3, a positive shock scale, one initial deviation per variable in declaration order, a named observable, consecutive observations in levels (null advances the state without a measurement update) and positive measurement_std for Gaussian noise in level units. At least one observation must be present. Supply at least two particles, resample_fraction in (0, 1], an unsigned 32-bit PCG64 seed, positive replicates per model and strictly increasing positive temperatures ending at one. Set max_particles equal to particles and delayed_acceptance to true to screen proposals using the zero-shock path or false to skip screening. The resampling fraction sets the effective sample size threshold relative to particle count.
/// @returns Log evidence, posterior probabilities in model order, prior overlap, an effective sample size warning and per-stage predicted and filtered levels, state and parameter effective sample sizes, counts and acceptance diagnostics. Each stage applies a new power to the full sample. The final stage leaves the updated outer weights in place without resampling or mutation. See particleFilter for a shared example.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for invalid temperatures, incompatible particle counts or model axes, a failed policy solve or degenerate weights.
/// @see Herbst and Schorfheide (2014). Sequential Monte Carlo Sampling for DSGE Models. https://doi.org/10.1002/jae.2397
#[wasm_bindgen(js_name = temperedSmc, unchecked_return_type = "generated.econ.ParticleFit")]
pub fn tempered_smc(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ParticleSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::tempered_smc(&specification(&spec)?).map_err(to_js_err)?)
}

/// Fit a wealth density, project household dynamics, estimate a capital law or audit recursive forecasts.
/// @param spec - Set method to density for increasing asset bounds, a mean followed by centered moments through at most order six and a positive quadrature segment count. For reiter, supply a household on a fixed grid, positive rank and horizon, a transfer impulse in goods and optionally two to six conditional moments per income. For krusell_smith, supply a production household, capital grid, log productivity states and Markov transition, zero-based training and audit paths, burn_in, tolerance in (0, 0.001] and positive max_iterations. For den_haan, supply positive initial capital, log productivity by date, one positive reference capital level per forecast date and coefficients in intercept, log capital and productivity order. Forecasts use the previous prediction after the first date. Both household methods require a stationary baseline with zero refinements, zero baseline horizon, no search and no shocks. Include a firm if specifying a market.
/// @returns The method tag identifies the result. Density returns coefficients and moments, Reiter returns distribution and wealth responses, Krusell–Smith returns the estimated law and diagnostics, and Den Haan returns recursive forecasts and absolute log errors in percent.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for incompatible moments, invalid paths, nonpositive capital, a singular projection or convergence failure.
/// @see Winberry (2018). A method for solving and estimating heterogeneous agent macro models. https://doi.org/10.3982/QE740
/// @see Reiter (2009). Solving heterogeneous-agent models by projection and perturbation. https://doi.org/10.1016/j.jedc.2008.08.010
/// @see Krusell and Smith (1998). Income and Wealth Heterogeneity in the Macroeconomy. https://doi.org/10.1086/250034
/// @see Den Haan (2010). Assessing the accuracy of the aggregate law of motion in models with heterogeneous agents. https://doi.org/10.1016/j.jedc.2008.12.009
/// @example
/// ```ts
/// const fit = econ.aggregateLaw({
///   method: "den_haan", initial: 2, reference: [4, 2],
///   productivity: [0, 0], coefficients: [0, 1, 1]
/// });
/// if (fit.method === "den_haan") console.log(fit.forecast, fit.maximum);
/// ```
#[wasm_bindgen(js_name = aggregateLaw, unchecked_return_type = "generated.econ.AggregateLawFit")]
pub fn aggregate_law(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.AggregateLawSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::aggregate_law(&specification(&spec)?).map_err(to_js_err)?)
}

/// Recover a balanced Ho–Kalman state-space system from impulse responses or household Jacobians.
/// @param spec - Set source to an object with one key. For responses, supply unique inputs and outputs and a list of responses with one flat row-major output-by-input block per date starting at impact. For household, supply jacobians to use the date-zero news columns for consumption and assets. Set positive block_rows and block_columns and provide at least block_rows + block_columns + 1 response dates. Set relative singular-value tolerance in (0, 1) and optionally a positive order no larger than numerical rank. Omit order to retain all numerical modes. Optional inference takes flat date-major deviations y with finite placeholders for missing values, aligned observed flags, nonnegative shock_variances and measurement_variances by label in squared input and output units, and a nonnegative forecast horizon. Set stationary to true for a stable prior or false for a known zero initial state.
/// @returns Input and output labels, retained order, rank, singular values, row-major transition, impact, observation and direct matrices, reconstructed responses, maximum absolute error and optional Gaussian likelihood, states and forecasts.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for inconsistent labels or dimensions, invalid block counts or order, an unresolved factorization or invalid filtering inputs.
/// @see Ho and Kalman (1966). Effective construction of linear state-variable models from input/output functions. https://doi.org/10.1524/auto.1966.14.112.545
/// @example
/// ```ts
/// const fit = econ.realize({
///   source: { responses: {
///     inputs: ["shock"], outputs: ["output"],
///     responses: [[1], [1], [0.5], [0.25], [0.125]]
///   } },
///   block_rows: 2, block_columns: 2, tolerance: 1e-10, order: null, inference: null
/// });
/// console.log(fit.order, fit.transition);
/// ```
#[wasm_bindgen(js_name = realize, unchecked_return_type = "generated.econ.RealizationFit")]
pub fn realize(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RealizationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::realize(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve continuous liquid saving, lumpy portfolio changes and optional participation under Markov income risk.
/// @param spec - Supply at least two increasing liquid nodes in grid, increasing nonnegative illiquid holdings, positive work income by state and a row-stochastic income transition matrix. Set beta in (0, 1), risk_aversion above zero, decimal rate and illiquid_rate above -1 and nonnegative adjustment_cost in goods. Optional participation adds a nonworking alternative. A positive taste_scale smooths choices. Zero (default) selects the first maximizer. Supply initial unit mass by state, illiquid then liquid holding for multiple stationary distributions.
/// @returns Values and stationary mass in income, illiquid, liquid order, with liquid fastest. Within each state, feasible alternatives follow increasing holdings with work before nonwork. Includes conditional policies, choice probabilities, mean asset holdings and consumption, employment and adjustment fractions, and numerical diagnostics.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for invalid asset grids, income transitions or adjustment costs, ambiguous stationary distributions or failed convergence.
/// @see Iskhakov, Jørgensen, Rust and Schjerning (2017). The endogenous grid method for discrete-continuous dynamic choice models with (or without) taste shocks. https://doi.org/10.3982/QE643
/// @example
/// ```ts
/// const fit = econ.householdChoices({
///   grid: [0, 1, 2],
///   illiquid: [0, 1],
///   income: [1],
///   transition: [[1]], beta: 0.5, risk_aversion: 1, rate: 0, illiquid_rate: 0,
///   adjustment_cost: 0
/// });
/// console.log(fit.consumption);
/// ```
#[wasm_bindgen(js_name = householdChoices, unchecked_return_type = "generated.econ.HouseholdChoiceFit")]
pub fn household_choices(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.HouseholdChoiceSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::household_choices(&specification(&spec)?).map_err(to_js_err)?)
}

/// Clear a heterogeneous household economy with sticky prices, a monetary rule and a leveraged intermediary.
/// @param spec - Supply a household with stationary income, a fixed asset grid and a net real rate supporting positive aggregate saving. Omit its market, search and path options. Set slope to a positive Phillips curve coefficient. The bank needs leverage above one, a positive spread, nonnegative sensitivity to leverage, positive loan duration and payout in [0, 1]. Each policy rule sets nonnegative inflation and output responses, smoothing in [0, 1) and an optional nominal rate floor. Supply a nonempty shocks path known at date zero. Each entry defaults to zero for omitted fields. Use decimal monetary and cost shocks, nonnegative purchases in goods, default as a principal write-off fraction in [0, 1] and finding and separation as probability changes for two-state income only. Omit counterfactual for a single rule. Set tolerance in (0, 1) and positive max_iterations, defaulting to 1e-9 and 40.
/// @returns Stationary output, deposits, loans and bank equity, the equilibrium baseline and optional counterfactual paths of prices, spending, credit, net worth, household outcomes and market-clearing diagnostics.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for incompatible household settings, invalid price slopes or leverage, malformed shocks or failed market clearing.
/// @see Kaplan, Moll and Violante (2018). Monetary Policy According to HANK. https://doi.org/10.1257/aer.20160042
/// @see Auclert, Bardóczy, Rognlie and Straub (2019). Using the Sequence-Space Jacobian to Solve and Estimate Heterogeneous-Agent Models. https://doi.org/10.3386/w26123
/// @example
/// ```ts
/// const fit = econ.hank({
///   household: {
///     grid: [0, 0.25, 0.5, 1, 2, 4, 8],
///     income: [0.4, 1.4],
///     transition: [[0.82, 0.18], [0.02, 0.98]], beta: 0.9, risk_aversion: 2, rate: 0.02
///   },
///   slope: 0.1,
///   bank: { leverage: 5, spread: 0.01, sensitivity: 2, duration: 2, payout: 0.25 },
///   rule: { inflation: 1.5, output: 0.25, smoothing: 0.2 },
///   counterfactual: { inflation: 2, output: 0.25, smoothing: 0.2 },
///   shocks: [{ monetary: 0.005 }, { default: 0.001 }, {}]
/// });
/// console.log(fit.steady_deposits);
/// ```
#[wasm_bindgen(js_name = hank, unchecked_return_type = "generated.econ.HankFit")]
pub fn hank(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.HankSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::hank(&specification(&spec)?).map_err(to_js_err)?)
}
