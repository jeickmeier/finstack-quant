"""Estimate latent dynamics and conditional forecasts from published observations.

>>> from finstack_quant import econ
>>> import json
>>> spec = json.loads(econ.schema.get("vintage_bridge_spec.schema.json"))["examples"][0]
>>> econ.vintage_bridge(spec)["month"]
17
"""

from __future__ import annotations
from finstack_quant._wire.econ import (
    ArfimaFit,
    ArfimaSpec,
    BayesianVarFit,
    BayesianVarSpec,
    BekkFit,
    BekkSpec,
    ComponentsFit,
    ComponentsSpec,
    ConditionalVarianceFit,
    ConditionalVarianceSpec,
    FactorSystemFit,
    FactorSystemSpec,
    FactorVarFit,
    FactorVarSpec,
    GarchMidasFit,
    GarchMidasSpec,
    GeneralizedFactorsFit,
    GeneralizedFactorsSpec,
    GroupedNewsFit,
    GroupedNewsSpec,
    LinearStateFit,
    LinearStateSpec,
    MemoryTestFit,
    MemoryTestSpec,
    MixedVarFit,
    MixedVarSpec,
    QuantileFactorsFit,
    QuantileFactorsSpec,
    RiccatiFit,
    RiccatiSpec,
    SarimaFit,
    SarimaSpec,
    SeasonalComponents,
    SeasonalFit,
    SeasonalReconstructionSpec,
    SeasonalSpec,
    SimulationSmootherFit,
    SimulationSmootherSpec,
    SmoothTransitionFit,
    SmoothTransitionSpec,
    StaticFactorFit,
    StaticFactorSpec,
    StochasticVolatilityFit,
    StochasticVolatilitySpec,
    SwitchingFit,
    SwitchingSpec,
    ThresholdTestFit,
    ThresholdTestSpec,
    TvpVarFit,
    TvpVarSpec,
    VintageBridgeFit,
    VintageBridgeSpec,
)

def arfima(spec: ArfimaSpec) -> ArfimaFit:
    """Fit a stationary fractional ARIMA and forecast in level units.

    Parameters
    ----------
    spec : ArfimaSpec
        Supply finite regularly spaced levels y, optional consecutive integer periods, ordinary orders p and
        q, mean to estimate a stationary mean, positive horizon and positive truncation covering q and, for
        durbin_levinson, p. Use method conditional for zero-history fractional differencing or
        durbin_levinson for stationary prediction with a truncated ARMA impulse response. Set d in (-0.5,
        0.5) or null to estimate it. Optional fixed requires d and supplies stable ar, invertible
        positive-sign ma, stationary mean (zero if disabled) and positive innovation variance. Fixed d zero
        selects ordinary ARMA.

    Returns
    -------
    ArfimaFit
        AR and MA coefficients by increasing lag, fractional order, mean, innovation variance, Gaussian
        likelihood and criteria, sample innovations and fitted levels from start, and forecasts and error
        variances from horizon one.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("arfima_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.arfima(spec)
    True
    """
    ...

def bayesian_var(spec: BayesianVarSpec) -> BayesianVarFit:
    """Sample a Bayesian VAR, predict future paths and optionally identify and decompose each draw.

    Parameters
    ----------
    spec : BayesianVarSpec
        Supply x as complete finite chronological rows flattened in model.names order. Set model.lags and
        model.horizon positive, and model.intercept to include a constant. Prior is diffuse,
        normal_inverse_wishart (equation-major mean with any intercept first, row-major term_covariance and
        scale, df above series count plus one), or minnesota (first own_lag means and positive innovation SD
        scales by series, positive tightness, nonnegative SD decay, optional positive sum_of_coefficients and
        co_persistence dummy scales, optional positive cross multiplier for independent Gibbs). Use optional
        calibration grid of positive tightnesses or mode with positive log_sd for conjugate Minnesota. Set
        sampler direct or gibbs, unsigned 32-bit seed, draws at least two per chain, positive chains and thin
        (both default one), nonnegative burn_in (default zero), optional retain_draws and stable_only flags
        (default false). Optional identification uses the structural shock methods and zero-based innovation
        dates.

    Returns
    -------
    BayesianVarFit
        Posterior moments when conjugate, calibration results, chain settings, stability counts and pointwise
        median and tenth and ninetieth percentiles for parameters, predictive paths and requested structural
        responses, variance shares and historical contributions. Arrays use equation-major coefficients,
        row-major covariance, horizon then series for forecasts and time then response then shock for
        decompositions. Invalid or singular inputs, failed identification, excessive work or fewer than two
        accepted draws fail.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("bayesian_var_spec.schema.json"))["examples"][0]
    >>> "nobs" in econ.bayesian_var(spec)
    True
    """
    ...

def bekk(spec: BekkSpec) -> BekkFit:
    """Filter or estimate scalar or diagonal BEKK conditional covariance for dated innovations.

    Parameters
    ----------
    spec : BekkSpec
        Supply distinct names, consecutive integer periods, period-by-series zero-mean decimal innovations,
        model scalar or diagonal and positive forecast horizon. Use at most five series. Optional initial is
        a symmetric positive definite covariance in squared return units, defaulting to the uncentered sample
        second moment. Supply parameters for filtering, or omit to estimate by Gaussian likelihood. Factor is
        a square lower triangle with positive diagonal. Shock and lag have one loading each for scalar or one
        per series for diagonal. Squared shock plus squared lag must be below one per series.

    Returns
    -------
    BekkFit
        Dated conditional covariance and correlation matrices, Cholesky-standardized innovations, initial
        variance matrix, fitted parameters, maximum persistence, Gaussian log likelihood, iterations and
        forecast covariances. Matrix axes follow name order and covariance uses squared decimal returns per
        period.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("bekk_spec.schema.json"))["examples"][0]
    >>> "periods" in econ.bekk(spec)
    True
    """
    ...

def components(spec: ComponentsSpec) -> ComponentsFit:
    """Fit local levels, local linear trends, drifting regressions or custom linear systems by Gaussian prediction-error likelihood.

    Parameters
    ----------
    spec : ComponentsSpec
        Choose model.kind level, trend or drifting and supply data with a chronological scalar y (null skips
        updating), initial_mean, row-major initial_covariance, measurement_variance and one process_variance
        per state. Variances are per period in squared units. Initialization defaults to explicit and horizon
        to zero. Drifting needs state names and one finite x row per observed, missing and future period,
        with an explicit constant column for an intercept. For custom models supply kind custom, state names
        and a linear state spec. The default fits measurement variance and positive process variances of
        built-in models, holding zero process variances fixed. Custom models require one to 32 named
        parameters. Each has a finite start, optional lower and upper bounds strictly enclosing it, and
        targets with matrix, zero-based flat row-major index, scale (default one) and offset (default zero).
        Each target receives offset plus scale times its parameter. Covariance targets also set the symmetric
        entry. Explicit parameters fix all untargeted entries.

    Returns
    -------
    ComponentsFit
        State names, estimates and scores in parameter order, fitted state specification, Gaussian
        likelihood, iteration and evaluation diagnostics, and conditional state and forecast paths.
        Likelihood omits missing cells and honors the requested initialization. Inference conditions on the
        fitted parameters.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("components_spec.schema.json"))["examples"][0]
    >>> "state_names" in econ.components(spec)
    True
    """
    ...

def conditional_variance(spec: ConditionalVarianceSpec) -> ConditionalVarianceFit:
    """Filter or estimate univariate conditional variance models and diagnose standardized shocks.

    Parameters
    ----------
    spec : ConditionalVarianceSpec
        Supply finite y in return units and optionally aligned increasing integer periods (default zero-based
        consecutive rows), a mean in return units, positive initial_variance and omega in variance units (log
        variance for exponential families, volatility to power delta for APARCH). Set model.kind to arch,
        garch, gjr, egarch or aparch with lag-ordered alpha and, except ARCH, beta arrays. GJR, EGARCH and
        APARCH require gamma aligned to alpha. APARCH also requires positive delta. Alternatively use igarch
        with scalar alpha (beta is one minus alpha), component with scalar alpha, beta, rho, phi and positive
        initial_component, figarch with phi, beta, d and positive truncation, or fiegarch with alpha, gamma,
        beta, d and positive truncation. Set distribution.kind to normal, student_t with nu above two, or
        generalized_error with positive shape. Omit estimation for filtering or supply estimation with
        booleans estimate_mean and estimate_shape to fit the dynamics and optionally location and
        non-Gaussian shape. Provide positive horizon and news as replacement final residuals. Nonlinear
        forecasts use optional integer seed and paths (defaults 0 and 4096). Invalid persistence, missing
        moments, nonpositive states and failed optimization raise errors.

    Returns
    -------
    ConditionalVarianceFit
        Dated in-sample variances, standardized residuals, fitted parameters, persistence or fractional
        integration index, conditional likelihood, variance forecasts by horizon and next-step news impact in
        squared return units. Divergent exponential forecasts are null. Hessian and robust standard errors,
        score stability statistics and joint sign bias are reported when identifiable, with warnings for
        unavailable diagnostics.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("conditional_variance_spec.schema.json"))["examples"][0]
    >>> "variance" in econ.conditional_variance(spec)
    True
    """
    ...

def factor_system(spec: FactorSystemSpec) -> FactorSystemFit:
    """Fit restricted monthly factors to a dated release archive and project identified shocks into measured series.

    Parameters
    ----------
    spec : FactorSystemSpec
        Supply model with ordered series, dated releases, inclusive first_month and last_month, cutoff as
        epoch days, factor count and EM limits. Quarterly reports occur in months congruent to two modulo
        three. Select method two_step or em, a series-by-factor allowed loading mask, one autoregressive flag
        per series, horizon in months and fractional interval level. Set transition_lags to a positive
        integer for a full monthly factor VAR with correlated innovations. Omit for independent AR(1)
        factors. An optional orthogonal rotation postmultiplies the lower innovation Cholesky factor.

    Returns
    -------
    FactorSystemFit
        Training means and scales, selected release identifiers, filtered and smoothed factors, original-unit
        loadings, conditional cell estimates, innovation variances, factor transition coefficients by lag,
        response and predictor, innovation covariance, companion stability, latent forecasts with covariance,
        observation forecasts and intervals, latent and measured responses from impact. White errors enter at
        observation frequency and autoregressive errors aggregate from monthly states.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("factor_system_spec.schema.json"))["examples"][0]
    >>> "means" in econ.factor_system(spec)
    True
    """
    ...

def factor_var(spec: FactorVarSpec) -> FactorVarFit:
    """Estimate factor-augmented vector autoregressions and map responses to panel series.

    Parameters
    ----------
    spec : FactorVarSpec
        Set panel to finite, complete, equally spaced chronological values by date and series with unique
        names and positive rank below both dimensions. Provide observed_names and aligned observed policy or
        macro rows, positive lags and positive horizon in periods. Use method two_step for PCA after
        projecting out observables, {gibbs: {burn, draws, seed, tightness}} with nonnegative burn, at least
        two draws, u32 seed and positive Minnesota scale, {quantile: {quantiles, iterations, tolerance}} for
        alternating quantile factors or {variational: {quantiles, iterations, tolerance, scale}} for
        asymmetric Laplace mean-field estimation with positive fixed scale. Quantiles must increase within
        (0,1), iterations must be positive and tolerance in (0,1). Gibbs anchors the first rank panel series.
        Supply comparable units.

    Returns
    -------
    FactorVarFit
        System order, estimates and paths by probability or a single Gaussian path. Forecasts start at step
        one, responses at impact by horizon, response and shock. Latent factors precede observables in
        recursive shock order. Separate panel projections retain original units. Gibbs reports posterior
        means and draws. Quantile models report raw scenario crossings before any rearrangement.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("factor_var_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.factor_var(spec)
    True
    """
    ...

def garch_midas(spec: GarchMidasSpec) -> GarchMidasFit:
    """Decompose dated innovation variance into short GARCH and slow MIDAS components.

    Parameters
    ----------
    spec : GarchMidasSpec
        Supply strictly increasing integer periods, aligned zero-mean decimal returns, lags from 2 to 120,
        positive initial_short and a later forecast_period. Macro driver releases give consecutive slow
        period codes, available dates and values. Use only publications strictly before each target. Rolling
        uses window consecutive returns per daily realized sum. Fixed uses one increasing block code per date
        and treats the last block as complete at forecast. Optional closes with an initial price replace the
        realized proxy by close-to-close log returns. Supply parameters for filtering (log variance
        intercept, loading per driver unit, shape at least one, nonnegative alpha and beta summing below
        one), or omit to estimate by Gaussian likelihood.

    Returns
    -------
    GarchMidasFit
        Periods with full driver history, lag values and publication dates newest first, normalized beta
        weights, long-run variance in squared return units, dimensionless short multipliers, conditional
        variances and standardized residuals, one-step forecast, parameters, log likelihood and iteration
        count. No annualization.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("garch_midas_spec.schema.json"))["examples"][0]
    >>> "periods" in econ.garch_midas(spec)
    True
    """
    ...

def generalized_factors(spec: GeneralizedFactorsSpec) -> GeneralizedFactorsFit:
    """Recover generalized dynamic factors and ragged-panel nowcasts with Bartlett spectra.

    Parameters
    ----------
    spec : GeneralizedFactorsSpec
        Supply values as oldest-first rows of finite levels in unique names order, using null for unavailable
        measurements. Optional periods must be consecutive increasing signed 32-bit integers. Set integrated
        to difference first (requires complete initial levels), standardize for observed population
        deviations, and optionally local_window for trailing fits in transformed rows. At least three
        transformed rows and a bandwidth smaller than the window (zero selects automatically) are required.
        Each lag and series pair needs overlap. Set rank from one through series count minus one, optional
        history for preceding rows in a Wiener-Kolmogorov projection (default zero), optional static_rank for
        truncating generalized components, horizon for forecasts (nonnegative history plus horizon at most
        bandwidth), and optional band as inclusive [low, high] in cycles per period from zero through 0.5.
        Optional rank_test gives null_rank, max_rank, positive interior bin and either externally calibrated
        positive critical_value or size of 0.10, 0.05 or 0.01 for one to eight alternative ranks for the
        maximum spectral spacing ratio. The odd frequency grid has twice bandwidth plus one bins. Deficient
        ranks and ties at retained boundaries fail. Optional auto_window lists at least two distinct
        candidate spans instead of local_window. It reserves the longest span plus its floored square root as
        an initial validation period. Optional block_lags from one to the selected bandwidth fits a
        structural singular block VAR. Integrated fits may provide cointegration with names (two to twelve
        distinct panel labels), positive levels lags and regression of none, constant or trend.

    Returns
    -------
    GeneralizedFactorsFit
        Time rows in names order give two-sided common components, one-sided common nowcasts and completed
        observations in original units, two-sided cycles and one-sided band_nowcasts as band-limited
        deviations in transformed units and a standardized coincident index. Integrated paths start from the
        initial row or local anchor. Final-window spectra, projectors, common covariance, optional rank
        decision, overlap and positive-semidefinite corrections describe the fit. Forecast rows begin one
        period after the final row. The fit records the resolved bandwidth and selected window. Optional
        cointegration gives normalized Johansen directions on common levels. Optional block_var gives block
        slopes, principal shock impacts and dynamic responses through the forecast horizon in input units
        (changes for integrated panels).

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("generalized_factors_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.generalized_factors(spec)
    True
    """
    ...

def grouped_news(spec: GroupedNewsSpec) -> GroupedNewsFit:
    """Reconcile publication groups against a mixed-frequency nowcast revision.

    Parameters
    ----------
    spec : GroupedNewsSpec
        Pass two ordered inclusive cutoff days since 1970-01-01 in vintages, one monthly grid, the target and
        estimation controls, and one nonblank group label per model series. Repeated labels pool releases.
        Attribution freezes the earlier scaling and coefficients through historical revisions and
        simultaneous new releases.

    Returns
    -------
    GroupedNewsFit
        Individual publication weights, surprises, impacts and refitting effect, plus group totals in first
        appearance order, change and reconciliation residual in original target units.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("grouped_news_spec.schema.json"))["examples"][0]
    >>> "update" in econ.grouped_news(spec)
    True
    """
    ...

def linear_states(spec: LinearStateSpec) -> LinearStateFit:
    """Filter, smooth and forecast a masked linear Gaussian system with correlated disturbances.

    Parameters
    ----------
    spec : LinearStateSpec
        Supply system as row-major KalmanSpec matrices, finite date-major measurements y and equal-length
        boolean observed. Set initialization to explicit, stationary, large_variance with positive variance,
        or diffuse with zero-based states. Optional cross is Cov(w[t], v[t]) in state by observation order
        where w[t] drives the next transition and v[t] the current measurement. Optional observation_path
        stacks a full measurement loading matrix at each date including forecasts. Set regularization to a
        nonnegative addition to each measurement variance, usually zero. Diffuse directions must all be
        identified.

    Returns
    -------
    LinearStateFit
        Date-major Kalman states, observation forecasts, conditional log likelihood and counted terms, prior
        moments, per-date information and conditioning diagnostics. Diffuse initialization uses flat initial
        coordinates and reports unresolved directions separately.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("linear_state_spec.schema.json"))["examples"][0]
    >>> "states" in econ.linear_states(spec)
    True
    """
    ...

def markov_switching(spec: SwitchingSpec) -> SwitchingFit:
    """Filter, smooth, fit and forecast a Gaussian Markov switching regression or centered autoregression.

    Parameters
    ----------
    spec : SwitchingSpec
        Provide consecutive finite y, names and flat chronological predictors x (automatic intercept),
        regimes K at least two, and nonnegative lags p. Optional periods are consecutive integer labels for
        all rows. The conditional mean uses each lagged outcome minus its own historical state regression.
        Enable switching_variance for separate state variances and switching_ar for separate current-state AR
        slopes at positive p. Supply fixed parameters as K coefficient rows (constant first), zero, one or K
        AR rows, one or K variances and row-stochastic transition probabilities. Optional initial
        probabilities on the first input row require fixed parameters and default to stationarity. Omit
        parameters to fit on train_rows (defaults to all) with EM then likelihood refinement, up to 32 free
        parameters. Optional forecast requires a positive horizon, chronological future x, central level in
        (0,1) and simulation with 32-bit seed, at least two replications and optional retain_draws. Excessive
        state histories, workspace or work are rejected.

    Returns
    -------
    SwitchingFit
        Model parameters, training likelihood and diagnostics, modeled periods, predicted, filtered and
        smoothed probabilities by date and state, the next state prior and optional simulated forecast
        summaries in outcome units. The smoother conditions on all rows. Estimated labels ascend by the
        regression mean at training-average predictors. Fixed labels follow supplied order. Retained draws
        are replication by horizon.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("switching_spec.schema.json"))["examples"][0]
    >>> "periods" in econ.markov_switching(spec)
    True
    """
    ...

def memory_test(spec: MemoryTestSpec) -> MemoryTestFit:
    """Estimate fractional memory by log-periodogram regression or local Whittle likelihood.

    Parameters
    ----------
    spec : MemoryTestSpec
        Supply finite regularly spaced levels y, optional consecutive integer periods, method gph or
        local_whittle, null fractional order in (-0.5, 0.5), bandwidth as the highest positive Fourier bin
        below Nyquist, and trim as the number of lowest bins skipped. Retain at least three bins with
        resolved spectral power.

    Returns
    -------
    MemoryTestFit
        Fractional estimate d, bin settings and retained count, asymptotic standard error, two-sided normal
        test against null and regression standard error for GPH. Local Whittle reports boundary optima at
        ±0.5 without a normal test.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("memory_test_spec.schema.json"))["examples"][0]
    >>> "d" in econ.memory_test(spec)
    True
    """
    ...

def mixed_var(spec: MixedVarSpec) -> MixedVarFit:
    """Fit a monthly VAR under exact mixed-frequency releases and nowcast an optional target.

    Parameters
    ----------
    spec : MixedVarSpec
        Supply ordered series with name and aggregation monthly, stock, sum, average or growth. Quarterly
        measurements close in month 3q+2 and growth maps decimal monthly log changes with weights
        (1,2,3,2,1)/3. Releases have unique id, name, month, available day since 1970 and finite value.
        Latest available through cutoff wins. Supply first_month through last_month inclusive, initial
        complete date-major monthly values covering at least lags rows at the beginning of this grid,
        positive lags and horizon, intercept flag and parameters. Fixed requires coefficients by equation
        then optional constant and lag blocks plus row-major positive definite covariance. Minnesota takes a
        MinnesotaPrior with fixed scales, own_lag means, positive tightness, nonnegative decay and optional
        positive cross multiplier for independent Litterman instead of conjugate. Supply positive draws,
        unsigned 32-bit seed, optional burn_in (zero), retain_draws (false), and optional target with name
        and eligible month on the grid or forecast path. Observed aggregates must have all component months
        on the grid.

    Returns
    -------
    MixedVarFit
        Monthly conditional means and mapped observations from first_month through last_month plus horizon,
        dated source IDs, ordered Cholesky responses from impact at the first forecast month, corresponding
        aggregate responses, maximum absolute release error, optional target nowcast with predictive variance
        in squared mapped units and empirical percentiles and optional posterior paths. Numeric arrays are
        flat, date-major then series, with shock varying fastest for responses. Mapping returns null outside
        eligible dates or when the initial history is incomplete. Draws include parameter, latent and future
        innovation uncertainty.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("mixed_var_spec.schema.json"))["examples"][0]
    >>> "nowcast" in econ.mixed_var(spec)
    True
    """
    ...

def quantile_factors(spec: QuantileFactorsSpec) -> QuantileFactorsFit:
    """Extract quantile-specific factors and forecast growth at risk.

    Parameters
    ----------
    spec : QuantileFactorsSpec
        Supply panel with unique names, finite chronological values by date and series in comparable units,
        and positive rank below both dimensions. Use strictly increasing quantiles in (0,1), solver exact or
        {smooth: {kernel}} with gaussian, logistic or epanechnikov kernel. Set positive iterations, relative
        tolerance in (0,1), positive residual bandwidth in panel units and nonnegative hac_lags below sample
        length. No constant or automatic scaling. Optional covariates are date by series by regressor, with
        shared slopes. Optional block_test specifies replications, block_length in dates and u32 seed for a
        circular paired block bootstrap comparing endpoint loading spaces. Optional growth supplies aligned
        target, positive horizon in periods, alpha inside the quantile grid and rearrange for monotone
        sorting.

    Returns
    -------
    QuantileFactorsFit
        Fits in probability order with normalized scores, loadings, fitted values, conditional sandwich
        errors, rank criteria, PCA spanning diagnostics, convergence, original crossings, optional block test
        and direct growth quantiles, growth at risk and expected shortfall. Nonconverged iteration limits are
        reported. Unordered growth forecasts without rearrangement suppress tail summaries.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("quantile_factors_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.quantile_factors(spec)
    True
    """
    ...

def riccati(spec: RiccatiSpec) -> RiccatiFit:
    """Solve the discrete steady-state prediction covariance with a stability check.

    Parameters
    ----------
    spec : RiccatiSpec
        Supply a fixed row-major KalmanSpec system with complete observation rows and positive state
        dimension. Initial covariance starts iteration. Optional cross is state by measurement Cov(w[t],
        v[t]) with shocks driving the next transition. Set regularization to the nonnegative addition to
        measurement variance, tolerance to a positive relative residual below one and max_iterations to a
        positive cap. Means, offsets and horizon have no effect on steady-state covariance.

    Returns
    -------
    RiccatiFit
        Row-major limiting prior and filtered covariances, filtered and one-step prediction gains, innovation
        covariance, iteration count, relative residual and closed-loop spectral radius. Failure to converge
        or stabilize is an error.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("riccati_spec.schema.json"))["examples"][0]
    >>> "predicted_covariance" in econ.riccati(spec)
    True
    """
    ...

def sarima(spec: SarimaSpec) -> SarimaFit:
    """Fit or evaluate a multiplicative seasonal ARIMA with optional level regressors and forecast restored levels.

    Parameters
    ----------
    spec : SarimaSpec
        Supply consecutive finite levels y, optional row-wise level regressors x and matching future_x rows
        for each forecast, a positive horizon, a prediction level in (0,1), and a nonempty orders list. Each
        order specifies p, d, q and seasonal_p, seasonal_d, seasonal_q. All candidates must share d in 0..2
        and seasonal_d in 0..1. Use period 1 for ordinary models or an integer at least 2 for seasonal terms.
        Select method css (conditional least squares with earlier shocks zero), exact (stationary Gaussian
        likelihood after differencing) or css_exact (conditional start followed by exact likelihood), term
        none, intercept (equation constant) or drift (mean after one difference), search grid or stepwise
        from the first listed order, and criterion aic, aicc, bic or hq. Optional fixed supplies
        increasing-lag ar, positive-sign ma, seasonal_ar and seasonal_ma factors, regression slopes, constant
        in term convention and positive innovation variance for one order. Optional differencing treats the
        common ordinary and seasonal orders as upper bounds (at least one positive), excluding fixed fits.
        Supply Bartlett bandwidth below each tested sample length, simulation count simulations and a 32-bit
        unsigned seed. A positive seasonal bound uses a 5% joint HEGY test (period 2 to 12, at least 19
        simulations), followed by 5% level KPSS tests up to the ordinary bound. The tests operate on
        regression residuals.

    Returns
    -------
    SarimaFit
        Selected order, coefficients and expanded polynomials, conditional regression uncertainty, aligned
        one-step innovations and variances starting at zero-based start, likelihood, information criteria,
        candidate diagnostics and forecast means, variances and Gaussian pointwise limits in original units.
        Intervals condition on fixed coefficients and future regressors. Invalid dimensions, unresolved
        innovations, inadmissible roots or no successful candidate cause failure. The seasonal_test and
        ordinary_tests fields report the selection statistics when requested.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("sarima_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.sarima(spec)
    True
    """
    ...

def seasonal_adjustment(spec: SeasonalSpec) -> SeasonalFit:
    """Adjust a complete monthly or quarterly series using regression with SARIMA errors and X-11 moving averages or canonical SEATS extraction.

    Parameters
    ----------
    spec : SeasonalSpec
        Supply at least four full years of finite consecutive levels y, Gregorian start_year and one-based
        start_period, period 4 or 12, method x11 or seats, transform additive, log (positive levels) or auto
        (Jacobian-adjusted likelihood), and horizon in periods. Set estimation css, exact or css_exact, term
        none, intercept or drift, search grid or stepwise and criterion aic, aicc, bic or hq. Supply SARIMA
        orders or an empty list for automatic airline-family candidates. Optional fixed supplies
        positive-sign MA parameters, slopes, constant and variance for one order. Optional calendar enables
        trading_days (six Sunday contrasts), leap_year and easter_days from 1 to 25 before Easter. List
        interventions by year, period and kind additive_outlier, level_shift or temporary_change with decay
        in (0,1) for temporary changes only. Optional detect supplies positive threshold, limit and decay for
        iterative outlier screening. Set revise true to refit without the final year. Optional differencing
        treats the common ordinary and seasonal orders as upper bounds (at least one positive), excluding
        fixed fits. Supply Bartlett bandwidth below each tested sample length, simulation count simulations
        and a 32-bit unsigned seed. A positive seasonal bound uses a 5% joint HEGY test (period 2 to 12, at
        least 19 simulations), followed by 5% level KPSS tests up to the ordinary bound. The tests operate on
        regression residuals. For method x11, omit x11 to use fixed symmetric filters. Otherwise set
        asymmetric to select one-sided endpoint weights, optional seasonal_span (3, 5 or 9) and trend_span (5
        or 7 quarterly, 9, 13 or 23 monthly). Omitted spans use moving seasonality and irregular-to-cycle
        ratios. Optional sigma supplies increasing positive lower and upper thresholds for downweighting
        extremes. SEATS requires a model admitting canonical signal extraction.

    Returns
    -------
    SeasonalFit
        Fitted SARIMA and selection details, dated effects and preadjusted series, chronological forecasts
        and backcasts, actual method and components on the original scale. Logs use multiplicative factors
        and median predictions. Calendar and seasonality are removed from adjusted values. Revision
        differences use full minus earlier adjusted values. Failed extraction returns a diagnostic without
        substituted components. X-11 diagnostics give actual spans, selection ratios and observation weights.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("seasonal_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.seasonal_adjustment(spec)
    True
    """
    ...

def seasonal_reconstruction(spec: SeasonalReconstructionSpec) -> SeasonalComponents:
    """Recombine aligned trend, seasonal, irregular and optional calendar components.

    Parameters
    ----------
    spec : SeasonalReconstructionSpec
        Supply scale additive or multiplicative and nonempty aligned finite arrays trend, seasonal and
        irregular. Calendar defaults to the neutral element. Additive components use level units.
        Multiplicative trend uses positive levels and all other components are positive factors.

    Returns
    -------
    SeasonalComponents
        Components, reconstructed original values and adjusted levels with seasonality and calendar effects
        removed.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("seasonal_reconstruction_spec.schema.json"))["examples"][0]
    >>> "original" in econ.seasonal_reconstruction(spec)
    True
    """
    ...

def simulation_smoother(spec: SimulationSmootherSpec) -> SimulationSmootherFit:
    """Draw complete conditional Gaussian state paths with the Durbin–Koopman simulation smoother.

    Parameters
    ----------
    spec : SimulationSmootherSpec
        Supply model in linear_states layout with an explicit, stationary, large-variance or exact diffuse
        start, finite measurements, observed mask and optional time-varying loadings. Every diffuse
        coordinate must be identified by the observed sample. Matrices use row-major order. Conditional paths
        cover the sample only. Supply sampling with positive chains, positive draws per chain, nonnegative
        burn_in, positive thin, unsigned 32-bit seed and retain for storing individual paths. Each stream
        uses a zero-based chain identifier.

    Returns
    -------
    SimulationSmootherFit
        Exact smoothed means and same-date covariance blocks, draw moments in date then state order, lag-one
        covariance blocks ordered current state then previous state, chain diagnostics and optional paths in
        chain then draw order. Batch means give Monte Carlo errors and effective sample sizes. Undefined
        diagnostics are null.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("simulation_smoother_spec.schema.json"))["examples"][0]
    >>> "periods" in econ.simulation_smoother(spec)
    True
    """
    ...

def smooth_transition(spec: SmoothTransitionSpec) -> SmoothTransitionFit:
    """Fit a profiled smooth-transition autoregression and run third-order linearity and family-selection tests.

    Parameters
    ----------
    spec : SmoothTransitionSpec
        Supply consecutive finite levels y, positive autoregressive order lags, and either a full-length
        external driver or a positive self-exciting delay (default one when driver is absent). Choose family
        lstr1, lstr2, estr or auto (default), which selects exponential when the conditional quadratic test
        has the smallest probability and single-location logistic otherwise. Grid specifies the initial
        number of speed and location nodes per axis (default seven, 3 to 20). Speed is dimensionless and the
        transition uses the driver sample standard deviation. Optional forecast supplies horizon periods, at
        least two bootstrap paths (draws), an integer seed from zero through 2^53 - 1 and central level in
        (0, 1) (default 0.95). For an external driver supply forecast.future_driver with one finite value per
        forecast period. Omit for self-exciting models. Leave future_x empty.

    Returns
    -------
    SmoothTransitionFit
        Regime coefficients ordered by intercept and newest lag first, driver locations in input units,
        speed, weights, fitted levels, residuals, linearity and sequential tests, numerical diagnostics and
        optional recursive bootstrap forecast bands. Model selection uses the common fitted rows. Undefined
        auxiliary regressions and non-convergence fail the request.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("smooth_transition_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.smooth_transition(spec)
    True
    """
    ...

def static_factors(spec: StaticFactorSpec) -> StaticFactorFit:
    """Extract block principal components with rank diagnostics and optional panel forecasts.

    Parameters
    ----------
    spec : StaticFactorSpec
        Supply complete finite chronological rows x, distinct names in column order and a standardize flag
        for sample scaling after centering. Partition zero-based columns into blocks with a positive cap and
        fixed rank or select by Bai–Ng, eigenvalue ratio, growth ratio or Onatski edge gaps. Optional
        forecast uses positive VAR lags and horizon, fractional interval level and optional seeded residual
        bootstrap.

    Returns
    -------
    StaticFactorFit
        Ranks and spectra by block, scores by date, original-unit loadings by series, reconstructed levels
        and residuals. Optional forecasts include pointwise intervals and recursive panel responses to score
        innovations.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("static_factor_spec.schema.json"))["examples"][0]
    >>> "rank" in econ.static_factors(spec)
    True
    """
    ...

def stochastic_volatility(spec: StochasticVolatilitySpec) -> StochasticVolatilityFit:
    """Fit stationary Gaussian or Student-t stochastic volatility with leverage and simulate future shocks.

    Parameters
    ----------
    spec : StochasticVolatilitySpec
        Supply finite centered residuals y in consistent units, a nonnegative prediction horizon and sampling
        controls for positive chains, retained draws per chain, burn_in, thin, unsigned 32-bit seed and
        retain. Give prior centers mean of log variance, persistence in (-1,1), positive sigma of log
        variance shocks, leverage in (-1,1) between the Gaussian return driver and next volatility shock, and
        optional nu above two for unit-variance Student-t returns. Prior widths are independent normal
        standard deviations on mean, Fisher persistence, log sigma, Fisher leverage and optionally log(nu
        minus two). Use zero to hold a coordinate fixed.

    Returns
    -------
    StochasticVolatilityFit
        Parameter, latent log variance, conditional variance and predictive moments, standardized residuals
        and lag-one diagnostics. Retained rows run by chain then draw with parameters in prior order, log
        variance by date and future returns by horizon. Chain summaries give proposal failures. Batch-mean
        Monte Carlo errors, effective sample sizes and classical between-chain diagnostics are null when
        unavailable.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("stochastic_volatility_spec.schema.json"))["examples"][0]
    >>> "periods" in econ.stochastic_volatility(spec)
    True
    """
    ...

def threshold_test(spec: ThresholdTestSpec) -> ThresholdTestFit:
    """Fit a trimmed threshold regression or SETAR and test linearity over every admissible split.

    Parameters
    ----------
    spec : ThresholdTestSpec
        Supply model with consecutive finite levels y, exogenous names and flat row-major x (both empty
        without predictors), nonnegative lag count lags, trim in (0, 0.5), and either a full-length driver
        with empty delays or distinct positive SETAR delays without driver. The intercept is automatic.
        Supply positive replications and an integer seed from zero through 2^53 - 1. The Hansen confidence
        level defaults to 0.95. Optional bandwidth in driver units enables Gaussian-kernel variance scaling.
        Optional forecast requests horizon periods of recursive predictions with at least two bootstrap paths
        (draws), seed and central level in (0, 1) (default 0.95). With an external driver supply
        forecast.future_driver with one finite value per forecast period, otherwise omit it. Supply
        forecast.future_x as finite row-major predictor values in names order for each horizon, empty without
        predictors.

    Returns
    -------
    ThresholdTestFit
        Least-squares fit on the common lag and delay sample, residuals, robust supremum LM and Wald tests
        with Gaussian multiplier probabilities, and the inverted profile likelihood-ratio confidence set
        conditional on the selected delay. Low states include the cutoff. The profile preserves disconnected
        accepted cells. Forecasts use fixed parameters and centered regime residual draws.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("threshold_test_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.threshold_test(spec)
    True
    """
    ...

def tvp_var(spec: TvpVarSpec) -> TvpVarFit:
    """Estimate a time-varying parameter VAR with optional stochastic covariance.

    Parameters
    ----------
    spec : TvpVarSpec
        Supply model names in shock order, positive lags and horizon, intercept flag, and finite x flattened
        by date then series. The first training rows initialize OLS slopes and innovation covariance. Set
        coefficients to null for fixed training slopes or supply positive initial_sd and innovation_sd for
        Gaussian random walks in coefficient units. Set volatility to null for fixed covariance or supply
        stationary log-variance persistence, positive sigma and optional loading_drift with the same two
        scales for recursive loadings. An optional integer innovation_df above the block dimension plus one
        estimates random-walk covariance under an inverse-Wishart prior. An optional integer sigma_df above
        two estimates log variance shock variances. Omit or set these degrees to null to fix variances at the
        squared scales. Supply increasing zero-based response_dates after training, stability all, terminal
        or every_date, unsigned 32-bit seed, nonnegative burn_in, positive thin and draws, and retain_draws
        for paths.

    Returns
    -------
    TvpVarFit
        Training parameters, smoothed posterior means by date, posterior state innovation covariances,
        stability frequencies, recursive responses and FEVD at requested dates, conditional forecasts with
        terminal parameters frozen, predictive summaries with future shocks and state variation, retention
        counts and optional paths. Response axes are horizon from zero, response and shock. An empty
        stability selection fails.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("tvp_var_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.tvp_var(spec)
    True
    """
    ...

def vintage_bridge(spec: VintageBridgeSpec) -> VintageBridgeFit:
    """Estimate a quarterly target from lagged monthly indicators visible at one publication cutoff.

    Parameters
    ----------
    spec : VintageBridgeSpec
        Supply series in target-first order, monthly releases with publication days since 1970-01-01,
        inclusive cutoff, first_month and closing month (quarter ends at month 2 modulo 3). Set one month lag
        per indicator, interpolate for internal gaps, carry for maximum trailing months, nonnegative raw
        ridge on each slope and min_history of at least three matched quarters. Use consistent units per
        series.

    Returns
    -------
    VintageBridgeFit
        Monthly source IDs in row order, interpolation and carry dates, training quarters, fitted
        coefficients, exclusions and the median estimate in target units, null without eligible equations.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("vintage_bridge_spec.schema.json"))["examples"][0]
    >>> "names" in econ.vintage_bridge(spec)
    True
    """
    ...
