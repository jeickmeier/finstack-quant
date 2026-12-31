"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/var.rs``."""

from __future__ import annotations

from collections.abc import Sequence
import datetime
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.valuations.instruments._instrument_input import _InstrumentInput
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import VarResultPlots
from finstack_quant.valuations.instruments._pricing import MarketHistory
from finstack_quant._wire.valuations import VarConfig

def calculate_var(
    instruments: Sequence[_InstrumentInput],
    market: MarketContext,
    history: MarketHistory | dict[str, Any],
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    config: VarConfig,
    model: str | None = None,
) -> VarResult:
    """
    Historical VaR and expected shortfall of a list of instruments.

    Mirrors Rust ``pricer::calculate_var``: every
    instrument is repriced under every ``history`` scenario, the per-scenario
    P&Ls are summed across instruments in reporting currency, VaR is read as
    the signed R type-7 linear-interpolated quantile at ``1 - confidence_level``,
    and expected shortfall is the signed mean of exactly the lowest
    ``1 - confidence_level`` empirical probability mass (no zero clipping on
    all-gain distributions). Unlike summing the per-instrument ``hvar`` metric,
    offsetting positions diversify. Quote-recalibrated shocks (credit spreads)
    use the same recalibration provider as :func:`price_instrument`.

    Parameters
    ----------
    instruments : Sequence[_InstrumentInput]
        Typed instruments or ``finstack_quant.instrument/1`` envelopes. An
        empty list requires an explicit ``reporting_currency`` on ``config``
        and validated ``history`` scenarios, yielding zero P&L per scenario
        (or ``None`` tails when ``history`` has zero scenarios).
    market : MarketContext
        Unshocked base market every scenario perturbs.
    history : MarketHistory | dict[str, Any]
        Historical risk-factor shifts; a non-empty portfolio needs at least
        one scenario.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Valuation date for the base and every scenario revaluation.
    config : VarConfig
        Required Rust ``VarConfig`` mapping with explicit ``confidence_level``
        (decimal strictly in ``(0.5, 1)``), explicit ``method``
        (``"full_revaluation"`` or ``"taylor_approximation"``), optional
        ``reporting_currency`` (required for mixed-currency or empty
        portfolios), required ``taylor_step`` in ``(0, 1]`` when ``method`` is
        ``"taylor_approximation"``, and optional ``allow_vol_edge_stencil``.
    model : str | None, default None
        ``None`` or ``"default"`` (each instrument's canonical pricing path) or
        one model key from :func:`list_models` applied to every instrument.

    Returns
    -------
    VarResult
        Signed VaR and expected shortfall (``None`` only when the distribution
        is empty), tail mass in observation units, and sorted P&L distribution.

    Raises
    ------
    TypeError
        If an ``instruments`` entry is not a typed instrument or an envelope dict.
    ValueError
        If an instrument, ``config``, ``history`` or ``model`` is invalid, the
        confidence level is outside ``(0.5, 1)``, a required ``config`` field
        or ``taylor_step`` is missing, a scenario violates cutoffs or duplicates
        a coordinate or FX pair, a non-empty portfolio has no scenarios, or a
        mixed-currency or empty portfolio has no ``reporting_currency``.
    KeyError
        If a curve, surface or price an instrument needs is missing.
    RuntimeError
        If a scenario revaluation fails numerically.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.dates import StubKind
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.core.types import Rate
    >>> from finstack_quant.valuations import calculate_var
    >>> from finstack_quant.valuations.instruments import Bond, MarketHistory
    >>> as_of = datetime.date(2024, 1, 2)
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    >>> def bond(id):
    ...     return Bond.fixed(
    ...         id, Money(1e6, Currency("USD")), Rate(0.05), as_of, datetime.date(2029, 1, 2), StubKind.NONE, "USD-OIS"
    ...     )
    >>> shift = lambda s: [
    ...     {
    ...         "factor": {
    ...             "type": "discount_rate",
    ...             "curve_id": "USD-OIS",
    ...             "tenor_years": 5.0,
    ...             "grid_years": [3.0, 5.0, 7.0],
    ...         },
    ...         "shift": s,
    ...     }
    ... ]
    >>> history = MarketHistory(
    ...     as_of,
    ...     [{"date": "2023-12-29", "shifts": shift(0.0010)}, {"date": "2023-12-28", "shifts": shift(-0.0005)}],
    ... )
    >>> config = {"confidence_level": 0.95, "method": "full_revaluation"}
    >>> one = calculate_var([bond("A")], market, history, as_of, config)
    >>> two = calculate_var([bond("A"), bond("B")], market, history, as_of, config)
    >>> (two.num_scenarios, one.var < 0, abs(two.var - 2 * one.var) < 1e-6)
    (2, True, True)
    """
    ...

class VarResult(_FactoryOnly):
    """
    Historical VaR / expected shortfall with its P&L distribution.

    Typed wrapper of the Rust ``VarResult`` returned by
    :func:`calculate_var`. VaR and ES follow the P&L sign: losses
    are negative, and ``expected_shortfall <= var``.

    Examples
    --------
    >>> from finstack_quant.valuations import VarResult
    >>> result = VarResult.from_json(
    ...     '{"var": -8.0, "expected_shortfall": -12.0, "pnl_distribution": [-12.0, 4.0],'
    ...     ' "num_scenarios": 2, "confidence_level": 0.75, "tail_mass": 0.5}'
    ... )
    >>> (result.var, list(result.to_pandas()["pnl"]))
    (-8.0, [-12.0, 4.0])
    """

    @property
    def plot(self) -> VarResultPlots:
        """
        Charts of this VaR result.

        ``risk.plot(currency=...)`` draws the scenario P&L with VaR and expected
        shortfall.
        See :class:`~finstack_quant.reporting.accessors.VarResultPlots`.

        Returns
        -------
        VarResultPlots
            Chart helper bound to this VaR result.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def var(self) -> float | None:
        """
        Signed Value-at-Risk at ``confidence_level``, or ``None`` for an empty distribution.

        Returns
        -------
        float | None
            Signed R-7 P&L quantile at ``1 - confidence_level`` without zero
            clipping, or ``None`` when ``num_scenarios == 0``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def expected_shortfall(self) -> float | None:
        """
        Signed Expected Shortfall at ``confidence_level``, or ``None`` for an empty distribution.

        Returns
        -------
        float | None
            Mean signed P&L over the lowest ``1 - confidence_level`` empirical
            probability mass without zero clipping, or ``None`` when ``num_scenarios == 0``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def pnl_distribution(self) -> list[float]:
        """
        Portfolio P&L per scenario.

        Returns
        -------
        list[float]
            Values sorted ascending (worst first).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def num_scenarios(self) -> int:
        """
        Number of scenarios in the distribution.

        Returns
        -------
        int
            The scenario count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def confidence_level(self) -> float:
        """
        Confidence level used.

        Returns
        -------
        float
            Decimal confidence strictly in ``(0.5, 1)`` (``0.95`` = 95%).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def tail_mass(self) -> float:
        """
        Selected lower-tail mass ``(1 - confidence_level) * num_scenarios``.

        Returns
        -------
        float
            Observation-equivalent tail mass (``0.0`` when ``num_scenarios == 0``).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def scenario_pnls(self) -> list[dict[str, Any]]:
        """
        Scenario P&Ls in original chronological input order.

        Returns
        -------
        list[dict[str, Any]]
            Plain wire dicts with ``index``, optional ``id``, ISO ``date``,
            and signed reporting-currency ``pnl``. Empty when constructed from
            a distribution without scenario rows.

        Raises
        ------
        ValueError
            If the stored scenario rows cannot be converted to Python objects.
        """
        ...
    @property
    def provenance(self) -> dict[str, Any] | None:
        """
        Request provenance recorded when this result was computed.

        Returns
        -------
        dict[str, Any] | None
            Plain wire dict with ``as_of``, ``reporting_currency``, ``method``,
            optional ``taylor_step``, and ``allow_vol_edge_stencil``, or
            ``None`` when constructed from a bare distribution.

        Raises
        ------
        ValueError
            If the stored provenance cannot be converted to Python objects.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """
        The P&L distribution as a one-column :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Column ``pnl`` (``float64``), one row per scenario, worst first.

        Raises
        ------
        ValueError
            If the table cannot be constructed.
        """
        ...
    def to_pandas(self) -> pd.DataFrame:
        """
        The P&L distribution as a one-column pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            Column ``pnl`` (``float64``), one row per scenario, worst first.

        Raises
        ------
        ImportError
            If pandas is not installed.
        """
        ...
    def to_polars(self) -> pl.DataFrame:
        """
        The P&L distribution as a one-column Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            Column ``pnl`` (``Float64``), one row per scenario, worst first.

        Raises
        ------
        ImportError
            If polars is not installed.
        """
        ...
    def to_pyarrow(self) -> Any:
        """
        The P&L distribution as a one-column ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Column ``pnl`` (``float64``), one row per scenario, worst first.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        """
        ...
    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @staticmethod
    def from_json(json: str) -> VarResult:
        """
        Deserialize a result from the JSON produced by :meth:`VarResult.to_json`.

        Parameters
        ----------
        json : str
            Serialized ``VarResult``.

        Returns
        -------
        VarResult
            The parsed result.

        Raises
        ------
        ValueError
            If ``json`` is malformed, misses a field or carries an unknown one.

        Examples
        --------
        >>> from finstack_quant.valuations import VarResult
        >>> text = (
        ...     '{"var": null, "expected_shortfall": null, "pnl_distribution": [],'
        ...     ' "num_scenarios": 0, "confidence_level": 0.75, "tail_mass": 0.0}'
        ... )
        >>> VarResult.from_json(text).confidence_level
        0.75
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to compact JSON (the WASM ``calculateVar`` object).

        Returns
        -------
        str
            The result JSON.

        Raises
        ------
        ValueError
            If the result cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...
