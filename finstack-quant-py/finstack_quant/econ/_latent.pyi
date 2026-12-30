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
        Supply finite regularly spaced levels y, optional consecutive integer periods,
        nonnegative AR and MA orders p and q, mean to estimate a stationary mean, positive
        horizon and positive truncation covering q and, for durbin_levinson, p. Use method
        conditional for zero-history fractional differencing or durbin_levinson for stationary
        prediction with a truncated ARMA impulse response. Set d in (-0.5, 0.5) to fix the
        fractional order, or omit d to estimate it. Optional fixed requires d and supplies
        stable ar, invertible positive-sign ma, stationary mean (zero if disabled) and positive
        innovation variance. Fixed d zero selects ordinary ARMA.

    Returns
    -------
    ArfimaFit
        AR and MA coefficients by increasing lag, fractional order, mean, innovation variance,
        Gaussian likelihood and criteria, sample innovations and fitted levels from zero-based
        start, and forecasts and error variances from horizon one.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The grid has gaps, the orders exceed the available history or the supplied coefficients
        violate stationarity or invertibility.
    RuntimeError
        The innovation variance cannot be resolved or the fractional score fails to converge.

    Sources
    -------
    - Hosking (1981). Fractional differencing.
      https://doi.org/10.1093/biomet/68.1.165

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("arfima_spec.schema.json"))["examples"][0]
    >>> econ.arfima(spec)["estimated_d"]
    False
    """
    ...

def bayesian_var(spec: BayesianVarSpec) -> BayesianVarFit:
    """Sample a Bayesian VAR, predict future paths and optionally identify and decompose each draw.

    Parameters
    ----------
    spec : BayesianVarSpec
        Supply x as complete finite chronological rows flattened in model.names order. Set
        model.lags and model.horizon positive, and model.intercept to include a constant. Use
        prior diffuse for full-rank data with at least two more residual degrees of freedom than
        series, normal_inverse_wishart (equation-major mean with any intercept first, positive
        definite row-major term_covariance and scale, df above series count plus one), or
        minnesota (first own_lag means and positive innovation SD scales by series, positive
        tightness, nonnegative SD decay, optional positive sum_of_coefficients and
        co_persistence dummy scales, optional positive cross multiplier for independent
        coefficients requiring Gibbs). Use optional calibration grid of positive tightnesses or
        mode with positive log_sd for conjugate Minnesota. Set sampler direct or gibbs, unsigned
        32-bit seed, draws at least two per chain, positive chains and thin (both default one),
        nonnegative burn_in (default zero), optional retain_draws and stable_only flags (default
        False). Optional identification applies to each retained draw. Historical indices start
        at zero on the first fitted date. Rotation restrictions require one admissible impact.

    Returns
    -------
    BayesianVarFit
        Posterior moments when conjugate, calibration results, chain settings, stability counts
        and pointwise 10th, 50th and 90th percentiles for parameters, predictive paths and
        requested structural responses, variance shares and historical contributions. Arrays use
        equation-major coefficients, row-major covariance, horizon then series for forecasts and
        time then response then shock for decompositions. Stability selection affects empirical
        summaries only. Analytic posterior moments precede the screen.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The diffuse design lacks rank, prior scales or sampling controls are invalid, or
        stability selection leaves fewer than two draws.
    RuntimeError
        The calibration mode fails its optimality check or a posterior draw cannot be factored.

    Sources
    -------
    - Giannone, Lenza and Primiceri (2015). Prior Selection for Vector Autoregressions.
      https://doi.org/10.1162/REST_a_00483

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("bayesian_var_spec.schema.json"))["examples"][0]
    >>> econ.bayesian_var(spec)["chain_counts"]
    [8]
    """
    ...

def bekk(spec: BekkSpec) -> BekkFit:
    """Filter or estimate scalar or diagonal BEKK conditional covariance for dated innovations.

    Parameters
    ----------
    spec : BekkSpec
        Supply distinct names, consecutive integer periods, period-by-series zero-mean decimal
        innovations, model scalar or diagonal and positive forecast horizon. Supply two to five
        series with at least two rows and variation in every column. Estimation requires more
        rows than free parameters. Optional initial is a symmetric positive definite covariance
        in squared return units, defaulting to the uncentered second moment of all supplied
        innovations even when parameters are fixed. The path is evaluated before each shock, but
        this initialization can use later data. For historical decisions provide initial
        covariance and parameters known then, or fit on successive available prefixes. Supply
        parameters for filtering, or omit to estimate by Gaussian likelihood. The factor matrix
        is lower triangular with positive diagonal and defines the intercept as the factor times
        its transpose. Signed shock and lag arrays have one loading each for scalar or one per
        series for diagonal. Squared shock plus squared lag must be below one per series.

    Returns
    -------
    BekkFit
        Dated conditional covariance and correlation matrices, Cholesky-standardized
        innovations, initial variance matrix, fitted parameters, maximum persistence, Gaussian
        log likelihood, iterations and forecast covariances. Matrix axes follow name order and
        covariance uses squared decimal returns per period.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The panel has constant columns, an initial covariance is singular or a pair of feedback
        coefficients violates the persistence bound.
    RuntimeError
        Estimation cannot locate a stationary optimum.

    Sources
    -------
    - Engle and Kroner (1995). Multivariate Simultaneous Generalized ARCH.
      https://doi.org/10.1017/S0266466600009063

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("bekk_spec.schema.json"))["examples"][0]
    >>> econ.bekk(spec)["forecast_periods"]
    [12, 13]
    """
    ...

def components(spec: ComponentsSpec) -> ComponentsFit:
    """Fit local levels, local linear trends, drifting regressions or custom linear systems by Gaussian prediction-error likelihood.

    Parameters
    ----------
    spec : ComponentsSpec
        Choose model.kind level, trend or drifting and supply data with a chronological vector y
        (None skips measurement updating but advances time), one initial_mean per state,
        row-major initial_covariance, positive measurement_variance and one nonnegative
        process_variance per state. Trend orders level before slope. Variances are per period in
        squared units. Initialization defaults to explicit and horizon to zero. Drifting needs
        state names and one finite x row per observed, missing and future period, with an
        explicit constant column for an intercept. For custom models supply kind custom, state
        names and a LinearStateSpec under model.spec. For omitted or empty parameters, the
        default fits measurement variance and positive process variances of built-in models,
        holding zero process variances fixed. Custom models require one to 32 named parameters.
        Each has a finite start, optional lower and upper bounds strictly enclosing it, and
        targets with matrix, zero-based flat row-major index, scale (default one) and offset
        (default zero). Each target receives offset plus scale times its parameter. Covariance
        targets also set the symmetric entry. Explicit parameters fix all untargeted entries.

    Returns
    -------
    ComponentsFit
        State names, estimates and scores in parameter order, fitted state specification,
        Gaussian likelihood, iteration and evaluation diagnostics, and conditional state and
        forecast paths. Likelihood omits missing cells and honors the requested initialization.
        Inspect at_bound before interpreting the score. Inference conditions on the fitted
        parameters.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The observations cannot support the free parameters, targets overlap or initial moments
        are invalid.
    RuntimeError
        The likelihood optimum has unresolved curvature or its final filter pass disagrees with
        the fit.

    Sources
    -------
    - Harvey (1989). Forecasting, Structural Time Series Models and the Kalman Filter.
      https://www.cambridge.org/core/books/forecasting-structural-time-series-models-and-the-kalman-filter/CE5E112570A56960601760E786A5E631

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("components_spec.schema.json"))["examples"][0]
    >>> econ.components(spec)["parameter_names"]
    ['measurement_variance', 'level_variance']
    """
    ...

def conditional_variance(spec: ConditionalVarianceSpec) -> ConditionalVarianceFit:
    """Filter or estimate univariate conditional variance models and diagnose standardized shocks.

    Parameters
    ----------
    spec : ConditionalVarianceSpec
        Supply one finite return y per model step, mean in return units and positive
        initial_variance in squared units. Optional strictly increasing integer periods label
        the steps (default zero-based). Gaps in labels do not add steps. Use positive omega in
        variance units, or volatility to power delta for APARCH. IGARCH also permits zero. Log
        variance models allow either sign. Set model.kind to arch, garch, gjr, egarch or aparch
        with lag-ordered alpha and, except ARCH, beta arrays. GJR, EGARCH and APARCH require
        gamma aligned to alpha. APARCH also requires positive delta. Alternatively use igarch
        with scalar alpha (beta is one minus alpha), component with scalar alpha, beta, rho, phi
        and positive initial_component, figarch with phi, beta, d and positive truncation, or
        fiegarch with alpha, gamma, beta, d and positive truncation. Set distribution.kind to
        normal, student_t with nu above two, or generalized_error with positive shape. Omit
        estimation for filtering or supply estimation with booleans estimate_mean and
        estimate_shape to fit the dynamics and optionally location and non-Gaussian shape.
        Estimation needs at least twelve varying returns. Provide positive horizon and news as
        alternative final residuals in return units, or [] to skip news analysis. The unsigned
        32-bit seed defaults to zero. Request at least one path with paths (default 4096),
        including for analytic forecasts, which use zero paths.

    Returns
    -------
    ConditionalVarianceFit
        Dated in-sample variances, standardized residuals, fitted parameters, persistence or
        fractional integration index, conditional likelihood, variance forecasts by horizon and
        next-step news impact in squared return units. Divergent exponential forecasts are None.
        Hessian and robust standard errors, score stability statistics and joint sign bias are
        reported when identifiable, with warnings for unavailable diagnostics.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        Lag vectors disagree, required moments do not exist, persistence is inadmissible or the
        sample cannot support estimation.
    RuntimeError
        The likelihood fails to converge or the variance recursion exceeds numerical range.

    Sources
    -------
    - Engle (1982). Autoregressive Conditional Heteroscedasticity with Estimates of the Variance
      of United Kingdom Inflation.
      https://doi.org/10.2307/1912773
    - Bollerslev (1986). Generalized autoregressive conditional heteroskedasticity.
      https://doi.org/10.1016/0304-4076(86)90063-1
    - Baillie, Bollerslev and Mikkelsen (1996). Fractionally integrated generalized
      autoregressive conditional heteroskedasticity.
      https://doi.org/10.1016/S0304-4076(95)01749-6
    - Engle and Ng (1993). Measuring and Testing the Impact of News on Volatility.
      https://doi.org/10.1111/j.1540-6261.1993.tb05127.x

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("conditional_variance_spec.schema.json"))["examples"][0]
    >>> econ.conditional_variance(spec)["simulated_paths"]
    0
    """
    ...

def factor_system(spec: FactorSystemSpec) -> FactorSystemFit:
    """Fit restricted monthly factors to a dated release archive and project identified shocks into measured series.

    Parameters
    ----------
    spec : FactorSystemSpec
        Supply model with ordered series, dated releases, inclusive first_month and last_month,
        inclusive cutoff in days since 1970-01-01, factor count and EM limits. Quarterly reports
        occur in months congruent to two modulo three. Select method two_step or em, a
        series-by-factor allowed mask with at least one True per row (False fixes a loading at
        zero), one autoregressive flag per series for monthly AR(1) idiosyncratic dynamics,
        horizon in months and level strictly between zero and one. Set transition_lags to a
        positive integer below the monthly panel length for a full monthly factor VAR with
        correlated innovations. Omit for independent AR(1) factors with unit innovation
        variance. An optional orthogonal rotation postmultiplies the lower innovation Cholesky
        factor.

    Returns
    -------
    FactorSystemFit
        Training means and scales, selected release identifiers, filtered and smoothed factors,
        original-unit loadings, conditional cell estimates, innovation variances, factor
        transition coefficients by lag, response and predictor, innovation covariance, companion
        stability, latent forecasts with covariance, observation forecasts and intervals, latent
        and measured responses from impact. White errors enter at observation frequency and
        autoregressive errors aggregate from monthly states.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The release calendar or loading mask is invalid, a series lacks training data or the
        rotation is not orthogonal.
    RuntimeError
        EM decreases the likelihood or exhausts its iteration budget.

    Sources
    -------
    - Bańbura and Modugno (2014). Maximum likelihood estimation of factor models on datasets with
      arbitrary pattern of missing data.
      https://doi.org/10.1002/jae.2306

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("factor_system_spec.schema.json"))["examples"][0]
    >>> econ.factor_system(spec)["names"]
    ['a', 'b']
    """
    ...

def factor_var(spec: FactorVarSpec) -> FactorVarFit:
    """Estimate factor-augmented vector autoregressions and map responses to panel series.

    Parameters
    ----------
    spec : FactorVarSpec
        Set panel to finite, complete, equally spaced chronological values by date and series
        with unique names and positive rank below both dimensions. Provide observed_names and
        aligned observed policy or macro rows, positive lags and positive horizon in periods.
        Use method two_step for PCA after projecting out observables, {gibbs: {burn, draws,
        seed, tightness}} with nonnegative burn, at least two draws, unsigned 32-bit seed and
        positive Minnesota scale, {quantile: {quantiles, iterations, tolerance}} for alternating
        quantile factors or {variational: {quantiles, iterations, tolerance, scale}} for
        asymmetric Laplace mean-field estimation with positive fixed scale. Quantiles must
        increase within (0,1), iterations must be positive and tolerance in (0,1). Gibbs anchors
        the first rank panel series. Supply comparable units.

    Returns
    -------
    FactorVarFit
        Post-lag observation count, system order, estimates and paths by probability or a single
        Gaussian path. Forecasts start at step one, responses at impact by horizon, response and
        shock. Latent factors precede observables in recursive shock order. Separate panel
        projections retain original units. Gibbs reports posterior means and draws. Quantile
        models report raw scenario crossings before any rearrangement.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The panel and observed series do not align or the requested rank or lag order exceeds
        available support.
    RuntimeError
        The factor system is numerically singular or a conditional fit fails.

    Sources
    -------
    - Bernanke, Boivin and Eliasz (2004). Measuring the Effects of Monetary Policy: A
      Factor-Augmented Vector Autoregressive (FAVAR) Approach.
      https://www.nber.org/papers/w10220

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("factor_var_spec.schema.json"))["examples"][0]
    >>> econ.factor_var(spec)["system_names"]
    ['factor_1', 'z']
    """
    ...

def garch_midas(spec: GarchMidasSpec) -> GarchMidasFit:
    """Decompose dated innovation variance into short GARCH and slow MIDAS components.

    Parameters
    ----------
    spec : GarchMidasSpec
        Supply strictly increasing integer periods, aligned zero-mean decimal returns, lags from
        2 to 120, positive initial_short and a later forecast_period. Use the same integer
        calendar for periods, forecast_period and publication days. Macro driver releases give
        consecutive slow period codes, available dates and values. Use only publications
        strictly before each target. For rolling, set window from one through the return count
        for overlapping sums. For fixed, supply blocks as nondecreasing integer codes, one per
        date, and treats the last block as complete at forecast. For either realized sum, supply
        one positive close per return plus an initial price in closes to sum squared log price
        ratios instead of squared input returns. After warm-up, filtering requires two or more
        nonconstant returns and estimation needs at least six with variation in magnitude.
        Supply parameters for filtering (log variance intercept, loading per driver unit, shape
        at least one, nonnegative alpha and beta summing below one), or omit to estimate by
        Gaussian likelihood.

    Returns
    -------
    GarchMidasFit
        Periods with full driver history, lag values and publication dates newest first,
        normalized beta weights, long-run variance in squared return units, dimensionless short
        multipliers, conditional variances and standardized residuals, one-step forecast,
        parameters, log likelihood and iteration count. No annualization.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The retained history is too short, publications are ambiguous or the short-run
        coefficients violate stationarity.
    RuntimeError
        The slow variance exceeds numerical range or no stationary optimum is found.

    Sources
    -------
    - Engle, Ghysels and Sohn (2013). Stock Market Volatility and Macroeconomic Fundamentals.
      https://doi.org/10.1162/REST_a_00300

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("garch_midas_spec.schema.json"))["examples"][0]
    >>> econ.garch_midas(spec)["forecast_publication_days"]
    [3, 1]
    """
    ...

def generalized_factors(spec: GeneralizedFactorsSpec) -> GeneralizedFactorsFit:
    """Recover generalized dynamic factors and ragged-panel nowcasts with Bartlett spectra.

    Parameters
    ----------
    spec : GeneralizedFactorsSpec
        Supply values as oldest-first rows of finite levels in unique names order, using None
        for unavailable measurements. Optional periods must be consecutive increasing signed
        32-bit integers. Set integrated to difference first (requires complete initial levels),
        standardize for observed population deviations, and optionally local_window for trailing
        fits in transformed rows. At least three transformed rows and a bandwidth smaller than
        the window (zero selects automatically) are required. Each lag and series pair needs
        overlap. Set rank from one through series count minus one, optional history for
        preceding rows in a Wiener-Kolmogorov projection (default zero), optional static_rank
        for truncating generalized components, horizon for forecasts (nonnegative history plus
        horizon at most bandwidth), and optional band as inclusive [low, high] in cycles per
        period from zero through 0.5. Optional rank_test gives null_rank, max_rank, positive
        interior bin and either externally calibrated positive critical_value or size of 0.10,
        0.05 or 0.01 for one to eight alternative ranks for the maximum spectral spacing ratio.
        The odd frequency grid has twice bandwidth plus one bins. Do not cut through tied
        eigenvalues at a retained rank. Optional auto_window lists at least two distinct
        candidate spans instead of local_window. It reserves the longest span plus its floored
        square root as an initial validation period. Optional block_lags from one to the
        selected bandwidth fits a structural singular block VAR. Integrated fits may provide
        cointegration with names (two to twelve distinct panel labels), positive levels lags and
        regression of none, constant or trend.

    Returns
    -------
    GeneralizedFactorsFit
        Time rows in names order give two-sided common components, one-sided common nowcasts and
        completed observations in original units, two-sided cycles and one-sided band_nowcasts
        as band-limited deviations in transformed units and a standardized coincident index.
        Integrated paths start from the initial row or local anchor. Final-window spectra,
        projectors, common covariance, optional rank decision, overlap and positive-semidefinite
        corrections describe the fit. Forecast rows begin one period after the final row. The
        fit records the resolved bandwidth and selected window. Optional cointegration gives
        normalized Johansen directions on common levels. Optional block_var gives block slopes,
        principal shock impacts and dynamic responses through the forecast horizon in input
        units (changes for integrated panels).

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        Dates have gaps, lagged observations do not overlap, a required initial level is missing
        or the rank is unidentified.
    RuntimeError
        The spectral eigensolver fails or the factor covariance overflows.

    Sources
    -------
    - Forni, Hallin, Lippi and Reichlin (2000). The Generalized Dynamic-Factor Model:
      Identification and Estimation.
      https://doi.org/10.1162/003465300559037
    - Onatski (2009). Testing Hypotheses About the Number of Factors in Large Factor Models.
      https://doi.org/10.3982/ECTA6964

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("generalized_factors_spec.schema.json"))["examples"][0]
    >>> econ.generalized_factors(spec)["min_overlap"]
    6
    """
    ...

def grouped_news(spec: GroupedNewsSpec) -> GroupedNewsFit:
    """Reconcile publication groups against a mixed-frequency nowcast revision.

    Parameters
    ----------
    spec : GroupedNewsSpec
        Supply a shared grid, target and archive in vintages.nowcast. Set
        vintages.previous_cutoff strictly before vintages.nowcast.model.cutoff. Both cutoffs are
        inclusive days since 1970-01-01. Give one nonblank entry in groups per model series,
        including the target. Repeated labels pool releases. Attribution freezes the earlier
        scaling and coefficients through historical revisions and simultaneous new releases.

    Returns
    -------
    GroupedNewsFit
        Individual publication weights, surprises, impacts and refitting effect, plus group
        totals in first appearance order including unchanged groups, change and reconciliation
        residual in original target units.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        Labels are missing, the cutoffs are reversed or identical, or the archive cannot support
        the requested nowcast.
    RuntimeError
        The group totals and refit fail to reconcile with the nowcast change.

    Sources
    -------
    - Giannone, Reichlin and Small (2008). Nowcasting: The real-time informational content of
      macroeconomic data.
      https://doi.org/10.1016/j.jmoneco.2008.05.010

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("grouped_news_spec.schema.json"))["examples"][0]
    >>> econ.grouped_news(spec)["groups"][0]["name"]
    'signals'
    """
    ...

def linear_states(spec: LinearStateSpec) -> LinearStateFit:
    """Filter, smooth and forecast a masked linear Gaussian system with correlated disturbances.

    Parameters
    ----------
    spec : LinearStateSpec
        Supply system as row-major KalmanSpec matrices, date-major measurements y and an
        equal-length boolean mask observed. Use finite placeholders even for missing cells. Each
        True flag includes a cell in the update. A fully missing date still advances time. Set
        initialization to explicit, stationary, large_variance with positive variance, or
        diffuse with distinct zero-based states. Optional cross defaults to zero and represents
        Cov(w[t], v[t]) in state by observation order where w[t] drives the next transition and
        v[t] the current measurement. Optional observation_path stacks a full measurement
        loading matrix at each date including forecasts, with measurements in rows and states in
        columns. Set regularization to a nonnegative addition to each measurement variance,
        usually zero. Diffuse directions must all be identified.

    Returns
    -------
    LinearStateFit
        Date-major Kalman states, observation forecasts, conditional log likelihood and counted
        terms, prior moments, per-date information and conditioning diagnostics. During diffuse
        initialization the state covariance gives only the finite part. The smoothed signal
        includes unobserved cells and uses the full sample.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The mask or loadings have the wrong dimensions, covariances are indefinite or the sample
        leaves diffuse states unidentified.
    RuntimeError
        The innovation condition number cannot be resolved.

    Sources
    -------
    - Kalman (1960). A New Approach to Linear Filtering and Prediction Problems.
      https://doi.org/10.1115/1.3662552
    - Rauch, Tung and Striebel (1965). Maximum likelihood estimates of linear dynamic systems.
      https://doi.org/10.2514/3.3166
    - Francke, Koopman and de Vos (2008). Likelihood Functions for State Space Models with
      Diffuse Initial Conditions.
      https://www.econstor.eu/bitstream/10419/86977/1/08-040.pdf

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("linear_state_spec.schema.json"))["examples"][0]
    >>> econ.linear_states(spec)["observed_per_date"]
    [1, 0]
    """
    ...

def markov_switching(spec: SwitchingSpec) -> SwitchingFit:
    """Filter, smooth, fit and forecast a Gaussian Markov switching regression or centered autoregression.

    Parameters
    ----------
    spec : SwitchingSpec
        Provide consecutive finite y, names and flat chronological predictors x (automatic
        intercept), regimes K at least two, and nonnegative lags p. Optional periods are
        consecutive integer labels for all rows. The conditional mean uses each lagged outcome
        minus its own historical state regression. Enable switching_variance for separate state
        variances and switching_ar for separate current-state AR slopes at positive p. Supply
        fixed parameters as K coefficient rows (constant first), empty ar without lags or one
        shared or K switching rows in lag order, one shared or K positive variances and
        transition probabilities by previous then next state. Each transition row must sum to
        one. Optional initial probabilities on the first input row require fixed parameters and
        default to stationarity. Omit parameters to fit on train_rows (including conditioning
        lags, defaults to all) with EM then likelihood refinement, up to 32 free parameters.
        Optional forecast requires a positive horizon, flat chronological future x in training
        column order, central level in (0,1) and simulation with 32-bit seed, at least two
        replications and optional retain_draws. Forecasts start after the last observation, even
        with a shorter training prefix.

    Returns
    -------
    SwitchingFit
        Model parameters, training likelihood and diagnostics, modeled periods, predicted,
        filtered and smoothed probabilities by date and state, the next state prior and optional
        simulated forecast summaries in outcome units. The smoother conditions on all rows.
        Estimated labels ascend by the regression mean at training-average predictors. Fixed
        labels follow supplied order. Retained draws are replication by horizon.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        Probabilities are invalid, predictor rows are incomplete or the training sample cannot
        identify the free coefficients.
    RuntimeError
        Likelihood refinement fails to converge or a prediction exceeds numerical range.

    Sources
    -------
    - Hamilton (1989). A New Approach to the Economic Analysis of Nonstationary Time Series and
      the Business Cycle.
      https://doi.org/10.2307/1912559

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("switching_spec.schema.json"))["examples"][0]
    >>> econ.markov_switching(spec)["terms"]
    ['intercept']
    """
    ...

def memory_test(spec: MemoryTestSpec) -> MemoryTestFit:
    """Estimate fractional memory by log-periodogram regression or local Whittle likelihood.

    Parameters
    ----------
    spec : MemoryTestSpec
        Supply finite regularly spaced levels y, optional consecutive integer periods, method
        gph or local_whittle, the proposed fractional order under the "null" key in (-0.5, 0.5),
        bandwidth as the highest positive Fourier bin below Nyquist, and trim as the number of
        lowest bins skipped. Retain at least three bins with resolved spectral power.

    Returns
    -------
    MemoryTestFit
        Fractional estimate d, bin settings and retained count, asymptotic standard error,
        two-sided normal test against the proposed order and regression standard error for GPH.
        Local Whittle reports boundary optima at ±0.5 with statistic and p_value set to None.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        Dates have gaps, fewer than three eligible bins remain or the retained bins contain
        unresolved power.
    RuntimeError
        The GPH regression or Fourier transform fails numerically.

    Sources
    -------
    - Geweke and Porter-Hudak (1983). The Estimation and Application of Long Memory Time Series
      Models.
      https://doi.org/10.1111/j.1467-9892.1983.tb00371.x
    - Robinson (1995). Gaussian Semiparametric Estimation of Long Range Dependence.
      https://doi.org/10.1214/aos/1176324317

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("memory_test_spec.schema.json"))["examples"][0]
    >>> econ.memory_test(spec)["retained"]
    4
    """
    ...

def mixed_var(spec: MixedVarSpec) -> MixedVarFit:
    """Fit a monthly VAR under exact mixed-frequency releases and nowcast an optional target.

    Parameters
    ----------
    spec : MixedVarSpec
        Supply ordered series with name and aggregation monthly, stock, sum, average or growth.
        Quarterly measurements close in month 3q+2 and growth maps decimal monthly log changes
        with weights (1,2,3,2,1)/3. Releases have unique id, name, month, available day since
        1970-01-01 and finite value. Latest available through cutoff wins. Supply first_month
        through last_month inclusive, initial complete date-major monthly values covering at
        least lags rows at the beginning of this grid, positive lags and horizon, intercept flag
        and parameters. Fixed requires coefficients by equation then optional constant and lag
        blocks plus row-major positive definite covariance. Minnesota takes a MinnesotaPrior
        with fixed scales, own_lag means, positive tightness, nonnegative decay and optional
        positive cross multiplier for independent Litterman instead of conjugate. Supply
        positive draws, unsigned 32-bit seed, optional burn_in (zero), retain_draws (False), and
        optional target with name and eligible month on the grid or forecast path. Observed
        aggregates must have all component months on the grid.

    Returns
    -------
    MixedVarFit
        Monthly conditional means and mapped observations from first_month through last_month
        plus horizon, dated source IDs, ordered Cholesky responses from impact at the first
        forecast month, corresponding aggregate responses, maximum absolute release error,
        optional target nowcast with predictive variance in squared mapped units and empirical
        percentiles and optional posterior paths. Numeric arrays are flat, date-major then
        series, with shock varying fastest for responses. Mapped responses use reference months
        from last_month + 1 through last_month + 1 + horizon, including impact at horizon zero.
        Publication delays do not shift responses. Pre-impact changes contribute zero, and
        ineligible months give None. Saved paths are None when retain_draws is False. Draws
        include parameter, latent and future innovation uncertainty.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        Releases conflict, monthly history is incomplete or the target month is ineligible.
    RuntimeError
        A simulated monthly path fails to reproduce an observed release within tolerance.

    Sources
    -------
    - Schorfheide and Song (2015). Real-Time Forecasting With a Mixed-Frequency VAR.
      https://doi.org/10.1080/07350015.2014.954707
    - Durbin and Koopman (2002). A simple and efficient simulation smoother for state space time
      series analysis.
      https://doi.org/10.1093/biomet/89.3.603

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("mixed_var_spec.schema.json"))["examples"][0]
    >>> econ.mixed_var(spec)["response_months"]
    [3, 4]
    """
    ...

def quantile_factors(spec: QuantileFactorsSpec) -> QuantileFactorsFit:
    """Extract quantile-specific factors and forecast growth at risk.

    Parameters
    ----------
    spec : QuantileFactorsSpec
        Supply panel with unique names, finite chronological values by date and series in
        comparable units, and positive rank below both dimensions. Use strictly increasing
        quantiles in (0,1), solver exact or {smooth: {kernel}} with gaussian, logistic or
        epanechnikov kernel. Set positive iterations, relative tolerance in (0,1), positive
        residual bandwidth in panel units and nonnegative hac_lags below sample length. No
        constant or automatic scaling. Optional covariates are date by series by regressor, with
        shared slopes. Optional block_test specifies replications, block_length in dates and
        unsigned 32-bit seed for a circular paired block bootstrap comparing endpoint loading
        spaces. Optional growth supplies aligned target, positive horizon in periods, alpha
        inside the quantile grid and rearrange for monotone sorting.

    Returns
    -------
    QuantileFactorsFit
        Fits in probability order with normalized scores, loadings, fitted values, conditional
        sandwich errors, rank criteria, PCA spanning diagnostics, convergence, original
        crossings, optional block test and direct growth quantiles, growth at risk and expected
        shortfall. The fit reports nonconvergence at the iteration cap. A block test requires
        converged endpoint and bootstrap fits. Unordered growth forecasts without rearrangement
        suppress tail summaries.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        Quantiles are unordered, the requested rank exceeds panel support or bandwidth and
        bootstrap controls are invalid.
    RuntimeError
        A conditional factor solve is numerically singular.

    Sources
    -------
    - Chen, Dolado and Gonzalo (2021). Quantile Factor Models.
      https://doi.org/10.3982/ECTA15746

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("quantile_factors_spec.schema.json"))["examples"][0]
    >>> econ.quantile_factors(spec)["names"]
    ['x', 'y', 'z']
    """
    ...

def riccati(spec: RiccatiSpec) -> RiccatiFit:
    """Solve the discrete steady-state prediction covariance with a stability check.

    Parameters
    ----------
    spec : RiccatiSpec
        Supply a fixed row-major KalmanSpec system with complete observation rows and positive
        state dimension. Initial covariance starts iteration. Optional cross defaults to zero
        and gives state by measurement Cov(w[t], v[t]) with shocks driving the next transition.
        Set regularization to the nonnegative addition to measurement variance, tolerance to a
        positive relative residual below one and max_iterations to a positive cap. Means,
        offsets and horizon have no effect on steady-state covariance.

    Returns
    -------
    RiccatiFit
        Row-major limiting prior and filtered covariances, filtered and one-step prediction
        gains, innovation covariance, iteration count, relative residual and closed-loop
        spectral radius. Both gains have one row per state and one column per measurement.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        System dimensions disagree, the noise covariance is indefinite or the tolerance lies
        outside (0, 1).
    RuntimeError
        The covariance iteration exhausts its budget or the fixed point fails to stabilize
        prediction errors.

    Sources
    -------
    - Kalman (1960). A New Approach to Linear Filtering and Prediction Problems.
      https://doi.org/10.1115/1.3662552

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("riccati_spec.schema.json"))["examples"][0]
    >>> econ.riccati(spec)["iterations"]
    1
    """
    ...

def sarima(spec: SarimaSpec) -> SarimaFit:
    """Fit or evaluate a multiplicative seasonal ARIMA with optional level regressors and forecast restored levels.

    Parameters
    ----------
    spec : SarimaSpec
        Supply consecutive finite levels y, optional row-wise level regressors x and matching
        future_x rows for each forecast, a positive horizon, a prediction level in (0,1), and a
        nonempty orders list. Omit both regressor matrices or leave both empty for a univariate
        model. Each order specifies p, d, q and seasonal_p, seasonal_d, seasonal_q. Require
        distinct candidates sharing d from 0 through 2 and seasonal_d of 0 or 1. The sum of p,
        q, seasonal_p and seasonal_q cannot exceed 32 per candidate. Use period 1 for ordinary
        models or an integer at least 2 for seasonal terms. Select method css (conditional least
        squares with earlier shocks zero), exact (stationary Gaussian likelihood after
        differencing) or css_exact (conditional start followed by exact likelihood), term none,
        intercept (equation constant) or drift (mean after one difference), search grid or
        stepwise starting with the first successful order, and criterion aic, aicc, bic or hq.
        Optional fixed supplies increasing-lag ar, positive-sign ma, seasonal_ar and seasonal_ma
        factors, regression slopes, constant in term convention and positive innovation variance
        for one order. Optional differencing treats the common ordinary and seasonal orders as
        upper bounds (at least one positive), excluding fixed fits. Supply Bartlett bandwidth
        below each tested sample length, simulation count simulations and a 32-bit unsigned
        seed. A positive seasonal bound uses a 5% joint HEGY test (period 2 to 12, at least 19
        simulations), followed by 5% level KPSS tests up to the ordinary bound. The tests
        operate on regression residuals.

    Returns
    -------
    SarimaFit
        Selected order, coefficients and expanded polynomials, conditional regression
        uncertainty, aligned one-step innovations and variances starting at zero-based start,
        likelihood, information criteria, candidate diagnostics and forecast means, variances
        and Gaussian pointwise limits in original units. Intervals condition on fixed
        coefficients and future regressors. Ties favor the earlier order. Rejected candidates
        carry failure reasons. The seasonal_test and ordinary_tests fields report the selection
        statistics when requested.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        Orders are incompatible, regressors do not align or no candidate has admissible roots
        and a defined score.
    RuntimeError
        The joint seasonal test statistic cannot be computed.

    Sources
    -------
    - Hyndman and Athanasopoulos (2021). Forecasting: Principles and Practice.
      https://otexts.com/fpp3/arima.html
    - Hyndman and Khandakar (2008). Automatic Time Series Forecasting: The forecast Package for
      R.
      https://www.jstatsoft.org/article/view/v027i03

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("sarima_spec.schema.json"))["examples"][0]
    >>> econ.sarima(spec)["start"]
    0
    """
    ...

def seasonal_adjustment(spec: SeasonalSpec) -> SeasonalFit:
    """Adjust a complete monthly or quarterly series using regression with SARIMA errors and X-11 moving averages or canonical SEATS extraction.

    Parameters
    ----------
    spec : SeasonalSpec
        Supply at least four years of finite consecutive levels y (five for revision analysis,
        at most 120,000 rows), Gregorian start_year from 1600 through 9999 and one-based
        start_period, period 4 or 12, method x11 or seats, transform additive, log (positive
        levels) or auto (Jacobian-adjusted likelihood), and horizon in periods. Set estimation
        css, exact or css_exact, term none, intercept or drift, search grid or stepwise and
        criterion aic, aicc, bic or hq. Supply SARIMA orders or an empty list for automatic
        airline-family candidates. Optional fixed supplies positive-sign MA parameters, slopes,
        constant and variance for one order. Optional calendar enables trading_days (six Sunday
        contrasts), leap_year and easter_days from 1 to 25 before Easter. List interventions by
        year, period and kind additive_outlier, level_shift or temporary_change with decay in
        (0,1) for temporary changes only. Optional detect supplies positive threshold, limit and
        decay for iterative outlier screening. Set revise True to refit without the final year.
        Optional differencing treats the common ordinary and seasonal orders as upper bounds (at
        least one positive), excluding fixed fits. Supply Bartlett bandwidth below each tested
        sample length, simulation count simulations and a 32-bit unsigned seed. A positive
        seasonal bound uses a 5% joint HEGY test (period 2 to 12, at least 19 simulations),
        followed by 5% level KPSS tests up to the ordinary bound. The tests operate on
        regression residuals. For method x11, omit x11 for symmetric 3-by-5 seasonal and
        Henderson trend filters (5 quarterly or 13 monthly) without irregular downweighting.
        Otherwise set asymmetric to select one-sided endpoint weights, optional seasonal_span
        (3, 5 or 9) and trend_span (5 or 7 quarterly, 9, 13 or 23 monthly). Omitted spans use
        moving seasonality and irregular-to-cycle ratios. Optional sigma supplies increasing
        positive lower and upper thresholds for downweighting extremes. SEATS requires a model
        admitting canonical signal extraction.

    Returns
    -------
    SeasonalFit
        Fitted SARIMA and selection details, dated effects and preadjusted series, chronological
        forecasts and backcasts, actual method and components on the original scale. Logs use
        multiplicative factors and median predictions. Calendar and seasonality are removed from
        adjusted values. Revision differences use full minus earlier adjusted values. Failed
        extraction returns a diagnostic without substituted components. X-11 diagnostics give
        actual spans, selection ratios and observation weights.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The date grid is invalid, the series is too short or the regressors cannot identify the
        requested model.
    RuntimeError
        No eligible transformation remains or prediction overflows or underflows.

    Sources
    -------
    - U.S. Census Bureau (2017). X-13ARIMA-SEATS Reference Manual.
      https://www.census.gov/library/working-papers/2017/adrm/docx13ashtml.html

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("seasonal_spec.schema.json"))["examples"][0]
    >>> econ.seasonal_adjustment(spec)["method"]
    'x11'
    """
    ...

def seasonal_reconstruction(spec: SeasonalReconstructionSpec) -> SeasonalComponents:
    """Recombine aligned trend, seasonal, irregular and optional calendar components.

    Parameters
    ----------
    spec : SeasonalReconstructionSpec
        Supply scale additive or multiplicative and nonempty aligned finite arrays trend,
        seasonal and irregular. Omit calendar for zeros under addition or ones under
        multiplication. Additive components use level units. Multiplicative trend uses positive
        levels and all other components are positive factors.

    Returns
    -------
    SeasonalComponents
        Components, reconstructed original values and adjusted levels combining trend and
        irregular alone, all in input date order.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The arrays are empty, nonfinite or misaligned, or any multiplicative component is
        nonpositive.
    RuntimeError
        The reconstructed original or adjusted series exceeds representable levels.

    Sources
    -------
    - U.S. Census Bureau (2017). X-13ARIMA-SEATS Reference Manual.
      https://www.census.gov/library/working-papers/2017/adrm/docx13ashtml.html

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("seasonal_reconstruction_spec.schema.json"))["examples"][0]
    >>> econ.seasonal_reconstruction(spec)["adjusted"]
    [19.0]
    """
    ...

def simulation_smoother(spec: SimulationSmootherSpec) -> SimulationSmootherFit:
    """Draw complete conditional Gaussian state paths with the Durbin–Koopman simulation smoother.

    Parameters
    ----------
    spec : SimulationSmootherSpec
        Supply model in LinearStateSpec layout with an explicit, stationary, large-variance or
        exact diffuse start, finite measurements including placeholders for missing cells, an
        observed mask in the same order and optional time-varying loadings. Every diffuse
        coordinate must be identified by the observed sample. Matrices use row-major order.
        Conditional paths cover the sample only. Supply sampling with positive chains, positive
        draws per chain, nonnegative burn_in, positive thin, unsigned 32-bit seed and retain for
        storing individual paths. Each stream uses a zero-based chain identifier.

    Returns
    -------
    SimulationSmootherFit
        Exact smoothed means and same-date covariance blocks, draw moments in date then state
        order, lag-one covariance blocks ordered current state then previous state, chain
        diagnostics and optional paths in chain then draw order. Batch means give Monte Carlo
        errors and effective sample sizes. Undefined diagnostics are None. A single pooled draw
        leaves lag_covariance unavailable.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The initial effects remain unidentified, the noise covariance cannot be factored or the
        sampling schedule is empty.
    RuntimeError
        A conditional smoothing solve fails numerically.

    Sources
    -------
    - Durbin and Koopman (2002). A simple and efficient simulation smoother for state space time
      series analysis.
      https://doi.org/10.1093/biomet/89.3.603
    - Jarociński (2015). A note on implementing the Durbin and Koopman simulation smoother.
      https://doi.org/10.1016/j.csda.2015.05.001

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("simulation_smoother_spec.schema.json"))["examples"][0]
    >>> econ.simulation_smoother(spec)["states"]
    1
    """
    ...

def smooth_transition(spec: SmoothTransitionSpec) -> SmoothTransitionFit:
    """Fit a profiled smooth-transition autoregression and run third-order linearity and family-selection tests.

    Parameters
    ----------
    spec : SmoothTransitionSpec
        Supply consecutive finite levels y, positive autoregressive order lags, and either a
        full-length external driver or a positive self-exciting delay (default one when driver
        is absent). Choose family lstr1, lstr2, estr or auto (default), which selects
        exponential when the conditional quadratic test has the smallest probability and
        single-location logistic otherwise. The grid setting specifies the initial number of
        speed and location nodes per axis (default seven, 3 to 20). Speed is dimensionless and
        the transition uses the driver sample standard deviation. Optional forecast supplies
        horizon periods, at least two bootstrap paths (draws), an integer seed from zero through
        2**53 - 1 and central level in (0, 1) (default 0.95). For an external driver supply
        forecast.future_driver with one finite value per forecast period. Omit for self-exciting
        models. Leave future_x empty. Forecast paths hold fitted parameters and any supplied
        future driver fixed, drawing centered residuals from a single pool.

    Returns
    -------
    SmoothTransitionFit
        Regime coefficients ordered by intercept and newest lag first, driver locations in input
        units, speed, weights, fitted levels, residuals, linearity and sequential tests,
        numerical diagnostics and optional recursive bootstrap forecast bands. Model selection
        uses the common fitted rows. The recommended family is reported separately from the
        fitted family.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The driver and delay conflict, transition values lack variation or the auxiliary design
        is singular.
    RuntimeError
        The profile refinement fails to converge or the recursive forecast overflows.

    Sources
    -------
    - Teräsvirta (1994). Specification, Estimation, and Evaluation of Smooth Transition
      Autoregressive Models.
      https://doi.org/10.1080/01621459.1994.10476462

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("smooth_transition_spec.schema.json"))["examples"][0]
    >>> econ.smooth_transition(spec)["terms"]
    ['intercept', 'lag_1']
    """
    ...

def static_factors(spec: StaticFactorSpec) -> StaticFactorFit:
    """Extract block principal components with rank diagnostics and optional panel forecasts.

    Parameters
    ----------
    spec : StaticFactorSpec
        Supply complete finite chronological rows x, distinct names in column order and a
        standardize flag for sample scaling after centering. Partition zero-based columns into
        blocks. Each cap is positive and cannot exceed the block width or the number of dates
        minus one. Use method fixed with a positive rank up to cap, bai_ng1, bai_ng2, bai_ng3,
        eigen_ratio, growth_ratio or onatski. The last three need respectively one, two or five
        positive eigenvalues beyond cap. Optional forecast takes positive VAR lags and horizon,
        interval level in (0, 1) and optional bootstrap with unsigned 32-bit seed, at least two
        draws and positive block_length in residual dates. Omit bootstrap for Gaussian bands.

    Returns
    -------
    StaticFactorFit
        Ranks and spectra by block, scores by date, original-unit loadings by series,
        reconstructed levels and residuals. Optional forecasts include pointwise intervals and
        recursive panel responses from impact through horizon, ordered by step, series and
        factor.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        Blocks omit or repeat columns, the retained rank splits tied axes or bootstrap settings
        are invalid.
    RuntimeError
        The reconstruction or forecast exceeds numerical range.

    Sources
    -------
    - Bai and Ng (2002). Determining the Number of Factors in Approximate Factor Models.
      https://doi.org/10.1111/1468-0262.00273

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("static_factor_spec.schema.json"))["examples"][0]
    >>> econ.static_factors(spec)["block_ranks"]
    [1]
    """
    ...

def stochastic_volatility(spec: StochasticVolatilitySpec) -> StochasticVolatilityFit:
    """Fit stationary Gaussian or Student-t stochastic volatility with leverage and simulate future shocks.

    Parameters
    ----------
    spec : StochasticVolatilitySpec
        Supply finite centered residuals y in consistent units, a nonnegative prediction horizon
        and sampling controls for positive chains, positive draws per chain, nonnegative
        burn_in, positive thinning interval thin, unsigned 32-bit seed and a retain flag to keep
        individual paths. Give prior centers mean of log variance, persistence in (-1,1),
        positive sigma of log variance shocks, leverage in (-1,1) between the Gaussian return
        driver and next volatility shock, and optional nu above two for unit-variance Student-t
        returns. Prior widths are independent normal standard deviations on mean, Fisher
        persistence, log sigma, Fisher leverage and optionally log(nu minus two). Use zero to
        hold a coordinate fixed.

    Returns
    -------
    StochasticVolatilityFit
        Parameter, latent log variance, conditional variance and predictive moments,
        standardized residuals and lag-one diagnostics. Retained rows run by chain then draw
        with parameters in prior order, log variance by date and future returns by horizon.
        Chain summaries give proposal failures. Batch-mean Monte Carlo errors, effective sample
        sizes and classical between-chain diagnostics are None when unavailable.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        Observations are empty or nonfinite, prior widths are incompatible with the shock law or
        the chain schedule is invalid.
    RuntimeError
        The log likelihood exceeds numerical range.

    Sources
    -------
    - Kim, Shephard and Chib (1998). Stochastic Volatility: Likelihood Inference and Comparison
      with ARCH Models.
      https://doi.org/10.1111/1467-937X.00050

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("stochastic_volatility_spec.schema.json"))["examples"][0]
    >>> econ.stochastic_volatility(spec)["parameters"]
    ['mean', 'persistence', 'sigma', 'leverage']
    """
    ...

def threshold_test(spec: ThresholdTestSpec) -> ThresholdTestFit:
    """Fit a trimmed threshold regression or SETAR and test linearity over every admissible split.

    Parameters
    ----------
    spec : ThresholdTestSpec
        Supply model with consecutive finite levels y, exogenous names and flat row-major x
        (both empty without predictors), nonnegative lag count lags, trim in (0, 0.5), and
        either a full-length driver with empty delays or distinct positive SETAR delays without
        driver. The intercept is automatic. Supply positive replications and an integer seed
        from zero through 2**53 - 1. Set the Hansen confidence level in (0, 1), default 0.95.
        Optional positive bandwidth in driver units enables Gaussian-kernel variance scaling.
        Omit for constant variance in the confidence set. Optional forecast requests horizon
        periods of recursive predictions with at least two bootstrap paths (draws), seed and
        central level in (0, 1) (default 0.95). With an external driver supply
        forecast.future_driver with one finite value per forecast period, otherwise omit it.
        Supply forecast.future_x as finite row-major predictor values in names order for each
        horizon, empty without predictors. Forecast paths hold fitted parameters and supplied
        drivers fixed and draw centered residuals from the active regime.

    Returns
    -------
    ThresholdTestFit
        Least-squares fit on the common lag and delay sample, residuals, robust supremum LM and
        Wald tests with Gaussian multiplier probabilities, and the inverted profile
        likelihood-ratio confidence set conditional on the selected delay. Low states include
        the cutoff. The profile preserves disconnected accepted cells. Forecasts use fixed
        parameters and centered regime residual draws.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        Trimming leaves no valid split, the residual variance is unidentified or the future
        predictor rows are incomplete.
    RuntimeError
        The profile likelihood ratio or recursive forecast overflows.

    Sources
    -------
    - Hansen (1996). Inference When a Nuisance Parameter Is Not Identified under the Null
      Hypothesis.
      https://users.ssc.wisc.edu/~behansen/papers/ecnmt_96.html
    - Hansen (2000). Sample Splitting and Threshold Estimation.
      https://doi.org/10.1111/1468-0262.00124

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("threshold_test_spec.schema.json"))["examples"][0]
    >>> econ.threshold_test(spec)["n_obs"]
    8
    """
    ...

def tvp_var(spec: TvpVarSpec) -> TvpVarFit:
    """Estimate a time-varying parameter VAR with optional stochastic covariance.

    Parameters
    ----------
    spec : TvpVarSpec
        Supply model names in shock order, positive lags and horizon, intercept flag, and finite
        x flattened by date then series. The first rows, counted by training, initialize OLS
        slopes and innovation covariance. Set coefficients to None for fixed training slopes or
        supply positive initial_sd and innovation_sd for Gaussian random walks in coefficient
        units. Set volatility to None for fixed covariance or supply log-variance persistence in
        (-1, 1), positive sigma and optional loading_drift with the same two scales for
        recursive loadings. An optional integer innovation_df above the block dimension plus one
        estimates random-walk covariance under an inverse-Wishart prior. An optional integer
        sigma_df above two estimates log variance shock variances. Omit or set these degrees to
        None to fix variances at the squared scales. Supply strictly increasing zero-based
        response_dates from training through the last row (empty skips responses), stability
        all, terminal or every_date, unsigned 32-bit seed, nonnegative burn_in, positive thin
        and draws, and retain_draws for paths.

    Returns
    -------
    TvpVarFit
        Training parameters, smoothed posterior means by date, posterior state innovation
        covariances, stability frequencies, recursive responses and FEVD at requested dates,
        conditional forecasts with terminal parameters frozen, predictive summaries with future
        shocks and state variation, retention counts and optional paths. Response axes are
        horizon from zero, response and shock. Variance shares use the same axes starting at
        step one. Selection filters whole post-training draws and leaves simulated future paths
        unrestricted.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        Training data are rank deficient, response dates lie outside the post-training sample or
        stability selection rejects every path.
    RuntimeError
        A state covariance factorization or innovation simulation fails numerically.

    Sources
    -------
    - Primiceri (2005). Time Varying Structural Vector Autoregressions and Monetary Policy.
      https://doi.org/10.1111/j.1467-937X.2005.00353.x
    - Del Negro and Primiceri (2015). Time Varying Structural Vector Autoregressions and Monetary
      Policy: A Corrigendum.
      https://doi.org/10.1093/restud/rdv024

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("tvp_var_spec.schema.json"))["examples"][0]
    >>> econ.tvp_var(spec)["n_obs"]
    3
    """
    ...

def vintage_bridge(spec: VintageBridgeSpec) -> VintageBridgeFit:
    """Estimate a quarterly target from lagged monthly indicators visible at one publication cutoff.

    Parameters
    ----------
    spec : VintageBridgeSpec
        Place the unpublished quarterly target first in series, followed by monthly indicators.
        Supply releases with publication days since 1970-01-01, inclusive cutoff, first_month
        and closing month (2 modulo 3). Set one nonnegative lag in months per indicator in lags.
        Enable interpolate for internal gaps between observations visible by cutoff. Set carry
        to the maximum trailing months to fill. Use nonnegative ridge on squared slopes only and
        min_history of at least three matched quarters per indicator. Use consistent units per
        series.

    Returns
    -------
    VintageBridgeFit
        Monthly source IDs in row order, interpolation and carry dates, training quarters,
        fitted coefficients, exclusions and the median estimate in target units, None without
        eligible equations. Interpolation can use a later observation within the chosen vintage.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported Python object.
    ValueError
        The target has already been released, publications are ambiguous or the lags extend
        outside the monthly grid.
    RuntimeError
        Interpolation or a bridge prediction exceeds numerical range.

    Sources
    -------
    - Angelini et al. (2008). Short-term forecasts of euro area GDP growth.
      https://www.ecb.europa.eu/pub/pdf/scpwps/ecbwp949.pdf

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("vintage_bridge_spec.schema.json"))["examples"][0]
    >>> econ.vintage_bridge(spec)["names"]
    ['output', 'orders', 'survey']
    """
    ...
