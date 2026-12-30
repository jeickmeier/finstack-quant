"""Shock responses, mixed-frequency estimation and multivariate forecasts.

>>> import json
>>> from finstack_quant import econ
>>> spec = json.loads(econ.schema.get("threshold_spec.schema.json"))["examples"][0]
>>> econ.threshold(spec)["counts"]
[4, 4]
"""

from __future__ import annotations

from typing import NotRequired, TypedDict

from finstack_quant.core.math.stats import MatrixInput

from finstack_quant.core.table import ArrowTable

from finstack_quant.econ._results import RegimeFit
from finstack_quant._wire.econ import (
    BvarFit,
    BvarSpec,
    DccFit,
    DccSpec,
    DynamicFactorFit,
    DynamicFactorSpec,
    DynamicRegressionFit,
    DynamicRegressionSpec,
    EcmFit,
    EcmSpec,
    FactorNowcastFit,
    FactorNowcastSpec,
    LocalProjectionSpec,
    NewsFit,
    NewsSpec,
    PanelProjectionSpec,
    ProjectionFit,
    RegimeSpec,
    ThresholdFit,
    ThresholdSpec,
    VarSpec,
    VecmFit,
    VecmSpec,
)

class _BvarRows(TypedDict):
    """Python matrix form of BvarSpec, with the same prior and simulation fields."""

    model: VarSpec
    x: MatrixInput | list[float]
    own_lag: list[float]
    tightness: list[float]
    decay: float
    draws: int
    seed: int
    scales: NotRequired[list[float] | None]
    actuals: NotRequired[MatrixInput | list[float] | None]
    retain_draws: NotRequired[bool]

def bvar(spec: BvarSpec | _BvarRows) -> BvarFit:
    """Forecast a vector autoregression with conjugate shrinkage and posterior simulation.

    Parameters
    ----------
    spec : BvarSpec or dictionary with matrix inputs
        Pass finite, consecutive training observations in ``x``, oldest row first. Use nested
        rows, a two-dimensional numeric array, a DataFrame or the flat row-major wire list.
        Supply one column per series in ``model.names`` order, with named columns matching
        that order. Set the intercept flag, positive lag count and positive horizon H in periods. Give
        one first own-lag prior mean per series in ``own_lag``, a nonempty grid of positive
        ``tightness`` multipliers and nonnegative lag decay. Omit ``scales`` to estimate innovation
        standard deviations from training AR(1) residuals, or give positive scales in series units.
        Supply an unsigned 32-bit seed and at least two draws. Set ``retain_draws`` to keep paths
        (default ``False``). Optional ``actuals`` contains H subsequent rows in the same
        series order for scoring only. It accepts the same input formats as ``x``.

    Returns
    -------
    BvarFit
        Posterior moments at the first evidence-maximizing tightness, stability counts, optional
        draws, horizon-major forecasts and 10th, 50th and 90th percentiles in series units. Mean
        cells are ``None`` from posterior degrees of freedom minus series count plus one onward.
        See ``forecast_unavailable`` for the reason at each unsupported step. Quantiles, retained
        paths and optional holdout log score and coverage remain available. Use
        ``finstack_quant.reporting.tables.forecast_grid(result)`` to view means by step and series.

    Raises
    ------
    TypeError
        The specification is not a dictionary, a matrix contains nonnumeric cells or
        another field cannot be serialized.
    ValueError
        Training rows do not exceed the lag count, dimensions, column order or priors are invalid, a scale
        estimate degenerates or the simulation exceeds its budget.
    RuntimeError
        Posterior factorization, predictive simulation or scoring fails numerically.

    Sources
    -------
    - Litterman (1986). Forecasting With Bayesian Vector Autoregressions—Five Years of
      Experience.
      https://doi.org/10.1080/07350015.1986.10509491
    - Bank of England. BVAR framework.
      https://bank-of-england.github.io/bvar/methods/bvar_framework/

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("bvar_spec.schema.json"))["examples"][0]
    >>> result = econ.bvar(spec)
    >>> result["draws"]
    []
    """
    ...

def dcc(spec: DccSpec) -> DccFit:
    """Forecast conditional covariance using fitted volatility margins and constant or dynamic correlation.

    Parameters
    ----------
    spec : DccSpec
        Give distinct asset names, a frequency label and a row of finite simple decimal returns in
        name order for each consecutive integer period. Use at least two assets. Apply the same
        ``marginal`` settings separately to each asset. Set ``constant`` for CCC or ``corrected``
        for Aielli's DCC. Both default to ``False`` and are mutually exclusive. In ``forecast``,
        specify a positive horizon in observation periods, an unsigned 32-bit seed and at least two
        simulations (default 999). The exact one-step result uses zero paths. Longer horizons
        require Gaussian margins. Optional ``evaluation`` reserves a positive trailing ``holdout``
        count and sets EWMA decay in (0, 1). Keep at least 12 training rows and more rows than
        assets.

    Returns
    -------
    DccFit
        Margins, persistence, target matrix, training history, forecasts and optional one-step
        holdout scores. Matrices are row-major. Covariances use squared decimal returns without
        annualization. Holdout observations update states only after scoring and do not enter
        parameter estimation or initialization.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        The return panel, horizon, margins, holdout or correlation settings are incompatible,
        required matrices lack positive definiteness or the workload is excessive.
    RuntimeError
        Volatility or correlation estimation fails to find a feasible optimum.

    Sources
    -------
    - Engle (2002). Dynamic Conditional Correlation: A Simple Class of Multivariate Generalized
      Autoregressive Conditional Heteroskedasticity Models.
      https://doi.org/10.1198/073500102288618487
    - Aielli (2013). Dynamic Conditional Correlation: On Properties and Estimation.
      https://doi.org/10.1080/07350015.2013.771027

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("dcc_spec.schema.json"))["examples"][0]
    >>> result = econ.dcc(spec)
    >>> result["paths"]
    0
    """
    ...

def dynamic_factor(spec: DynamicFactorSpec) -> DynamicFactorFit:
    """Estimate monthly latent factors from staggered monthly and quarterly releases.

    Parameters
    ----------
    spec : DynamicFactorSpec
        Supply ordered series with distinct names and aggregation monthly, stock, sum, average or
        growth. Quarterly observations use month 3q + 2 for quarter q. Growth uses unannualized
        decimal log changes. Include pending months on the inclusive ``first_month`` to
        ``last_month`` grid of at least three months. Each release has a unique ID, series name,
        month, finite value and publication day ``available`` since 1970-01-01. The latest release
        through the inclusive cutoff wins. Require a positive factor count below the monthly
        indicator count, at least ``factors + 2`` visible cells per series, positive
        ``max_iterations`` and relative likelihood tolerance in (0, 1).

    Returns
    -------
    DynamicFactorFit
        Loadings, persistence, residual variances and monthly filtered and smoothed states at the
        selected vintage. The flat ``source_ids`` array follows month then series order, with
        ``None`` for missing cells. Smoothing uses later observations visible at the cutoff.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        A release ID or dated revision repeats, a series or quarter end is invalid, the grid or
        rank lacks support, or a visible series is constant.
    RuntimeError
        EM exhausts its iteration budget or the measurement variance is numerically unresolved.

    Sources
    -------
    - Bańbura and Modugno (2014). Maximum likelihood estimation of factor models on datasets with
      arbitrary pattern of missing data.
      https://doi.org/10.1002/jae.2306
    - Mariano and Murasawa (2003). A new coincident index of business cycles based on monthly and
      quarterly series.
      https://doi.org/10.1002/jae.695

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("dynamic_factor_spec.schema.json"))["examples"][0]
    >>> result = econ.dynamic_factor(spec)
    >>> result["names"]
    ['orders', 'survey', 'output']
    """
    ...

def dynamic_regression(spec: DynamicRegressionSpec) -> DynamicRegressionFit:
    """Estimate changing factor exposures with random-walk coefficients.

    Parameters
    ----------
    spec : DynamicRegressionSpec
        Supply one ``y`` per consecutive period, oldest first. ``None`` skips the update. Flatten known
        finite ``x`` by date in ``names`` order, including missing-response dates. Supply a
        constant explicitly for an intercept. Give one initial mean and nonnegative process
        variance per coefficient, a flat row-major positive semidefinite initial covariance and a
        positive measurement variance in squared response units. Omit ``train_rows`` to use these
        variances or give a prefix length to estimate them by likelihood. Zero process variance
        fixes the latent coefficient over time, though its estimate may update. Positive starts
        allow an optimum at zero.

    Returns
    -------
    DynamicRegressionFit
        Filtered and retrospective smoothed exposures, one-step predictions in response units and
        predictive variances including measurement noise. Estimated variances remain fixed after
        training.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        The design, priors or variances are invalid, or variance fitting has over 31 changing
        terms, insufficient observed rows or unidentified effects.
    RuntimeError
        The variance optimum or a forecast variance cannot be resolved.

    Sources
    -------
    - Kalman (1960). A New Approach to Linear Filtering and Prediction Problems.
      https://doi.org/10.1115/1.3662552

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("dynamic_regression_spec.schema.json"))["examples"][0]
    >>> result = econ.dynamic_regression(spec)
    >>> result["iterations"] is None
    True
    """
    ...

def ecm(spec: EcmSpec) -> EcmFit:
    """Estimate error correction around a fitted pairwise long-run relationship.

    Parameters
    ----------
    spec : EcmSpec
        Align finite dependent levels ``y`` and hedge levels ``x`` on equally spaced consecutive
        dates, oldest first. Use ``relation.regression`` of constant or trend and set
        ``relation.lags`` for the residual unit-root test. Separately set ``lags`` to the
        nonnegative number q of past changes of each series, requiring more than 3q + 4 pairs.
        Supply one future hedge level per step in ``future_x`` in the original units or an empty
        list for estimation only. Conditional forecasts assume weak exogeneity of the hedge.

    Returns
    -------
    EcmFit
        Fitted relation, adjustment speed, impact of the current hedge change, lagged responses and
        conditional level forecasts. Forecasts are ``None`` with a reason in ``unavailable`` if the
        5% Engle–Granger test fails to reject no cointegration or adjustment is unstable.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        The history or scenario is invalid, the relation has no intercept, lag support is
        insufficient or the design lacks rank.
    RuntimeError
        The stability calculation or recursive level forecast fails numerically.

    Sources
    -------
    - Engle and Granger (1987). Co-Integration and Error Correction: Representation, Estimation,
      and Testing.
      https://doi.org/10.2307/1913236

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("ecm_spec.schema.json"))["examples"][0]
    >>> result = econ.ecm(spec)
    >>> result["unavailable"] is None
    True
    """
    ...

def factor_nowcast(spec: FactorNowcastSpec) -> FactorNowcastFit:
    """Estimate a target from the information available at a supplied cutoff.

    Parameters
    ----------
    spec : FactorNowcastSpec
        Use a ``dynamic_factor`` specification as ``model`` with the pending period included. Give
        the exact declared series name as ``target`` and its reference ``month`` within the grid,
        using month 3q + 2 for quarter q. The inclusive ``model.cutoff`` is a publication day since
        1970-01-01.

    Returns
    -------
    FactorNowcastFit
        Target estimate and conditional variance in original and squared units, plus the fitted
        model. If already published by the cutoff, the target uses its observed value with zero
        variance and the release ID in ``observed_id``. Otherwise that ID is ``None``.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        The model has invalid releases or insufficient support, the target is unknown, or the month
        is outside the grid or incompatible with its aggregation.
    RuntimeError
        Factor fitting fails to converge or the conditional variance cannot be resolved.

    Sources
    -------
    - Giannone, Reichlin and Small (2008). Nowcasting: The real-time informational content of
      macroeconomic data.
      https://doi.org/10.1016/j.jmoneco.2008.05.010

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("factor_nowcast_spec.schema.json"))["examples"][0]
    >>> result = econ.factor_nowcast(spec)
    >>> result["observed_id"] is None
    True
    """
    ...

def local_projection(spec: LocalProjectionSpec) -> ProjectionFit:
    """Estimate responses at successive horizons after a dated shock.

    Parameters
    ----------
    spec : LocalProjectionSpec
        Give one row per observed integer period in any order, using consistent units throughout.
        Each row needs a finite shock and outcome. Keep predetermined controls in the same order,
        excluding intercept and automatic lags. Supply an instrument for every row for IV or omit
        throughout. Optional current states on every row split responses by the preceding period’s
        state. In the nested ``spec``, choose distinct nonnegative calendar horizons, past shock
        and outcome lag count, level in (0, 1) and Bartlett bandwidth below row count. Set
        ``cumulative`` to sum outcome increments from impact through each horizon. Gaps exclude
        incomplete paths. For simultaneous bands, request circular bootstrap blocks longer than
        every horizon with at least two draws.
        Keep blocks at most half the date range and level at most B / (B + 1) for B draws.

    Returns
    -------
    ProjectionFit
        Responses in outcome units per unit shock, conditional on the controls. Each horizon and
        state reports retained rows and pointwise inference. Unsupported estimates and bands carry
        reasons. Failure of joint support preserves marginal results.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Periods repeat, data columns are inconsistent, or horizon, lag, confidence or bootstrap
        settings are invalid.
    RuntimeError
        The cumulative outcome or a simultaneous confidence bound overflows.

    Sources
    -------
    - Jordà (2005). Estimation and Inference of Impulse Responses by Local Projections.
      https://doi.org/10.1257/0002828053828518

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("local_projection_spec.schema.json"))["examples"][0]
    >>> result = econ.local_projection(spec)
    >>> result["responses"][0]["horizon"]
    0
    """
    ...

def news(spec: NewsSpec) -> NewsFit:
    """Explain a factor nowcast revision between two vintages.

    Parameters
    ----------
    spec : NewsSpec
        Give a ``nowcast`` request containing the target, reference month, archive and current
        cutoff. Set ``previous_cutoff`` to a strictly earlier day since 1970-01-01. Both inclusive
        cutoffs must support factor estimation on the same archive.

    Returns
    -------
    NewsFit
        Prior and current estimates, revisions at fixed parameters, news from newly visible
        observations and the remaining refit effect in target units. Contributions follow reference
        month then series order.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Cutoffs are reversed or equal, the target or archive is invalid, or either vintage lacks
        enough observations.
    RuntimeError
        Factor estimation fails to converge or the contributions cannot be reconciled numerically.

    Sources
    -------
    - Bańbura and Modugno (2014). Maximum likelihood estimation of factor models on datasets with
      arbitrary pattern of missing data.
      https://doi.org/10.1002/jae.2306

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("news_spec.schema.json"))["examples"][0]
    >>> result = econ.news(spec)
    >>> result["contributions"][0]["previous_id"]
    'orders-12'
    """
    ...

def panel_projection(spec: PanelProjectionSpec) -> ProjectionFit:
    """Estimate responses to shocks across issuers with fixed effects.

    Parameters
    ----------
    spec : PanelProjectionSpec
        Supply one integer code in ``entities`` for each input row. Use unique entity-period pairs
        in any order and consistent units across issuers. Each row needs a finite shock and
        outcome. Keep predetermined controls in the same order, excluding intercept and automatic
        lags. Supply an instrument for every row for IV or omit throughout. Optional current states
        on every row split responses by the preceding period’s state. In the nested ``spec``,
        choose distinct nonnegative calendar horizons, past shock and outcome lag count, level in
        (0, 1) and Bartlett bandwidth below row count. Set ``cumulative`` to sum outcome increments
        from impact through each horizon. Gaps exclude incomplete paths. For simultaneous bands,
        request circular bootstrap blocks longer than every horizon with at least two draws.
        Keep blocks at most half the date range and level at most B / (B + 1) for B draws.

    Returns
    -------
    ProjectionFit
        Issuer fixed-effects responses in outcome units per unit shock. Scores are pooled by date
        before HAC estimation. Each horizon and state reports retained rows and pointwise
        inference. Unsupported estimates and bands carry reasons. Failure of joint support
        preserves marginal results.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Entity codes are misaligned, entity-period keys repeat, data columns are inconsistent, or
        horizon, lag, confidence or bootstrap settings are invalid.
    RuntimeError
        The cumulative outcome or a simultaneous confidence bound overflows.

    Sources
    -------
    - Driscoll and Kraay (1998). Consistent Covariance Matrix Estimation with Spatially Dependent
      Panel Data.
      https://doi.org/10.1162/003465398557825

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("panel_projection_spec.schema.json"))["examples"][0]
    >>> result = econ.panel_projection(spec)
    >>> result["responses"][0]["horizon"]
    0
    """
    ...

def regime(spec: RegimeSpec) -> RegimeFit:
    """Fit a two-state Markov switching regression with changing means and variances.

    Parameters
    ----------
    spec : RegimeSpec
        Supply consecutive finite outcomes ``y``, oldest first, and flatten known ``x`` by date in
        ``names`` order including initial lag dates. Exclude the automatic intercept and outcome
        lags. Use empty names and predictors for a pure autoregression, with zero lags for an
        intercept alone. For p predictors plus lags combined (at most 13), ``train_rows`` includes
        lag history and must leave between ``max(8, 2*p + 6)`` and 100,000 training observations
        after lags.

    Returns
    -------
    RegimeFit
        State coefficients, conditional variances, transitions and expected durations in periods.
        States are ordered by increasing mean at training-average predictors, breaking ties by
        variance. After training, predicted and filtered probabilities update with parameters
        fixed. Smoothed probabilities use all observations, including the holdout.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Predictors are misaligned, training support is insufficient, a training column is constant
        or the slope or row limit is exceeded.
    RuntimeError
        The switching likelihood has no resolved optimum or the probability recursion fails
        numerically.

    Sources
    -------
    - Hamilton (1989). A New Approach to the Economic Analysis of Nonstationary Time Series and
      the Business Cycle.
      https://doi.org/10.2307/1912559

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("regime_spec.schema.json"))["examples"][0]
    >>> result = econ.regime(spec)
    >>> result.first
    0
    """
    ...

def threshold(spec: ThresholdSpec) -> ThresholdFit:
    """Fit a threshold regression by searching admissible sample splits.

    Parameters
    ----------
    spec : ThresholdSpec
        Supply consecutive finite ``y``, oldest first, and flat row-major ``x`` including lag
        history in ``names`` order. Exclude the automatic intercept and outcome lags. Use empty
        predictors and names without controls. Set ``lags`` to zero for static regression or a
        positive autoregressive order. Supply either a full-length finite external driver with
        empty delays or distinct positive outcome delays without a driver. Set ``trim`` strictly
        between zero and one half for the minimum fitted fraction in each regime.

    Returns
    -------
    ThresholdFit
        Minimum-loss cutoff in driver units, selected delay (``None`` for an external driver),
        lower and upper coefficients, counts and residual sum of squares. State zero covers values
        at or below the cutoff and one covers values above it.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Driver and delay choices conflict, trimming is invalid, no full-rank split retains enough
        observations or the search exceeds the work limit.
    RuntimeError
        The split loss overflows.

    Sources
    -------
    - Hansen (2000). Sample Splitting and Threshold Estimation.
      https://doi.org/10.1111/1468-0262.00124

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("threshold_spec.schema.json"))["examples"][0]
    >>> result = econ.threshold(spec)
    >>> result["counts"]
    [4, 4]
    """
    ...

def vecm(spec: VecmSpec) -> VecmFit:
    """Estimate a reduced-rank vector error correction model.

    Parameters
    ----------
    spec : VecmSpec
        Give finite ``levels`` with one row per consecutive date, oldest first, in ``system.names``
        order (2 to 12 distinct labels). Set ``system.lags`` to positive levels order p for p − 1
        lagged changes. Choose ``system.regression`` of none, constant or trend for unrestricted
        deterministic terms. Set rank strictly between zero and series count and horizon in
        periods, zero for estimation only.

    Returns
    -------
    VecmFit
        Cointegrating relations, adjustment coefficients, short-run dynamics and level forecasts
        flattened by step then series. Forecasts are ``None`` with a reason in ``unavailable`` if
        imposed rank differs from the sequential 5% trace rank or transitory dynamics are unstable.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        The rank or lag order is invalid, levels lack support, equations are rank deficient or
        residual covariance is not positive definite.
    RuntimeError
        The eigensystem, stability calculation or forecast path cannot be resolved numerically.

    Sources
    -------
    - Johansen (1991). Estimation and Hypothesis Testing of Cointegration Vectors in Gaussian
      Vector Autoregressive Models.
      https://doi.org/10.2307/2938278

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("vecm_spec.schema.json"))["examples"][0]
    >>> result = econ.vecm(spec)
    >>> result["rank"]
    1
    """
    ...

def vecm_table(fit: VecmFit) -> ArrowTable:
    """Tabulate VECM level forecasts: one row per step ahead.

    Parameters
    ----------
    fit : VecmFit
        Complete result of :func:`vecm`. Keep the level forecasts in complete steps with one
        value per series in ``fit["relation"]["spec"]["names"]`` order. Missing forecasts give no rows.

    Returns
    -------
    ArrowTable
        Columns ``step`` (periods after the last level, from one) and one
        column per series label, in ``relation["spec"]["names"]`` order,
        holding the forecast level in original units. No rows when the
        forecast is withheld or the horizon is zero.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``VecmFit`` schema, the forecasts are not
        whole rows of the series, or a series is named ``step``.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("vecm_spec.schema.json"))["examples"][0]
    >>> fit = econ.vecm(spec)
    >>> table = econ.vecm_table(fit).to_pandas()
    >>> list(table.columns) == ["step", *spec["system"]["names"]]
    True
    >>> len(table) == spec["horizon"]
    True
    """
    ...

def news_table(fit: NewsFit) -> ArrowTable:
    """Tabulate the release contributions of a nowcast news decomposition.

    Parameters
    ----------
    fit : NewsFit
        Complete result of :func:`news`. Each entry in ``contributions`` identifies a changed
        cell and its previous release, if any. Preserve chronological and series order.

    Returns
    -------
    ArrowTable
        One row per changed cell, chronological then in series order. Columns
        ``id`` (latest publication), ``previous_id`` (superseded publication,
        null for a new observation), ``surprise`` (series units), ``weight``
        (target units per series unit) and ``impact`` (weight times surprise,
        target units).

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``NewsFit`` schema.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("news_fit.schema.json"))["examples"][0]
    >>> table = econ.news_table(fit).to_pandas()
    >>> list(table.columns) == ["id", "previous_id", "surprise", "weight", "impact"]
    True
    >>> len(table) == len(fit["contributions"])
    True
    """
    ...

def dynamic_factor_table(fit: DynamicFactorFit) -> ArrowTable:
    """Tabulate the release used for each month and series of a dynamic factor fit.

    Parameters
    ----------
    fit : DynamicFactorFit
        Complete result of :func:`dynamic_factor`. Keep the monthly ``source_ids`` grid aligned
        with ``first_month`` and ``names``, including empty cells for unpublished values.

    Returns
    -------
    ArrowTable
        One row per month of the grid. Columns ``month`` (monthly ordinal from
        ``first_month``) and one column per series, in ``names`` order, holding
        the id of the release used for that cell (null where nothing was
        published by the cutoff).

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``DynamicFactorFit`` schema, the identifiers
        are not whole months of the series, or a series is named ``month``.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("dynamic_factor_fit.schema.json"))["examples"][0]
    >>> table = econ.dynamic_factor_table(fit).to_pandas()
    >>> list(table.columns) == ["month", *fit["names"]]
    True
    >>> int(table["month"].iloc[0]) == fit["first_month"]
    True
    """
    ...

def dcc_scores_table(fit: DccFit) -> ArrowTable:
    """Tabulate mean holdout losses of a DCC fit against its benchmarks.

    Parameters
    ----------
    fit : DccFit
        Complete result of :func:`dcc`. The table averages the stored one-step losses in
        ``scores`` for the fitted model and three benchmarks. Without a holdout the means are
        unavailable.

    Returns
    -------
    ArrowTable
        One row per covariance model: ``model`` (the fitted CCC or DCC), then
        ``ewma``, ``shrinkage`` and ``historical``. Columns ``model``,
        ``periods`` (held-out observations), ``qlike`` and
        ``negative_log_score`` (means of the one-step losses over the holdout,
        lower is better). Means are null without a holdout.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``DccFit`` schema or a loss is nonfinite.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("dcc_fit.schema.json"))["examples"][0]
    >>> table = econ.dcc_scores_table(fit).to_pandas()
    >>> table["model"].tolist() == ["model", "ewma", "shrinkage", "historical"]
    True
    >>> int(table["periods"].iloc[0]) == len(fit["scores"])
    True
    """
    ...
