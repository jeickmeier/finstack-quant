"""
Recoveries before and after a liability management exercise.

A drop-down moves assets out of the lenders' reach, an uptier moves some lenders
ahead of others and a double dip gives new lenders two claims on the same assets.
Each claim is compared with what its holders would have recovered without it.

Examples
--------
>>> from finstack_quant.models.credit.lme_recovery import lme_recovery
>>> usd = lambda amount: {"amount": str(amount), "currency": "USD"}
>>> borrower = {
...     "entities": [{"id": "Borrower", "assets": usd(60)}],
...     "claims": [{"id": "loan", "amount": usd(100), "obligors": [{"entity": "Borrower", "rank": 1}]}],
... }
>>> exchange = {"claim": "loan", "participation": 0.6, "exchange_rate": 0.9, "new_claim": "first-out loan"}
>>> result = lme_recovery(borrower, [{"kind": "uptier", "exchanges": [exchange]}])
>>> [(row["id"], row["change"]["amount"]) for row in result.claims]
[('loan', '-18'), ('first-out loan', '18')]

"""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any

import pandas
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.models import LmeStep, RecoveryStructure
from finstack_quant.core.table import ArrowTable

__all__ = [
    "LmeRecovery",
    "lme_recovery",
]

class LmeRecovery(_FactoryOnly):
    """
    Recoveries with and without a liability management exercise.

    Examples
    --------
    >>> from finstack_quant.models.credit.lme_recovery import lme_recovery
    >>> usd = lambda amount: {"amount": str(amount), "currency": "USD"}
    >>> borrower = {
    ...     "entities": [{"id": "Borrower", "assets": usd(60)}],
    ...     "claims": [{"id": "loan", "amount": usd(100), "obligors": [{"entity": "Borrower", "rank": 1}]}],
    ... }
    >>> exchange = {"claim": "loan", "participation": 0.6, "exchange_rate": 0.9, "new_claim": "first-out loan"}
    >>> result = lme_recovery(borrower, [{"kind": "uptier", "exchanges": [exchange]}])
    >>> [(row["id"], row["change"]["amount"]) for row in result.claims]
    [('loan', '-18'), ('first-out loan', '18')]
    """

    @property
    def structure(self) -> dict[str, Any]:
        """
        Group of entities after every step.

        Returns
        -------
        dict[str, Any]
            ``RecoveryStructure`` that
            :func:`~finstack_quant.models.credit.entity_recovery.entity_recovery`
            accepts.

        Raises
        ------
        ValueError
            If the value cannot be converted.
        """
        ...

    @property
    def before(self) -> dict[str, Any]:
        """
        Recoveries in the original structure.

        Returns
        -------
        dict[str, Any]
            ``EntityRecovery`` fields: ``claims``, ``entities``,
            ``intercompany`` and the totals.

        Raises
        ------
        ValueError
            If the value cannot be converted.
        """
        ...

    @property
    def after(self) -> dict[str, Any]:
        """
        Recoveries after every step.

        Returns
        -------
        dict[str, Any]
            ``EntityRecovery`` fields, as in :attr:`before`.

        Raises
        ------
        ValueError
            If the value cannot be converted.
        """
        ...

    @property
    def claims(self) -> list[dict[str, Any]]:
        """
        What the exercise does to the holders of each claim.

        Returns
        -------
        list[dict[str, Any]]
            One row per claim of the new structure: ``id``, ``original`` (their
            claim before, ``None`` for new debt), ``amount_before``,
            ``amount_after``, ``recovered_before``, ``recovered_after`` and
            ``change``. Holders of one original claim share its recovery by
            amount.

        Raises
        ------
        ValueError
            If the value cannot be converted.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export one row per claim as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``id``, ``original``, ``currency``, ``amount_before``,
            ``amount_after``, ``recovered_before``, ``recovered_after`` and
            ``change``. ``original`` is null for new debt.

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
    def from_json(json: str) -> LmeRecovery:
        """Restore a stored result from its JSON form.

        Parameters
        ----------
        json : str
            Text produced by :meth:`to_json`.

        Returns
        -------
        LmeRecovery
            The stored result. Nothing is recomputed.

        Raises
        ------
        ValueError
            If the JSON is malformed or a field is missing, unknown or invalid.

        Examples
        --------
        >>> from finstack_quant.models.credit.lme_recovery import LmeRecovery, lme_recovery
        >>> usd = lambda amount: {"amount": str(amount), "currency": "USD"}
        >>> result = lme_recovery(
        ...     {"entities": [{"id": "Borrower", "assets": usd(40)}]},
        ...     [{"kind": "drop_down", "from": "Borrower", "to": "Subsidiary", "assets": usd(10)}],
        ... )
        >>> LmeRecovery.from_json(result.to_json()) == result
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

def lme_recovery(structure: RecoveryStructure, steps: Sequence[LmeStep]) -> LmeRecovery:
    """
    Compare every claim's recovery with and without a liability management exercise.

    The amounts are nominal recoveries in a default. To weigh an offer, discount
    them and pass the values to
    :func:`~finstack_quant.models.credit.liability_management.analyze_exchange_offer`.

    Parameters
    ----------
    structure : RecoveryStructure
        Group before the exercise, valued as in the default, in the form
        :func:`~finstack_quant.models.credit.entity_recovery.entity_recovery`
        takes.
    steps : Sequence[LmeStep]
        Mappings applied in order, each with a ``kind``.
        ``"drop_down"`` moves ``assets`` and ``pools`` ``from`` one entity ``to``
        another and releases the liens on the pools; an unknown ``to`` becomes a
        subsidiary.
        ``"uptier"`` has ``exchanges``, each with a ``claim``, its
        ``participation`` (a fraction above 0, at most 1), an ``exchange_rate``
        (new claim per unit given up) and the id of the ``new_claim``. The new
        claims rank ahead of the old ones and of everything at their rank or
        below.
        ``"new_debt"`` adds a ``claim`` and ``cash_kept``, the unspent part of the
        loan, to the ``borrower``.
        ``"double_dip"`` borrows an ``amount`` under a ``claim`` id through a new
        ``finance_entity`` with an optional ``owner``, lends it to the
        ``borrower`` at ``loan_rank`` and adds the ``guarantors`` and
        ``cash_kept``.

    Returns
    -------
    LmeRecovery
        Both sets of recoveries and the change for each claim.

    Raises
    ------
    ValueError
        If ``steps`` is empty or malformed, an id is unknown or repeated, a pool
        belongs to another entity, more assets move than the entity has, a
        participation, exchange rate or ``cash_kept`` is out of range, or a
        structure is invalid.

    Examples
    --------
    >>> from finstack_quant.models.credit.lme_recovery import lme_recovery
    >>> usd = lambda amount: {"amount": str(amount), "currency": "USD"}
    >>> borrower = {
    ...     "entities": [{"id": "Borrower", "assets": usd(60)}],
    ...     "claims": [{"id": "loan", "amount": usd(100), "obligors": [{"entity": "Borrower", "rank": 1}]}],
    ... }
    >>> exchange = {"claim": "loan", "participation": 0.6, "exchange_rate": 0.9, "new_claim": "first-out loan"}
    >>> result = lme_recovery(borrower, [{"kind": "uptier", "exchanges": [exchange]}])
    >>> [(row["id"], row["change"]["amount"]) for row in result.claims]
    [('loan', '-18'), ('first-out loan', '18')]
    """
    ...
