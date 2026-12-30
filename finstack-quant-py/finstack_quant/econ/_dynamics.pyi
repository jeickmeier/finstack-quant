"""Shock responses, mixed-frequency estimation and multivariate forecasts."""

from __future__ import annotations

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
    VecmFit,
    VecmSpec,
)

def bvar(spec: BvarSpec) -> BvarFit:
    """Forecast a vector autoregression with conjugate shrinkage and posterior simulation.

    Parameters
    ----------
    spec : BvarSpec
        Observation-major series, lag and prior settings, training scales, predictive horizon, seed and draw
        count.

    Returns
    -------
    BvarFit
        Posterior estimates, predictive draws and quantiles in series units, stability counts and optional
        holdout scores. Forecast means are in horizon-major order. Cells at horizon h are None
        when h reaches posterior df minus the series count plus one. The forecast_unavailable
        list records one reason per unsupported horizon and None for supported horizons.
        Individual paths, quantiles and scores remain available.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("bvar_spec.schema.json"))["examples"][0]
    >>> result = econ.bvar(spec)
    >>> bool(result)
    True
    """
    ...

def dcc(spec: DccSpec) -> DccFit:
    """Forecast conditional covariance using fitted volatility margins and constant or dynamic correlation.

    Parameters
    ----------
    spec : DccSpec
        Aligned decimal returns on consecutive integer dates, a common marginal volatility specification
        and forecast horizon in observation periods. Set ``constant`` for CCC or ``corrected`` for
        Aielli's corrected DCC. Both flags default to false for ordinary DCC and are mutually exclusive.
        Optional evaluation excludes a trailing holdout from all fitted parameters and initial states.

    Returns
    -------
    DccFit
        Fitted margins, correlation persistence, initial target and dated training history, forecasts
        and optional holdout scores. Covariances use squared decimal returns. Matrices are row-major.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("dcc_spec.schema.json"))["examples"][0]
    >>> result = econ.dcc(spec)
    >>> bool(result)
    True
    """
    ...

def dynamic_factor(spec: DynamicFactorSpec) -> DynamicFactorFit:
    """Estimate monthly latent factors from staggered monthly and quarterly releases.

    Parameters
    ----------
    spec : DynamicFactorSpec
        Series names, measurement rules, release dates, month ordinals, cutoff, factor count and convergence
        controls.

    Returns
    -------
    DynamicFactorFit
        Fitted loadings, factor dynamics and states using the selected vintage.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("dynamic_factor_spec.schema.json"))["examples"][0]
    >>> result = econ.dynamic_factor(spec)
    >>> bool(result)
    True
    """
    ...

def dynamic_regression(spec: DynamicRegressionSpec) -> DynamicRegressionFit:
    """Estimate changing factor exposures with random-walk coefficients.

    Parameters
    ----------
    spec : DynamicRegressionSpec
        Ordered responses, known predictor rows, initial coefficient moments and variances.
        Missing responses skip the update. If train_rows is set, only this prefix estimates
        variances. Zero process variance fixes an exposure through time. A positive starting
        value allows estimation, including a supported optimum at zero.

    Returns
    -------
    DynamicRegressionFit
        Filtered and smoothed exposures, one-step forecasts and variances including
        measurement noise. Smoothing uses later responses. Measurement variance remains
        strictly positive, including when a fitted exposure is constant.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("dynamic_regression_spec.schema.json"))["examples"][0]
    >>> result = econ.dynamic_regression(spec)
    >>> bool(result)
    True
    """
    ...

def ecm(spec: EcmSpec) -> EcmFit:
    """Estimate error correction around a fitted pairwise long-run relationship.

    Parameters
    ----------
    spec : EcmSpec
        Aligned chronological levels, deterministic terms, lag settings and forecast inputs in original
        units.

    Returns
    -------
    EcmFit
        Equilibrium residuals, adjustment speed and short-run responses with forecast evidence.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("ecm_spec.schema.json"))["examples"][0]
    >>> result = econ.ecm(spec)
    >>> bool(result)
    True
    """
    ...

def factor_nowcast(spec: FactorNowcastSpec) -> FactorNowcastFit:
    """Estimate a target from the information available at a supplied cutoff.

    Parameters
    ----------
    spec : FactorNowcastSpec
        Mixed-frequency factor specification, target series name and target month ordinal. Quarter ends use
        month three of the quarter.

    Returns
    -------
    FactorNowcastFit
        Target estimate and conditional variance in original and squared units with release evidence.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("factor_nowcast_spec.schema.json"))["examples"][0]
    >>> result = econ.factor_nowcast(spec)
    >>> bool(result)
    True
    """
    ...

def local_projection(spec: LocalProjectionSpec) -> ProjectionFit:
    """Estimate responses at successive horizons after a dated shock.

    Parameters
    ----------
    spec : LocalProjectionSpec
        Dated observations, shock and outcome units, lags, horizons and inference settings. Supply the
        current state on each row. The estimator uses the preceding period.

    Returns
    -------
    ProjectionFit
        Horizon-specific responses per unit shock, sample support and uncertainty.
        Unsupported tests and bands are absent with a reason.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("local_projection_spec.schema.json"))["examples"][0]
    >>> result = econ.local_projection(spec)
    >>> bool(result)
    True
    """
    ...

def news(spec: NewsSpec) -> NewsFit:
    """Explain a factor nowcast revision between two vintages.

    Parameters
    ----------
    spec : NewsSpec
        Target nowcast request and earlier information cutoff in the same release calendar.

    Returns
    -------
    NewsFit
        Changes attributable to historical revisions, incoming observations and model refitting in target
        units.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("news_spec.schema.json"))["examples"][0]
    >>> result = econ.news(spec)
    >>> bool(result)
    True
    """
    ...

def panel_projection(spec: PanelProjectionSpec) -> ProjectionFit:
    """Estimate responses to shocks across issuers with fixed effects.

    Parameters
    ----------
    spec : PanelProjectionSpec
        Labelled panel observations on a common period grid, shocks, controls and projection settings.
        Supply the current state on each row. The estimator uses the preceding period.

    Returns
    -------
    ProjectionFit
        Responses in outcome units per shock unit and dependence-aware inference by horizon.
        Unsupported tests and bands are absent with a reason.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("panel_projection_spec.schema.json"))["examples"][0]
    >>> result = econ.panel_projection(spec)
    >>> bool(result)
    True
    """
    ...

def regime(spec: RegimeSpec) -> RegimeFit:
    """Fit a two-state Markov switching regression with changing means and variances.

    Accepts intercept-only series when ``names=[]``, ``x=[]``, and ``lags=0`` as well
    as autoregressive or external-regressor specifications. States are ordered by
    increasing conditional mean at training-average predictors (with variance breaking
    ties). Parameters are fitted strictly on ``train_rows``; ``filtered`` updates forward
    without lookahead, whereas ``smoothed`` conditions retrospectively on all supplied
    observations including any holdout tail.

    Parameters
    ----------
    spec : RegimeSpec
        Chronological response levels, explanatory rows, lag count, and initial
        training length ``train_rows`` on a common time grid.

    Returns
    -------
    RegimeFit
        State coefficients, training-average means, conditional variances, transition
        probabilities, expected state durations (reciprocal exit probabilities),
        training log likelihood, and predicted, filtered, and smoothed probabilities.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("regime_spec.schema.json"))["examples"][0]
    >>> result = econ.regime(spec)
    >>> bool(result)
    True
    """
    ...

def threshold(spec: ThresholdSpec) -> ThresholdFit:
    """Fit a threshold regression by searching admissible sample splits.

    Parameters
    ----------
    spec : ThresholdSpec
        Ordered outcomes and threshold design, with lag and trimming constraints to preserve regime support.

    Returns
    -------
    ThresholdFit
        Selected threshold, regime coefficients and fit diagnostics.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("threshold_spec.schema.json"))["examples"][0]
    >>> result = econ.threshold(spec)
    >>> bool(result)
    True
    """
    ...

def vecm(spec: VecmSpec) -> VecmFit:
    """Estimate a reduced-rank vector error correction model.

    Parameters
    ----------
    spec : VecmSpec
        ``levels`` with one row per consecutive date (oldest first) and one value per series in
        ``system["names"]`` order (a two-dimensional array works), plus the lag order, cointegrating
        rank and forecast horizon in periods.

    Returns
    -------
    VecmFit
        Cointegrating relations, adjustment coefficients, short-run dynamics and level forecasts.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("vecm_spec.schema.json"))["examples"][0]
    >>> result = econ.vecm(spec)
    >>> bool(result)
    True
    """
    ...

def vecm_table(fit: VecmFit) -> ArrowTable:
    """Tabulate VECM level forecasts: one row per step ahead.

    Parameters
    ----------
    fit : VecmFit
        Result of :func:`vecm`.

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
        Result of :func:`news`.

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
        Result of :func:`dynamic_factor`.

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
        Result of :func:`dcc` with an ``evaluation`` holdout.

    Returns
    -------
    ArrowTable
        One row per covariance model: ``model`` (the fitted CCC or DCC), then
        ``ewma``, ``shrinkage`` and ``historical``. Columns ``model``,
        ``periods`` (held-out observations), ``qlike`` and
        ``negative_log_score`` (means of the one-step losses over the holdout;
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
