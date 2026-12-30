"""Plot the full-precision estimates and diagnostics in a fitted model report.

Examples:
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> report = econ.report(json.loads(econ.schema.get("report_spec.schema.json"))["examples"][0])
    >>> left, right = Figure().subplots(1, 2)
    >>> _ = report.plot(ax=left)
    >>> _ = report.plot.residuals(against="fitted", ax=right)
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._style import _MUTED, _SERIES, _axes, _fan_band, _integer_ticks, _intervals, _legend

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant.econ import ReportFit


def _equation(report: ReportFit, equation: str | None) -> str:
    names = report.equations
    if equation is None and len(names) == 1:
        return names[0]
    if equation is None or equation not in names:
        raise ValueError(f"Unknown or missing equation {equation!r}. Choose one of {names}")
    return equation


def _series(report: ReportFit, equation: str, field: str, values: list[float] | None) -> list[float]:
    names = report.equations
    if values is None or not report.rows or len(values) != len(report.rows) * len(names):
        raise ValueError(f"No {field} values aligned to retained rows for {equation!r}")
    return values[names.index(equation) :: len(names)]


def _band(report: ReportFit, kind: str) -> str:
    adjustment = "simultaneous " if report.simultaneous else ""
    return f"{adjustment}{kind} interval"


def _units(report: ReportFit, equation: str) -> str:
    return f"{equation} · conditional variance" if report.model == "garch" else equation


def _clear_intervals(ax: Axes) -> None:
    """Keep the legend above whiskers and ribbons that automatic placement can overlook."""
    if legend := ax.get_legend():
        legend.set_loc("upper center")
        ax.margins(y=0.4 if len(legend.get_texts()) > 1 else 0.22)


def _report_axes(ax: Axes | None, *, title: str, xlabel: str, ylabel: str, grid: Literal["x", "y"] = "y") -> Axes:
    """Display equation names literally without changing the caller's existing labels."""
    own_title = ax is None or not ax.get_title()
    own_ylabel = ax is None or not ax.get_ylabel()
    ax = _axes(ax, title=title, xlabel=xlabel, ylabel=ylabel, grid=grid)
    if own_title:
        ax.title.set_usetex(False)
        ax.title.set_parse_math(False)
    if own_ylabel:
        ax.yaxis.label.set_usetex(False)
        ax.yaxis.label.set_parse_math(False)
    return ax


class ReportFitPlots(_ObjectPlots):
    """Inspect reported coefficients, predictions and retained sample diagnostics.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> report = econ.report(json.loads(econ.schema.get("report_spec.schema.json"))["examples"][0])
    >>> ax = report.plot.coefficients(terms="x", ax=Figure().subplots())
    >>> ax.get_yticklabels()[0].get_text()
    'x'
    """

    __slots__ = ()
    _obj: ReportFit

    def __call__(self, *, equation: str | None = None, ax: Axes | None = None) -> Axes:
        """Show coefficient estimates and available intervals in report order.

        Args:
            equation: Exact report equation. Omit to compare all equations.
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Coefficients in fitted units, with a vertical reference at zero.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If the equation is unknown or no coefficients are available.

        Examples:
            >>> import json
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> report = econ.report(json.loads(econ.schema.get("report_spec.schema.json"))["examples"][0])
            >>> ax = Figure().subplots()
            >>> report.plot(ax=ax) is ax
            True
        """
        return self.coefficients(equation=equation, ax=ax)

    def coefficients(
        self, *, equation: str | None = None, terms: str | Sequence[str] | None = None, ax: Axes | None = None
    ) -> Axes:
        """Compare coefficient estimates against zero with the report's own interval endpoints.

        Args:
            equation: Exact equation name. Omit to show all equations in report order.
            terms: One exact term name or a nonempty sequence of distinct names
                in display order. Each must occur in every selected equation.
                Omit to use ``report.terms`` in report order.
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Horizontal coefficient plot in fitted units. Crosses mark estimates without bounds.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If coefficients are absent, an equation or term is unknown, or terms are empty or repeated.

        Examples:
            >>> import json
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> report = econ.report(json.loads(econ.schema.get("report_spec.schema.json"))["examples"][0])
            >>> _ = report.plot.coefficients(terms=["intercept", "x"], ax=Figure().subplots())
        """
        report = self._obj
        equations = report.equations if equation is None else [_equation(report, equation)]
        coefficients = report.coefficients
        if not coefficients:
            raise ValueError("No coefficients in this report")
        selected = [terms] if isinstance(terms, str) else list(terms) if terms is not None else report.terms
        if not selected or len(set(selected)) != len(selected) or not set(selected).issubset(report.terms):
            raise ValueError(f"Choose distinct terms from {report.terms}")
        lookup = {(row["equation"], row["term"]): row for row in coefficients}
        try:
            rows = [lookup[name, term] for name in equations for term in selected]
        except KeyError as error:
            raise ValueError(f"Missing coefficient for {error.args[0]}") from error
        labels = [row["term"] if len(equations) == 1 else f"{row['equation']} · {row['term']}" for row in rows]
        positions = range(len(rows) - 1, -1, -1)
        title = f"Coefficients · {equations[0]}" if len(equations) == 1 else "Coefficients by equation"
        own_figure = ax is None
        ax = _report_axes(ax, title=title, xlabel="Estimate", ylabel="", grid="x")
        if own_figure and len(rows) > 8 and (figure := ax.get_figure(root=True)) is not None:
            figure.set_figheight(min(36, 1.6 + 0.3 * len(rows)))
        ax.axvline(0, color=_MUTED, linewidth=0.8)
        points = (
            (y, row["estimate"], row.get("lower"), row.get("upper")) for y, row in zip(positions, rows, strict=True)
        )
        _intervals(ax, points, report.level, horizontal=True, band=_band(report, report.coefficient_band))
        ax.set_yticks(positions, labels, parse_math=False, usetex=False)
        _clear_intervals(ax)
        return ax

    def predictions(self, *, equation: str | None = None, ax: Axes | None = None) -> Axes:
        """Show separate prediction rows or a forecast path with reported uncertainty.

        Args:
            equation: Exact equation name. Required when the model has multiple equations.
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Estimates by one-based prediction row or forecast step in response units
                (conditional variance for GARCH). Consecutive forecast intervals
                form a ribbon with gaps at missing bounds. Isolated intervals and
                separate prediction rows appear as vertical segments.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If the equation is unknown or ambiguous or no predictions are available.

        Examples:
            >>> import json
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> report = econ.report(json.loads(econ.schema.get("report_spec.schema.json"))["examples"][0])
            >>> _ = report.plot.predictions(ax=Figure().subplots())
        """
        report = self._obj
        name = _equation(report, equation)
        rows = [row for row in report.predictions if row["equation"] == name]
        forecast = report.horizon > 0
        steps = [row["step"] for row in rows]
        estimates = [value if (value := row.get("estimate")) is not None else float("nan") for row in rows]
        bounds = [
            (row["step"], low, high)
            for row in rows
            if (low := row.get("lower")) is not None and (high := row.get("upper")) is not None
        ]
        has_estimates = any(row.get("estimate") is not None for row in rows)
        if not bounds and not has_estimates:
            raise ValueError(f"No predictions available for {name!r}")
        ax = _report_axes(
            ax,
            title="Forecast" if forecast else "Predictions",
            xlabel="Forecast step" if forecast else "Prediction row",
            ylabel=_units(report, name),
        )
        color = _SERIES[0]
        if has_estimates:
            (line,) = ax.plot(steps, estimates, "o-" if forecast else "o", markersize=4, label="Estimate")
            color = line.get_color()
        if bounds:
            label = f"{report.level * 100:g}% {_band(report, report.prediction_band)}"
            if forecast:
                _fan_band(
                    ax,
                    steps,
                    [row.get("lower") for row in rows],
                    [row.get("upper") for row in rows],
                    color=color,
                    label=label,
                )
            else:
                x, lower, upper = zip(*bounds, strict=True)
                ax.vlines(x, lower, upper, color=color, linewidth=2, alpha=0.65, label=label)
        _integer_ticks(ax)
        if bounds:
            _legend(ax)
            _clear_intervals(ax)
        return ax

    def fitted(self, *, equation: str | None = None, ax: Axes | None = None) -> Axes:
        """Compare fitted values with retained observations when the report supplies both.

        Args:
            equation: Exact equation name. Required when the model has multiple equations.
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Fitted values in response units (conditional variance for GARCH) by
                original zero-based row. Reports without observations show only the fit.
                Linear state reports show retrospective smoothed signals across
                all calendar positions, including dates without measurements.
                Basic Kalman reports omit fitted values.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If the equation is unknown or ambiguous, fitted values are absent or sample rows differ.

        Examples:
            >>> import json
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> report = econ.report(json.loads(econ.schema.get("report_spec.schema.json"))["examples"][0])
            >>> _ = report.plot.fitted(ax=Figure().subplots())
        """
        report = self._obj
        name = _equation(report, equation)
        fitted = _series(report, name, "fitted", report.fitted)
        response = report.response
        observed = _series(report, name, "response", response) if response is not None else None
        title = "Smoothed signal · full sample" if report.model == "linear_state" else "In-sample fit"
        ax = _report_axes(ax, title=title, xlabel="Original row (zero-based)", ylabel=_units(report, name))
        if observed is not None:
            ax.plot(report.rows, observed, "o", color=_MUTED, markersize=5, label="Observed")
        ax.plot(report.rows, fitted, ".-", label="Fitted")
        _integer_ticks(ax)
        if observed is not None:
            _legend(ax)
        return ax

    def residuals(
        self, *, equation: str | None = None, against: Literal["row", "fitted"] = "row", ax: Axes | None = None
    ) -> Axes:
        """Inspect reported residuals around zero by original row or fitted value.

        Args:
            equation: Exact equation name. Required when the model has multiple equations.
            against: Use "row" for original zero-based rows (default) or "fitted" for fitted values.
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Residuals in the report's original units, without standardization.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If the equation is unknown or ambiguous, the horizontal axis is invalid,
                or the required sample values are absent or misaligned.

        Examples:
            >>> import json
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> report = econ.report(json.loads(econ.schema.get("report_spec.schema.json"))["examples"][0])
            >>> _ = report.plot.residuals(against="fitted", ax=Figure().subplots())
        """
        report = self._obj
        name = _equation(report, equation)
        if against not in ("row", "fitted"):
            raise ValueError("Choose against='row' or against='fitted'")
        residuals = _series(report, name, "residuals", report.residuals)
        x = report.rows if against == "row" else _series(report, name, "fitted", report.fitted)
        xlabel = "Original row (zero-based)" if against == "row" else "Fitted value"
        ax = _report_axes(ax, title=f"Residuals · {name}", xlabel=xlabel, ylabel="Residual")
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        ax.scatter(x, residuals, s=22, alpha=0.8)
        if against == "row":
            _integer_ticks(ax)
        return ax
