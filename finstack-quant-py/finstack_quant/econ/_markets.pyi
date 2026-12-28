"""Dated signal, return and announcement studies."""

from __future__ import annotations

from finstack_quant.core.table import ArrowTable
from finstack_quant._wire.econ import (
    EvaluateSignalsFit,
    EvaluateSignalsSpec,
    EventStudyFit,
    EventStudySpec,
    PredictiveFit,
    PredictiveSpec,
)

def evaluate_signals(spec: EvaluateSignalsSpec) -> EvaluateSignalsFit:
    """Measure signal decay against benchmark returns across holding horizons.

    Parameters
    ----------
    spec : EvaluateSignalsSpec
        Dated security signals and decimal returns, benchmark and exit information, and holding horizons in
        periods.

    Returns
    -------
    EvaluateSignalsFit
        Correlations, bucket returns and slopes by horizon. Terminal proceeds earn cash after exit.
        Arithmetic excess returns can fall below -1. Each date mean reports its Parzen bandwidth,
        disjoint holding windows and approximate Student degrees of freedom. Inference requires
        at least 16 disjoint windows, six effective date blocks and more dates than the bandwidth.
        Unsupported tests are None with a reason.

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
    >>> spec = json.loads(econ.schema.get("evaluate_signals_spec.schema.json"))["examples"][0]
    >>> result = econ.evaluate_signals(spec)
    >>> bool(result)
    True
    """
    ...

def event_study(spec: EventStudySpec) -> EventStudyFit:
    """Measure abnormal returns around issuer announcements.

    Parameters
    ----------
    spec : EventStudySpec
        Ordered trading sessions, aligned decimal market and issuer returns, announcement dates and
        estimation and event windows in sessions.

    Returns
    -------
    EventStudyFit
        Daily and cumulative abnormal returns, the mean and overlap diagnostics. The mean test,
        standard error and bounds are None when issuer and date clusters or the original return
        precision cannot resolve the variance. See ``unavailable`` for the reason.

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
    >>> spec = json.loads(econ.schema.get("event_study_spec.schema.json"))["examples"][0]
    >>> result = econ.event_study(spec)
    >>> bool(result)
    True
    """
    ...

def predictive(spec: PredictiveSpec) -> PredictiveFit:
    """Test return predictability with persistent predictors and evaluate historical forecasts.

    Parameters
    ----------
    spec : PredictiveSpec
        N additive decimal returns, N+1 consecutive predictor rows, holding horizon in periods and
        zero-based first_forecast origin. Use log returns for multi-period growth.

    Returns
    -------
    PredictiveFit
        Full-sample IVX estimates, direct OLS forecasts and historical means. A perfect or numerically
        unresolved historical-mean benchmark leaves ``out_of_sample_r2`` as None with a reason in
        ``comparison_unavailable``. The dated forecasts remain available.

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
    >>> spec = json.loads(econ.schema.get("predictive_spec.schema.json"))["examples"][0]
    >>> result = econ.predictive(spec)
    >>> bool(result)
    True
    """
    ...

def signals_table(fit: EvaluateSignalsFit) -> ArrowTable:
    """Tabulate a signal evaluation: one row per holding period and entry delay.

    Parameters
    ----------
    fit : EvaluateSignalsFit
        Result of :func:`evaluate_signals`.

    Returns
    -------
    ArrowTable
        Columns ``horizon`` and ``delay`` (periods), ``dates`` (decision dates
        with a high-minus-low spread), ``ic`` and ``rank_ic`` (date-mean
        correlations), ``bottom`` and ``top`` (date-mean excess return of the
        lowest and highest signal quantile), ``spread`` (date-mean
        high-minus-low return) and ``spread_p_value``. Returns are decimals per
        holding period; absent estimates are null.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``EvaluateSignalsFit`` schema.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> table = econ.signals_table({"benchmark": "SPX", "cash": "BILL", "as_of": 0, "exclusions": [], "horizons": []})
    >>> table.num_rows
    0
    """
    ...

def predictive_table(fit: PredictiveFit) -> ArrowTable:
    """Tabulate the walk-forward forecasts of a predictive test: one row per origin.

    Parameters
    ----------
    fit : PredictiveFit
        Result of :func:`predictive`.

    Returns
    -------
    ArrowTable
        Columns ``origin`` and ``target`` (periods of the last known return and
        of the window's last return), ``training`` (fully observed training
        outcomes), ``forecast`` (direct OLS prediction), ``benchmark``
        (expanding historical mean) and ``actual`` (realized sum), all in
        additive return units, oldest origin first.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``PredictiveFit`` schema.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("predictive_spec.schema.json"))["examples"][0]
    >>> fit = econ.predictive(spec)
    >>> table = econ.predictive_table(fit).to_pandas()
    >>> list(table.columns) == ["origin", "target", "training", "forecast", "benchmark", "actual"]
    True
    >>> len(table) == len(fit["forecasts"])
    True
    """
    ...

def event_study_table(fit: EventStudyFit) -> ArrowTable:
    """Tabulate an event study: one row per announcement.

    Parameters
    ----------
    fit : EventStudyFit
        Result of :func:`event_study`.

    Returns
    -------
    ArrowTable
        Columns ``issuer``, ``session`` (first affected session), ``overlaps``
        (another window of the issuer intersects this one), ``alpha`` and
        ``beta`` (market-model intercept and slope), ``car`` (cumulative
        abnormal return, decimal) and ``unavailable`` (why the event is outside
        the mean), in asset and announcement input order. Absent estimates
        are null.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``EventStudyFit`` schema.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("event_study_spec.schema.json"))["examples"][0]
    >>> fit = econ.event_study(spec)
    >>> table = econ.event_study_table(fit).to_pandas()
    >>> table["issuer"].tolist() == [event["issuer"] for event in fit["events"]]
    True
    """
    ...
