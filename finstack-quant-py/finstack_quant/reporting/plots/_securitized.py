"""Explore mortgage speeds, collateral credit performance and revolving facilities.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
>>> from finstack_quant.valuations.instruments import AssetBackedFacility
>>> facility = AssetBackedFacility.example()
>>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", facility.closing_date, 0.04, "act_365f"))
>>> projection = facility.project(market, facility.closing_date)
>>> left, right = Figure().subplots(1, 2)
>>> _ = projection.diagnostics.plot.pool_credit_flows(ax=left)
>>> _ = projection.plot(ax=right)
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._style import (
    _INK,
    _MUTED,
    _SECONDARY,
    _axes,
    _format_path,
    _integer_ticks,
    _legend,
    _money_axis,
    _percent,
    _scale,
)

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence

    from matplotlib.axes import Axes

    from finstack_quant.cashflows.builder import DefaultModelSpec
    from finstack_quant.models.capture import PathDataset
    from finstack_quant.valuations import ValuationResult
    from finstack_quant.valuations.instruments import (
        FacilityProjection,
    )


def prepayment_sensitivity(
    results: Mapping[float, ValuationResult],
    *,
    metric: Literal["wal", "duration_mod", "convexity", "pv"] = "wal",
    label: str | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Compare separately priced mortgage scenarios across annual prepayment assumptions.

    Parameters
    ----------
    results : mapping of float to ValuationResult
        Annual constant CPR as a decimal in [0, 1] mapped to the result priced
        at that speed. Use one instrument ID, currency and valuation date.
        The caller supplies the CPR coordinates and holds the other inputs fixed.
    metric : str
        "wal" (default) for weighted average life in years, "duration_mod" for
        agency MBS effective duration in years, "convexity" for reported effective
        convexity or "pv" for instrument value in the result currency.
    label : str or None
        Name of the scenario series. Defaults to the instrument ID.
    ax : Axes or None
        Existing panel. Omit for a new figure.

    Returns:
    -------
    Axes
        One point per priced CPR in ascending order, with no revaluation.

    Raises:
    ------
    ValueError
        If the selection is empty, speeds are outside [0, 1], the metric is
        unknown, or instruments, dates or currencies differ.
    KeyError
        If a scenario lacks the requested metric.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.cashflows.builder import PrepaymentModelSpec
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import AgencyMbsPassthrough, price_instrument
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2024-01-01", 0.04, "act_365f"))
    >>> results = {}
    >>> for cpr in [0.05, 0.10]:
    ...     pool = (
    ...         AgencyMbsPassthrough
    ...         .example()
    ...         .to_builder()
    ...         .prepayment_spec(PrepaymentModelSpec.constant_cpr(cpr))
    ...         .build()
    ...     )
    ...     results[cpr] = price_instrument(pool, market, "2024-01-01", metrics=["wal"])
    >>> ax = plots.prepayment_sensitivity(results, ax=Figure().subplots())
    >>> list(ax.lines[0].get_ydata()) == [result["wal"] for result in results.values()]
    True
    """
    if not results or any(isinstance(speed, bool) or not 0 <= speed <= 1 for speed in results):
        raise ValueError("Supply at least one priced scenario with annual CPR in [0, 1].")
    identities = {(v.instrument_id, v.as_of, v.currency) for v in results.values()}
    if len(identities) != 1:
        raise ValueError("Use one instrument, valuation date and currency per prepayment curve.")
    instrument, as_of, currency = identities.pop()
    labels = {
        "wal": "Weighted average life (years)",
        "duration_mod": "Effective duration (years)",
        "convexity": "Effective convexity",
        "pv": f"Present value ({currency})",
    }
    if metric not in labels:
        raise ValueError("Choose wal, duration_mod, convexity or pv.")
    speeds = sorted(results)
    values = [results[s].price if metric == "pv" else results[s][metric] for s in speeds]
    ax = _axes(ax, title=f"{labels[metric]} vs. CPR · {as_of}", xlabel="Annual CPR", ylabel=labels[metric])
    from matplotlib.ticker import PercentFormatter

    ax.plot(speeds, values, marker="o", label=label or instrument)
    ax.xaxis.set_major_formatter(PercentFormatter(xmax=1))
    _legend(ax)
    return ax


class DefaultModelSpecPlots(_ObjectPlots):
    """Charts of a ``DefaultModelSpec``, reached as ``model.plot``.

    ``model.plot(months)`` shows monthly default rates by seasoning, and
    ``model.plot(months, cumulative=True)`` cumulative defaults.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.cashflows.builder import DefaultModelSpec
    >>> model = DefaultModelSpec.timing(0.12, [1, 2, 3])
    >>> ax = model.plot(36, cumulative=True, ax=Figure().subplots())
    >>> assert abs(ax.lines[0].get_ydata()[-1] - 0.12) < 1e-12
    """

    __slots__ = ()
    _obj: DefaultModelSpec

    def __call__(
        self, months: int, *, cumulative: bool = False, label: str | None = None, ax: Axes | None = None
    ) -> Axes:
        """Compare default assumptions by seasoning month across collateral vintages.

        Monthly rates use the model's standalone survival convention, independent of
        any simulated pool paydown.

        Parameters
        ----------
        months : int
            Positive number of seasoning months to inspect, starting at month one.
        cumulative : bool
            False draws monthly default rates (MDR). True draws cumulative defaults
            as a share of original balance from month zero through months. Only
            cumulative-loss and default-timing curves supply those fractions.
        label : str or None
            Vintage or scenario name for the legend. Omit for a single unlabelled line.
        ax : Axes or None
            Existing panel. Omit for a new figure.

        Returns:
        -------
        Axes
            Native decimal fractions formatted as percentages, without clipping.

        Raises:
        ------
        ValueError
            If months is invalid, the engine rejects the curve or the requested
            cumulative default series is unavailable.
        ImportError
            If Matplotlib is unavailable.
        """
        model = self._obj
        if type(months) is not int or months < 1:
            raise ValueError("months must be a positive integer.")
        ages = range(0 if cumulative else 1, months + 1)
        values = []
        for month in ages:
            value = model.cumulative_default_fraction(month) if cumulative else model.mdr(month)
            if value is None:
                raise ValueError("Cumulative defaults require a cumulative-loss or timing curve.")
            values.append(value)
        title = "Cumulative defaults" if cumulative else "Monthly default rate"
        ylabel = "Share of original balance" if cumulative else "Monthly default rate"
        ax = _axes(ax, title=title, xlabel="Seasoning (months)", ylabel=ylabel)
        ax.plot(ages, values, marker="o" if len(values) == 1 else None, label=label)
        _integer_ticks(ax)
        _percent(ax)
        _legend(ax)
        return ax


class FacilityProjectionPlots(_ObjectPlots):
    """Charts of a ``FacilityProjection``, reached as ``projection.plot``.

    ``projection.plot()`` compares advances, collections and net lender cash.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import AssetBackedFacility
    >>> facility = AssetBackedFacility.example()
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", facility.closing_date, 0.04, "act_365f"))
    >>> data = facility.project(market, facility.closing_date)
    >>> ax = data.plot(ax=Figure().subplots())
    >>> list(ax.lines[-1].get_ydata()) == data.to_arrow().to_dict()["lender_total"]
    True
    """

    __slots__ = ()
    _obj: FacilityProjection

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare asset-backed facility advances, principal collections and net cash to the lender.

        Bars show principal received above zero and advances below zero. Dots show
        the signed lender total including interest and commitment fees. All amounts
        use facility currency on the reported payment dates.

        Parameters
        ----------
        ax : Axes or None
            Existing panel. Omit for a new figure.

        Returns:
        -------
        Axes
            Dated cashflows from the lender's perspective. Residual-class receipts
            are excluded.

        Raises:
        ------
        ValueError
            If the projection is empty, has inconsistent currencies or cannot be exported.
        ImportError
            If Matplotlib is unavailable.
        """
        projection = self._obj
        import numpy as np

        table = projection.to_arrow().to_dict()
        dates = np.asarray(table["date"], dtype="datetime64[D]")
        if not dates.size:
            raise ValueError("No facility payment dates.")
        width = 0.7 * min(np.diff(dates).astype(float), default=20.0)
        currency = projection.facility.final_balance.currency
        factor, suffix = _scale([*table["principal"], *table["draw"], *table["lender_total"]])
        ax = _axes(ax, title="Facility cashflows", xlabel="Payment date", ylabel=f"Lender cash ({currency}{suffix})")
        _money_axis(ax, factor)
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        ax.bar(dates, table["principal"], width=width, color=_SECONDARY, label="Principal")
        ax.bar(dates, [-v for v in table["draw"]], width=width, color=_MUTED, label="Advances")
        ax.plot(
            dates,
            table["lender_total"],
            "o",
            color=_INK,
            markersize=5,
            markeredgecolor="white",
            label="Net lender cash",
        )
        return _format_path(ax, percent=False)


def revolver_utilization(paths: PathDataset, *, path_ids: Sequence[int] = (0,), ax: Axes | None = None) -> Axes:
    """Inspect sampled revolving-credit utilization on the engine's economic dates.

    Parameters
    ----------
    paths : PathDataset
        Captured paths from stochastic RevolvingCredit pricing. Utilization
        is the retained decimal state on each observation date.
    path_ids : sequence of int
        Distinct nonnegative physical path IDs in drawing order, default (0,).
        For sampled or streamed captures, choose IDs present in this dataset.
    ax : Axes or None
        Existing panel. Omit for a new figure.

    Returns:
    -------
    Axes
        One percentage path per selected ID, labelled with its original ID.

    Raises:
    ------
    ValueError
        If the selection is empty, repeated or invalid, a path was not retained,
        or utilization states and calendar dates are unavailable or misaligned.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import RevolvingCredit, price_instrument
    >>> process = {"mean_reverting": {"theta": 0.6, "kappa": 1.0, "sigma": 0.25, "spread_sensitivity": 0.0}}
    >>> config = {"utilization_process": process, "mc_config": {"credit_spread_process": {"constant": 0.025}}}
    >>> facility = (
    ...     RevolvingCredit
    ...     .example()
    ...     .to_builder()
    ...     .rate(0.06)
    ...     .draw_repay_spec({"stochastic": config})
    ...     .instrument_pricing_overrides({"model_config": {"mc_paths": 4}})
    ...     .build()
    ... )
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", facility.issue_date, 0.04, "act_365f"))
    >>> extras = {"capture": {"paths": {"mode": "all"}}}
    >>> result = price_instrument(facility, market, facility.issue_date, extras=extras)
    >>> ax = plots.revolver_utilization(result.capture.paths, path_ids=[1, 0], ax=Figure().subplots())
    >>> ax.get_legend_handles_labels()[1]
    ['Path 1', 'Path 0']
    """
    import numpy as np

    names = [factor["name"] for factor in paths.factors]
    if "utilization" not in names:
        raise ValueError("Capture revolving credit paths with the utilization factor.")
    if not path_ids or any(type(i) is not int or i < 0 for i in path_ids) or len(set(path_ids)) != len(path_ids):
        raise ValueError("Select one or more distinct nonnegative path IDs.")
    column = names.index("utilization")
    series = []
    for path_id in path_ids:
        path = paths.path(path_id)
        if path is None:
            raise ValueError(f"Path {path_id} was not retained.")
        dates = path["dates"]
        values = path["states"][column :: len(names)]
        if not dates or None in dates or len(dates) != len(values):
            raise ValueError(f"Path {path_id} needs one dated utilization observation per step.")
        series.append((path_id, np.asarray(dates, dtype="datetime64[D]"), values))
    ax = _axes(ax, title="Revolver utilization", xlabel="Observation date", ylabel="Utilization")
    for path_id, days, observations in series:
        ax.plot(days, observations, ".-", label=f"Path {path_id}")
    return _format_path(ax)
