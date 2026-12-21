"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements/source.rs``."""

from __future__ import annotations
from collections.abc import Mapping, Sequence
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.statements import RowDecision, RowSuggestion, SourceMappingDict
from finstack_quant.core.table import ArrowTable

class SourceTable(_FactoryOnly):
    """A borrower's statements as reported: one section per table.

    Each section holds its column headers and labelled rows of cells, in
    the document's own labels, units and signs. A numeric frame gives numeric
    cells; :meth:`from_markdown` reads the pipe tables a document parser
    emits and keeps every cell as text. The table gives nothing a meaning: a
    :class:`SourceMapping` says which column is which period, which row is
    which standard item and how a text cell is read, and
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
            A header that is blank or repeats is named by its position in a
            :class:`SourceMapping`.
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
            If the section has no letter or digit, there is no header, a
            row's cell count differs from the header count, or a cell is NaN
            or infinite.

        Examples
        --------
        >>> from finstack_quant.statements import SourceTable
        >>> table = SourceTable.from_rows("income", ["FY2024"], [("Sales", [1200.0]), ("Tax", [None])])
        >>> table.sections[0]["rows"][1]
        {'label': 'Tax', 'cells': [None]}
        """
        ...

    @staticmethod
    def from_markdown(text: str) -> SourceTable:
        """Read the pipe tables of a markdown document, as a document parser emits them.

        Structural only: every cell is kept as text, and no number, period,
        scale or sign is read here. A :class:`SourceMapping` gives the cells
        their meaning when :meth:`ModelBuilder.import_mapped` applies it.

        Each table with at least one value column is a section; the first
        column holds the labels. A section's id is the nearest heading above
        its table since the table before it (a ``#`` heading or a line that
        is wholly bold). A table with no such heading, or whose heading an
        earlier section already took, is ``table_<n>``, counting sections
        from 1. A mapping's ``sections`` gives a section a shorter name.

        Cell text loses its emphasis marks, backslash escapes and line
        breaks. An empty cell is ``None``. A row with nothing in any cell is
        dropped; a row with a label and no figures (a heading row such as
        "Current assets") is kept and needs no mapping entry.

        Parameters
        ----------
        text:
            Markdown text holding one or more pipe tables: a header row, a
            delimiter row (``| --- | ---: |``), then one row per line. Pipes
            at the edges are optional and a literal pipe is escaped with a
            backslash.

        Returns
        -------
        SourceTable
            One section per table, with text cells.

        Raises
        ------
        ValueError
            If the cell count of a row or of a delimiter row differs from its
            table's header (the error names the line), or the text holds no
            table with a value column.

        Examples
        --------
        >>> from finstack_quant.statements import SourceTable
        >>> lines = [
        ...     "## Income statement",
        ...     "| $ in thousands | FY2024 | FY2023 |",
        ...     "| --- | ---: | ---: |",
        ...     "| **Total net sales** | 1,200 | 1,100 |",
        ...     "| Product costs | (700) | - |",
        ... ]
        >>> table = SourceTable.from_markdown(chr(10).join(lines))
        >>> table.sections[0]["id"], table.sections[0]["headers"]
        ('Income statement', ['FY2024', 'FY2023'])
        >>> table.sections[0]["rows"][1]
        {'label': 'Product costs', 'cells': ['(700)', '-']}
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
        several tables is split before it reaches this method. The text
        forms of a parsed document (``"(1,200)"``, ``"12.3%"``) are not read
        here; they enter through :meth:`from_markdown`.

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
            If a cell is not numeric or is infinite, or the section has no
            letter or digit.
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
            ids must differ from this table's, ignoring case and with
            punctuation read as a space.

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
        ``cells``, one per header: a number from a frame, the cell's text
        from markdown, or ``None`` for an empty cell.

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
            :meth:`from_rows`, or two sections share an id, ignoring case,
            punctuation and spacing.

        Examples
        --------
        >>> from finstack_quant.statements import SourceTable
        >>> SourceTable.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def __repr__(self) -> str: ...
    def to_arrow(self) -> ArrowTable:
        """
        The layout, one row per section, as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``section`` (id), ``columns`` (headers joined by ``", "``) and ``rows`` (row count).

        Raises
        ------
        ValueError
            If the table cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        The layout, one row per section, as a ``pandas.DataFrame``.

        Returns
        -------
        pd.DataFrame
            Columns ``section`` (id), ``columns`` (headers joined by ``", "``) and ``rows`` (row count).

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.

        Examples
        --------
        >>> from finstack_quant.statements import SourceTable
        >>> table = SourceTable.from_rows("income", ["FY24", "FY23"], [("Revenue", [10.0, 9.0])])
        >>> table.to_pandas().to_dict("records")
        [{'section': 'income', 'columns': 'FY24, FY23', 'rows': 1}]
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        The layout, one row per section, as a ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            The same columns as :meth:`to_pandas`.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        The layout, one row per section, as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            The same columns as :meth:`to_pandas`.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class SourceMapping:
    """How one borrower's reported layout maps onto a taxonomy.

    The saved, reviewable record of a borrower's layout: the period of each
    column, and for each row the standard item it is part of, a kind for a
    row kept without a target, or a reason to ignore it. Scale, sign, number
    format and the meaning of a dash are stated here and never inferred.

    A mapping is a JSON document::

        {
            "taxonomy": "corporate",
            "scale": 1000,
            "currency": "USD",
            "number_format": "comma_dot",
            "dash": "zero",
            "sections": {"Consolidated Statements of Operations": "income"},
            "columns": [
                {"header": "Q2 2025", "period": "2025Q2"},
                {"header": "6M 2025", "period": "2025Q2", "basis": "ytd"},
                {"header": "% change", "ignore": "a comparison, not a period"},
                {"section": "income", "column": 5, "header": "Q2 2024", "period": "2024Q2"},
            ],
            "rows": [
                {"source": "Total net sales", "section": "income", "to": "revenue"},
                {"source": "Product costs", "section": "income", "to": "cogs", "sign": -1},
                {"source": "Other", "section": "income", "occurrence": 2, "kind": "flow"},
                {"source": "Gross margin", "section": "income", "kind": "stock", "unit": "scalar"},
                {"source": "Deferred comp", "section": "income", "ignore": "below the line"},
            ],
        }

    **Figures.** ``scale`` (default ``1``) turns a reported figure into
    units. With ``currency`` every observation is money in it, and the
    import sets it as the model's currency (a model already in another
    currency rejects the import); without, a plain number.

    **Publication date.** ``available_on`` (``"2025-08-14"``) is the date
    the document was published. Every imported figure takes it as its
    availability date, a prior-period comparative included, so a dated
    valuation reads the figure only from that date on. A column's own
    ``available_on`` replaces it for that column, for a table assembled
    from several reports. With neither, the figure is not dated, and an
    evaluation with an observation cutoff rejects it in an actual period.

    **Text cells** (from :meth:`SourceTable.from_markdown`) are read
    strictly. ``number_format`` is ``"comma_dot"`` (``1,234.56``, the
    default), ``"dot_comma"`` (``1.234,56``) or ``"space_comma"``
    (``1 234,56``). A number may carry a currency mark and a sign written
    as a leading or trailing minus or as parentheses, and its thousands
    separators must sit in groups of three. An empty cell and ``n/a``,
    ``na``, ``n.a.``, ``nm``, ``n/m`` or ``n.m.`` are missing. A
    cell holding only a dash is ``"zero"`` or ``"missing"`` as ``dash``
    states; there is no default, and a dash rejects the import until it is
    stated. ``12.3%`` is the fraction ``0.123``, is never scaled, and is
    accepted only on a row with ``"unit": "scalar"``. Anything else rejects
    the import and names the cell. Numeric cells are taken as they are.

    **Sections.** ``sections`` gives a section a short name: section id as
    the table has it to the name the rows, the columns and the ``src.*``
    node ids use.

    **Columns.** Each column that holds a cell needs an entry: a ``period``
    or an ``ignore`` reason. An entry names its column by ``header``
    (compared ignoring case, with punctuation read as a space, so
    ``"Dec-24"`` is ``"dec 24"`` and ``"FY2024"`` is not ``"FY 2024"``; for
    every section unless it gives a ``section``) or, for a header that is
    blank or repeats, by ``section`` and ``column`` (position among the
    value columns, from 1). A position entry should also state the
    ``header`` it expects: it then matches only a column with that header,
    so a later document with another column at that position is refused
    and listed by :meth:`diff`, where a bare position would read it under
    the old period. A position wins over a header, and an entry with a
    section over one without. One header entry dates one column of a
    section; an ``ignore`` entry covers every column with its header. ``basis`` is ``"period"`` (default), ``"ytd"``
    or ``"ltm"``; a cumulative column is imported on the sibling node
    ``<row id>.ytd`` or ``<row id>.ltm`` at the period it ends on. A
    period column may state its own ``available_on``.

    **Rows.** A row is identified by ``section`` (the name ``sections``
    gives the section when it renames it, otherwise its id), ``source``
    (compared ignoring case and footnote marks, with punctuation read as a
    space) and, for a label
    the section repeats, ``occurrence`` counted from 1 over every row. Each
    row sets exactly one of ``to`` (a taxonomy item; several rows with one
    target sum into it), ``kind`` (``"flow"`` or ``"stock"``, for a row kept
    unmapped) and ``ignore`` (a reason; the row's cells are not read).
    ``sign`` of ``-1`` subtracts a mapped row from its item, for a document
    that reports it with the opposite sign. A row's own ``scale`` replaces
    the mapping's, and ``"unit": "scalar"`` imports a row as plain numbers
    although the mapping has a currency (headcount, a share count, a
    percentage). A scalar row is still multiplied by the mapping's
    ``scale`` unless it states its own: give a headcount ``"scale": 1``.
    A total row and a row it lists in ``total_of`` cannot map to the same
    item, which would count the child twice; nor can a total and a row
    beneath a child that is itself a total.

    **Tie-outs.** ``total_of`` on a row lists the rows of its section it is
    the reported total of: a label, or ``{"source", "occurrence", "sign"}``
    for a repeated label or a row the total subtracts. Each child must be an
    imported row of the total's unit and kind. The import records the
    relation and compares nothing:
    :func:`finstack_quant.statements.taxonomy_checks` compares the total
    with their signed sum, and a mapped row with its item's derivation,
    within ``tie_out_tolerance`` (in units of the document as reported,
    ``1`` when absent, multiplied by the row's scale; a row of percentages,
    which are never scaled, should state ``"scale": 1``). ``no_tie_out`` on a mapped row gives the reason its
    item is not compared with its derivation, for an adjusted figure.

    Examples
    --------
    >>> from finstack_quant.statements import SourceMapping
    >>> mapping = SourceMapping.from_json(
    ...     '{"taxonomy": "corporate", "scale": 1000,'
    ...     ' "columns": [{"header": "FY2024", "period": "2024"}],'
    ...     ' "rows": [{"source": "Total net sales", "section": "income", "to": "revenue"}]}'
    ... )
    >>> mapping.taxonomy, mapping.scale, mapping.columns
    ('corporate', 1000.0, [{'header': 'FY2024', 'period': '2024'}])

    """

    def __init__(self, mapping: SourceMappingDict) -> None:
        """Build and validate a mapping from its document.

        Parameters
        ----------
        mapping : SourceMappingDict
            The mapping document described above, as a dict: ``taxonomy``,
            optional ``scale``, ``currency``, ``available_on``,
            ``number_format``, ``dash``, ``tie_out_tolerance``, ``sections``,
            and the ``columns`` and ``rows`` entries.

        Raises
        ------
        ValueError
            If the document has an unknown key, a malformed entry, or breaks
            a rule above (a row with more than one of ``to``, ``kind`` and
            ``ignore``, a column entry with neither a period nor an ignore
            reason, a total mapped to the same item as one of its rows).

        Examples
        --------
        >>> from finstack_quant.statements import SourceMapping
        >>> mapping = SourceMapping({
        ...     "taxonomy": "corporate",
        ...     "scale": 1000,
        ...     "currency": "USD",
        ...     "columns": [{"header": "FY2024", "period": "2024"}],
        ...     "rows": [{"source": "Total net sales", "section": "income", "to": "revenue"}],
        ... })
        >>> mapping.currency, mapping.rows[0]["to"]
        ('USD', 'revenue')
        """
        ...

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

    @staticmethod
    def from_suggestions(
        mapping: SourceMappingDict,
        suggestions: Sequence[RowSuggestion],
        decisions: Mapping[str, RowDecision],
    ) -> SourceMapping:
        """Write a mapping's rows from the taxonomy's suggestions and the decisions on them.

        Each suggestion becomes one row, named by its label, its section (the
        short name ``mapping["sections"]`` gives it, compared ignoring case
        and punctuation, else the section's id) and its occurrence. An
        ``exact`` suggestion keeps its proposed item; any other row has no
        target until a decision gives it one. The decision for the row's
        label is then laid over it: setting any of ``to``, ``kind`` and
        ``ignore`` replaces the suggested target with exactly what the
        decision sets, and ``sign``, ``scale``, ``unit``, ``total_of`` and
        ``no_tie_out`` set those fields. The library proposes no sign, scale
        or total: those come only from the decisions.

        Parameters
        ----------
        mapping : SourceMappingDict
            The mapping document's taxonomy, scale, currency, dates, number
            format, sections and columns, with ``"rows": []``.
        suggestions : Sequence[RowSuggestion]
            :meth:`Taxonomy.suggest` output for the table; the rows keep its
            order.
        decisions : Mapping[str, RowDecision]
            Decisions keyed by source label, compared ignoring
            case and punctuation; one decision applies to every row with that
            label.

        Returns
        -------
        SourceMapping
            The validated mapping, one row per suggestion.

        Raises
        ------
        ValueError
            If ``mapping`` already has rows, a decision names a label no
            suggestion has, an argument does not match its schema, or the
            written mapping fails validation (for example a ranked row with
            no decision, which has no target).

        Examples
        --------
        >>> from finstack_quant.statements import SourceMapping, SourceTable, Taxonomy
        >>> source = SourceTable.from_rows(
        ...     "Profit and loss", ["FY25"], [("Revenue", [1200.0]), ("Adjusted EBITDA", [300.0])]
        ... )
        >>> suggestions = Taxonomy.load("corporate").suggest(source)
        >>> mapping = SourceMapping.from_suggestions(
        ...     {
        ...         "taxonomy": "corporate",
        ...         "sections": {"Profit and loss": "income"},
        ...         "columns": [{"header": "FY25", "period": "2025"}],
        ...         "rows": [],
        ...     },
        ...     suggestions,
        ...     {"Adjusted EBITDA": {"to": "ebitda"}},
        ... )
        >>> [(row["section"], row["to"]) for row in mapping.rows]
        [('income', 'revenue'), ('income', 'ebitda')]
        """
        ...

    def diff(self, source: SourceTable) -> MappingDiff:
        """Compare this mapping with a table, such as the next period's document.

        Nothing is imported. Rows and columns are matched exactly as
        :meth:`ModelBuilder.import_mapped` matches them: a row by section,
        label and occurrence, a column by position or header, ignoring case
        and with punctuation read as a space. A position entry that states
        a header matches only a column with that header, and a header entry
        with a period matches one column of a section. Each entry of the
        result is a coverage
        problem that import would reject, and an empty result means that
        import would raise none. No cell is read and no taxonomy is
        consulted, so a number that does not parse or a target that is not
        an item is not reported here, and neither is what follows from a
        gone row, such as a total row that still names it in ``total_of``.

        Parameters
        ----------
        source : SourceTable
            The reported document to compare with. A row or column with no
            cell at all (a heading row, a spacer column) is never new.

        Returns
        -------
        MappingDiff
            The new and gone rows, columns and sections. A renamed row is
            one gone row and one new row.

        Raises
        ------
        ValueError
            If two sections of the table would go by one name under this
            mapping.

        Examples
        --------
        >>> from finstack_quant.statements import SourceMapping, SourceTable
        >>> mapping = SourceMapping.from_json(
        ...     '{"taxonomy": "corporate", "columns": [{"header": "Q2 2025", "period": "2025Q2"}],'
        ...     ' "rows": [{"source": "Revenue", "section": "income", "to": "revenue"},'
        ...     ' {"source": "Cost of sales", "section": "income", "to": "cogs", "sign": -1}]}'
        ... )
        >>> next_quarter = SourceTable.from_rows(
        ...     "income", ["Q3 2025"], [("Revenue", [1300.0]), ("Cost of revenue", [-730.0])]
        ... )
        >>> diff = mapping.diff(next_quarter)
        >>> [row["source"] for row in diff.new_rows], [row["to"] for row in diff.gone_rows]
        (['Cost of revenue'], ['cogs'])
        >>> diff.new_columns, [column["header"] for column in diff.gone_columns]
        ([{'header': 'Q3 2025', 'section': 'income', 'column': 1}], ['Q2 2025'])
        """
        ...

    @property
    def tie_out_tolerance(self) -> float | None:
        """
        How far a tie-out may be off, in units of the document as reported.

        ``1.0`` in a document in thousands allows one thousand. ``None``
        when the mapping does not state it, which means ``1.0``. This
        property does not raise.

        Returns
        -------
        float | None
            The stated tolerance, or ``None``.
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
    def available_on(self) -> str | None:
        """
        Date the document was published.

        Every imported figure takes it as its availability date unless its
        column states its own. This property does not raise.

        Returns
        -------
        str | None
            ISO date (``"2025-08-14"``), or ``None`` when the mapping states
            no document date.
        """
        ...

    @property
    def sections(self) -> dict[str, str]:
        """
        Short names the mapping gives sections.

        This property does not raise.

        Returns
        -------
        dict[str, str]
            Section id as the table has it to the name the rows, the columns
            and the ``src.*`` node ids use. Empty when no section is renamed.
        """
        ...

    @property
    def columns(self) -> list[dict[str, object]]:
        """
        One entry per column: its period, or a reason to ignore it.

        Each entry is a mapping with ``header``, or ``section`` and
        ``column``; and ``period`` (with ``basis`` when it is ``"ytd"`` or
        ``"ltm"``, and ``available_on`` when the column states its own
        publication date) or ``ignore``.

        This property does not raise.

        Returns
        -------
        list[dict[str, object]]
            One mapping per column entry.
        """
        ...

    @property
    def rows(self) -> list[dict[str, object]]:
        """
        One entry per source row.

        Each entry is a mapping with ``source`` and ``section``, and, when
        they are not the defaults, ``occurrence``, ``to``, ``sign``,
        ``scale``, ``kind``, ``unit``, ``ignore``, ``total_of`` and
        ``no_tie_out``.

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
            problem: a scale that is zero or not finite; a section name with
            no letter or digit, or one two sections share; no period column,
            or a column entry that is not named by exactly one of ``header``
            and ``section`` with ``column``, does not set exactly one of
            ``period`` and ``ignore``, has a period that is not a period
            identifier, a basis without a period or a blank ignore reason,
            or repeats another entry; a row with no section, an occurrence of
            zero, a row that does not set exactly one of ``to``, ``kind`` and
            ``ignore``, a sign other than ``1`` or ``-1`` or a sign on an
            unmapped row, a unit or scale on an ignored row, a blank ignore
            reason, or two entries for one row; a tie-out tolerance that is
            negative or not finite, ``total_of`` on an ignored row,
            ``no_tie_out`` on a row with no ``to`` or with a blank reason, or
            a ``total_of`` child that is the row itself, is listed twice, or
            has an occurrence of zero or a sign other than ``1`` or ``-1``.

        Examples
        --------
        >>> from finstack_quant.statements import SourceMapping
        >>> SourceMapping.from_json(
        ...     '{"taxonomy": "corporate", "columns": [{"header": "FY2024", "period": "2024"}],'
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

class MappingDiff(_FactoryOnly):
    """How a newly reported table differs from the layout a mapping records.

    Returned by :meth:`SourceMapping.diff`. Every list is empty when the
    mapping covers the table exactly. A renamed row is one gone row and one
    new row; the two are not paired. :meth:`Taxonomy.suggest` on the same
    table proposes an item for each new row.

    Examples
    --------
    >>> from finstack_quant.statements import SourceMapping, SourceTable
    >>> mapping = SourceMapping.from_json(
    ...     '{"taxonomy": "corporate", "columns": [{"header": "FY2024", "period": "2024"}],'
    ...     ' "rows": [{"source": "Revenue", "section": "income", "to": "revenue"}]}'
    ... )
    >>> same = SourceTable.from_rows("income", ["FY2024"], [("Revenue", [1200.0])])
    >>> mapping.diff(same).to_json()
    '{}'
    >>> more = SourceTable.from_rows("income", ["FY2024"], [("Revenue", [1200.0]), ("Fees", [10.0])])
    >>> mapping.diff(more).new_rows
    [{'source': 'Fees', 'section': 'income', 'occurrence': 1, 'row': 2}]

    """

    @property
    def new_rows(self) -> list[dict[str, object]]:
        """
        Rows of the table that hold a cell and have no entry in the mapping.

        Each entry is a mapping with ``source`` (the label as reported),
        ``section`` (under the name the mapping gives it), ``occurrence``
        and ``row`` (position in the section), both counted from 1. The
        first three are the keys a mapping row names the row by. This
        property does not raise.

        Returns
        -------
        list[dict[str, object]]
            One mapping per new row, in table order.
        """
        ...

    @property
    def gone_rows(self) -> list[dict[str, object]]:
        """
        Mapping entries whose row the table does not have.

        Each entry is the mapping's own row entry, so it carries what the
        row was: its ``to`` item, its ``kind`` or its ``ignore`` reason.
        This property does not raise.

        Returns
        -------
        list[dict[str, object]]
            One mapping per gone row, in mapping order.
        """
        ...

    @property
    def new_columns(self) -> list[dict[str, object]]:
        """
        Columns of the table that hold a cell and have no entry in the mapping.

        Each entry is a mapping with ``header`` (as reported, possibly
        blank), ``section`` (under the name the mapping gives it) and
        ``column`` (position among the section's value columns, from 1).
        This property does not raise.

        Returns
        -------
        list[dict[str, object]]
            One mapping per new column, in table order.
        """
        ...

    @property
    def gone_columns(self) -> list[dict[str, object]]:
        """
        Mapping entries whose column the table does not have.

        Each entry is the mapping's own column entry, with its ``period``
        or ``ignore`` reason. This property does not raise.

        Returns
        -------
        list[dict[str, object]]
            One mapping per gone column, in mapping order.
        """
        ...

    @property
    def gone_sections(self) -> list[str]:
        """
        Section ids the mapping gives a short name that the table lacks.

        This property does not raise.

        Returns
        -------
        list[str]
            Section ids as the mapping writes them.
        """
        ...

    def to_json(self) -> str:
        """Serialize to canonical JSON.

        Returns
        -------
        str
            Payload accepted by :meth:`from_json`. A list that is empty is
            left out, so a diff with nothing in it is ``{}``.

        Raises
        ------
        ValueError
            If serialization fails.

        """
        ...

    @staticmethod
    def from_json(json: str, /) -> MappingDiff:
        """
        Load a diff from its JSON document.

        Parameters
        ----------
        json : str
            One diff, as :meth:`to_json` writes it. Unknown fields are
            rejected.

        Returns
        -------
        MappingDiff
            The diff.

        Raises
        ------
        ValueError
            If the payload is malformed.

        Examples
        --------
        >>> from finstack_quant.statements import MappingDiff
        >>> MappingDiff.from_json('{"gone_sections": ["Key metrics"]}').gone_sections
        ['Key metrics']

        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...
    def to_arrow(self) -> ArrowTable:
        """
        One row per change as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``change`` (``"new column"``, ``"column gone"``, ``"new row"``, ``"row gone"`` or ``"section gone"``), ``label`` (header, row label or section id), ``section`` (null for a column entry covering every section) and ``was`` (a gone row's item, kind or ``"ignored: <reason>"``; null otherwise), new columns first, then gone columns, new rows, gone rows and gone sections.

        Raises
        ------
        ValueError
            If the table cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        One row per change as a ``pandas.DataFrame``.

        Returns
        -------
        pd.DataFrame
            Columns ``change`` (``"new column"``, ``"column gone"``, ``"new row"``, ``"row gone"`` or ``"section gone"``), ``label`` (header, row label or section id), ``section`` (null for a column entry covering every section) and ``was`` (a gone row's item, kind or ``"ignored: <reason>"``; null otherwise), new columns first, then gone columns, new rows, gone rows and gone sections.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.

        Examples
        --------
        >>> from finstack_quant.statements import MappingDiff
        >>> diff = MappingDiff.from_json(
        ...     '{"new_rows":[{"source":"Leases","section":"balance","occurrence":1,"row":4}],'
        ...     '"gone_rows":[],"new_columns":[],"gone_columns":[],"gone_sections":[]}'
        ... )
        >>> diff.to_pandas()[["change", "label", "section"]].to_dict("records")
        [{'change': 'new row', 'label': 'Leases', 'section': 'balance'}]
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        One row per change as a ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            The same columns as :meth:`to_pandas`.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        One row per change as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            The same columns as :meth:`to_pandas`.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
