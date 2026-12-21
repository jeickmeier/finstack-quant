"""Inspect curve pillars, calibration errors, implied volatility and signed rate risk.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve
>>> from finstack_quant.reporting import plots
>>> curve = DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f")
>>> ax = plots.yield_curve(curve, ax=Figure().subplots())
>>> assert abs(ax.lines[0].get_ydata()[0] - 0.04) < 1e-12
"""

from __future__ import annotations

from itertools import pairwise
from math import isfinite
from typing import TYPE_CHECKING

from ._metrics import _measure
from ._style import (
    _ADVERSE,
    _INK,
    _MUTED,
    _axes,
    _font,
    _heatmap,
    _legend,
    _money_axis,
    _percent,
    _sign_colors,
    _tenor_years,
)

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence

    from matplotlib.axes import Axes

    from finstack_quant.calibration import CalibrationReport
    from finstack_quant.core.market_data import DiscountCurve, VolSurface
    from finstack_quant.models.volatility import SabrSmile
    from finstack_quant.valuations import ValuationResult


def yield_curve(
    curve: DiscountCurve,
    *,
    forwards: bool = True,
    smooth: bool = False,
    label: str | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Compare continuously compounded zero yields with forwards between adjacent pillars.

    Parameters
    ----------
    curve : DiscountCurve
        Discount curve whose positive knot times supply zero-rate maturities
        in years. The first forward interval starts at the curve anchor.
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
    >>> from finstack_quant.reporting import plots
    >>> curve = DiscountCurve.from_zero_rates(
    ...     "USD", "2025-01-15", [(1.0, 0.04), (5.0, 0.03)], "continuous", "act_365f", "log_linear", "extend"
    ... )
    >>> ax = plots.yield_curve(curve, ax=Figure().subplots())
    >>> list(ax.lines[0].get_xdata()) == [1.0, 5.0]
    True
    >>> smooth = plots.yield_curve(curve, smooth=True, label="log_linear", ax=Figure().subplots())
    >>> len(smooth.lines[1].get_xdata()), smooth.lines[1].get_label()
    (200, 'Fwd · log_linear')
    """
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


def discount_factors(curve: DiscountCurve, *, ax: Axes | None = None) -> Axes:
    """Plot the stored discount factors at their original maturities, including the base date.

    Parameters
    ----------
    curve : DiscountCurve
        Curve supplying year fractions and discount factors in pillar order.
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
    >>> from finstack_quant.reporting import plots
    >>> curve = DiscountCurve.flat("USD", "2025-01-15", 0.04, "act_365f")
    >>> ax = plots.discount_factors(curve, ax=Figure().subplots())
    >>> list(ax.lines[0].get_ydata()) == curve.dfs
    True
    """
    ax = _axes(ax, title="Discount factors", xlabel="Maturity (years)", ylabel="Discount factor")
    ax.plot(curve.knots, curve.dfs, marker="o", label=f"{curve.id} · {curve.base_date}")
    _legend(ax)
    return ax


def calibration_residuals(report: CalibrationReport, *, max_quotes: int | None = 12, ax: Axes | None = None) -> Axes:
    """Rank calibration errors by magnitude and mark the fit acceptance threshold.

    Parameters
    ----------
    report : CalibrationReport
        A step report carries signed errors. Plan reports carry absolute
        residuals divided by each step's tolerance. Use the step report to
        inspect the sign. The success threshold can differ from solver precision.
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

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import calibration as cal
    >>> from finstack_quant.reporting import plots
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
    >>> ax = plots.calibration_residuals(result.step_report("USD-OIS"), ax=Figure().subplots())
    >>> ax.get_yticklabels()[0].get_text()
    'DEP-1M'
    """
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


def _vol_grid(surface: VolSurface) -> tuple[str, list[list[float]], str]:
    if surface.is_flat:
        raise ValueError("A flat surface has no quoted grid. Supply a gridded VolSurface")
    if surface.quote_type == "normal":
        if surface.secondary_axis == "tenor":
            return "Normal (bp)", [[v * 10_000 for v in row] for row in surface.vols], ".1f"
        return "Normal (underlying units)", surface.vols, ".4g"
    name = "Shifted Black" if surface.quote_type == "shifted_black_lognormal" else "Black"
    return f"{name} (%)", surface.vols, ".2%"


def volatility_smile(surface: VolSurface, *, expiries: Sequence[float] | None = None, ax: Axes | None = None) -> Axes:
    """Compare implied volatility smiles across quoted option expiries.

    Parameters
    ----------
    surface : VolSurface
        Gridded strike surface with annualized volatilities in its quote convention.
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
    >>> from finstack_quant.reporting import plots
    >>> surface = VolSurface(
    ...     "EQ",
    ...     [0.5],
    ...     [90.0, 100.0, 110.0],
    ...     [[0.25, 0.20, 0.22]],
    ...     secondary_axis="strike",
    ...     quote_type="black_lognormal",
    ...     interpolation_mode="vol",
    ... )
    >>> ax = plots.volatility_smile(surface, expiries=[0.5], ax=Figure().subplots())
    >>> list(ax.lines[0].get_ydata()) == surface.vols[0]
    True
    """
    if surface.secondary_axis != "strike":
        raise ValueError("A smile needs a strike grid. Use volatility_surface for a tenor grid")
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


def sabr_smile(
    smile: SabrSmile,
    strikes: Sequence[float],
    *,
    quotes: Mapping[float, float] | None = None,
    label: str = "SABR",
    ax: Axes | None = None,
) -> Axes:
    """Draw a fitted SABR smile across a strike grid, with the market quotes it was fitted to.

    Parameters
    ----------
    smile : SabrSmile
        Smile for one forward and expiry, such as one built from a
        SabrCalibrator outcome's parameters.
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

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.volatility import SabrParameters, SabrSmile
    >>> from finstack_quant.reporting import plots
    >>> smile = SabrSmile(SabrParameters.equity_default(), 100.0, 1.0, "black_lognormal")
    >>> ax = plots.sabr_smile(smile, [90.0, 100.0, 110.0], quotes={100.0: 0.2}, ax=Figure().subplots())
    >>> ax.get_legend_handles_labels()[1]
    ['SABR', 'Quotes']
    """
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


def volatility_surface(surface: VolSurface, *, ax: Axes | None = None) -> Axes:
    """Map implied volatility by expiry and strike or swap tenor on the source grid.

    Parameters
    ----------
    surface : VolSurface
        Gridded surface whose rows are expiry year fractions and columns are
        absolute strikes or underlying swap tenors in years.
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

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import VolSurface
    >>> from finstack_quant.reporting import plots
    >>> surface = VolSurface(
    ...     "USD",
    ...     [1.0, 2.0],
    ...     [2.0, 5.0],
    ...     [[0.008, 0.009], [0.009, 0.010]],
    ...     secondary_axis="tenor",
    ...     quote_type="normal",
    ...     interpolation_mode="vol",
    ... )
    >>> ax = plots.volatility_surface(surface, ax=Figure().subplots())
    >>> ax.get_xlabel()
    'Swap tenor (years)'
    """
    label, grid, fmt = _vol_grid(surface)
    axis = "Strike" if surface.secondary_axis == "strike" else "Swap tenor (years)"
    title = f"Implied volatility · {surface.id} · {label}"
    ax = _axes(ax, title=title, xlabel=axis, ylabel="Expiry (years)")
    xlabels = [f"{v:g}" for v in surface.secondary_values]
    ylabels = [f"{t:g}" for t in surface.expiries]
    return _heatmap(ax, grid, xlabels, ylabels, limit=None, fmt=fmt)


def key_rate_dv01(result: ValuationResult, *, curve_id: str | None = None, ax: Axes | None = None) -> Axes:
    """Show signed DV01 by rate curve and tenor in native currency per basis point.

    Parameters
    ----------
    result : ValuationResult
        Instrument valuation with the bucketed_dv01 metric requested.
        A negative bucket indicates a loss on a one basis point rate increase.
    curve_id : str or None, optional
        Exact decoded curve identifier. None groups all available curves
        side by side without adding them or filling absent tenors with zeros.
    ax : Axes or None, optional
        Existing axes to draw on or None to create a figure.

    Returns:
    -------
    Axes
        Bars ordered by tenor, excluding the scalar aggregate. Curve colors
        distinguish multiple curves and sign colors distinguish a single curve.

    Raises:
    ------
    ValueError
        If no selected buckets exist or coordinates lack a valid curve and tenor.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.dates import StubKind
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.core.types import Rate
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> start = date(2025, 1, 15)
    >>> bond = Bond.fixed(
    ...     "B", Money(1_000_000, Currency("USD")), Rate(0.05), start, date(2030, 1, 15), StubKind.NONE, "USD-OIS"
    ... )
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", start, 0.04, "act_365f"))
    >>> result = price_instrument(bond, market, start, metrics=["bucketed_dv01"])
    >>> ax = plots.key_rate_dv01(result, ax=Figure().subplots())
    >>> ax.get_ylabel()
    'DV01 (USD / bp)'
    """
    return _tenor_risk(result, "bucketed_dv01", curve_id, ax)


def cs01(result: ValuationResult | Sequence[ValuationResult], *, ax: Axes | None = None) -> Axes:
    """Compare signed PV changes for a one basis point credit spread widening.

    Parameters
    ----------
    result : ValuationResult or sequence of ValuationResult
        One or more marks with the scalar cs01 requested, one per instrument
        in a common currency on a common date. Each keeps its pricing basis,
        such as Z-spread, par CDS quotes or index spread duration.
    ax : Axes or None, optional
        Existing panel or None to create a new figure.

    Returns:
    -------
    Axes
        One horizontal bar per mark in native currency per bp. Qualified risk
        sources appear on the labels when distinct from the instrument ID.
        Components and tenor buckets are never added to the scalar.

    Raises:
    ------
    KeyError
        If a valuation lacks scalar cs01, even when it contains buckets.
    ValueError
        If marks are empty, IDs repeat, dates or currencies differ, or CS01
        is nonfinite or lacks a common declared unit.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> bond = Bond.example()
    >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
    >>> mark = price_instrument(bond, MarketContext().insert(curve), bond.issue_date, metrics=["cs01"])
    >>> ax = plots.cs01(mark, ax=Figure().subplots())
    >>> float(ax.patches[0].get_width()) == mark["cs01"]
    True
    """
    from finstack_quant.valuations import ValuationResult

    marks = [result] if isinstance(result, ValuationResult) else list(result)
    if not marks or len({r.instrument_id for r in marks}) != len(marks):
        raise ValueError("Provide one valuation per instrument ID.")
    if len({r.as_of for r in marks}) != 1:
        raise ValueError("Select valuations on a common date.")
    values, currency, _ = _measure(marks, "cs01")
    labels = []
    for mark in marks:
        sources = [" / ".join(keys) for keys, _ in mark.metric_series("cs01") if keys != [mark.instrument_id]]
        labels.append("\n".join([mark.instrument_id, *sources]))
    ax = _axes(ax, title=f"Parallel CS01 · {marks[0].as_of}", xlabel=f"CS01 ({currency} / bp)", ylabel="", grid="x")
    _money_axis(ax, 1.0, axis="x")
    ax.axvline(0, color=_MUTED, linewidth=0.8)
    bars = ax.barh(range(len(marks)), values, color=_sign_colors(values), height=0.55)
    ax.set_yticks(range(len(marks)), labels)
    ax.yaxis.set_inverted(True)
    amounts = [f"{v:+,.2f}" if abs(v) >= 1 else f"{v:+.3g}" if v else "0" for v in values]
    ax.bar_label(bars, labels=amounts, padding=4, fontsize=9, color=_INK, fontfamily=_font(mono=True))
    ax.margins(x=0.25, y=0.2)
    return ax


def bucketed_cs01(result: ValuationResult, *, curve_id: str | None = None, ax: Axes | None = None) -> Axes:
    """Show signed credit spread risk by native pricing bucket, in currency per basis point.

    Parameters
    ----------
    result : ValuationResult
        Valuation containing bucketed_cs01. A CDS uses its replay quotes.
        Other instruments can have instrument-specific spread buckets.
    curve_id : str or None
        Restrict to one decoded curve or instrument ID. The default shows
        all risk sources side by side, leaving absent buckets blank.
    ax : Axes or None
        Existing axes or None for a new figure.

    Returns:
    -------
    Axes
        Tenor-ordered bars retaining any quote disambiguators. The scalar
        CS01 and its aggregate bucketed measure are excluded.

    Raises:
    ------
    ValueError
        If no selected buckets exist or their source or tenor is invalid.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import TermLoan, price_instrument
    >>> loan = TermLoan.example()
    >>> curve = DiscountCurve.flat(loan.discount_curve_id, loan.issue_date, 0.04, "act_365f")
    >>> result = price_instrument(loan, MarketContext().insert(curve), loan.issue_date, metrics=["bucketed_cs01"])
    >>> plots.bucketed_cs01(result, ax=Figure().subplots()).get_ylabel()
    'CS01 (USD / bp)'
    """
    return _tenor_risk(result, "bucketed_cs01", curve_id, ax)


def _tenor_risk(result: ValuationResult, metric: str, curve_id: str | None, ax: Axes | None) -> Axes:
    curves: dict[str, dict[str, float]] = {}
    maturities: dict[str, float] = {}
    for coordinates, value in result.metric_series(metric):
        if len(coordinates) != 2 or not coordinates[0]:
            raise ValueError(f"Expected {metric} coordinates of curve and tenor")
        name, tenor = coordinates
        if curve_id is not None and name != curve_id:
            continue
        # A replay pillar can carry an @date@quote suffix. Only the sort
        # key drops it. Exact key-rate coordinates may be fractional years.
        term = tenor.partition("@")[0]
        if term == "0m":
            years = 0.0
        elif term.endswith("y"):
            years = float(term[:-1])
        else:
            years = _tenor_years(term)
        if years is None or not isfinite(years) or years < 0:
            raise ValueError(f"Invalid {metric} tenor {tenor!r}")
        maturities[tenor] = years
        curves.setdefault(name, {})[tenor] = value
    if not curves:
        raise ValueError(f"No matching buckets. Request {metric} and check the curve_id")
    labels = sorted(maturities, key=lambda key: (maturities[key], key))
    positions = {label: i for i, label in enumerate(labels)}
    name, unit = ("Key rate DV01", "DV01") if metric == "bucketed_dv01" else ("Bucketed CS01", "CS01")
    title = f"{name} · {result.instrument_id}"
    if len(curves) == 1 and result.instrument_id not in curves:
        title += f" · {next(iter(curves))}"
    ax = _axes(ax, title=title, xlabel="Tenor", ylabel=f"{unit} ({result.currency} / bp)")
    _money_axis(ax, 1.0)
    width = 0.8 / len(curves)
    for index, (name, buckets) in enumerate(curves.items()):
        offset = (index - (len(curves) - 1) / 2) * width
        tenors = sorted(buckets, key=positions.__getitem__)
        x = [positions[tenor] + offset for tenor in tenors]
        values = [buckets[tenor] for tenor in tenors]
        colors = _sign_colors(values) if len(curves) == 1 else None
        ax.bar(x, values, width=width, color=colors, label=name)
    ax.axhline(0, color=_INK, lw=0.8)
    ax.set_xticks(range(len(labels)), labels)
    if any("@" in label for label in labels):
        ax.tick_params(axis="x", labelrotation=70, labelsize=8)
    if len(curves) > 1:
        _legend(ax)
    return ax
