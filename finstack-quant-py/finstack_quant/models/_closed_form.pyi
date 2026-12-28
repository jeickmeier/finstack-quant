"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/closed_form.rs``."""

from collections.abc import Mapping, Sequence
import datetime
from typing import Any, Literal
import numpy as np
import numpy.typing as npt
import pandas as pd
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable, LabeledSeries
from finstack_quant.reporting.accessors import DeltaHedgeLedgerPlots, OptionMarketParamsPlots
from finstack_quant._wire.models import AsianPriceParams, IvControls, OptionCalculation, OptionModel

class OptionMarketParams:
    """Immutable market inputs for a vanilla option or option model.

    Examples
    --------
    >>> from finstack_quant.models import OptionMarketParams, bs_greeks
    >>> market = OptionMarketParams(
    ...     spot=100.0,
    ...     strike=100.0,
    ...     rate=0.05,
    ...     dividend_yield=0.0,
    ...     volatility=0.2,
    ...     time_to_expiry=1.0,
    ...     option_type="call",
    ... )
    >>> assert abs(bs_greeks(market).delta - 0.636830651175619) < 1e-12
    """

    @staticmethod
    def from_json(json: str) -> OptionMarketParams:
        """Restore market inputs to an option model from canonical JSON.

        The loader permits zero volatility for deterministic pricing and rejects negative volatility.

        Parameters
        ----------
        json : str
            Compact JSON produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        OptionMarketParams
            Restored market inputs to an option model with its original units and conventions.

        Raises
        ------
        ValueError
            If the JSON is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.models import OptionMarketParams
        >>> market = OptionMarketParams(
        ...     spot=100.0,
        ...     strike=105.0,
        ...     rate=0.03,
        ...     dividend_yield=0.01,
        ...     volatility=0.0,
        ...     time_to_expiry=2.0,
        ...     option_type="call",
        ... )
        >>> OptionMarketParams.from_json(market.to_json()).volatility
        0.0
        """
        ...

    def to_json(self) -> str:
        """Serialize market inputs to an option model using the canonical wire representation.

        Returns
        -------
        str
            Compact JSON read by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Provide the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and its single encoded argument.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __init__(
        self,
        *,
        spot: float,
        strike: float,
        rate: float,
        dividend_yield: float,
        volatility: float,
        time_to_expiry: float,
        option_type: Literal["call", "put"],
    ) -> None:
        """Validate and store the market inputs.

        Parameters
        ----------
        spot : float
            Underlying spot price, in the same units as strike.
        strike : float
            Exercise price in the same units as spot.
        rate : float
            Continuously compounded annual risk-free rate as a decimal.
        dividend_yield : float
            Continuous annual dividend yield or foreign-rate carry as a decimal.
        volatility : float
            Annualized volatility as a decimal. Zero is permitted by this input container.
        time_to_expiry : float
            Time remaining until expiry, in years.
        option_type : {"call", "put"}
            Direction of the option payoff.

        Raises
        ------
        TypeError
            If an argument has an incompatible Python type.
        ValueError
            If a number is non-finite, spot or strike is nonpositive,
            volatility or expiry is negative, or the option type is unknown.
        """
        ...

    @property
    def plot(self) -> OptionMarketParamsPlots:
        """
        Charts of this option.

        ``option.plot.profile(spots)`` draws the Black-Scholes price or one Greek
        against spot. There is no main chart, so ``option.plot()`` raises
        ``TypeError``.
        See :class:`~finstack_quant.reporting.accessors.OptionMarketParamsPlots`.

        Returns
        -------
        OptionMarketParamsPlots
            Chart helper bound to this option.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def spot(self) -> float:
        """Read the option's spot.

        Returns
        -------
        float
            Underlying spot price, in the same units as strike.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def strike(self) -> float:
        """Read the option's strike.

        Returns
        -------
        float
            Exercise price in the same units as spot.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rate(self) -> float:
        """Read the option's rate.

        Returns
        -------
        float
            Continuously compounded annual risk-free rate as a decimal.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def dividend_yield(self) -> float:
        """Read the option's dividend yield.

        Returns
        -------
        float
            Continuous annual dividend yield or foreign-rate carry as a decimal.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def volatility(self) -> float:
        """Read the option's volatility.

        Returns
        -------
        float
            Annualized volatility as a decimal. Zero is permitted by this input container.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def time_to_expiry(self) -> float:
        """Read the option's time to expiry.

        Returns
        -------
        float
            Time remaining until expiry, in years.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def option_type(self) -> str:
        """Read the option's option type.

        Returns
        -------
        str
            Payoff direction, call or put.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def contract(self) -> OptionContractParams:
        """Read the model-independent option inputs.

        Returns
        -------
        OptionContractParams
            Underlier, payoff and continuously compounded carry used by this option.

        Raises
        ------
        This method does not raise.
        """
        ...

class OptionContractParams:
    """Spot, strike, expiry, continuous carry and payoff direction shared by option models.

    Examples
    --------
    >>> from finstack_quant.models import OptionContractParams
    >>> contract = OptionContractParams(
    ...     spot=100.0,
    ...     strike=105.0,
    ...     rate=0.03,
    ...     dividend_yield=0.01,
    ...     time_to_expiry=2.0,
    ...     option_type="call",
    ... )
    >>> contract.with_volatility(0.2).volatility
    0.2
    """

    @staticmethod
    def from_json(json: str) -> OptionContractParams:
        """Restore model-independent option inputs from canonical JSON.

        The loader requires positive prices, finite rates and nonnegative expiry.

        Parameters
        ----------
        json : str
            Compact JSON produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        OptionContractParams
            Restored model-independent option inputs with its original units and conventions.

        Raises
        ------
        ValueError
            If the JSON is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.models import OptionContractParams
        >>> contract = OptionContractParams(
        ...     spot=100.0, strike=105.0, rate=0.03, dividend_yield=0.01, time_to_expiry=2.0, option_type="call"
        ... )
        >>> OptionContractParams.from_json(contract.to_json()).strike
        105.0
        """
        ...

    def to_json(self) -> str:
        """Serialize model-independent option inputs using the canonical wire representation.

        Returns
        -------
        str
            Compact JSON read by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Provide the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and its single encoded argument.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __init__(
        self,
        *,
        spot: float,
        strike: float,
        rate: float,
        dividend_yield: float,
        time_to_expiry: float,
        option_type: Literal["call", "put"],
    ) -> None:
        """Validate and store the market inputs.

        Parameters
        ----------
        spot : float
            Underlying spot price, in the same units as strike.
        strike : float
            Exercise price in the same units as spot.
        rate : float
            Continuously compounded annual risk-free rate as a decimal.
        dividend_yield : float
            Continuous annual dividend yield or foreign-rate carry as a decimal.
        time_to_expiry : float
            Time remaining until expiry, in years.
        option_type : {"call", "put"}
            Direction of the option payoff.

        Raises
        ------
        TypeError
            If an argument has an incompatible Python type.
        ValueError
            If a number is non-finite, spot or strike is nonpositive,
            volatility or expiry is negative, or the option type is unknown.
        """
        ...

    @property
    def spot(self) -> float:
        """Read the option's spot.

        Returns
        -------
        float
            Underlying spot price, in the same units as strike.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def strike(self) -> float:
        """Read the option's strike.

        Returns
        -------
        float
            Exercise price in the same units as spot.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rate(self) -> float:
        """Read the option's rate.

        Returns
        -------
        float
            Continuously compounded annual risk-free rate as a decimal.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def dividend_yield(self) -> float:
        """Read the option's dividend yield.

        Returns
        -------
        float
            Continuous annual dividend yield or foreign-rate carry as a decimal.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def time_to_expiry(self) -> float:
        """Read the option's time to expiry.

        Returns
        -------
        float
            Time remaining until expiry, in years.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def option_type(self) -> str:
        """Read the option's option type.

        Returns
        -------
        str
            Payoff direction, call or put.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def with_volatility(self, volatility: float) -> OptionMarketParams:
        """Add constant annual volatility to the option inputs.

        Parameters
        ----------
        volatility : float
            Finite nonnegative annualized volatility in decimal units.

        Returns
        -------
        OptionMarketParams
            The same contract with the specified volatility.

        Raises
        ------
        ValueError
            If volatility is negative or nonfinite.
        """
        ...

class BsGreeks(_FactoryOnly):
    """
    Black-Scholes / Garman-Kohlhagen Greeks for one European option (per unit).

    ``vega``, ``rho_r`` and ``rho_q`` are per 1% (0.01) move; ``theta`` is per
    day under the ``theta_days_per_year`` basis passed to :func:`bs_greeks`; ``delta``
    and ``gamma`` are per unit of spot. Immutable, compares by value, picklable.

    Examples
    --------
    >>> from finstack_quant.models import bs_greeks
    >>> market = {
    ...     "spot": 100.0,
    ...     "strike": 100.0,
    ...     "rate": 0.05,
    ...     "dividend_yield": 0.0,
    ...     "volatility": 0.2,
    ...     "time_to_expiry": 1.0,
    ...     "option_type": "call",
    ... }
    >>> g = bs_greeks(market)
    >>> assert abs(g.delta - 0.636830651175619) < 1e-12
    >>> g.to_series().index
    ['delta', 'gamma', 'vega', 'theta', 'rho_r', 'rho_q']
    """

    @property
    def delta(self) -> float:
        """
        Spot delta per unit of underlying.

        Returns
        -------
        float
            Sensitivity of the option value to a one-unit change in spot, in the same currency units as the option price (dimensionless for a unit-notional option).

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def gamma(self) -> float:
        """
        Gamma per unit of underlying.

        Returns
        -------
        float
            Second derivative of the option value with respect to spot: the change in *delta* per one-unit move in the underlying.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def vega(self) -> float:
        """
        Vega per 1% (0.01) move in volatility.

        Returns
        -------
        float
            Change in option value for a 0.01 (one percentage point) increase in the lognormal Black-Scholes volatility.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def theta(self) -> float:
        """
        Theta per day under the ``theta_days_per_year`` basis (negative = decay).

        Returns
        -------
        float
            Change in option value per calendar or business day, using the ``theta_days_per_year`` year basis supplied to :func:`bs_greeks`; negative values indicate time decay.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rho_r(self) -> float:
        """
        Rho to the domestic / risk-free rate per 1% (0.01) move.

        The instrument ``rho`` metric from ``price_instrument`` is per 1 bp
        instead: ``rho_r / 100`` per unit of quantity when the option has no
        discrete dividends.

        Returns
        -------
        float
            Change in option value for a 0.01 (100 bp) parallel increase in the continuously compounded domestic risk-free rate.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rho_q(self) -> float:
        """
        Rho to the dividend yield / foreign rate per 1% (0.01) move.

        Returns
        -------
        float
            Change in option value for a 0.01 (100 bp) increase in the continuous dividend yield (or foreign rate for an FX option).

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def is_valid(self) -> bool:
        """
        Check finite Greeks, positive gamma and vega, and consistent call or put sensitivity signs.

        Returns
        -------
        bool
            Validity flag; delta is deliberately not bounded. Does not raise.
        """
        ...

    def to_series(self) -> LabeledSeries:
        """
        Return the Greeks as a named :class:`~finstack_quant.core.table.LabeledSeries`.

        Returns
        -------
        LabeledSeries
            Named ``"bs_greeks"`` with index name ``"greek"`` and labels
            ``delta, gamma, vega, theta, rho_r, rho_q``.

        Raises
        ------
        ValueError
            If the series cannot be constructed.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Return the Greeks as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table with columns ``delta, gamma, vega, theta, rho_r, rho_q``.

        Raises
        ------
        ValueError
            If the Arrow table cannot be constructed.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Return the Greeks as a single-row ``pandas.DataFrame`` (lazily imports ``pandas``).

        Returns
        -------
        pandas.DataFrame
            Single-row frame with columns ``delta, gamma, vega, theta, rho_r, rho_q``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the DataFrame cannot be constructed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Return the Greeks as a single-row ``polars.DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            Single-row frame with columns ``delta, gamma, vega, theta, rho_r, rho_q``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the DataFrame cannot be constructed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Return the Greeks as a single-row ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            Single-row table with columns ``delta, gamma, vega, theta, rho_r, rho_q``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the table cannot be constructed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """
        Serialize to compact JSON with the canonical field names.

        Returns
        -------
        str
            JSON object with the six Greek fields. Does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> BsGreeks:
        """
        Deserialize from the JSON produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON object with ``delta, gamma, vega, theta, rho_r, rho_q``.

        Returns
        -------
        BsGreeks
            Reconstructed Greeks.

        Raises
        ------
        ValueError
            If a field is missing, unknown or non-finite, gamma or vega is nonpositive, or sensitivity signs conflict.

        Examples
        --------
        >>> from finstack_quant.models import BsGreeks, bs_greeks
        >>> g = bs_greeks({
        ...     "spot": 100.0,
        ...     "strike": 100.0,
        ...     "rate": 0.05,
        ...     "dividend_yield": 0.0,
        ...     "volatility": 0.2,
        ...     "time_to_expiry": 1.0,
        ...     "option_type": "call",
        ... })
        >>> BsGreeks.from_json(g.to_json()) == g
        True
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

class DeltaHedgeRow(_FactoryOnly):
    """One date of a :class:`DeltaHedgeLedger`.

    ``option_value`` and ``delta`` are per option unit held long. ``shares``,
    ``cash`` and the income and P&L fields are for the whole hedged position,
    in the currency of the spot. Immutable, compares by value, picklable.

    Examples
    --------
    >>> from finstack_quant.models import delta_hedge
    >>> call = dict(
    ...     spot=100.0,
    ...     strike=100.0,
    ...     rate=0.05,
    ...     dividend_yield=0.02,
    ...     volatility=0.2,
    ...     time_to_expiry=1.0,
    ...     option_type="call",
    ... )
    >>> row = delta_hedge(call, -1.0, "2025-01-15", [("2025-01-22", 103.0)]).rows[1]
    >>> row.date.isoformat(), row.spot, round(row.pnl, 4)
    ('2025-01-22', 103.0, -0.0083)
    """

    @property
    def date(self) -> datetime.date:
        """Date of the closing level.

        Returns
        -------
        datetime.date
            Opening trade date on the first row, then the close dates.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def spot(self) -> float:
        """Closing level of the underlying.

        Returns
        -------
        float
            Level in the units of the option's strike.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def option_value(self) -> float:
        """Black-Scholes value of one option unit at the close.

        Returns
        -------
        float
            Value per long option unit, in the currency of the spot.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def delta(self) -> float:
        """Spot delta of one option unit at the close.

        Returns
        -------
        float
            Delta per long option unit; zero on the expiry date.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def shares(self) -> float:
        """Units of the underlying held after rebalancing.

        Returns
        -------
        float
            ``-quantity * delta``; negative when short the underlying.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def cash(self) -> float:
        """Cash balance after rebalancing.

        Returns
        -------
        float
            Balance for the position; negative when borrowed.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def interest(self) -> float:
        """Interest on the previous cash balance.

        Returns
        -------
        float
            Amount since the previous date; negative on a borrowed balance.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def dividends(self) -> float:
        """Dividend yield on the shares held.

        Returns
        -------
        float
            Amount since the previous date.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def pnl(self) -> float:
        """P&L of option, shares and cash since the previous date.

        Returns
        -------
        float
            Position P&L; zero on the opening row.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def gamma_theta_pnl(self) -> float:
        """Estimate of the P&L from theta and gamma.

        Returns
        -------
        float
            Previous date's theta and gamma terms plus interest and dividends.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def cumulative_pnl(self) -> float:
        """P&L since the opening trade.

        Returns
        -------
        float
            Running sum of ``pnl``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """Serialize to compact JSON with the canonical field names.

        Returns
        -------
        str
            JSON accepted by ``from_json``.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @staticmethod
    def from_json(json: str) -> DeltaHedgeRow:
        """Deserialize from the JSON produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON object with the fields of this class.

        Returns
        -------
        DeltaHedgeRow
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or a field is missing, unknown or of the
            wrong type.

        Examples
        --------
        >>> from finstack_quant.models import DeltaHedgeRow, delta_hedge
        >>> call = dict(
        ...     spot=100.0,
        ...     strike=100.0,
        ...     rate=0.05,
        ...     dividend_yield=0.02,
        ...     volatility=0.2,
        ...     time_to_expiry=1.0,
        ...     option_type="call",
        ... )
        >>> value = delta_hedge(call, -1.0, "2025-01-15", [("2025-01-22", 103.0)]).rows[1]
        >>> DeltaHedgeRow.from_json(value.to_json()) == value
        True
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
            If serialization fails.
        """
        ...

class DeltaHedgeLedger(_FactoryOnly):
    """Daily accounting of an option position hedged with its underlying.

    Returned by :func:`delta_hedge`. On every row ``cash + shares * spot +
    quantity * option_value`` equals ``cumulative_pnl``. Immutable, compares by
    value, picklable.

    Examples
    --------
    >>> from finstack_quant.models import delta_hedge
    >>> call = dict(
    ...     spot=100.0,
    ...     strike=100.0,
    ...     rate=0.05,
    ...     dividend_yield=0.02,
    ...     volatility=0.2,
    ...     time_to_expiry=1.0,
    ...     option_type="call",
    ... )
    >>> ledger = delta_hedge(call, -1.0, "2025-01-15", [("2025-01-22", 103.0)])
    >>> ledger.quantity, len(ledger.rows)
    (-1.0, 2)
    >>> list(ledger.to_pandas().columns)[:4]
    ['date', 'spot', 'option_value', 'delta']
    """

    @property
    def plot(self) -> DeltaHedgeLedgerPlots:
        """
        Charts of this ledger.

        ``ledger.plot()`` compares each day's P&L with its gamma-theta estimate.
        See :class:`~finstack_quant.reporting.accessors.DeltaHedgeLedgerPlots`.

        Returns
        -------
        DeltaHedgeLedgerPlots
            Chart helper bound to this ledger.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def quantity(self) -> float:
        """Option units held.

        Returns
        -------
        float
            Positive for a long option position, negative for a short one.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rows(self) -> list[DeltaHedgeRow]:
        """Rows in date order.

        Returns
        -------
        list[DeltaHedgeRow]
            The opening trade, then one row per closing level.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Return the ledger as a :class:`~finstack_quant.core.table.ArrowTable`, one row per date.

        Returns
        -------
        ArrowTable
            Columns ``date, spot, option_value, delta, shares, cash, interest, dividends,
            pnl, gamma_theta_pnl, cumulative_pnl``.

        Raises
        ------
        ValueError
            If the table cannot be constructed.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Return the ledger as a ``pandas.DataFrame``, one row per date.

        Returns
        -------
        pandas.DataFrame
            Columns ``date, spot, option_value, delta, shares, cash, interest, dividends,
            pnl, gamma_theta_pnl, cumulative_pnl``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the table cannot be constructed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Return the ledger as a ``polars.DataFrame``, one row per date.

        Returns
        -------
        polars.DataFrame
            Columns ``date, spot, option_value, delta, shares, cash, interest, dividends,
            pnl, gamma_theta_pnl, cumulative_pnl``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the table cannot be constructed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Return the ledger as a ``pyarrow.Table``, one row per date.

        Returns
        -------
        pyarrow.Table
            Columns ``date, spot, option_value, delta, shares, cash, interest, dividends,
            pnl, gamma_theta_pnl, cumulative_pnl``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the table cannot be constructed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """Serialize to compact JSON with the canonical field names.

        Returns
        -------
        str
            JSON accepted by ``from_json``.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @staticmethod
    def from_json(json: str) -> DeltaHedgeLedger:
        """Deserialize from the JSON produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON object with the fields of this class.

        Returns
        -------
        DeltaHedgeLedger
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or a field is missing, unknown or of the
            wrong type.

        Examples
        --------
        >>> from finstack_quant.models import DeltaHedgeLedger, delta_hedge
        >>> call = dict(
        ...     spot=100.0,
        ...     strike=100.0,
        ...     rate=0.05,
        ...     dividend_yield=0.02,
        ...     volatility=0.2,
        ...     time_to_expiry=1.0,
        ...     option_type="call",
        ... )
        >>> value = delta_hedge(call, -1.0, "2025-01-15", [("2025-01-22", 103.0)])
        >>> DeltaHedgeLedger.from_json(value.to_json()) == value
        True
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
            If serialization fails.
        """
        ...

class ForwardGreeks(_FactoryOnly):
    """
    Undiscounted forward Greeks of a European option on a forward.

    Returned by :func:`black76_greeks` and :func:`bachelier_greeks`. ``delta``
    and ``gamma`` are with respect to the forward; ``vega`` is per unit (1.0)
    change in the model volatility (lognormal decimal for Black-76, absolute
    normal vol for Bachelier). Multiply by the discount factor for
    present-value sensitivities. Immutable, compares by value, picklable.

    Examples
    --------
    >>> from finstack_quant.models import black76_greeks
    >>> g = black76_greeks(100.0, 100.0, 0.2, 1.0, True)
    >>> assert abs(g.delta - 0.539827837277029) < 1e-12
    >>> g.to_series().index
    ['delta', 'gamma', 'vega']
    """

    @property
    def delta(self) -> float:
        """
        Delta to the forward, undiscounted.

        Returns
        -------
        float
            Change in the undiscounted premium per one-unit move in the forward.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def gamma(self) -> float:
        """
        Gamma to the forward, undiscounted.

        Returns
        -------
        float
            Change in *delta* per one-unit move in the forward.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def vega(self) -> float:
        """
        Vega per unit (1.0) change in the model volatility, undiscounted.

        Returns
        -------
        float
            Change in the undiscounted premium for a 1.0 increase in the model
            vol (lognormal decimal for Black-76, absolute normal vol for
            Bachelier).

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_series(self) -> LabeledSeries:
        """
        Return the Greeks as a named :class:`~finstack_quant.core.table.LabeledSeries`.

        Returns
        -------
        LabeledSeries
            Named ``"forward_greeks"`` with index name ``"greek"`` and labels
            ``delta, gamma, vega``.

        Raises
        ------
        ValueError
            If the series cannot be constructed.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Return the Greeks as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table with columns ``delta, gamma, vega``.

        Raises
        ------
        ValueError
            If the Arrow table cannot be constructed.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Return the Greeks as a single-row ``pandas.DataFrame`` (lazily imports ``pandas``).

        Returns
        -------
        pandas.DataFrame
            Single-row frame with columns ``delta, gamma, vega``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the DataFrame cannot be constructed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Return the Greeks as a single-row ``polars.DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            Single-row frame with columns ``delta, gamma, vega``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the DataFrame cannot be constructed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Return the Greeks as a single-row ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            Single-row table with columns ``delta, gamma, vega``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the table cannot be constructed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """
        Serialize to compact JSON with the canonical field names.

        Returns
        -------
        str
            JSON object with ``delta``, ``gamma`` and ``vega``. Does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ForwardGreeks:
        """
        Deserialize from the JSON produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON object with ``delta, gamma, vega``.

        Returns
        -------
        ForwardGreeks
            Reconstructed Greeks.

        Raises
        ------
        ValueError
            If a field is missing, unknown or non-finite, gamma or vega is nonpositive, or delta is zero or exceeds unit magnitude.

        Examples
        --------
        >>> from finstack_quant.models import ForwardGreeks, bachelier_greeks
        >>> g = bachelier_greeks(0.03, 0.03, 0.0075, 1.0, True)
        >>> ForwardGreeks.from_json(g.to_json()) == g
        True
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

class OptionCalculationResult(_FactoryOnly):
    """
    Price, volatility and Greeks of one :func:`option_calculation`.

    ``price`` and ``vol`` are both present whichever way the request
    solved: a price solve returns the supplied volatility, an implied-vol
    solve the supplied price. ``greeks`` are at ``vol``. Immutable,
    compares by value, picklable.

    Examples
    --------
    >>> from finstack_quant.models import option_calculation
    >>> model = {"kind": "black76", "forward": 100.0, "strike": 100.0, "expiry": 1.0, "is_call": True}
    >>> result = option_calculation({"model": model, "solve": {"kind": "price", "vol": 0.2}})
    >>> result.vol
    0.2
    >>> type(result.greeks).__name__
    'ForwardGreeks'
    """

    @property
    def price(self) -> float:
        """
        Option price per unit in the model's convention.

        Returns
        -------
        float
            Discounted price for Black-Scholes and undiscounted forward price for
            Black-76, shifted Black and Bachelier: computed for a price solve, the supplied price
            otherwise.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def vol(self) -> float:
        """
        Volatility the price and Greeks are at.

        Returns
        -------
        float
            The supplied vol for a price solve, the solved implied volatility
            otherwise: a decimal Black vol for Black-Scholes, Black-76 and shifted Black, an
            absolute normal vol in the forward's units for Bachelier.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def greeks(self) -> BsGreeks | ForwardGreeks | None:
        """
        Greeks at :attr:`vol`.

        Returns
        -------
        BsGreeks | ForwardGreeks | None
            The bundle is unavailable (None) at zero volatility or expiry.
            :class:`BsGreeks` for Black-Scholes, :class:`ForwardGreeks` for
            Black-76, shifted Black and Bachelier.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON with the canonical field names.

        Returns
        -------
        str
            JSON object with ``price``, ``vol`` and ``greeks`` (tagged
            by ``kind``: ``"black_scholes"`` or ``"forward"``). Does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> OptionCalculationResult:
        """
        Deserialize from the JSON produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON object with ``price``, ``vol`` and tagged ``greeks``.

        Returns
        -------
        OptionCalculationResult
            Reconstructed result.

        Raises
        ------
        ValueError
            If a field is missing, unknown or non-finite, price or volatility is negative, or the Greeks violate model constraints.

        Examples
        --------
        >>> from finstack_quant.models import OptionCalculationResult, option_calculation
        >>> model = {"kind": "bachelier", "forward": 0.03, "strike": 0.03, "expiry": 1.0, "is_call": True}
        >>> result = option_calculation({"model": model, "solve": {"kind": "price", "vol": 0.0075}})
        >>> OptionCalculationResult.from_json(result.to_json()) == result
        True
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

def option_calculation(request: OptionCalculation) -> OptionCalculationResult:
    """
    Price a closed-form option or invert its price, with Greeks at the resulting volatility.

    Parameters
    ----------
    request : OptionCalculation
        A dictionary with ``model`` and ``solve``. Set model ``kind`` to
        ``"black_scholes"`` with spot and continuously compounded decimal
        ``rate`` and ``div_yield``, or use a forward with ``"black76"``,
        ``"bachelier"`` or ``"shifted_black"`` (also supply ``shift``).
        Supply strike, expiry in years and ``is_call``. Spot theta uses
        ``theta_days_per_year``, default 365. Solve with
        ``{"kind": "price", "vol": v}`` or
        ``{"kind": "implied_vol", "price": p, "controls": controls}``.
        See :func:`implied_vol` for premium units and solver controls.

    Returns
    -------
    OptionCalculationResult
        Price, annual volatility and Greeks at that volatility, or no Greeks
        at zero time or volatility.

    Raises
    ------
    ValueError
        If the request is malformed or inputs violate the model or quote domain.
    RuntimeError
        If pricing or inversion cannot meet the numerical requirements.

    Examples
    --------
    >>> from finstack_quant.models import option_calculation
    >>> model = {
    ...     "kind": "black_scholes",
    ...     "spot": 100.0,
    ...     "strike": 100.0,
    ...     "rate": 0.05,
    ...     "div_yield": 0.0,
    ...     "expiry": 1.0,
    ...     "is_call": True,
    ... }
    >>> price = 10.450583572185565
    >>> controls = dict(max_vol=5.0, vol_tol=1e-13, max_iterations=100, price_abs_tol=0.0, price_rel_tol=1e-9)
    >>> solved = option_calculation({
    ...     "model": model,
    ...     "solve": {"kind": "implied_vol", "price": price, "controls": controls},
    ... })
    >>> assert abs(solved.vol - 0.2) < 1e-9
    """
    ...

def bs_price_many(
    market: OptionMarketParams | Mapping[str, Any],
    spots: float | Sequence[float] | npt.NDArray[np.float64] | pd.Series | None = None,
    strikes: float | Sequence[float] | npt.NDArray[np.float64] | pd.Series | None = None,
) -> npt.NDArray[np.float64]:
    """Price BSM options with paired spot and strike coordinates.

    Parameters
    ----------
    market : OptionMarketParams or Mapping[str, Any]
        Reference rates, carry, expiry, volatility and call or put direction.
    spots : float or array-like or None
        Positive spot quotes. A scalar or singleton broadcasts. None uses market.spot.
    strikes : float or array-like or None
        Positive strikes in the same quote units. None uses market.strike.

    Returns
    -------
    numpy.ndarray
        One float64 price per input pair in original order, in quote units.

    Raises
    ------
    TypeError
        If an axis is multidimensional or contains non-numeric values such as booleans or strings.
    ValueError
        If axes are empty, incompatible in length or contain invalid quotes.

    Examples
    --------
    >>> from finstack_quant.models import bs_price_many
    >>> market = dict(
    ...     spot=100.0,
    ...     strike=100.0,
    ...     rate=0.03,
    ...     volatility=0.2,
    ...     time_to_expiry=1.0,
    ...     dividend_yield=0.0,
    ...     option_type="call",
    ... )
    >>> bs_price_many(market, spots=[90.0, 100.0, 110.0]).shape
    (3,)
    """
    ...

def bs_greeks_many(
    market: OptionMarketParams | Mapping[str, Any],
    spots: float | Sequence[float] | npt.NDArray[np.float64] | pd.Series | None = None,
    strikes: float | Sequence[float] | npt.NDArray[np.float64] | pd.Series | None = None,
    theta_days_per_year: float = 365.0,
) -> list[BsGreeks | None]:
    """Compute BSM Greeks for paired spot and strike coordinates.

    Parameters
    ----------
    market : OptionMarketParams or Mapping[str, Any]
        Reference rates, carry, expiry, volatility and call or put direction.
    spots : float or array-like or None
        Positive spot quotes. A scalar or singleton broadcasts. None uses market.spot.
    strikes : float or array-like or None
        Positive strikes in spot quote units. None uses market.strike.
    theta_days_per_year : float
        Positive divisor for converting annual theta to theta per calendar day.

    Returns
    -------
    list[BsGreeks | None]
        The bundle is unavailable (None) at zero volatility or expiry.
        One result per pair in the supplied order. Vega and both rhos are per
        percentage point (0.01 absolute change). Theta is per day.

    Raises
    ------
    TypeError
        If an axis is multidimensional or contains non-numeric values such as booleans or strings.
    ValueError
        If the axes cannot be paired or a Greek input fails validation.

    Examples
    --------
    >>> from finstack_quant.models import bs_greeks_many
    >>> market = dict(
    ...     spot=100.0,
    ...     strike=100.0,
    ...     rate=0.03,
    ...     volatility=0.2,
    ...     time_to_expiry=1.0,
    ...     dividend_yield=0.0,
    ...     option_type="call",
    ... )
    >>> len(bs_greeks_many(market, strikes=[90.0, 100.0]))
    2
    """
    ...

def delta_hedge(
    market: OptionMarketParams | Mapping[str, Any],
    quantity: float,
    as_of: datetime.date | str,
    closes: Sequence[tuple[datetime.date | str, float]],
) -> DeltaHedgeLedger:
    """Run a delta hedge of an option through dated closing levels.

    The position trades at its Black-Scholes value on ``as_of`` and holds
    ``-quantity * delta`` units of the underlying, both financed in one cash
    account. At each close the previous cash balance earns simple interest at
    the option's rate, the shares earn the dividend yield, the option is
    revalued with the elapsed days (ACT/365F) off its life, and the shares are
    rebalanced at that close. Volatility, rate and dividend yield stay at their
    opening values and trading is free.

    Parameters
    ----------
    market : OptionMarketParams or Mapping[str, Any]
        Inputs of one option unit on ``as_of``: spot and strike in the same
        units, continuous annual decimal rate and dividend yield, positive
        annual decimal volatility, and a positive life in years counted
        ACT/365F.
    quantity : float
        Option units held, nonzero: positive for a long position, negative for
        a short one.
    as_of : datetime.date or str
        Opening trade date, on which the underlying is at ``market.spot``.
    closes : Sequence[tuple[datetime.date or str, float]]
        Date and closing level of the underlying, after ``as_of`` in strictly
        increasing date order and none past the option's expiry. A close on the
        expiry date values the option at its payoff and closes the hedge.

    Returns
    -------
    DeltaHedgeLedger
        The opening trade and one row per close, with interest, dividends, P&L
        and the P&L estimated from the previous date's theta and gamma.

    Raises
    ------
    ValueError
        If the market is invalid, the quantity is zero, there are no closes, a
        date is out of order or past expiry, or a level is not positive.
    TypeError
        If a date or level has the wrong type.

    Examples
    --------
    >>> from finstack_quant.models import delta_hedge
    >>> call = dict(
    ...     spot=100.0,
    ...     strike=100.0,
    ...     rate=0.05,
    ...     dividend_yield=0.02,
    ...     volatility=0.2,
    ...     time_to_expiry=1.0,
    ...     option_type="call",
    ... )
    >>> ledger = delta_hedge(call, -1.0, "2025-01-15", [("2025-01-22", 103.0)])
    >>> [round(row.cash, 2) for row in ledger.rows]
    [-49.46, -55.12]
    """
    ...

def bs_price(market: OptionMarketParams | dict[str, Any]) -> float:
    """Price a vanilla European option with Black-Scholes or Garman-Kohlhagen.

    Parameters
    ----------
    market : OptionMarketParams | dict[str, Any]
        Typed market inputs or their canonical dictionary. Spot and
        strike share units; the domestic risk-free rate and dividend yield or
        foreign rate use continuous annual decimal rates. Volatility is an
        annualized decimal and expiry is in years. The payoff direction is
        ``"call"`` or ``"put"``.

    Returns
    -------
    float
        Price per unit of underlying, in the same units as spot. Zero expiry
        gives the intrinsic value, and zero volatility gives the discounted
        deterministic payoff.

    Raises
    ------
    TypeError
        If market has an incompatible Python type.
    ValueError
        If fields are missing or invalid, or a discounted leg or price is
        non-finite.

    Examples
    --------
    >>> from finstack_quant.models import OptionMarketParams, bs_price
    >>> market = OptionMarketParams(
    ...     spot=100.0,
    ...     strike=100.0,
    ...     rate=0.05,
    ...     dividend_yield=0.0,
    ...     volatility=0.20,
    ...     time_to_expiry=1.0,
    ...     option_type="call",
    ... )
    >>> assert abs(bs_price(market) - 10.450583572185577) < 1e-10
    """
    ...

def vanilla_expiry_payoff(spot: float, strike: float, is_call: bool) -> float:
    """
    Vanilla option payoff at expiry: ``max(±(spot - strike), 0)``.

    Parameters
    ----------
    spot : float
        Underlying level at expiry, in the same price units as ``strike``.
        Must be finite and non-negative; zero spot is allowed.
    strike : float
        Exercise price; must be finite and strictly positive.
    is_call : bool
        ``True`` for a call (``max(spot - strike, 0)``), ``False`` for a put
        (``max(strike - spot, 0)``).

    Returns
    -------
    float
        Undiscounted expiry payoff in the same units as ``spot`` and ``strike``.

    Raises
    ------
    ValueError
        If ``spot`` is non-finite or negative, or ``strike`` is non-finite or
        not strictly positive.

    Examples
    --------
    >>> from finstack_quant.models import vanilla_expiry_payoff
    >>> vanilla_expiry_payoff(110.0, 100.0, True)
    10.0
    """
    ...

def vanilla_expiry_payoff_curve(strike: float, is_call: bool) -> list[tuple[float, float]]:
    """
    Vanilla option expiry payoff across the canonical 21-point spot grid ``0.6K..1.4K``.

    Parameters
    ----------
    strike : float
        Exercise price; must be finite and strictly positive.
    is_call : bool
        ``True`` for a call (``max(spot - strike, 0)``), ``False`` for a put
        (``max(strike - spot, 0)``).

    Returns
    -------
    list[tuple[float, float]]
        Twenty-one ``(spot, payoff)`` pairs spanning ``0.6 * strike`` to
        ``1.4 * strike`` in steps of ``0.04 * strike``.

    Raises
    ------
    ValueError
        If ``strike`` is non-finite or not strictly positive.

    Examples
    --------
    >>> from finstack_quant.models import vanilla_expiry_payoff_curve
    >>> curve = vanilla_expiry_payoff_curve(100.0, True)
    >>> len(curve), curve[0], curve[-1]
    (21, (60.0, 0.0), (140.0, 40.0))
    """
    ...

def bs_greeks(
    market: OptionMarketParams | dict[str, Any],
    theta_days_per_year: float = 365.0,
) -> BsGreeks | None:
    """
    Black-Scholes / Garman-Kohlhagen Greeks as a typed :class:`BsGreeks`.

    ``vega``, ``rho_r`` and ``rho_q`` are per percentage point (0.01 absolute
    change in volatility or rate). ``theta`` is per day
    using the ``theta_days_per_year`` day-count denominator (ACT/365 by default).

    Parameters
    ----------
    market : dict
        Typed option market or its dictionary.
        Every key is required: ``spot`` and ``strike`` (float, the same price
        units); ``rate`` (continuously compounded risk-free rate, decimal);
        ``dividend_yield`` (continuous dividend, borrow or foreign yield,
        decimal); ``volatility`` (annualized lognormal volatility, decimal);
        ``time_to_expiry`` (years); ``option_type`` (``"call"`` or ``"put"``).
        ``volatility`` and ``time_to_expiry`` must be non-negative.
    theta_days_per_year : float, default 365.0
        Day-count denominator for theta scaling.

    Returns
    -------
    BsGreeks | None
        The bundle is unavailable (None) at zero volatility or expiry.
        Typed Greeks with ``to_series()`` / ``to_arrow()`` / ``to_pandas()`` / ``to_polars()`` exits.

    Raises
    ------
    ValueError
        If ``market`` has an unknown or missing key or a wrongly typed value; any numeric input is non-finite; ``spot`` or
        ``strike`` is non-positive; ``volatility``, ``time_to_expiry``, or
        ``theta_days_per_year`` is outside its domain; or a computed Greek is
        non-finite.

    Examples
    --------
    >>> from finstack_quant.models import bs_greeks
    >>> market = {
    ...     "spot": 100.0,
    ...     "strike": 100.0,
    ...     "rate": 0.05,
    ...     "dividend_yield": 0.0,
    ...     "volatility": 0.2,
    ...     "time_to_expiry": 1.0,
    ...     "option_type": "call",
    ... }
    >>> greeks = bs_greeks(market)
    >>> assert abs(greeks.delta - 0.636830651175619) < 1e-12
    >>> assert abs(greeks.rho_r - 0.5323248154537634) < 1e-12

    Sources
    -------
    - Black-Scholes (1973): see docs/REFERENCES.md#black-scholes-1973
    - Merton (1973): see docs/REFERENCES.md#merton-1973
    - Garman-Kohlhagen (1983): see docs/REFERENCES.md#garman-kohlhagen-1983

    """
    ...

def implied_vol(model: OptionModel, price: float, controls: IvControls) -> float:
    """Infer annualized volatility and verify the fitted premium.

    Parameters
    ----------
    model : OptionModel
        Model terms as a dictionary tagged by ``kind``. For ``"black_scholes"``
        supply ``spot``, ``rate`` and ``div_yield`` as continuous decimal rates.
        For ``"black76"``, ``"shifted_black"`` and ``"bachelier"`` supply
        ``forward``. Shifted Black also takes a ``shift`` in forward units.
        All models need ``strike``, positive ``expiry`` in years and ``is_call``.
    price : float
        Nonnegative premium per unit, discounted for Black-Scholes and
        undiscounted for all forward models.
    controls : IvControls
        Supply the positive upper volatility bound ``max_vol``, positive
        volatility tolerance ``vol_tol`` and positive integer ``max_iterations``.
        Premium tolerances ``price_abs_tol`` (premium units) and ``price_rel_tol``
        (fraction) must be nonnegative with at least one positive. The search
        stops on ``vol_tol`` and the result must then reprice within
        ``price_abs_tol + price_rel_tol * price``; since the repricing error is
        about ``vega * vol_tol``, choose ``vol_tol`` below that premium
        tolerance divided by vega or the replay raises ``RuntimeError``.

    Returns
    -------
    float
        Annualized volatility in absolute forward units for Bachelier and
        decimal units for the Black models.

    Raises
    ------
    ValueError
        If the model, premium or controls are invalid.
    RuntimeError
        If the solver cannot resolve the premium within the requested tolerances.

    Examples
    --------
    >>> from finstack_quant.models import implied_vol
    >>> model = dict(kind="black76", forward=100.0, strike=100.0, expiry=1.0, is_call=True)
    >>> controls = dict(max_vol=5.0, vol_tol=1e-13, max_iterations=100, price_abs_tol=0.0, price_rel_tol=1e-9)
    >>> assert abs(implied_vol(model, 7.9655674554058, controls) - 0.2) < 1e-9
    """
    ...

def black76_price(forward: float, strike: float, vol: float, expiry: float, is_call: bool) -> float:
    """Price a European option on a forward under Black-76.

    Parameters
    ----------
    forward : float
        Positive finite forward price or rate at expiry.
    strike : float
        Positive strike expressed in forward units.
    vol : float
        Nonnegative annual lognormal volatility as a decimal.
    expiry : float
        Finite nonnegative time to expiry in years.
    is_call : bool
        True for a call, False for a put.

    Returns
    -------
    float
        Undiscounted premium in forward units, equal to intrinsic value
        at zero expiry or volatility.

    Raises
    ------
    ValueError
        If input values are non-finite or outside their model domains.
    RuntimeError
        If the premium cannot be represented.

    Examples
    --------
    >>> from finstack_quant.models import black76_price
    >>> assert abs(black76_price(100.0, 100.0, 0.2, 1.0, True) - 7.9655674554058) < 1e-12
    """
    ...

def black76_greeks(
    forward: float,
    strike: float,
    vol: float,
    expiry: float,
    is_call: bool,
) -> ForwardGreeks | None:
    """
    Black-76 undiscounted forward Greeks as a :class:`ForwardGreeks`.

    ``delta`` / ``gamma`` are with respect to the forward; ``vega`` is per
    unit (1.0) change in ``vol``. Multiply by the discount factor for
    present-value sensitivities.

    Parameters
    ----------
    forward : float
        Forward price or rate at expiry.
    strike : float
        Strike in the same units as ``forward``.
    vol : float
        Annualized lognormal (Black) volatility, decimal; non-negative.
    expiry : float
        Time to expiry in years; non-negative.
    is_call : bool
        ``True`` for a call, ``False`` for a put (only ``delta`` differs).

    Returns
    -------
    ForwardGreeks | None
        The bundle is unavailable (None) at zero volatility or expiry.
        ``delta``, ``gamma`` and ``vega`` (per unit vol), undiscounted.

    Raises
    ------
    ValueError
        If an input is non-finite, ``forward`` or ``strike`` is not positive,
        ``vol`` or ``expiry`` is negative, or a Greek is non-finite.

    Examples
    --------
    >>> from finstack_quant.models import black76_greeks
    >>> assert abs(black76_greeks(100.0, 100.0, 0.2, 1.0, True).delta - 0.539827837277029) < 1e-12

    Sources
    -------
    - Black (1976): see docs/REFERENCES.md#black-1976
    """
    ...

def bachelier_price(
    forward: float,
    strike: float,
    normal_vol: float,
    expiry: float,
    is_call: bool,
) -> float:
    """
    Bachelier (normal-model) undiscounted per-unit price of a European option.

    Parameters
    ----------
    forward : float
        Forward price or rate at expiry (may be negative).
    strike : float
        Strike in the same units as ``forward``.
    normal_vol : float
        Annualized **absolute** (normal) volatility in the units of
        ``forward`` (``0.0075`` = 75 bp on decimal rates).
    expiry : float
        Time to expiry in years; non-negative.
    is_call : bool
        ``True`` for a call (payer), ``False`` for a put (receiver).

    Returns
    -------
    float
        Undiscounted per-unit option value in the units of ``forward``.

    Raises
    ------
    ValueError
        If an input is non-finite, ``normal_vol`` or ``expiry`` is negative, or
        the price is non-finite.

    Examples
    --------
    >>> from finstack_quant.models import bachelier_price
    >>> assert abs(bachelier_price(0.03, 0.03, 0.0075, 1.0, True) - 0.0029920671030107455) < 1e-12

    Sources
    -------
    - Bachelier (1900): see docs/REFERENCES.md#bachelier-1900
    """
    ...

def bachelier_greeks(
    forward: float,
    strike: float,
    normal_vol: float,
    expiry: float,
    is_call: bool,
) -> ForwardGreeks | None:
    """
    Bachelier (normal-model) undiscounted forward Greeks as a :class:`ForwardGreeks`.

    ``vega`` is per unit (1.0) change in ``normal_vol`` (absolute units).

    Parameters
    ----------
    forward : float
        Forward price or rate at expiry (may be negative).
    strike : float
        Strike in the same units as ``forward``.
    normal_vol : float
        Annualized absolute (normal) volatility in the units of ``forward``;
        non-negative.
    expiry : float
        Time to expiry in years; non-negative.
    is_call : bool
        ``True`` for a call, ``False`` for a put (only ``delta`` differs).

    Returns
    -------
    ForwardGreeks | None
        The bundle is unavailable (None) at zero volatility or expiry.
        ``delta``, ``gamma`` and ``vega`` (per unit normal vol), undiscounted.

    Raises
    ------
    ValueError
        If an input is non-finite, ``normal_vol`` or ``expiry`` is negative, or
        a Greek is non-finite.

    Examples
    --------
    >>> from finstack_quant.models import bachelier_greeks
    >>> assert abs(bachelier_greeks(0.03, 0.03, 0.0075, 1.0, True).delta - 0.5) < 1e-12

    Sources
    -------
    - Bachelier (1900): see docs/REFERENCES.md#bachelier-1900
    """
    ...

def black_shifted_price(
    forward: float,
    strike: float,
    vol: float,
    expiry: float,
    shift: float,
    is_call: bool,
) -> float:
    """
    Shifted (displaced) Black undiscounted per-unit price for negative-rate markets.

    Prices ``Black(forward + shift, strike + shift, vol, expiry)``.

    Parameters
    ----------
    forward : float
        Forward rate at expiry (decimal; may be negative).
    strike : float
        Strike (decimal, same units as ``forward``).
    vol : float
        Annualized shifted-lognormal volatility, decimal.
    expiry : float
        Time to expiry in years.
    shift : float
        Displacement added to forward and strike, in rate units (``0.03`` =
        3% shift); both shifted values must be positive.
    is_call : bool
        ``True`` for a call, ``False`` for a put.

    Returns
    -------
    float
        Undiscounted per-unit option value in the units of ``forward``.

    Raises
    ------
    ValueError
        If an input is non-finite, ``forward + shift`` or ``strike + shift`` is
        not positive, ``vol`` or ``expiry`` is negative, or the price is
        non-finite.

    Examples
    --------
    >>> from finstack_quant.models import black_shifted_price
    >>> assert abs(black_shifted_price(-0.005, -0.005, 0.25, 1.0, 0.03, True) - 0.0024869112415056406) < 1e-12
    """
    ...

def black_shifted_greeks(
    forward: float, strike: float, vol: float, expiry: float, shift: float, is_call: bool
) -> ForwardGreeks | None:
    """Evaluate undiscounted forward sensitivities under shifted Black.

    Parameters
    ----------
    forward : float
        Forward rate or price. The shifted forward must be positive.
    strike : float
        Strike in forward units. The shifted strike must be positive.
    vol : float
        Nonnegative annualized shifted-lognormal volatility in decimal units.
    expiry : float
        Nonnegative time to expiry in years.
    shift : float
        Finite displacement added to both forward and strike in forward units.
    is_call : bool
        True for a call, False for a put.

    Returns
    -------
    ForwardGreeks or None
        Forward delta and gamma plus vega per unit volatility. Zero expiry
        or volatility gives None.

    Raises
    ------
    ValueError
        If an input is non-finite or outside the shifted model domain.
    RuntimeError
        If the Greek bundle cannot be represented.

    Examples
    --------
    >>> from finstack_quant.models import black_shifted_greeks
    >>> greeks = black_shifted_greeks(-0.005, -0.005, 0.25, 1.0, 0.03, True)
    >>> assert abs(greeks.vega - 0.009895942173618739) < 1e-12
    """
    ...

class HestonParams:
    """Validated stochastic variance dynamics for Fourier and Monte Carlo pricing.

    Examples
    --------
    >>> from finstack_quant.models import HestonParams
    >>> heston = HestonParams(v0=0.04, kappa=2.0, theta=0.04, vol_of_vol=0.3, rho=-0.7)
    >>> heston.satisfies_feller()
    True
    """

    def __init__(self, *, v0: float, kappa: float, theta: float, vol_of_vol: float, rho: float) -> None:
        """Construct Heston variance dynamics with finite inputs.

        Parameters
        ----------
        v0 : float
            Non-negative opening instantaneous variance in squared-volatility units.
        kappa : float
            Positive annual mean-reversion speed of variance.
        theta : float
            Positive long-run variance in squared-volatility units.
        vol_of_vol : float
            Non-negative annualized volatility of the variance process. Zero selects deterministic variance.
        rho : float
            Spot/variance Brownian shock correlation in the open interval (-1, 1).

        Raises
        ------
        ValueError
            If any input is non-finite or outside its domain.
        """

    @property
    def v0(self) -> float:
        """Opening instantaneous variance in squared-volatility units.

        Returns
        -------
        float
            Opening instantaneous variance in squared-volatility units.

        Notes
        -----
        This accessor does not raise.
        """

    @property
    def kappa(self) -> float:
        """Mean-reversion speed of the variance process per year.

        Returns
        -------
        float
            Mean-reversion speed of the variance process per year.

        Notes
        -----
        This accessor does not raise.
        """

    @property
    def theta(self) -> float:
        """Long-run variance in squared-volatility units.

        Returns
        -------
        float
            Long-run variance in squared-volatility units.

        Notes
        -----
        This accessor does not raise.
        """

    @property
    def vol_of_vol(self) -> float:
        """Annualized volatility of the instantaneous variance process.

        Returns
        -------
        float
            Annualized volatility of the instantaneous variance process.

        Notes
        -----
        This accessor does not raise.
        """

    @property
    def rho(self) -> float:
        """Instantaneous correlation of spot and variance shocks in (-1, 1).

        Returns
        -------
        float
            Instantaneous correlation of spot and variance shocks in (-1, 1).

        Notes
        -----
        This accessor does not raise.
        """

    def satisfies_feller(self) -> bool:
        """Check whether twice the speed times long-run variance covers vol-of-vol squared.

        Returns
        -------
        bool
            True at equality or when twice kappa times theta is greater.

        Notes
        -----
        This check does not raise.
        """

    def to_json(self) -> str:
        """Serialize the variance dynamics to canonical JSON text.

        Returns
        -------
        str
            Document with opening variance, speed, long-run variance, vol-of-vol and correlation.

        Raises
        ------
        ValueError
            If the native values cannot be serialized.
        """

    @staticmethod
    def from_json(json: str) -> HestonParams:
        """Restore validated variance dynamics using the canonical JSON schema.

        Parameters
        ----------
        json : str
            Structured JSON with all five dynamics parameters.

        Returns
        -------
        HestonParams
            Restored immutable parameters.

        Raises
        ------
        ValueError
            If the text is malformed or contains unknown, missing or invalid values.

        Examples
        --------
        >>> from finstack_quant.models import HestonParams
        >>> heston = HestonParams(v0=0.04, kappa=2.0, theta=0.04, vol_of_vol=0.3, rho=-0.7)
        >>> HestonParams.from_json(heston.to_json()) == heston
        True
        """

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct the Heston dynamics for pickle through canonical JSON.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound from_json method and the serialized variance parameters.

        Raises
        ------
        ValueError
            If the parameters cannot be serialized and restored.
        """

def heston_price(
    contract: OptionContractParams | dict[str, Any],
    heston: HestonParams | dict[str, Any],
) -> float:
    """Price a European option by Heston Fourier inversion.

    Parameters
    ----------
    contract : OptionContractParams or dict
        Option payoff, with positive spot and strike, finite annual continuously
        compounded rates, and nonnegative expiry in years. At expiry, the price
        equals the intrinsic payoff. The option_type field must be "call" or "put".
    heston : HestonParams or dict
        Validated variance parameters or their canonical structured form.

    Returns
    -------
    float
        Present value per unit of the underlying in the spot quote currency.

    Raises
    ------
    ValueError
        If a structured input is malformed or a model or contract term is invalid.
    RuntimeError
        If the price is unrepresentable, or Fourier inversion cannot resolve
        positive time value within the cumulative 1,048,576-node budget.
        This can occur for deep in-the-money and out-of-the-money options.

    Examples
    --------
    >>> from finstack_quant.models import HestonParams, OptionContractParams, heston_price
    >>> contract = OptionContractParams(
    ...     spot=100, strike=100, rate=0.05, dividend_yield=0.02, time_to_expiry=1, option_type="call"
    ... )
    >>> heston = HestonParams(v0=0.04, kappa=2.0, theta=0.04, vol_of_vol=0.3, rho=-0.7)
    >>> assert abs(heston_price(contract, heston) - 9.059506894704409) < 1e-8
    """
    ...

# Closed-form exotics

def barrier_option_price(
    market: OptionMarketParams | dict[str, Any],
    barrier: float,
    direction: Literal["up", "down"],
    knock: Literal["in", "out"],
) -> float:
    """
    Reiner-Rubinstein continuous-monitoring barrier option price.

    ``direction`` is ``"up"`` or ``"down"``; ``knock`` is ``"in"`` or ``"out"``.

    Parameters
    ----------
    market : dict
        Typed option market or its dictionary.
        Every key is required: ``spot`` and ``strike`` (float, the same price
        units); ``rate`` (continuously compounded risk-free rate, decimal);
        ``dividend_yield`` (continuous dividend, borrow or foreign yield,
        decimal); ``volatility`` (annualized lognormal volatility, decimal);
        ``time_to_expiry`` (years); ``option_type`` (``"call"`` or ``"put"``).
    barrier : float
        Continuously monitored barrier level, in the units of ``spot``.
    direction : str
        ``"up"`` or ``"down"``.
    knock : str
        ``"in"`` or ``"out"``.

    Returns
    -------
    float
        Per-unit barrier option price.

    Raises
    ------
    ValueError
        If ``market`` has an unknown or missing key or a wrongly typed value, ``direction`` is not ``"up"`` or ``"down"``,
        ``knock`` is not ``"in"`` or ``"out"``, or the formula produces a
        non-finite price.

    Examples
    --------
    >>> from finstack_quant.models import barrier_option_price
    >>> call = {
    ...     "spot": 100.0,
    ...     "strike": 100.0,
    ...     "rate": 0.05,
    ...     "dividend_yield": 0.0,
    ...     "volatility": 0.2,
    ...     "time_to_expiry": 1.0,
    ...     "option_type": "call",
    ... }
    >>> assert abs(barrier_option_price(call, 120.0, "up", "out") - 1.176065399650374) < 1e-10
    >>> put = barrier_option_price({**call, "option_type": "put"}, 80.0, "down", "out")
    >>> assert abs(put - 1.6210155090817708) < 1e-10

    Sources
    -------
    - Reiner-Rubinstein (1991): see docs/REFERENCES.md#reiner-rubinstein-1991

    """
    ...

def asian_option_price(params: AsianPriceParams | str) -> float:
    """Price a European call or put on an equally weighted discrete average.

    Geometric averaging uses the exact lognormal law. Arithmetic averaging
    keeps observed levels fixed and matches the first two moments of the
    remaining contribution to a lognormal law. This is an approximation
    when stochastic fixings span distinct times.

    Parameters
    ----------
    params : AsianPriceParams | str
        Dictionary or JSON object text with all eight keys required. Use a positive ``strike``,
        ``option_type`` of ``"call"`` or ``"put"``, ``averaging`` of ``"arithmetic"``
        or ``"geometric"``, and nonnegative annual decimal ``volatility``.
        Supply a nonnegative ``payment_time`` in years and an independent
        positive ``payment_df`` for that payment, which can exceed one.

        ``observed_fixings`` lists realized levels, which may be signed or zero for
        arithmetic averaging and must be positive for geometric averaging.
        ``projected_fixings`` lists dictionaries with a positive model-year
        ``time`` and a positive ``forward`` under the same pricing measure.
        Times must be nondecreasing and no later than payment. Equal times
        retain their separate weights and share one Brownian shock. Either
        list may be empty if the other contains a fixing. All numbers must
        be finite. Strike, observed levels and forwards share price units.

    Returns
    -------
    float
        Present value per unit in the strike currency, discounted once by
        ``payment_df``.

    Raises
    ------
    ValueError
        If JSON is malformed, a field is duplicated, missing, unknown or has an
        invalid type or value, or the fixing schedule violates the time or level
        constraints. Positional arrays cannot replace the request or a fixing row.
    RuntimeError
        If the price cannot be resolved in floating-point arithmetic.

    Examples
    --------
    >>> from finstack_quant.models import asian_option_price
    >>> asian_option_price({
    ...     "strike": 100.0,
    ...     "option_type": "call",
    ...     "averaging": "arithmetic",
    ...     "volatility": 0.0,
    ...     "payment_time": 1.5,
    ...     "payment_df": 0.875,
    ...     "observed_fixings": [90.0],
    ...     "projected_fixings": [{"time": 1.0, "forward": 126.0}],
    ... })
    7.0
    """
    ...

def lookback_option_price(
    market: OptionMarketParams | dict[str, Any],
    extremum: float,
    strike_type: Literal["fixed", "floating"] = "fixed",
) -> float:
    """
    Conze-Viswanathan lookback option price.

    For ``strike_type="floating"``, ``market["strike"]`` is ignored (but must
    be finite) and ``extremum`` is the observed min (call) / max (put) to date.

    Parameters
    ----------
    market : dict
        Typed option market or its dictionary.
        Every key is required: ``spot`` and ``strike`` (float, the same price
        units); ``rate`` (continuously compounded risk-free rate, decimal);
        ``dividend_yield`` (continuous dividend, borrow or foreign yield,
        decimal); ``volatility`` (annualized lognormal volatility, decimal);
        ``time_to_expiry`` (years); ``option_type`` (``"call"`` or ``"put"``).
    extremum : float
        Observed maximum for fixed calls or floating puts, minimum for fixed puts
        or floating calls, including current spot and in the same price units.
    strike_type : str, default "fixed"
        ``"fixed"`` or ``"floating"``.

    Returns
    -------
    float
        Per-unit lookback option price.

    Raises
    ------
    ValueError
        If ``market`` has an unknown or missing key or a wrongly typed value, ``strike_type`` is not ``"fixed"`` or
        ``"floating"``, the supplied maximum is below spot or minimum is above
        spot (also at expiry or zero volatility), or the formula produces a
        non-finite price.

    Examples
    --------
    >>> from finstack_quant.models import lookback_option_price
    >>> market = {
    ...     "spot": 100.0,
    ...     "strike": 100.0,
    ...     "rate": 0.05,
    ...     "dividend_yield": 0.0,
    ...     "volatility": 0.2,
    ...     "time_to_expiry": 1.0,
    ...     "option_type": "call",
    ... }
    >>> assert abs(lookback_option_price(market, 100.0) - 19.167625257332315) < 1e-10

    Sources
    -------
    - Conze-Viswanathan (1991): see docs/REFERENCES.md#conze-viswanathan-1991

    """
    ...

def quanto_option_price(
    market: OptionMarketParams | dict[str, Any],
    rate_foreign: float,
    vol_fx: float,
    correlation: float,
) -> float:
    """
    Price a quanto option per unit of the underlying at unit fixed conversion.

    Parameters
    ----------
    market : OptionMarketParams or dict
        Foreign asset inputs. Supply positive ``spot`` and ``strike`` in the
        same foreign currency units, ``rate`` (domestic continuously compounded
        decimal rate), ``dividend_yield`` (foreign continuous decimal yield),
        ``volatility`` (annual asset volatility as a decimal), ``time_to_expiry``
        in years and ``option_type`` (``"call"`` or ``"put"``).
    rate_foreign : float
        Foreign risk-free rate as a continuously compounded decimal.
    vol_fx : float
        Annual FX volatility as a nonnegative decimal.
    correlation : float
        Correlation of asset returns with returns on the FX quote in domestic
        currency per foreign unit, in ``[-1, 1]``.

    Returns
    -------
    float
        Foreign payoff per underlying unit, discounted at the domestic rate.
        Multiply once by the contractual fixed FX conversion and quantity for
        the position value in domestic currency.

    Raises
    ------
    ValueError
        If market fields are unknown, missing or invalid, FX inputs are
        outside their domains or the resulting premium is nonfinite.
    RuntimeError
        If the drift, strike comparison or positive premium cannot be resolved.

    Examples
    --------
    >>> from finstack_quant.models import quanto_option_price
    >>> market = {
    ...     "spot": 100.0,
    ...     "strike": 100.0,
    ...     "rate": 0.05,
    ...     "dividend_yield": 0.01,
    ...     "volatility": 0.2,
    ...     "time_to_expiry": 1.0,
    ...     "option_type": "call",
    ... }
    >>> assert abs(quanto_option_price(market, 0.02, 0.1, 0.3) - 7.784406889599719) < 1e-10

    Sources
    -------
    - Garman-Kohlhagen (1983): see docs/REFERENCES.md#garman-kohlhagen-1983

    """
    ...
