"""Inspect market quotes, relative value and exercise choices for fixed income.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
>>> from finstack_quant import reporting
>>> from finstack_quant.valuations.instruments import Bond, compute_quotes
>>> bond = Bond.example()
>>> day = bond.issue_date
>>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
>>> quotes = [compute_quotes(bond, market, day, {"ytm": y}) for y in (0.03, 0.04, 0.05)]
>>> left, right = Figure().subplots(1, 2)
>>> _ = reporting.PriceYield(quotes).plot(ax=left)
>>> _ = reporting.PriceSpread(quotes).plot(ax=right)
"""

from __future__ import annotations

from collections.abc import Mapping
from math import isfinite
from typing import TYPE_CHECKING, cast

from finstack_quant.reporting._theme import _ADVERSE_TEXT

from ._accessor import _ObjectPlots
from ._style import _ADVERSE, _COBALT, _INK, _MUTED, _axes, _date_ticks, _legend, _money_axis, _percent, _scale

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant.reporting import PikToggle, PriceSpread, PriceYield
    from finstack_quant.valuations import ValuationResult
    from finstack_quant.valuations.instruments import (
        BondBreakevenLadder,
        BondQuoteSet,
        BondWorkoutLadder,
        ConvertibleSpotLadder,
    )

_YIELDS = {
    "ytm": "Yield to maturity",
    "ytw": "Yield to worst",
    "ytc": "Yield to call",
    "yt2y": "Yield to year 2",
    "yt3y": "Yield to year 3",
    "yt4y": "Yield to year 4",
}
_SPREADS = {
    "z_spread": "Z-spread",
    "discount_margin": "Discount margin",
    "dm3y": "Discount margin to year 3",
    "dm4y": "Discount margin to year 4",
    "oas": "Option-adjusted spread",
    "i_spread": "I-spread",
    "g_spread": "G-spread",
    "asw_market": "Market asset swap spread",
}
_DURATIONS = {
    "spread_duration": "Spread duration",
    "duration_mod": "Modified duration",
    "duration_mac": "Macaulay duration",
    "wal": "Weighted average life",
}


def _metric(result: ValuationResult, key: str, unit: str) -> float:
    value = result[key]
    if result.metric_units()[key] != unit or not isfinite(value):
        raise ValueError(f"Expected a finite {key} in {unit} units for {result.instrument_id}.")
    return value


def _quote_curve(
    quotes: Sequence[BondQuoteSet] | Mapping[float, ValuationResult], key: str, label: str | None, ax: Axes | None
) -> Axes:
    if not quotes:
        raise ValueError("Supply at least one price quote.")
    points: list[tuple[float, float]] = []
    if isinstance(quotes, Mapping):
        marks = cast("Mapping[float, ValuationResult]", quotes)
        first = next(iter(marks.values()))
        for price, value in marks.items():
            if (
                value.instrument_id != first.instrument_id
                or value.as_of != first.as_of
                or value.currency != first.currency
            ):
                raise ValueError("Use one instrument, valuation date and currency per quote curve.")
            points.append((_metric(value, key, "decimal"), price))
        label = label or first.instrument_id
    else:
        for quote in quotes:
            rate = getattr(quote, key, None)
            if rate is None:
                raise ValueError(f"{key} is unavailable for a supplied quote.")
            points.append((rate, quote.clean_price_pct))
    if not all(isfinite(rate) and isfinite(price) for rate, price in points):
        raise ValueError("Use finite rate and price quotes.")
    if len({rate for rate, _ in points}) != len(points):
        raise ValueError(f"Supply distinct {key} levels for one curve.")
    points.sort()
    is_yield = key in _YIELDS
    ax = _axes(
        ax,
        title="Price vs yield" if is_yield else "Price vs spread",
        xlabel=_YIELDS[key] if is_yield else f"{_SPREADS[key]} (bp)",
        ylabel="Clean price (% of par)",
    )
    if is_yield:
        from matplotlib.ticker import PercentFormatter

        ax.xaxis.set_major_formatter(PercentFormatter(xmax=1))
    ax.plot(
        [rate if is_yield else rate * 10_000 for rate, _ in points],
        [price for _, price in points],
        marker="o",
        markersize=3,
        label=label,
    )
    _legend(ax)
    return ax


def spread_duration(
    results: Sequence[ValuationResult],
    *,
    spread: str = "z_spread",
    duration: str = "spread_duration",
    annotate: bool = True,
    label: str | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Compare spreads against duration or weighted average life across securities.

    Parameters
    ----------
    results : sequence of ValuationResult
        One mark per instrument ID on a common date and in a common currency.
        Supply comparable reference curves and quote conventions.
    spread : str
        Vertical measure. Choose "z_spread" (default), "oas", "i_spread",
        "g_spread", "asw_market" or "discount_margin".
    duration : str
        Horizontal measure. Choose "spread_duration" (default),
        "duration_mod", "duration_mac" or "wal", all in years.
    annotate : bool
        Display each instrument ID by its point, by default True.
    label : str or None
        Optional legend label for this group of marks.
    ax : Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    Axes
        One point per security. Decimal spreads are displayed in signed basis points.

    Raises:
    ------
    ValueError
        If results are empty, IDs repeat, dates or currencies differ, a metric
        is unsupported, or a value is nonfinite or has incompatible units.
    KeyError
        If a result lacks a selected metric.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Bond, PriceExtras, price_instrument
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> quote = PriceExtras(instrument_pricing_overrides={"market_quotes": {"quoted_clean_price_pct": 98.0}})
    >>> mark = price_instrument(bond, market, day, metrics=["z_spread", "spread_duration"], extras=quote)
    >>> ax = plots.spread_duration([mark], ax=Figure().subplots())
    >>> ax.get_xlabel()
    'Spread duration (years)'
    """
    if spread not in _SPREADS or duration not in _DURATIONS:
        raise ValueError(f"Choose a spread from {list(_SPREADS)} and duration from {list(_DURATIONS)}.")
    if not results or len({value.instrument_id for value in results}) != len(results):
        raise ValueError("Supply nonempty results with one mark per instrument ID.")
    if len({(value.currency, value.as_of) for value in results}) != 1:
        raise ValueError("Use one currency and valuation date.")
    years = [_metric(value, duration, "years") for value in results]
    spreads = [10_000 * _metric(value, spread, "decimal") for value in results]
    ax = _axes(
        ax,
        title=f"Relative value · {results[0].currency} · {results[0].as_of}",
        xlabel=f"{_DURATIONS[duration]} (years)",
        ylabel=f"{_SPREADS[spread]} (bp)",
    )
    ax.scatter(years, spreads, label=label)
    if annotate:
        ax.margins(x=0.1, y=0.15)
        for value, x, y in zip(results, years, spreads, strict=True):
            ax.annotate(
                value.instrument_id,
                (x, y),
                xytext=(0, 6),
                textcoords="offset points",
                ha="center",
                fontsize="small",
                color=_INK,
            )
    _legend(ax)
    return ax


class BondWorkoutLadderPlots(_ObjectPlots):
    """Charts of a ``BondWorkoutLadder``, reached as ``ladder.plot``.

    ``ladder.plot()`` shows each exit's yield and flags the worst.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, bond_workout_ladder
    >>> day = "2025-01-15"
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", day, 0.04, "act_365f"))
    >>> overrides = {"market_quotes": {"quoted_clean_price_pct": 108.0}}
    >>> bond = Bond.example_callable().to_builder().instrument_pricing_overrides(overrides).build()
    >>> ladder = bond_workout_ladder(bond, market, day)
    >>> ax = ladder.plot(ax=Figure().subplots())
    >>> len(ax.get_yticklabels()) == len(ladder.rows)
    True
    """

    __slots__ = ()
    _obj: BondWorkoutLadder

    def __call__(self, *, measure: str = "yield_rate", ax: Axes | None = None) -> Axes:
        """Show each exit's yield or I-spread and flag the engine's worst yield.

        Row labels show the exit date, type and clean redemption in percent of
        outstanding par.

        Parameters
        ----------
        measure : str
            "yield_rate" (default) for street yield from the quote date, or
            "i_spread" for the spread to the corresponding swap par rate.
            The highlighted row always follows the engine's yield-to-worst flag.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            One row per exit in engine order, with decimal yields formatted
            as percentages or I-spreads in basis points. Unavailable exits
            retain their labels and have no marker.

        Raises:
        ------
        ValueError
            If the measure is unsupported or no exit has a finite value.
        ImportError
            If Matplotlib is unavailable.
        """
        ladder = self._obj
        if measure not in {"yield_rate", "i_spread"}:
            raise ValueError("Choose yield_rate or i_spread.")
        is_yield = measure == "yield_rate"
        rows = ladder.rows
        values = [row.yield_rate if is_yield else row.i_spread for row in rows]
        if not any(value is not None and isfinite(value) for value in values):
            raise ValueError(f"No exits have a finite {measure}.")
        ax = _axes(
            ax,
            title=f"{ladder.instrument_id} · Clean {ladder.clean_price_pct:g} · {ladder.quote_date}",
            xlabel="Yield to exit" if is_yield else "I-spread (bp)",
            ylabel="",
            grid="x",
        )
        if is_yield:
            from matplotlib.ticker import PercentFormatter

            ax.xaxis.set_major_formatter(PercentFormatter(xmax=1))
        labels = []
        for i, (row, value) in enumerate(zip(rows, values, strict=True)):
            kind = "Make-whole call" if row.make_whole else row.kind.capitalize()
            labels.append(f"{row.date}  {kind} {row.redemption_price_pct:g}" + (" · YTW" if row.is_worst else ""))
            color = _ADVERSE_TEXT if row.is_worst else _COBALT
            if value is None or not isfinite(value):
                ax.text(0.02, i, "Unavailable", transform=ax.get_yaxis_transform(), va="center", color=color)
                continue
            x = value if is_yield else value * 10_000
            ax.scatter(x, i, color=_ADVERSE if row.is_worst else _COBALT, marker="D" if row.is_worst else "o", zorder=3)
            display = f"{value:.3%}" if is_yield else f"{x:.1f}"
            ax.annotate(display, (x, i), xytext=(8, 0), textcoords="offset points", va="center", color=color)
        ax.set_yticks(range(len(rows)), labels, fontsize="small")
        ax.set_ylim(len(rows) - 0.5, -0.5)
        ax.margins(x=0.22)
        return ax


class BondBreakevenLadderPlots(_ObjectPlots):
    """Charts of a ``BondBreakevenLadder``, reached as ``ladder.plot``.

    ``ladder.plot()`` shows the yield or spread move that offsets carry at each
    horizon.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, bond_breakeven_ladder
    >>> bond = Bond.example()
    >>> day = "2025-03-17"
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> config = {"target": "z_spread", "mode": "linear"}
    >>> ladder = bond_breakeven_ladder(bond, market, day, ["1M", "3M", "6M"], config)
    >>> ax = ladder.plot(ax=Figure().subplots())
    >>> ax.get_ylabel()
    'Breakeven move (bp)'
    """

    __slots__ = ()
    _obj: BondBreakevenLadder

    def __call__(self, *, measure: str = "breakeven_bp", ax: Axes | None = None) -> Axes:
        """Plot the yield or spread move that offsets carry across holding periods.

        Horizons are placed at unadjusted calendar dates from the valuation date.

        Parameters
        ----------
        measure : str
            "breakeven_bp" (default) for the signed move in basis points or
            "carry" for carry and roll-down in the bond's currency.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Native observations ordered by calendar horizon. The legend identifies
            the target and solve convention for breakeven comparisons.

        Raises:
        ------
        ValueError
            If the measure is unsupported or the ladder is empty.
        ImportError
            If Matplotlib is unavailable.
        """
        ladder = self._obj
        if measure not in {"breakeven_bp", "carry"}:
            raise ValueError("Choose breakeven_bp or carry.")
        rows = ladder.rows
        if not rows:
            raise ValueError("Supply at least one breakeven horizon.")
        dates = [r.horizon.add_to_date(ladder.as_of, business_day_convention="unadjusted") for r in rows]
        carry = measure == "carry"
        values = [r.carry if carry else r.breakeven_bp for r in rows]
        points = sorted(zip(dates, values, strict=True))
        ax = _axes(
            ax,
            title=f"{ladder.instrument_id} · {ladder.as_of}",
            xlabel="Horizon date",
            ylabel=f"Carry and roll-down ({ladder.currency})" if carry else "Breakeven move (bp)",
        )
        target = {"z_spread": "Z-spread", "ytm": "YTM", "oas": "OAS"}[ladder.config["target"]]
        label = None if carry else f"{target} · {ladder.config['mode']}"
        ax.plot([d for d, _ in points], [value for _, value in points], marker="o", markersize=4, label=label)
        _date_ticks(ax)
        _legend(ax)
        return ax


class ConvertibleSpotLadderPlots(_ObjectPlots):
    """Charts of a ``ConvertibleSpotLadder``, reached as ``ladder.plot``.

    ``ladder.plot()`` compares price, conversion value and bond floor across stock
    prices.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import ConvertibleBond, convertible_spot_ladder
    >>> day = "2025-03-17"
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-IG", day, 0.04, "act_365f"))
    >>> market = market.insert(HazardCurve.flat("USD-CREDIT-BBB", day, 0.025, 0.0, "act_365f"))
    >>> market = market.insert_price("TECH", 100.0, "USD").insert_price("TECH-VOL", 0.3)
    >>> ladder = convertible_spot_ladder(ConvertibleBond.example(), market, day, [80.0, 100.0, 120.0])
    >>> ax = ladder.plot(ax=Figure().subplots())
    >>> ax.get_ylabel()
    'Position value (USD)'
    """

    __slots__ = ()
    _obj: ConvertibleSpotLadder

    def __call__(self, *, measure: str = "price", ax: Axes | None = None) -> Axes:
        """Compare a convertible's price, conversion value and bond floor across stock prices.

        A vertical rule marks the market spot when it is inside the grid.

        Parameters
        ----------
        measure : str
            "price" (default) for all three position values, "hedge_ratio" for
            delta relative to the conversion ratio, or "conversion_premium" for
            the premium over immediate conversion value.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Position values in native currency or decimal ratios formatted as
            percentages. Missing ratios leave gaps between observations.

        Raises:
        ------
        ValueError
            If the measure is unsupported, the grid is empty or the selected
            ratio is unavailable throughout.
        ImportError
            If Matplotlib is unavailable.
        """
        ladder = self._obj
        labels = {
            "price": f"Position value ({ladder.currency})",
            "hedge_ratio": "Hedge ratio",
            "conversion_premium": "Conversion premium",
        }
        if measure not in labels:
            raise ValueError(f"Choose a measure from {list(labels)}.")
        rows = sorted(ladder.rows, key=lambda row: row.spot)
        if not rows:
            raise ValueError("Supply at least one convertible observation.")
        spots = [row.spot for row in rows]
        ratios = []
        if measure != "price":
            ratios = [row.hedge_ratio if measure == "hedge_ratio" else row.conversion_premium for row in rows]
            if all(value is None for value in ratios):
                raise ValueError(f"No observations provide {measure}.")
        ax = _axes(ax, title=f"{ladder.instrument_id} · {ladder.as_of}", xlabel="Share price", ylabel=labels[measure])
        if measure == "price":
            ax.plot(spots, [row.price for row in rows], marker="o", markersize=3, label="Convertible")
            ax.plot(spots, [row.conversion_value for row in rows], linestyle="--", label="Conversion value")
            ax.plot(spots, [row.bond_floor for row in rows], linestyle="-.", label="Bond floor")
        else:
            ax.plot(spots, [float("nan") if value is None else value for value in ratios], marker="o", markersize=3)
            _percent(ax)
        if spots[0] <= ladder.market_spot <= spots[-1]:
            ax.axvline(ladder.market_spot, color=_MUTED, linestyle=":", label="Market spot")
        _legend(ax)
        return ax


class PriceYieldPlots(_ObjectPlots):
    """Trace clean price against the quoted yield for a bond or loan.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import Bond, compute_quotes
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> grid = [compute_quotes(bond, market, day, {"ytm": y}) for y in (0.03, 0.05)]
    >>> ax = reporting.PriceYield(grid).plot(ax=Figure().subplots())
    >>> ax.get_xlabel()
    'Yield to maturity'
    """

    __slots__ = ()
    _obj: PriceYield

    def __call__(self, *, measure: str = "ytm", label: str | None = None, ax: Axes | None = None) -> Axes:
        """Trace clean price against the quoted yield for a bond or loan.

        Parameters
        ----------
        measure : str
            "ytm" (default) or "ytw". Loan valuations can also supply "ytc",
            "yt2y", "yt3y" or "yt4y". Each yield retains its quote convention.
        label : str or None
            Legend name. Defaults to the instrument ID for valuations and no
            label for bond quote sets.
        ax : Axes or None
            Destination for one curve. Omit to create a new figure.

        Returns:
        -------
        Axes
            Clean prices in percent points at increasing decimal yields, labeled
            as percentages. Markers show the supplied observations.

        Raises:
        ------
        ValueError
            If the grid is empty, values are nonfinite, yields repeat, the
            measure is unsupported or unavailable on a quote, or valuations
            mix instruments, dates, currencies or incompatible units.
        KeyError
            If a valuation lacks the requested yield.
        TypeError
            If a supplied price level is nonnumeric.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant import reporting
        >>> from finstack_quant.valuations.instruments import Bond, compute_quotes
        >>> bond = Bond.example()
        >>> day = bond.issue_date
        >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
        >>> grid = [compute_quotes(bond, market, day, {"ytm": y}) for y in (0.03, 0.05)]
        >>> ax = reporting.PriceYield(grid).plot(ax=Figure().subplots())
        >>> ax.get_xlabel()
        'Yield to maturity'
        """
        quotes = self._obj.quotes
        if measure not in _YIELDS:
            raise ValueError(f"Choose a yield from {list(_YIELDS)}.")
        return _quote_curve(quotes, measure, label, ax)


class PriceSpreadPlots(_ObjectPlots):
    """Trace a bond's or loan's clean price against spread in basis points.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import Bond, compute_quotes
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> grid = [compute_quotes(bond, market, day, {"clean_price_pct": p}) for p in (97.0, 103.0)]
    >>> ax = reporting.PriceSpread(grid).plot(ax=Figure().subplots())
    >>> ax.get_xlabel()
    'Z-spread (bp)'
    """

    __slots__ = ()
    _obj: PriceSpread

    def __call__(self, *, spread: str = "z_spread", label: str | None = None, ax: Axes | None = None) -> Axes:
        """Trace a bond's or loan's clean price against spread in basis points.

        Parameters
        ----------
        spread : str
            "z_spread" (default), "discount_margin" for floating debt, "oas",
            "i_spread" or "asw_market". Valuations can also supply "g_spread",
            and loan valuations "dm3y" or "dm4y".
            Only select measures available for the instrument.
        label : str or None
            Legend name. Defaults to the instrument ID for valuations and no
            label for bond quote sets.
        ax : Axes or None
            Destination for one curve. Omit to create a new figure.

        Returns:
        -------
        Axes
            Clean prices in percent points at increasing spreads. Decimal
            spreads are converted to signed basis points for display.

        Raises:
        ------
        ValueError
            If the grid is empty, values are nonfinite, spreads repeat, the
            spread is unsupported or unavailable on a quote, or valuations
            mix instruments, dates, currencies or incompatible units.
        KeyError
            If a valuation lacks the requested spread.
        TypeError
            If a supplied price level is nonnumeric.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant import reporting
        >>> from finstack_quant.valuations.instruments import Bond, compute_quotes
        >>> bond = Bond.example()
        >>> day = bond.issue_date
        >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
        >>> grid = [compute_quotes(bond, market, day, {"clean_price_pct": p}) for p in (97.0, 103.0)]
        >>> ax = reporting.PriceSpread(grid).plot(ax=Figure().subplots())
        >>> ax.get_xlabel()
        'Z-spread (bp)'
        """
        quotes = self._obj.quotes
        if spread not in _SPREADS:
            raise ValueError(f"Choose a spread from {list(_SPREADS)}.")
        return _quote_curve(quotes, spread, label, ax)


class PikTogglePlots(_ObjectPlots):
    """Compare how often a toggle bond pays in kind with how often its issuer defaults across a sweep.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel, ToggleExerciseModel
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import Bond, MertonMcConfig, PikMode, PikSchedule
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .id("T")
    ...     .notional(Money(100, "USD"))
    ...     .issue_date("2025-01-15")
    ...     .maturity("2027-01-15")
    ...     .discount_curve_id("USD-OIS")
    ...     .instrument_pricing_overrides({
    ...         "model_config": {"mc_paths": 64, "mc_antithetic": True, "mc_seed_scenario": "base"}
    ...     })
    ...     .build()
    ... )
    >>> runs = {
    ...     assets: bond.price_merton_mc(
    ...         MertonMcConfig(
    ...             MertonModel(
    ...                 assets, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
    ...             ),
    ...             0.4,
    ...             4,
    ...         )
    ...         .pik_schedule(PikSchedule.uniform(PikMode.toggle(0.08, 0.10)))
    ...         .toggle_model(ToggleExerciseModel.threshold("leverage", 0.8, "above")),
    ...         0.04,
    ...         "2025-01-15",
    ...     )
    ...     for assets in (90.0, 180.0)
    ... }
    >>> ax = reporting.PikToggle(runs).plot(currency="USD", ax=Figure().subplots())
    >>> [line.get_label() for line in ax.lines]
    ['Coupons paid in kind', 'Paths that default']
    """

    __slots__ = ()
    _obj: PikToggle

    def __call__(
        self, *, xlabel: str = "Firm asset value", currency: str | None = None, ax: Axes | None = None
    ) -> Axes:
        """Compare how often a toggle bond pays in kind with how often its issuer defaults across a sweep.

        Parameters
        ----------
        xlabel : str
            Name of the swept input for the horizontal axis. Defaults to
            ``"Firm asset value"``.
        currency : str or None
            Currency code when the swept input is an amount, such as ``"USD"``.
            The axis then reads with thousands separators, in millions or
            billions from one million. Omit for a unitless input.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Two decimal shares on a percentage scale. The PIK share counts coupon
            decisions; it is not a default probability.

        Raises:
        ------
        ValueError
            If ``runs`` is empty.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel, ToggleExerciseModel
        >>> from finstack_quant import reporting
        >>> from finstack_quant.valuations.instruments import Bond, MertonMcConfig, PikMode, PikSchedule
        >>> bond = (
        ...     Bond
        ...     .example()
        ...     .to_builder()
        ...     .id("T")
        ...     .notional(Money(100, "USD"))
        ...     .issue_date("2025-01-15")
        ...     .maturity("2027-01-15")
        ...     .discount_curve_id("USD-OIS")
        ...     .build()
        ... )
        >>> runs = {
        ...     assets: bond.price_merton_mc(
        ...         MertonMcConfig(
        ...             MertonModel(
        ...                 assets,
        ...                 0.25,
        ...                 80.0,
        ...                 0.04,
        ...                 0.0,
        ...                 MertonBarrierType.terminal(),
        ...                 AssetDynamics.geometric_brownian(),
        ...             ),
        ...             0.4,
        ...         )
        ...         .steps_per_year(4)
        ...         .pik_schedule(PikSchedule.uniform(PikMode.toggle(0.08, 0.10)))
        ...         .toggle_model(ToggleExerciseModel.threshold("leverage", 0.8, "above")),
        ...         0.04,
        ...         "2025-01-15",
        ...     )
        ...     for assets in (90.0, 180.0)
        ... }
        >>> ax = reporting.PikToggle(runs).plot(currency="USD", ax=Figure().subplots())
        >>> [line.get_label() for line in ax.lines]
        ['Coupons paid in kind', 'Paths that default']
        """
        runs = self._obj.results
        if not runs:
            raise ValueError("Supply at least one toggle run.")
        keys = sorted(runs)
        factor, suffix = _scale(keys) if currency else (1.0, "")
        label = f"{xlabel} ({currency}{suffix})" if currency else xlabel
        ax = _axes(ax, title="PIK toggle exercise and default", xlabel=label, ylabel="Share")
        if currency:
            _money_axis(ax, factor, axis="x")
        ax.plot(keys, [runs[k].average_pik_fraction for k in keys], marker="o", label="Coupons paid in kind")
        ax.plot(
            keys,
            [runs[k].path_statistics.default_rate for k in keys],
            marker="o",
            color=_ADVERSE,
            label="Paths that default",
        )
        _percent(ax)
        _legend(ax)
        return ax
