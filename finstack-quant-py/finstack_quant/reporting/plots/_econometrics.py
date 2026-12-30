"""Study forecasts, information updates, economic shocks and sector output.

Examples:
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> spec = {"names": ["output"], "lags": 1, "intercept": True, "horizon": 4}
    >>> fit = econ.var([[0], [1], [0], [2], [1], [2], [3]], spec)
    >>> left, right = Figure().subplots(1, 2)
    >>> _ = fit.plot.impulse_response("output", "output", ax=left)
    >>> _ = fit.plot.variance_decomposition("output", ax=right)
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._style import (
    _INK,
    _MUTED,
    _axes,
    _fan_band,
    _font,
    _integer_ticks,
    _legend,
    _money_axis_drawn,
    _percent,
    _sign_colors,
    _waterfall,
)

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes
    import numpy.typing as npt

    from finstack_quant.econ import ArimaFit, DecompositionFit, ForecastExplanation, ForecastSummary, KalmanFit, VarFit


def _index(names: list[str], name: str | None) -> int:
    if name not in names:
        raise ValueError(f"Unknown or missing series {name!r}. Available series {names}")
    return names.index(name)


def _var_title(fit: VarFit, title: str) -> str:
    return title if fit.stable else f"{title} · unstable VAR"


def _forecast_title(summary: ForecastSummary) -> str:
    return f"{summary.issuer} · {summary.target} · h={summary.horizon} · {summary.policy} release"


class KalmanFitPlots(_ObjectPlots):
    """Compare a latent state before and after each Kalman measurement update.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> import json
    >>> spec = json.loads(econ.schema.get("kalman_spec.schema.json"))["examples"][0]
    >>> fit = econ.kalman([10, None, 12], spec)
    >>> len(fit.plot(smoothed=True, ax=Figure().subplots()).lines)
    3
    """

    __slots__ = ()
    _obj: KalmanFit

    def __call__(self, *, state: int = 0, smoothed: bool = False, ax: Axes | None = None) -> Axes:
        """Compare a latent state before and after each Kalman measurement update.

        Args:
            state: Integer index from zero through ``fit.states - 1`` in the model's
                state vector. Defaults to the first state. Boolean indices are invalid.
            smoothed: Set to True to add the retrospective state estimate using
                all observations, including later dates. Defaults to False.
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Means in the selected state's units by one-based period. The
                prediction uses earlier data and the filter adds current measurements.
                A date with no measurements retains its place and the two means agree.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If state is outside the fitted dimensions or a requested path is misaligned.

        Examples:
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> import json
            >>> spec = json.loads(econ.schema.get("kalman_spec.schema.json"))["examples"][0]
            >>> fit = econ.kalman([10, None, 12], spec)
            >>> len(fit.plot(smoothed=True, ax=Figure().subplots()).lines)
            3
        """
        fit = self._obj
        n, width = fit.periods, fit.states
        if isinstance(state, bool) or not isinstance(state, int) or not 0 <= state < width:
            raise ValueError(f"Expected a zero-based state index below {width}")
        paths = [(fit.predicted_mean, "Predicted", ":"), (fit.filtered_mean, "Filtered", "-")]
        if smoothed:
            paths.append((fit.smoothed_mean, "Smoothed (retrospective)", "--"))
        if not n or any(len(path) != n * width for path, _, _ in paths):
            raise ValueError("Expected one state vector per observation period")
        ax = _axes(ax, title=f"Kalman state · index {state}", xlabel="Observation", ylabel="State mean")
        for path, label, style in paths:
            ax.plot(range(1, n + 1), path[state::width], linestyle=style, marker="." if n == 1 else None, label=label)
        _integer_ticks(ax)
        _legend(ax)
        return ax


def forecast_fan(
    center: npt.ArrayLike,
    *,
    variance: npt.ArrayLike | None = None,
    lower: npt.ArrayLike | None = None,
    upper: npt.ArrayLike | None = None,
    periods: npt.ArrayLike | None = None,
    label: str = "Forecast",
    ylabel: str = "Value",
    band: str = "P10 to P90",
    ax: Axes | None = None,
) -> Axes:
    """Draw a forecast path with pointwise uncertainty from a model's output.

    Supply marginal variances or a pair of bounds. All vectors share the same
    positional order. A missing center breaks the line. A missing bound or
    variance leaves a gap in the fan. Use None or NaN for missing values.

    Args:
        center: Nonempty vector of means, medians or other point forecasts in
            target units. Pass the mean when using variance.
        variance: Nonnegative variance per period in squared target units. Draws
            nested bands at one and two standard deviations around the mean,
            without assigning coverage probabilities. Omit for supplied bounds.
        lower: Lower endpoints in target units, aligned with center. Supply with
            upper and omit variance for asymmetric or empirical intervals.
        upper: Upper endpoints in target units, at least as large as lower.
        periods: Strictly increasing numeric positions, defaulting to steps 1 to
            the length of center. Include gaps as rows with missing values.
        label: Legend label for the center line. Defaults to "Forecast".
        ylabel: Name and units of the vertical axis. Defaults to "Value".
        band: Legend text for supplied bounds. Defaults to "P10 to P90". Set this
            to the actual coverage or quantiles. Ignored for variances.
        ax: Destination Matplotlib axes. Omit to create a figure.

    Returns:
        Axes: The center line with shaded bands and whiskers at isolated periods.
            All coordinates retain the supplied units.

    Raises:
        ValueError: Inputs are misaligned or infinite, positions are invalid,
            uncertainty is missing or ambiguous, a variance is negative, bounds
            cross or no complete interval is available.
        ModuleNotFoundError: Matplotlib is unavailable.

    Examples:
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.reporting import plots
        >>> ax = Figure().subplots()
        >>> plots.forecast_fan([4, 6], lower=[2, 3], upper=[5, 8], ax=ax) is ax
        True
    """
    import numpy as np

    mean = np.asarray(center, dtype=float)
    if mean.ndim != 1 or not mean.size or np.isinf(mean).any():
        raise ValueError("Supply a nonempty one-dimensional forecast without infinities.")
    x = np.arange(1, mean.size + 1) if periods is None else np.asarray(periods, dtype=float)
    if x.shape != mean.shape or not np.isfinite(x).all() or (np.diff(x) <= 0).any():
        raise ValueError("Supply one strictly increasing finite position per forecast.")
    if variance is not None and lower is None and upper is None:
        var = np.asarray(variance, dtype=float)
        if var.shape != mean.shape or (var < 0).any() or np.isinf(var).any():
            raise ValueError("Supply one nonnegative variance per forecast.")
        sd = np.sqrt(var)
        bands = [(mean - 2 * sd, mean + 2 * sd, "±2 SD", 0.12), (mean - sd, mean + sd, "±1 SD", 0.24)]
    elif variance is None and lower is not None and upper is not None:
        lo, hi = np.asarray(lower, dtype=float), np.asarray(upper, dtype=float)
        if (
            lo.shape != mean.shape
            or hi.shape != mean.shape
            or np.isinf(lo).any()
            or np.isinf(hi).any()
            or (lo > hi).any()
        ):
            raise ValueError("Supply ordered lower and upper bounds aligned with the forecast.")
        bands = [(lo, hi, band, 0.2)]
    else:
        raise ValueError("Supply either variance or both lower and upper bounds.")
    if not (np.isfinite(bands[0][0]) & np.isfinite(bands[0][1])).any():
        raise ValueError("Supply at least one complete forecast interval.")
    ax = _axes(ax, title="Forecast", xlabel="Forecast period", ylabel=ylabel)
    (line,) = ax.plot(x, mean, marker="o" if len(x) <= 24 else None, markersize=4, label=label)
    for low, high, name, alpha in bands:
        _fan_band(ax, x, low, high, label=name, color=line.get_color(), alpha=alpha)
    if periods is None:
        _integer_ticks(ax)
    _legend(ax)
    return ax


def _forecast_path(
    forecasts: list[float],
    variance: list[float],
    horizon: int,
    title: str,
    history: Sequence[float] | None,
    ax: Axes | None,
) -> Axes:
    if not horizon or len(forecasts) != horizon or len(variance) != horizon:
        raise ValueError("Expected one forecast and variance per horizon")
    if history is not None and not len(history):
        raise ValueError("History must include the final observation")
    ax = _axes(ax, title=title, xlabel="Periods from forecast origin", ylabel="Series value")
    if history is not None:
        ax.plot(range(1 - len(history), 1), history, label="Observed", marker="." if len(history) == 1 else None)
        ax.axvline(0, color=_MUTED, linestyle=":", linewidth=0.9)
    return forecast_fan(forecasts, variance=variance, label="Conditional mean", ax=ax)


class ArimaFitPlots(_ObjectPlots):
    """Plot the conditional mean and forecast uncertainty alongside optional history.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> spec = {"p": 0, "d": 1, "q": 0, "intercept": True, "select_p": False, "horizon": 2}
    >>> y = [1, 3, 4, 7, 9]
    >>> fit = econ.arima(y, spec)
    >>> ax = fit.plot(history=y, ax=Figure().subplots())
    >>> ax.lines[-1].get_xdata().tolist()
    [1, 2]
    """

    __slots__ = ()
    _obj: ArimaFit

    def __call__(self, *, history: Sequence[float] | None = None, ax: Axes | None = None) -> Axes:
        """Plot the conditional mean and forecast uncertainty alongside optional history.

        Args:
            history: Optional nonempty trailing window ending at the forecast
                origin, oldest observation first. Supply original levels even
                when the model uses differencing. Omit to show forecasts alone.
                The plot assumes one observation per period and does not check
                the supplied values against the estimation sample.
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Conditional means with bands of one and two forecast error
                standard deviations. The bands include future innovations with
                coefficients held fixed. With history, zero marks the final
                observation. Bands start at step one.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If history is empty or forecast dimensions disagree.

        Examples:
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> spec = {"p": 0, "d": 1, "q": 0, "intercept": True, "select_p": False, "horizon": 2}
            >>> y = [1, 3, 4, 7, 9]
            >>> fit = econ.arima(y, spec)
            >>> ax = fit.plot(history=y, ax=Figure().subplots())
            >>> ax.lines[-1].get_xdata().tolist()
            [1, 2]
        """
        fit = self._obj
        return _forecast_path(fit.forecasts, fit.forecast_variance, fit.spec["horizon"], "ARIMA forecast", history, ax)


class VarFitPlots(_ObjectPlots):
    """Plot a VAR forecast, impulse response or forecast error variance decomposition.

    Responses and variance shares use the fitted Cholesky ordering in
    ``fit.spec["names"]``. Reordering the input columns can change both.
    The default title flags unstable fits even when finite forecasts exist.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> spec = {"names": ["output"], "lags": 1, "intercept": True, "horizon": 2}
    >>> fit = econ.var([[0], [1], [0], [2], [1], [2], [3]], spec)
    >>> fit.plot(ax=Figure().subplots()).get_ylabel()
    'Series value'
    """

    __slots__ = ()
    _obj: VarFit

    def __call__(
        self, *, series: str | None = None, history: Sequence[float] | None = None, ax: Axes | None = None
    ) -> Axes:
        """Plot the conditional mean and forecast uncertainty alongside optional history.

        Args:
            series: Exact entry in ``fit.spec["names"]``. Required for a multivariate
                VAR. A univariate VAR defaults to its only series.
            history: Optional nonempty observations for the selected series in
                chronological order through the fit date. Supply any trailing
                window in the original series units. The default shows only the
                forecast.
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Conditional means with bands of one and two forecast error
                standard deviations. The bands include future innovations with
                coefficients held fixed. With history, zero marks the final
                observation. Bands start at step one.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If the selection is ambiguous or unknown, history is empty, or forecast dimensions disagree.

        Examples:
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> spec = {"names": ["output"], "lags": 1, "intercept": True, "horizon": 2}
            >>> fit = econ.var([[0], [1], [0], [2], [1], [2], [3]], spec)
            >>> fit.plot(ax=Figure().subplots()).get_ylabel()
            'Series value'
        """
        fit = self._obj
        spec = fit.spec
        names, horizon = spec["names"], spec["horizon"]
        if series is None and len(names) == 1:
            series = names[0]
        index = _index(names, series)
        forecasts = fit.forecasts
        covariance = fit.forecast_covariance
        width = len(names)
        if len(forecasts) != horizon * width or len(covariance) != horizon * width * width:
            raise ValueError("Expected one forecast per horizon and series")
        return _forecast_path(
            forecasts[index::width],
            covariance[index * (width + 1) :: width * width],
            horizon,
            _var_title(fit, f"VAR forecast · {series}"),
            history,
            ax,
        )

    def impulse_response(self, response: str, shock: str, *, ax: Axes | None = None) -> Axes:
        """Trace the response to a one-standard-deviation orthogonalized VAR shock.

        Args:
            response: Exact fitted series name of the response equation.
            shock: Exact fitted series name identifying the Cholesky innovation.
                The fitted column order determines which series respond on impact.
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Impulse response in the response series' original units from
                impact at step zero through the last requested horizon.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If a name is unknown or the response tensor has the wrong size.

        Examples:
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> spec = {"names": ["output"], "lags": 1, "intercept": True, "horizon": 2}
            >>> fit = econ.var([[0], [1], [0], [2], [1], [2], [3]], spec)
            >>> ax = fit.plot.impulse_response("output", "output", ax=Figure().subplots())
            >>> ax.lines[0].get_xdata().tolist()
            [0, 1, 2]
        """
        fit = self._obj
        names = fit.spec["names"]
        width = len(names)
        horizon = fit.spec["horizon"]
        offset = _index(names, response) * width + _index(names, shock)
        if len(fit.irf) != (horizon + 1) * width * width:
            raise ValueError("Expected an impact matrix and one response matrix per forecast step")
        title = _var_title(fit, f"{response} response to {shock} shock")
        ax = _axes(ax, title=title, xlabel="Periods after shock", ylabel=f"Response ({response})")
        ax.plot(range(horizon + 1), fit.irf[offset :: width * width], marker="o", markersize=3)
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        _integer_ticks(ax)
        return ax

    def variance_decomposition(self, response: str, *, ax: Axes | None = None) -> Axes:
        """Split forecast error variance by orthogonalized VAR shock at each horizon.

        Args:
            response: Exact fitted series name of the equation whose variance is
                explained.
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Stacked shares in fitted shock order with percentage ticks.
                Step one uses the impact responses. Each later step includes
                responses through the preceding lag.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If the response name is unknown or the variance share tensor is misaligned.

        Examples:
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> spec = {"names": ["output"], "lags": 1, "intercept": True, "horizon": 2}
            >>> fit = econ.var([[0], [1], [0], [2], [1], [2], [3]], spec)
            >>> ax = fit.plot.variance_decomposition("output", ax=Figure().subplots())
            >>> len(ax.patches)
            2
        """
        fit = self._obj
        import numpy as np

        names = fit.spec["names"]
        width = len(names)
        horizon = fit.spec["horizon"]
        index = _index(names, response)
        shares = np.asarray(fit.fevd).reshape(horizon, width, width)[:, index, :]
        title = _var_title(fit, f"Forecast error variance · {response}")
        ax = _axes(ax, title=title, xlabel="Forecast horizon (periods)", ylabel="Share of variance")
        bottom = np.zeros(horizon)
        for name, values in zip(names, shares.T, strict=True):
            ax.bar(range(1, horizon + 1), values, bottom=bottom, label=name)
            bottom += values
        ax.set_ylim(0, 1.15)
        _integer_ticks(ax)
        _percent(ax)
        _legend(ax)
        return ax


class ForecastSummaryPlots(_ObjectPlots):
    """Compare signed bias, mean absolute error and root mean square error.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> import json
    >>> spec = json.loads(econ.schema.get("forecast_evaluation_spec.schema.json"))["examples"][0]
    >>> summary = econ.evaluate_forecasts(spec).summaries[0]
    >>> ax = summary.plot(ax=Figure().subplots())
    >>> len(ax.containers)
    3
    """

    __slots__ = ()
    _obj: ForecastSummary

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare signed bias, mean absolute error and root mean square error.

        Args:
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Three bars per model in target units. Bias is mean forecast
                minus actual, so a positive bar indicates overprediction. MAE
                and RMSE measure error magnitude. The axis label gives the common
                sample size and the title identifies the release policy.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If the summary has no matched model scores.

        Examples:
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> import json
            >>> spec = json.loads(econ.schema.get("forecast_evaluation_spec.schema.json"))["examples"][0]
            >>> summary = econ.evaluate_forecasts(spec).summaries[0]
            >>> ax = summary.plot(ax=Figure().subplots())
            >>> len(ax.containers)
            3
        """
        summary = self._obj
        scores = summary.scores
        if not scores:
            raise ValueError("Expected at least one matched forecast score")
        ax = _axes(
            ax,
            title=_forecast_title(summary),
            xlabel=f"Model · {summary.matched} matched",
            ylabel=f"Error ({summary.unit})",
        )
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        metrics: tuple[Literal["bias", "mae", "rmse"], ...] = ("bias", "mae", "rmse")
        for i, metric in enumerate(metrics):
            ax.bar(
                [j + (i - 1) * 0.25 for j in range(len(scores))],
                [score[metric] for score in scores.values()],
                width=0.24,
                label="Bias" if metric == "bias" else metric.upper(),
            )
        ax.margins(y=0.22)
        ax.set_xticks(range(len(scores)), list(scores), rotation=25, ha="right", rotation_mode="anchor")
        _legend(ax)
        return ax

    def quantile_calibration(self, *, ax: Axes | None = None) -> Axes:
        """Compare observed forecast quantile coverage with the nominal probability.

        Args:
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Nominal probability against the fraction of actuals at or
                below each forecast quantile, including ties. Both axes use
                percentage ticks. Each level uses its own scored observations.
                Models without scored quantiles are omitted.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If no model provides scored forecast quantiles.

        Examples:
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> import json
            >>> spec = json.loads(econ.schema.get("forecast_evaluation_spec.schema.json"))["examples"][0]
            >>> summary = econ.evaluate_forecasts(spec).summaries[0]
            >>> ax = summary.plot.quantile_calibration(ax=Figure().subplots())
            >>> ax.lines[-1].get_xdata().tolist()
            [0.1, 0.5, 0.9]
        """
        summary = self._obj
        paths = [(model, s["quantiles"]) for model, s in summary.scores.items() if s["quantiles"]]
        if not paths:
            raise ValueError("Expected at least one scored forecast quantile")
        ax = _axes(ax, title=_forecast_title(summary), xlabel="Nominal quantile", ylabel="Observed coverage")
        from matplotlib.ticker import PercentFormatter

        ax.plot([0, 1], [0, 1], color=_MUTED, linestyle="--", linewidth=1)
        for name, scores in paths:
            ax.plot([q["level"] for q in scores], [q["coverage"] for q in scores], marker="o", label=name)
        ax.set(xlim=(-0.03, 1.03), ylim=(-0.03, 1.03))
        ax.xaxis.set_major_formatter(PercentFormatter(xmax=1))
        _percent(ax)
        _legend(ax)
        return ax


class ForecastExplanationPlots(_ObjectPlots):
    """Explain revisions before publication and forecast errors after publication.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> report = econ.explain_forecast({
    ...     "target": "FCF (USDm)",
    ...     "period": 4,
    ...     "decision": 10,
    ...     "components": [{"model": "plan", "weight": 1, "forecast": 10}],
    ...     "update": {
    ...         "decision": 15,
    ...         "components": [{"model": "plan", "weight": 1, "forecast": 12, "revised": 11}],
    ...     },
    ... })
    >>> ax = report.plot(ax=Figure().subplots())
    >>> float(ax.patches[-1].get_height())
    12.0
    """

    __slots__ = ()
    _obj: ForecastExplanation

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Reconcile two pre-publication forecasts in a revision waterfall.

        Args:
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Original and updated totals in target units with signed changes
                for revisions, news, assumptions, refitting, reweighting and
                membership, in that order. Zero contributions are omitted.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If the report lacks an update or any component of the change.

        Examples:
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> report = econ.explain_forecast({
            ...     "target": "FCF (USDm)",
            ...     "period": 4,
            ...     "decision": 10,
            ...     "components": [{"model": "plan", "weight": 1, "forecast": 10}],
            ...     "update": {
            ...         "decision": 15,
            ...         "components": [{"model": "plan", "weight": 1, "forecast": 12, "revised": 11}],
            ...     },
            ... })
            >>> ax = report.plot(ax=Figure().subplots())
            >>> float(ax.patches[-1].get_height())
            12.0
        """
        report = self._obj
        from itertools import accumulate

        update = report.update
        if update is None:
            raise ValueError("Expected a forecast explanation with a complete update")
        updated = update.get("forecast")
        drivers = [
            ("Revisions", update.get("revisions")),
            ("News", update.get("news")),
            ("Assumptions", update.get("assumptions")),
            ("Refit", update.get("refit")),
            ("Weights", update.get("reweight")),
            ("Membership", update.get("membership")),
        ]
        if updated is None or any(value is None for _, value in drivers):
            raise ValueError("Expected a forecast explanation with a complete update")
        steps = [value for _, value in drivers if value]
        labels = ["Original", *[label for label, value in drivers if value], "Updated"]
        # Running levels position the floating bars. Both totals come from the engine.
        offsets = list(accumulate(steps, initial=report.forecast))
        ax = _axes(ax, title=f"Forecast revision · {report.target}", xlabel="", ylabel="Target value")
        bars = ax.bar(
            range(len(labels)),
            [report.forecast, *steps, updated],
            bottom=[0, *offsets[:-1], 0],
            color=[_INK, *_sign_colors(steps), _INK],
        )
        ax.bar_label(
            bars,
            labels=[f"{report.forecast:.3g}", *[f"{v:+.3g}" for v in steps], f"{updated:.3g}"],
            padding=3,
            fontsize=8,
            color=_INK,
            fontfamily=_font(mono=True),
        )
        ax.margins(y=0.15)
        for i, level in enumerate(offsets):
            ax.plot([i + 0.4, i + 0.6], [level, level], color=_MUTED, linewidth=0.8)
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        ax.set_xticks(range(len(labels)), labels, rotation=25, ha="right", rotation_mode="anchor")
        return ax

    def error_breakdown(self, *, ax: Axes | None = None) -> Axes:
        """Show why the original forecast missed the published outcome.

        Args:
            ax: Matplotlib axes to draw on. Omit to create a new figure.

        Returns:
            Axes: Waterfall in target units. Positive contributions increase the
                forecast minus actual. Rerun models split into driver and residual
                effects. Other models contribute to the unattributed bar. When the
                actual was revised, the final step is first minus revised actual
                and the total uses the revised release.

        Raises:
            ValueError: The explanation has no published actual.
            ModuleNotFoundError: Matplotlib is unavailable.

        Examples:
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> report = econ.explain_forecast({
            ...     "target": "FCF (USD m)",
            ...     "period": 4,
            ...     "decision": 10,
            ...     "components": [{"model": "plan", "weight": 1, "forecast": 10}],
            ...     "actual": {"first": 8, "first_day": 20},
            ... })
            >>> ax = report.plot.error_breakdown(ax=Figure().subplots())
            >>> float(ax.patches[-1].get_height())
            2.0
        """
        report = self._obj
        error = report.error
        if error is None:
            raise ValueError("Expected a forecast explanation with a published actual")
        parts = {
            "Drivers": error.get("driver_error"),
            "Residual": error.get("residual_error"),
            "Unattributed": error["unattributed"],
            "Revision": error.get("revision"),
        }
        steps = {name: value for name, value in parts.items() if value is not None and value != 0}
        latest = error.get("latest_error")
        total = ("First error", error["first_error"]) if latest is None else ("Revised error", latest)
        ax = _axes(ax, title="Forecast minus actual", xlabel="", ylabel=report.target)
        _waterfall(ax, list(steps), list(steps.values()), total)
        _money_axis_drawn(ax, report.target)
        return ax


class DecompositionFitPlots(_ObjectPlots):
    """Compare the technology and final demand effects on each sector's output.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> base = {"sectors": ["A"], "transactions": [[10]], "final_demand": [90]}
    >>> current = {"sectors": ["A"], "transactions": [[12]], "final_demand": [108]}
    >>> fit = econ.decompose({"base": base, "current": current})
    >>> ax = fit.plot(ax=Figure().subplots())
    >>> len(ax.patches)
    2
    """

    __slots__ = ()
    _obj: DecompositionFit

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare the technology and final demand effects on each sector's output.

        Args:
            ax: Existing axes for the chart. Omit to create a new figure.

        Returns:
            Axes: Paired effects in sector order with diamonds for the overall
                change. Additive effects start at zero in table units.
                Multiplicative effects start at one, the unchanged output ratio.

        Raises:
            ModuleNotFoundError: If Matplotlib is unavailable.
            ValueError: If sector labels are empty or the contribution vectors do not align.

        Examples:
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> base = {"sectors": ["A"], "transactions": [[10]], "final_demand": [90]}
            >>> current = {"sectors": ["A"], "transactions": [[12]], "final_demand": [108]}
            >>> fit = econ.decompose({"base": base, "current": current})
            >>> ax = fit.plot(ax=Figure().subplots())
            >>> len(ax.patches)
            2
        """
        fit = self._obj
        labels = fit.sectors
        n = len(labels)
        if not n or any(len(values) != n for values in (fit.technology, fit.final_demand, fit.change)):
            raise ValueError("Expected technology, demand and output changes for each sector")
        ratio = fit.method == "multiplicative"
        base = 1 if ratio else 0
        ax = _axes(
            ax,
            title="Sector output decomposition",
            xlabel="Sector",
            ylabel="Output ratio" if ratio else "Change (table units)",
        )
        ax.axhline(base, color=_MUTED, linewidth=0.8)
        for offset, label, values in [
            (-0.18, "Technology", fit.technology),
            (0.18, "Final demand", fit.final_demand),
        ]:
            ax.bar([j + offset for j in range(n)], [v - base for v in values], width=0.34, bottom=base, label=label)
        ax.scatter(range(n), fit.change, marker="D", s=28, color=_INK, label="Total", zorder=3)
        ax.set_xticks(range(n), labels, rotation=25, ha="right", rotation_mode="anchor")
        _legend(ax)
        return ax
