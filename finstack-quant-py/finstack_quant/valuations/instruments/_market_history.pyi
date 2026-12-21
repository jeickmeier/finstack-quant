"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/market_history.rs``."""

from __future__ import annotations

import datetime
from collections.abc import Mapping, Sequence
from typing import Any, Literal

import pandas as pd

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.currency import Currency

class RiskFactorType(_FactoryOnly):
    """
    One market risk factor a historical VaR scenario shifts.

    Build one with a factory: a discount or forward zero rate at a tenor, a
    credit spread at a tenor, an equity spot, an FX spot or an implied
    volatility point. The value is the Rust ``RiskFactorType``; its wire form
    is the tagged object ``{"type": ..., ...}``.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import RiskFactorType
    >>> RiskFactorType.equity_spot("SPX") == RiskFactorType.equity_spot("SPX")
    True
    """

    @staticmethod
    def discount_rate(curve_id: str, tenor_years: float, grid_years: Sequence[float]) -> RiskFactorType:
        """
        Zero rate of a discount curve at one tenor.

        This constructor does not raise; the inputs are validated when the
        history is used.

        Parameters
        ----------
        curve_id : str
            Discount curve identifier in the market.
        tenor_years : float
            Tenor of the shifted point in years on the curve's time axis.
        grid_years : Sequence[float]
            Strictly increasing positive tenors, in years, of the triangular
            key-rate grid the shift is spread on; must contain ``tenor_years``
            exactly. Checked when the history is used.

        Returns
        -------
        RiskFactorType
            The ``discount_rate`` factor.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RiskFactorType
        >>> import json
        >>> json.loads(RiskFactorType.discount_rate("USD-OIS", 5.0, [2.0, 5.0, 10.0]).to_json())["type"]
        'discount_rate'
        """
        ...

    @staticmethod
    def forward_rate(curve_id: str, tenor_years: float, grid_years: Sequence[float]) -> RiskFactorType:
        """
        Rate of a forward (projection) curve at one tenor.

        This constructor does not raise; the inputs are validated when the
        history is used.

        Parameters
        ----------
        curve_id : str
            Forward curve identifier in the market.
        tenor_years : float
            Tenor of the shifted point in years.
        grid_years : Sequence[float]
            Strictly increasing positive tenors, in years, of the key-rate grid;
            must contain ``tenor_years`` exactly.

        Returns
        -------
        RiskFactorType
            The ``forward_rate`` factor.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RiskFactorType
        >>> import json
        >>> json.loads(RiskFactorType.forward_rate("USD-SOFR-3M", 2.0, [1.0, 2.0, 5.0]).to_json())["type"]
        'forward_rate'
        """
        ...

    @staticmethod
    def credit_spread(curve_id: str, tenor_years: float) -> RiskFactorType:
        """
        Credit spread of a hazard curve at one tenor.

        This constructor does not raise; the inputs are validated when the
        history is used.

        Parameters
        ----------
        curve_id : str
            Hazard curve identifier in the market.
        tenor_years : float
            Tenor of the shifted spread in years.

        Returns
        -------
        RiskFactorType
            The ``credit_spread`` factor.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RiskFactorType
        >>> import json
        >>> json.loads(RiskFactorType.credit_spread("ACME-HZD", 5.0).to_json())["curve_id"]
        'ACME-HZD'
        """
        ...

    @staticmethod
    def equity_spot(ticker: str) -> RiskFactorType:
        """
        An equity spot price held in the market under ``ticker``.

        This constructor does not raise; the inputs are validated when the
        history is used.

        Parameters
        ----------
        ticker : str
            Equity price identifier in the market.

        Returns
        -------
        RiskFactorType
            The ``equity_spot`` factor.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RiskFactorType
        >>> import json
        >>> json.loads(RiskFactorType.equity_spot("SPX-SPOT").to_json())
        {'type': 'equity_spot', 'ticker': 'SPX-SPOT'}
        """
        ...

    @staticmethod
    def fx_spot(base: Currency | str, quote: Currency | str) -> RiskFactorType:
        """
        An FX spot rate, quote currency per one unit of base currency.

        Parameters
        ----------
        base : Currency | str
            Base currency or ISO code.
        quote : Currency | str
            Quote currency or ISO code.

        Returns
        -------
        RiskFactorType
            The ``fx_spot`` factor.

        Raises
        ------
        ValueError
            If a currency code is unknown.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RiskFactorType
        >>> import json
        >>> json.loads(RiskFactorType.fx_spot("EUR", "USD").to_json())
        {'type': 'fx_spot', 'base': 'EUR', 'quote': 'USD'}
        """
        ...

    @staticmethod
    def implied_vol(vol_surface_id: str, expiry_years: float, strike: float) -> RiskFactorType:
        """
        Implied volatility of a surface at one expiry and strike.

        This constructor does not raise; the inputs are validated when the
        history is used.

        Parameters
        ----------
        vol_surface_id : str
            Volatility surface identifier in the market.
        expiry_years : float
            Expiry in years.
        strike : float
            Strike in the surface's own strike units.

        Returns
        -------
        RiskFactorType
            The ``implied_vol`` factor.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RiskFactorType
        >>> import json
        >>> json.loads(RiskFactorType.implied_vol("SPX-VOL", 1.0, 5000.0).to_json())["type"]
        'implied_vol'
        """
        ...

    @staticmethod
    def from_json(json: str) -> RiskFactorType:
        """
        Load a factor from its canonical JSON.

        Parameters
        ----------
        json : str
            Tagged ``RiskFactorType`` JSON.

        Returns
        -------
        RiskFactorType
            The decoded factor.

        Raises
        ------
        ValueError
            If the JSON is malformed or names an unknown factor type.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RiskFactorType
        >>> RiskFactorType.from_json('{"type": "equity_spot", "ticker": "X"}') == RiskFactorType.equity_spot("X")
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize the factor to canonical JSON.

        Returns
        -------
        str
            Tagged ``RiskFactorType`` JSON.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the JSON round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str: ...

class RiskFactorShift:
    """
    One risk factor's move in a historical scenario.

    Parameters
    ----------
    factor : RiskFactorType
        The factor that moves.
    shift : float
        Its move relative to the base market: decimal for rates and spreads
        (``0.0015`` = 15 bp), relative for spots (``-0.025`` = -2.5%),
        absolute volatility points for implied vols.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import RiskFactorShift, RiskFactorType
    >>> RiskFactorShift(RiskFactorType.equity_spot("SPX-SPOT"), -0.02).shift
    -0.02
    """

    def __init__(self, factor: RiskFactorType, shift: float) -> None:
        """
        Pair a factor with its move.

        Parameters
        ----------
        factor : RiskFactorType
            The factor that moves.
        shift : float
            Move relative to the base market: decimal for rates and spreads,
            relative for spots, absolute volatility points for implied vols.

        Raises
        ------
        TypeError
            If ``factor`` is not a :class:`RiskFactorType`.
        """
        ...

    @property
    def factor(self) -> RiskFactorType:
        """
        The factor that moves.

        Returns
        -------
        RiskFactorType
            The shifted factor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def shift(self) -> float:
        """
        The factor's move relative to the base market.

        Returns
        -------
        float
            Decimal rate or spread move, relative spot move or absolute vol points.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @staticmethod
    def from_json(json: str) -> RiskFactorShift:
        """
        Load a shift from its canonical JSON.

        Parameters
        ----------
        json : str
            ``RiskFactorShift`` JSON with ``factor`` and ``shift``.

        Returns
        -------
        RiskFactorShift
            The decoded shift.

        Raises
        ------
        ValueError
            If the JSON is malformed.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RiskFactorShift
        >>> RiskFactorShift.from_json('{"factor": {"type": "equity_spot", "ticker": "X"}, "shift": 0.01}').shift
        0.01
        """
        ...

    def to_json(self) -> str:
        """
        Serialize the shift to canonical JSON.

        Returns
        -------
        str
            ``RiskFactorShift`` JSON.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the JSON round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str: ...

class MarketScenario:
    """
    One historical day: the risk-factor shifts observed on that date.

    Parameters
    ----------
    date : datetime.date | datetime.datetime | pd.Timestamp | str
        Historical date the shifts were observed on.
    shifts : Sequence[RiskFactorShift]
        The factors' moves that day relative to the base market.
    unshifted_hazard_policies : Mapping[str, {"frozen_intensity", "refit_original_quotes"}] | None, optional
        For a calibrated hazard curve whose discount dependency moves while
        its credit quotes do not: hold its intensity or refit it to its
        original quotes, keyed by hazard curve id. ``None`` gives none, and a
        scenario that needs one then fails when used.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import MarketScenario, RiskFactorShift, RiskFactorType
    >>> day = MarketScenario("2025-01-14", [RiskFactorShift(RiskFactorType.equity_spot("SPX-SPOT"), -0.01)])
    >>> (str(day.date), len(day.shifts))
    ('2025-01-14', 1)
    """

    def __init__(
        self,
        date: datetime.date | datetime.datetime | pd.Timestamp | str,
        shifts: Sequence[RiskFactorShift],
        *,
        unshifted_hazard_policies: Mapping[str, Literal["frozen_intensity", "refit_original_quotes"]] | None = None,
    ) -> None:
        """
        Date a set of risk-factor shifts.

        Parameters
        ----------
        date : datetime.date | datetime.datetime | pd.Timestamp | str
            Historical date the shifts were observed on.
        shifts : Sequence[RiskFactorShift]
            The factors' moves that day relative to the base market.
        unshifted_hazard_policies : Mapping[str, {"frozen_intensity", "refit_original_quotes"}] | None, optional
            Treatment of calibrated hazard curves whose discount dependency
            moves while their quotes do not, keyed by hazard curve id.

        Raises
        ------
        TypeError
            If ``date`` is not date-like or a shift is not a :class:`RiskFactorShift`.
        ValueError
            If a hazard policy label is unknown.
        """
        ...

    @property
    def date(self) -> datetime.date:
        """
        Historical date of the shifts.

        Returns
        -------
        datetime.date
            Observation date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def shifts(self) -> list[RiskFactorShift]:
        """
        The factors' moves that day.

        Returns
        -------
        list[RiskFactorShift]
            Shifts in input order.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @staticmethod
    def from_json(json: str) -> MarketScenario:
        """
        Load a scenario from its canonical JSON.

        Parameters
        ----------
        json : str
            ``MarketScenario`` JSON with ``date`` and ``shifts``.

        Returns
        -------
        MarketScenario
            The decoded scenario.

        Raises
        ------
        ValueError
            If the JSON is malformed.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import MarketScenario
        >>> len(MarketScenario.from_json('{"date": "2025-01-14", "shifts": []}').shifts)
        0
        """
        ...

    def to_json(self) -> str:
        """
        Serialize the scenario to canonical JSON.

        Returns
        -------
        str
            ``MarketScenario`` JSON.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the JSON round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str: ...
