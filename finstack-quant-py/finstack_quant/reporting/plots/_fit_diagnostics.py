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
from ._style import _INK, _MUTED, _axes, _fan_band, _integer_ticks, _intervals, _legend, _percent, _period_ticks

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant._wire.econ import FamaMacBethDelay, ForecastMatch, ForecastPoint
    from finstack_quant.econ import EvaluateSignalsFit, ForecastEvaluation, ForecastSummary, SignalHorizon


def _submitted_bounds(
    rows: list[ForecastMatch], forecasts: Sequence[ForecastPoint], models: list[str]
) -> dict[tuple[str, str], tuple[list[float], list[float]]]:
    """Follow the evaluation's input indices, preserving missing and failed attempts."""
    bands: dict[tuple[str, str], tuple[list[float], list[float]]] = {}
    for step, row in enumerate(rows):
        for model, index, issued, value in zip(
            models, row["forecast_rows"], row["issued"], row["predictions"], strict=True
        ):
            if index is None:
                continue
            if not 0 <= index < len(forecasts):
                raise ValueError("Missing original forecast submission.")
            point = forecasts[index]
            if (point["schedule_id"], point["model"], point["issued"], point.get("value")) != (
                row["schedule"]["id"],
                model,
                issued,
                value,
            ):
                raise ValueError("Supply the original forecast submissions in input order.")
            if value is None:
                continue
            lo, hi = point.get("lower"), point.get("upper")
            kind = "submitted interval"
            if lo is None and hi is None:
                lo, mid, hi = point.get("p10"), point.get("p50"), point.get("p90")
                if (
                    lo is None
                    or hi is None
                    or point.get("crossed")
                    or lo > hi
                    or (mid is not None and not lo <= mid <= hi)
                ):
                    continue
                kind = "P10 to P90"
            if lo is None or hi is None or lo > hi:
                raise ValueError("Expected ordered bounds for the submitted interval.")
            key = model, kind
            if key not in bands:
                bands[key] = ([float("nan")] * len(rows), [float("nan")] * len(rows))
            lower, upper = bands[key]
            lower[step], upper[step] = lo, hi
    return bands


class ForecastEvaluationPlots(_ObjectPlots):
    """Compare scored errors or inspect submitted forecasts and selected releases.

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

    def _series(self, summary: int) -> tuple[ForecastSummary, str, list[ForecastMatch]]:
        summaries = self._obj.summaries
        if not 0 <= summary < len(summaries):
            raise ValueError("Select a valid zero-based summary index.")
        series = summaries[summary]
        rows = []
        for row in self._obj.rows:
            schedule = row["schedule"]
            if (
                row["horizon"] == series.horizon
                and row["post_close"] == series.post_close
                and schedule["issuer"] == series.issuer
                and schedule["target"] == series.target
                and schedule["scenario"] == series.scenario
                and schedule["slot"] == series.slot
                and schedule["cohort"] == series.cohort
                and schedule["unit"] == series.unit
            ):
                rows.append(row)
        title = _forecast_title(series)
        if len(summaries) > 1:
            title += f"\n{series.scenario} · {series.slot} · {series.cohort}"
        if series.post_close:
            title += " · post-close"
        return series, title, rows

    def __call__(self, *, summary: int = 0, ax: Axes | None = None) -> Axes:
        """Plot prediction minus actual by scheduled fiscal period for one series.

        Args:
            summary: Zero-based index into ``evaluation.summaries``. Each entry selects
                an issuer, target, horizon, unit, scenario, decision slot, cohort
                and post-close status. Defaults to the first entry.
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
        series, title, rows = self._series(summary)
        points: dict[str, tuple[list[int], list[float]]] = {}
        models = self._obj.models
        for row in rows:
            if row.get("exclusion") is not None:
                continue
            for model, error in zip(models, row["errors"], strict=True):
                if error is not None:
                    periods, errors = points.setdefault(model, ([], []))
                    periods.append(row["schedule"]["period"])
                    errors.append(error)
        if not points:
            raise ValueError("No scored forecast errors for the selected series.")
        ax = _axes(ax, title=title, xlabel="Fiscal period", ylabel=f"Forecast - actual ({series.unit})")
        ax.axhline(0, color=_MUTED, linewidth=0.9)
        for model, (periods, errors) in points.items():
            ax.plot(periods, errors, "o", label=model)
        _integer_ticks(ax)
        _legend(ax)
        return ax

    def paths(
        self, *, summary: int = 0, forecasts: Sequence[ForecastPoint] | None = None, ax: Axes | None = None
    ) -> Axes:
        """Compare submitted forecasts with the selected actual vintage by schedule ID.

        Each visible decision has its own position in evaluation order, including
        superseded and incomplete comparisons. Missing and failed attempts break
        the model line. An unpublished actual leaves a gap in the actual line.
        Inspect ``evaluation.to_errors_table()`` for issue days and release IDs.

        Args:
            summary: Zero-based index into ``evaluation.summaries``, defaulting to the
                first issuer, target, horizon, scenario, slot, cohort and close status.
            forecasts: Original input sequence from the evaluation specification.
                Pass it to overlay submitted intervals in target units. Explicit
                bounds take precedence over uncrossed P10 and P90. Missing bounds
                leave gaps. Omit for levels alone, as the result retains only
                point forecasts and source row indices.
            ax: Existing Matplotlib panel. Omit to create a new figure.

        Returns:
            Axes: Forecast levels in model order and the first or latest available
                release, all in the selected target's units. Schedule spacing is categorical.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If the summary is out of range, the model vectors are
                misaligned, submissions disagree with the recorded rows, explicit
                bounds are incomplete or reversed, or no levels are available.

        Examples:
            >>> import json
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> spec = json.loads(econ.schema.get("forecast_evaluation_spec.schema.json"))["examples"][0]
            >>> fit = econ.evaluate_forecasts(spec)
            >>> ax = Figure().subplots()
            >>> fit.plot.paths(summary=0, forecasts=spec["forecasts"], ax=ax) is ax
            True
        """
        series, title, rows = self._series(summary)
        models = self._obj.models
        if any(len(row["predictions"]) != len(models) for row in rows):
            raise ValueError("Forecast predictions must align with the model names.")
        if not any(
            row.get("actual_value") is not None or any(v is not None for v in row["predictions"]) for row in rows
        ):
            raise ValueError("No forecasts or actuals for the selected series.")
        bands = _submitted_bounds(rows, forecasts, models) if forecasts is not None else {}
        ax = _axes(ax, title=title, xlabel="Schedule ID", ylabel=series.unit)
        for index, model in enumerate(models):
            values = [v if (v := row["predictions"][index]) is not None else float("nan") for row in rows]
            (line,) = ax.plot(values, "o--", markersize=3, label=model)
            for (owner, kind), (lo, hi) in bands.items():
                if owner == model:
                    _fan_band(ax, range(len(rows)), lo, hi, color=line.get_color(), label=f"{model} · {kind}")
        actuals = [v if (v := row.get("actual_value")) is not None else float("nan") for row in rows]
        ax.plot(actuals, "o-", color=_INK, markersize=4, label=f"Actual ({series.policy} release)")
        _period_ticks(ax, [row["schedule"]["id"] for row in rows])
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
            delay: Delay from decision to entry in periods. Choose a delay in
                the fitted horizon. Defaults to zero for immediate entry.
            ax: Existing Matplotlib panel. Omit to create a new figure.

        Returns:
            Axes: Slopes in decimal excess return per predictor unit, or the
                intercept in decimal excess return. Ticks show percentages.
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
            delay: Delay from decision to entry in periods. Choose a delay
                present at every horizon. Defaults to zero for immediate entry.
            ax: Existing Matplotlib panel. Omit to create a new figure.

        Returns:
            Axes: Date-weighted slopes in decimal excess return per predictor
                unit, or mean intercepts in decimal excess return. Ticks show
                percentages. Crosses mark means lacking pointwise HAC intervals.
                Missing means leave gaps.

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
