"""Inspect credit derivative legs, term spreads, tranche losses and quoted option premiums.

Examples:
--------
>>> from datetime import date
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
>>> from finstack_quant import reporting
>>> from finstack_quant.reporting import plots
>>> from finstack_quant.valuations.instruments import CreditDefaultSwap, price_instrument
>>> today = date(2025, 1, 15)
>>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", today, 0.04, "act_365f"))
>>> _ = market.insert(HazardCurve.flat("CORP-HAZARD", today, 0.02, 0.4, "act_365f"))
>>> cds = CreditDefaultSwap.example()
>>> result = price_instrument(cds, market, today, metrics=["premium_leg_pv", "protection_leg_pv", "par_spread"])
>>> left, right = Figure().subplots(1, 2)
>>> _ = plots.cds_legs([result], ax=left)
>>> _ = reporting.CdsSpreadCurve([(cds, result)]).plot(ax=right)
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import _INK, _MUTED, _amount, _axes, _date_ticks, _font, _legend, _money_axis, _percent, _scale

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant.reporting import CdsOptionSmile, CdsSpreadCurve, TrancheLosses
    from finstack_quant.valuations import ValuationResult
    from finstack_quant.valuations.instruments import CdsIndex, CdsOption, CdsTranche, CreditDefaultSwap


def _check_snapshot(results: Sequence[ValuationResult]) -> None:
    if not results:
        raise ValueError("Provide at least one valuation.")
    if len({r.as_of for r in results}) > 1 or len({r.currency for r in results}) > 1:
        raise ValueError("Select valuations with a common date and currency.")


def _check_pairs(
    pairs: Sequence[tuple[CreditDefaultSwap | CdsIndex | CdsTranche | CdsOption, ValuationResult]],
) -> None:
    _check_snapshot([result for _, result in pairs])
    if any(trade.id != result.instrument_id for trade, result in pairs):
        raise ValueError("Pair each instrument with its valuation by matching instrument IDs.")


def cds_legs(results: Sequence[ValuationResult], *, ax: Axes | None = None) -> Axes:
    """Compare CDS premium and protection leg values with the signed trade value.

    Parameters
    ----------
    results : sequence of ValuationResult
        Single-name CDS or CDS index valuations with premium_leg_pv and
        protection_leg_pv in one currency on one date. Both legs retain the
        engine's gross amounts. The signed trade value uses the trade's own
        accrual and upfront conventions and can differ from the leg difference.
    ax : Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    Axes
        Grouped bars for leg PVs and diamonds for signed trade values.

    Raises:
    ------
    ValueError
        If results are empty, dates or currencies differ, or instrument IDs repeat.
    KeyError
        If either leg metric is missing.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import CreditDefaultSwap, price_instrument
    >>> today = date(2025, 1, 15)
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", today, 0.04, "act_365f"))
    >>> _ = market.insert(HazardCurve.flat("CORP-HAZARD", today, 0.02, 0.4, "act_365f"))
    >>> cds = CreditDefaultSwap.example()
    >>> result = price_instrument(cds, market, today, metrics=["premium_leg_pv", "protection_leg_pv"])
    >>> ax = plots.cds_legs([result], ax=Figure().subplots())
    >>> float(ax.patches[0].get_height()) == result["premium_leg_pv"]
    True
    """
    _check_snapshot(results)
    ids = [result.instrument_id for result in results]
    if len(set(ids)) != len(ids):
        raise ValueError("Provide a single valuation per instrument ID.")
    premiums = [result["premium_leg_pv"] for result in results]
    protection = [result["protection_leg_pv"] for result in results]
    factor, suffix = _scale([*premiums, *protection])
    ylabel = f"PV ({results[0].currency}{suffix})"
    ax = _axes(ax, title=f"CDS legs · {results[0].as_of}", xlabel="Instrument", ylabel=ylabel)
    _money_axis(ax, factor)
    positions = range(len(ids))
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    ax.bar([x - 0.19 for x in positions], premiums, width=0.36, label="Premium")
    ax.bar([x + 0.19 for x in positions], protection, width=0.36, label="Protection")
    ax.plot(positions, [result.price for result in results], "D", color=_INK, label="Trade PV")
    ax.set_xticks(positions, ids, rotation=30 if len(ids) > 4 else 0)
    _legend(ax)
    return ax


class CdsSpreadCurvePlots(_ObjectPlots):
    """Plot the term structure of single-name or index CDS par spreads.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import CreditDefaultSwap, price_instrument
    >>> today = date(2025, 1, 15)
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", today, 0.04, "act_365f"))
    >>> _ = market.insert(HazardCurve.flat("CORP-HAZARD", today, 0.02, 0.4, "act_365f"))
    >>> cds = CreditDefaultSwap.example()
    >>> result = price_instrument(cds, market, today, metrics=["par_spread"])
    >>> ax = reporting.CdsSpreadCurve([(cds, result)]).plot(ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[0]) == result["par_spread"]
    True
    """

    __slots__ = ()
    _obj: CdsSpreadCurve

    def __call__(self, *, label: str | None = None, ax: Axes | None = None) -> Axes:
        """Plot the term structure of single-name or index CDS par spreads.

        Parameters
        ----------
        label : str or None
            Series legend for overlays. Defaults to the credit curve ID.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Par spreads in native basis points, ordered by contractual maturity.

        Raises:
        ------
        ValueError
            If pairs are empty, IDs mismatch, dates of valuation, currencies or
            credit curves differ, or maturities repeat.
        KeyError
            If par_spread is missing.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from datetime import date
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
        >>> from finstack_quant import reporting
        >>> from finstack_quant.valuations.instruments import CreditDefaultSwap, price_instrument
        >>> today = date(2025, 1, 15)
        >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", today, 0.04, "act_365f"))
        >>> _ = market.insert(HazardCurve.flat("CORP-HAZARD", today, 0.02, 0.4, "act_365f"))
        >>> cds = CreditDefaultSwap.example()
        >>> result = price_instrument(cds, market, today, metrics=["par_spread"])
        >>> ax = reporting.CdsSpreadCurve([(cds, result)]).plot(ax=Figure().subplots())
        >>> float(ax.lines[0].get_ydata()[0]) == result["par_spread"]
        True
        """
        pairs = self._obj.pairs
        curves = {trade.protection_leg.credit_curve_id for trade, _ in pairs}
        if len(curves) != 1:
            raise ValueError("Select CDS trades referencing a single credit curve.")
        points = sorted((trade.premium_leg.end, result["par_spread"]) for trade, result in pairs)
        dates, spreads = zip(*points, strict=True)
        if len(set(dates)) != len(dates):
            raise ValueError("Provide one par spread per maturity.")
        ax = _axes(ax, title=f"CDS par spreads · {pairs[0][1].as_of}", xlabel="Maturity", ylabel="Par spread (bp)")
        ax.plot(dates, spreads, marker="o", label=label or curves.pop())
        _date_ticks(ax)
        _legend(ax)
        return ax


class TrancheLossesPlots(_ObjectPlots):
    """Compare expected loss through maturity across CDS index tranches.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexData
    >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import CdsTranche, price_instrument
    >>> trade = CdsTranche.example()
    >>> today = date(2025, 1, 15)
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", today, 0.04, "act_365f"))
    >>> hazard = HazardCurve.flat(trade.credit_index_id, today, 0.02, 0.4, "act_365f")
    >>> corr = BaseCorrelationCurve("BC", [(3.0, 0.20), (7.0, 0.25), (100.0, 0.50)])
    >>> from finstack_quant.models.correlation import CopulaSpec
    >>> binding = {
    ...     "series": 42,
    ...     "index_version": 1,
    ...     "maturity": "2029-12-20",
    ...     "market_origin": "2025-01-15",
    ...     "curve_id": "BC",
    ...     "quote_ids": [],
    ...     "copula_fingerprint": CopulaSpec.gaussian().fingerprint(),
    ... }
    >>> data = CreditIndexData(125, 0.4, hazard, corr, [binding])
    >>> _ = market.insert(hazard).insert(corr).insert_credit_index(trade.credit_index_id, data)
    >>> result = price_instrument(trade, market, today, metrics=["expected_loss"])
    >>> ax = reporting.TrancheLosses([(trade, result)]).plot(ax=Figure().subplots())
    >>> float(ax.patches[0].get_height()) == result["expected_loss"]
    True
    """

    __slots__ = ()
    _obj: TrancheLosses

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare expected loss through maturity across CDS index tranches.

        Parameters
        ----------
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Currency loss bars sorted by attachment and detachment in percentage points.

        Raises:
        ------
        ValueError
            If pairs are empty, IDs mismatch, valuation dates, currencies, index
            series, versions or maturities differ, or tranche bands repeat.
        KeyError
            If expected_loss is missing.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from datetime import date
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexData
        >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
        >>> from finstack_quant import reporting
        >>> from finstack_quant.valuations.instruments import CdsTranche, price_instrument
        >>> trade = CdsTranche.example()
        >>> today = date(2025, 1, 15)
        >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", today, 0.04, "act_365f"))
        >>> hazard = HazardCurve.flat(trade.credit_index_id, today, 0.02, 0.4, "act_365f")
        >>> corr = BaseCorrelationCurve("BC", [(3.0, 0.20), (7.0, 0.25), (100.0, 0.50)])
        >>> from finstack_quant.models.correlation import CopulaSpec
        >>> binding = {
        ...     "series": 42,
        ...     "index_version": 1,
        ...     "maturity": "2029-12-20",
        ...     "market_origin": "2025-01-15",
        ...     "curve_id": "BC",
        ...     "quote_ids": [],
        ...     "copula_fingerprint": CopulaSpec.gaussian().fingerprint(),
        ... }
        >>> data = CreditIndexData(125, 0.4, hazard, corr, [binding])
        >>> _ = market.insert(hazard).insert(corr).insert_credit_index(trade.credit_index_id, data)
        >>> result = price_instrument(trade, market, today, metrics=["expected_loss"])
        >>> ax = reporting.TrancheLosses([(trade, result)]).plot(ax=Figure().subplots())
        >>> float(ax.patches[0].get_height()) == result["expected_loss"]
        True
        """
        pairs = self._obj.pairs
        if len({(t.index_name, t.series, t.index_version, t.maturity) for t, _ in pairs}) > 1:
            raise ValueError("Select one index series, version and maturity.")
        points = sorted((t.attach_pct, t.detach_pct, r["expected_loss"]) for t, r in pairs)
        if len({(a, d) for a, d, _ in points}) != len(points):
            raise ValueError("Provide one loss per tranche band.")
        trade, result = pairs[0]
        factor, suffix = _scale(loss for _, _, loss in points)
        ax = _axes(
            ax,
            title=f"{trade.index_name} S{trade.series} · expected loss to {trade.maturity}",
            xlabel="Attachment and detachment",
            ylabel=f"Expected loss ({result.currency}{suffix})",
        )
        factor = _money_axis(ax, factor)
        labels = [f"{a:g}-{d:g}%" for a, d, _ in points]
        bars = ax.bar(labels, [loss for _, _, loss in points])
        if len(labels) > 5:
            ax.tick_params(axis="x", labelrotation=30)
        else:
            labels = [_amount(loss, factor=factor) for _, _, loss in points]
            ax.bar_label(bars, labels=labels, padding=3, fontsize=8, color=_INK, fontfamily=_font(mono=True))
            ax.margins(y=0.12)
        return ax


class CdsOptionSmilePlots(_ObjectPlots):
    """Plot CDS option implied volatility against spread or clean-price strike.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import CdsOption
    >>> today = date(2025, 1, 15)
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", today, 0.04, "act_365f"))
    >>> _ = market.insert(HazardCurve.flat("CORP-HAZARD", today, 0.02, 0.4, "act_365f"))
    >>> trade = CdsOption.example()
    >>> vol = trade.implied_vol(market, today, Money(175_000, "USD"), Money(0.01, "USD"))
    >>> ax = reporting.CdsOptionSmile([(trade, vol)], today).plot(ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[0]) == vol
    True
    """

    __slots__ = ()
    _obj: CdsOptionSmile

    def __call__(self, *, label: str | None = None, ax: Axes | None = None) -> Axes:
        """Plot CDS option implied volatility against spread or clean-price strike.

        Parameters
        ----------
        label : str or None
            Legend text. Defaults to the credit curve ID and underlying maturity.
        ax : Axes or None
            Destination axes. Omit to create a new figure. Overlay only like strike units.

        Returns:
        -------
        Axes
            Lognormal volatility in decimals with percentage labels. Spread strikes
            stay in decimals with basis-point labels. Clean prices stay in points.

        Raises:
        ------
        ValueError
            If expiries, underlying curves, maturities or strike conventions
            differ, or strikes repeat.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from datetime import date
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant import reporting
        >>> from finstack_quant.valuations.instruments import CdsOption
        >>> today = date(2025, 1, 15)
        >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", today, 0.04, "act_365f"))
        >>> _ = market.insert(HazardCurve.flat("CORP-HAZARD", today, 0.02, 0.4, "act_365f"))
        >>> trade = CdsOption.example()
        >>> vol = trade.implied_vol(market, today, Money(175_000, "USD"), Money(0.01, "USD"))
        >>> ax = reporting.CdsOptionSmile([(trade, vol)], today).plot(ax=Figure().subplots())
        >>> float(ax.lines[0].get_ydata()[0]) == vol
        True
        """
        pairs = self._obj.pairs
        if len({(t.expiry, t.credit_curve_id, t.underlying_maturity, t.underlying_is_index) for t, _ in pairs}) > 1:
            raise ValueError("Select one option expiry and underlying.")
        trade = pairs[0][0]
        kind = next(iter(trade.strike))
        if any(kind not in t.strike for t, _ in pairs):
            raise ValueError("Use a single strike convention.")
        points = sorted((float(t.strike[kind]), vol) for t, vol in pairs)
        strikes, vols = zip(*points, strict=True)
        if len(set(strikes)) != len(strikes):
            raise ValueError("Provide one implied volatility per strike.")
        ax = _axes(
            ax,
            title=f"CDS option smile · expiry {trade.expiry}",
            xlabel="Spread strike (bp)" if kind == "spread" else "Clean price strike (points)",
            ylabel="Implied volatility",
        )
        ax.plot(strikes, vols, marker="o", label=label or f"{trade.credit_curve_id} · {trade.underlying_maturity}")
        if kind == "spread":
            ax.xaxis.set_major_formatter(lambda value, _: f"{value * 10_000:g}")
        _percent(ax)
        _legend(ax)
        return ax
