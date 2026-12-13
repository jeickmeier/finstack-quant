"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements/coverage.rs``."""

from __future__ import annotations
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable

class MappingReport(_FactoryOnly):
    """What a model under construction covers of its taxonomy and of a metric registry.

    Returned by :meth:`ModelBuilder.coverage`. It says where each standard
    item gets its figures, which metrics can be computed and what the others
    lack, which imported rows have no standard home, and what looks wrong in
    the imported rows. Every status and finding code is a stable lower-case
    string, and every entry about a source row carries the row's position in
    its document, so a person or an agent can read the report, correct the
    mapping and import again.

    **Items.** One entry per taxonomy item, with ``status``:

    - ``"reported"``: mapped from source rows that hold a figure in at least
      one period.
    - ``"derived"``: not reported in any period; computed by the item's
      derivation.
    - ``"defined"``: a node the model defines itself under the item's id.
    - ``"no_data"``: the item resolves, but nothing it reads holds a figure
      in any period, as with a row reported only year to date.
    - ``"missing"``: the model has no node for the item.

    **Metrics.** One entry per registry metric, with ``status``:

    - ``"available"``: every reference resolves. This is about references,
      not values: a period with a missing input still has no value.
    - ``"no_data"``: every reference resolves, but an input holds no figure
      in any period, so the metric has no value anywhere. Decided from the
      model's definitions alone, erring towards ``"available"``.
    - ``"blocked"``: the formula reads something the model does not define.
      :meth:`ModelBuilder.add_available_metrics` leaves the metric out.

    **Findings.** ``"negative_item"``: an item whose normal sign is positive
    is negative in every period it is reported, a likely missed
    ``"sign": -1`` in the mapping. ``"repeated_row"``: two rows with one
    label in one section hold the same non-zero figures in every period, as
    when a parser repeats a row across a page break. ``"double_counted"``:
    two rows mapped to one item hold the same figures in every period, so
    the item counts one reported figure twice, as net income mapped from
    the income statement and again from the cash flow statement; ignore
    one. The same code marks one of three or more rows of an item that
    equals the signed sum of the others in every period the item is
    reported (every row holds a figure), within its tie-out tolerance: a
    total mapped beside its lines. A finding never changes a number.

    Examples
    --------
    >>> from finstack_quant.statements import ModelBuilder, Registry, Taxonomy
    >>> builder = ModelBuilder("acme").periods("2025Q1..Q2")
    >>> _ = builder.taxonomy(Taxonomy.load("corporate"))
    >>> _ = builder.value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
    >>> report = builder.coverage(Registry.with_builtins())
    >>> margin = next(m for m in report.metrics if m["id"] == "fin.gross_margin")
    >>> margin["status"], margin["missing"]
    ('blocked', [{'id': 'gross_profit', 'needs': ['cogs']}])
    >>> [item["id"] for item in report.items if item["status"] == "defined"]
    ['revenue']

    """

    @property
    def taxonomy(self) -> str | None:
        """
        Identifier of the builder's taxonomy.

        This property does not raise.

        Returns
        -------
        str | None
            Taxonomy identifier, such as ``"corporate"``; ``None`` when the
            builder has no taxonomy, in which case :attr:`items` is empty.
        """
        ...

    @property
    def items(self) -> list[dict[str, object]]:
        """
        Every item of the taxonomy, in taxonomy order.

        Each entry is a mapping with ``id``, ``name`` and ``status``, and,
        when they are not empty:

        - ``rows``: the source rows mapped to the item, each with ``node``
          (``src.<section>.<label>``), ``section``, ``label`` and ``row``
          (position in the section, from 1).
        - ``reported_periods``: periods in which every mapped row holds a
          reported figure.
        - ``derivation``: the formula the item falls back to, when all its
          inputs are defined.
        - ``derived_periods``: periods in which the item takes its
          derivation, because no figure was reported and no forecast of its
          own applies. Whether the derivation has a value there depends on
          its inputs in that period.
        - ``cumulative``: nodes holding the rows' year-to-date and
          last-twelve-months figures (``.ytd``, ``.ltm``), which the item
          does not read.
        - ``needs``: for a missing item with a derivation, the undefined
          items its derivation chain ends in.
        - ``blocks``: for a missing item, the metrics blocked for want of it.

        This property does not raise.

        Returns
        -------
        list[dict[str, object]]
            One mapping per taxonomy item.
        """
        ...

    @property
    def metrics(self) -> list[dict[str, object]]:
        """
        Every metric of the registry, in registry order.

        Each entry is a mapping with ``id``, ``name`` and ``status``. A
        blocked metric has ``missing``: one entry per undefined input, with
        its ``id`` and, when the input is a derivable item or another
        blocked metric, ``needs``, the undefined identifiers that chain ends
        in. A metric with no data has ``no_data``: the items or nodes it
        reads, directly or through other formulas, that hold no figure in
        any period.

        This property does not raise.

        Returns
        -------
        list[dict[str, object]]
            One mapping per registry metric.
        """
        ...

    @property
    def unmapped(self) -> list[dict[str, object]]:
        """
        Imported source rows kept with no standard item, in import order.

        This property does not raise.

        Returns
        -------
        list[dict[str, object]]
            One mapping per row, with ``node``, ``section``, ``label`` and
            ``row`` (position in the section, from 1).
        """
        ...

    @property
    def findings(self) -> list[dict[str, object]]:
        """
        Warnings about the imported rows.

        This property does not raise.

        Returns
        -------
        list[dict[str, object]]
            One mapping per finding, with ``code`` (``"negative_item"``,
            ``"repeated_row"`` or ``"double_counted"``), ``message``, ``rows`` (the source rows
            concerned, as in :attr:`unmapped`) and, for a finding about an
            item, ``item``.
        """
        ...

    def to_items_table(self) -> ArrowTable:
        """
        Export one row per taxonomy item as an ``ArrowTable``.

        Columns: ``item``, ``name``, ``status``, ``rows`` (the ``src.*``
        nodes), ``reported_periods``, ``derivation``, ``derived_periods``,
        ``cumulative``, ``needs`` and ``blocks``. A list is one text cell,
        joined with ``", "``; an empty list is null.

        Returns
        -------
        ArrowTable
            One row per item of :attr:`items`.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def to_metrics_table(self) -> ArrowTable:
        """
        Export one row per registry metric as an ``ArrowTable``.

        Columns: ``metric``, ``name``, ``status``, ``missing`` (the undefined
        inputs of a blocked metric), ``needs`` (what those inputs would
        resolve from) and ``no_data``. A list is one text cell, joined with
        ``", "``; an empty list is null.

        Returns
        -------
        ArrowTable
            One row per metric of :attr:`metrics`.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def to_unmapped_table(self) -> ArrowTable:
        """
        Export one row per unmapped source row as an ``ArrowTable``.

        Columns: ``node``, ``section``, ``label`` and ``row`` (integer
        position in the section, from 1).

        Returns
        -------
        ArrowTable
            One row per entry of :attr:`unmapped`; the documented columns
            with zero rows when there is none.

        Raises
        ------
        ValueError
            If a row position does not fit a signed 64-bit integer.
        """
        ...

    def to_findings_table(self) -> ArrowTable:
        """
        Export one row per finding as an ``ArrowTable``.

        Columns: ``code``, ``item`` (null for a finding about rows only),
        ``rows`` (the ``src.*`` nodes, joined with ``", "``) and ``message``.

        Returns
        -------
        ArrowTable
            One row per entry of :attr:`findings`; the documented columns
            with zero rows when there is none.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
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
    def from_json(json: str, /) -> MappingReport:
        """
        Load a report from its JSON document.

        Parameters
        ----------
        json : str
            One report, as :meth:`to_json` writes it. Unknown fields are
            rejected.

        Returns
        -------
        MappingReport
            The report.

        Raises
        ------
        ValueError
            If the payload is malformed or names an unknown status or
            finding code.

        Examples
        --------
        >>> from finstack_quant.statements import MappingReport
        >>> report = MappingReport.from_json('{"items": [], "metrics": [], "unmapped": [], "findings": []}')
        >>> report.taxonomy is None, report.to_metrics_table().to_polars().columns
        (True, ['metric', 'name', 'status', 'missing', 'needs', 'no_data'])

        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
