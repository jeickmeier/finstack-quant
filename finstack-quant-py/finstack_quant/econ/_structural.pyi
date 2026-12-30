"""Solve structural models and assess policy changes with dated equations.

>>> import json
>>> from finstack_quant import econ
>>> spec = json.loads(econ.schema.get("model_spec.schema.json"))["examples"][0]
>>> econ.steady_state(spec)["variables"]
['x']
"""

from __future__ import annotations
from finstack_quant._wire.econ import (
    AggregateLawFit,
    AggregateLawSpec,
    CohortFit,
    CohortSpec,
    CollocationFit,
    CollocationSpec,
    ContinuousFit,
    ContinuousSpec,
    CounterfactualFit,
    CounterfactualSpec,
    DefaultFit,
    DefaultSpec,
    DsgeVarFit,
    DsgeVarSpec,
    DynamicsFit,
    DynamicsSpec,
    EstimationFit,
    EstimationSpec,
    HankFit,
    HankSpec,
    HouseholdChoiceFit,
    HouseholdChoiceSpec,
    HouseholdFit,
    HouseholdSpec,
    InformationFit,
    InformationSpec,
    MatchFit,
    MatchSpec,
    MinimumFit,
    MinimumSpec,
    ParticleFit,
    ParticleSpec,
    PerturbationFit,
    PerturbationSpec,
    PolicyFit,
    PolicySpec,
    RealizationFit,
    RealizationSpec,
    RecoveryFit,
    ShockRecoverySpec,
    SteadyStateFit,
    StructuralModelSpec,
    TransitionFit,
    TransitionSpec,
    UtilityFit,
    UtilitySpec,
)

def aggregate_law(spec: AggregateLawSpec) -> AggregateLawFit:
    """Estimate household wealth dynamics or audit an aggregate capital forecast.

    Parameters
    ----------
    spec : AggregateLawSpec
        Set method to density for increasing asset bounds, a mean followed by centered moments
        through at most order six and a positive quadrature segment count. For reiter, supply a
        household on a fixed grid, positive rank and horizon, a transfer impulse in goods and
        optionally two to six conditional moments per income. For krusell_smith, supply a
        production household, capital grid, log productivity states and Markov transition,
        zero-based training and audit paths, burn_in, tolerance in (0, 0.001] and positive
        max_iterations. For den_haan, supply positive initial capital, log productivity by
        date, one positive reference capital level per forecast date and coefficients in
        intercept, log capital and productivity order. Forecasts use the previous prediction
        after the first date. Both household methods require a stationary baseline with zero
        refinements, zero baseline horizon, no search and no shocks. Include a firm if
        specifying a market.

    Returns
    -------
    AggregateLawFit
        The method tag identifies the result. Density returns coefficients and moments, Reiter
        returns distribution and wealth responses, Krusell–Smith returns the estimated law and
        diagnostics, and Den Haan returns recursive forecasts and absolute log errors in
        percent.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The moments, grid, household, state paths or capital levels are invalid.
    RuntimeError
        Estimation, policy projection or forecast propagation fails numerically.

    Sources
    -------
    - Winberry (2018). A method for solving and estimating heterogeneous agent macro models.
      https://doi.org/10.3982/QE740
    - Reiter (2009). Solving heterogeneous-agent models by projection and perturbation.
      https://doi.org/10.1016/j.jedc.2008.08.010
    - Krusell and Smith (1998). Income and Wealth Heterogeneity in the Macroeconomy.
      https://doi.org/10.1086/250034
    - Den Haan (2010). Assessing the accuracy of the aggregate law of motion in models with
      heterogeneous agents.
      https://doi.org/10.1016/j.jedc.2008.12.009

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("aggregate_law_spec.schema.json"))["examples"][0]
    >>> econ.aggregate_law(spec)["method"]
    'den_haan'
    """
    ...

def cohorts(spec: CohortSpec) -> CohortFit:
    """Solve annuitized finite-age pension reform or a perpetual-youth saddle path with public debt.

    Parameters
    ----------
    spec : CohortSpec
        Set kind to life_cycle or youth and supply the corresponding economy. For life_cycle,
        specify age survival probabilities in (0, 1] until a final zero, positive efficiencies
        for working ages followed by at least one retired age, initial_tax and a nonempty taxes
        path in [0, 1) whose last rate persists, positive capital bounds, risk aversion and
        production parameters. For youth, supply a nonnegative mortality hazard, nonnegative
        real debt per person, ordered disjoint capital brackets, a zero-based root index for
        multiple candidates, strictly increasing nonnegative times and a nominal policy shift
        per time in instantaneous rate units.

    Returns
    -------
    CohortFit
        For life_cycle, age masses, initial and terminal steady states and reform accounts in
        date order. For youth, stationary capital roots, saddle eigenvalues and the stable
        consumption and capital path with real, nominal and annuity rates.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Age schedules, demographic inputs, capital brackets or policy shifts are invalid.
    RuntimeError
        The stationary equilibrium or reform path cannot be resolved numerically.

    Sources
    -------
    - Blanchard (1984). Debt, Deficits and Finite Horizons.
      https://doi.org/10.3386/w1389

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("cohort_spec.schema.json"))["examples"][0]
    >>> econ.cohorts(spec)["kind"]
    'life_cycle'
    """
    ...

def collocation(spec: CollocationSpec) -> CollocationFit:
    """Solve a continuous decision problem by Chebyshev collocation and damped Newton steps.

    Parameters
    ----------
    spec : CollocationSpec
        Supply unique state and shock names, one control name, one finite increasing pair of
        bounds per state and a finite increasing control_bounds pair. Each term of reward or a
        transition row has a finite coefficient and nonnegative integer powers in states,
        control, then independent standard normal shocks order. Use one transition row per
        state. Provide discount in [0,1), grid tensor with degrees 1–12 or smolyak with
        directional levels 1–5 in orders (one per state, at most 256 grid nodes), quadrature
        order 5, 7, 10, 15 or 20 per shock (at most 1,024 joint nodes), positive tolerance and
        max_iterations, interior probe rows and optional adaptive_refinements (Smolyak only).
        Optional impulse supplies initial levels, shock increments and common paths in draw,
        time, shock order.

    Returns
    -------
    CollocationFit
        Physical nodes, Chebyshev powers and coefficients, quadrature diagnostics, raw probe
        estimates, refinement history and optional paired impulse responses. Check accurate for
        the off-grid Euler and Bellman tolerances. The domain_escapes field counts transitions
        requiring extrapolation.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The polynomial dimensions, grid orders, quadrature or controls are invalid.
    RuntimeError
        A basis solve, policy update or expectation fails numerically.

    Sources
    -------
    - Judd, Maliar, Maliar and Valero (2013). Smolyak Method for Solving Dynamic Economic Models:
      Lagrange Interpolation, Anisotropic Grid and Adaptive Domain.
      https://doi.org/10.3386/w19326

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("collocation_spec.schema.json"))["examples"][0]
    >>> "quadrature_variance" in econ.collocation(spec)
    True
    """
    ...

def constrained_minimum(spec: MinimumSpec) -> MinimumFit:
    """Find a local constrained optimum using sparse interior-point quadratic subproblems.

    Parameters
    ----------
    spec : MinimumSpec
        Supply unique variable names, matching finite initial levels and a scalar postfix
        objective using current variables, constants and model arithmetic. Optional bounds
        specify a variable and a lower or upper level. Optional constraints specify a label,
        postfix formula and a lower or upper level. Equal bounds impose equality. Set tolerance
        in (0, 1) for absolute residuals and max_iterations to a positive limit. Defaults are
        1e-8 and 100.

    Returns
    -------
    MinimumFit
        Locally optimal levels and bound multipliers in variable order, objective, constraint
        values and multipliers in constraint order, maximum feasibility violation, stationarity
        and complementarity residuals. A local solution does not certify global optimality.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The objective, variable names, starting point or bounds are inconsistent.
    RuntimeError
        The solver cannot resolve the optimality conditions numerically.

    Sources
    -------
    - Goulart and Chen (2024). Clarabel: An interior-point solver for conic programs with
      quadratic objectives.
      https://arxiv.org/abs/2405.12762

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("minimum_spec.schema.json"))["examples"][0]
    >>> "levels" in econ.constrained_minimum(spec)
    True
    """
    ...

def continuous_economy(spec: ContinuousSpec) -> ContinuousFit:
    """Solve continuous-time household saving with Poisson income and sparse upwind methods.

    Parameters
    ----------
    spec : ContinuousSpec
        Supply at least two strictly increasing liquid assets in consumption units, positive
        labor efficiencies, a square income generator with nonnegative off-diagonal intensities
        and zero row sums, and a positive instantaneous discount rate. Set market kind to fixed
        for a net real rate and wage, or production for Cobb-Douglas technology and capital
        bounds. An optional illiquid grid adds costly transfers. Under production, shocks are
        positive productivity multipliers for successive intervals of length step. Omit for
        steady state. Supply positive step in generator time units even for a stationary solve,
        positive max_iterations, tolerance in [1e-14, 1e-4] and boundary_tolerance in (0, 0.1]
        for truncation and terminal mass errors.

    Returns
    -------
    ContinuousFit
        Grid weights, stationary household values, consumption, asset drifts, probability mass,
        income margins, clearing and boundary diagnostics and optional transition results.
        State order runs from income to illiquid to liquid, with liquid fastest.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The asset grid, income generator, prices or transition settings are invalid.
    RuntimeError
        A sparse policy, probability flow or equilibrium solve fails numerically.

    Sources
    -------
    - Achdou, Han, Lasry, Lions and Moll (2017). Income and Wealth Distribution in
      Macroeconomics: A Continuous-Time Approach.
      https://doi.org/10.3386/w23732

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("continuous_spec.schema.json"))["examples"][0]
    >>> "stationary" in econ.continuous_economy(spec)
    True
    """
    ...

def counterfactual(spec: CounterfactualSpec) -> CounterfactualFit:
    """Project dated policy shifts onto causal responses or enforce a linear policy rule.

    Parameters
    ----------
    spec : CounterfactualSpec
        Supply integer decision and vintage (no later than decision), a permutation of
        consecutive forecast dates beginning at decision + 1, outcome and instrument labels,
        one physical unit per instrument and a flat baseline in the supplied date order with
        outcomes varying fastest. Provide one response row per dated outcome with instruments
        in columns. Alternatively supply source with one key (policy, household, identified or
        local) and its matching model or fit. Supply one implementation date per instrument or
        omit implementation to use decision + 1 for all instruments. Optional lower and upper
        bounds use instrument units. The default loss minimizes squared deviations from zero.
        Override the target and symmetric weights with a per-period discount in (0, 1] or
        supply rule equations and set exact to require zero implementation error. Use draws or
        bank for uncertainty, never both. Supply comparison to test spanning or interval to
        bound responses while holding shifts fixed. Use chronological revisions to track policy
        changes.

    Returns
    -------
    CounterfactualFit
        Optimal shifts, projected path, loss, rank, signed implementation errors, active bounds
        and optional posterior, model-bank, Wold and revision diagnostics in the input order.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The vintage postdates the decision, or the instrument axes, bounds or responses
        disagree.
    RuntimeError
        The projection or policy solve fails numerically.

    Sources
    -------
    - Wolf and McKay (2022). What Can Time-Series Regressions Tell Us About Policy
      Counterfactuals?.
      https://www.nber.org/papers/w30358
    - Barnichon and Mesters (2023). A Sufficient Statistics Approach for Macro Policy.
      https://doi.org/10.1257/aer.20220581
    - Caravello, McKay and Wolf (2024). Evaluating Monetary Policy Counterfactuals: When Do We
      Need Structural Models?.
      https://www.nber.org/papers/w32988

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("counterfactual_spec.schema.json"))["examples"][0]
    >>> econ.counterfactual(spec)["rank"]
    1
    """
    ...

def dsge_var(spec: DsgeVarSpec) -> DsgeVarFit:
    """Estimate a hierarchical DSGE-VAR and identify shocks by the structural impact rotation.

    Parameters
    ----------
    spec : DsgeVarSpec
        Supply a stationary model, ordered variables with one series per independent unit
        shock, complete equally spaced observations in steady-state deviations (one row per
        date), positive lags below the row count, optional intercept (default False) and
        horizons giving the last response period (zero is impact). For p lags the first p rows
        condition the likelihood. Each point in the nonempty prior supplies positive mass and
        optional parameters by label. A positive strength times the usable date count gives the
        prior sample size. Subtract the regressor count to obtain prior degrees of freedom,
        which must exceed the series count minus one. Posterior degrees must exceed the series
        count plus one. Omit strength for exact population restrictions.

    Returns
    -------
    DsgeVarFit
        Integrated log evidence, highest-mass zero-based index, conditional population moments,
        orthogonal rotations, posterior probabilities, coefficient and covariance means, root
        diagnostics and responses at conditional means. Averaged responses are flat by horizon,
        variable and shock.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The series, lags or prior degrees of freedom are inconsistent.
    RuntimeError
        A covariance, structural rotation or evidence calculation fails numerically.

    Sources
    -------
    - Del Negro and Schorfheide (2004). Priors from General Equilibrium Models for VARs.
      https://doi.org/10.1111/j.1468-2354.2004.00139.x

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("dsge_var_spec.schema.json"))["examples"][0]
    >>> econ.dsge_var(spec)["map_index"]
    1
    """
    ...

def dynamics(spec: DynamicsSpec) -> DynamicsFit:
    """Simulate a structural model and attribute history and uncertainty to named shocks.

    Parameters
    ----------
    spec : DynamicsSpec
        Supply policy with a unique solution and at least one named shock, a positive horizon
        including impact and optional innovations (one row per date, one column per shock in
        standard deviation units). Empty innovations give no history. Set initial to pre-sample
        levels in variable order or omit for equilibrium. Supply strictly increasing integer
        dates, one per row, or omit dates for zero-based time. Each row advances the model one
        period regardless of gaps in date labels.

    Returns
    -------
    DynamicsFit
        Steady-state levels, simulated levels by date and forecasts at leads one through
        horizon. Responses from impact and variance shares from one step are flat in horizon,
        variable, shock order. A share is None at zero variance. History separates initial
        deviations from shock contributions. Only stationary policies include unconditional
        covariance.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The horizon, dated shocks, starting levels or policy are inconsistent.
    RuntimeError
        Policy solution or propagation fails numerically.

    Sources
    -------
    - Sims (1980). Macroeconomics and Reality.
      https://doi.org/10.2307/1912017

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("dynamics_spec.schema.json"))["examples"][0]
    >>> "responses" in econ.dynamics(spec)
    True
    """
    ...

def estimate_model(spec: EstimationSpec) -> EstimationFit:
    """Estimate a stationary structural model and test local identification.

    Parameters
    ----------
    spec : EstimationSpec
        Supply model declarations, observables with weighted variable terms (negative shift for
        lags, positive for conditional expectations), and date-by-observable data with None for
        missing cells. Entire dates may be missing, but every column needs a finite
        observation. Offsets, trends, independent error standard deviations and demeaning
        default to zero or off. Optional shock_scales must cover all innovations, otherwise use
        unit shocks. List 1–32 distinct free parameters in output order under the model bounds.
        Omit parameters only for evaluation without sampling or tempering. Set method to
        evaluate (default), maximum_likelihood or posterior_mode. Posterior modes and optional
        sampling require proper labelled priors. Supply sampler with chain settings, positive
        step_size and a kernel of random_walk, hmc with 1 to 1024 leapfrog steps, or nuts with
        max_depth from 1 to 10. Bridge and Geweke evidence require movement in every chain and
        at least 20 retained draws. The bridge requires feasible prior support and convergence.
        Geweke also requires all prior draws feasible and a usable reference distribution.
        Optional tempering runs adaptive sequential Monte Carlo from the continuous prior.
        Supply at least two particles, positive max_stages, ess_fraction in (0, 1), positive
        proposal step_size, unsigned 32-bit seed and retain to select whether to include final
        draws.

    Returns
    -------
    EstimationFit
        Natural parameter values, likelihood, score, curvature, rank and policy derivatives,
        innovation diagnostics, smoothed levels and standardized shocks, initial and shock
        contributions, plus requested posterior, evidence and predictive diagnostics. The
        optional tempered result includes posterior means, log evidence, likelihood powers,
        effective sample sizes and move rates by stage.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The observation layout, model parameters, priors or sampler controls are inconsistent.
    RuntimeError
        The likelihood, policy derivatives or posterior calculation fails numerically.

    Sources
    -------
    - Kalman (1960). A New Approach to Linear Filtering and Prediction Problems.
      https://doi.org/10.1115/1.3662552
    - Rauch, Tung and Striebel (1965). Maximum likelihood estimates of linear dynamic systems.
      https://doi.org/10.2514/3.3166
    - Herbst and Schorfheide (2014). Sequential Monte Carlo Sampling for DSGE Models.
      https://doi.org/10.1002/jae.2397

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("estimation_spec.schema.json"))["examples"][0]
    >>> "log_likelihood" in econ.estimate_model(spec)
    True
    """
    ...

def hank(spec: HankSpec) -> HankFit:
    """Clear a sticky-price economy with heterogeneous households and a leveraged bank.

    Parameters
    ----------
    spec : HankSpec
        Supply a household with stationary income, a fixed asset grid and a net real rate
        supporting positive aggregate saving. Omit its market, search and path options. Set
        slope to a positive Phillips curve coefficient. The bank needs leverage above one, a
        positive spread, nonnegative sensitivity to leverage, positive loan duration and payout
        in [0, 1]. Each policy rule sets nonnegative inflation and output responses, smoothing
        in [0, 1) and an optional nominal rate floor. Supply a nonempty shocks path known at
        date zero. Each entry defaults to zero for omitted fields. Use decimal monetary and
        cost shocks, nonnegative purchases in goods, default as a principal write-off fraction
        in [0, 1] and finding and separation as probability changes for two-state income only.
        Omit counterfactual for a single rule. Set tolerance in (0, 1) and positive
        max_iterations, defaulting to 1e-9 and 40.

    Returns
    -------
    HankFit
        Stationary output, deposits, loans and bank equity, the equilibrium baseline and
        optional counterfactual paths of prices, spending, credit, net worth, household
        outcomes and market-clearing diagnostics.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The household, pricing slope, bank parameters or dated shocks are invalid.
    RuntimeError
        Stationary balances or market-clearing paths fail to converge.

    Sources
    -------
    - Kaplan, Moll and Violante (2018). Monetary Policy According to HANK.
      https://doi.org/10.1257/aer.20160042
    - Auclert, Bardóczy, Rognlie and Straub (2019). Using the Sequence-Space Jacobian to Solve
      and Estimate Heterogeneous-Agent Models.
      https://doi.org/10.3386/w26123

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("hank_spec.schema.json"))["examples"][0]
    >>> "steady_deposits" in econ.hank(spec)
    True
    """
    ...

def household(spec: HouseholdSpec) -> HouseholdFit:
    """Solve saving on an asset grid and propagate household income risk and employment across dates.

    Parameters
    ----------
    spec : HouseholdSpec
        Supply at least two strictly increasing asset nodes in goods whose endpoints are hard
        limits, positive income by state, a current-by-next probability matrix, beta in (0, 1),
        positive risk_aversion and a decimal net real rate above -1 within the clearing bracket
        if supplied. Optional initial mass by state and asset selects an invariant mixture.
        Supply market for bond or capital clearing and search for matching with unemployed then
        employed states. Set refinements from zero to twelve and horizon to the number of
        derivative dates. Both default to zero. Supply distinct inputs exactly when horizon is
        positive. Choose from rate, transfer, wage, finding, separation and productivity as
        appropriate for the market. The derivative step is at least 1e-9 in level units
        (default 1e-5). Optional shocks are additive level changes announced together before
        date zero. With a nonempty path, set curvature_step to at least 1e-6 to request
        second-order responses along it.

    Returns
    -------
    HouseholdFit
        Stationary policies and probability mass by income and asset, aggregate assets and
        consumption, equilibrium and numerical diagnostics, optional employment outcomes,
        Jacobians by output and input dates, and dated aggregates.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Asset bounds, income transitions or market settings are inconsistent.
    RuntimeError
        A household policy, distribution or clearing calculation fails numerically.

    Sources
    -------
    - Carroll (2005). The Method of Endogenous Gridpoints for Solving Dynamic Stochastic
      Optimization Problems.
      https://doi.org/10.3386/t0309
    - Auclert, Bardóczy, Rognlie and Straub (2019). Using the Sequence-Space Jacobian to Solve
      and Estimate Heterogeneous-Agent Models.
      https://doi.org/10.3386/w26123

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("household_spec.schema.json"))["examples"][0]
    >>> "assets" in econ.household(spec)
    True
    """
    ...

def household_choices(spec: HouseholdChoiceSpec) -> HouseholdChoiceFit:
    """Solve for liquid saving, discrete portfolio changes and labor participation.

    Parameters
    ----------
    spec : HouseholdChoiceSpec
        Supply at least two increasing liquid nodes in grid, increasing nonnegative illiquid
        holdings, positive work income by state and a row-stochastic income transition matrix.
        Set beta in (0, 1), risk_aversion above zero, decimal rate and illiquid_rate above -1
        and nonnegative adjustment_cost in goods. Optional participation adds a nonworking
        alternative. A positive taste_scale smooths choices. Zero (default) selects the first
        maximizer. Supply initial unit mass by state, illiquid then liquid holding for multiple
        stationary distributions.

    Returns
    -------
    HouseholdChoiceFit
        Values and stationary mass in income, illiquid, liquid order, with liquid fastest.
        Within each state, feasible alternatives follow increasing holdings with work before
        nonwork. Includes conditional policies, choice probabilities, mean asset holdings and
        consumption, employment and adjustment fractions, and numerical diagnostics.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Asset grids, probabilities, costs or preference settings are invalid.
    RuntimeError
        The choice policy or stationary mass cannot be resolved numerically.

    Sources
    -------
    - Iskhakov, Jørgensen, Rust and Schjerning (2017). The endogenous grid method for
      discrete-continuous dynamic choice models with (or without) taste shocks.
      https://doi.org/10.3982/QE643

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("household_choice_spec.schema.json"))["examples"][0]
    >>> "illiquid_assets" in econ.household_choices(spec)
    True
    """
    ...

def information(spec: InformationSpec) -> InformationFit:
    """Solve Gaussian attention, dispersed and sticky expectations, or forecast-revision regressions.

    Parameters
    ----------
    spec : InformationSpec
        Choose method gaussian, dynamic, strategic, household, sticky, dispersed, estimate or
        revisions. For gaussian, use square nested prior and loss matrices in state order. Set
        budget to full for exact revelation or supply a single bits or price field for
        nonnegative capacity per period or cost per nat. Omit transition for one decision. For
        dynamic, supply chronological regimes with a persistent last regime. Strategic blocks
        share a budget and household types have individual budgets. For sticky and dispersed,
        horizon counts the impact period and observations, if present, must be complete. For
        estimate, supply solved systems with identical observable order and units and
        chronological observations with None for missing cells. For revisions, pair realized,
        current and previous by target date with a nonnegative HAC lag.

    Returns
    -------
    InformationFit
        The selected method and its solution. Gaussian results include posterior covariance,
        consensus gain, marginal price and individual state system. Exact revelation has no
        finite bit count. Moving-average results report equilibrium residuals and a separate
        truncation flag. Estimation returns log likelihoods in input order and the first
        maximizing index, starting at zero.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The budget, covariance matrices or dated observations are inconsistent.
    RuntimeError
        A covariance, equilibrium or regression calculation fails numerically.

    Sources
    -------
    - Maćkowiak, Matějka and Wiederholt (2023). Rational Inattention: A Review.
      https://doi.org/10.1257/jel.20211524

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("information_spec.schema.json"))["examples"][0]
    >>> econ.information(spec)["method"]
    'gaussian'
    """
    ...

def match_model(spec: MatchSpec) -> MatchFit:
    """Estimate structural parameters by weighted impulse, autocovariance and simulated moment matching.

    Parameters
    ----------
    spec : MatchSpec
        Supply a stationary model, one to 32 unique parameter labels with initial values and
        optional open bounds in the model, at least one target per free parameter in total and
        a symmetric positive definite weight matrix in target order. Each target has a kind,
        variable and empirical value. Use impulse with a shock label, horizon starting at zero
        and strictly positive scale in innovation standard deviations. Use autocovariance or
        simulated_covariance with other and nonnegative lag. Use simulated_moment with integer
        power one to four. For simulated targets supply common unit innovations in date by
        shock order. Omit draws otherwise. Discard burn initial rows (default zero), retaining
        at least one row and two overlapping rows per simulated covariance. Targets must be
        complete and identify all free parameters locally.

    Returns
    -------
    MatchFit
        Parameter estimates, fitted moments, fitted minus empirical residuals, weighted loss,
        target sensitivities, weighted singular values, numerical rank and iteration count.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The targets, parameter names, weight matrix or simulation draws are invalid.
    RuntimeError
        The optimization or sensitivity calculation fails numerically.

    Sources
    -------
    - Christiano, Eichenbaum and Evans (2005). Nominal Rigidities and the Dynamic Effects of a
      Shock to Monetary Policy.
      https://doi.org/10.1086/426038

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("match_spec.schema.json"))["examples"][0]
    >>> econ.match_model(spec)["rank"]
    1
    """
    ...

def particle_filter(spec: ParticleSpec) -> ParticleFit:
    """Estimate a structural policy's bootstrap log likelihood and filter its observed level.

    Parameters
    ----------
    spec : ParticleSpec
        Provide one calibrated policy with unit prior mass. Choose order 1–3, a positive shock
        scale, one initial deviation per variable in declaration order, a named observable,
        consecutive observations in levels (None advances the state without a measurement
        update) and positive measurement_std in level units. At least one observation must be
        present. Supply at least two particles, resample_fraction in (0, 1] and an unsigned
        32-bit PCG64 seed. Set replicates to one, max_particles equal to particles,
        delayed_acceptance to False and temperatures to [1.0]. The resampling fraction sets the
        effective sample size threshold relative to particle count.

    Returns
    -------
    ParticleFit
        Log evidence, posterior probabilities in model order, prior overlap, an effective
        sample size warning and per-stage predicted and filtered levels, state and parameter
        effective sample sizes, counts and acceptance diagnostics.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The observable, particle counts or single-model settings are invalid.
    RuntimeError
        The likelihood weights or filtered levels cannot be represented.

    Sources
    -------
    - Gordon, Salmond and Smith (1993). Novel approach to nonlinear/non-Gaussian Bayesian state
      estimation.
      https://doi.org/10.1049/ip-f-2.1993.0015

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("particle_spec.schema.json"))["examples"][0]
    >>> "posterior" in econ.particle_filter(spec)
    True
    """
    ...

def perturbation(spec: PerturbationSpec) -> PerturbationFit:
    """Compute pruned responses using a second- or third-order stochastic policy.

    Parameters
    ----------
    spec : PerturbationSpec
        Supply a policy with a checked model, order 2 or 3, nonnegative innovation standard
        deviation scale (default one), optional initial lag deviations (default zero), impulse
        in standard deviations by shock, positive horizon including impact, a positive count of
        paired paths and unsigned 32-bit seed. Supply paths × horizon × shock_count standard
        innovations in flat path, date, shock order or omit innovations for independent normal
        draws from the seed.

    Returns
    -------
    PerturbationFit
        Ordinary monomial coefficients on lag deviations and scaled shocks, variance
        corrections, stationary mean levels and covariance through the requested order when
        defined, first baseline path by order, simulated levels and average paired response in
        date by variable order.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The perturbation order, policy, shock axes or simulation settings are invalid.
    RuntimeError
        A coefficient system or a simulated path cannot be resolved numerically.

    Sources
    -------
    - Schmitt-Grohé and Uribe (2001 draft). Solving Dynamic General Equilibrium Models Using a
      Second-Order Approximation to the Policy Function.
      https://faculty.wcas.northwestern.edu/lchrist/papers/perturbation.pdf

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("perturbation_spec.schema.json"))["examples"][0]
    >>> "mean" in econ.perturbation(spec)
    True
    """
    ...

def realize(spec: RealizationSpec) -> RealizationFit:
    """Recover a balanced Ho–Kalman system from impulses or household Jacobians.

    Parameters
    ----------
    spec : RealizationSpec
        Set source to a dictionary with one key. For responses, supply unique inputs and
        outputs and a list of responses with one flat row-major output-by-input block per date
        starting at impact. For household, supply jacobians to use the date-zero news columns
        for consumption and assets. Set positive block_rows and block_columns and provide at
        least block_rows + block_columns + 1 response dates. Set relative singular-value
        tolerance in (0, 1) and optionally a positive order no larger than numerical rank. Omit
        order to retain all numerical modes. Optional inference takes flat date-major
        deviations y with finite placeholders for missing values, aligned observed flags,
        nonnegative shock_variances and measurement_variances by label in squared input and
        output units, and a nonnegative forecast horizon. Set stationary to True for a stable
        prior or False for a known zero initial state.

    Returns
    -------
    RealizationFit
        Input and output labels, retained order, rank, singular values, row-major transition,
        impact, observation and direct matrices, reconstructed responses, maximum absolute
        error and optional Gaussian likelihood, states and forecasts.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Response labels, dimensions, requested order or inference settings are invalid.
    RuntimeError
        A decomposition or filtering step fails numerically.

    Sources
    -------
    - Ho and Kalman (1966). Effective construction of linear state-variable models from
      input/output functions.
      https://doi.org/10.1524/auto.1966.14.112.545

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("realization_spec.schema.json"))["examples"][0]
    >>> econ.realize(spec)["order"]
    1
    """
    ...

def recoverability(spec: ShockRecoverySpec) -> RecoveryFit:
    """Measure shock recovery and impulse response distortion from finite VAR lags.

    Parameters
    ----------
    spec : ShockRecoverySpec
        Supply a stationary policy, unique observable names drawn from its variables, positive
        horizon starting on impact and positive lags for the population VAR. Use levels by
        default or set differences to True for first differences. Optional measurement_variance
        adds independent noise after differencing, one nonnegative variance in squared
        measurement units per observable. Omit for noiseless observations. Set positive
        subset_size to rank all subsets of that size (at most 2,048 subsets). An empty
        observation set diagnoses complete loss.

    Returns
    -------
    RecoveryFit
        Reduced ABCD representation, transmission-zero moduli where identified, innovation
        covariance, shock information shares by lead and ranked subsets. Includes VAR and
        recursive responses for full-rank projections and flags unresolved or lost recovery.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The policy is unstable or observable names, variances or lag orders are invalid.
    RuntimeError
        The covariance or projection cannot be resolved numerically.

    Sources
    -------
    - Fernández-Villaverde, Rubio-Ramírez, Sargent and Watson (2007). ABCs (and Ds) of
      Understanding VARs.
      https://doi.org/10.1257/aer.97.3.1021

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("recovery_spec.schema.json"))["examples"][0]
    >>> econ.recoverability(spec)["recoverable"]
    True
    """
    ...

def recursive_utility(spec: UtilitySpec) -> UtilityFit:
    """Price real and nominal bonds in an Epstein–Zin endowment economy.

    Parameters
    ----------
    spec : UtilitySpec
        Set discount in (0,1), positive risk_aversion and elasticity, mean_growth and inflation
        as per-period log changes in consumption and prices, nonnegative growth_volatility,
        news_volatility and inflation_volatility, and growth persistence strictly between -1
        and 1. Choose odd growth_points of at least three or exactly one without news. Optional
        volatility specifies index persistence in (-1,1), positive innovation and odd points of
        at least three, scaling growth risks by exp(tanh(index)). Inflation loads on
        predictable growth via inflation_loading and on growth and news shocks via
        inflation_growth and inflation_news. Supply finite leverage as the exponent on gross
        consumption growth, positive periods as maximum maturity and annualization as periods
        per year, quadrature order 5, 7, 10, 15 or 20, positive tolerance and max_iterations.

    Returns
    -------
    UtilityFit
        Deterministic and risky utility per unit consumption, continuation values and certainty
        equivalents in growth-fastest order, quadrature kernels, conditional one-period
        moments, real and nominal prices, annual continuous decimal yields and term premia for
        maturities one to periods, and recursion diagnostics. Sharpe ratio is None for constant
        equity returns.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The preference, growth, inflation, quadrature or maturity inputs are invalid.
    RuntimeError
        The recursive solution or a price cannot be resolved numerically.

    Sources
    -------
    - Epstein and Zin (1989). Substitution, Risk Aversion, and the Temporal Behavior of
      Consumption and Asset Returns: A Theoretical Framework.
      https://people.bu.edu/lepstein/files-research/EZ1989.pdf
    - Backus, Routledge and Zin (2009 draft). The cyclical component of US asset returns.
      https://pages.stern.nyu.edu/~dbackus/GE_asset_pricing/Zin_lausanne/BRZ_returns_latest.pdf

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("utility_spec.schema.json"))["examples"][0]
    >>> "deterministic_value" in econ.recursive_utility(spec)
    True
    """
    ...

def smc_squared(spec: ParticleSpec) -> ParticleFit:
    """Update a finite prior over structural policies by nested sequential Monte Carlo.

    Parameters
    ----------
    spec : ParticleSpec
        Provide calibrated policies with positive prior masses summing to one and matching
        variable and shock axes. Choose order 1–3, a positive shock scale, one initial
        deviation per variable in declaration order, a named observable, consecutive
        observations in levels (None advances the state without a measurement update) and
        positive measurement_std for Gaussian noise in level units. At least one observation
        must be present. Supply at least two particles, resample_fraction in (0, 1], an
        unsigned 32-bit PCG64 seed, positive replicates per model and temperatures [1.0]. Set
        max_particles to particles or more. A higher maximum enables adaptive particle doubling
        and likelihood-ratio exchange. Set delayed_acceptance to True to screen proposals using
        the zero-shock path. The resampling fraction sets the effective sample size threshold
        relative to particle count.

    Returns
    -------
    ParticleFit
        Log evidence, posterior probabilities in model order, prior overlap, an effective
        sample size warning and per-stage predicted and filtered levels, state and parameter
        effective sample sizes, counts and acceptance diagnostics. Reported state ESS follows
        any exchange. Reliability also depends on pre-exchange ESS. The last stage skips outer
        resampling and mutation.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The calibrations, chronological filter settings or adaptive particle counts are
        invalid.
    RuntimeError
        An inner filter or outer update fails numerically.

    Sources
    -------
    - Chopin, Jacob and Papaspiliopoulos (2013). SMC²: an efficient algorithm for sequential
      analysis of state space models.
      https://doi.org/10.1111/j.1467-9868.2012.01046.x

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("particle_spec.schema.json"))["examples"][0]
    >>> "posterior" in econ.smc_squared(spec)
    True
    """
    ...

def solve_policy(spec: PolicySpec) -> PolicyFit:
    """Solve the linear rational expectations system at a checked equilibrium.

    Parameters
    ----------
    spec : PolicySpec
        Supply a dated model with white innovations. Choose klein (default), sims or
        blanchard_kahn as method and optionally supply state_order with each variable having a
        nonzero lag derivative exactly once (default declaration order). Set reduce to False to
        keep inactive lag columns. The boundary field sets a sensitivity band around unit
        modulus (default 1e-8 in (0,1)) and tolerance bounds normalized residuals (default 1e-9
        in (0,1e-4]).

    Returns
    -------
    PolicyFit
        Levels in declaration order, root and rank diagnostics and equilibrium status. A
        successful call may return diagnostics alone. Only unique graphs supply row-major
        transition and anticipation matrices in model variable order and an impact matrix with
        shocks in columns. Marginal policies lack stationary moments.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The model, state order or residual tolerances are invalid.
    RuntimeError
        The equilibrium or the numerical decomposition fails.

    Sources
    -------
    - Blanchard and Kahn (1980). The Solution of Linear Difference Models under Rational
      Expectations.
      https://doi.org/10.2307/1912186
    - Klein (2000). Using the generalized Schur form to solve a multivariate linear rational
      expectations model.
      https://www.sciencedirect.com/science/article/abs/pii/S0165188999000457
    - Sims (2002). Solving Linear Rational Expectations Models.
      https://doi.org/10.1023/A:1020517101123

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("policy_spec.schema.json"))["examples"][0]
    >>> econ.solve_policy(spec)["stationary"]
    True
    """
    ...

def sovereign_default(spec: DefaultSpec) -> DefaultFit:
    """Solve for sovereign borrowing, default and lending prices with stochastic reentry.

    Parameters
    ----------
    spec : DefaultSpec
        Supply strictly increasing positive income levels, a square row-stochastic transition
        matrix, positive default_output no greater than income and a strictly increasing
        nonnegative face-value debt grid starting at zero. Set discount and reentry in (0,1)
        and (0,1] respectively, positive CRRA risk_aversion, nonnegative per-period decimal
        rate, maturity in (0,1], nonnegative coupon on unmatured claims, recovery in [0,1] on
        scheduled service and nonnegative lender_risk on log income. Choose method discrete,
        interpolated, a chatterjee_eyigungor dictionary with a positive uniform shock
        half-width (width), or a taste_shocks dictionary with positive debt_scale and
        default_scale. Set price damping in (0,1], positive absolute tolerance and
        max_iterations. Optional simulation uses zero-based initial_income and initial_debt
        indices and seed from zero through 2^53 - 1. After discarding burn_in observations,
        periods must cover the default date plus before and after counts.

    Returns
    -------
    DefaultFit
        Income rows and debt columns. Values and default probabilities use inherited debt,
        while prices and issuance revenue use promised next debt. Conditional mean next debt is
        None without repayment and per-period decimal yield spreads are None at zero prices.
        Includes convergence diagnostics and optional simulated event averages.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The grids, probabilities, preferences or debt terms are invalid.
    RuntimeError
        The joint price and decision procedure fails numerically.

    Sources
    -------
    - Arellano (2008). Default Risk and Income Fluctuations in Emerging Economies.
      https://doi.org/10.1257/aer.98.3.690
    - Chatterjee and Eyigungor (2012). Maturity, Indebtedness, and Default Risk.
      https://doi.org/10.1257/aer.102.6.2674

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("default_spec.schema.json"))["examples"][0]
    >>> "prices" in econ.sovereign_default(spec)
    True
    """
    ...

def steady_state(spec: StructuralModelSpec) -> SteadyStateFit:
    """Verify or solve a dated structural model and differentiate each residual at equilibrium.

    Parameters
    ----------
    spec : StructuralModelSpec
        Declare variables with unique names, finite initial levels, optional strict lower and
        upper bounds and positive scale (default one). Optional shocks name innovations and
        parameters give fixed values with the same bound convention. Supply one scalar residual
        per unknown across equations, dependency-ordered blocks and agents. Each residual is
        postfix, with operands constant, parameter, lag, current, lead or shock followed by
        add, sub, mul, div, neg, log, exp or a constant pow. Optional grids supply point and
        integrate. Use expect with public for known shocks or with a named information set for
        hidden shocks. Agent objectives net of information costs generate discounted conditions
        and may include additional laws. Choose newton (default) or trust_region for the
        solver. Use analytic to verify supplied levels without updating them. Positive scaled
        residual tolerance and max_iterations default to 1e-10 and 100. Missing data are
        rejected.

    Returns
    -------
    SteadyStateFit
        Equilibrium levels, labelled residuals, source references, sparsity, iteration and
        storage diagnostics. Raw lag, current, lead and static Jacobians are flat row-major
        square matrices. Innovation derivatives have one column per shock.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        A label or dependency is invalid, an equation is missing or an initial level violates a
        bound.
    RuntimeError
        The equilibrium or its derivatives cannot be resolved numerically.

    Sources
    -------
    - Schmitt-Grohé and Uribe (2004). Solving dynamic general equilibrium models using a
      second-order approximation to the policy function.
      https://doi.org/10.1016/S0165-1889(03)00043-5

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("model_spec.schema.json"))["examples"][0]
    >>> econ.steady_state(spec)["levels"]
    [0.0]
    """
    ...

def tempered_smc(spec: ParticleSpec) -> ParticleFit:
    """Temper likelihood estimates over structural model calibrations and filter draws.

    Parameters
    ----------
    spec : ParticleSpec
        Provide calibrated policies with positive prior masses summing to one and matching
        variable and shock axes. Choose order 1–3, a positive shock scale, one initial
        deviation per variable in declaration order, a named observable, consecutive
        observations in levels (None advances the state without a measurement update) and
        positive measurement_std for Gaussian noise in level units. At least one observation
        must be present. Supply at least two particles, resample_fraction in (0, 1], an
        unsigned 32-bit PCG64 seed, positive replicates per model and strictly increasing
        positive temperatures ending at one. Set max_particles equal to particles and
        delayed_acceptance to True to screen proposals using the zero-shock path or False to
        skip screening. The resampling fraction sets the effective sample size threshold
        relative to particle count.

    Returns
    -------
    ParticleFit
        Log evidence, posterior probabilities in model order, prior overlap, an effective
        sample size warning and per-stage predicted and filtered levels, state and parameter
        effective sample sizes, counts and acceptance diagnostics. Each stage applies a new
        power to the full sample. The final stage leaves the updated outer weights in place
        without resampling or mutation.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The models, fixed particle counts or temperature schedule are invalid.
    RuntimeError
        The likelihood or reweighting step fails numerically.

    Sources
    -------
    - Herbst and Schorfheide (2014). Sequential Monte Carlo Sampling for DSGE Models.
      https://doi.org/10.1002/jae.2397

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("particle_spec.schema.json"))["examples"][0]
    >>> "posterior" in econ.tempered_smc(spec)
    True
    """
    ...

def transition_path(spec: TransitionSpec) -> TransitionFit:
    """Solve a structural transition with announced shocks, surprises and optional bounds.

    Parameters
    ----------
    spec : TransitionSpec
        Supply a checked model, positive horizon and method perfect_foresight, occ_bin or
        complementarity. Each optional shock names a shock, a signed innovation value, a
        zero-based impact date inside the path and an announced date no later than impact. Each
        bound pairs one variable with an equation and a lower or upper level. Residuals must be
        nonnegative at floors and nonpositive at ceilings. Use perfect_foresight without bounds
        and complementarity for nonlinear paths with bounds. Initial lag and fixed terminal
        lead use variable order and default to steady state, except that OccBin defaults to a
        stable slack policy at the terminal lead. OccBin requires a strictly slack steady state
        and return_to_slack from one through horizon (default one). Supply guess as starting
        levels by date only for nonlinear methods. Set tolerance in (0, 1) and positive
        max_iterations per announcement, defaulting to 1e-8 and 100.

    Returns
    -------
    TransitionFit
        Levels, expected leads and raw and multiplier-adjusted residuals by date, active dates
        by bound, lower and upper multipliers by date and bound, iteration counts,
        complementarity and terminal errors.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The model, horizon, announcement dates or bounds are inconsistent.
    RuntimeError
        The transition solver cannot produce a numerically valid path.

    Sources
    -------
    - Guerrieri and Iacoviello (2014). OccBin: A Toolkit for Solving Dynamic Models With
      Occasionally Binding Constraints Easily.
      https://www.federalreserve.gov/econres/feds/occbin-a-toolkit-for-solving-dynamic-models-with-occasionally-binding-constraints-easily.htm

    docs/REFERENCES.md#structural-macroeconomics-and-policy

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("transition_spec.schema.json"))["examples"][0]
    >>> econ.transition_path(spec)["active_dates"]
    [[0]]
    """
    ...
