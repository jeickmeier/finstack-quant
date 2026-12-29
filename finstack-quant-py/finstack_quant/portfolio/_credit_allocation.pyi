"""Typed credit allocation review for the portfolio namespace."""

from __future__ import annotations

from collections.abc import Mapping
import datetime
from typing import Any

import pandas as pd
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.portfolio import (
    CreditAllocationSpec,
    CreditBook,
    CreditPolicies,
    CreditPoliciesSpec,
    CreditTicket,
)
from finstack_quant.core.table import ArrowTable

class CreditAllocation(_FactoryOnly):
    """The best single credit ticket against the expected profit of no trade.

    Returned by :func:`credit_allocation`. Amounts are in :attr:`base_currency`;
    returns and loss rates are decimal fractions over the horizon.
    :meth:`to_pandas` lists the selected ticket and the alternatives,
    :meth:`to_book_table` the book totals before and after the ticket, and
    :meth:`to_position_table` each facility's contribution and remaining room
    under the group caps.

    Examples
    --------
    >>> from finstack_quant.portfolio import credit_allocation
    >>> loan = {
    ...     "parent": "P",
    ...     "sector": "tech",
    ...     "rating": "BB",
    ...     "as_of": "2026-12-14",
    ...     "minimum_ticket": 0,
    ...     "commitment_ratio": 1,
    ...     "duration": 2,
    ...     "return_before_loss": 0.08,
    ...     "expected_loss": 0.01,
    ...     "stress_loss": 0.1,
    ...     "trade_cost": 0.001,
    ... }
    >>> limits = {
    ...     "cash_floor": 0,
    ...     "parent_cap": 0.1,
    ...     "sector_cap": 1,
    ...     "rating_cap": 1,
    ...     "turnover_cap": 1,
    ...     "loss_limit": 1_000_000,
    ...     "stress_limit": 950_000,
    ...     "committed_limit": 100_000_000,
    ...     "duration_limit": 10,
    ... }
    >>> result = credit_allocation({
    ...     "as_of": "2026-12-14",
    ...     "base_currency": "USD",
    ...     "horizon_months": 12,
    ...     "capital": 100_000_000,
    ...     "cash_return": 0.02,
    ...     "limits": limits,
    ...     "positions": [
    ...         {**loan, "id": "A", "funded": 8_000_000, "min_funded": 8_000_000, "max_funded": 8_000_000},
    ...         {**loan, "id": "B", "funded": 0, "min_funded": 0, "max_funded": 5_000_000},
    ...     ],
    ... })
    >>> (result.action, result.position_id, result.amount, result.binding_limits)
    ('buy', 'B', 1500000.0, ['stress_limit'])
    """

    @property
    def as_of(self) -> datetime.date:
        """
        Decision date, shared by every position.

        Returns
        -------
        datetime.date
            The review date of the input.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def base_currency(self) -> str:
        """
        ISO-4217 currency of every amount.

        Returns
        -------
        str
            Currency code, such as ``"USD"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def horizon_months(self) -> int:
        """
        Holding horizon over which returns and losses are measured.

        Returns
        -------
        int
            Number of months the returns, expected loss and cash return cover.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def capital(self) -> float:
        """
        Funded capital including cash.

        Returns
        -------
        float
            Base-currency amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def position_id(self) -> str:
        """
        Facility of the selected ticket, also for a ``pass`` or ``hold``.

        Returns
        -------
        str
            Position identifier from the input.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def action(self) -> str:
        """
        Selected action. No trade wins a tie at zero added profit.

        Returns
        -------
        str
            ``"buy"``, ``"trim"``, ``"hold"`` or ``"pass"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def amount(self) -> float:
        """
        Funded principal traded by the selected ticket.

        Returns
        -------
        float
            Absolute base-currency amount; ``0.0`` for no trade.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def capacity(self) -> float:
        """
        Largest size the limits allow in the evaluated direction, before the minimum ticket.

        Returns
        -------
        float
            Base-currency amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def incremental_return(self) -> float:
        """
        Expected net profit added over the horizon against no trade.

        Returns
        -------
        float
            Base-currency amount, after expected loss, trading cost and the cash return given up.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def binding_limits(self) -> list[str]:
        """
        Limits that set the capacity or block the trade.

        Returns
        -------
        list[str]
            Mandate or facility field names, such as ``"stress_limit"`` or ``"minimum_ticket"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def before(self) -> CreditBook:
        """
        Opening book, the no-trade benchmark.

        Returns
        -------
        CreditBook
            Totals and per-facility contributions as a dictionary; tabulated by :meth:`to_book_table`
            and :meth:`to_position_table`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def after(self) -> CreditBook:
        """
        Book after the selected ticket.

        Returns
        -------
        CreditBook
            Totals and per-facility contributions as a dictionary; tabulated by :meth:`to_book_table`
            and :meth:`to_position_table`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def alternatives(self) -> list[CreditTicket]:
        """
        The other facilities' standalone tickets, best first.

        Returns
        -------
        list[CreditTicket]
            One dictionary per facility; tabulated with the selected ticket by :meth:`to_pandas`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_book_table(self) -> ArrowTable:
        """
        Book totals before and after the selected ticket, as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``metric``, ``before``, ``after``; one row each for
            ``cash``, ``funded``, ``committed``, ``duration`` (years),
            ``turnover`` (fraction of capital), ``expected_loss``,
            ``stress_loss``, ``trade_cost``, ``net_return`` (base currency),
            ``funded_return`` and ``committed_return`` (decimal fractions,
            null where undefined).

        Raises
        ------
        ValueError
            If the table cannot be built.
        """
        ...

    def to_position_table(self) -> ArrowTable:
        """
        Each facility's contribution and remaining limit room, before and after, as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``book`` (``"before"`` or ``"after"``), ``id``,
            ``funded``, ``weight`` (fraction of funded capital),
            ``committed``, ``expected_loss``, ``stress_loss``, and
            ``parent_room``, ``sector_room`` and ``rating_room``, the funded
            capacity left under each group cap; amounts in base currency.
            The ``before`` rows come first, in input order.

        Raises
        ------
        ValueError
            If the table cannot be built.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        The selected ticket and the alternatives, one row each, as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``position_id``, ``selected`` (true on the first row,
            the selected ticket), ``action``, ``capacity``, ``amount``,
            ``incremental_return`` (base currency) and ``binding_limits``
            (field names joined by ``", "``).

        Raises
        ------
        ValueError
            If the table cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        The tickets of :meth:`to_arrow` as a ``pandas.DataFrame`` (lazily imports ``pandas``).

        Returns
        -------
        pandas.DataFrame
            One row per ticket, selected first.

        Raises
        ------
        ValueError
            If the table cannot be built.
        ImportError
            If pandas is not installed in the environment.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        The tickets of :meth:`to_arrow` as a ``polars.DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row per ticket, selected first.

        Raises
        ------
        ValueError
            If the table cannot be built.
        ImportError
            If polars is not installed in the environment.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        The tickets of :meth:`to_arrow` as a ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row per ticket, selected first.

        Raises
        ------
        ValueError
            If the table cannot be built.
        ImportError
            If pyarrow is not installed in the environment.
        """
        ...

    def to_json(self) -> str:
        """Serialize the credit allocation review to its canonical JSON wire document.

        Returns
        -------
        str
            The ``CreditAllocation`` wire document: the ticket, the book before and after, and the alternatives.

        Raises
        ------
        ValueError
            If JSON serialization fails.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CreditAllocation:
        """Deserialize a credit allocation review produced by :meth:`to_json` or the WASM API.

        Parameters
        ----------
        json : str
            JSON wire document of a ``CreditAllocation``.

        Returns
        -------
        CreditAllocation
            The reconstructed credit allocation review.

        Raises
        ------
        ValueError
            If *json* does not match the ``CreditAllocation`` schema.

        Examples
        --------
        >>> from finstack_quant.portfolio import CreditAllocation, credit_allocation
        >>> loan = {
        ...     "parent": "P",
        ...     "sector": "tech",
        ...     "rating": "BB",
        ...     "as_of": "2026-12-14",
        ...     "minimum_ticket": 0,
        ...     "commitment_ratio": 1,
        ...     "duration": 2,
        ...     "return_before_loss": 0.08,
        ...     "expected_loss": 0.01,
        ...     "stress_loss": 0.1,
        ...     "trade_cost": 0.001,
        ... }
        >>> limits = {
        ...     "cash_floor": 0,
        ...     "parent_cap": 0.1,
        ...     "sector_cap": 1,
        ...     "rating_cap": 1,
        ...     "turnover_cap": 1,
        ...     "loss_limit": 1_000_000,
        ...     "stress_limit": 950_000,
        ...     "committed_limit": 100_000_000,
        ...     "duration_limit": 10,
        ... }
        >>> result = credit_allocation({
        ...     "as_of": "2026-12-14",
        ...     "base_currency": "USD",
        ...     "horizon_months": 12,
        ...     "capital": 100_000_000,
        ...     "cash_return": 0.02,
        ...     "limits": limits,
        ...     "positions": [
        ...         {**loan, "id": "A", "funded": 8_000_000, "min_funded": 8_000_000, "max_funded": 8_000_000}
        ...     ],
        ... })
        >>> CreditAllocation.from_json(result.to_json()).to_json() == result.to_json()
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
    def __repr__(self) -> str: ...

def credit_allocation(spec: CreditAllocationSpec | Mapping[str, Any]) -> CreditAllocation:
    """Choose one credit purchase or trim against the expected profit of making no trade.

    The opening book must comply with the mandate. Each opportunity is evaluated
    separately against cash while all other funded balances stay fixed. Expected
    loss is deducted once from holding-period return. Stress loss constrains size.

    Parameters
    ----------
    spec : CreditAllocationSpec | Mapping[str, Any]
        Portfolio mapping with one ISO date (YYYY-MM-DD), base currency, horizon
        in months, capital, cash return, limits and dated positions. Use the same
        date on every position and give each facility a distinct ID. Zero funded
        principal identifies a candidate. Express cash, funding, minimum tickets,
        commitment limits and portfolio loss limits in base currency. Returns and
        loss rates are decimal fractions over the horizon. Supply trade costs per
        unit traded, commitment ratios of at least one, concentration and turnover
        caps as fractions of capital and duration in years.

    Returns
    -------
    CreditAllocation
        The selected facility, before and after books, binding limits and
        alternatives. The action is ``buy``, ``trim``, ``hold`` or ``pass``. The absolute trade amount and incremental profit versus no
        trade are in base currency. Funded and committed returns are ``None``
        wherever the corresponding denominator is zero.

    Raises
    ------
    TypeError
        The input is not a mapping or contains an unsupported Python object.
    ValueError
        Required fields are missing, a field has the wrong type or a number is nonfinite.
    PortfolioError
        A position is stale or the portfolio inputs violate a mandate requirement.
    RuntimeError
        A portfolio sum overflows during the calculation.

    Sources
    -------
    docs/REFERENCES.md#credit-allocation-review

    Examples
    --------
    >>> from finstack_quant.portfolio import credit_allocation
    >>> loan = {
    ...     "parent": "P",
    ...     "sector": "tech",
    ...     "rating": "BB",
    ...     "as_of": "2026-12-14",
    ...     "minimum_ticket": 0,
    ...     "commitment_ratio": 1,
    ...     "duration": 2,
    ...     "return_before_loss": 0.08,
    ...     "expected_loss": 0.01,
    ...     "stress_loss": 0.1,
    ...     "trade_cost": 0.001,
    ... }
    >>> result = credit_allocation({
    ...     "as_of": "2026-12-14",
    ...     "base_currency": "USD",
    ...     "horizon_months": 12,
    ...     "capital": 100_000_000,
    ...     "cash_return": 0.02,
    ...     "limits": {
    ...         "cash_floor": 0,
    ...         "parent_cap": 0.1,
    ...         "sector_cap": 1,
    ...         "rating_cap": 1,
    ...         "turnover_cap": 1,
    ...         "loss_limit": 1_000_000,
    ...         "stress_limit": 950_000,
    ...         "committed_limit": 100_000_000,
    ...         "duration_limit": 10,
    ...     },
    ...     "positions": [
    ...         {**loan, "id": "A", "funded": 8_000_000, "min_funded": 8_000_000, "max_funded": 8_000_000},
    ...         {**loan, "id": "B", "funded": 0, "min_funded": 0, "max_funded": 5_000_000},
    ...     ],
    ... })
    >>> result.action, result.position_id, result.amount
    ('buy', 'B', 1500000.0)
    """
    ...

def credit_policies(spec: CreditPoliciesSpec | Mapping[str, Any]) -> CreditPolicies:
    """Compare the recommended ticket with simple policies on one opportunity set.

    Every policy starts from the same opening book and is checked against the
    same mandate. No trade keeps that book. Equal funds each facility with a
    zero opening balance and a positive maximum by one common amount, the
    largest that keeps the whole book inside the mandate, and is infeasible if
    that is below any of their minimum tickets. The incumbent policy uses the
    balances supplied and may break limits. To replay several dates, call this
    once per date. Each date stands alone, so results do not compound.

    Parameters
    ----------
    spec : CreditPoliciesSpec | Mapping[str, Any]
        Mapping with ``allocation`` in the form :func:`credit_allocation` takes.
        Optional ``incumbent`` maps facility IDs to closing funded balances in
        base currency; facilities left out keep their opening balance. Optional
        ``realized`` maps facility IDs to the horizon return as a decimal
        fraction of closing funded principal, with income, exit proceeds and
        credit losses but before trade cost.

    Returns
    -------
    CreditPolicies
        Dictionary whose ``policies`` hold ``no_trade``, ``equal``, ``incumbent``
        (when supplied) and ``recommended`` in that order. Each has
        ``feasible``, every broken limit in ``breaches``, the closing ``book``
        with expected profit after costs in ``net_return``, and
        ``realized_return`` in base currency, or None unless every funded
        facility has a realized return.

    Raises
    ------
    TypeError
        The input is not a mapping or contains an unsupported Python object.
    ValueError
        Required fields are missing, a field has the wrong type or a number is nonfinite.
    PortfolioError
        A position is stale, the opening book violates the mandate, a facility
        ID is unknown or an incumbent balance is negative.
    RuntimeError
        A portfolio sum overflows during the calculation.

    Sources
    -------
    docs/REFERENCES.md#credit-allocation-review

    Examples
    --------
    >>> from finstack_quant.portfolio import credit_policies
    >>> loan = {
    ...     "parent": "P",
    ...     "sector": "tech",
    ...     "rating": "BB",
    ...     "as_of": "2026-12-14",
    ...     "minimum_ticket": 0,
    ...     "commitment_ratio": 1,
    ...     "duration": 2,
    ...     "return_before_loss": 0.08,
    ...     "expected_loss": 0.01,
    ...     "stress_loss": 0.1,
    ...     "trade_cost": 0.001,
    ... }
    >>> result = credit_policies({
    ...     "allocation": {
    ...         "as_of": "2026-12-14",
    ...         "base_currency": "USD",
    ...         "horizon_months": 12,
    ...         "capital": 100_000_000,
    ...         "cash_return": 0.02,
    ...         "limits": {
    ...             "cash_floor": 0,
    ...             "parent_cap": 0.1,
    ...             "sector_cap": 1,
    ...             "rating_cap": 1,
    ...             "turnover_cap": 1,
    ...             "loss_limit": 1_000_000,
    ...             "stress_limit": 950_000,
    ...             "committed_limit": 100_000_000,
    ...             "duration_limit": 10,
    ...         },
    ...         "positions": [
    ...             {**loan, "id": "A", "funded": 8_000_000, "min_funded": 8_000_000, "max_funded": 8_000_000},
    ...             {**loan, "id": "B", "funded": 0, "min_funded": 0, "max_funded": 5_000_000},
    ...         ],
    ...     },
    ...     "incumbent": {"B": 3_000_000},
    ... })
    >>> for row in result["policies"]:
    ...     print(row["policy"], row["book"]["funded"], [b["limit"] for b in row["breaches"]])
    no_trade 8000000.0 []
    equal 9500000.0 []
    incumbent 11000000.0 ['parent_cap', 'stress_limit']
    recommended 9500000.0 []
    """
    ...
