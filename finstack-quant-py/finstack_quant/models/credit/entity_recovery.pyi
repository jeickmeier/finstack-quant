"""
Recovery on claims against a group of legal entities.

Each entity pays its own creditors from its own assets, so guarantees,
collateral, structural subordination and intercompany loans all decide who
recovers what.

Examples
--------
>>> from finstack_quant.models.credit.entity_recovery import entity_recovery
>>> usd = lambda amount: {"amount": str(amount), "currency": "USD"}
>>> result = entity_recovery({
...     "entities": [{"id": "HoldCo", "assets": usd(0)}, {"id": "OpCo", "assets": usd(100), "owner": "HoldCo"}],
...     "claims": [
...         {"id": "OpCo loan", "amount": usd(80), "obligors": [{"entity": "OpCo", "rank": 1}]},
...         {"id": "HoldCo notes", "amount": usd(50), "obligors": [{"entity": "HoldCo", "rank": 1}]},
...     ],
... })
>>> [claim["recovery_rate"] for claim in result.claims]
[1.0, 0.4]

"""

from __future__ import annotations

from typing import Any

import pandas
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.models import RecoveryStructure
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import EntityRecoveryPlots

__all__ = [
    "EntityRecovery",
    "entity_recovery",
]

class EntityRecovery(_FactoryOnly):
    """
    Who gets what in a group of entities.

    :attr:`total_recovered`, the administrative cost of all entities and
    :attr:`outside_equity` add up to :attr:`distributable_value` exactly.

    Examples
    --------
    >>> from finstack_quant.models.credit.entity_recovery import entity_recovery
    >>> usd = lambda amount: {"amount": str(amount), "currency": "USD"}
    >>> result = entity_recovery({
    ...     "entities": [{"id": "Borrower", "assets": usd(40)}],
    ...     "claims": [{"id": "loan", "amount": usd(100), "obligors": [{"entity": "Borrower", "rank": 1}]}],
    ... })
    >>> (result.total_recovered.amount, result.outside_equity.amount)
    (40.0, 0.0)
    """

    @property
    def distributable_value(self) -> Money:
        """
        Assets of all entities plus pools after haircut.

        Returns
        -------
        Money
            Value shared by costs, claims and owners.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_recovered(self) -> Money:
        """
        Amount paid to all claims.

        Returns
        -------
        Money
            Sum of what each claim recovered.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def outside_equity(self) -> Money:
        """
        Surplus paid to owners outside the group.

        Returns
        -------
        Money
            Value left at entities without an owner in the group.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def claims(self) -> list[dict[str, Any]]:
        """
        Recovery on each claim, in input order.

        Returns
        -------
        list[dict[str, Any]]
            ``id``, ``amount``, ``recovered``, ``shortfall``, ``recovery_rate``
            (a fraction, ``None`` for a zero claim) and ``sources``: the payment
            by each pool (``kind`` ``"collateral"``) and entity (``"obligor"``).

        Raises
        ------
        ValueError
            If the rows cannot be converted.
        """
        ...

    @property
    def entities(self) -> list[dict[str, Any]]:
        """
        Cash of each entity, in input order.

        Returns
        -------
        list[dict[str, Any]]
            ``id``, ``assets`` (with what its pools did not need for liens),
            ``received`` (from subsidiaries and on intercompany loans),
            ``administrative_cost``, ``paid_to_creditors``,
            ``paid_intercompany`` and ``surplus``, the amount passed to the owner.

        Raises
        ------
        ValueError
            If the rows cannot be converted.
        """
        ...

    @property
    def intercompany(self) -> list[dict[str, Any]]:
        """
        Payment on each intercompany loan, in input order.

        Returns
        -------
        list[dict[str, Any]]
            ``id``, ``amount`` owed and amount ``recovered``.

        Raises
        ------
        ValueError
            If the rows cannot be converted.
        """
        ...

    @property
    def plot(self) -> EntityRecoveryPlots:
        """
        Charts of this result.

        ``result.plot()`` compares recoveries and shortfalls by claim.
        See :class:`~finstack_quant.reporting.accessors.EntityRecoveryPlots`.

        Returns
        -------
        EntityRecoveryPlots
            Chart helper bound to this result.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export one row per claim as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``id``, ``currency``, ``amount``, ``recovered``,
            ``shortfall`` and ``recovery_rate``, in input order.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export one row per claim as a pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Columns match :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export one row per claim as a Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Columns match :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export one row per claim as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Columns match :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the result cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @staticmethod
    def from_json(json: str) -> EntityRecovery:
        """Restore a stored result from its JSON form.

        Parameters
        ----------
        json : str
            Text produced by :meth:`to_json`.

        Returns
        -------
        EntityRecovery
            The stored result. Nothing is recomputed.

        Raises
        ------
        ValueError
            If the JSON is malformed or a field is missing, unknown or invalid.

        Examples
        --------
        >>> from finstack_quant.models.credit.entity_recovery import EntityRecovery, entity_recovery
        >>> group = {"entities": [{"id": "Borrower", "assets": {"amount": "40", "currency": "USD"}}]}
        >>> result = entity_recovery(group)
        >>> EntityRecovery.from_json(result.to_json()) == result
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize the result to compact JSON.

        Returns
        -------
        str
            Text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the Rust serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            :meth:`from_json` and the :meth:`to_json` text.

        Raises
        ------
        ValueError
            If the Rust serialization fails.
        """
        ...

def entity_recovery(structure: RecoveryStructure) -> EntityRecovery:
    """
    Distribute the value of a group across its creditors.

    A pool pays its liens by rank and an entity pays its administrative cost and
    then its claims by rank, pro rata within a rank. A claim counts in full at
    every obligor, less only what collateral of that same obligor paid, and never
    collects more than it is owed. An entity's surplus goes to its owner, and what
    it pays on an intercompany loan goes to the lender.

    Parameters
    ----------
    structure : RecoveryStructure
        ``RecoveryStructure`` as a dict or JSON text. Amounts are in one currency
        and are rounded to its minor unit. ``entities`` have an ``id``, their own
        ``assets`` and optionally an ``administrative_cost`` and an ``owner``.
        ``pools`` have an ``id``, the owning ``entity``, a ``value`` and a
        ``haircut`` (a fraction, default 0). ``claims`` have an ``id``, an
        ``amount``, ``liens`` (``pool``, ``rank``) and ``obligors`` (``entity``,
        ``rank`` and an optional ``cap``), each in the order they pay the claim.
        ``intercompany`` loans have an ``id``, a ``lender``, a ``borrower``, an
        ``amount`` and a ``rank``. The lowest rank is paid first.

    Returns
    -------
    EntityRecovery
        Recovery by claim, with its sources, and the cash of each entity.

    Raises
    ------
    ValueError
        If the structure is malformed or empty, an id is blank, repeated or
        unknown, an amount is negative or in another currency, a haircut is
        outside ``[0, 1]``, a claim has no lien or obligor, ownership runs in a
        circle, or payments that run in a circle do not settle.

    Examples
    --------
    >>> from finstack_quant.models.credit.entity_recovery import entity_recovery
    >>> usd = lambda amount: {"amount": str(amount), "currency": "USD"}
    >>> result = entity_recovery({
    ...     "entities": [{"id": "Borrower", "assets": usd(20)}],
    ...     "pools": [{"id": "plant", "entity": "Borrower", "value": usd(50), "haircut": 0.2}],
    ...     "claims": [
    ...         {
    ...             "id": "loan",
    ...             "amount": usd(60),
    ...             "liens": [{"pool": "plant", "rank": 1}],
    ...             "obligors": [{"entity": "Borrower", "rank": 1}],
    ...         }
    ...     ],
    ... })
    >>> [(source["id"], source["amount"]["amount"]) for source in result.claims[0]["sources"]]
    [('plant', '40'), ('Borrower', '20')]
    """
    ...
