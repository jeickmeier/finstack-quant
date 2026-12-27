"""Inspect discount curves, calibration errors and implied volatility.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve
>>> curve = DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f")
>>> ax = curve.plot(ax=Figure().subplots())
>>> assert abs(ax.lines[0].get_ydata()[0] - 0.04) < 1e-12
"""

from __future__ import annotations

from itertools import pairwise
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import (
    _ADVERSE,
    _INK,
    _MUTED,
    _axes,
    _font,
    _heatmap,
    _legend,
    _percent,
    _sign_colors,
)

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence

    from matplotlib.axes import Axes

    from finstack_quant.calibration import CalibrationReport
    from finstack_quant.core.market_data import DiscountCurve, VolSurface
    from finstack_quant.models.volatility import SabrSmile


class DiscountCurvePlots(_ObjectPlots):
    """Charts of a ``DiscountCurve``, reached as ``curve.plot``.

    ``curve.plot()`` shows zero and forward rates.
    ``curve.plot.discount_factors()`` shows the stored discount factors.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve
    >>> curve = DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f")
    >>> left, right = Figure().subplots(1, 2)
    >>> curve.plot(ax=left).get_ylabel()
    'Continuous rate'
    >>> curve.plot.discount_factors(ax=right).get_ylabel()
    'Discount factor'
    """

    __slots__ = ()
    _obj: DiscountCurve

    def __call__(
        self, *, forwards: bool = True, smooth: bool = False, label: str | None = None, ax: Axes | None = None
    ) -> Axes:
        """Compare continuously compounded zero yields with forwards between adjacent pillars.

        Zero rates are read at the curve's positive knot times, in years. The
        first forward interval starts at the curve anchor.

        Parameters
        ----------
        forwards : bool, optional
            Show the average continuous forward over each knot interval by default.
            Set to False to show only the pillar zero yields.
        smooth : bool, optional
            False (default) draws each forward as a step over its knot interval.
            True draws the curve's forwards over 200 equal steps from the first
            to the last knot, read from DiscountCurve.rate_table, so the shape
            the interpolation gives between pillars is visible.
        label : str or None, optional
            Legend name for this curve, such as its interpolation method.
            Defaults to the curve ID and base date.
        ax : Axes or None, optional
            Existing axes to overlay or None to create a figure.

        Returns:
        -------
        Axes
            Rates in decimals formatted as percentages against curve time in years.

        Raises:
        ------
        ValueError
            If the curve rejects a pillar or adjacent forward interval.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve
        >>> curve = DiscountCurve.from_zero_rates(
        ...     "USD", "2025-01-15", [(1.0, 0.04), (5.0, 0.03)], "continuous", "act_365f", "log_linear", "extend"
        ... )
        >>> ax = curve.plot(ax=Figure().subplots())
        >>> list(ax.lines[0].get_xdata()) == [1.0, 5.0]
        True
        >>> smooth = curve.plot(smooth=True, label="log_linear", ax=Figure().subplots())
        >>> len(smooth.lines[1].get_xdata()), smooth.lines[1].get_label()
        (200, 'Fwd · log_linear')
        """
        curve = self._obj
        knots = curve.knots
        maturities = [t for t in knots if t > 0]
        zeros = [curve.zero_rate(t, "continuous") for t in maturities]
        rates = [curve.forward(a, b) for a, b in pairwise(knots)] if forwards and not smooth else []
        ax = _axes(ax, title="Yield curve", xlabel="Maturity (years)", ylabel="Continuous rate")
        label = label or f"{curve.id} · {curve.base_date}"
        (line,) = ax.plot(maturities, zeros, marker="o", label=f"Zero · {label}")
        if rates:
            ax.step(knots, [*rates, rates[-1]], where="post", color=line.get_color(), ls="--", label=f"Fwd · {label}")
        elif forwards and maturities:
            import numpy as np

            # Sampling points only: each forward is the engine's rate over the step ending at that maturity.
            grid = np.linspace(knots[0], maturities[-1], 201)[1:]
            table = curve.rate_table(grid.tolist(), "continuous").to_dict()
            ax.plot(table["t"], table["forward_rate"], color=line.get_color(), ls="--", label=f"Fwd · {label}")
        ax.margins(y=0.18)
        _percent(ax)
        _legend(ax)
        return ax

    def discount_factors(self, *, ax: Axes | None = None) -> Axes:
        """Plot the stored discount factors at their original maturities, including the base date.

        Parameters
        ----------
        ax : Axes or None, optional
            Existing axes to overlay or None to create a figure.

        Returns:
        -------
        Axes
            Unitless discount factors against maturity in years. The axis allows
            factors above one when rates are negative.

        Raises:
        ------
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve
        >>> curve = DiscountCurve.flat("USD", "2025-01-15", 0.04, "act_365f")
        >>> ax = curve.plot.discount_factors(ax=Figure().subplots())
        >>> list(ax.lines[0].get_ydata()) == curve.dfs
        True
        """
        curve = self._obj
        ax = _axes(ax, title="Discount factors", xlabel="Maturity (years)", ylabel="Discount factor")
        ax.plot(curve.knots, curve.dfs, marker="o", label=f"{curve.id} · {curve.base_date}")
        _legend(ax)
        return ax


class CalibrationReportPlots(_ObjectPlots):
    """Charts of a ``CalibrationReport``, reached as ``report.plot``.

    ``report.plot()`` ranks the quote residuals.
    ``report.plot.jacobian()`` maps quote sensitivities to the fitted parameters.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import calibration as cal
    >>> quote = cal.RateQuote.deposit("DEP-1M", "USD-SOFR-OIS", "1M", 0.05)
    >>> params = cal.DiscountCurveParams(
    ...     currency="USD",
    ...     base_date="2025-01-15",
    ...     interpolation="log_linear",
    ...     overnight_projection={"index_id": "USD-SOFR-OIS", "projection_curve_id": "USD-OIS"},
    ... )
    >>> step = cal.CalibrationStep("USD-OIS", params, quote_set="rates")
    >>> plan = cal.CalibrationPlan([step], quote_sets={"rates": [quote.id]})
    >>> result = cal.calibrate(cal.CalibrationEnvelope(plan, [quote]))
    >>> ax = result.step_report("USD-OIS").plot(ax=Figure().subplots())
    >>> ax.get_yticklabels()[0].get_text()
    'DEP-1M'
    """

    __slots__ = ()
    _obj: CalibrationReport

    def __call__(self, *, max_quotes: int | None = 12, ax: Axes | None = None) -> Axes:
        """Rank calibration errors by magnitude and mark the fit acceptance threshold.

        A step report carries signed errors. A plan report carries absolute
        residuals divided by each step's tolerance, so use the step report to
        inspect the sign. The success threshold can differ from solver precision.

        Parameters
        ----------
        max_quotes : int or None, optional
            Show the 12 largest absolute errors by default. Pass None to show all.
        ax : Axes or None, optional
            Existing axes to draw on or None to create a figure.

        Returns:
        -------
        Axes
            Horizontal bars in bp of notional for PV residuals, native decimals for
            upfront fractions and volatility, or multiples of tolerance for plans.
            Unspecified units remain unscaled. Dashed lines mark known thresholds.
            If every error is below 5% of tolerance the axis zooms to the errors
            and reports the off-scale threshold in the label.

        Raises:
        ------
        ValueError
            If the report contains no residuals or max_quotes is not a positive integer or None.
        ImportError
            If Matplotlib is unavailable.
        """
        report = self._obj
        if max_quotes is not None and (type(max_quotes) is not int or max_quotes <= 0):
            raise ValueError("max_quotes must be a positive integer or None")
        residuals = report.residuals
        if not residuals:
            raise ValueError("Calibration report has no quote residuals")
        units = report.residual_units
        ratio = units == "absolute_residual_over_step_tolerance"
        xlabel, scale = {
            "absolute_residual_over_step_tolerance": ("Absolute error / step tolerance", 1.0),
            "pv_per_unit_notional": ("PV residual (bp of notional)", 10_000.0),
            "discounted_upfront_fraction": ("Discounted upfront residual (fraction)", 1.0),
            "quoted_volatility": ("Quoted volatility residual (decimal)", 1.0),
        }.get(units, ("Residual (units unspecified)", 1.0))
        quotes = sorted(residuals, key=lambda name: -abs(residuals[name]))[:max_quotes]
        values = [residuals[name] * scale for name in quotes]
        verdict = "passed" if report.success and report.validation_passed else "failed"
        title = f"Calibration · {verdict} · {len(quotes)} of {len(residuals)} residuals"
        tolerance = 1.0 if ratio else report.success_tolerance
        peak = max(map(abs, values))
        zoom = tolerance is not None and 0 < peak < 0.05 * tolerance * scale
        if zoom and tolerance is not None:
            xlabel += f" · tolerance {tolerance * scale:g} (off scale)"
        ax = _axes(ax, title=title, xlabel=xlabel, ylabel="", grid="x")
        colors = _sign_colors(values)
        if tolerance is not None:
            colors = [_ADVERSE if abs(v) > tolerance * scale else c for v, c in zip(values, colors, strict=True)]
        bars = ax.barh(quotes, values, color=colors, height=0.65)
        ax.yaxis.set_inverted(True)
        ax.axvline(0, color=_INK, lw=0.8)
        if tolerance is not None:
            for threshold in [tolerance] if ratio else [-tolerance, tolerance]:
                ax.axvline(threshold * scale, color=_MUTED, ls="--", lw=1.2)
        ax.bar_label(bars, fmt="%.2g", padding=3, fontsize=8, color=_INK, fontfamily=_font(mono=True))
        ax.margins(x=0.17)
        if zoom:
            ax.set_xlim(0 if ratio else -peak * 1.4, peak * 1.4)
        return ax

    def jacobian(self, *, ax: Axes | None = None) -> Axes:
        """Map signed quote sensitivities to the parameters of a global calibration.

        This needs the step report of a global fit with ``compute_diagnostics``
        enabled. Sequential bootstraps do not supply a full Jacobian.

        Parameters
        ----------
        ax : Axes or None
            Existing axes for the matrix or None for a new figure.

        Returns:
        -------
        Axes
            Unweighted derivatives in native residual units per parameter unit,
            in solver order. The title includes the direct-SVD 2-norm condition
            number ``κ₂(√W J)`` of the weighted Jacobian when available.

        Raises:
        ------
        ValueError
            If the step lacks a nonempty Jacobian aligned to its quote rows.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import calibration as cal
        >>> params = cal.DiscountCurveParams(
        ...     currency="USD",
        ...     base_date="2025-01-15",
        ...     interpolation="monotone_convex",
        ...     overnight_projection={"index_id": "USD-SOFR-OIS", "projection_curve_id": "USD-OIS"},
        ... )
        >>> quotes = [
        ...     cal.RateQuote.deposit("1M", "USD-SOFR-OIS", "1M", 0.05),
        ...     cal.RateQuote.swap("2Y", "USD-SOFR-OIS", "2Y", 0.044),
        ... ]
        >>> plan = cal.CalibrationPlan(
        ...     [cal.CalibrationStep("USD-OIS", params, quote_set="rates")],
        ...     quote_sets={"rates": [q.id for q in quotes]},
        ...     settings={"compute_diagnostics": True},
        ... )
        >>> step = cal.calibrate(cal.CalibrationEnvelope(plan, quotes)).step_report("USD-OIS")
        >>> ax = step.plot.jacobian(ax=Figure().subplots())
        >>> ax.images[0].get_array().shape
        (2, 2)
        """
        report = self._obj
        diagnostics = report.diagnostics
        grid = diagnostics.jacobian if diagnostics else None
        if diagnostics is None or not grid or not grid[0]:
            raise ValueError("A global fit with compute_diagnostics enabled and a recorded Jacobian is required")
        title = "Calibration Jacobian"
        if diagnostics.condition_number is not None:
            title += f" · κ₂(√W J) = {diagnostics.condition_number:.3g}"
        unit = (report.residual_units or "native residual").replace("_", " ").replace("pv ", "PV ")
        ax = _axes(ax, title=title, xlabel=f"Parameter index · Δ({unit}) / Δparameter", ylabel="Quote")
        columns = [str(i + 1) for i in range(len(grid[0]))]
        rows = [q.quote_label for q in diagnostics.per_quote]
        finite_abs = [abs(v) for row in grid for v in row if v is not None]
        if not finite_abs:
            raise ValueError("A global fit with at least one finite Jacobian entry is required")
        numeric_grid = [[float("nan") if v is None else v for v in row] for row in grid]
        limit = max(finite_abs)
        return _heatmap(ax, numeric_grid, columns, rows, limit=limit, fmt=".3g")


def _vol_grid(surface: VolSurface) -> tuple[str, list[list[float]], str]:
    if surface.is_flat:
        raise ValueError("A flat surface has no quoted grid. Supply a gridded VolSurface")
    if surface.quote_type == "normal":
        if surface.secondary_axis == "tenor":
            return "Normal (bp)", [[v * 10_000 for v in row] for row in surface.vols], ".1f"
        return "Normal (underlying units)", surface.vols, ".4g"
    name = "Shifted Black" if surface.quote_type == "shifted_black_lognormal" else "Black"
    return f"{name} (%)", surface.vols, ".2%"


class VolSurfacePlots(_ObjectPlots):
    """Charts of a ``VolSurface``, reached as ``surface.plot``.

    ``surface.plot()`` maps implied volatility on the quoted grid.
    ``surface.plot.smile()`` compares strikes across expiries.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import VolSurface
    >>> surface = VolSurface(
    ...     "USD",
    ...     [1.0, 2.0],
    ...     [2.0, 5.0],
    ...     [[0.008, 0.009], [0.009, 0.010]],
    ...     secondary_axis="tenor",
    ...     quote_type="normal",
    ...     interpolation_mode="vol",
    ... )
    >>> ax = surface.plot(ax=Figure().subplots())
    >>> ax.get_xlabel()
    'Swap tenor (years)'
    """

    __slots__ = ()
    _obj: VolSurface

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Map implied volatility by expiry and strike or swap tenor on the source grid.

        Rows are expiry year fractions. Columns are absolute strikes, or underlying
        swap tenors in years.

        Parameters
        ----------
        ax : Axes or None, optional
            Existing axes to draw on or None to create a figure.

        Returns:
        -------
        Axes
            Annualized quotes in an expiry-by-coordinate matrix. Black and shifted
            Black values display as percentages. Normal swaption tenor grids use
            basis points and normal strike grids use underlying units.

        Raises:
        ------
        ValueError
            If the surface is flat and has no market expiry or coordinate nodes.
        ImportError
            If Matplotlib is unavailable.
        """
        surface = self._obj
        label, grid, fmt = _vol_grid(surface)
        axis = "Strike" if surface.secondary_axis == "strike" else "Swap tenor (years)"
        title = f"Implied volatility · {surface.id} · {label}"
        ax = _axes(ax, title=title, xlabel=axis, ylabel="Expiry (years)")
        xlabels = [f"{v:g}" for v in surface.secondary_values]
        ylabels = [f"{t:g}" for t in surface.expiries]
        return _heatmap(ax, grid, xlabels, ylabels, limit=None, fmt=fmt)

    def smile(self, *, expiries: Sequence[float] | None = None, ax: Axes | None = None) -> Axes:
        """Compare implied volatility smiles across quoted option expiries.

        The surface needs a strike grid. Volatilities are annualized in its quote
        convention.

        Parameters
        ----------
        expiries : sequence of float or None, optional
            Distinct expiry year fractions from the surface in desired legend order.
            None selects every quoted expiry. No interpolation or clamping is applied.
        ax : Axes or None, optional
            Existing axes to draw on or None to create a figure.

        Returns:
        -------
        Axes
            Absolute strikes against implied volatilities. Black and shifted Black
            quotes display as percentages and normal quotes in underlying units.

        Raises:
        ------
        ValueError
            If the surface is flat, the second axis is not strike, or the selection
            is empty, repeated or contains an expiry outside the quoted grid.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import VolSurface
        >>> surface = VolSurface(
        ...     "EQ",
        ...     [0.5],
        ...     [90.0, 100.0, 110.0],
        ...     [[0.25, 0.20, 0.22]],
        ...     secondary_axis="strike",
        ...     quote_type="black_lognormal",
        ...     interpolation_mode="vol",
        ... )
        >>> ax = surface.plot.smile(expiries=[0.5], ax=Figure().subplots())
        >>> list(ax.lines[0].get_ydata()) == surface.vols[0]
        True
        """
        surface = self._obj
        if surface.secondary_axis != "strike":
            raise ValueError("A smile needs a strike grid. Use surface.plot() for a tenor grid")
        label, grid, _ = _vol_grid(surface)
        quoted = surface.expiries
        selected = quoted if expiries is None else list(expiries)
        if not selected or len(set(selected)) != len(selected) or not set(selected).issubset(quoted):
            raise ValueError("Select one or more distinct quoted expiries in years")
        ax = _axes(ax, title="Volatility smile", xlabel="Strike", ylabel=label)
        strikes = surface.secondary_values
        shifts = surface.displacements
        for expiry in selected:
            index = quoted.index(expiry)
            legend = f"{surface.id} · {expiry:g}y"
            if shifts is not None:
                legend += f" · shift {shifts[index]:g}"
            ax.plot(strikes, grid[index], marker="o", label=legend)
        if surface.quote_type != "normal":
            _percent(ax)
        _legend(ax)
        return ax


class SabrSmilePlots(_ObjectPlots):
    """Charts of a ``SabrSmile``, reached as ``smile.plot``.

    ``smile.plot(strikes)`` shows the smile across a strike grid, with market quotes
    when given.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.volatility import SabrParameters, SabrSmile
    >>> smile = SabrSmile(SabrParameters.equity_default(), 100.0, 1.0, "black_lognormal")
    >>> ax = smile.plot([90.0, 100.0, 110.0], quotes={100.0: 0.2}, ax=Figure().subplots())
    >>> ax.get_legend_handles_labels()[1]
    ['SABR', 'Quotes']
    """

    __slots__ = ()
    _obj: SabrSmile

    def __call__(
        self,
        strikes: Sequence[float],
        *,
        quotes: Mapping[float, float] | None = None,
        label: str = "SABR",
        ax: Axes | None = None,
    ) -> Axes:
        """Draw a fitted SABR smile across a strike grid, with the market quotes it was fitted to.

        The smile covers one forward and expiry, such as one built from a
        ``SabrCalibrator`` outcome's parameters.

        Parameters
        ----------
        strikes : sequence of float
            Strike grid in forward units at which Rust evaluates the smile.
        quotes : mapping of float to float or None
            Market strikes mapped to quoted volatilities in the smile's quote
            convention, drawn as points. Omit for none; when overlaying smiles,
            pass them on one call only.
        label : str
            Legend name of the smile line. Defaults to "SABR".
        ax : Axes or None
            Existing axes to overlay or None for a new figure.

        Returns:
        -------
        Axes
            Implied volatility against strike. Black quotes display as
            percentages and normal quotes in forward units.

        Raises:
        ------
        ValueError
            If the smile cannot be evaluated at a strike.
        ImportError
            If Matplotlib or pandas is unavailable.
        """
        smile = self._obj
        table = smile.to_pandas(list(strikes))
        black = "log_moneyness" in table.columns
        ax = _axes(ax, title="Volatility smile", xlabel="Strike", ylabel="Implied volatility")
        ax.plot(table["strike"], table["vol"], label=label)
        if quotes:
            ax.scatter(list(quotes), list(quotes.values()), color=_INK, zorder=3, label="Quotes")
        if black:
            _percent(ax)
        _legend(ax)
        return ax
