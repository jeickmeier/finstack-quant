"""Rate and FX settlement diagnostics, inflation indexation and swaption cube slices.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import SabrParameterData, VolCube
>>> from finstack_quant.models.volatility import materialize_cube_expiry_slice
>>> cube = VolCube("Swaptions", [1.0], [5.0], [SabrParameterData(0.03, 0.5, 0.4, -0.2)], [0.03])
>>> grid = materialize_cube_expiry_slice(cube, 1.0, [0.02, 0.03, 0.04], "normal")
>>> ax = Figure().subplots()
>>> grid.plot(ax=ax) is ax
True
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._style import _INK, _MUTED, _axes, _closing_dates, _heatmap, _legend, _money_axis, _percent, _scale, _waterfall

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.core.market_data import VolCube, VolCubeExpirySlice
    from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope


def leg_pv(cashflows: InstrumentCashflowEnvelope, *, kind: str | None = None, ax: Axes | None = None) -> Axes:
    """Compare signed payment PVs across currencies and cashflow kinds.

    Parameters
    ----------
    cashflows : InstrumentCashflowEnvelope
        Output of instrument_cashflows. Use the engine's reporting-currency
        PV after FX and any scenario shock. Rows excluded by the pricer
        and model recovery contributions are omitted.
    kind : str or None
        A single native flow kind such as "floating" to isolate coupons
        from principal exchanges. Omit to show all priced flows.
    ax : Axes or None
        Existing panel to populate. Omit for a new figure.

    Returns:
    -------
    Axes
        Stems by payment date in reporting currency. Labels identify the
        original currency and kind. Identical labels share a color, with
        individual payments preserved even on the same date.

    Raises:
    ------
    ValueError
        If no priced payments match the selection.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, FxMatrix, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import FxSwap, instrument_cashflows
    >>> day, fx = "2024-01-01", FxMatrix(None)
    >>> fx.set_quotes([("EUR", "USD", 1.10)])
    >>> market = MarketContext().insert_fx(fx)
    >>> for curve, rate in [("USD-OIS", 0.04), ("EUR-OIS", 0.03)]:
    ...     _ = market.insert(DiscountCurve.flat(curve, day, rate, "act_365f"))
    >>> flows = instrument_cashflows(FxSwap.example(), market, day, "discounting")
    >>> plots.leg_pv(flows, ax=Figure().subplots()).get_ylabel()
    'Payment PV (USD m)'
    """
    import numpy as np

    groups: dict[tuple[str, str], list[tuple[str, float]]] = {}
    for row in cashflows.flows:
        if row["native_pv"] is not None and (kind is None or row["kind"] == kind):
            groups.setdefault((row["currency"], row["kind"]), []).append((row["date"], row["pv"]))
    if not groups:
        raise ValueError("No priced payments match the selected cashflow kind.")
    factor, suffix = _scale(v for rows in groups.values() for _, v in rows)
    ax = _axes(
        ax,
        title=f"Leg PVs · {cashflows.instrument_id}",
        xlabel="Payment date",
        ylabel=f"Payment PV ({cashflows.currency}{suffix})",
    )
    _money_axis(ax, factor)
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    for (currency, flow_kind), rows in groups.items():
        dates = np.asarray([d for d, _ in rows], dtype="datetime64[D]")
        amounts = [v for _, v in rows]
        (points,) = ax.plot(dates, amounts, "o", markersize=4, label=f"{currency} · {flow_kind.replace('_', ' ')}")
        ax.vlines(dates, 0, amounts, color=points.get_color(), alpha=0.75)
    _closing_dates(ax, np.unique(np.asarray([d for rows in groups.values() for d, _ in rows], dtype="datetime64[D]")))
    _legend(ax)
    return ax


def cashflow_pv_bridge(cashflows: InstrumentCashflowEnvelope, *, ax: Axes | None = None) -> Axes:
    """Reconcile signed reporting-currency payment and recovery PVs to the engine total.

    Parameters
    ----------
    cashflows : InstrumentCashflowEnvelope
        Result of instrument_cashflows. Each payment PV already reflects its
        native discount curve, FX conversion and any scenario shock. Model
        recoveries enter on their interval end dates. Excluded rows are omitted.
    ax : Axes or None
        Existing panel to populate. Omit for a new figure.

    Returns:
    -------
    Axes
        Chronological waterfall. The labels show native currency and flow
        kind, while bar heights use reporting units. Long schedules thin tick
        labels only. The final bar is total_pv supplied by the engine.

    Raises:
    ------
    ValueError
        If the envelope flags a reconciliation failure or contains no priced rows.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Bond, instrument_cashflows
    >>> bond = Bond.example()
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f"))
    >>> flows = instrument_cashflows(bond, market, bond.issue_date, "discounting")
    >>> ax = plots.cashflow_pv_bridge(flows, ax=Figure().subplots())
    >>> float(ax.patches[-1].get_height()) == flows.total_pv
    True
    """
    if not cashflows.reconciles_with_base_value:
        raise ValueError("The envelope does not reconcile to the base value.")
    rows = [(r["date"], r["currency"], r["kind"], r["pv"]) for r in cashflows.flows if r["native_pv"] is not None]
    rows.extend((r["date"], r["native_pv"]["currency"], "recovery", r["pv"]) for r in cashflows.recovery)
    if not rows:
        raise ValueError("No priced payments or recoveries.")
    rows.sort(key=lambda r: r[0])
    labels = [f"{d}\n{code} {kind.replace('_', ' ')}" for d, code, kind, _ in rows]
    amounts = [v for _, _, _, v in rows]
    factor, suffix = _scale([*amounts, cashflows.total_pv])
    ax = _axes(
        ax,
        title=f"PV reconciliation · {cashflows.instrument_id}",
        xlabel="",
        ylabel=f"Present value ({cashflows.currency}{suffix})",
    )
    _money_axis(ax, factor)
    _waterfall(ax, labels, amounts, ("Total PV", cashflows.total_pv))
    if len(labels) > 6:
        selected = list(range(0, len(labels), (len(labels) + 5) // 6))
        ax.set_xticks([*selected, len(labels)], [*(labels[i] for i in selected), "Total PV"], rotation=40, ha="right")
    ax.text(
        0.5,
        0.97,
        f"Total {cashflows.currency} {cashflows.total_pv:,.2f}",
        transform=ax.transAxes,
        color=_INK,
        ha="center",
        va="top",
        fontsize=9,
    )
    ax.margins(y=0.16)
    return ax


def inflation_index_ratio(cashflows: InstrumentCashflowEnvelope, *, ax: Axes | None = None) -> Axes:
    """Inspect the index multipliers applied to inflation-linked payments.

    Parameters
    ----------
    cashflows : InstrumentCashflowEnvelope
        Priced indexed bond cashflows. Each marked row supplies its own
        inflation_index_ratio based on the contract's lag and interpolation.
        Rows with no ratio are omitted.
    ax : Axes or None
        Existing panel to populate. Omit for a new figure.

    Returns:
    -------
    Axes
        Dimensionless index ratios by payment date, with a reference at one.
        Simultaneous coupon and principal payments retain their own observations.

    Raises:
    ------
    ValueError
        If no cashflow carries a ratio.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import (
    ...     DiscountCurve,
    ...     InflationCurve,
    ...     InflationExpectedRelease,
    ...     InflationIndex,
    ...     InflationObservation,
    ...     MarketContext,
    ... )
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import InflationLinkedBond, instrument_cashflows
    >>> day = "2023-09-29"
    >>> bond = InflationLinkedBond.example().to_builder().deflation_protection("none").build()
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", day, 0.04, "act_365f"))
    >>> curve = InflationCurve(
    ...     "US-CPI", day, [(0, 100), (12, 130)], day_count="act_365f", interp="linear", extrapolation="extend"
    ... )
    >>> index = InflationIndex("US-CPI", [InflationObservation("2023-08-01", 99.8, "2023-09-15")], "USD", day)
    >>> months = [date(y, m, 1) for y in range(2023, 2035) for m in range(1, 13)]
    >>> releases = [
    ...     InflationExpectedRelease(d, date(d.year + (d.month == 12), d.month % 12 + 1, 15), day) for d in months
    ... ]
    >>> _ = market.insert(curve).insert_inflation_index(index.with_expected_releases(releases))
    >>> flows = instrument_cashflows(bond, market, day, "discounting")
    >>> plots.inflation_index_ratio(flows, ax=Figure().subplots()).get_ylabel()
    'Index ratio'
    """
    import numpy as np

    rows = [
        (r["date"], r["inflation_index_ratio"]) for r in cashflows.flows if r.get("inflation_index_ratio") is not None
    ]
    if not rows:
        raise ValueError("No cashflow carries an inflation index ratio.")
    dates = np.asarray([d for d, _ in rows], dtype="datetime64[D]")
    ax = _axes(ax, title="Inflation indexation", xlabel="Payment date", ylabel="Index ratio")
    ax.axhline(1, color=_MUTED, linestyle="--", linewidth=0.9)
    ax.plot(dates, [v for _, v in rows], ".-", label=cashflows.instrument_id)
    _closing_dates(ax, np.unique(dates))
    _legend(ax)
    return ax


class VolCubePlots(_ObjectPlots):
    """Charts of a ``VolCube``, reached as ``cube.plot``.

    ``cube.plot()`` maps forward swap rates, and ``cube.plot("rho")`` a SABR
    parameter.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import SabrParameterData, VolCube
    >>> node = SabrParameterData(0.03, 0.5, 0.4, -0.2)
    >>> cube = VolCube("USD", [1.0], [5.0], [node], [0.03])
    >>> cube.plot("rho", ax=Figure().subplots()).images[0].get_clim()
    (-1.0, 1.0)
    """

    __slots__ = ()
    _obj: VolCube

    def __call__(
        self, field: Literal["alpha", "beta", "rho", "nu", "shift", "forward"] = "forward", *, ax: Axes | None = None
    ) -> Axes:
        """Map a calibrated SABR parameter or forward swap rate across cube nodes.

        Both coordinates are year fractions.

        Parameters
        ----------
        field : str
            "forward" (default) and "shift" are decimal rates formatted as percentages.
            "alpha", "beta", "rho" and "nu" retain their fitted parameter units.
            Missing shifts are blank. No interpolation is performed.
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Heatmap of option expiries by underlying tenors. Correlation uses
            a fixed symmetric scale from -1 to 1.

        Raises:
        ------
        ValueError
            If field is not supported or every requested value is missing.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        cube = self._obj
        if field not in ("alpha", "beta", "rho", "nu", "shift", "forward"):
            raise ValueError("Choose alpha, beta, rho, nu, shift or forward.")
        import numpy as np

        grid = cube.to_pandas()[field].to_numpy(dtype=float, na_value=np.nan).reshape(cube.grid_shape)
        if not np.isfinite(grid).any():
            raise ValueError(f"No {field} values on this cube.")
        ax = _axes(ax, title=f"{cube.id} · SABR {field}", xlabel="Swap tenor (years)", ylabel="Option expiry (years)")
        return _heatmap(
            ax,
            grid.tolist(),
            [f"{t:g}" for t in cube.tenors],
            [f"{e:g}" for e in cube.expiries],
            limit=1.0 if field == "rho" else None,
            fmt=".2%" if field in ("shift", "forward") else ".3g",
        )


class VolCubeExpirySlicePlots(_ObjectPlots):
    """Charts of a ``VolCubeExpirySlice``, reached as ``grid.plot``.

    ``grid.plot()`` compares smiles across swap tenors.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import VolCubeExpirySlice
    >>> grid = VolCubeExpirySlice("USD", 1.0, [5.0], [0.02, 0.03], [0.007, 0.006], quote_type="normal")
    >>> grid.plot(ax=Figure().subplots()).lines[0].get_ydata().tolist()
    [70.0, 60.0]
    """

    __slots__ = ()
    _obj: VolCubeExpirySlice

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare swaption volatility smiles across swap tenors at a fixed expiry.

        The slice comes from ``materialize_cube_expiry_slice``. Strikes and shifts
        are decimal rates. Black and shifted Black volatilities are annual
        decimals. Normal volatilities are absolute annual rates.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            One line per tenor. Black vols use decimal coordinates and percent
            ticks. Normal vols use basis points. Shifted quotes identify each shift.

        Raises:
        ------
        ValueError
            If a supplied slice's grid dimensions do not agree with its axes.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        grid = self._obj
        import numpy as np

        normal = grid.quote_type == "normal"
        shifts = grid.displacements
        unit = "Normal volatility (bp)" if normal else "Shifted Black volatility" if shifts else "Black volatility"
        rows = np.asarray(grid.vols).reshape(grid.grid_shape)
        ax = _axes(ax, title="Swaption smiles", xlabel="Strike", ylabel=unit)
        from matplotlib.ticker import PercentFormatter

        ax.xaxis.set_major_formatter(PercentFormatter(xmax=1))
        for i, (tenor, values) in enumerate(zip(grid.tenors, rows, strict=True)):
            label = f"{grid.id} · {grid.expiry:g}y x {tenor:g}y"
            if shifts:
                label += f" · shift {shifts[i]:.2%}"
            ax.plot(grid.strikes, values * 10_000 if normal else values, marker=".", label=label)
        if not normal:
            _percent(ax)
        _legend(ax)
        return ax
