"""Discounted cash flow diagnostics from a single valuation cut.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.statements_analytics import CorporateValuationResult
>>> result = CorporateValuationResult.from_json(
...     '{"enterprise_value":{"amount":"100","currency":"USD"},"equity_value":{"amount":"90","currency":"USD"},'
...     '"net_debt":{"amount":"10","currency":"USD"},"other_equity_claims":{"amount":"0","currency":"USD"},'
...     '"valuation_discount":{"amount":"0","currency":"USD"},"terminal_value_pv":{"amount":"60","currency":"USD"}}'
... )
>>> ax = Figure().subplots()
>>> result.plot(ax=ax) is ax
True
"""

from __future__ import annotations

from math import nan
from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._style import _ADVERSE, _INK, _SECONDARY, _axes, _heatmap, _legend, _money_axis, _period_ticks, _unit, _waterfall

if TYPE_CHECKING:
    from collections.abc import Mapping

    from matplotlib.axes import Axes

    from finstack_quant.statements_analytics import (
        CorporateValuationResult,
        DcfDistributionResult,
        DcfSensitivityGridResult,
    )


class CorporateValuationResultPlots(_ObjectPlots):
    """Charts of a ``CorporateValuationResult``, reached as ``result.plot``.

    ``result.plot()`` bridges enterprise value to equity value, and
    ``result.plot.cashflows()`` compares each free cash flow with its present value.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements_analytics import CorporateValuationResult
    >>> result = CorporateValuationResult.from_json(
    ...     '{"enterprise_value":{"amount":"100","currency":"USD"},"equity_value":{"amount":"90","currency":"USD"},'
    ...     '"net_debt":{"amount":"10","currency":"USD"},"other_equity_claims":{"amount":"0","currency":"USD"},'
    ...     '"valuation_discount":{"amount":"0","currency":"USD"},"terminal_value_pv":{"amount":"60","currency":"USD"}}'
    ... )
    >>> float(result.plot(ax=Figure().subplots()).patches[-1].get_height())
    90.0
    """

    __slots__ = ()
    _obj: CorporateValuationResult

    def __call__(self, *, unit: str | None = None, ax: Axes | None = None) -> Axes:
        """Bridge enterprise value to the model's common equity value.

        Net debt, other claims and discounts are deductions, so net cash raises the
        displayed equity value. Zero claims and discounts are omitted. The final bar uses
        the reported equity value.

        Parameters
        ----------
        unit : str or None
            Unit of the amounts as the label should show it, such as "USD m"
            for a model entered in millions. Replaces the currency and keeps the
            values unscaled. Omit to scale amounts from one million automatically.
        ax : Axes or None
            Destination axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Waterfall of monetary amounts in the DCF reporting currency. Large
            amounts read in millions or billions, as the axis label states.

        Raises:
        ------
        ValueError
            If any deduction or the equity value uses a different currency.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        valuation = self._obj
        ev, debt, equity = valuation.enterprise_value, valuation.net_debt, valuation.equity_value
        claims, discount = valuation.other_equity_claims, valuation.valuation_discount
        if any(money.currency != ev.currency for money in (debt, equity, claims, discount)):
            raise ValueError("All equity bridge amounts must share a currency.")
        labels, values = ["Enterprise value", "Net debt"], [ev.amount, -debt.amount]
        for label, step in (("Other claims", claims), ("Valuation discount", discount)):
            if step.amount:
                labels.append(label)
                values.append(-step.amount)
        factor, shown = _unit([*values, equity.amount], ev.currency, unit)
        ax = _axes(ax, title="Enterprise to equity value", xlabel="", ylabel=f"Value ({shown})")
        _money_axis(ax, factor)
        return _waterfall(ax, labels, values, ("Equity value", equity.amount), opening=True)

    def cashflows(self, *, unit: str | None = None, ax: Axes | None = None) -> Axes:
        """Compare each explicit unlevered cash flow with its discounted value.

        The engine supplies both amounts, including any timing convention. Terminal value
        is excluded.

        Parameters
        ----------
        unit : str or None
            Unit of the amounts as the label should show it, such as "USD m"
            for a model entered in millions. Replaces the currency and keeps the
            values unscaled. Omit to scale amounts from one million automatically.
        ax : Axes or None
            Destination axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Projected cash flows as bars and present values as diamonds, both in
            the valuation currency, ordered by forecast period. Large amounts
            read in millions or billions, as the axis label states.

        Raises:
        ------
        ValueError
            If the result contains no explicit discounted periods.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.statements_analytics import CorporateValuationResult
        >>> result = CorporateValuationResult.from_json(
        ...     '{"enterprise_value":{"amount":"100","currency":"USD"},"equity_value":{"amount":"90","currency":"USD"},'
        ...     '"net_debt":{"amount":"10","currency":"USD"},"other_equity_claims":{"amount":"0","currency":"USD"},'
        ...     '"valuation_discount":{"amount":"0","currency":"USD"},"terminal_value_pv":{"amount":"60","currency":"USD"},'
        ...     '"periods":[{"period_id":"2026","date":"2026-12-31","free_cash_flow":50,"discount_years":1,'
        ...     '"discount_factor":0.8,"present_value":40}]}'
        ... )
        >>> len(result.plot.cashflows(ax=Figure().subplots()).patches)
        1
        """
        valuation = self._obj
        rows = valuation.periods
        if not rows:
            raise ValueError("The DCF contains no explicit forecast periods.")
        amounts = [r[key] for r in rows for key in ("free_cash_flow", "present_value")]
        factor, shown = _unit(amounts, valuation.enterprise_value.currency, unit)
        ax = _axes(ax, title="Unlevered free cash flow", xlabel="Forecast period", ylabel=f"Amount ({shown})")
        _money_axis(ax, factor)
        x = range(len(rows))
        ax.bar(x, [r["free_cash_flow"] for r in rows], label="Undiscounted", alpha=0.75)
        ax.scatter(x, [r["present_value"] for r in rows], label="Present value", marker="D", zorder=3, color=_INK)
        _period_ticks(ax, [row["period_id"] for row in rows])
        ax.margins(y=0.2)
        _legend(ax)
        return ax


def _exact(value: float) -> str:
    """Write a level with the fewest decimals (up to six) that show it in full, so 10.76875 never reads 10.7688."""
    decimals = next((d for d in range(7) if abs(round(value, d) - value) <= 1e-9 * max(1.0, abs(value))), 6)
    return f"{value:.{decimals}f}"


class DcfSensitivityGridResultPlots(_ObjectPlots):
    """Charts of a ``DcfSensitivityGridResult``, reached as ``grid.plot``.

    ``grid.plot(terminal=...)`` maps enterprise value across WACC and the terminal
    assumption.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements_analytics import DcfSensitivityGridResult
    >>> grid = DcfSensitivityGridResult.from_json(
    ...     '{"baseline_enterprise_value":{"amount":"100","currency":"USD"},'
    ...     '"axes":{"wacc_values":[0.1],"terminal_values":[0.02]},'
    ...     '"cells":[[{"status":"priced","level":0.02,"enterprise_value":{"amount":"100","currency":"USD"},'
    ...     '"change":{"amount":"0","currency":"USD"}}]]}'
    ... )
    >>> grid.plot(terminal="growth", ax=Figure().subplots()).get_xlabel()
    'Stable growth'
    """

    __slots__ = ()
    _obj: DcfSensitivityGridResult

    def __call__(
        self, *, terminal: Literal["growth", "multiple"], unit: str | None = None, ax: Axes | None = None
    ) -> Axes:
        """Map enterprise value across WACC and terminal assumptions.

        Rows and columns retain the requested order. Unpriced cells are masked.

        Parameters
        ----------
        terminal : str
            Select "growth" for stable growth rates supplied as decimals or
            "multiple" for exit multiples in turns. The result carries the
            levels without the terminal assumption type.
        unit : str or None
            Unit of the amounts as the label should show it, such as "USD m"
            for a model entered in millions. Replaces the currency and keeps the
            values unscaled. Omit to scale amounts from one million automatically.
        ax : Axes or None
            Destination axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Heatmap in reporting currency with annual WACC in percent. Axis
            labels show each level in full, up to six decimals. Small
            matrices display values in the cells, in millions or billions when
            large, as the title states. Use grid.cells for the reason
            a given cell could not be priced.

        Raises:
        ------
        ValueError
            For an unknown terminal convention, a grid with no priced cells,
            misaligned axes or a currency that differs from the baseline.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        grid = self._obj
        if terminal not in ("growth", "multiple"):
            raise ValueError("Select growth or multiple for the terminal assumption.")
        axes = grid.axes
        currency = grid.baseline_enterprise_value.currency
        cells = [[endpoint.enterprise_value for endpoint in row] for row in grid.cells]
        priced = [v for row in cells for v in row if v is not None]
        if not priced:
            raise ValueError("The DCF grid contains no priced cells.")
        if any(v.currency != currency for v in priced):
            raise ValueError("DCF grid currency differs from the baseline.")
        rows = [f"{_exact(v * 100)}%" for v in axes.wacc_values]
        columns = [f"{_exact(v * 100)}%" if terminal == "growth" else f"{_exact(v)}x" for v in axes.terminal_values]
        if len(rows) != len(cells) or any(len(row) != len(columns) for row in cells):
            raise ValueError("DCF grid cells must align with both axes.")
        values = [[v.amount if v is not None else nan for v in row] for row in cells]
        factor, shown = _unit([v.amount for v in priced], currency, unit)
        ax = _axes(
            ax,
            title=f"Enterprise value ({shown})",
            xlabel="Stable growth" if terminal == "growth" else "Exit multiple",
            ylabel="WACC",
        )
        return _heatmap(ax, values, columns, rows, limit=None, fmt=",.1f" if factor > 1 else ",.0f", factor=factor)


class DcfDistributionResultPlots(_ObjectPlots):
    """Charts of a ``DcfDistributionResult``, reached as ``result.plot``.

    ``result.plot()`` counts simulated paths by company value.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements_analytics import DcfDistributionResult
    >>> p = dict(model_id="m", model_content_hash="0" * 64, observation_cutoff="full_snapshot", run_id="r")
    >>> paths = [
    ...     dict(
    ...         path_id=i,
    ...         enterprise_value=dict(amount=ev, currency="USD"),
    ...         equity_value=dict(amount=eq, currency="USD"),
    ...     )
    ...     for i, (ev, eq) in enumerate([("100", "90"), ("130", "120")])
    ... ]
    >>> sample = DcfDistributionResult.from_json(json.dumps(dict(provenance=p, paths=paths, quantiles=[])))
    >>> len(sample.plot(bins=2, ax=Figure().subplots()).patches)
    2
    """

    __slots__ = ()
    _obj: DcfDistributionResult

    def __call__(
        self,
        *,
        metric: Literal["enterprise_value", "equity_value"] = "enterprise_value",
        bins: int = 30,
        unit: str | None = None,
        references: Mapping[str, float] | None = None,
        ax: Axes | None = None,
    ) -> Axes:
        """Inspect the distribution of company values across repriced forecast paths.

        The paths are coherent forecasts in one currency, with the quantiles requested
        from the engine.

        Parameters
        ----------
        metric : str
            "enterprise_value" by default, or "equity_value" after the bridge.
        bins : int
            Number of equal-width histogram bins. Defaults to 30 and must be positive.
        unit : str or None
            Unit of the amounts as the label should show it, such as "USD m"
            for a model entered in millions. Replaces the currency and keeps the
            values unscaled. Omit to scale amounts from one million automatically.
        references : mapping of str to float or None
            Labelled values to mark with a dashed vertical line, in the same
            currency units as the paths, such as ``{"Base case": 210.36e6}``
            for the deterministic valuation. Omit for none.
        ax : Axes or None
            Destination axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Path counts with a vertical marker for each supplied valuation
            quantile. No markers are added if the result contains no quantiles.
            Large values read in millions or billions, as the axis label states;
            the data stay in currency units, so overlays use the original amounts.

        Raises:
        ------
        ValueError
            For an unsupported metric, invalid bin count, empty sample or mixed currencies.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        result = self._obj
        if metric not in ("enterprise_value", "equity_value"):
            raise ValueError("Choose enterprise_value or equity_value.")
        if type(bins) is not int or bins < 1:
            raise ValueError("bins must be a positive integer.")
        paths, quantiles = result.paths, result.quantiles
        if not paths:
            raise ValueError("No DCF paths to plot.")
        currency = paths[0][metric]["currency"]
        if any(row[metric]["currency"] != currency for rows in (paths, quantiles) for row in rows):
            raise ValueError("All DCF paths and quantiles must share one currency.")
        name = "Enterprise value" if metric == "enterprise_value" else "Equity value"
        amounts = [float(row[metric]["amount"]) for row in paths]
        factor, shown = _unit(amounts, currency, unit)
        ax = _axes(ax, title="Simulated DCF values", xlabel=f"{name} ({shown})", ylabel="Paths")
        _money_axis(ax, factor, axis="x")
        ax.hist(amounts, bins=bins, rwidth=0.96, color=_SECONDARY, alpha=0.45)
        for row in quantiles:
            probability = row["probability"]
            value = float(row[metric]["amount"])
            style = ":" if probability < 0.5 else "-" if probability == 0.5 else "--"
            ax.axvline(value, color=_INK, ls=style, label=f"P{probability * 100:g}")
        for label, level in (references or {}).items():
            ax.axvline(level, color=_ADVERSE, ls="--", linewidth=1.4, label=label)
        _legend(ax)
        return ax
