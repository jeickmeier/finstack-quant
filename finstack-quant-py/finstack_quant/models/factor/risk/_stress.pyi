"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/factor/risk/stress.rs``."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any
import numpy as np
import numpy.typing as npt
import pandas as pd
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import StressAttributionPlots

class StressPositionEntry(_FactoryOnly):
    """
    Single position's contribution to tail stress.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import StressPositionEntry
    >>> item = StressPositionEntry.from_json(
    ...     '{"position_id":"P1","avg_tail_pnl":-5.0,"tail_loss_share":1.0,"worst_scenario_pnl":-10.0}'
    ... )
    >>> (item.position_id, item.worst_scenario_pnl)
    ('P1', -10.0)
    """

    @staticmethod
    def from_json(json: str) -> StressPositionEntry:
        """
        Deserialize a stress position entry from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized per-position tail-stress contribution, normally
            produced by ``StressPositionEntry.to_json``.

        Returns
        -------
        StressPositionEntry
            Validated `StressPositionEntry` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import StressPositionEntry
        >>> item = StressPositionEntry.from_json(
        ...     '{"position_id":"P1","avg_tail_pnl":-5.0,"tail_loss_share":1.0,"worst_scenario_pnl":-10.0}'
        ... )
        >>> item.tail_loss_share
        1.0
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this stress position entry to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `StressPositionEntry`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` used by :mod:`pickle`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def position_id(self) -> str:
        """
        Portfolio position identifier.

        Returns
        -------
        str
            Portfolio position identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def avg_tail_pnl(self) -> float:
        """
        Average P&L across tail scenarios.

        Returns
        -------
        float
            Weighted sum of the position's P&Ls divided by the tail mass in
            observation equivalents. Scenarios tied at the boundary share
            the remaining weight equally.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tail_loss_share(self) -> float | None:
        """
        Share of aggregate tail loss.

        Returns
        -------
        float | None
            Signed fraction of aggregate tail loss, undefined for a flat or profitable tail.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def worst_scenario_pnl(self) -> float:
        """
        Worst single-scenario P&L for this position.

        Returns
        -------
        float
            Worst single-scenario P&L for this position.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export this entry as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            One row with columns ``position_id``, ``avg_tail_pnl``, ``tail_loss_share``, ``worst_scenario_pnl``.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export this entry as a single-row pandas ``DataFrame`` (lazily imports ``pandas``).

        Returns
        -------
        pd.DataFrame
            One row with columns ``position_id``, ``avg_tail_pnl``, ``tail_loss_share``, ``worst_scenario_pnl``.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export this entry as a single-row Polars ``DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row with columns ``position_id``, ``avg_tail_pnl``, ``tail_loss_share``, ``worst_scenario_pnl``.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export this entry as a single-row ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row with columns ``position_id``, ``avg_tail_pnl``, ``tail_loss_share``, ``worst_scenario_pnl``.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

class TailScenarioBreakdown(_FactoryOnly):
    """
    Breakdown of a single tail scenario.

    Standalone JSON and pickle preserve the position ordering when available.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import TailScenarioBreakdown
    >>> scenario = TailScenarioBreakdown.from_json(
    ...     '{"scenario_index":0,"weight":1.0,"portfolio_pnl":-10.0,"position_pnls":[-10.0]}'
    ... )
    >>> (scenario.scenario_index, scenario.portfolio_pnl)
    (0, -10.0)
    """

    @staticmethod
    def from_json(json: str) -> TailScenarioBreakdown:
        """
        Deserialize a tail scenario breakdown from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized tail-scenario P&L breakdown, normally
            produced by ``TailScenarioBreakdown.to_json``. The optional
            ``position_ids`` array is ordered like ``position_pnls``.

        Returns
        -------
        TailScenarioBreakdown
            Validated `TailScenarioBreakdown` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the weight or identifiers are invalid, P&Ls are missing or
            nonfinite, the portfolio total disagrees with its positions, or
            attached IDs do not align with the P&Ls.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import TailScenarioBreakdown
        >>> scenario = TailScenarioBreakdown.from_json(
        ...     '{"scenario_index":0,"weight":1.0,"portfolio_pnl":-10.0,"position_pnls":[-10.0]}'
        ... )
        >>> scenario.position_pnls
        [-10.0]
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this tail scenario breakdown to JSON.
        Returns
        -------
        str
            Canonical JSON including the position ordering when present.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` used by :mod:`pickle`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def weight(self) -> float:
        """Return the scenario's share of one observation in the empirical tail.

        Returns
        -------
        float
            Observation weight in ``(0, 1]``. Tied boundary rows share the remaining mass equally.

        Notes
        -----
        This accessor does not raise. It returns the stored weight.
        """
        ...

    @property
    def scenario_index(self) -> int:
        """
        Scenario index in the source P&L matrix.

        Returns
        -------
        int
            Scenario index in the source P&L matrix.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def scenario_id(self) -> str | None:
        """
        Label of the scenario in the source history, such as its date.

        Returns
        -------
        str | None
            The ``scenario_ids`` entry of the historical
            :class:`PositionRiskSource` for this scenario (the scenario id
            when the source came from
            :func:`finstack_quant.portfolio.historical_risk_source`);
            ``None`` when the source carried no labels.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def portfolio_pnl(self) -> float:
        """
        Portfolio P&L for this tail scenario.

        Returns
        -------
        float
            Portfolio P&L for this tail scenario.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def position_pnls(self) -> list[float]:
        """
        Per-position P&L for this scenario, index-aligned to
        ``StressAttribution.position_ids`` (entry ``i`` is the P&L for
        ``position_ids[i]``).

        Returns
        -------
        list[float]
            Position P&L for this scenario, index-aligned to ``StressAttribution.position_ids``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def position_ids(self) -> list[str] | None:
        """
        Position ordering attached by a parent or supplied in standalone JSON.

        Returns
        -------
        list[str] | None
            Identifiers aligned with :attr:`position_pnls`, or ``None`` when
            the breakdown has no position ordering.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self, position_ids: list[str] | None = None) -> ArrowTable:
        """
        Export this scenario's per-position P&L as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``position_id``, ``pnl`` (portfolio-currency amount; a loss
        is negative).

        Parameters
        ----------
        position_ids : list[str] | None, default None
            Position identifiers aligned with :attr:`position_pnls`. Defaults
            to the ordering carried by this breakdown. An explicit ordering
            is required when the breakdown has none. Supplied IDs must
            match any attached ordering exactly.

        Returns
        -------
        ArrowTable
            One row per position.

        Raises
        ------
        ValueError
            If identifiers are missing, blank, repeated, or inconsistent
            with the P&L count or attached ordering.
        """
        ...

    def to_pandas(self, position_ids: list[str] | None = None) -> pd.DataFrame:
        """
        Export this scenario's per-position P&L as a pandas ``DataFrame`` (lazily imports ``pandas``).

        Columns: ``position_id``, ``pnl`` (portfolio-currency amount; a loss
        is negative).

        Parameters
        ----------
        position_ids : list[str] | None, default None
            Position identifiers aligned with :attr:`position_pnls`. Defaults
            to the ordering carried by this breakdown. An explicit ordering
            is required when the breakdown has none. Supplied IDs must
            match any attached ordering exactly.

        Returns
        -------
        pd.DataFrame
            One row per position.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If identifiers are missing, blank, repeated, or inconsistent
            with the P&L count or attached ordering.
        """
        ...

    def to_polars(self, position_ids: list[str] | None = None) -> pl.DataFrame:
        """
        Export this scenario's per-position P&L as a Polars ``DataFrame`` (lazily imports ``polars``).

        Columns: ``position_id``, ``pnl`` (portfolio-currency amount; a loss
        is negative).

        Parameters
        ----------
        position_ids : list[str] | None, default None
            Position identifiers aligned with :attr:`position_pnls`. Defaults
            to the ordering carried by this breakdown. An explicit ordering
            is required when the breakdown has none. Supplied IDs must
            match any attached ordering exactly.

        Returns
        -------
        polars.DataFrame
            One row per position.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If identifiers are missing, blank, repeated, or inconsistent
            with the P&L count or attached ordering.
        """
        ...

    def to_pyarrow(self, position_ids: list[str] | None = None) -> Any:
        """
        Export this scenario's per-position P&L as a ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Columns: ``position_id``, ``pnl`` (portfolio-currency amount; a loss
        is negative).

        Parameters
        ----------
        position_ids : list[str] | None, default None
            Position identifiers aligned with :attr:`position_pnls`. Defaults
            to the ordering carried by this breakdown. An explicit ordering
            is required when the breakdown has none. Supplied IDs must
            match any attached ordering exactly.

        Returns
        -------
        pyarrow.Table
            One row per position.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If identifiers are missing, blank, repeated, or inconsistent
            with the P&L count or attached ordering.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

class StressAttribution(_FactoryOnly):
    """
    Per-position attribution of portfolio losses in tail scenarios.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import build_stress_attribution
    >>> pnl = [[-5.0, -5.0] + [1.0] * 18]
    >>> result = build_stress_attribution(["P1"], pnl, confidence=0.9)
    >>> (result.var_threshold, result.n_tail_scenarios)
    (-5.0, 2)
    """

    @staticmethod
    def from_json(json: str) -> StressAttribution:
        """
        Deserialize stress attribution from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized tail-loss attribution, normally produced by
            ``StressAttribution.to_json``.

        Returns
        -------
        StressAttribution
            Validated `StressAttribution` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed, the tail scenario count differs from the
            number of scenarios, weights disagree with the mass, position IDs are blank,
            repeated or inconsistent across the contribution rows and position axis,
            or a scenario has a different number of P&Ls than the position axis.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import StressAttribution, build_stress_attribution
        >>> pnl = [[-5.0, -5.0] + [1.0] * 18]
        >>> doc = build_stress_attribution(["P1"], pnl, confidence=0.9).to_json()
        >>> StressAttribution.from_json(doc).position_ids
        ['P1']
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this stress attribution to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `StressAttribution`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` used by :mod:`pickle`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def plot(self) -> StressAttributionPlots:
        """
        Charts of this attribution.

        ``stress.plot()`` maps position P&L in each tail scenario.
        See :class:`~finstack_quant.reporting.accessors.StressAttributionPlots`.

        Returns
        -------
        StressAttributionPlots
            Chart helper bound to this attribution.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def confidence(self) -> float:
        """Return the loss confidence used for tail selection.

        Returns
        -------
        float
            Decimal probability strictly between one half and one.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def n_scenarios(self) -> int:
        """Count all scenarios supplied for tail selection.

        Returns
        -------
        int
            Number of observations before ranking and selecting the fractional tail.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def portfolio_tail_mean(self) -> float:
        """Return the raw portfolio mean over the fractional tail.

        Returns
        -------
        float
            Signed reporting-currency P&L, including any positive mean.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def var_threshold(self) -> float:
        """
        VaR threshold used to select tail scenarios.

        Returns
        -------
        float
            VaR threshold used to select tail scenarios.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tail_mass(self) -> float:
        """Return the effective number of observations in the tail.

        Returns
        -------
        float
            Sum of the selected scenario weights, possibly fractional. An empty portfolio has zero mass.

        Notes
        -----
        This accessor does not raise. It returns the stored mass.
        """
        ...

    @property
    def n_tail_scenarios(self) -> int:
        """
        Number of scenarios carrying tail weight (boundary ties included).

        Returns
        -------
        int
            Number of scenarios classified as tail scenarios.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def position_ids(self) -> list[str]:
        """
        Canonical position ordering shared by every ``tail_scenarios`` entry.
        ``tail_scenarios[k].position_pnls[i]`` is the P&L for ``position_ids[i]``.

        Returns
        -------
        list[str]
            Canonical position ordering shared by every ``tail_scenarios`` entry.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def position_contributions(self) -> list[StressPositionEntry]:
        """
        Per-position tail-loss contributions.
        Returns
        -------
        list[StressPositionEntry]

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tail_scenarios(self) -> list[TailScenarioBreakdown]:
        """
        Detailed tail scenario breakdowns.
        Returns
        -------
        list[TailScenarioBreakdown]

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the per-position tail-loss contributions as an :class:`~finstack_quant.core.table.ArrowTable`.

        One row per entry of :attr:`position_contributions`, in the same
        (largest-driver-first) order.

        Columns: ``position_id``, ``avg_tail_pnl`` (portfolio-currency average
        across tail scenarios; a loss is negative), ``tail_loss_share``
        (**fraction**, not percentage, of total portfolio tail loss),
        ``worst_scenario_pnl``.

        Returns
        -------
        ArrowTable
            One row per contributing position.

        Raises
        ------
        ValueError
            If the result cannot be converted into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the per-position tail-loss contributions as a pandas ``DataFrame`` (lazily imports ``pandas``).

        Columns: ``position_id``, ``avg_tail_pnl``, ``tail_loss_share``,
        ``worst_scenario_pnl``.

        Returns
        -------
        pd.DataFrame
            One row per contributing position.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the result cannot be serialized into a pandas object.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the per-position tail-loss contributions as a Polars ``DataFrame`` (lazily imports ``polars``).

        Columns match :meth:`to_arrow`.

        Returns
        -------
        polars.DataFrame
            One row per contributing position.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the result cannot be converted into a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the per-position tail-loss contributions as a ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Columns match :meth:`to_arrow`.

        Returns
        -------
        pyarrow.Table
            One row per contributing position.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the result cannot be converted into a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_scenario_table(self) -> ArrowTable:
        """
        Export the tail scenario x position P&L matrix as an :class:`~finstack_quant.core.table.ArrowTable`.

        Rows run worst first. Each row starts with the original
        ``scenario_index``, its label ``scenario_id`` (null when the source
        carried no labels), the fractional observation ``weight`` and the
        ``portfolio_pnl``. Subsequent columns contain portfolio-currency P&L in
        :attr:`position_ids` order. Losses are negative.

        Returns
        -------
        ArrowTable
            One row per tail scenario with ``scenario_index``,
            ``scenario_id``, ``weight`` and ``portfolio_pnl`` followed by one
            column per entry of :attr:`position_ids`.

        Raises
        ------
        ValueError
            If a position identifier conflicts with a leading column such as
            ``weight`` or ``portfolio_pnl``, or an index exceeds the signed
            64-bit range.
        """
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

def build_stress_attribution(
    position_ids: list[str] | None,
    position_pnls: Sequence[Sequence[float]] | npt.NDArray[Any] | pd.DataFrame | pl.DataFrame | Any,
    confidence: float,
) -> StressAttribution:
    """
    Build tail-scenario stress attribution from position P&Ls.

    Parameters
    ----------
    position_ids : list[str] | None
        Unique nonblank position identifiers. May be ``None`` when ``position_pnls`` is a
        pandas DataFrame, Polars DataFrame, or Arrow table (its column labels
        are used). When a table is given as well, the identifiers must equal its
        column labels in the same order. The text labels ``"0"``, ``"1"`` or
        ``"column_0"``, ``"column_1"`` count as unnamed and are read by position.
    position_pnls : sequence[sequence[float]] | numpy.ndarray | pd.DataFrame | pl.DataFrame | Any
        P&L matrix, losses negative, in one reporting currency over one shared
        horizon. No currency conversion or time scaling is applied. A pandas/Polars DataFrame or Arrow table is
        read as rows = scenarios, columns = positions. A nested list or 2-D
        numeric array is read as ``n_positions x n_scenarios`` (position-major,
        one row per position). C-contiguous ``float64`` arrays use the direct
        buffer path.
    confidence : float
        Required decimal confidence in ``(0.5, 1)``. The tail contains
        ``(1 - confidence) * n_scenarios`` observation equivalents. All rows
        tied at the boundary share the remaining mass equally.

    Returns
    -------
    StressAttribution
        VaR threshold, signed portfolio tail mean, tail mass, confidence, panel
        size, count of scenarios with positive weight,
        per-position tail contributions and scenario-level P&L breakdowns.

    Raises
    ------
    ValueError
        If dimensions are inconsistent, the matrix does not have one row per
        position id, a table's column labels differ from ``position_ids`` or are
        in another order, identifiers repeat, confidence is outside ``(0.5, 1)``,
        a nonempty book has less than two observations of tail mass, or any P&L is non-finite.
    TypeError
        If a pandas DataFrame has column labels that are not strings, such as the
        integers pandas assigns when none are given.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import build_stress_attribution
    >>> pnl = [[-6.0, -8.0, 0.0, -2.0] + [1.0] * 246, [-4.0, 0.0, -2.0, 0.0] + [1.0] * 246]
    >>> result = build_stress_attribution(["A", "B"], pnl, confidence=0.99)
    >>> (result.var_threshold, result.tail_mass, result.n_tail_scenarios)
    (-2.0, 2.5, 4)
    >>> [row.weight for row in result.tail_scenarios]
    [1.0, 1.0, 0.25, 0.25]
    """
    ...
