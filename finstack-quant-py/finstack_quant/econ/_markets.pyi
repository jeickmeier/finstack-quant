"""Dated signal, return and announcement studies.

>>> import json
>>> from finstack_quant import econ
>>> spec = json.loads(econ.schema.get("event_study_spec.schema.json"))["examples"][0]
>>> econ.event_study(spec)["matched"]
2
"""

from __future__ import annotations

from finstack_quant.econ._results import EvaluateSignalsFit
from finstack_quant.core.table import ArrowTable
from finstack_quant._wire.econ import (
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
        Supply dated signals in names order, including membership as known at each decision. Select one
        signal for sorting. Use simple decimal returns of at least -1 for securities, benchmark and
        cash, including exit proceeds in the last security return. The latest return revisions and exits
        available by as_of determine outcomes. Specify distinct positive horizons and distinct
        nonnegative entry delays in periods, at least two quantiles and level in (0, 1). Missing returns
        leave outcomes unavailable and never imply an exit.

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
        Names, release dates or vintages conflict, an exit repeats, a return is below -1 or the
        horizons, delays, quantiles or confidence level are invalid.
    RuntimeError
        Compounding or cross-sectional estimates exceed numerical range.

    Sources
    -------
    - Fama and MacBeth (1973). Risk, Return, and Equilibrium: Empirical Tests.
      https://doi.org/10.1086/260061

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("evaluate_signals_spec.schema.json"))["examples"][0]
    >>> result = econ.evaluate_signals(spec)
    >>> [h.horizon for h in result.horizons]
    [1, 2]
    """
    ...

def event_study(spec: EventStudySpec) -> EventStudyFit:
    """Measure abnormal returns around issuer announcements.

    Parameters
    ----------
    spec : EventStudySpec
        Supply strictly increasing trading sessions and aligned market and issuer simple decimal total
        returns of at least -1. Use None for a missing issuer return. Map each announcement to the first
        affected session, moving after-close news to the next session. Use at least three estimation
        sessions, a nonnegative gap before the event window, nonnegative before and after counts around
        the announcement and level in (0, 1).

    Returns
    -------
    EventStudyFit
        Daily abnormal returns and their sums in decimals by issuer and announcement. The mean includes
        overlapping complete windows. Missing observations invalidate affected windows. If issuer and
        session clusters or return precision cannot resolve variance, inference fields are None and
        unavailable gives the reason.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Issuers or announcements within an issuer repeat, a session is unknown, no event is supplied or
        the returns, windows or confidence level are invalid.
    RuntimeError
        Market-model fitting or cumulative abnormal returns exceed numerical range.

    Sources
    -------
    - MacKinlay (1997). Event Studies in Economics and Finance.
      https://ideas.repec.org/a/aea/jeclit/v35y1997i1p13-39.html

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("event_study_spec.schema.json"))["examples"][0]
    >>> result = econ.event_study(spec)
    >>> result["matched"]
    2
    """
    ...

def predictive(spec: PredictiveSpec) -> PredictiveFit:
    """Test return predictability with persistent predictors and evaluate historical forecasts.

    Parameters
    ----------
    spec : PredictiveSpec
        For N additive decimal returns supply N+1 consecutive integer periods and finite x rows with p
        named columns (p >= 1). Row i is frozen before return i. Use log returns for multi-period
        growth. For positive horizon h in periods choose the zero-based first_forecast origin from h + p
        + 1 through N - h.

    Returns
    -------
    PredictiveFit
        Full-sample IVX estimates for inference and expanding-window direct OLS forecasts against
        historical means. The unavailable field explains missing IVX uncertainty. A perfect or
        unresolved benchmark leaves out_of_sample_r2 as None with a separate reason in
        comparison_unavailable.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        The calendar has gaps, predictor rows or names are invalid, forecast windows lack support or the
        instruments or training design lose rank.
    RuntimeError
        IVX estimation or forecast error calculations exceed numerical range.

    Sources
    -------
    - Kostakis, Magdalinos and Stamatogiannis (2023). Taking Stock of Long-Horizon Predictability
      Tests: Are Factor Returns Predictable?.
      https://doi.org/10.1016/j.jeconom.2022.10.009

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("predictive_spec.schema.json"))["examples"][0]
    >>> result = econ.predictive(spec)
    >>> result["forecasts"][0]["origin"], result["forecasts"][0]["target"]
    (24, 27)
    """
    ...

def predictive_table(fit: PredictiveFit) -> ArrowTable:
    """Tabulate the walk-forward forecasts of a predictive test: one row per origin.

    Parameters
    ----------
    fit : PredictiveFit
        Complete predictive result with forecasts in original origin order. The export
        reads stored predictions without refitting.

    Returns
    -------
    ArrowTable
        Columns ``origin`` and ``target`` (periods of the last known return and
        of the window's last return), ``training`` (fully observed training
        outcomes), ``forecast`` (direct OLS prediction), ``benchmark``
        (expanding historical mean) and ``actual`` (realized sum), oldest origin first.
        The last three columns use additive return units.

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
        Complete event study including unmatched announcements. Preserve the original order
        to align rows with issuer and session identifiers.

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
