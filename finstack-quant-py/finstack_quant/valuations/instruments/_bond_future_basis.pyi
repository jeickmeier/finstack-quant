"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/bond_future_basis.rs``."""

from __future__ import annotations

import datetime
from typing import Any, Literal
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.table import ArrowTable
from finstack_quant.valuations.instruments._bond import Bond
from finstack_quant.valuations.instruments._bond_future import BondFuture

class BondFutureBasisRow(_FactoryOnly):
    """
    Delivery economics of one deliverable bond: a row of a :class:`BondFutureBasis`.

    Every price is in points per 100 face of the bond.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import BondFutureBasisRow
    >>> row = BondFutureBasisRow.from_json(
    ...     '{"bond_id": "91282CHT1", "clean_price": 96.75, "dirty_price": 98.366, "conversion_factor": 0.8698,'
    ...     ' "invoice_price": 96.73, "gross_basis": 0.42, "carry": -0.043, "net_basis": 0.463,'
    ...     ' "implied_repo": 0.0164, "is_ctd": true}'
    ... )
    >>> row.bond_id, row.conversion_factor, row.implied_repo, row.is_ctd
    ('91282CHT1', 0.8698, 0.0164, True)
    """

    @staticmethod
    def from_json(json: str) -> BondFutureBasisRow:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            JSON-encoded ``BondFutureBasisRow`` (the shape ``to_json`` writes).

        Returns
        -------
        BondFutureBasisRow
            The decoded value.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import BondFutureBasisRow
        >>> try:
        ...     BondFutureBasisRow.from_json("{}")
        ... except ValueError:
        ...     print("rejected")
        rejected
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the JSON shape ``from_json`` accepts.

        Returns
        -------
        str
            The row as canonical JSON.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            :meth:`from_json` and the ``to_json`` text.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str:
        """
        Return ``repr(self)``.

        Returns
        -------
        str
            A one-line summary of the row.
        """
        ...

    @property
    def bond_id(self) -> str:
        """
        Identifier of the deliverable bond.

        Returns
        -------
        str
            The bond's id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def clean_price(self) -> float:
        """
        Clean price on the bond's settlement date.

        The bond's quote, or its model price without one.

        Returns
        -------
        float
            Points per 100 face.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def dirty_price(self) -> float:
        """
        :attr:`clean_price` plus accrued interest on the settlement date.

        Returns
        -------
        float
            Points per 100 face.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def conversion_factor(self) -> float:
        """
        Conversion factor of the bond for the contract.

        Returns
        -------
        float
            The factor, a pure number.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def invoice_price(self) -> float:
        """
        Cash the seller receives for delivering the bond.

        Futures price times :attr:`conversion_factor`, plus accrued interest on the
        delivery date.

        Returns
        -------
        float
            Points per 100 face.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def gross_basis(self) -> float:
        """
        :attr:`clean_price` less futures price times :attr:`conversion_factor`.

        Returns
        -------
        float
            Points per 100 face.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def carry(self) -> float:
        """
        Coupon income less financing cost of holding the bond to delivery.

        Measured on the future's financing curve: :attr:`clean_price` less the forward
        clean price.

        Returns
        -------
        float
            Points per 100 face; negative when financing costs more than the coupons.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def net_basis(self) -> float:
        """
        :attr:`gross_basis` less :attr:`carry`.

        What delivering this bond costs after financing. Zero for the cheapest bond
        at the model futures price.

        Returns
        -------
        float
            Points per 100 face, valued on the delivery date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def implied_repo(self) -> float | None:
        """
        Implied repo rate: the financing rate at which buying and delivering breaks even.

        Returns
        -------
        float | None
            Simple annual rate as a decimal on the contract's repo day count, or ``None``
            when delivery is not after the bond's settlement date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def is_ctd(self) -> bool:
        """
        Whether this is the cheapest bond to deliver.

        Returns
        -------
        bool
            ``True`` on exactly one row of a report.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

class BondFutureBasis(_FactoryOnly):
    """
    Every deliverable of a bond future at one futures price, with the cheapest marked.

    Returned by :func:`bond_future_basis`.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import BondFutureBasis
    >>> basis = BondFutureBasis.from_json(
    ...     '{"instrument_id": "TYU5", "as_of": "2025-07-15", "delivery_date": "2025-09-22",'
    ...     ' "futures_price": 110.75, "ctd_bond_id": "91282CHT1", "rows": []}'
    ... )
    >>> basis.futures_price, basis.ctd_bond_id, basis.rows
    (110.75, '91282CHT1', [])
    >>> basis.as_of.isoformat(), basis.delivery_date.isoformat()
    ('2025-07-15', '2025-09-22')
    """

    @staticmethod
    def from_json(json: str) -> BondFutureBasis:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            JSON-encoded ``BondFutureBasis`` (the shape ``to_json`` writes).

        Returns
        -------
        BondFutureBasis
            The decoded value.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import BondFutureBasis
        >>> try:
        ...     BondFutureBasis.from_json("{}")
        ... except ValueError:
        ...     print("rejected")
        rejected
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the JSON shape ``from_json`` accepts.

        Returns
        -------
        str
            The report as canonical JSON.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            :meth:`from_json` and the ``to_json`` text.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str:
        """
        Return ``repr(self)``.

        Returns
        -------
        str
            A one-line summary of the report.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        The rows as an :class:`~finstack_quant.core.table.ArrowTable`, in basket order.

        Columns: ``bond_id``, ``clean_price``, ``dirty_price``,
        ``conversion_factor``, ``invoice_price``, ``gross_basis``, ``carry``,
        ``net_basis``, ``implied_repo`` and ``is_ctd``.

        Returns
        -------
        ArrowTable
            One row per deliverable.

        Raises
        ------
        ValueError
            If the table cannot be constructed.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        The rows as a pandas ``DataFrame``, in basket order.

        Columns: ``bond_id``, ``clean_price``, ``dirty_price``,
        ``conversion_factor``, ``invoice_price``, ``gross_basis``, ``carry``,
        ``net_basis``, ``implied_repo`` and ``is_ctd``. A missing implied repo rate
        is ``NaN``.

        Returns
        -------
        pd.DataFrame
            One row per deliverable.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the table cannot be converted.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        The rows as a Polars ``DataFrame``, in basket order.

        Returns
        -------
        pl.DataFrame
            One row per deliverable.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the table cannot be converted.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        The rows as a ``pyarrow.Table``, in basket order.

        Returns
        -------
        pyarrow.Table
            One row per deliverable.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the table cannot be converted.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @property
    def instrument_id(self) -> str:
        """
        Identifier of the future.

        Returns
        -------
        str
            The future's id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def as_of(self) -> datetime.date:
        """
        Valuation date the report was requested at.

        Returns
        -------
        datetime.date
            The valuation date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def delivery_date(self) -> datetime.date:
        """
        Delivery date every row is carried to.

        Returns
        -------
        datetime.date
            The first delivery date, or :attr:`as_of` once the delivery window is open.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def futures_price(self) -> float:
        """
        Futures price the rows are measured at.

        Returns
        -------
        float
            Points per 100 face: the quoted or official settlement price, or the model
            price without one.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ctd_bond_id(self) -> str:
        """
        Identifier of the cheapest bond to deliver.

        Returns
        -------
        str
            The bond's id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def rows(self) -> list[BondFutureBasisRow]:
        """
        One row per deliverable, in basket order.

        Returns
        -------
        list[BondFutureBasisRow]
            The rows.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

def bond_future_basis(future: BondFuture, market: MarketContext, as_of: datetime.date | str) -> BondFutureBasis:
    """
    Basis, carry and implied repo rate of every deliverable, with the cheapest marked.

    The cheapest bond to deliver has the highest implied repo rate ``r``, the market
    convention: ``dirty * (1 + r*t) = invoice + sum(coupon_j * (1 + r*t_j))``, with
    ``t`` the time from the bond's settlement date to delivery and ``t_j`` the time
    from coupon ``j`` to delivery, on the future's repo day count. Coupons received
    before delivery are reinvested at the implied repo rate itself.

    Parameters
    ----------
    future : BondFuture
        Future whose basket is ranked. Its quoted or official price is used when it
        has one, otherwise the model price.
    market : MarketContext
        Market with the curves of every deliverable bond and the financing curve.
    as_of : datetime.date | str
        Valuation date, either a date-like object or an ISO 8601 string. Each bond
        settles on its own convention.

    Returns
    -------
    BondFutureBasis
        One row per deliverable in basket order, and the futures price used.

    Raises
    ------
    KeyError
        If a curve is missing.
    ValueError
        If ``as_of`` is not a date, or the contract has stopped trading and has no
        settlement price.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import BondFuture, bond_future_basis
    >>> as_of = datetime.date(2025, 7, 15)
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-TREASURY", as_of, 0.04, "act_365f"))
    >>> basis = bond_future_basis(BondFuture.example(), market, as_of)
    >>> [row.bond_id for row in basis.rows if row.is_ctd] == [basis.ctd_bond_id]
    True
    >>> cheapest = next(row for row in basis.rows if row.is_ctd)
    >>> abs(cheapest.net_basis) < 1e-9
    True
    """
    ...

def ust_conversion_factor(
    contract: Literal["ZT", "Z3N", "ZF", "ZN", "TN", "TWE", "ZB", "UB"],
    bond: Bond,
    delivery_month: datetime.date | str,
) -> float:
    """
    CME conversion factor of a U.S. Treasury security for one delivery month.

    The price per 1 of face at which the security yields 6% on the first day of the
    delivery month. The coupon is rounded to the nearest 1/8 of 1%, the time to
    maturity down to a month (``ZT``, ``Z3N``, ``ZF``) or a quarter (the others), and
    the factor to four decimals. For a listed contract the factor CME publishes is
    authoritative.

    Parameters
    ----------
    contract : Literal["ZT", "Z3N", "ZF", "ZN", "TN", "TWE", "ZB", "UB"]
        Product code of the futures contract.
    bond : Bond
        Security to deliver: a level fixed coupon paid twice a year, not callable or
        puttable. Its eligibility for the contract is not checked.
    delivery_month : datetime.date | str
        Any date in the delivery month, as a date-like object or an ISO 8601 string.

    Returns
    -------
    float
        The conversion factor, a pure number with four decimals.

    Raises
    ------
    ValueError
        If the product code is unknown, the bond is not a level semiannual
        fixed-coupon bond without exercise rights, or it matures by the first day of
        the delivery month.

    Examples
    --------
    CME's published example, the 3-3/4s of 15 November 2018 for December 2008:

    >>> import datetime
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import Bond, ust_conversion_factor
    >>> note = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .id("912828JR2")
    ...     .notional(Money(100_000, "USD"))
    ...     .issue_date(datetime.date(2008, 11, 15))
    ...     .maturity(datetime.date(2018, 11, 15))
    ...     .cashflow_spec({
    ...         "fixed": {
    ...             "coupon_type": "cash",
    ...             "rate": "0.0375",
    ...             "schedule": {
    ...                 "frequency": {"count": 6, "unit": "months"},
    ...                 "day_count": "act_act_isma",
    ...                 "business_day_convention": "following",
    ...                 "calendar_id": "usny",
    ...                 "stub": "short_front",
    ...                 "grid": "natural",
    ...                 "payment_lag_days": 0,
    ...                 "adjust_accrual_dates": False,
    ...             },
    ...         }
    ...     })
    ...     .build()
    ... )
    >>> ust_conversion_factor("ZN", note, datetime.date(2008, 12, 1))
    0.8357
    """
    ...

def delivery_invoice(
    future: BondFuture,
    bond_id: str,
    invoice_mark: float,
    delivered_face: float,
    delivery_date: datetime.date | str,
    market: MarketContext,
    as_of: datetime.date | str,
) -> dict[str, Any]:
    """
    Compute the contractual delivery invoice for an assigned deliverable bond.

    Parameters
    ----------
    future : BondFuture
        Bond future contract governing the delivery window and deliverable basket.
    bond_id : str
        Identifier of the assigned eligible bond in ``future.deliverable_basket``.
    invoice_mark : float
        Official futures settlement price in points per 100 face (strictly positive).
    delivered_face : float
        Face amount delivered in the bond's currency (strictly positive).
    delivery_date : datetime.date | str
        Actual delivery date within ``[delivery_start, terms.settlement_date]``.
    market : MarketContext
        Market context used to resolve the bond's cashflow schedule and accrued interest.
    as_of : datetime.date | str
        Valuation/information date for schedule resolution.

    Returns
    -------
    dict[str, Any]
        Serialized ``BondFutureDeliveryInvoice`` dictionary containing clean
        invoice, delivery accrued, dirty invoice, conversion factor, and metadata.

    Raises
    ------
    ValueError
        If ``bond_id`` is not in the basket, ``delivery_date`` lies outside the
        delivery window, numeric inputs are non-finite or non-positive, or
        accrual resolution fails.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import BondFuture, delivery_invoice
    >>> fut = BondFuture.example()
    >>> as_of = datetime.date(2025, 1, 15)
    >>> mkt = MarketContext().insert(DiscountCurve.flat(fut.discount_curve_id, as_of, 0.04, "act_365f"))
    >>> bond_id = fut.deliverable_basket[0]["bond"].id
    >>> inv = delivery_invoice(fut, bond_id, 110.0, 100_000.0, fut.delivery_start, mkt, as_of)
    >>> inv["total_invoice"] > 0.0
    True
    """
    ...
