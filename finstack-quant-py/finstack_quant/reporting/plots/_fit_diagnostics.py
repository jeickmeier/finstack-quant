"""Inspect scored forecast errors and cross-sectional signal estimates.

Examples:
--------
>>> import json
>>> from matplotlib.figure import Figure
>>> from finstack_quant import econ
>>> spec = json.loads(econ.schema.get("evaluate_signals_spec.schema.json"))["examples"][0]
>>> fit = econ.evaluate_signals(spec)
>>> left, right = Figure().subplots(1, 2)
>>> fit.plot(ax=left) is left and fit.horizons[0].plot(ax=right) is right
True
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._econometrics import _forecast_title
from ._style import _MUTED, _axes, _integer_ticks, _intervals, _legend, _percent

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant._wire.econ import FamaMacBethDelay
    from finstack_quant.econ import EvaluateSignalsFit, ForecastEvaluation, SignalHorizon


class ForecastEvaluationPlots(_ObjectPlots):
    """Compare each model's scored errors over the reporting calendar.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("forecast_evaluation_spec.schema.json"))["examples"][0]
    >>> fit = econ.evaluate_forecasts(spec)
    >>> ax = Figure().subplots()
    >>> fit.plot(summary=0, ax=ax) is ax
    True
    """

    __slots__ = ()
    _obj: ForecastEvaluation

    def __call__(self, *, summary: int = 0, ax: Axes | None = None) -> Axes:
        """Plot prediction minus actual by scheduled fiscal period for one series.

        Args:
            summary: Zero-based index into the evaluation's summaries. Defaults to the first series.
            ax: Existing Matplotlib panel. Omit to create a new figure.

        Returns:
            Axes: One set of points per model in target units. Excluded comparisons
                and missing errors are left blank.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If the index is out of range or the series has no scored errors.

        Examples:
            >>> import json
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> spec = json.loads(econ.schema.get("forecast_evaluation_spec.schema.json"))["examples"][0]
            >>> fit = econ.evaluate_forecasts(spec)
            >>> ax = Figure().subplots()
            >>> fit.plot(ax=ax) is ax
            True
        """
        summaries = self._obj.summaries
        if not 0 <= summary < len(summaries):
            raise ValueError("Select a valid zero-based summary index.")
        series = summaries[summary]
        points: dict[str, tuple[list[int], list[float]]] = {}
        models = self._obj.models
        for row in self._obj.rows:
            schedule = row["schedule"]
            if (
                row.get("exclusion") is not None
                or row["horizon"] != series.horizon
                or row["post_close"] != series.post_close
                or schedule["issuer"] != series.issuer
                or schedule["target"] != series.target
                or schedule["scenario"] != series.scenario
                or schedule["slot"] != series.slot
                or schedule["cohort"] != series.cohort
                or schedule["unit"] != series.unit
            ):
                continue
            for model, error in zip(models, row["errors"], strict=True):
                if error is not None:
                    periods, errors = points.setdefault(model, ([], []))
                    periods.append(schedule["period"])
                    errors.append(error)
        if not points:
            raise ValueError("No scored forecast errors for the selected series.")
        title = _forecast_title(series)
        if len(summaries) > 1:
            title += f"\n{series.scenario} · {series.slot} · {series.cohort}"
        if series.post_close:
            title += " · post-close"
        ax = _axes(ax, title=title, xlabel="Fiscal period", ylabel=f"Forecast - actual ({series.unit})")
        ax.axhline(0, color=_MUTED, linewidth=0.9)
        for model, (periods, errors) in points.items():
            ax.plot(periods, errors, "o", label=model)
        _integer_ticks(ax)
        _legend(ax)
        return ax


def _premium(horizon: SignalHorizon, term: str | None, delay: int) -> tuple[str, int, FamaMacBethDelay, float]:
    premia = horizon.premia
    names = premia["names"]
    if term is None:
        term = horizon.study.spec["signal"]
    if term not in names:
        raise ValueError(f"No coefficient named {term!r}.")
    for result in premia["delays"]:
        if result["delay"] == delay:
            return term, names.index(term), result, premia["spec"]["level"]
    raise ValueError(f"No entry delay {delay} at holding horizon {horizon.horizon}.")


class SignalHorizonPlots(_ObjectPlots):
    """Inspect the fitted Fama–MacBeth coefficients across decision periods.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("evaluate_signals_spec.schema.json"))["examples"][0]
    >>> horizon = econ.evaluate_signals(spec).horizons[0]
    >>> ax = Figure().subplots()
    >>> horizon.plot(term="revision", ax=ax) is ax
    True
    """

    __slots__ = ()
    _obj: SignalHorizon

    def __call__(self, *, term: str | None = None, delay: int = 0, ax: Axes | None = None) -> Axes:
        """Plot one cross-sectional estimate at each supported decision period.

        Args:
            term: Exact coefficient name including "intercept". Omit for the study signal.
            delay: Entry delay in periods. Defaults to immediate entry.
            ax: Existing Matplotlib panel. Omit to create a new figure.

        Returns:
            Axes: Decimal excess returns per predictor unit with percentage ticks.
                Dates without supported estimates remain blank.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If the term is missing, the delay is absent,
                or no dates support the estimate.

        Examples:
            >>> import json
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> spec = json.loads(econ.schema.get("evaluate_signals_spec.schema.json"))["examples"][0]
            >>> horizon = econ.evaluate_signals(spec).horizons[0]
            >>> ax = Figure().subplots()
            >>> horizon.plot(ax=ax) is ax
            True
        """
        term, index, result, _ = _premium(self._obj, term, delay)
        periods, estimates = [], []
        for date in result["dates"]:
            coefficients = date.get("coefficients")
            if coefficients is not None:
                periods.append(date["period"])
                estimates.append(coefficients[index])
        if not periods:
            raise ValueError("No dates support the selected coefficient.")
        ax = _axes(
            ax,
            title=f"{term} · horizon {self._obj.horizon} · delay {delay}",
            xlabel="Decision period",
            ylabel="Excess return" if index == 0 else "Excess return per unit",
        )
        ax.axhline(0, color=_MUTED, linewidth=0.9)
        ax.plot(periods, estimates, "o", label=term)
        _integer_ticks(ax)
        _percent(ax)
        return ax


class EvaluateSignalsFitPlots(_ObjectPlots):
    """Compare mean cross-sectional coefficients across holding horizons.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("evaluate_signals_spec.schema.json"))["examples"][0]
    >>> fit = econ.evaluate_signals(spec)
    >>> ax = Figure().subplots()
    >>> fit.plot(term="revision", ax=ax) is ax
    True
    """

    __slots__ = ()
    _obj: EvaluateSignalsFit

    def __call__(self, *, term: str | None = None, delay: int = 0, ax: Axes | None = None) -> Axes:
        """Compare date-weighted mean estimates and available pointwise intervals.

        Args:
            term: Exact coefficient name including "intercept". Omit for the study signal.
            delay: Entry delay in periods. Defaults to immediate entry.
            ax: Existing Matplotlib panel. Omit to create a new figure.

        Returns:
            Axes: Decimal excess returns per predictor unit with percentage ticks.
                Crosses mark means lacking intervals. Missing means leave gaps.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If the term is missing, the delay is absent,
                no horizon supports a mean or the confidence levels differ.

        Examples:
            >>> import json
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> spec = json.loads(econ.schema.get("evaluate_signals_spec.schema.json"))["examples"][0]
            >>> fit = econ.evaluate_signals(spec)
            >>> ax = Figure().subplots()
            >>> fit.plot(ax=ax) is ax
            True
        """
        rows, levels = [], set()
        for horizon in self._obj.horizons:
            term, index, result, level = _premium(horizon, term, delay)
            coefficient = result["coefficients"][index]
            mean = coefficient.get("mean")
            if mean is not None:
                rows.append((horizon.horizon, mean, coefficient.get("lower"), coefficient.get("upper")))
                levels.add(level)
        if not rows:
            raise ValueError("No holding horizon supports a mean for this coefficient.")
        if len(levels) != 1:
            raise ValueError("Compare estimates at one confidence level.")
        ax = _axes(
            ax,
            title=f"Mean {term} · delay {delay}",
            xlabel="Holding horizon (periods)",
            ylabel="Mean excess return" if term == "intercept" else "Mean excess return per unit",
        )
        ax.axhline(0, color=_MUTED, linewidth=0.9)
        _intervals(ax, rows, levels.pop())
        _integer_ticks(ax)
        _percent(ax)
        return ax
