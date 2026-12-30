//! Structural policy, estimation, heterogeneous agents and counterfactuals.

use super::evaluation::keyed_result;
use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Verify or solve a dated structural model and differentiate each residual at equilibrium.
/// @param spec - Declare variables with unique names, finite initial levels, optional strict lower and upper bounds and positive scale (default one). Optional shocks name innovations and parameters give fixed values with the same bound convention. Supply one scalar residual per unknown across equations, dependency-ordered blocks and agents. Each residual is postfix, with operands constant, parameter, lag, current, lead or shock followed by add, sub, mul, div, neg, log, exp or a constant pow. Optional grids supply point and integrate. The expect operator conditions on public continuations or a named distribution of hidden shocks. Agent objectives net of information costs generate discounted conditions and may include additional laws. Solver defaults to newton, with analytic verification and trust_region also available. Positive tolerance and max_iterations default to 1e-10 and 100. Missing data are rejected.
/// @returns Equilibrium levels, labelled residuals, source references, sparsity, iteration and storage diagnostics. Raw lag, current, lead and static Jacobians are flat row-major square matrices. Innovation derivatives have one column per shock.
/// @throws Error - Throws for undeclared symbols, invalid expressions or bounds, an inconsistent system or failure to find an equilibrium.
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
/// @param spec - Supply a dated model with white innovations. Choose klein (default), sims or blanchard_kahn as method and optionally permute lagged names in state_order. The reduce flag omits inactive lag columns by default. The boundary option sets a sensitivity band around unit modulus (default 1e-8 in (0,1)) and tolerance bounds normalized residuals (default 1e-9 in (0,1e-4]).
/// @returns Levels in declaration order, root and rank diagnostics and equilibrium status. Unique graphs include row-major transition on deviations, impact per unit innovation and propagation of anticipated future deviations. Marginal policies do not have stationary moments.
/// @throws Error - Throws for invalid state ordering or solver controls, a failed equilibrium solve or a numerical factorization failure.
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
/// @param spec - Supply policy containing a checked model, a positive horizon including impact and optional innovations (date by shock in unit innovation scales), initial levels in declaration order and equally long ordered integer dates. Omit initial to start at equilibrium and dates for zero-based time.
/// @returns Variable and shock labels, levels by date, flat row-major impulse responses and cumulative variance shares by horizon, variable and shock, initial deviations and per-shock history by date, conditional forecast levels and stationary covariance when defined.
/// @throws Error - Throws for misaligned dates or shock paths, an invalid horizon, an unresolved policy or numerical overflow.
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
/// @param spec - Supply a stationary policy, unique observable names drawn from its variables, positive horizon starting on impact and positive lags for the population VAR. Set differences for first differences, subset_size for exhaustive rankings of a fixed size, and optional nonnegative measurement_variance by observable. An empty observation set diagnoses complete loss.
/// @returns Reduced ABCD representation, transmission-zero moduli where identified, innovation covariance, shock information shares by lead and ranked subsets. Includes VAR and recursive responses for full-rank projections and flags unresolved or lost recovery.
/// @throws Error - Throws for unknown or duplicated observations, invalid variances or lag orders, nonstationarity or numerical failure.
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
/// @param spec - Supply a policy with a checked model, order 2 or 3, nonnegative innovation standard deviation scale (default one), optional initial lag deviations (default zero), impulse in standard deviations by shock, positive horizon including impact, positive paths and unsigned 32-bit seed. Optional standard innovations in flat path, date, shock order replace the random draws.
/// @returns Ordinary monomial coefficients on lag deviations and scaled shocks, variance corrections, stationary mean levels and covariance through the requested order when defined, first baseline path by order, simulated levels and average paired response in date by variable order.
/// @throws Error - Throws for invalid order, inconsistent innovation dimensions, an unresolved policy or a singular higher-order system.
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
/// @param spec - Set discount in (0,1), positive risk_aversion and elasticity, per-period decimal mean_growth and inflation, nonnegative growth_volatility, news_volatility and inflation_volatility, and growth persistence strictly between -1 and 1. Choose odd growth_points of at least three or exactly one without news. Optional volatility specifies log-scale persistence, positive innovation and odd points of at least three. Inflation loads on predictable growth via inflation_loading and on growth and news shocks via inflation_growth and inflation_news. Supply finite equity leverage, positive periods and annualization, quadrature order 5, 7, 10, 15 or 20, positive tolerance and max_iterations.
/// @returns Deterministic and risky utility per unit consumption, continuation values and certainty equivalents in growth-fastest order, quadrature kernels, conditional one-period moments, real and nominal prices, annual continuous decimal yields and term premia for maturities one to periods, and recursion diagnostics. Sharpe ratio is null for constant equity returns.
/// @throws Error - Throws for invalid preferences, incompatible grids, nonpositive consumption or failure of the value recursion.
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
/// @param spec - Supply a checked model, positive horizon and method perfect_foresight, occ_bin or complementarity. Each optional shock names a shock, a signed innovation value, a zero-based impact date inside the path and an announced date no later than impact. Each bound pairs one variable with an equation and a lower or upper level. Residuals must be nonnegative at floors and nonpositive at ceilings. Use complementarity for nonlinear bounds. Initial lag and fixed terminal lead use variable order and default to steady state, except that OccBin defaults to a stable slack policy at the terminal lead. OccBin requires return_to_slack of at least one final period, default one. Optional guess gives nonlinear starting levels by date. Tolerance defaults to 1e-8 and max_iterations to 100 per announcement.
/// @returns Levels, expected leads and raw and multiplier-adjusted residuals by date, active dates by bound, lower and upper multipliers by date and bound, iteration counts, complementarity and terminal errors.
/// @throws Error - Throws for invalid dates or bounds, inconsistent equations, cycling regimes or failure to converge within the horizon.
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
/// @param spec - Supply unique variable names, matching finite initial levels and a scalar postfix objective using current variables, constants and model arithmetic. Optional bounds specify a variable and a lower or upper level. Optional constraints specify a label, postfix formula and a lower or upper level. Equal bounds impose equality. The absolute tolerance defaults to 1e-8 and max_iterations to 100.
/// @returns Candidate levels in variable order, objective, constraint values, bound and constraint multipliers, feasibility, stationarity and complementarity diagnostics. A local solution does not certify global optimality.
/// @throws Error - Throws for malformed expressions, inconsistent bounds, an infeasible subproblem or failed convergence.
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
/// @param spec - Supply strictly increasing positive income levels, a square row-stochastic transition matrix, positive default_output no greater than income and a strictly increasing nonnegative face-value debt grid starting at zero. Set discount and reentry in (0,1) and (0,1] respectively, positive CRRA risk_aversion, nonnegative per-period decimal rate, maturity in (0,1], nonnegative coupon on unmatured claims, recovery in [0,1] on scheduled service and nonnegative lender_risk on log income. Choose method discrete, interpolated, chatterjee_eyigungor with positive width for the half-range of the uniform repayment shock, or taste_shocks with positive debt_scale and default_scale. Set price damping in (0,1], positive absolute tolerance and max_iterations. Optional simulation supplies periods, burn_in, before, after, seed (0 to 2^53-1), and initial_income and initial_debt as zero-based indices.
/// @returns Income by debt tables of values, prices, policies, default probabilities, issuance revenue, decimal per-period yield spreads, convergence diagnostics and optional simulated default event averages. Undefined conditional choices and yields are null.
/// @throws Error - Throws for invalid probabilities, debt grids or preferences, oversized simulations or failure of the price or policy iteration.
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
/// @param spec - Supply unique state and shock names, one control name, one finite increasing pair of bounds per state and a finite increasing control_bounds pair. Each term of reward or a transition row has a finite coefficient and nonnegative integer powers in states, control, then independent standard normal shocks order. Use one transition row per state. Provide discount in [0,1), grid tensor with degrees or smolyak with anisotropic budgets in orders (one positive integer per state), quadrature order 5, 7, 10, 15 or 20 per shock, positive tolerance and max_iterations, interior probe rows and optional adaptive_refinements (Smolyak only). Optional impulse supplies initial levels, shock increments and common paths in draw, time, shock order.
/// @returns Physical nodes, polynomial indices, policy and value coefficients, standard normal rule, probe estimates, off-grid Euler and Bellman diagnostics, domain escapes, refinements and optional common-path impulse responses.
/// @throws Error - Throws for inconsistent polynomial dimensions, unsupported quadrature, oversized grids, a singular basis or failed convergence.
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
/// @param spec - Supply model declarations, observables with weighted variable terms (negative shift for lags, positive for conditional expectations), and date-by-observable data with null for missing cells. Offsets, trends, independent error standard deviations and demeaning default to zero or off. Optional shock_scales must cover all innovations, otherwise use unit shocks. Free parameters use declared bounds. Default evaluate uses supplied values. maximum_likelihood and posterior_mode optimize natural densities. Posterior modes and optional random_walk, hmc or nuts sampling require proper labelled priors.
/// @returns Natural parameter values, likelihood, score, curvature, rank and policy derivatives, innovation diagnostics, smoothed levels and standardized shocks, initial and shock contributions, plus requested posterior, evidence and predictive diagnostics.
/// @throws Error - Throws for invalid measurements, innovation scales or priors, a failed policy solve or an unresolved estimation problem.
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
/// @param spec - Supply a stationary model, one to 32 unique parameter labels with initial values and optional open bounds in the model, ordered targets and a symmetric positive definite weight matrix in target order. Each target has a kind, variable and empirical value. Use impulse with a shock label, horizon starting at zero and strictly positive scale in innovation standard deviations. Use autocovariance or simulated_covariance with other and nonnegative lag. Use simulated_moment with integer power one to four. Simulated targets require common draws in date by shock order and optional burn (default zero). Missing observations and rank deficiency fail.
/// @returns Parameter estimates, fitted moments, fitted minus empirical residuals, weighted loss, target sensitivities, weighted singular values, numerical rank and iteration count.
/// @throws Error - Throws for missing or incompatible targets, invalid weights, rank deficiency or optimization failure.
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
/// @param spec - Supply a stationary model, ordered variables with one series per independent unit shock, complete date by series data in steady-state deviations, positive lags, optional intercept (default false) and horizons for the last response date, counting from zero. Each prior point supplies positive mass and optional parameters by label. A positive strength times the usable date count gives the prior sample size. Subtract the regressor count to obtain prior degrees of freedom, which must exceed the series count minus one. Posterior degrees must exceed the series count plus one. Omit strength for exact population restrictions.
/// @returns Integrated log evidence, highest-mass zero-based index, conditional population moments, orthogonal rotations, posterior probabilities, coefficient and covariance means, root diagnostics and responses at conditional means. Averaged responses are flat by horizon, variable and shock.
/// @throws Error - Throws for misaligned data, inadmissible prior strength or masses, nonstationarity or a singular posterior system.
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
/// @param spec - Provide calibrated policies with positive prior masses summing to one and matching variable and shock axes. Choose order 1, 2 or 3, a positive shock scale, initial deviations in variable order, a named observable, consecutive levels with missing dates allowed and a positive Gaussian measurement standard deviation in level units. Supply at least two particles, a resampling fraction in (0,1] and a nonnegative 32-bit seed. Use one model and replica, equal initial and maximum counts, no screening and temperatures [1].
/// @returns Log evidence, posterior probabilities in model order, prior overlap, an effective sample size warning and per-stage predicted and filtered levels, state and parameter effective sample sizes, counts and acceptance diagnostics.
/// @throws Error - Throws for incompatible particle counts, invalid observation scales, a failed policy solve or degenerate weights.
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
/// @param spec - Supply increasing grid endpoints as hard asset bounds, positive income by state, a current-by-next transition matrix, discount factor beta, positive risk_aversion and a decimal net rate. Optional initial mass selects an invariant mixture. Supply market for bond or capital clearing, search for two-state matching, refinements for adaptive grids, inputs with horizon for sequence derivatives and shocks in levels for a transition path.
/// @returns Stationary policies and probability mass by income and asset, aggregate assets and consumption, equilibrium and numerical diagnostics, optional employment outcomes, Jacobians by output and input dates, and dated aggregates.
/// @throws Error - Throws for invalid grids, infeasible consumption, malformed income transitions or failure of the policy or market solver.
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
/// @param spec - Supply kind life_cycle with economy containing age survival probabilities ending at zero, worker efficiencies through retirement, payroll tax fractions by date, positive capital bounds and CRRA preferences and production inputs. For kind youth, supply instantaneous mortality, public debt, ordered stationary brackets, an explicit root index for multiple candidates, times and nominal policy shifts.
/// @returns For life_cycle, age masses, initial and terminal steady states and reform accounts in date order. For youth, stationary capital roots, saddle eigenvalues and the stable consumption and capital path with real, nominal and annuity rates.
/// @throws Error - Throws for invalid demographics or policy paths, ambiguous steady states, invalid brackets or failed convergence.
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
/// @param spec - Supply increasing liquid assets, positive income efficiencies and a row generator in inverse time units. Choose a fixed-price or Cobb-Douglas market. An optional illiquid grid adds costly transfers. Productivity multipliers by date specify a temporary production shock, with equal positive time steps and a return to baseline.
/// @returns Grid weights, stationary household values, consumption, asset drifts, probability mass, income margins, clearing and boundary diagnostics and optional transition results. State order runs from income to illiquid to liquid, with liquid fastest.
/// @throws Error - Throws for invalid asset grids or generators, inconsistent markets, excessive boundary errors or failed convergence.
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
/// @param spec - Choose method gaussian, dynamic, strategic, household, sticky, dispersed, estimate or revisions. Supply square nested covariance and loss matrices in state order. Gaussian budgets accept nonnegative bits per period, a price per nat or full revelation. Omit transition for one decision. For estimate, supply solved systems with the same observables. Use chronological measurements and matched outturns for forecast revisions.
/// @returns The selected method and its solution. Gaussian results include posterior covariance, consensus gain, marginal price and individual state system. Exact revelation has no finite bit count. Moving-average results report equilibrium residuals and a separate truncation flag. Estimation returns log likelihoods and the zero-based index of the first maximizing system.
/// @throws Error - Throws for incompatible covariance matrices, invalid information budgets, misaligned measurements or an unresolved solution.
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
/// @param spec - Supply integer decision and vintage (no later than decision), consecutive forecast dates starting one period later, outcome and instrument labels, one physical unit per instrument, a date-major baseline and unit response rows or a fitted source. Optional lower and upper bounds use instrument units. The default objective minimizes squared deviations from zero.
/// @returns Optimal shifts, projected path, loss, rank, signed implementation errors, active bounds and optional posterior, model-bank, Wold and revision diagnostics in the input order.
/// @throws Error - Throws for future vintages, mismatched dates or units, infeasible restrictions or numerical failure.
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
/// @param spec - Provide calibrated policies with positive prior masses summing to one and matching variable and shock axes. Choose order 1, 2 or 3, a positive shock scale, initial deviations in variable order, a named observable, consecutive levels with missing dates allowed and a positive Gaussian measurement standard deviation in level units. Supply at least two particles, a resampling fraction in (0,1] and a nonnegative 32-bit seed. Supply positive replicas per model and temperatures [1]. A higher maximum count enables adaptive state particle doubling and likelihood-ratio exchange. Delayed acceptance screens proposals by the zero-shock path. See particleFilter for a shared example.
/// @returns Log evidence, posterior probabilities in model order, prior overlap, an effective sample size warning and per-stage predicted and filtered levels, state and parameter effective sample sizes, counts and acceptance diagnostics.
/// @throws Error - Throws for invalid prior masses, counts or replica settings, incompatible model axes or degenerate state or parameter weights.
#[wasm_bindgen(js_name = smcSquared, unchecked_return_type = "generated.econ.ParticleFit")]
pub fn smc_squared(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ParticleSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::smc_squared(&specification(&spec)?).map_err(to_js_err)?)
}

/// Temper structural bootstrap likelihood estimates on the space of model calibrations and filter draws.
/// @param spec - Provide calibrated policies with positive prior masses summing to one and matching variable and shock axes. Choose order 1, 2 or 3, a positive shock scale, initial deviations in variable order, a named observable, consecutive levels with missing dates allowed and a positive Gaussian measurement standard deviation in level units. Supply at least two particles, a resampling fraction in (0,1] and a nonnegative 32-bit seed. Supply positive replicas per model, equal initial and maximum counts and strictly increasing temperatures ending at one. Optional delayed acceptance screens proposals by the zero-shock path. See particleFilter for a shared example.
/// @returns Log evidence, posterior probabilities in model order, prior overlap, an effective sample size warning and per-stage predicted and filtered levels, state and parameter effective sample sizes, counts and acceptance diagnostics.
/// @throws Error - Throws for invalid temperatures, incompatible particle counts or model axes, a failed policy solve or degenerate weights.
#[wasm_bindgen(js_name = temperedSmc, unchecked_return_type = "generated.econ.ParticleFit")]
pub fn tempered_smc(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ParticleSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::tempered_smc(&specification(&spec)?).map_err(to_js_err)?)
}

/// Fit a wealth density, project household dynamics, estimate a capital law or audit recursive forecasts.
/// @param spec - Choose a method. For density, supply increasing asset bounds, a mean followed by centered moments and positive quadrature segments. For reiter, supply a fixed-grid household, positive rank and horizon and a transfer impulse. For krusell_smith, supply a production household, aggregate capital grid, log productivity states and Markov transition, zero-based training and audit paths, burn_in, tolerance and max_iterations. For den_haan, supply positive initial capital, a log productivity path, positive subsequent reference levels and coefficients in intercept, log capital and productivity order.
/// @returns Density coefficients and moments, distribution and wealth responses, estimated capital law and diagnostics or recursive capital forecasts and absolute log errors in percent, according to the method.
/// @throws Error - Throws for incompatible moments, invalid paths, nonpositive capital, a singular projection or convergence failure.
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
/// @param spec - Set source.responses to unique input and output labels and one finite row-major output-by-input block per date, starting at impact. Alternatively use source.household.jacobians for date-zero consumption and asset news. Supply positive block_rows and block_columns with at least their sum plus one response dates, a relative singular-value tolerance in (0,1) and an optional positive order up to numerical rank. Optional inference supplies date-major y, aligned observed flags, nonnegative shock_variances and measurement_variances in squared units by label, stationary true for a stable prior or false for a known zero initial state and a nonnegative forecast horizon.
/// @returns Labels, retained order, rank, singular values, row-major transition, impact, observation and direct matrices, reconstructed responses, maximum absolute error and optional Gaussian likelihood, filtered states and forecasts.
/// @throws Error - Throws for inconsistent labels or dimensions, invalid block counts or order, an unresolved factorization or invalid filtering inputs.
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
/// @param spec - Supply increasing grid and illiquid nodes, positive state income, a row-stochastic transition matrix, discount beta, positive risk_aversion, decimal rate and illiquid_rate, and a nonnegative adjustment_cost in goods. Optional participation adds a nonworking alternative. Positive taste_scale smooths discrete choice. Supply initial mass for nonunique stationary laws.
/// @returns Value, conditional portfolio policies, choice probabilities and stationary mass in state, illiquid, liquid order, aggregate liquid assets, illiquid_assets, consumption, employment and numerical diagnostics.
/// @throws Error - Throws for invalid asset grids, income transitions or adjustment costs, ambiguous stationary distributions or failed convergence.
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
/// @param spec - Supply household with a stationary income process, a fixed grid and a decimal rate with positive aggregate saving. Omit its search, market and path options. Set slope to a positive Phillips curve coefficient. The bank has leverage above one, a positive decimal spread, nonnegative spread sensitivity to leverage, positive loan duration and payout in [0,1]. Each rule sets nonnegative inflation and output responses, smoothing in [0,1) and an optional nominal rate floor. Supply a nonempty dated shocks array with optional monetary, cost, purchases, default, finding and separation increments. Rates are decimals and purchases use goods levels. Omit counterfactual for a single rule. Tolerance defaults to 1e-9 and max_iterations to 40.
/// @returns Stationary output, deposits, loans and bank equity, the equilibrium baseline and optional counterfactual paths of prices, spending, credit, net worth, household outcomes and market-clearing diagnostics.
/// @throws Error - Throws for incompatible household settings, invalid price slopes or leverage, malformed shocks or failed market clearing.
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
