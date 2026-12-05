"""Shared listed-future position and settlement terms."""

from datetime import date
from typing import Any, Literal, NotRequired, TypedDict, Unpack

from finstack_quant.core.currency import Currency
from finstack_quant._wire.valuations import ListedFutureSettlement

class ListedFutureTerms:
    """Standard position, price units and lifecycle terms for a listed future.

    Immutable: every term is readable through a property of the same name
    as its wire field, and the ``with_*`` methods return an edited copy.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import ListedFutureTerms
    >>> terms = ListedFutureTerms(2, 1000, "USD", 112.25, "2025-09-19", "2025-09-30", "long")
    >>> isinstance(terms.with_marks(113.0, None), ListedFutureTerms)
    True
    >>> (terms.contracts, terms.multiplier, terms.entry_price, terms.position)
    (2.0, 1000.0, 112.25, 'long')
    >>> terms.with_marks(113.0, None).quoted_price
    113.0
    """

    def __init__(
        self,
        contracts: float,
        multiplier: float,
        currency: Currency | str,
        entry_price: float,
        last_trading_date: date | str,
        settlement_date: date | str,
        position: Literal["long", "short"],
    ) -> None:
        """Create a cash-settled listed future position without supplied marks.

        Parameters
        ----------
        contracts : float
            Positive finite number of contracts. Fractional values are permitted.
        multiplier : float
            Positive value in settlement currency of one contract price point.
        currency : Currency or str
            Currency of variation margin and P&L.
        entry_price : float
            Finite trade fill in contract price points.
        last_trading_date : date or str
            Final exchange trading date as a date or ISO string.
        settlement_date : date or str
            Final settlement date, on or after the last trading date.
        position : str
            Direction, either "long" or "short".

        Raises
        ------
        ValueError
            If numbers, currency, direction, or the date ordering are invalid.
        """
        ...

    @property
    def contracts(self) -> float:
        """Number of exchange contracts in the position.

        Returns
        -------
        float
            Positive contract count; fractional values are permitted.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def multiplier(self) -> float:
        """Value of one full price point of one contract.

        Returns
        -------
        float
            Positive amount in the settlement currency per price point per contract.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def currency(self) -> Currency:
        """Currency in which variation margin and P&L are paid.

        Returns
        -------
        Currency
            The settlement currency.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def entry_price(self) -> float:
        """Trade fill price.

        Returns
        -------
        float
            Fill in contract price points, the units of the market mark.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def quoted_price(self) -> float | None:
        """Live exchange mark, when one was supplied.

        Returns
        -------
        float or None
            Mark in contract price points, or ``None`` when the position
            carries no live mark.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def settlement_price(self) -> float | None:
        """Official final settlement price, when one was supplied.

        Returns
        -------
        float or None
            Final settlement mark in contract price points, or ``None``
            before the contract has settled.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def last_trading_date(self) -> date:
        """Final date on which the contract trades.

        Returns
        -------
        datetime.date
            The last exchange trading date.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def settlement_date(self) -> date:
        """Date on which final settlement is completed.

        Returns
        -------
        datetime.date
            The final settlement date, on or after the last trading date.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def position(self) -> Literal["long", "short"]:
        """Direction of the position.

        Returns
        -------
        str
            ``"long"`` for the buyer of the contract, ``"short"`` for the seller.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def settlement(self) -> ListedFutureSettlement:
        """Final settlement policy of the contract.

        Returns
        -------
        ListedFutureSettlement
            ``{"type": "cash"}``, or ``{"type": "physical", "asset": ...,
            "quantity_per_contract": ...}`` for delivery of a named asset.

        Raises
        ------
        ValueError
            If the stored policy cannot be converted to its dict form.
        """
        ...

    def with_contracts(self, contracts: float) -> ListedFutureTerms:
        """Change the number of exchange contracts on an independent copy.

        Parameters
        ----------
        contracts : float
            Number of contracts. Must be positive and finite.

        Returns
        -------
        ListedFutureTerms
            Independent position with the same pricing and lifecycle basis.

        Raises
        ------
        ValueError
            If the requested contract count is invalid.
        """
        ...

    def with_marks(self, quoted_price: float | None, settlement_price: float | None) -> ListedFutureTerms:
        """Replace the observed marks on an independent copy.

        Parameters
        ----------
        quoted_price : float or None
            Optional live exchange mark in contract price points.
        settlement_price : float or None
            Optional official final settlement mark in contract price points.

        Returns
        -------
        ListedFutureTerms
            Independent terms with both marks set or cleared.

        Raises
        ------
        ValueError
            If a supplied mark is nonfinite.
        """
        ...

    def with_settlement(self, settlement: ListedFutureSettlement) -> ListedFutureTerms:
        """Replace the contract's final settlement policy on a copy.

        Parameters
        ----------
        settlement : ListedFutureSettlement
            Cash settlement, or physical delivery of a named asset with a
            positive finite quantity per exchange contract.

        Returns
        -------
        ListedFutureTerms
            Independent terms with the selected policy.

        Raises
        ------
        ValueError
            If the settlement shape or physical asset and quantity are invalid.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize the exact position terms for pickle reconstruction.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable with the native position JSON argument.

        Raises
        ------
        ValueError
            If the terms cannot be serialized.
        """
        ...

    def to_json(self) -> str:
        """Serialize the position and lifecycle terms to canonical JSON.

        Returns
        -------
        str
            JSON document suitable for a listed instrument or wire interchange.

        Raises
        ------
        ValueError
            If serialization of the stored terms fails.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ListedFutureTerms:
        """Load and validate listed future terms from canonical JSON.

        Parameters
        ----------
        json : str
            Serialized native terms with contract units and ISO settlement dates.

        Returns
        -------
        ListedFutureTerms
            Validated native terms.

        Raises
        ------
        ValueError
            If the document is malformed or the position or lifecycle terms are invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import ListedFutureTerms
        >>> terms = ListedFutureTerms(2, 1000, "USD", 112.25, "2025-09-19", "2025-09-30", "long")
        >>> ListedFutureTerms.from_json(terms.to_json()).to_json() == terms.to_json()
        True
        """
        ...

class FutureOptionFields(TypedDict):
    """Wire fields for the shared contractual option-on-future terms.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.valuations.instruments import FutureOptionTerms
    >>> json.loads(FutureOptionTerms.example().to_json())["contracts"] > 0
    True
    """

    underlying: str
    futures_price: float
    strike: float
    contracts: float
    multiplier: float
    currency: Currency | str
    option_type: Literal["call", "put"]
    exercise_style: Literal["european", "american"]
    expiry: date | str
    settlement: dict[str, object]
    model: Literal["black76", "normal"]
    premium_style: Literal["premium_paid", "futures_style"]
    day_count: str
    discount_curve_id: str
    option_reference_price: NotRequired[float | None]
    underlying_price_change_per_bp: NotRequired[float | None]
    position: NotRequired[Literal["long", "short"]]
    exercise: NotRequired[dict[str, object] | None]

class FutureOptionTerms:
    """Contract and mark conventions shared by options on listed futures.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.valuations.instruments import FutureOptionTerms
    >>> json.loads(FutureOptionTerms.example().to_json())["contracts"] > 0
    True
    """

    @staticmethod
    def from_json(json: str) -> FutureOptionTerms:
        """Restore futures-option terms from its canonical JSON.

        Parameters
        ----------
        json : str
            Canonical JSON document produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        FutureOptionTerms
            The restored value with its original fields and units.

        Raises
        ------
        ValueError
            If the document is malformed or violates the wire contract.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.valuations.instruments import FutureOptionTerms
        >>> terms = FutureOptionTerms.example()
        >>> json.loads(FutureOptionTerms.from_json(terms.to_json()).to_json()) == json.loads(terms.to_json())
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize futures-option terms to its canonical JSON document.

        Returns
        -------
        str
            Compact JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Supply the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and the encoded arguments it accepts.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __init__(self, **fields: Unpack[FutureOptionFields]) -> None:
        """Validate and store the native futures-option terms.

        Parameters
        ----------
        fields : FutureOptionFields
            Underlying identifier, futures price and strike in contract points,
            positive contract count and settlement-currency multiplier, ISO
            currency, payoff and exercise style, expiry and settlement dates,
            quotation model, premium convention, day count and discount curve.
            Futures-style margin requires a reference option price in option
            points. Optional rate mapping is price points per upward basis point.
            Omitted position is long. Exercise records the official futures
            mark and date when the option has expired or already exercised.

        Raises
        ------
        ValueError
            If any required contract term is missing or an option lifecycle,
            model, quantity, price or settlement field is invalid.
        """
        ...

    @staticmethod
    def example() -> FutureOptionTerms:
        """Construct the native example of an option contract on a future.

        Returns
        -------
        FutureOptionTerms
            Example with explicit model, premium and settlement conventions.

        Raises
        ------
        ValueError
            If the bundled native example cannot be validated.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.valuations.instruments import FutureOptionTerms
        >>> json.loads(FutureOptionTerms.example().to_json())["strike"] > 0
        True
        """
        ...
