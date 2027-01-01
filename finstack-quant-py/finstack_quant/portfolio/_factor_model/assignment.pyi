"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/factor_model/assignment.rs``."""

from __future__ import annotations

from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.portfolio import MarketDependency, MatchEvidence
from finstack_quant.core.table import ArrowTable

class PositionAssignment(_FactoryOnly):
    """
    Matched factor assignments for a single portfolio position.

    Read the matched dependency, factor identifier and beta triples through
    :attr:`mappings`. The :attr:`factor_ids` property returns just the identifiers.

    Examples
    --------
    >>> from finstack_quant.portfolio import PositionAssignment
    >>> assignment = PositionAssignment.from_json('{"position_id":"P1","mappings":[],"evidence":[]}')
    >>> (assignment.position_id, assignment.n_mappings)
    ('P1', 0)
    """

    @staticmethod
    def from_json(json: str) -> PositionAssignment:
        """
        Deserialize a position assignment from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized factor assignment for one position, normally
            produced by ``PositionAssignment.to_json``.

        Returns
        -------
        PositionAssignment
            Validated `PositionAssignment` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the position identifier is blank, the payload is malformed or a
            mapping lacks matching evidence.

        Examples
        --------
        >>> from finstack_quant.portfolio import PositionAssignment
        >>> PositionAssignment.from_json('{"position_id":"P1","mappings":[],"evidence":[]}').factor_ids
        []
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this position assignment to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `PositionAssignment`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def position_id(self) -> str:
        """
        Portfolio position identifier.

        Returns
        -------
        str
            Portfolio position identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def n_mappings(self) -> int:
        """
        Number of dependency-to-factor mappings.

        Returns
        -------
        int
            Number of dependency-to-factor mappings.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def evidence(self) -> list[tuple[MarketDependency, MatchEvidence]]:
        """Return the decision behind each matched dependency.

        Returns
        -------
        list[tuple[MarketDependency, MatchEvidence]]
            Ordered dependency and selection evidence pairs, including authored rule or node identity.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def mappings(self) -> list[tuple[MarketDependency, str, float]]:
        """
        Return the matched dependency, factor identifier and beta triples.

        Returns
        -------
        list[tuple[MarketDependency, str, float]]
            Canonical tagged dependency dict, factor ID and unitless loading
            for each match, in assignment order.

        Raises
        ------
        ValueError
            If a dependency cannot be serialized to its wire shape.
        """
        ...

    @property
    def factor_ids(self) -> list[str]:
        """
        Matched factor identifiers.

        Returns
        -------
        list[str]
            Matched factor identifiers.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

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

class UnmatchedEntry(_FactoryOnly):
    """
    Single unmatched dependency surfaced during assignment.

    Examples
    --------
    >>> from finstack_quant.portfolio import UnmatchedEntry
    >>> entry = UnmatchedEntry.from_json('{"position_id":"P1","dependency":{"fx_pair":{"base":"USD","quote":"EUR"}}}')
    >>> entry.position_id
    'P1'
    """

    @staticmethod
    def from_json(json: str) -> UnmatchedEntry:
        """
        Deserialize an unmatched dependency entry from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized unmatched-factor diagnostic, normally produced
            by ``UnmatchedEntry.to_json``.

        Returns
        -------
        UnmatchedEntry
            Validated `UnmatchedEntry` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> from finstack_quant.portfolio import UnmatchedEntry
        >>> entry = UnmatchedEntry.from_json(
        ...     '{"position_id":"P1","dependency":{"fx_pair":{"base":"USD","quote":"EUR"}}}'
        ... )
        >>> "fx_pair" in entry.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this unmatched entry to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `UnmatchedEntry`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def position_id(self) -> str:
        """
        Portfolio position identifier.

        Returns
        -------
        str
            Portfolio position identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def dependency(self) -> MarketDependency:
        """
        Return the unmatched market dependency.

        Returns
        -------
        MarketDependency
            Canonical tagged dict with one key naming the dependency variant.

        Raises
        ------
        ValueError
            If the dependency cannot be serialized to its wire shape.
        """
        ...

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

class FactorAssignmentReport(_FactoryOnly):
    """
    Assignment results for a portfolio-level factor mapping pass.

    Examples
    --------
    >>> from finstack_quant.portfolio import FactorAssignmentReport
    >>> report = FactorAssignmentReport.from_json(
    ...     '{"assignments":[{"position_id":"P1","mappings":[],"evidence":[]}],"unmatched":[]}'
    ... )
    >>> len(report.assignments)
    1
    """

    @staticmethod
    def from_json(json: str) -> FactorAssignmentReport:
        """
        Deserialize a factor assignment report from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized factor-model assignment report, normally
            produced by ``FactorAssignmentReport.to_json``.

        Returns
        -------
        FactorAssignmentReport
            Validated `FactorAssignmentReport` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed, a position repeats, unmatched dependencies
            refer to a missing assignment row, or mapping evidence is inconsistent.

        Examples
        --------
        >>> from finstack_quant.portfolio import FactorAssignmentReport
        >>> report = FactorAssignmentReport.from_json(
        ...     '{"assignments":[{"position_id":"P1","mappings":[],"evidence":[]}],"unmatched":[]}'
        ... )
        >>> report.unmatched
        []
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this factor assignment report to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `FactorAssignmentReport`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def assignments(self) -> list[PositionAssignment]:
        """
        Matched assignments by position.
        Returns
        -------
        list[PositionAssignment]

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def unmatched(self) -> list[UnmatchedEntry]:
        """
        Dependencies that could not be mapped to factors.
        Returns
        -------
        list[UnmatchedEntry]

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the matched assignments as a long-format
        :class:`~finstack_quant.core.table.ArrowTable`.

        One row per ``(dependency, factor_id, beta)`` mapping, so a position
        matched by a hierarchical matcher (e.g. credit) contributes one row
        per level. Row count is the sum of ``n_mappings`` across
        :attr:`assignments`, not the number of positions.

        Columns: ``position_id``, ``factor_id``, ``beta`` (factor loading),
        ``dependency_json`` (the serialized ``MarketDependency`` variant).
        Read the dependency dict through :attr:`PositionAssignment.mappings`.

        Returns
        -------
        ArrowTable
            One row per matched mapping.

        Raises
        ------
        ValueError
            If a market dependency cannot be serialized to JSON.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the matched assignments as a long-format pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row per matched mapping.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the matched assignments as a long-format Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per matched mapping.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the matched assignments as a long-format ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per matched mapping.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_unmatched_table(self) -> ArrowTable:
        """
        Export the unmatched dependencies as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``position_id``, ``dependency_json`` (the unmatched
        ``MarketDependency`` as a JSON string).

        Returns
        -------
        ArrowTable
            One row per entry of :attr:`unmatched`; a zero-row table (columns
            still present) means every dependency matched a configured factor.

        Raises
        ------
        ValueError
            If a market dependency cannot be serialized to JSON.
        """
        ...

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
