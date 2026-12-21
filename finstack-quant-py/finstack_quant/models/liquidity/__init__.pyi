"""Position-level market liquidity, execution cost and spread stress.

Trade and quote inputs support strict JSON restoration. Results are
read-only and export to JSON, Arrow, pandas and Polars.

Examples
--------
>>> from finstack_quant.models.liquidity import days_to_liquidate
>>> days_to_liquidate(1_000_000, 250_000, 0.20).days
20.0
"""

from __future__ import annotations

from typing import Any, Sequence

import pandas as pd
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.models import SpreadVolatility
from finstack_quant.core.table import ArrowTable, LabeledSeries

__all__ = [
    "AlmgrenChrissModel",
    "ExecutionTrajectory",
    "ImpactEstimate",
    "KyleLambdaModel",
    "LiquidationHorizon",
    "LiquidityProfile",
    "LvarBangiaScalar",
    "TradeParams",
    "TradingLiquidity",
    "amihud_illiquidity",
    "days_to_liquidate",
    "kyle_volume_proxy",
    "liquidation_table",
    "liquidity_tier",
    "lvar_bangia",
    "lvar_bangia_from_return_var",
    "lvar_bangia_table",
    "roll_effective_spread",
    "trading_liquidity",
]

class LiquidityProfile:
    """Observe one instrument's quote and historical liquidity statistics.

    Parameters
    ----------
    instrument_id : str
        Nonempty case-sensitive identifier with no surrounding whitespace.
    bid : float
        Positive finite price in currency per traded unit.
    ask : float
        Finite price in the same units at or above the bid.
    avg_daily_volume : float
        Nonnegative finite shares or contracts per trading day.
    observation_days : int
        Positive number of trading days in the observation window.
    spread_volatility : SpreadVolatility | None
        Full-spread standard deviation as ``{"kind": "relative", "value": 0.001}``
        in decimal units or kind ``"absolute"`` in currency per unit.
        Pass ``None`` when unavailable. Zero is a measured value.

    Raises
    ------
    ValueError
        For malformed, missing or unknown fields, invalid quotes, statistics or identifiers.
    TypeError
        For positional arguments.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import LiquidityProfile
    >>> profile = LiquidityProfile(
    ...     instrument_id="ACME",
    ...     bid=99.0,
    ...     ask=101.0,
    ...     avg_daily_volume=1e6,
    ...     observation_days=20,
    ...     spread_volatility={"kind": "absolute", "value": 0.05},
    ... )
    >>> profile.mid, profile.relative_spread, profile.relative_spread_volatility
    (100.0, 0.02, 0.0005)
    """

    def __init__(
        self,
        *,
        instrument_id: str,
        bid: float,
        ask: float,
        avg_daily_volume: float,
        observation_days: int,
        spread_volatility: SpreadVolatility | None,
    ) -> None: ...
    @property
    def instrument_id(self) -> str:
        """
        Identifier of the instrument this profile describes.

        Returns
        -------
        str
            The caller-supplied instrument id; it is opaque to the model and used only for labelling results.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def mid(self) -> float:
        """
        Derive the arithmetic midpoint of the bid and ask.

        Returns
        -------
        float
            Quote midpoint in currency per share or contract. Execution uses a separately supplied arrival price.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def bid(self) -> float:
        """
        Best (highest) bid price of the quoted market.

        Returns
        -------
        float
            Bid price in the instrument's native currency and price units; must not exceed :attr:`ask`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ask(self) -> float:
        """
        Best (lowest) ask price of the quoted market.

        Returns
        -------
        float
            Ask price in the instrument's native currency and price units; must be at least :attr:`bid`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def avg_daily_volume(self) -> float:
        """
        Average daily traded volume of the instrument.

        Returns
        -------
        float
            Volume in shares or contracts per trading day (not currency notional); it sets the participation rate used by the impact models.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def observation_days(self) -> int:
        """Read the historical observation window.

        Returns
        -------
        int
            Number of trading days covered by the supplied statistics.

        Notes
        -----
        This read-only accessor does not raise.
        """
        ...

    @property
    def spread_volatility(self) -> SpreadVolatility | None:
        """Read the full-spread standard deviation and its unit.

        Returns
        -------
        SpreadVolatility | None
            Tagged absolute or relative standard deviation, or ``None`` for missing data.

        Notes
        -----
        This read-only accessor does not raise.
        """
        ...

    @property
    def spread(self) -> float:
        """Compute the full quoted spread.

        Returns
        -------
        float
            Ask minus bid in currency per traded unit.

        Notes
        -----
        This read-only accessor does not raise.
        """
        ...

    @property
    def relative_spread(self) -> float:
        """Compute the full quoted spread relative to midpoint.

        Returns
        -------
        float
            Decimal fraction of the unrounded midpoint.

        Raises
        ------
        RuntimeError
            If the requested result cannot be represented as a finite float.
        """
        ...

    @property
    def half_spread(self) -> float:
        """Compute the one-way spread cost per unit.

        Returns
        -------
        float
            Half the quoted width in currency per unit.

        Raises
        ------
        RuntimeError
            If the requested result cannot be represented as a finite float.
        """
        ...

    @property
    def relative_spread_volatility(self) -> float | None:
        """Express observed spread volatility in relative units.

        Returns
        -------
        float | None
            Absolute SD divided by the fixed quote midpoint, relative SD unchanged, or ``None`` when absent.

        Raises
        ------
        RuntimeError
            If the requested result cannot be represented as a finite float.
        """
        ...

    def to_json(self) -> str:
        """Serialize to the canonical JSON wire format.

        Returns
        -------
        str
            JSON document with the profile fields.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import LiquidityProfile
        >>> p = LiquidityProfile(
        ...     instrument_id="ACME",
        ...     bid=99.95,
        ...     ask=100.05,
        ...     avg_daily_volume=1e6,
        ...     observation_days=20,
        ...     spread_volatility=None,
        ... )
        >>> LiquidityProfile.from_json(p.to_json()) == p
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> LiquidityProfile:
        """Deserialize a profile produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        LiquidityProfile
            The reconstructed profile.

        Raises
        ------
        ValueError
            If the payload is malformed or fails validation.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import LiquidityProfile
        >>> p = LiquidityProfile(
        ...     instrument_id="ACME",
        ...     bid=99.95,
        ...     ask=100.05,
        ...     avg_daily_volume=1e6,
        ...     observation_days=20,
        ...     spread_volatility=None,
        ... )
        >>> LiquidityProfile.from_json(p.to_json()).instrument_id
        'ACME'
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
    def __repr__(self) -> str: ...

class TradeParams:
    """Execution assumptions for one signed trade.

    Parameters
    ----------
    quantity : float
        Finite units to execute, positive for purchases and negative for sales.
    horizon_days : float
        Positive finite duration in trading days.
    daily_volatility : float
        Nonnegative finite daily decimal return volatility.
    reference_price : float
        Positive finite arrival price in currency per unit.

    Raises
    ------
    TypeError
        If a trade input is Boolean or lacks a real numeric value.
    ValueError
        If any input is nonfinite or outside its stated domain.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import TradeParams
    >>> TradeParams(-100, 2.0, 0.0, 50.0).reference_price
    50.0
    """

    def __init__(
        self, quantity: float, horizon_days: float, daily_volatility: float, reference_price: float
    ) -> None: ...
    @property
    def quantity(self) -> float:
        """Read the signed trade size.

        Returns
        -------
        float
            Shares or contracts, positive for buys.

        Notes
        -----
        This read-only accessor does not raise.
        """
        ...

    @property
    def horizon_days(self) -> float:
        """Read the execution horizon.

        Returns
        -------
        float
            Duration in trading days.

        Notes
        -----
        This read-only accessor does not raise.
        """
        ...

    @property
    def daily_volatility(self) -> float:
        """Read the daily return volatility.

        Returns
        -------
        float
            Nonnegative standard deviation of daily decimal returns.

        Notes
        -----
        This read-only accessor does not raise.
        """
        ...

    @property
    def reference_price(self) -> float:
        """Read the explicit arrival price.

        Returns
        -------
        float
            Currency per share or contract.

        Notes
        -----
        This read-only accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """Serialize to the canonical JSON wire format.

        Returns
        -------
        str
            JSON document with the trade parameters including the explicit arrival price.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import TradeParams
        >>> trade = TradeParams(-100.0, 2.0, 0.0, 50.0)
        >>> TradeParams.from_json(trade.to_json()).quantity
        -100.0
        """
        ...

    @staticmethod
    def from_json(json: str) -> TradeParams:
        """Deserialize trade parameters produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        TradeParams
            The reconstructed parameters.

        Raises
        ------
        ValueError
            If the payload is malformed.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import TradeParams
        >>> trade = TradeParams(-100.0, 2.0, 0.0, 50.0)
        >>> TradeParams.from_json(trade.to_json()).quantity
        -100.0
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
    def __repr__(self) -> str: ...

class ImpactEstimate(_FactoryOnly):
    """Expected market-impact execution costs of one trade.

    ``permanent_impact``, ``temporary_impact`` and ``total_cost`` are costs
    in currency units integrated over the executed quantity. ``cost_bp`` is the
    cost in basis points of notional, absent for a zero trade. ``execution_risk``
    is the standard deviation of timing cost in currency.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import AlmgrenChrissModel, TradeParams
    >>> est = AlmgrenChrissModel(1e-10, 4e-5, 0.5).estimate_cost(TradeParams(100_000, 5.0, 0.20, 1.0))
    >>> assert abs(est.cost_bp - 56.61854249492381) < 1e-12
    """

    @property
    def permanent_impact(self) -> float:
        """
        Cost attributed to the lasting price move the order causes.

        Returns
        -------
        float
            Permanent-impact cost in the instrument's currency, positive for a cost.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def temporary_impact(self) -> float:
        """
        Cost attributed to the transient price concession while trading.

        Returns
        -------
        float
            Temporary-impact cost in the instrument's currency, positive for a cost; it grows as the horizon shortens.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_cost(self) -> float:
        """
        Expected all-in execution shortfall of the order.

        Returns
        -------
        float
            Sum of the permanent and temporary components in the instrument's currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cost_bp(self) -> float | None:
        """Express impact cost relative to traded notional.

        Returns
        -------
        float | None
            Basis points of absolute arrival notional, or ``None`` for a zero trade.

        Notes
        -----
        This read-only accessor does not raise.
        """
        ...

    @property
    def execution_risk(self) -> float:
        """
        Timing risk of the execution schedule.

        Returns
        -------
        float
            Standard deviation of the realised cost in the instrument's currency, driven by ``daily_volatility`` and the horizon.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_series(self) -> LabeledSeries:
        """Return the five cost fields as a named :class:`~finstack_quant.core.table.LabeledSeries`.

        Returns
        -------
        LabeledSeries
            Named ``"impact"`` with index name ``"metric"`` and labels
            ``permanent_impact``, ``temporary_impact``, ``total_cost``,
            ``cost_bp``, ``execution_risk``.

        Raises
        ------
        ValueError
            If the result cannot be converted to the series form.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import AlmgrenChrissModel, TradeParams
        >>> model = AlmgrenChrissModel(1e-10, 4e-5, 0.5)
        >>> model.estimate_cost(TradeParams(100_000, 5.0, 0.20, 1.0)).to_series().index
        ['permanent_impact', 'temporary_impact', 'total_cost', 'cost_bp', 'execution_risk']
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Return a single-row :class:`~finstack_quant.core.table.ArrowTable` with the five cost columns.

        Returns
        -------
        ArrowTable
            One row; columns in the order listed on :meth:`to_series`.

        Raises
        ------
        ValueError
            If the result cannot be converted to the Arrow table form.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import AlmgrenChrissModel, TradeParams
        >>> model = AlmgrenChrissModel(1e-10, 4e-5, 0.5)
        >>> model.estimate_cost(TradeParams(100_000, 5.0, 0.20, 1.0)).to_arrow().num_rows
        1
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Return a single-row ``pandas.DataFrame`` with the five cost columns (lazily imports ``pandas``).

        Returns
        -------
        pandas.DataFrame
            One row; columns in the order listed on :meth:`to_series`.

        Raises
        ------
        ValueError
            If the result cannot be converted to the tabular form.
        ImportError
            If pandas is not installed in the environment.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import AlmgrenChrissModel, TradeParams
        >>> model = AlmgrenChrissModel(1e-10, 4e-5, 0.5)
        >>> model.estimate_cost(TradeParams(100_000, 5.0, 0.20, 1.0)).to_pandas().shape
        (1, 5)
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Return a single-row ``polars.DataFrame`` with the five cost columns (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row; columns in the order listed on :meth:`to_series`.

        Raises
        ------
        ValueError
            If the result cannot be converted to the tabular form.
        ImportError
            If polars is not installed in the environment.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Return a single-row ``pyarrow.Table`` with the five cost columns (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row; columns in the order listed on :meth:`to_series`.

        Raises
        ------
        ValueError
            If the result cannot be converted to the tabular form.
        ImportError
            If pyarrow is not installed in the environment.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """Export this read-only calculation result.

        Returns
        -------
        str
            JSON with the calculated fields. Recompute from source inputs to reproduce the result.

        Raises
        ------
        ValueError
            If JSON serialization fails.
        """
        ...
    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

class ExecutionTrajectory(_FactoryOnly):
    """Bucketed execution schedule and its integrated cost and variance.

    ``time_points`` holds the ``num_buckets + 1`` bucket boundaries in
    trading days (starting at ``0.0``), ``remaining`` the inventory at each
    boundary and ``quantities`` the ``num_buckets`` per-bucket trades.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import KyleLambdaModel, TradeParams
    >>> traj = KyleLambdaModel(0.001).uniform_trajectory(TradeParams(1_000.0, 2.0, 0.02, 100.0), 4)
    >>> (len(traj.quantities), len(traj.remaining), traj.remaining[-1])
    (4, 5, 0.0)
    """

    @property
    def quantities(self) -> list[float]:
        """
        Signed trade sizes in each execution bucket.

        Returns
        -------
        list[float]
            One signed quantity per time bucket, in shares or contracts, in execution order; length equals ``num_buckets``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def remaining(self) -> list[float]:
        """
        Inventory left to trade at every bucket boundary.

        Returns
        -------
        list[float]
            Holdings in shares or contracts at each boundary, starting at the full order and ending at ``0.0``; length ``num_buckets + 1``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def time_points(self) -> list[float]:
        """
        Time grid the schedule is defined on.

        Returns
        -------
        list[float]
            Bucket boundaries as trading days from the start of execution, from ``0.0`` to ``horizon_days``; length ``num_buckets + 1``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def expected_cost(self) -> float:
        """
        Expected implementation shortfall of the whole schedule.

        Returns
        -------
        float
            Expected cost in the instrument's currency, positive for a cost.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cost_variance(self) -> float:
        """
        Dispersion of the schedule's realised cost.

        Returns
        -------
        float
            Variance of the execution cost in squared currency units; its square root is the timing risk.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Return the schedule as an :class:`~finstack_quant.core.table.ArrowTable` with ``t``, ``holdings``, ``trade`` columns.

        Returns
        -------
        ArrowTable
            One row per bucket boundary; ``trade`` is the quantity executed in
            the bucket ending at ``t`` (``0.0`` on the first row).

        Raises
        ------
        ValueError
            If the result cannot be converted to the Arrow table form.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import KyleLambdaModel, TradeParams
        >>> traj = KyleLambdaModel(0.001).uniform_trajectory(TradeParams(1_000.0, 2.0, 0.02, 100.0), 4)
        >>> traj.to_arrow().column_names()
        ['t', 'holdings', 'trade']
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Return the schedule as a ``pandas.DataFrame`` with ``t``, ``holdings``, ``trade`` columns (lazily imports ``pandas``).

        Returns
        -------
        pandas.DataFrame
            One row per bucket boundary; ``trade`` is the quantity executed in
            the bucket ending at ``t`` (``0.0`` on the first row).

        Raises
        ------
        ValueError
            If the result cannot be converted to the tabular form.
        ImportError
            If pandas is not installed in the environment.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import KyleLambdaModel, TradeParams
        >>> traj = KyleLambdaModel(0.001).uniform_trajectory(TradeParams(1_000.0, 2.0, 0.02, 100.0), 4)
        >>> traj.to_pandas().columns.tolist()
        ['t', 'holdings', 'trade']
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Return the schedule as a ``polars.DataFrame`` with ``t``, ``holdings``, ``trade`` columns (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row per bucket boundary; ``trade`` is the quantity executed in
            the bucket ending at ``t`` (``0.0`` on the first row).

        Raises
        ------
        ValueError
            If the result cannot be converted to the tabular form.
        ImportError
            If polars is not installed in the environment.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Return the schedule as a ``pyarrow.Table`` with ``t``, ``holdings``, ``trade`` columns (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row per bucket boundary; ``trade`` is the quantity executed in
            the bucket ending at ``t`` (``0.0`` on the first row).

        Raises
        ------
        ValueError
            If the result cannot be converted to the tabular form.
        ImportError
            If pyarrow is not installed in the environment.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """Export this read-only calculation result.

        Returns
        -------
        str
            JSON with the calculated fields. Recompute from source inputs to reproduce the result.

        Raises
        ------
        ValueError
            If JSON serialization fails.
        """
        ...
    def __repr__(self) -> str: ...

class LiquidationHorizon(_FactoryOnly):
    """Unwind time of a position at a fixed share of average daily volume.

    Returned by :func:`days_to_liquidate`. ``kind`` is ``"finite"`` with
    fractional trading ``days``, or ``"no_capacity"`` when a nonzero position
    cannot trade at zero volume or zero participation (``days`` is ``None``).

    Examples
    --------
    >>> from finstack_quant.models.liquidity import days_to_liquidate
    >>> horizon = days_to_liquidate(1_000_000, 250_000, 0.20)
    >>> (horizon.kind, horizon.days)
    ('finite', 20.0)
    """

    @property
    def kind(self) -> str:
        """
        Whether the position can be sold at the given capacity.

        Returns
        -------
        str
            ``"finite"`` or ``"no_capacity"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def days(self) -> float | None:
        """
        Fractional trading days to sell the position.

        Returns
        -------
        float | None
            Absolute quantity divided by ADV times the participation rate;
            ``0.0`` for a zero position and ``None`` when ``kind`` is
            ``"no_capacity"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_json(self) -> str:
        """Export the canonical wire form.

        Returns
        -------
        str
            ``{"kind": "finite", "days": ...}`` or ``{"kind": "no_capacity"}``.

        Raises
        ------
        ValueError
            If JSON serialization fails.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

class TradingLiquidity(_FactoryOnly):
    """Liquidity measures of one instrument from its daily closes and volumes.

    Returned by :func:`trading_liquidity`. Prices are in the instrument's
    currency per share or contract and volumes in shares or contracts.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import trading_liquidity
    >>> history = trading_liquidity([4.0, 5.0, 2.5, 5.0], [10.0, 20.0, 40.0, 20.0])
    >>> (history.observation_days, history.last_close)
    (4, 5.0)
    """

    @property
    def observation_days(self) -> int:
        """
        Number of daily observations (closes) in the history.

        Returns
        -------
        int
            Count of days, one more than the number of returns.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def last_close(self) -> float:
        """
        Last close, the reference price of the Kyle proxy.

        Returns
        -------
        float
            Currency per share or contract.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def avg_daily_volume(self) -> float:
        """
        Mean shares or contracts traded per day over every day of the history.

        Returns
        -------
        float
            Average daily volume, the ``adv`` of :func:`days_to_liquidate`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def roll_spread(self) -> float | None:
        """
        Roll's estimate of the full relative bid-ask spread.

        Returns
        -------
        float | None
            Decimal fraction of the price (see :func:`roll_effective_spread`);
            ``None`` when adjacent returns are not negatively correlated.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def amihud(self) -> float | None:
        """
        Amihud illiquidity: mean absolute return per unit of cash traded.

        Returns
        -------
        float | None
            Inverse currency (see :func:`amihud_illiquidity`), with cash traded
            the close times the volume of each day.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def kyle_proxy(self) -> float | None:
        """
        Kyle volume proxy at the last close.

        Returns
        -------
        float | None
            Currency per share squared (see :func:`kyle_volume_proxy`).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def units_for_value(self, value: float) -> float:
        """Shares or contracts a position value buys at the last close.

        Parameters
        ----------
        value : float
            Finite position value in the close's currency; a negative value
            (a short) gives negative units.

        Returns
        -------
        float
            ``value / last_close``.

        Raises
        ------
        TypeError
            If ``value`` is Boolean or nonnumeric.
        ValueError
            If ``value`` is not finite.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import trading_liquidity
        >>> trading_liquidity([4.0, 5.0], [10.0, 20.0]).units_for_value(50.0)
        10.0
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Return a single-row :class:`~finstack_quant.core.table.ArrowTable` of the measures.

        Returns
        -------
        ArrowTable
            One row with columns ``observation_days``, ``last_close``,
            ``avg_daily_volume``, ``roll_spread``, ``amihud``, ``kyle_proxy``.

        Raises
        ------
        ValueError
            If the result cannot be converted to the Arrow table form.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Return a single-row ``pandas.DataFrame`` of the measures (lazily imports ``pandas``).

        Returns
        -------
        pandas.DataFrame
            One row with the columns of :meth:`to_arrow`.

        Raises
        ------
        ValueError
            If the result cannot be converted to the tabular form.
        ImportError
            If pandas is not installed in the environment.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Return a single-row ``polars.DataFrame`` of the measures (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row with the columns of :meth:`to_arrow`.

        Raises
        ------
        ValueError
            If the result cannot be converted to the tabular form.
        ImportError
            If polars is not installed in the environment.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Return a single-row ``pyarrow.Table`` of the measures (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row with the columns of :meth:`to_arrow`.

        Raises
        ------
        ValueError
            If the result cannot be converted to the tabular form.
        ImportError
            If pyarrow is not installed in the environment.
        """
        ...

    def to_json(self) -> str:
        """Serialize the trading liquidity measures to its canonical JSON wire document.

        Returns
        -------
        str
            JSON document with the observation window, last close, average daily volume and the Roll, Amihud and Kyle measures (``null`` when undefined).

        Raises
        ------
        ValueError
            If JSON serialization fails.
        """
        ...

    @staticmethod
    def from_json(json: str) -> TradingLiquidity:
        """Deserialize a trading liquidity measures produced by :meth:`to_json` or the WASM API.

        Parameters
        ----------
        json : str
            JSON wire document of a ``TradingLiquidity``.

        Returns
        -------
        TradingLiquidity
            The reconstructed trading liquidity measures.

        Raises
        ------
        ValueError
            If *json* does not match the ``TradingLiquidity`` schema.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import TradingLiquidity, trading_liquidity
        >>> history = trading_liquidity([4.0, 5.0, 2.5, 5.0], [10.0, 20.0, 40.0, 20.0])
        >>> TradingLiquidity.from_json(history.to_json()) == history
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the value.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

class LvarBangiaScalar(_FactoryOnly):
    """Bangia liquidity-adjusted VaR for one position (loss sign convention).

    ``var`` and ``lvar`` are non-positive loss numbers with ``lvar <= var``,
    ``spread_cost`` is the non-negative liquidity add-on and ``lvar_ratio``
    is the unrounded adjusted VaR divided by base VaR. At zero base VaR
    the ratio is ``None`` in Python and null in JSON and Arrow.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import lvar_bangia
    >>> result = lvar_bangia(-100.0, 1_000_000, 0.02)
    >>> assert abs(result.lvar + 10100.0) < 1e-12
    """

    @property
    def var(self) -> float:
        """
        Market Value-at-Risk before any liquidity adjustment.

        Returns
        -------
        float
            The supplied market VaR in currency units, sign convention non-positive (a loss is negative).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def spread_cost(self) -> float:
        """
        Bangia liquidity add-on charged on top of market VaR.

        Returns
        -------
        float
            Exogenous spread cost in currency units, non-negative, computed from half the stressed spread times absolute position value.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def lvar(self) -> float:
        """
        Value-at-Risk including the liquidity cost of unwinding.

        Returns
        -------
        float
            ``var - spread_cost`` in currency units, non-positive under the same loss-negative convention as :attr:`var`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def lvar_ratio(self) -> float | None:
        """
        Multiple by which liquidity inflates the market VaR.

        Returns
        -------
        float | None
            Ratio of adjusted to base VaR before amount rounding, at least
            ``1.0`` for every negative base VaR and ``None`` at exact zero.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_series(self) -> LabeledSeries:
        """Return the four fields as a named :class:`~finstack_quant.core.table.LabeledSeries`.

        Returns
        -------
        LabeledSeries
            Named ``"lvar"`` with index name ``"metric"`` and labels
            ``var``, ``spread_cost``, ``lvar``, ``lvar_ratio``.

        Raises
        ------
        ValueError
            If the result cannot be converted to the series form.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import lvar_bangia
        >>> lvar_bangia(-100.0, 1_000_000, 0.02).to_series().index
        ['var', 'spread_cost', 'lvar', 'lvar_ratio']
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Return a single-row :class:`~finstack_quant.core.table.ArrowTable` with the four columns.

        Returns
        -------
        ArrowTable
            One row with columns ``var``, ``spread_cost``, ``lvar``, ``lvar_ratio``.

        Raises
        ------
        ValueError
            If the result cannot be converted to the Arrow table form.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import lvar_bangia
        >>> lvar_bangia(-100.0, 1_000_000, 0.02).to_arrow().num_rows
        1
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Return a single-row ``pandas.DataFrame`` with the four columns (lazily imports ``pandas``).

        Read the VaR column as ``df["var"]``; attribute access resolves to
        ``DataFrame.var`` (the variance method).

        Returns
        -------
        pandas.DataFrame
            One row with columns ``var``, ``spread_cost``, ``lvar``, ``lvar_ratio``.

        Raises
        ------
        ValueError
            If the result cannot be converted to the tabular form.
        ImportError
            If pandas is not installed in the environment.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import lvar_bangia
        >>> lvar_bangia(-100.0, 1_000_000, 0.02).to_pandas().shape
        (1, 4)
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Return a single-row ``polars.DataFrame`` with the four columns (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row with columns ``var``, ``spread_cost``, ``lvar``, ``lvar_ratio``.

        Raises
        ------
        ValueError
            If the result cannot be converted to the tabular form.
        ImportError
            If polars is not installed in the environment.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Return a single-row ``pyarrow.Table`` with the four columns (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row with columns ``var``, ``spread_cost``, ``lvar``, ``lvar_ratio``.

        Raises
        ------
        ValueError
            If the result cannot be converted to the tabular form.
        ImportError
            If pyarrow is not installed in the environment.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """Export this read-only calculation result.

        Returns
        -------
        str
            JSON with the calculated fields. Recompute from source inputs to reproduce the result.

        Raises
        ------
        ValueError
            If JSON serialization fails.
        """
        ...
    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

class AlmgrenChrissModel:
    """Almgren-Chriss (2000) market-impact model.

    Permanent impact is linear (``g(v) = gamma * v``); temporary impact
    follows the power law ``h(v) = eta * sign(v) * |v|**delta``.

    Parameters
    ----------
    gamma : float
        Non-negative permanent impact coefficient in price units per share.
    eta : float
        Positive temporary coefficient in price per (units per trading day) raised to delta.
    delta : float
        Power-law exponent in ``(0, 1]``; ``0.5``-``0.6`` is typical for
        equities and ``1.0`` selects the linear model required by
        :meth:`optimal_trajectory`.

    Raises
    ------
    TypeError
        If a coefficient is Boolean or nonnumeric.
    ValueError
        If a coefficient is outside its documented range or non-finite.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import AlmgrenChrissModel
    >>> model = AlmgrenChrissModel(1e-7, 1e-4, 0.5)
    >>> (model.gamma, model.eta, model.delta)
    (1e-07, 0.0001, 0.5)
    """

    def __init__(self, gamma: float, eta: float, delta: float) -> None: ...
    @property
    def gamma(self) -> float:
        """
        Almgren-Chriss permanent-impact coefficient.

        Returns
        -------
        float
            Price move per unit of quantity traded, in price units per share or contract; it scales the linear permanent-impact term.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def eta(self) -> float:
        """
        Almgren-Chriss temporary-impact coefficient.

        Returns
        -------
        float
            Price per (units per trading day) raised to the model exponent.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def delta(self) -> float:
        """
        Exponent of the temporary-impact power law.

        Returns
        -------
        float
            Dimensionless exponent applied to the trading rate; ``1.0`` gives linear temporary impact, ``0.5`` a square-root law.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def estimate_cost(self, params: TradeParams) -> ImpactEstimate:
        """Expected execution cost of ``params`` under uniform execution.

        Parameters
        ----------
        params : TradeParams
            Trade size, horizon, daily volatility and arrival price.

        Returns
        -------
        ImpactEstimate
            Permanent/temporary/total cost, basis points and execution risk.

        Raises
        ------
        RuntimeError
            If an amount, basis-point cost or timing risk is unrepresentable.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import AlmgrenChrissModel, TradeParams
        >>> model = AlmgrenChrissModel(1e-7, 1e-4, 0.5)
        >>> cost = model.estimate_cost(TradeParams(10_000.0, 1.0, 0.02, 100.0))
        >>> assert abs(cost.total_cost - 105.0) < 1e-12
        """
        ...

    def optimal_trajectory(self, params: TradeParams, num_buckets: int, risk_aversion: float) -> ExecutionTrajectory:
        """Sample the continuous optimum and score the piecewise-linear inventory.

        Only defined for ``delta == 1.0`` (linear temporary impact).

        Parameters
        ----------
        params : TradeParams
            Signed trade, horizon and market inputs.
        num_buckets : int
            Positive interval count within a 512,000,000 byte workspace.
        risk_aversion : float
            Finite nonnegative weight on inventory variance, in inverse currency.

        Returns
        -------
        ExecutionTrajectory
            Per-bucket trades, remaining inventory and cost statistics.

        Raises
        ------
        ValueError
            If the risk weight is invalid, delta differs from one or the bucket count is zero or too large.
        RuntimeError
            If the grid, inventory or scores cannot be represented.
        TypeError
            If the bucket count is Boolean or nonintegral, or risk aversion is Boolean or nonnumeric.
        OverflowError
            If the count is outside the unsigned host integer range.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import AlmgrenChrissModel, TradeParams
        >>> model = AlmgrenChrissModel(1e-7, 1e-4, 1.0)
        >>> len(model.optimal_trajectory(TradeParams(10_000.0, 2.0, 0.02, 100.0), 4, 1e-6).quantities)
        4
        """
        ...

    def to_json(self) -> str:
        """Serialize to the canonical JSON wire format.

        Returns
        -------
        str
            JSON document with ``gamma``, ``eta`` and ``delta``.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import AlmgrenChrissModel
        >>> model = AlmgrenChrissModel(1e-7, 1e-4, 0.5)
        >>> AlmgrenChrissModel.from_json(model.to_json()) == model
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> AlmgrenChrissModel:
        """Deserialize a model produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        AlmgrenChrissModel
            The reconstructed model.

        Raises
        ------
        ValueError
            If the payload is malformed or the impact parameters violate the
            constructor's finiteness and range requirements.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import AlmgrenChrissModel
        >>> AlmgrenChrissModel.from_json('{"gamma":0.0,"eta":0.001,"delta":1.0}').delta
        1.0
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
    def __repr__(self) -> str: ...

class KyleLambdaModel:
    """Kyle (1985) linear price-impact model ``dP = lambda * signed_volume``.

    Parameters
    ----------
    lambda_ : float
        Non-negative price impact per unit of order flow, in price units per
        share/contract. Named ``lambda_`` because ``lambda`` is a Python
        keyword.

    Raises
    ------
    TypeError
        If the impact coefficient is Boolean or nonnumeric.
    ValueError
        If ``lambda_`` is negative or non-finite.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import KyleLambdaModel
    >>> KyleLambdaModel(0.001).lambda_
    0.001
    """

    def __init__(self, lambda_: float) -> None: ...
    @property
    def lambda_(self) -> float:
        """
        Kyle's lambda: market depth of the instrument.

        Returns
        -------
        float
            Price move in native price units per unit of signed order flow; larger values mean a thinner, more impactful market. Named ``lambda_`` because ``lambda`` is a Python keyword.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def estimate_cost(self, params: TradeParams) -> ImpactEstimate:
        """Expected execution cost ``0.5 * lambda * quantity**2`` plus timing risk.

        Parameters
        ----------
        params : TradeParams
            Trade size, horizon, daily volatility and arrival price.

        Returns
        -------
        ImpactEstimate
            Cost decomposition (all impact is permanent under Kyle).

        Raises
        ------
        RuntimeError
            If an amount, basis-point cost or timing risk is unrepresentable.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import KyleLambdaModel, TradeParams
        >>> KyleLambdaModel(0.001).estimate_cost(TradeParams(1_000.0, 1.0, 0.02, 100.0)).total_cost
        500.0
        """
        ...

    def uniform_trajectory(self, params: TradeParams, num_buckets: int) -> ExecutionTrajectory:
        """Uniform execution schedule over ``num_buckets`` intervals.

        Parameters
        ----------
        params : TradeParams
            Trade inputs.
        num_buckets : int
            Positive interval count within a 512,000,000 byte workspace.

        Returns
        -------
        ExecutionTrajectory
            Trades from differences of stored inventories, with costs and variance.

        Raises
        ------
        ValueError
            If the bucket count is zero or exceeds the workspace limit.
        RuntimeError
            If the grid, inventory or scores cannot be represented.
        TypeError
            If the bucket count is Boolean or nonintegral.
        OverflowError
            If the count is outside the unsigned host integer range.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import KyleLambdaModel, TradeParams
        >>> KyleLambdaModel(0.001).uniform_trajectory(TradeParams(1_000.0, 2.0, 0.02, 100.0), 4).quantities
        [250.0, 250.0, 250.0, 250.0]
        """
        ...

    def to_json(self) -> str:
        """Serialize to the canonical JSON wire format.

        Returns
        -------
        str
            JSON document with ``lambda``.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import KyleLambdaModel
        >>> KyleLambdaModel.from_json(KyleLambdaModel(0.001).to_json()).lambda_
        0.001
        """
        ...

    @staticmethod
    def from_json(json: str) -> KyleLambdaModel:
        """Deserialize a model produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        KyleLambdaModel
            The reconstructed model.

        Raises
        ------
        ValueError
            If the payload is malformed or ``lambda`` is negative or non-finite.

        Examples
        --------
        >>> from finstack_quant.models.liquidity import KyleLambdaModel
        >>> KyleLambdaModel.from_json('{"lambda":0.002}').lambda_
        0.002
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
    def __repr__(self) -> str: ...

def roll_effective_spread(returns: Sequence[float]) -> float | None:
    """Estimate Roll effective spread from an ordered return series.

    Parameters
    ----------
    returns : Sequence[float]
        Contiguous simple decimal returns above −1 on positive transaction prices in time order.

    Returns
    -------
    float | None
        Effective spread in return units, or ``None`` when the sample is too
        short or its serial covariance is non-negative.

    Raises
    ------
    TypeError
        If a return is Boolean or nonnumeric.
    ValueError
        For nonfinite returns or observations at or below −1.
    RuntimeError
        If the spread cannot be represented.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import roll_effective_spread
    >>> roll_effective_spread([0.01, -0.01, 0.01, -0.01])
    0.02
    """
    ...

def amihud_illiquidity(returns: Sequence[float], cash_turnover: Sequence[float]) -> float | None:
    """Compute mean absolute return per unit of actual daily cash turnover.

    Parameters
    ----------
    returns : Sequence[float]
        Daily simple decimal returns, each at least −1.
    cash_turnover : Sequence[float]
        Cash traded per observation in one currency, strictly positive and aligned with ``returns``.

    Returns
    -------
    float | None
        Mean absolute return divided by cash turnover, in inverse currency, or ``None`` for empty samples.

    Raises
    ------
    TypeError
        If a return or turnover is Boolean or nonnumeric.
    ValueError
        If sample lengths differ, an input is non-finite, a simple return is below −1,
        turnover is nonpositive.
    RuntimeError
        If the positive estimate cannot be represented.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import amihud_illiquidity
    >>> amihud_illiquidity([0.01, 0.02], [100.0, 200.0])
    0.0001
    """
    ...

def days_to_liquidate(
    position_quantity: float,
    adv: float,
    participation_rate: float,
) -> LiquidationHorizon:
    """Estimate a position's liquidation horizon in trading days.

    Parameters
    ----------
    position_quantity : float
        Shares or contracts to liquidate; the absolute value is used.
    adv : float
        Nonnegative average daily volume in the same share or contract units.
    participation_rate : float
        Fraction of ADV available per trading day in [0, 1].

    Returns
    -------
    LiquidationHorizon
        ``kind="finite"`` with fractional :attr:`~LiquidationHorizon.days`, or
        ``kind="no_capacity"`` (``days`` is ``None``) for a nonzero quantity at
        zero capacity.

    Raises
    ------
    TypeError
        If the quantity, volume or participation rate is Boolean or nonnumeric.
    ValueError
        For nonfinite inputs, negative ADV or participation outside [0, 1].
    RuntimeError
        If a positive liquidation time is unrepresentable.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import days_to_liquidate
    >>> days_to_liquidate(1_000_000, 250_000, 0.20).days
    20.0
    >>> days_to_liquidate(1, 0, 0.20).kind
    'no_capacity'
    """
    ...

def trading_liquidity(closes: Sequence[float], volumes: Sequence[float]) -> TradingLiquidity:
    """Read spread, illiquidity and volume measures from a daily close and volume history.

    Simple close-to-close returns are paired with the volume of the day they
    end on, so the first day's volume enters only the average daily volume.
    Amihud uses the cash traded each day (close times volume), and the Kyle
    proxy is taken at the last close.

    Parameters
    ----------
    closes : Sequence[float]
        Finite positive daily closing prices in chronological order, in
        currency per share or contract; at least two days.
    volumes : Sequence[float]
        Strictly positive shares or contracts traded on the same days,
        aligned with ``closes``.

    Returns
    -------
    TradingLiquidity
        Roll spread, Amihud illiquidity, Kyle proxy, average daily volume,
        last close and the number of days.

    Raises
    ------
    TypeError
        If an observation is Boolean or nonnumeric.
    ValueError
        If the series differ in length, hold fewer than two days, or contain
        a nonpositive or nonfinite price or volume.
    RuntimeError
        If an estimate cannot be represented.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import trading_liquidity
    >>> history = trading_liquidity([4.0, 5.0, 2.5, 5.0], [10.0, 20.0, 40.0, 20.0])
    >>> (history.avg_daily_volume, round(history.kyle_proxy, 12))
    (22.5, 0.125)
    """
    ...

def liquidity_tier(days_to_liquidate: float, thresholds: tuple[float, float, float, float]) -> str:
    """Classify finite unwind time using four explicit trading-day cutoffs.

    Parameters
    ----------
    days_to_liquidate : float
        Finite nonnegative unwind horizon in trading days.
    thresholds : tuple[float, float, float, float]
        Four strictly increasing finite positive trading-day thresholds.

    Returns
    -------
    str
        Tier from ``"tier1"`` through ``"tier5"``. Equality enters the next tier.

    Raises
    ------
    TypeError
        If any input is Boolean or nonnumeric, or the threshold count differs from four.
    ValueError
        If the day count or thresholds violate the stated bounds.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import liquidity_tier
    >>> liquidity_tier(2.0, (0.5, 2.0, 10.0, 30.0))
    'tier3'
    """
    ...

def lvar_bangia(var: float, position_value: float, stressed_spread: float) -> LvarBangiaScalar:
    """Charge a concurrent one-way spread scenario to an existing VaR.

    Parameters
    ----------
    var : float
        Finite nonpositive base VaR in currency with losses negative.
    position_value : float
        Signed finite position value in the same currency.
    stressed_spread : float
        Nonnegative finite stressed full relative spread as a decimal fraction.
        The caller aligns position, price basis, horizon and coverage.

    Returns
    -------
    LvarBangiaScalar
        ``var``, non-negative ``spread_cost``, adjusted ``lvar`` and
        ``lvar_ratio`` with ``to_series()`` / ``to_arrow()`` / ``to_pandas()`` / ``to_polars()`` exits.
        Only an exactly zero base VaR leaves the ratio unavailable (``None``).

    Raises
    ------
    TypeError
        If a VaR, position value or spread is Boolean or nonnumeric.
    ValueError
        If an input violates the stated finiteness, sign, or range contract.
    RuntimeError
        If an amount or ratio overflows or a nonzero amount underflows to zero.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import lvar_bangia
    >>> result = lvar_bangia(-100.0, 1_000_000, 0.02)
    >>> assert abs(result.lvar + 10100.0) < 1e-12
    >>> lvar_bangia(0.0, 100.0, 0.02).lvar_ratio is None
    True
    """
    ...

def lvar_bangia_from_return_var(var_return: float, position_value: float, stressed_spread: float) -> LvarBangiaScalar:
    """Charge a stressed spread to a VaR stated as a return of the position's value.

    The currency VaR is ``var_return * abs(position_value)``, the VaR of the
    holding's own returns applied to its market value, then
    :func:`lvar_bangia` adds half the stressed spread times the same value.

    Parameters
    ----------
    var_return : float
        Finite nonpositive VaR of the position's own returns as a decimal
        fraction of its value (``-0.0069`` is a 0.69% loss), for example one
        entry of ``Performance.parametric_var(0.99)``.
    position_value : float
        Signed finite position value in currency.
    stressed_spread : float
        Nonnegative finite stressed full relative spread as a decimal fraction.

    Returns
    -------
    LvarBangiaScalar
        Currency ``var``, ``spread_cost``, adjusted ``lvar`` and ``lvar_ratio``,
        as from :func:`lvar_bangia`.

    Raises
    ------
    TypeError
        If an input is Boolean or nonnumeric.
    ValueError
        If ``var_return`` is positive or non-finite, or another input violates
        the :func:`lvar_bangia` contract.
    RuntimeError
        If an amount or ratio overflows or a nonzero amount underflows to zero.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import lvar_bangia_from_return_var
    >>> result = lvar_bangia_from_return_var(-0.01, 2_000_000, 0.006)
    >>> (result.var, result.spread_cost, result.lvar)
    (-20000.0, 6000.0, -26000.0)
    """
    ...

def lvar_bangia_table(
    position_ids: Sequence[str],
    var_returns: Sequence[float],
    position_values: Sequence[float],
    stressed_spreads: Sequence[float],
) -> ArrowTable:
    """Charge a stressed spread to each position's return VaR, one row each.

    Applies :func:`lvar_bangia_from_return_var` to every position in input
    order.

    Parameters
    ----------
    position_ids : Sequence[str]
        Row labels, one per position.
    var_returns : Sequence[float]
        Finite nonpositive VaR of each position's own returns as a decimal
        fraction of its value, aligned with ``position_ids``; for example the
        entries of ``Performance.parametric_var(0.99)``.
    position_values : Sequence[float]
        Signed finite position values in currency, aligned with
        ``position_ids``.
    stressed_spreads : Sequence[float]
        Nonnegative finite stressed full relative spreads as decimal
        fractions, aligned with ``position_ids``.

    Returns
    -------
    ArrowTable
        Columns ``position_id``, ``value``, ``var``, ``spread_cost``,
        ``lvar`` (currency, losses negative) and ``lvar_ratio`` (null at zero
        VaR).

    Raises
    ------
    TypeError
        If an input is Boolean or nonnumeric.
    ValueError
        If the inputs have different lengths or one violates the
        :func:`lvar_bangia_from_return_var` contract.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import lvar_bangia_table
    >>> table = lvar_bangia_table(["CORP"], [-0.01], [2_000_000], [0.006]).to_pandas()
    >>> table[["var", "spread_cost", "lvar"]].values.tolist()
    [[-20000.0, 6000.0, -26000.0]]
    """
    ...

def liquidation_table(
    position_ids: Sequence[str],
    quantities: Sequence[float],
    daily_volumes: Sequence[float],
    participation_rate: float,
    tier_thresholds: Sequence[float],
) -> ArrowTable:
    """Tabulate days to exit and liquidity tier for several positions.

    Applies :func:`days_to_liquidate` and, for a finite horizon,
    :func:`liquidity_tier` to every position in input order.

    Parameters
    ----------
    position_ids : Sequence[str]
        Row labels, one per position.
    quantities : Sequence[float]
        Finite signed quantities held, each in the same unit as its daily
        volume (face, notional, shares or contracts).
    daily_volumes : Sequence[float]
        Finite nonnegative volumes that trade on a typical day.
    participation_rate : float
        Fraction of each day's volume the desk may trade, in ``[0, 1]``.
    tier_thresholds : Sequence[float]
        Four strictly increasing positive trading-day cutoffs; a horizon equal
        to a cutoff enters the next tier.

    Returns
    -------
    ArrowTable
        Columns ``position_id``, ``quantity``, ``daily_volume``,
        ``days_to_exit`` (fractional trading days, null when the position
        cannot trade at the given capacity) and ``tier`` (``tier1`` to
        ``tier5``, null with no capacity).

    Raises
    ------
    TypeError
        If an input is Boolean or nonnumeric, or ``tier_thresholds`` does not
        hold four cutoffs.
    ValueError
        If the inputs have different lengths, or a quantity, volume, rate or
        cutoff is invalid.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import liquidation_table
    >>> table = liquidation_table(
    ...     ["CORP", "CDS"], [2_000_000, 1_000_000], [1_500_000, 5_000_000], 0.10, [1, 5, 20, 60]
    ... ).to_pandas()
    >>> [(row.position_id, round(row.days_to_exit, 2), row.tier) for row in table.itertuples()]
    [('CORP', 13.33, 'tier3'), ('CDS', 2.0, 'tier2')]
    """
    ...

def kyle_volume_proxy(
    returns: Sequence[float],
    share_volumes: Sequence[float],
    reference_price: float,
) -> float | None:
    """Estimate a Kyle price-impact proxy from absolute returns and unsigned trading volume.

    Parameters
    ----------
    returns : Sequence[float]
        Daily simple decimal returns of at least −1 aligned one-for-one with ``share_volumes``.
    share_volumes : Sequence[float]
        Strictly positive quantities traded in shares or contracts.
    reference_price : float
        Positive finite price per share or contract.

    Returns
    -------
    float | None
        Reference price times mean absolute return per traded unit, in currency per squared unit. Empty samples return ``None`.

    Raises
    ------
    TypeError
        If any observation or the reference price is Boolean or nonnumeric.
    ValueError
        If sample lengths differ, an input is non-finite, a simple return is below −1,
        a traded quantity or the reference price is nonpositive.
    RuntimeError
        If the positive estimate cannot be represented.

    Examples
    --------
    >>> from finstack_quant.models.liquidity import kyle_volume_proxy
    >>> kyle_volume_proxy([0.01, -0.02], [100.0, 200.0], 50.0)
    0.005
    """
    ...
