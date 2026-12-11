"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements/source.rs``."""

from __future__ import annotations
from collections.abc import Sequence
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly

class SourceTable(_FactoryOnly):
    """A borrower's statements as reported: one section per table.

    Each section holds its column headers and labelled rows of numbers, in
    the document's own labels, units and signs. The table gives nothing a
    meaning: a :class:`SourceMapping` says which column is which period and
    which row is which standard item, and
    :meth:`ModelBuilder.import_mapped` applies it.

    Examples
    --------
    >>> from finstack_quant.statements import SourceTable
    >>> income = SourceTable.from_rows(
    ...     "income",
    ...     ["FY2024"],
    ...     [("Total net sales", [1200.0]), ("Product costs", [-700.0])],
    ... )
    >>> balance = SourceTable.from_rows("balance", ["FY2024"], [("Cash", [90.0])])
    >>> [section["id"] for section in income.append(balance).sections]
    ['income', 'balance']

    """

    @staticmethod
    def from_rows(
        section: str,
        headers: Sequence[str],
        rows: Sequence[tuple[str, Sequence[float | None]]],
    ) -> SourceTable:
        """Build a one-section table from rows already split into cells.

        Structural only: no label is interpreted and no header is read as a
        period.

        Parameters
        ----------
        section:
            Identifier of the table, such as ``"income"``, with at least one
            letter or digit. It is part of each row's identity in a
            :class:`SourceMapping` and of its node id.
        headers:
            Header of each value column, as reported, such as ``"FY2024"``.
            Not blank and unique within the section.
        rows:
            One ``(label, cells)`` pair per row, in reported order. ``cells``
            has one entry per header, in the document's own units and signs.
            ``None`` is a missing observation; ``0`` is a known zero.

        Returns
        -------
        SourceTable
            A table with the one section.

        Raises
        ------
        ValueError
            If the section or a header is blank, a header repeats, there is
            no header, a label is blank, a row's cell count differs from the
            header count, or a cell is NaN or infinite.

        Examples
        --------
        >>> from finstack_quant.statements import SourceTable
        >>> table = SourceTable.from_rows("income", ["FY2024"], [("Sales", [1200.0]), ("Tax", [None])])
        >>> table.sections[0]["rows"][1]
        {'label': 'Tax', 'cells': [None]}
        """
        ...

    @staticmethod
    def from_dataframe(
        df: pd.DataFrame | pl.DataFrame | Any,
        section: str,
        label_column: str | None = None,
    ) -> SourceTable:
        """Build a one-section table from a numeric pandas, Polars or Arrow table.

        One frame is one section. The frame is taken as numbers: this is the
        route for a CSV read with the host's own reader. A file that stacks
        several tables is split before it reaches this method.

        Parameters
        ----------
        df : pd.DataFrame | pl.DataFrame | Any
            One row per reported line and one numeric column per value
            column. Column names become the headers. A ``None`` / ``null`` /
            NaN cell is a missing observation; ``0`` is a known zero.
        section : str
            Identifier of the table, such as ``"income"``, with at least one
            letter or digit.
        label_column : str | None, optional
            Column holding the row labels; ``None`` takes them from the
            pandas frame index (or ``"label"`` / first column on Polars and
            Arrow inputs). Labels may repeat.

        Returns
        -------
        SourceTable
            A table with the one section.

        Raises
        ------
        ValueError
            If a cell is not numeric or is infinite, or the section, a
            header or a label is blank.
        KeyError
            If label_column names an absent frame column.

        Examples
        --------
        >>> import pandas as pd
        >>> from finstack_quant.statements import SourceTable
        >>> frame = pd.DataFrame({"FY2023": [1100.0, None], "FY2024": [1200.0, 310.0]}, index=["Sales", "EBITDA"])
        >>> SourceTable.from_dataframe(frame, "income").sections[0]["rows"][1]
        {'label': 'EBITDA', 'cells': [None, 310.0]}
        """
        ...

    def append(self, other: SourceTable) -> SourceTable:
        """Return this table followed by the sections of another.

        Use it to combine the statements of one document, read as separate
        frames, into the one table an import takes. Neither table changes.

        Parameters
        ----------
        other:
            Table whose sections follow this table's, in order. Its section
            ids must differ from this table's.

        Returns
        -------
        SourceTable
            The combined table.

        Raises
        ------
        ValueError
            If both tables have a section of the same id.
        """
        ...

    @property
    def sections(self) -> list[dict[str, object]]:
        """
        The tables of the document, in order.

        Each section is a mapping with ``id``, ``headers`` (one string per
        value column) and ``rows``; each row is a mapping with ``label`` and
        ``cells`` (one number or ``None`` per header).

        This property does not raise.

        Returns
        -------
        list[dict[str, object]]
            One mapping per section.
        """
        ...

    def to_json(self) -> str:
        """Serialize to canonical JSON.

        Returns
        -------
        str
            Payload accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.

        """
        ...

    @staticmethod
    def from_json(json: str, /) -> SourceTable:
        """
        Load and validate a table document.

        Parameters
        ----------
        json : str
            One table: an object with ``sections``. Unknown fields are
            rejected.

        Returns
        -------
        SourceTable
            The validated table.

        Raises
        ------
        ValueError
            If the payload is malformed or fails the checks of
            :meth:`from_rows`, or two sections share an id.

        Examples
        --------
        >>> from finstack_quant.statements import SourceTable
        >>> SourceTable.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def __repr__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class SourceMapping(_FactoryOnly):
    """How one borrower's reported layout maps onto a taxonomy.

    The saved, reviewable record of a borrower's layout: the period of each
    column, and for each row the standard item it is part of, a kind for a
    row kept without a target, or a reason to ignore it. Scale and sign are
    stated here and never inferred.

    A mapping is a JSON document::

        {
            "taxonomy": "corporate",
            "scale": 1000,
            "currency": "USD",
            "periods": {"FY2024": "2024"},
            "rows": [
                {"source": "Total net sales", "section": "income", "to": "revenue"},
                {"source": "Product costs", "section": "income", "to": "cogs", "sign": -1},
                {"source": "Other", "section": "income", "occurrence": 2, "kind": "flow"},
                {"source": "Deferred comp", "section": "income", "ignore": "below the line"},
            ],
        }

    ``scale`` (default ``1``) turns a reported figure into units. With
    ``currency`` every observation is money in it; without, a plain number.
    ``periods`` maps each column header to a period identifier. A row is
    identified by ``section``, ``source`` (compared ignoring case,
    punctuation and spacing) and, for a label the section repeats,
    ``occurrence`` counted from 1. Each row sets exactly one of ``to`` (a
    taxonomy item; several rows with one target sum into it), ``kind``
    (``"flow"`` or ``"stock"``, for a row kept unmapped) and ``ignore`` (a
    reason). ``sign`` of ``-1`` subtracts a mapped row from its item, for a
    document that reports it with the opposite sign. A row's own ``scale``
    replaces the mapping's, and ``"unit": "scalar"`` imports a row as plain
    numbers although the mapping has a currency (headcount, a share count).

    Examples
    --------
    >>> from finstack_quant.statements import SourceMapping
    >>> mapping = SourceMapping.from_json(
    ...     '{"taxonomy": "corporate", "scale": 1000, "periods": {"FY2024": "2024"},'
    ...     ' "rows": [{"source": "Total net sales", "section": "income", "to": "revenue"}]}'
    ... )
    >>> mapping.taxonomy, mapping.scale, mapping.periods
    ('corporate', 1000.0, {'FY2024': '2024'})

    """

    @property
    def taxonomy(self) -> str:
        """
        Identifier of the taxonomy the row targets belong to.

        This property does not raise.

        Returns
        -------
        str
            Taxonomy identifier, such as ``"corporate"``.
        """
        ...

    @property
    def scale(self) -> float:
        """
        Factor that turns a reported figure into units.

        ``1000.0`` for a document in thousands. Applies to every row without
        its own scale. This property does not raise.

        Returns
        -------
        float
            The mapping's scale.
        """
        ...

    @property
    def currency(self) -> str | None:
        """
        Currency of the reported figures.

        This property does not raise.

        Returns
        -------
        str | None
            ISO 4217 code, or ``None`` when observations are plain numbers.
        """
        ...

    @property
    def periods(self) -> dict[str, str]:
        """
        Period of each column header.

        This property does not raise.

        Returns
        -------
        dict[str, str]
            Header as reported to period identifier.
        """
        ...

    @property
    def rows(self) -> list[dict[str, object]]:
        """
        One entry per source row.

        Each entry is a mapping with ``source`` and ``section``, and, when
        they are not the defaults, ``occurrence``, ``to``, ``sign``,
        ``scale``, ``kind``, ``unit`` and ``ignore``.

        This property does not raise.

        Returns
        -------
        list[dict[str, object]]
            One mapping per row.
        """
        ...

    def to_json(self) -> str:
        """Serialize to canonical JSON.

        Returns
        -------
        str
            Payload accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.

        """
        ...

    @staticmethod
    def from_json(json: str, /) -> SourceMapping:
        """
        Load and validate a mapping document.

        Parameters
        ----------
        json : str
            One mapping, in the shape the class describes. Unknown fields are
            rejected.

        Returns
        -------
        SourceMapping
            The validated mapping.

        Raises
        ------
        ValueError
            If the payload is malformed. Otherwise one error lists every
            problem: a scale that is zero or not finite, no period column, a
            period that is not a period identifier, a blank label or section,
            an occurrence of zero, a row that does not set exactly one of
            ``to``, ``kind`` and ``ignore``, a sign other than ``1`` or
            ``-1`` or a sign on an unmapped row, a unit or scale on an ignored
            row, a blank ignore reason, or two entries for one row.

        Examples
        --------
        >>> from finstack_quant.statements import SourceMapping
        >>> SourceMapping.from_json(
        ...     '{"taxonomy": "corporate", "periods": {"FY2024": "2024"},'
        ...     ' "rows": [{"source": "Sales", "section": "income"}]}'
        ... )
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def __repr__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
