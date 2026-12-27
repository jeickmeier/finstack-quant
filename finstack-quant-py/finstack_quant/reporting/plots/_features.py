"""Track panel signals by entity and time with missing values left visible.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.features import transform_panel
>>> times = ["t1", "t1", "t2", "t2"]
>>> panel = transform_panel({
...     "values": [1.0, 3.0, 5.0, 2.0],
...     "time_key": times,
...     "operations": [{"name": "score", "family": "cross_sectional", "op": "zscore"}],
... })
>>> ax = Figure().subplots()
>>> panel.plot("score", entity=["A", "B"] * 2, time=times, ax=ax) is ax
True
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import _axes, _date_ticks, _heatmap, _legend

if TYPE_CHECKING:
    from collections.abc import Sequence
    from datetime import date

    from matplotlib.axes import Axes
    import pandas as pd

    from finstack_quant.features import PanelTransformResult


def _panel(
    result: PanelTransformResult, column: str, entity: Sequence[str], time: Sequence[str | date]
) -> pd.DataFrame:
    import pandas as pd

    values = result.get_column(column)
    if len(entity) != len(values) or len(time) != len(values):
        raise ValueError("Provide one entity and time key per input row")
    frame = pd.DataFrame({"entity": list(entity), "time": list(time), "signal": values})
    if frame[["entity", "time"]].isna().any().any() or frame.duplicated(["entity", "time"]).any():
        raise ValueError("Each entity and time pair must be present and unique")
    if not frame["signal"].notna().any():
        raise ValueError(f"Column {column!r} has no observations")
    return frame.pivot(index="entity", columns="time", values="signal").astype(float)


class PanelTransformResultPlots(_ObjectPlots):
    """Charts of a ``PanelTransformResult``, reached as ``panel.plot``.

    ``panel.plot(column)`` traces one signal over time, and
    ``panel.plot.heatmap(column)`` maps it by entity and period.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.features import transform_panel
    >>> times = ["t1", "t1", "t2", "t2"]
    >>> panel = transform_panel({
    ...     "values": [1.0, 3.0, 5.0, 2.0],
    ...     "time_key": times,
    ...     "operations": [{"name": "score", "family": "cross_sectional", "op": "zscore"}],
    ... })
    >>> ax = Figure().subplots()
    >>> _ = panel.plot("score", entity=["A", "B"] * 2, time=times, ax=ax)
    >>> len(ax.lines)
    2
    """

    __slots__ = ()
    _obj: PanelTransformResult

    def __call__(
        self, column: str, *, entity: Sequence[str], time: Sequence[str | date], ax: Axes | None = None
    ) -> Axes:
        """Trace a transformed signal over time for each entity of a panel.

        The result has one value per original input row, so ``entity`` and ``time`` name
        the row of each value.

        Parameters
        ----------
        column : str
            Case-sensitive operation name. Values retain the operation's native units.
        entity : sequence of str
            Asset or issuer identifier per original row.
        time : sequence of str or date
            Period per original row. Supply dates for calendar spacing or sortable
            strings for equally spaced periods. Each entity-time pair must be unique.
        ax : Axes or None
            Existing axes to draw on or None for a new figure.

        Returns:
        -------
        Axes
            One line per entity at sorted panel times. Missing observations and
            warm-up values break lines. No forward fill is applied.

        Raises:
        ------
        KeyError
            If the requested column is absent.
        ValueError
            If the column is all missing, lengths differ or keys are missing or repeated.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        result = self._obj
        panel = _panel(result, column, entity, time)
        ax = _axes(ax, title="Signal history", xlabel="Period", ylabel=column)
        periods = panel.columns.tolist()
        for name, row in panel.iterrows():
            ax.plot(periods, row.to_numpy(), marker=".", label=str(name))
        if isinstance(periods[0], str):
            step = (len(periods) + 7) // 8
            ax.set_xticks(periods[::step], periods[::step], rotation=30, ha="right")
        else:
            _date_ticks(ax)
        _legend(ax)
        return ax

    def heatmap(
        self, column: str, *, entity: Sequence[str], time: Sequence[str | date], ax: Axes | None = None
    ) -> Axes:
        """Compare a transformed signal across entities and periods as a heatmap.

        The result has one value per original input row, so ``entity`` and ``time`` name
        the row of each value.

        Parameters
        ----------
        column : str
            Exact operation name, for example a cross-sectional rank or z-score.
        entity : sequence of str
            Asset or issuer identifier per original row, sorted on the vertical axis.
        time : sequence of str or date
            Period per original row. Use dates or lexically sortable strings.
            The grid has one cell per entity-period pair.
        ax : Axes or None
            Existing axes for the matrix or None for a new figure.

        Returns:
        -------
        Axes
            Native values with blank cells for missing rows or observations.
            Signed data use a symmetric scale centered on zero. Nonnegative
            data use a sequential scale.

        Raises:
        ------
        KeyError
            If the requested column is absent.
        ValueError
            If the column is all missing, lengths differ or keys are missing or repeated.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.features import transform_panel
        >>> times = ["t1", "t1", "t2", "t2"]
        >>> panel = transform_panel({
        ...     "values": [1.0, 3.0, 5.0, 2.0],
        ...     "time_key": times,
        ...     "operations": [{"name": "score", "family": "cross_sectional", "op": "zscore"}],
        ... })
        >>> ax = Figure().subplots()
        >>> _ = panel.plot.heatmap("score", entity=["A", "B"] * 2, time=times, ax=ax)
        >>> ax.images[0].get_array().shape
        (2, 2)
        """
        import numpy as np

        result = self._obj
        panel = _panel(result, column, entity, time)
        data = panel.to_numpy()
        limit = float(np.nanmax(np.abs(data))) if np.nanmin(data) < 0 else None
        ax = _axes(ax, title=f"Signal by entity · {column}", xlabel="Period", ylabel="Entity")
        return _heatmap(ax, data.tolist(), list(map(str, panel.columns)), list(map(str, panel.index)), limit=limit)
