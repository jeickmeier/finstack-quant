"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/sensitivity.rs``."""

from __future__ import annotations

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.models.factor import FactorDefinition, SensitivityMatrix

import datetime
from typing import Any, Literal
import pandas as pd
import polars as pl
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.table import ArrowTable
from finstack_quant.portfolio._container import Portfolio
from finstack_quant.reporting.accessors import FactorPnlProfilePlots
from finstack_quant._wire.factor import BumpSizeConfig, FactorCoordinate

# Factor Sensitivity

class FactorPnlProfile(_FactoryOnly):
    """
    P&L profile for one factor across a scenario grid.

    Each profile captures the hypothetical P&L for every position at each
    scenario shift, enabling non-linear (gamma, convexity) analysis.

    Construct via :func:`compute_pnl_profiles`.

    Examples
    --------
    >>> from finstack_quant.portfolio import FactorPnlProfile
    >>> profile = FactorPnlProfile.from_json(
    ...     '{"base_currency":"USD","factor_id":"USD_10Y","position_ids":["P1"],"shifts":[-1.0,0.0,1.0],'
    ...     '"bump_size":25.0,"bump_units":"rate_bp","coordinate":"rates_bp","position_pnls":[[-1.0],[0.0],[1.0]]}'
    ... )
    >>> profile.to_pandas()["P1"].tolist()
    [-1.0, 0.0, 1.0]
    >>> profile.to_pandas().index.tolist()
    [-25.0, 0.0, 25.0]
    >>> profile.bump_size, profile.bump_units
    (25.0, 'rate_bp')
    """

    @property
    def plot(self) -> FactorPnlProfilePlots:
        """
        Charts of this profile.

        ``profile.plot()`` traces each position's repriced P&L across one factor's
        shocks.
        See :class:`~finstack_quant.reporting.accessors.FactorPnlProfilePlots`.

        Returns
        -------
        FactorPnlProfilePlots
            Chart helper bound to this profile.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def base_currency(self) -> str:
        """
        ISO reporting currency of monetary entries.

        Returns
        -------
        str
            Three-letter currency code used for the calculation.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @staticmethod
    def from_json(json: str) -> FactorPnlProfile:
        """
        Parse from canonical JSON produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            Canonical payload.

        Returns
        -------
        FactorPnlProfile
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is malformed.

        Examples
        --------
        >>> from finstack_quant.portfolio import FactorPnlProfile
        >>> try:
        ...     FactorPnlProfile.from_json("{}")
        ... except ValueError:
        ...     print("missing fields")
        missing fields
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to canonical JSON.

        Returns
        -------
        str
            JSON accepted by :meth:`from_json`; also backs ``pickle``.

        Notes
        -----
        This method does not raise for a well-formed value.
        """
        ...

    @property
    def factor_id(self) -> str:
        """
        Identifier of the contributing risk factor in the model.

        Returns
        -------
        str
            Identifier of the contributing risk factor in the model.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def position_ids(self) -> list[str]:
        """
        Ordered position identifiers indexing the inner ``position_pnls`` axis.

        Returns
        -------
        list[str]
            Column labels used by :meth:`to_arrow`, :meth:`to_pandas`, :meth:`to_polars`, and :meth:`to_pyarrow`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def shifts(self) -> list[float]:
        """
        Scenario shift coordinates (bump-size multiples).

        Returns
        -------
        list[float]
            Scenario shift coordinates (bump-size multiples).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def bump_size(self) -> float:
        """
        Size of one shift unit, in :attr:`bump_units`.

        It is the factor's bump from the ``bump_config`` the profile was
        computed with (for example ``25.0`` for ``{"rates_bp": 25.0}``). The
        market move at a grid point is ``shift * bump_size``, the ``move``
        column of :meth:`to_pandas`.

        Returns
        -------
        float
            Finite, nonzero bump size in :attr:`bump_units`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def coordinate(self) -> FactorCoordinate:
        """Describe the economic move represented by one bump unit.

        Returns
        -------
        FactorCoordinate
            Distinguishes relative spot changes in percent from additive volatility points and names the basis-point curve family.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def bump_units(self) -> Literal["rate_bp", "percent", "fraction", "factor"]:
        """
        Units of :attr:`bump_size` and of every market move.

        Returns
        -------
        str
            ``"rate_bp"`` for rates and credit factors (basis points),
            ``"percent"`` for equity, commodity and FX spot factors (a
            relative move in percent), and the factor type's own units
            otherwise.

        Raises
        ------
        ValueError
            If the units have no text label, which a profile built by
            :func:`compute_pnl_profiles` or :meth:`from_json` does not cause.
        """
        ...

    @property
    def position_pnls(self) -> list[list[float]]:
        """
        Per-shift P&L vectors indexed as ``[shift_idx][position_idx]``.

        Returns
        -------
        list[list[float]]
            Per-shift P&L vectors indexed as ``[shift_idx][position_idx]``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export as an :class:`~finstack_quant.core.table.ArrowTable` with ``shift``,
        ``move`` and position columns.

        Returns
        -------
        ArrowTable
            Columns ``shift`` (bump multiples), ``move`` (the market move
            ``shift * bump_size`` in :attr:`bump_units`) and one column per
            entry of ``position_ids``.

        Raises
        ------
        ValueError
            If the table cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export as a pandas ``DataFrame`` indexed by the market move with positions as columns.

        Returns
        -------
        pd.DataFrame
            Indexed by ``move``, the market move ``shift * bump_size`` in
            :attr:`bump_units` (for example ``-100.0`` to ``100.0`` bp for nine
            points of a 25 bp rates bump); a ``shift`` column with the bump
            multiples, then one column per entry of ``position_ids``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export as a Polars ``DataFrame`` with ``shift``, ``move`` and position columns.

        Returns
        -------
        pl.DataFrame
            DataFrame with ``shift``, ``move`` (``shift * bump_size`` in
            :attr:`bump_units`) and one column per entry of ``position_ids``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export as a ``pyarrow.Table`` with ``shift``, ``move`` and position columns.

        Returns
        -------
        pyarrow.Table
            Table with ``shift``, ``move`` (``shift * bump_size`` in
            :attr:`bump_units`) and one column per entry of ``position_ids``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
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

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

def compute_factor_sensitivities(
    portfolio: Portfolio,
    factors: list[FactorDefinition] | list[dict[str, Any]] | pd.DataFrame,
    market: MarketContext,
    as_of: datetime.date | str,
    bump_config: BumpSizeConfig | None = None,
) -> SensitivityMatrix:
    """
    Compute the position-by-factor sensitivity matrix of a portfolio.

    Each cell is the central difference of the position's base-currency PV
    under an up and a down bump of the factor, weighted by the position's
    scale factor (``quantity``, or ``quantity / 100`` for percentage
    positions). Rows follow portfolio position order, columns follow
    ``factors``, and every value is in ``portfolio.base_currency``, converted
    with spot FX on each bumped market.

    Parameters
    ----------
    portfolio : Portfolio
        Built ``Portfolio``. Its positions are the rows and its
        ``base_currency`` is the reporting currency.
    factors : list | pandas.DataFrame
        ``FactorDefinition`` array as a list of typed definitions or dicts, or
        a records ``DataFrame``. Every factor must map to market data; credit
        hierarchy factors (``assignment_credit``) are
        rejected, use :meth:`FactorModel.compute_sensitivities` for them.
    market : MarketContext
        Market to bump, including the FX needed for cross-currency positions.
    as_of : datetime.date | str
        Valuation date for pricing and spot FX.
    bump_config : BumpSizeConfig | None, optional
        ``BumpSizeConfig`` as a dict. Specify each active bump in basis points for rates
        and credit, relative percent for equities, commodities and FX, or
        additive points for volatility. Credit ``curve_parallel`` and
        ``curve_bucketed`` shift native hazard rates (``hazard_bp``).
        ``credit_spread`` shocks CDS par spreads (``credit_bp``) and
        recalibrates the hazard curve from its stored recipe.

    Returns
    -------
    SensitivityMatrix
        Positions-by-factors delta matrix in ``portfolio.base_currency``.

    Raises
    ------
    TypeError
        If ``portfolio`` or ``market`` is not its typed class.
    PortfolioError
        A ``ValueError`` subclass raised if a factor is a credit hierarchy
        factor, a ``credit_spread`` target has no calibration recipe (a curve built
        from hazard knots has no par spreads to shock), or bump/PV validation
        fails.
    ValueError
        If the factors, bump configuration or date is malformed, a factor
        names no market object (an empty curve, ticker, surface or tenor-weight
        list), or a factor cannot be bumped or priced.
    KeyError
        If repricing requires market data or FX that is absent from ``market``.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, compute_factor_sensitivities
    >>> book = Portfolio.builder("book", "USD", "2025-01-15").build()
    >>> matrix = compute_factor_sensitivities(book, [], MarketContext(), "2025-01-15")
    >>> matrix.to_pandas().shape
    (0, 0)
    """
    ...

def compute_pnl_profiles(
    portfolio: Portfolio,
    factors: list[FactorDefinition] | list[dict[str, Any]] | pd.DataFrame,
    market: MarketContext,
    as_of: datetime.date | str,
    bump_config: BumpSizeConfig | None = None,
    n_points: int | None = None,
) -> list[FactorPnlProfile]:
    """
    Compute full-repricing scenario P&L profiles of a portfolio, one per factor.

    Each factor is shifted across a symmetric grid of multiples of its bump
    size. A profile row holds every position's scale-factor-weighted P&L in
    ``portfolio.base_currency``.

    Parameters
    ----------
    portfolio : Portfolio
        Built ``Portfolio``. Its positions are the profile columns and its
        ``base_currency`` is the reporting currency.
    factors : list | pandas.DataFrame
        ``FactorDefinition`` array, in returned profile order (same accepted
        forms and credit-hierarchy restriction as
        :func:`compute_factor_sensitivities`).
    market : MarketContext
        Market reused by every scenario.
    as_of : datetime.date | str
        Valuation date for pricing and spot FX.
    bump_config : BumpSizeConfig | None, optional
        ``BumpSizeConfig`` with explicit positive magnitudes per active factor. ``equity_pct`` also sizes commodity
        price moves (``5`` moves ``80`` to ``84``). A volatility point
        adds ``0.01`` to decimal volatility. Use the returned ``coordinate``
        to distinguish ``hazard_bp`` from the CDS quote unit ``credit_bp``.
    n_points : int, optional
        Odd number of scenario grid points in ``3..=1001``; ``None`` selects 5
        (shifts ``[-2, -1, 0, 1, 2]``).

    Returns
    -------
    list[FactorPnlProfile]
        One profile per factor, each containing scenario P&L for every position.

    Raises
    ------
    TypeError
        If ``portfolio`` or ``market`` is not its typed class.
    PortfolioError
        A ``ValueError`` subclass raised if a factor is a credit hierarchy
        factor; a ``credit_spread`` target has no calibration recipe; ``n_points``
        is less than ``3``, greater than ``1001``, or even; the grid's largest
        move reaches 100% of an equity spot or FX rate (``n_points // 2`` times
        the bump); or bump/PV validation fails.
    ValueError
        If the factors, bump configuration or date is malformed; a factor
        names no market object; or a factor cannot be bumped or priced.
    KeyError
        If repricing requires market data or FX that is absent from ``market``.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, compute_pnl_profiles
    >>> book = Portfolio.builder("book", "USD", "2025-01-15").build()
    >>> compute_pnl_profiles(book, [], MarketContext(), "2025-01-15")
    []
    """
    ...
