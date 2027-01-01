"""Charts of ``ValuationResult``: risk by curve, tenor and strike, and theta and carry bridges.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
>>> from finstack_quant.valuations.instruments import Bond, price_instrument
>>> bond = Bond.example()
>>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
>>> mark = price_instrument(bond, MarketContext().insert(curve), bond.issue_date, metrics=["bucketed_dv01"])
>>> mark.plot.key_rate_dv01(ax=Figure().subplots()).get_ylabel()
'DV01 (USD / bp)'
"""

from __future__ import annotations

from collections.abc import Sequence
from math import isfinite, nan
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._metrics import _format_measure, _measure, _unit_label
from ._style import (
    _INK,
    _MUTED,
    _axes,
    _font,
    _heatmap,
    _legend,
    _money_axis,
    _sign_colors,
    _tenor_years,
    _waterfall,
)

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.valuations import ValuationResult


class ValuationResultPlots(_ObjectPlots):
    """Charts of one ``ValuationResult``, reached as ``result.plot``.

    A valuation holds unrelated measures, so it has no main chart: choose one by
    name, such as ``result.plot.key_rate_dv01()``. Each chart reads metrics that
    were requested when the instrument was priced.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> bond = Bond.example()
    >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
    >>> market = MarketContext().insert(curve)
    >>> mark = price_instrument(bond, market, bond.issue_date, metrics=["bucketed_dv01"])
    >>> mark.plot.key_rate_dv01(ax=Figure().subplots()).get_ylabel()
    'DV01 (USD / bp)'
    """

    __slots__ = ()
    _obj: ValuationResult

    def key_rate_dv01(self, *, curve_id: str | None = None, ax: Axes | None = None) -> Axes:
        """Show signed DV01 by rate curve and tenor in native currency per basis point.

        Price with the ``bucketed_dv01`` metric first. A negative bucket indicates
        a loss on a one basis point rate increase.

        Parameters
        ----------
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
        >>> from finstack_quant.valuations.instruments import Bond, price_instrument
        >>> start = date(2025, 1, 15)
        >>> bond = Bond.fixed(
        ...     "B", Money(1_000_000, Currency("USD")), Rate(0.05), start, date(2030, 1, 15), StubKind.NONE, "USD-OIS"
        ... )
        >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", start, 0.04, "act_365f"))
        >>> result = price_instrument(bond, market, start, metrics=["bucketed_dv01"])
        >>> ax = result.plot.key_rate_dv01(ax=Figure().subplots())
        >>> ax.get_ylabel()
        'DV01 (USD / bp)'
        """
        return _tenor_risk(self._obj, "bucketed_dv01", curve_id, ax)

    def cs01(self, *, ax: Axes | None = None) -> Axes:
        """Show the signed PV change for a one basis point credit spread widening.

        Price with the scalar ``cs01`` metric first. The mark keeps its pricing
        basis, such as Z-spread, par CDS quotes or index spread duration. Use
        ``plots.cs01`` to compare several marks.

        Parameters
        ----------
        ax : Axes or None, optional
            Existing panel or None to create a new figure.

        Returns:
        -------
        Axes
            One horizontal bar in native currency per bp. Qualified risk
            sources appear on the label when distinct from the instrument ID.
            Components and tenor buckets are never added to the scalar.

        Raises:
        ------
        KeyError
            If the valuation lacks scalar cs01, even when it contains buckets.
        ValueError
            If CS01 is nonfinite.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import Bond, price_instrument
        >>> bond = Bond.example()
        >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
        >>> mark = price_instrument(bond, MarketContext().insert(curve), bond.issue_date, metrics=["cs01"])
        >>> ax = mark.plot.cs01(ax=Figure().subplots())
        >>> float(ax.patches[0].get_width()) == mark["cs01"]
        True
        """
        return _cs01_bars([self._obj], ax)

    def bucketed_cs01(self, *, curve_id: str | None = None, ax: Axes | None = None) -> Axes:
        """Show signed credit spread risk by native pricing bucket, in currency per basis point.

        Price with the ``bucketed_cs01`` metric first. A CDS uses its replay
        quotes. Other instruments can have instrument-specific spread buckets.

        Parameters
        ----------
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
        >>> from finstack_quant.valuations.instruments import TermLoan, price_instrument
        >>> loan = TermLoan.example()
        >>> curve = DiscountCurve.flat(loan.discount_curve_id, loan.issue_date, 0.04, "act_365f")
        >>> result = price_instrument(loan, MarketContext().insert(curve), loan.issue_date, metrics=["bucketed_cs01"])
        >>> result.plot.bucketed_cs01(ax=Figure().subplots()).get_ylabel()
        'CS01 (USD / bp)'
        """
        return _tenor_risk(self._obj, "bucketed_cs01", curve_id, ax)

    def vega_heatmap(self, *, surface_id: str | None = None, ax: Axes | None = None) -> Axes:
        """Map signed bucketed vega by source expiry and strike.

        Price with the ``bucketed_vega`` metric first. Each cell is the PV
        sensitivity per one absolute volatility point (0.01) in the result
        currency. A nonzero residual appears separately for the whole instrument,
        even when selecting just one surface.

        Parameters
        ----------
        surface_id : str or None
            Exact surface identifier. Required when multiple surfaces are present.
            Omit to select the only surface.
        ax : Axes or None
            Destination axes. Omit for a new figure.

        Returns:
        -------
        Axes
            Signed node sensitivities sorted numerically on both axes. Absent
            coordinates are left blank. The color scale is centered on zero.
            A single (1y, 1) bucket can represent a flat surface. Its coordinates
            carry no reliable location, so it is shown without strike or expiry.
            A residual without any nodes is displayed on its own.

        Raises:
        ------
        ValueError
            If neither nodes nor a nonzero residual are present, a selected
            surface is ambiguous or absent, or the coordinates are invalid.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from datetime import date
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.dates import DayCount, VolatilityClock
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext, VolSurface
        >>> from finstack_quant.valuations.instruments import EquityOption, price_instrument
        >>> option, day = EquityOption.example(), date(2024, 1, 15)
        >>> market = MarketContext().insert(DiscountCurve.flat(option.discount_curve_id, day, 0.04, "act_365f"))
        >>> _ = market.insert_price(option.spot_id, 4600, "USD").insert_price(option.div_yield_id, 0.01)
        >>> _ = market.insert(
        ...     VolSurface(
        ...         option.vol_surface_id,
        ...         [0.25, 1.0],
        ...         [4000, 5000],
        ...         [[0.2, 0.18], [0.22, 0.19]],
        ...         secondary_axis="strike",
        ...         quote_type="black_lognormal",
        ...         interpolation_mode="vol",
        ...         expiry_clock=VolatilityClock(day, DayCount.ACT_365F),
        ...     )
        ... )
        >>> result = price_instrument(option, market, day, metrics=["bucketed_vega"])
        >>> result.plot.vega_heatmap(ax=Figure().subplots()).images[0].get_array().shape
        (2, 2)
        """
        result = self._obj
        buckets = result.metric_series("bucketed_vega")
        residual = result.get_metric("bucketed_vega_residual")
        units = f"{result.currency} per vol point"
        note = f"Instrument residual {residual:+.5g} {units}" if residual else ""
        if not buckets and note and surface_id is None:
            ax = _axes(ax, title="Vega", xlabel="", ylabel="")
            ax.set_xticks([])
            ax.set_yticks([])
            ax.text(0.5, 0.5, f"No surface nodes\n{note}", transform=ax.transAxes, ha="center", va="center", color=_INK)
            return ax
        if not buckets or any(len(coords) != 3 for coords, _ in buckets):
            raise ValueError("Request bucketed_vega with surface, expiry and strike coordinates.")
        surfaces = {coords[0] for coords, _ in buckets}
        if surface_id is None and len(surfaces) == 1:
            surface_id = next(iter(surfaces))
        if surface_id not in surfaces:
            raise ValueError(f"Choose one surface from {sorted(surfaces)}")
        data = {(expiry, strike): v for (sid, expiry, strike), v in buckets if sid == surface_id}
        expiries = sorted({e for e, _ in data}, key=lambda e: float(e.removesuffix("y")))
        strikes = sorted({s for _, s in data}, key=float)
        values = [[data.get((expiry, strike), nan) for strike in strikes] for expiry in expiries]
        title = f"{surface_id} · Vega ({units})"
        # A flat surface and a one-node observed grid can share this exact key.
        if expiries == ["1y"] and strikes == ["1"]:
            strikes, expiries = [""], [""]
            ax = _axes(ax, title=title, xlabel="Single bucket without expiry or strike allocation", ylabel="")
        else:
            ax = _axes(ax, title=title, xlabel="Strike", ylabel="Expiry")
        _heatmap(ax, values, strikes, expiries, limit=max(map(abs, data.values())), fmt=".3g")
        if note:
            ax.annotate(
                note,
                xy=(0.5, 0),
                xycoords=ax.xaxis.label,
                xytext=(0, -4),
                textcoords="offset points",
                ha="center",
                va="top",
                fontsize="small",
                color=_INK,
            )
        return ax

    def metric_buckets(self, metric: str, *, unit: str | None = None, ax: Axes | None = None) -> Axes:
        """Rank signed risk contributions by absolute size across native metric coordinates.

        The result must carry qualified entries, such as delta by leg, hazard
        sensitivity by tenor or weight risk by constituent.

        Parameters
        ----------
        metric : str
            Unqualified canonical base, such as "delta". The scalar total is
            excluded. Use a single family with identical units and bump conventions.
        unit : str or None
            Horizontal axis label including any bump or contract unit. Defaults
            to the declared unit and is required for undeclared units.
        ax : Axes or None
            Destination axes. Omit for a new figure.

        Returns:
        -------
        Axes
            Horizontal bars in raw units with every decoded coordinate visible.

        Raises:
        ------
        ValueError
            The base is invalid, has no components, contains nonfinite values or
            lacks a common unit. Unknown units require an explicit axis label.
        ImportError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import Bond, price_instrument
        >>> bond = Bond.example()
        >>> day = bond.issue_date
        >>> curve = DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f")
        >>> mark = price_instrument(bond, MarketContext().insert(curve), day, metrics=["bucketed_dv01"])
        >>> ax = mark.plot.metric_buckets("bucketed_dv01", unit="USD / bp", ax=Figure().subplots())
        >>> len(ax.patches) == len(mark.metric_series("bucketed_dv01"))
        True
        """
        result = self._obj
        rows = sorted(result.metric_series(metric), key=lambda row: abs(row[1]))
        if not rows or not all(isfinite(value) for _, value in rows):
            raise ValueError("Supply a metric with finite coordinate entries.")
        units = {u for key, u in result.metric_units().items() if key.startswith(f"{metric}::")}
        if len(units) != 1:
            raise ValueError("Select a metric with a common unit for all coordinates.")
        kind = units.pop()
        xlabel = _unit_label(kind, result.currency, unit)
        ax = _axes(ax, title=f"{result.instrument_id} · {metric}", xlabel=xlabel, ylabel="Risk coordinate", grid="x")
        values = [v for _, v in rows]
        ax.barh(range(len(rows)), values, color=_sign_colors(values))
        ax.set_yticks(range(len(rows)), [" / ".join(keys) for keys, _ in rows])
        ax.axvline(0, color=_MUTED, linewidth=0.8)
        _format_measure(ax, kind, unit, horizontal=True)
        return ax

    def theta_bridge(self, *, ax: Axes | None = None) -> Axes:
        """Compare signed carry and roll-down with the instrument's reported theta.

        Price with ``theta``, ``theta_carry``, ``theta_roll_down`` and
        ``theta_period_days`` together. Monetary amounts cover the engine's actual
        horizon, which may be fractional or zero. A model that ages only the
        exercise clock can assign all time decay to roll-down.

        Parameters
        ----------
        ax : Axes or None
            Existing axes or None to create a figure.

        Returns:
        -------
        Axes
            Signed waterfall in valuation currency. The final bar shows native
            theta independently of the components, with no daily rescaling.

        Raises:
        ------
        KeyError
            If a required measure is missing.
        ValueError
            If the horizon is negative or a required measure is nonfinite.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import Bond, price_instrument
        >>> bond = Bond.example()
        >>> day = bond.issue_date
        >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
        >>> keys = ["theta", "theta_carry", "theta_roll_down", "theta_period_days"]
        >>> value = price_instrument(bond, market, day, metrics=keys)
        >>> ax = value.plot.theta_bridge(ax=Figure().subplots())
        >>> float(ax.patches[-1].get_height()) == value["theta"]
        True
        """
        result = self._obj
        days = result["theta_period_days"]
        amounts = [result["theta_carry"], result["theta_roll_down"]]
        total = result["theta"]
        if days < 0 or not all(map(isfinite, (days, *amounts, total))):
            raise ValueError("Theta needs finite amounts and a nonnegative, finite horizon.")
        unit = f"{result.currency} over {days:g} day{'' if days == 1 else 's'}"
        ax = _axes(ax, title=f"{result.instrument_id} · theta", xlabel="", ylabel=unit)
        return _waterfall(ax, ["Carry", "Roll-down"], amounts, ("Theta", total), losses=True, annotate=True)

    def carry_bridge(self, *, ax: Axes | None = None) -> Axes:
        """Reconcile coupon income, pull to par, roll-down and funding to reported carry.

        Price with ``carry_total``, ``coupon_income``, ``pull_to_par``,
        ``roll_down`` and ``funding_cost``, all in the valuation currency. When the
        engine flags an unavailable yield split, roll-down includes pull to par.

        Parameters
        ----------
        ax : Axes or None
            Target axes. Omit for a new figure.

        Returns:
        -------
        Axes
            Signed waterfall over the reported horizon. Funding cost is displayed
            as a deduction. The last bar is the native carry_total.

        Raises:
        ------
        KeyError
            One of the five required measures was not returned by the engine.
        ImportError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import Bond, price_instrument
        >>> bond = Bond.example()
        >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
        >>> keys = ["carry_total", "coupon_income", "pull_to_par", "roll_down", "funding_cost"]
        >>> mark = price_instrument(bond, MarketContext().insert(curve), bond.issue_date, metrics=keys)
        >>> ax = mark.plot.carry_bridge(ax=Figure().subplots())
        >>> float(ax.patches[-1].get_height()) == mark["carry_total"]
        True
        """
        result = self._obj
        total = result["carry_total"]
        coupon = result.get_metric("coupon_income") or 0.0
        funding = result.get_metric("funding_cost") or 0.0
        if result.get_metric("carry_decomposition_degenerate") or result.get_metric("pull_to_par") is None:
            unsplit = result.get_metric("roll_down")
            if unsplit is None:
                unsplit = total - coupon + funding
            amounts = [coupon, unsplit, -funding]
            labels = ["Coupon income", "Unsplit PV change", "Funding"]
        else:
            amounts = [coupon, result["pull_to_par"], result["roll_down"], -funding]
            labels = ["Coupon income", "Pull to par", "Roll-down", "Funding"]
        days = result.get_metric("theta_period_days")
        horizon = "" if days is None else f" · {days:g} calendar day{'' if days == 1 else 's'}"
        ax = _axes(ax, title=f"{result.instrument_id} · carry{horizon}", xlabel="", ylabel=result.currency)
        return _waterfall(ax, labels, amounts, ("Total carry", total), losses=True, annotate=True)


def cs01(result: Sequence[ValuationResult], *, ax: Axes | None = None) -> Axes:
    """Compare signed PV changes of several marks for a one basis point credit spread widening.

    Use ``result.plot.cs01()`` for a single mark.

    Parameters
    ----------
    result : sequence of ValuationResult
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
    TypeError
        If given a single valuation instead of a sequence.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Bond, TermLoan, price_instrument
    >>> bond, loan = Bond.example(), TermLoan.example()
    >>> market = MarketContext()
    >>> for curve_id in {bond.discount_curve_id, loan.discount_curve_id}:
    ...     _ = market.insert(DiscountCurve.flat(curve_id, bond.issue_date, 0.04, "act_365f"))
    >>> marks = [price_instrument(trade, market, bond.issue_date, metrics=["cs01"]) for trade in (bond, loan)]
    >>> ax = plots.cs01(marks, ax=Figure().subplots())
    >>> [float(bar.get_width()) for bar in ax.patches] == [mark["cs01"] for mark in marks]
    True
    """
    from finstack_quant.valuations import ValuationResult

    if isinstance(result, ValuationResult):
        raise TypeError("Pass a list of valuations, or draw a single one with result.plot.cs01()")
    return _cs01_bars(list(result), ax)


def _cs01_bars(marks: Sequence[ValuationResult], ax: Axes | None) -> Axes:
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
