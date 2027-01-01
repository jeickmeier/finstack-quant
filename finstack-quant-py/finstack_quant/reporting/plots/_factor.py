"""Risk budgets, factor exposures, decomposition and full-repricing diagnostics.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.models.factor.risk import evaluate_risk_budget
>>> budget = evaluate_risk_budget(["A", "B"], [-8.0, -2.0], [0.5, 0.5], -10.0, 1.1)
>>> ax = Figure().subplots()
>>> budget.plot(ax=ax) is ax
True
"""

from __future__ import annotations

from math import isfinite, isnan
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import _ADVERSE, _COBALT, _INK, _MUTED, _amount, _axes, _heatmap, _legend, _money_axis, _scale

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.models.factor import SensitivityMatrix
    from finstack_quant.models.factor.risk import RiskBudgetResult, RiskDecomposition
    from finstack_quant.portfolio import FactorPnlProfile


class RiskBudgetResultPlots(_ObjectPlots):
    """Charts of a ``RiskBudgetResult``, reached as ``budget.plot``.

    ``budget.plot()`` compares each position's VaR use with its budget.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.factor.risk import evaluate_risk_budget
    >>> budget = evaluate_risk_budget(["A", "B"], [-8.0, -2.0], [0.5, 0.5], -10.0, 1.1)
    >>> ax = budget.plot(ax=Figure().subplots())
    >>> [float(bar.get_width()) for bar in ax.patches]
    [1.6, 0.4]
    """

    __slots__ = ()
    _obj: RiskBudgetResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare position VaR utilization with each position's risk budget.

        Gold bars and an explicit label flag the engine's breach decisions at the
        threshold used during evaluation.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Utilization ratios in decimal units on a percent scale. Negative
            ratios identify diversifiers. A dashed line marks the result's
            utilization threshold, the breach level used during evaluation.
            Infinite utilization for a zero target appears only in the label.
            A missing utilization (NaN) is marked N/A without a bar.

        Raises:
        ------
        ValueError
            If the evaluated budget contains no positions.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        budget = self._obj
        rows = budget.positions
        if not rows:
            raise ValueError("No positions in the risk budget.")
        ax = _axes(ax, title="Risk budget", xlabel="VaR budget utilization", ylabel="Position", grid="x")
        labels = []
        for i, row in enumerate(rows):
            name = row.position_id
            if isfinite(row.utilization):
                ax.barh(i, row.utilization, height=0.6, color=_ADVERSE if row.breach else _COBALT)
            elif isnan(row.utilization):
                name += " (N/A)"
            else:
                name += " (+∞)" if row.utilization > 0 else " (-∞)"
            labels.append(f"{name} (breach)" if row.breach else name)
        ax.set_yticks(range(len(labels)), labels)
        ax.yaxis.set_inverted(True)
        ax.axvline(0, color=_MUTED, linewidth=0.8)
        threshold = budget.utilization_threshold
        ax.axvline(
            threshold, linestyle="--", color=_INK, linewidth=1.0, label=f"Breach threshold ({threshold * 100:g}%)"
        )
        _legend(ax)
        from matplotlib.ticker import PercentFormatter

        ax.xaxis.set_major_formatter(PercentFormatter(xmax=1))
        return ax


class RiskDecompositionPlots(_ObjectPlots):
    """Charts of a ``RiskDecomposition``, reached as ``risk.plot``.

    ``risk.plot()`` ranks factor contributions, with any residual risk.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.factor import FactorCovarianceMatrix, SensitivityMatrix
    >>> from finstack_quant.models.factor.risk import decompose_factors
    >>> matrix = SensitivityMatrix.from_json(
    ...     '{"base_currency":"USD","position_ids":["P"],"factor_ids":["F"],"data":[[2.0]]}'
    ... )
    >>> basis = {
    ...     "reporting_currency": "USD",
    ...     "horizon_years": 1.0,
    ...     "sensitivity_units": ["rates_bp"],
    ...     "covariance_units": ["rates_bp"],
    ... }
    >>> risk = decompose_factors(matrix, FactorCovarianceMatrix(["F"], [[0.04]]), "volatility", basis)
    >>> ax = risk.plot(unit="USD", ax=Figure().subplots())
    >>> assert abs(ax.patches[0].get_width() - 0.4) < 1e-12
    """

    __slots__ = ()
    _obj: RiskDecomposition

    def __call__(self, *, unit: str = "Risk", ax: Axes | None = None) -> Axes:
        """Display signed Euler contributions by factor and any residual risk.

        Contributions are in the risk measure the decomposition was run for. Negative
        VaR and expected shortfall denote losses. The total retains the engine's sign
        convention.

        Parameters
        ----------
        unit : str
            Label for the result units, e.g. "USD²" for variance or "USD" for
            volatility of dollar P&L. Defaults to "Risk". No rescaling is applied.
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Contributions ordered by absolute magnitude with nonzero residual
            risk appended. The legend identifies uncovered model risk.

        Raises:
        ------
        ValueError
            If neither factor contributions nor nonzero residual risk are available.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        result = self._obj
        entries = sorted(result.factor_contributions, key=lambda row: -abs(row.absolute_risk))
        labels = [row.factor_id for row in entries]
        values = [row.absolute_risk for row in entries]
        if result.residual_risk:
            labels.append("Residual")
            values.append(result.residual_risk)
        if not values:
            raise ValueError("No factor or residual contributions.")
        kind = result.measure.kind
        title = {"var": "VaR", "expected_shortfall": "Expected shortfall"}.get(kind, kind.title())
        if (confidence := result.measure.confidence) is not None:
            title += f" · {confidence:.2%}"
        label = f"Portfolio {_amount(result.total_risk)}"
        if result.unmodelled_risk:
            label += " · unmodelled risk"
        ax = _axes(ax, title=f"Factor contributions · {title}", xlabel=unit, ylabel="Factor", grid="x")
        ax.barh(range(len(labels)), values, label=label)
        ax.set_yticks(range(len(labels)), labels)
        ax.yaxis.set_inverted(True)
        ax.axvline(0, color=_MUTED, linewidth=0.8)
        _legend(ax)
        return ax


class SensitivityMatrixPlots(_ObjectPlots):
    """Charts of a ``SensitivityMatrix``, reached as ``matrix.plot``.

    ``matrix.plot()`` maps position sensitivities to each factor.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.factor import SensitivityMatrix
    >>> matrix = SensitivityMatrix.from_json(
    ...     '{"base_currency":"USD","position_ids":["P"],"factor_ids":["F","G"],"data":[[2.0,-3.0]]}'
    ... )
    >>> matrix.plot(ax=Figure().subplots()).images[0].get_clim()
    (-3.0, 3.0)
    """

    __slots__ = ()
    _obj: SensitivityMatrix

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Map signed position sensitivities to model factors on a zero-centered scale.

        Rows are positions and columns are factors. Cells are in base currency per unit
        of each factor (per 1 bp for a rates factor), whatever bump size computed them.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Heatmap in engine order. Add a colorbar to the first image if desired.

        Raises:
        ------
        ValueError
            If there are no positions or no factors.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        matrix = self._obj
        if not matrix.n_positions or not matrix.n_factors:
            raise ValueError("A sensitivity matrix needs both positions and factors.")
        rows = [matrix.position_deltas(i) for i in range(matrix.n_positions)]
        limit = max(abs(value) for row in rows for value in row)
        ax = _axes(
            ax, title=f"Sensitivities · {matrix.base_currency} per factor unit", xlabel="Factor", ylabel="Position"
        )
        return _heatmap(ax, rows, matrix.factor_ids, matrix.position_ids, limit=limit, fmt=",.2f")


def _bump_unit_label(units: str) -> str:
    """Axis label for a FactorPnlProfile.bump_units label: "bp", "%", "fraction" or "factor"."""
    return "%" if units == "percent" else units.removeprefix("rate_")


class FactorPnlProfilePlots(_ObjectPlots):
    """Charts of a ``FactorPnlProfile``, reached as ``profile.plot``.

    ``profile.plot()`` traces each position's repriced P&L across one factor's
    shocks.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.portfolio import FactorPnlProfile
    >>> profile = FactorPnlProfile.from_json(
    ...     '{"base_currency":"USD","factor_id":"F","position_ids":["A"],"shifts":[-1,0,1],'
    ...     '"bump_size":25.0,"bump_units":"rate_bp","coordinate":"rates_bp","position_pnls":[[-1],[0],[1]]}'
    ... )
    >>> ax = profile.plot(ax=Figure().subplots())
    >>> ax.get_ylabel(), ax.get_xlabel()
    ('P&L (USD)', 'F move (bp)')
    """

    __slots__ = ()
    _obj: FactorPnlProfile

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare repriced position P&L across a single factor's shock grid.

        Lines identify positions. The x-axis is the market move ``shift * bump_size``
        that the profile reports, labelled with its ``bump_units`` (``bp`` for rates and
        credit, ``%`` for equity, commodity and FX spot, and ``vol points`` for additive volatility).

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Signed base-currency changes by position at each market move.
            Each legend entry names its factor and position to support overlays.

        Raises:
        ------
        ValueError
            If the shift grid is empty or its dimensions disagree with the labels.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        profile = self._obj
        names, rows = profile.position_ids, profile.position_pnls
        if not names or not rows or any(len(row) != len(names) for row in rows):
            raise ValueError("Expected a nonempty shift-by-position P&L grid.")
        table = profile.to_pandas()
        unit = "vol points" if profile.coordinate == "vol_points" else _bump_unit_label(profile.bump_units)
        factor, suffix = _scale(v for row in rows for v in row)
        ax = _axes(
            ax,
            title="Factor shock profile",
            xlabel=f"{profile.factor_id} move ({unit})",
            ylabel=f"P&L ({profile.base_currency}{suffix})",
        )
        _money_axis(ax, factor)
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        for name in names:
            ax.plot(table.index.to_numpy(), table[name].to_numpy(), ".-", label=f"{profile.factor_id} · {name}")
        _legend(ax)
        return ax
