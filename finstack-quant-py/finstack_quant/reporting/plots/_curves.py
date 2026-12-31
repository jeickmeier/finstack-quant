"""Inspect market term structures and the support for fitted curves.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import ForwardCurve
>>> curve = ForwardCurve.flat("USD-SOFR", "2025-01-01", 0.04, "act_360")
>>> ax = Figure().subplots()
>>> curve.plot(ax=ax) is ax
True
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import _INK, _MUTED, _axes, _legend, _log_axis, _percent

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.core.market_data import ForwardCurve, InflationCurve, PriceCurve
    from finstack_quant.curve_fit import Diagnostics, PublishedCurve
    from finstack_quant.models.rates.dtsm import YieldForecast, YieldPanel, YieldPca


class ForwardCurvePlots(_ObjectPlots):
    """Charts of a ``ForwardCurve``, reached as ``curve.plot``.

    ``curve.plot()`` shows instantaneous forward rates.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import ForwardCurve
    >>> curve = ForwardCurve.flat("USD-SOFR", "2025-01-01", 0.04, "act_360")
    >>> ax = curve.plot(ax=Figure().subplots())
    >>> assert abs(ax.lines[0].get_ydata()[0] - 0.04) < 1e-12
    >>> curve.plot(label="Base", ax=Figure().subplots()).get_legend_handles_labels()[1]
    ['Base']
    """

    __slots__ = ()
    _obj: ForwardCurve

    def __call__(self, *, until: float | None = None, label: str | None = None, ax: Axes | None = None) -> Axes:
        """Inspect instantaneous projection forwards, including jumps between pillars.

        Rust evaluates the instantaneous derivative on the curve's own year-fraction
        clock.

        Parameters
        ----------
        until : float or None
            Last maturity to draw, in years. None stops at the last knot. A later
            maturity shows what the curve's extrapolation projects beyond its data.
        label : str or None
            Legend entry for this line, such as ``"+15 bp"`` when overlaying a
            shocked curve. Defaults to the curve ID and base date.
        ax : Axes or None
            Existing axes to overlay or None for a new figure.

        Returns:
        -------
        Axes
            Continuous annual rates as percentages from the first knot to ``until``.
            These are instantaneous forwards. Contractual period fixings also
            require the index accrual fraction.

        Raises:
        ------
        ValueError
            If ``until`` is not after the first knot, or the curve cannot evaluate
            a factor or derivative.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        curve = self._obj
        import numpy as np

        knots = curve.knots
        end = knots[-1] if until is None else until
        if end <= knots[0]:
            raise ValueError(f"until must be after the first knot at {knots[0]} years, got {end}")
        knots = [t for t in knots if t <= end]
        # Sample both sides of a knot so a derivative jump draws vertically.
        times = np.unique(
            np.concatenate([
                np.linspace(knots[0], end, 251),
                knots,
                np.nextafter(knots[1:-1], -np.inf),
                np.nextafter(knots[1:-1], np.inf),
            ])
        )
        rates = [curve.instantaneous_forward(float(t)) for t in times]
        ax = _axes(ax, title="Instantaneous forwards", xlabel="Maturity (years)", ylabel="Continuous rate")
        ax.plot(times, rates, label=label or f"{curve.id} · {curve.base_date}")
        _percent(ax)
        _legend(ax)
        return ax


class InflationCurvePlots(_ObjectPlots):
    """Charts of a ``InflationCurve``, reached as ``curve.plot``.

    ``curve.plot()`` shows annualized inflation from the base CPI.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import InflationCurve
    >>> cpi = InflationCurve(
    ...     "CPI",
    ...     "2025-01-01",
    ...     [(0.0, 300.0), (1.0, 306.0)],
    ...     series={
    ...         "series_id": "US-CPI-U",
    ...         "reference_base": "1982-84=100",
    ...         "seasonally_adjusted": False,
    ...         "currency": "USD",
    ...         "selection": "first",
    ...     },
    ...     day_count="act_365f",
    ...     interp="log_linear",
    ...     extrapolation="extend",
    ... )
    >>> ax = cpi.plot(ax=Figure().subplots())
    >>> assert abs(ax.lines[0].get_ydata()[0] - 0.02) < 1e-12
    """

    __slots__ = ()
    _obj: InflationCurve

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Show annualized inflation from the base CPI to each positive maturity.

        Knot times are years from the base date.

        Parameters
        ----------
        ax : Axes or None
            Existing axes to overlay or None for a new figure.

        Returns:
        -------
        Axes
            Rust-computed compound annual growth rates in decimals, formatted as percentages.

        Raises:
        ------
        ValueError
            If the grid has no positive maturity or the curve rejects a CPI lookup.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        curve = self._obj
        times = [t for t in curve.knots if t > 0]
        if not times:
            raise ValueError("An inflation curve needs a positive maturity")
        rates = [curve.inflation_rate(0.0, t) for t in times]
        ax = _axes(ax, title="Zero-coupon inflation", xlabel="Maturity (years)", ylabel="Annualized inflation")
        ax.plot(times, rates, marker="o", label=f"{curve.id} · {curve.base_date}")
        _percent(ax)
        _legend(ax)
        return ax


class PriceCurvePlots(_ObjectPlots):
    """Charts of a ``PriceCurve``, reached as ``curve.plot``.

    ``curve.plot()`` shows the forward strip.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import PriceCurve
    >>> strip = PriceCurve(
    ...     "WTI",
    ...     "2025-01-01",
    ...     [(0.0, 70.0), (1.0, 72.0)],
    ...     kind="price",
    ...     day_count="act_365f",
    ...     interp="linear",
    ...     extrapolation="flat",
    ... )
    >>> ax = strip.plot(ax=Figure().subplots())
    >>> list(ax.lines[0].get_ydata()) == strip.prices
    True
    """

    __slots__ = ()
    _obj: PriceCurve

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Display the quoted forward strip for a commodity or volatility index.

        A ``vol_index`` curve carries volatility index points.

        Parameters
        ----------
        ax : Axes or None
            Existing axes for the same price unit or None for a new figure.

        Returns:
        -------
        Axes
            Forward prices against maturity in years. Values retain their original
            price or index units, including negative commodity prices.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        curve = self._obj
        unit = "Volatility index points" if curve.kind == "vol_index" else "Forward price"
        ax = _axes(ax, title="Forward strip", xlabel="Maturity (years)", ylabel=unit)
        ax.plot(curve.knots, curve.prices, marker="o", label=f"{curve.id} · {curve.base_date}")
        _legend(ax)
        return ax


class YieldForecastPlots(_ObjectPlots):
    """Charts of a ``YieldForecast``, reached as ``forecast.plot``.

    ``forecast.plot()`` shows the forecast yields with their 95% band.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.rates import dtsm
    >>> panel = dtsm.YieldPanel(
    ...     [1.0, 2.0, 5.0, 10.0],
    ...     [
    ...         [0.022, 0.025, 0.032, 0.033],
    ...         [0.020, 0.027, 0.030, 0.037],
    ...         [0.023, 0.026, 0.033, 0.035],
    ...         [0.020, 0.025, 0.030, 0.035],
    ...         [0.021, 0.024, 0.031, 0.034],
    ...         [0.019, 0.026, 0.029, 0.036],
    ...     ],
    ... )
    >>> forecast = dtsm.DieboldLi(0.7308).fit(panel, "indexed").forecast(3)
    >>> ax = forecast.plot(panel=panel, ax=Figure().subplots())
    >>> ax.get_legend_handles_labels()[1]
    ['Forecast in 3 periods', '95% band', 'Last observed']
    """

    __slots__ = ()
    _obj: YieldForecast

    def __call__(self, *, panel: YieldPanel | None = None, ax: Axes | None = None) -> Axes:
        """Draw a Diebold-Li yield curve forecast with its 95% band, beside the last observed curve.

        Parameters
        ----------
        panel : YieldPanel or None
            The history the model was fitted to. Its last curve is drawn for
            comparison. Its tenors must match the forecast's. Omit to draw the
            forecast alone.
        ax : Axes or None
            Existing axes or None for a new figure.

        Returns:
        -------
        Axes
            Yields as percentages against tenor in years on a logarithmic scale.

        Raises:
        ------
        ValueError
            If the panel's tenors differ from the forecast's or the panel is empty.
        ImportError
            If Matplotlib is unavailable.
        """
        forecast = self._obj
        tenors = forecast.tenors
        ax = _axes(ax, title="Yield curve forecast", xlabel="Tenor (years)", ylabel="Yield")
        (line,) = ax.plot(tenors, forecast.yields, marker="o", label=f"Forecast in {forecast.horizon} periods")
        ax.fill_between(
            tenors, forecast.lower_95, forecast.upper_95, color=line.get_color(), alpha=0.2, label="95% band"
        )
        if panel is not None:
            if panel.tenors != tenors:
                raise ValueError("The panel's tenors must match the forecast's.")
            if not panel.yields:
                raise ValueError("The panel has no observed curve.")
            ax.plot(tenors, panel.yields[-1], marker="o", color=_INK, label="Last observed")
        _log_axis(ax, tenors)
        _percent(ax)
        _legend(ax)
        return ax


class YieldPcaPlots(_ObjectPlots):
    """Charts of a ``YieldPca``, reached as ``pca.plot``.

    ``pca.plot()`` shows the yield change along each leading component.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.rates import dtsm
    >>> changes = [[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0], [0.0, -0.002]]
    >>> pca = dtsm.YieldPca.fit_yield_changes(changes, [1.0, 5.0], "indexed")
    >>> ax = pca.plot(count=1, ax=Figure().subplots())
    >>> ax.get_ylabel()
    'Yield change (bp)'
    """

    __slots__ = ()
    _obj: YieldPca

    def __call__(self, *, count: int = 3, shock: float = 2.0, ax: Axes | None = None) -> Axes:
        """Draw the yield change along each leading principal component for a shock in standard deviations.

        Parameters
        ----------
        count : int
            Number of leading components to draw. Defaults to 3, usually the
            level, slope and curvature moves.
        shock : float
            Size of the move along each component in standard deviations.
            Defaults to 2.
        ax : Axes or None
            Existing axes or None for a new figure.

        Returns:
        -------
        Axes
            One line per component: the yield change from YieldPca.scenario,
            read in basis points, against tenor on a logarithmic scale, with the
            component's share of variance in the legend.

        Raises:
        ------
        ValueError
            If count is not between 1 and the number of components, or the
            shock is nonfinite.
        ImportError
            If Matplotlib is unavailable.
        """
        pca = self._obj
        from matplotlib.ticker import FuncFormatter

        if not 1 <= count <= pca.num_components:
            raise ValueError(f"Choose between 1 and {pca.num_components} components.")
        tenors = pca.tenors
        shares = pca.variance_explained
        ax = _axes(
            ax, title=f"Principal component moves · {shock:g} sd", xlabel="Tenor (years)", ylabel="Yield change (bp)"
        )
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        for k in range(count):
            change = pca.scenario([0.0] * k + [shock])
            ax.plot(tenors, change, marker="o", label=f"PC{k + 1} · {shares[k]:.1%} of variance")
        _log_axis(ax, tenors)
        # Decimal changes read in basis points; the data stay decimal for overlays.
        ax.yaxis.set_major_formatter(FuncFormatter(lambda y, _: f"{y * 1e4:z,.1f}"))
        _legend(ax)
        return ax


class PublishedCurvePlots(_ObjectPlots):
    """Charts of a ``PublishedCurve``, reached as ``curve.plot``.

    ``curve.plot(xlabel=..., ylabel=...)`` draws each cohort's fitted curve.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import curve_fit
    >>> spec = curve_fit.ModelSpec({
    ...     "schema": "finstack_quant.curve_fit_spec/1",
    ...     "cohort": {"mode": "pooled", "label": "ALL"},
    ...     "response": {"column": "spread", "transform": "identity", "unit": "bp"},
    ...     "weights": {"kind": "raw", "column": "w"},
    ...     "terms": [
    ...         {
    ...             "kind": "spline",
    ...             "name": "base",
    ...             "x": "duration",
    ...             "basis": "natural_cubic",
    ...             "knots": {"kind": "fixed", "values": [1.0, 3.0, 7.0]},
    ...             "scope": "per_cohort",
    ...             "penalties": [{"kind": "curvature", "weight": "lambda"}],
    ...         }
    ...     ],
    ...     "loss": {"kind": "squared"},
    ...     "search": {"kind": "fixed", "values": {"lambda": {"scalar": 1.0}}},
    ...     "control": {"tolerance": 1e-8, "max_iterations": 50, "min_pivot": 1e-10, "feasibility_tolerance": 1e-9},
    ...     "constraints": [],
    ... })
    >>> frame = pd.DataFrame({
    ...     "duration": [1.0, 3.0, 5.0, 7.0],
    ...     "spread": [60.0, 70.0, 90.0, 95.0],
    ...     "w": [1.0, 1.0, 1.0, 2.0],
    ... })
    >>> fit = curve_fit.fit(spec, frame)
    >>> curve = fit.publish("2025-01-15")
    >>> ax = curve.plot(xlabel="Duration (years)", ylabel="Spread (bp)", ax=Figure().subplots())
    >>> ax.lines[0].get_label()
    'ALL'
    """

    __slots__ = ()
    _obj: PublishedCurve

    def __call__(self, *, xlabel: str, ylabel: str, ax: Axes | None = None) -> Axes:
        """Compare published base curves within each cohort's training range.

        Rust supplies the base response at the weighted-average categorical mix.
        Only cohorts with a published curve have a line.

        Parameters
        ----------
        xlabel : str
            Spline input name and unit, for example "Duration (years)".
        ylabel : str
            Response name and unit from the model specification, for example "Spread (bp)".
        ax : Axes or None
            Existing axes to overlay or None for a new figure.

        Returns:
        -------
        Axes
            Each line samples the served response at 101 points in its own fitted
            interval. ``fit.get_diagnostics().plot()`` shows the excluded cohorts.

        Raises:
        ------
        ValueError
            If no cohort converged or the native curve cannot be evaluated.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        curve = self._obj
        import numpy as np

        fitted = [entry for entry in curve.cohorts if entry["curve"] is not None]
        if not fitted:
            raise ValueError("No published cohort curves. Inspect the cohort support diagnostics")
        ax = _axes(ax, title=f"Fitted curves · {curve.as_of}", xlabel=xlabel, ylabel=ylabel)
        for entry in fitted:
            cohort = entry["summary"]["cohort"]
            bounds = entry["curve"]
            x = np.linspace(bounds["x_min"], bounds["x_max"], 101)
            y = [curve.value({"cohort": cohort, "x": float(t), "levels": {}}) for t in x]
            ax.plot(x, y, label=cohort)
        _legend(ax)
        return ax


class DiagnosticsPlots(_ObjectPlots):
    """Charts of a ``Diagnostics``, reached as ``diagnostics.plot``.

    ``diagnostics.plot()`` compares row counts with effective sample sizes.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import curve_fit
    >>> spec = curve_fit.ModelSpec({
    ...     "schema": "finstack_quant.curve_fit_spec/1",
    ...     "cohort": {"mode": "pooled", "label": "ALL"},
    ...     "response": {"column": "spread", "transform": "identity", "unit": "bp"},
    ...     "weights": {"kind": "raw", "column": "w"},
    ...     "terms": [
    ...         {
    ...             "kind": "spline",
    ...             "name": "base",
    ...             "x": "duration",
    ...             "basis": "natural_cubic",
    ...             "knots": {"kind": "fixed", "values": [1.0, 3.0, 7.0]},
    ...             "scope": "per_cohort",
    ...             "penalties": [{"kind": "curvature", "weight": "lambda"}],
    ...         }
    ...     ],
    ...     "loss": {"kind": "squared"},
    ...     "search": {"kind": "fixed", "values": {"lambda": {"scalar": 1.0}}},
    ...     "control": {"tolerance": 1e-8, "max_iterations": 50, "min_pivot": 1e-10, "feasibility_tolerance": 1e-9},
    ...     "constraints": [],
    ... })
    >>> frame = pd.DataFrame({
    ...     "duration": [1.0, 3.0, 5.0, 7.0],
    ...     "spread": [60.0, 70.0, 90.0, 95.0],
    ...     "w": [1.0, 1.0, 1.0, 2.0],
    ... })
    >>> fit = curve_fit.fit(spec, frame)
    >>> ax = fit.get_diagnostics().plot(ax=Figure().subplots())
    >>> ax.get_yticklabels()[0].get_text()
    'ALL · converged'
    """

    __slots__ = ()
    _obj: Diagnostics

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare row counts with effective sample sizes for every declared curve.

        The diagnostics come from ``FittedModel.get_diagnostics()``.

        Parameters
        ----------
        ax : Axes or None
            Existing axes for the bar chart or None for a new figure.

        Returns:
        -------
        Axes
            Training counts and Kish effective sample sizes in declared cohort
            order. Each label includes the solver outcome, including absent cohorts.

        Raises:
        ------
        ValueError
            If the diagnostics have no declared cohorts.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        diagnostics = self._obj
        rows = diagnostics.cohorts
        if not rows:
            raise ValueError("No declared cohorts to display")
        labels = [f"{row['cohort']} · {row['outcome']['status'].replace('_', ' ')}" for row in rows]
        ax = _axes(ax, title="Curve fit support", xlabel="Observations", ylabel="", grid="x")
        for field, label, offset in (
            ("observations", "Rows", -0.18),
            ("effective_sample_size", "Effective size", 0.18),
        ):
            ax.barh([i + offset for i in range(len(rows))], [r[field] for r in rows], height=0.34, label=label)
        ax.set_yticks(range(len(rows)), labels)
        ax.yaxis.set_inverted(True)
        _legend(ax)
        return ax
