"""Inspect private fund events, property financing and basket exposures.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.reporting import plots
>>> from finstack_quant.valuations.instruments import PrivateMarketsFund
>>> plots.fund_cashflows(PrivateMarketsFund.example(), ax=Figure().subplots()).get_ylabel()
'Gross cash (USD m)'
"""

from __future__ import annotations

from datetime import date
from typing import TYPE_CHECKING, cast

from ._metrics import _measure, _same_trade
from ._style import _COBALT, _INK, _MUTED, _SECONDARY, _axes, _format_path, _legend, _money_axis, _scale, _sign_colors

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant.valuations import ValuationResult
    from finstack_quant.valuations.instruments import Basket, PrivateMarketsFund, RealEstateAsset


def _events(ax: Axes, points: list[tuple[date, float]], label: str, color: str, marker: str) -> None:
    if points:
        dates, values = zip(*points, strict=True)
        ax.vlines(dates, 0, values, color=color, linewidth=2)
        ax.plot(dates, values, linestyle="none", marker=marker, color=color, label=label)


def fund_cashflows(fund: PrivateMarketsFund, *, ax: Axes | None = None) -> Axes:
    """Distinguish capital calls, deal proceeds and distributions on their original dates.

    Parameters
    ----------
    fund : PrivateMarketsFund
        Complete event schedule, including projections. Contributions are drawn
        below zero. Gross proceeds and distributions are positive before GP
        carry. Use ``cashflow_profile`` on the priced envelope for LP settlements.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Separate stems for every gross event in whole fund currency units.

    Raises:
    ------
    ValueError
        If the fund has no events.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import PrivateMarketsFund
    >>> ax = plots.fund_cashflows(PrivateMarketsFund.example(), ax=Figure().subplots())
    >>> ax.get_xlabel()
    'Event date'
    """
    events = fund.events
    if not events:
        raise ValueError("The fund has no events.")
    series: dict[str, list[tuple[date, float]]] = {}
    for event in events:
        kind = str(event["kind"])
        amount = float(cast(dict[str, str], event["amount"])["amount"])
        day = date.fromisoformat(str(event["date"]))
        series.setdefault(kind, []).append((day, -amount if kind == "contribution" else amount))
    factor, suffix = _scale(v for points in series.values() for _, v in points)
    ylabel = f"Gross cash ({fund.currency}{suffix})"
    ax = _axes(ax, title=f"Fund events · {fund.id}", xlabel="Event date", ylabel=ylabel)
    _money_axis(ax, factor)
    _events(ax, series.get("contribution", []), "Capital calls", _MUTED, "v")
    _events(ax, series.get("proceeds", []), "Deal proceeds", _SECONDARY, "s")
    _events(ax, series.get("distribution", []), "Distributions", _COBALT, "^")
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    ax.margins(y=0.2)
    return _format_path(ax, percent=False)


def fund_multiples(results: Sequence[ValuationResult], *, ax: Axes | None = None) -> Axes:
    """Compare realized LP distributions and total LP value relative to paid-in capital.

    Parameters
    ----------
    results : sequence of ValuationResult
        Valuations of one fund, sorted by date for display. Request ``dpi_lp``
        and ``tvpi_lp`` at every date. DPI uses realized LP distributions after
        carry. TVPI includes the residual position value at each valuation date.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Both native multiples at their observation dates with a 1x reference.

    Raises:
    ------
    ValueError
        If the sequence is empty, fund IDs or currencies differ, dates
        repeat or a multiple is nonfinite.
    KeyError
        If an observation lacks either LP multiple.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import PrivateMarketsFund, price_instrument
    >>> fund = PrivateMarketsFund.example()
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2024-01-01", 0.05, "act_365f"))
    >>> dates = ["2024-06-15", "2026-03-01"]
    >>> history = [price_instrument(fund, market, day, metrics=["dpi_lp", "tvpi_lp"]) for day in dates]
    >>> plots.fund_multiples(history, ax=Figure().subplots()).get_ylabel()
    'Multiple of paid-in capital (x)'
    """
    import numpy as np

    _same_trade(results, same_date=False)
    ordered = sorted(results, key=lambda r: r.as_of)
    dates = np.asarray([r.as_of for r in ordered], dtype="datetime64[D]")
    if len(set(dates)) != len(dates):
        raise ValueError("Provide one fund valuation per date.")
    dpi, _, _ = _measure(ordered, "dpi_lp")
    tvpi, _, _ = _measure(ordered, "tvpi_lp")
    ax = _axes(
        ax,
        title=f"LP multiples · {results[0].instrument_id}",
        xlabel="Valuation date",
        ylabel="Multiple of paid-in capital (x)",
    )
    ax.step(dates, dpi, where="post", marker="s", color=_COBALT, label="DPI")
    ax.plot(dates, tvpi, marker="o", color=_INK, label="TVPI")
    ax.axhline(1, color=_MUTED, linestyle="--", linewidth=1)
    ax.margins(y=0.2)
    return _format_path(ax, percent=False)


def property_cashflows(asset: RealEstateAsset, *, ax: Axes | None = None) -> Axes:
    """Show annual net operating income and capital expenditure on their scheduled dates.

    Parameters
    ----------
    asset : RealEstateAsset
        Full property schedule in native currency. Capital expenditures are
        positive costs in the contract and drawn below zero. Missing CapEx
        produces no series. No exit, financing or purchase flows are added.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Undiscounted operating amounts at each date, including off-cycle CapEx.

    Raises:
    ------
    ValueError
        If neither schedule contains a cashflow.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import RealEstateAsset
    >>> asset = RealEstateAsset.example().to_builder().capex_schedule([("2027-06-01", 25000)]).build()
    >>> plots.property_cashflows(asset, ax=Figure().subplots()).get_ylabel()
    'Cash (USD)'
    """
    noi = asset.noi_schedule
    capex = asset.capex_schedule or []
    if not noi and not capex:
        raise ValueError("Provide a property with scheduled NOI or CapEx.")
    factor, suffix = _scale(v for _, v in [*noi, *capex])
    ylabel = f"Cash ({asset.currency}{suffix})"
    ax = _axes(ax, title=f"Property operations · {asset.id}", xlabel="Cashflow date", ylabel=ylabel)
    _money_axis(ax, factor)
    _events(ax, noi, "NOI", _SECONDARY, "o")
    _events(ax, [(d, -v) for d, v in capex], "CapEx", _MUTED, "v")
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    ax.margins(y=0.2)
    return _format_path(ax, percent=False)


def property_coverage(results: Sequence[ValuationResult], *, ax: Axes | None = None) -> Axes:
    """Compare minimum scheduled and interest-only debt service coverage across financings.

    Parameters
    ----------
    results : sequence of ValuationResult
        One levered real estate equity valuation per case on a common date.
        Request ``real_estate::dscr_min`` and ``real_estate::dscr_min_interest_only``.
        Both use NOI over cash interest and fees. Scheduled coverage includes
        scheduled amortization in debt service. Neither includes balloon payments.
        The two minima can occur on different dates.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Pairs of DSCR multiples in input order. The dashed line marks 1x coverage.

    Raises:
    ------
    ValueError
        If no valuations are provided, case IDs repeat or valuation dates differ.
    KeyError
        If a valuation lacks a required coverage measure.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Bond, LeveredRealEstateEquity, price_instrument
    >>> debt = {"type": "bond", "spec": Bond.example_amortizing().to_dict()}
    >>> position = LeveredRealEstateEquity.example().to_builder().financing([debt]).build()
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2024-01-01", 0.05, "act_365f"))
    >>> keys = ["real_estate::dscr_min", "real_estate::dscr_min_interest_only"]
    >>> value = price_instrument(position, market, "2024-01-01", metrics=keys)
    >>> len(plots.property_coverage([value], ax=Figure().subplots()).patches)
    2
    """
    labels = [r.instrument_id for r in results]
    if len({r.as_of for r in results}) != 1 or len(set(labels)) != len(labels):
        raise ValueError("Provide distinct financing IDs on one valuation date.")
    scheduled = [r["real_estate::dscr_min"] for r in results]
    interest = [r["real_estate::dscr_min_interest_only"] for r in results]
    ax = _axes(ax, title=f"Minimum coverage · {results[0].as_of}", xlabel="Financing case", ylabel="Minimum DSCR (x)")
    ax.bar([i - 0.2 for i in range(len(labels))], scheduled, width=0.4, label="Scheduled", color=_INK)
    ax.bar([i + 0.2 for i in range(len(labels))], interest, width=0.4, label="Interest only", color=_COBALT)
    ax.set_xticks(range(len(labels)), labels, rotation=30 if len(labels) > 4 else 0)
    ax.axhline(1, color=_MUTED, linestyle="--", linewidth=1)
    ax.margins(y=0.2)
    _legend(ax)
    return ax


def basket_weights(basket: Basket, *, ax: Axes | None = None) -> Axes:
    """Display the basket's signed contract weights by constituent ID.

    Parameters
    ----------
    basket : Basket
        Weight-based constituents in decimal units. Weights are shown as
        supplied without normalization, mark adjustment or FX conversion.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Horizontal percentage bars in alphabetical ID order.

    Raises:
    ------
    ValueError
        If the basket is empty or any constituent specifies physical units.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Basket
    >>> ax = plots.basket_weights(Basket.example(), ax=Figure().subplots())
    >>> len(ax.patches)
    2
    """
    rows = basket.constituents
    if not rows or any(row["units"] is not None for row in rows):
        raise ValueError("Provide weight-based basket constituents without explicit units.")
    ax = _axes(ax, title=f"Contract weights · {basket.id}", xlabel="Weight", ylabel="Constituent", grid="x")

    from matplotlib.ticker import PercentFormatter

    ax.xaxis.set_major_formatter(PercentFormatter(xmax=1))
    ordered = sorted(rows, key=lambda row: str(row["id"]))
    labels = [str(row["id"]) for row in ordered]
    values = [cast(float, row["weight"]) for row in ordered]
    ax.barh(range(len(values)), values, color=_sign_colors(values), height=0.6)
    ax.set_yticks(range(len(labels)), labels)
    ax.yaxis.set_inverted(True)
    ax.axvline(0, color=_MUTED, linewidth=0.8)
    return ax
