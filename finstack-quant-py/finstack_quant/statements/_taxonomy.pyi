"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements/taxonomy.rs``."""

from __future__ import annotations

from finstack_quant.core.table import ArrowTable
from collections.abc import Mapping, Sequence
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.statements._source import SourceTable

class Taxonomy(_FactoryOnly):
    """The standard line items of one statement layout.

    Each item states the statement it is reported on, whether it is a flow
    or a balance, the labels borrowers report it under, and, where the item
    is an accounting identity over other items, the formula that derives it.
    The bundled ``fin.*`` metrics read these items as their inputs. Set one
    on a model with :meth:`ModelBuilder.taxonomy`.

    Examples
    --------
    >>> from finstack_quant.statements import Taxonomy
    >>> taxonomy = Taxonomy.load("corporate")
    >>> taxonomy.id
    'corporate'
    >>> ebitda = next(item for item in taxonomy.items if item["id"] == "ebitda")
    >>> ebitda["derivation"]
    'ebit + depreciation_amortization'

    """

    @staticmethod
    def load(id: str) -> Taxonomy:
        """Load a bundled taxonomy variant.

        Parameters
        ----------
        id:
            Variant identifier, one of :meth:`builtin_ids`, such as
            ``"corporate"``. Matched exactly.

        Returns
        -------
        Taxonomy
            The validated bundled taxonomy.

        Raises
        ------
        KeyError
            If ``id`` is not a bundled variant. The message lists them.

        Examples
        --------
        >>> from finstack_quant.statements import Taxonomy
        >>> len(Taxonomy.load("corporate").items)
        47
        """
        ...

    @staticmethod
    def builtin_ids() -> list[str]:
        """List the bundled taxonomy variants.

        Returns
        -------
        list[str]
            Variant identifiers accepted by :meth:`load`.

        Notes
        -----
        This accessor does not raise.

        Examples
        --------
        >>> from finstack_quant.statements import Taxonomy
        >>> Taxonomy.builtin_ids()
        ['corporate']
        """
        ...

    def suggest(self, source: SourceTable) -> list[dict[str, object]]:
        """Propose a standard item for each row of a reported table.

        A label is compared with every item's aliases, name and id as sets
        of words: case, punctuation and footnote marks are dropped, common
        abbreviations are written out (``D&A``, ``SG&A``, ``PP&E``,
        ``Rev.``), connecting words are dropped and plurals made singular,
        so ``"Revenues, net"`` is ``"net revenue"``. The score of an item is
        the share of the distinct words of the label and of its closest
        alias that both have.

        Nothing is applied, and no sign, scale, period or total is proposed.
        The analyst or agent who writes the :class:`SourceMapping` states
        those, and :func:`taxonomy_checks` judges the result.

        Parameters
        ----------
        source : SourceTable
            The reported document. Each row that holds a cell gets one
            entry, in table order; a row with no cell at all (a heading row)
            gets none.

        Returns
        -------
        list[dict[str, object]]
            One mapping per row with ``source`` (the label as reported),
            ``section`` (the section id as the table has it), ``occurrence``
            and ``row`` (both counted from 1), ``status``, and, when present,
            ``to`` and ``candidates``. ``source``, ``section`` and
            ``occurrence`` are the keys a mapping row names the row by;
            where the mapping's ``sections`` renames the section, the row
            takes the new name.

            ``status`` is ``"exact"`` when the label names exactly one item
            and no earlier row of the table does, in which case ``to`` is
            that item; ``"repeated"`` when it names an item an earlier row
            already names (net income on the cash flow statement), where
            mapping both rows would add them together; ``"ranked"`` when it
            only shares words with items, or names more than one; and
            ``"none"`` when no item shares enough words. A label names the
            item that has it as an alias as written, or failing that the
            items with an alias of the same words.

            ``candidates`` lists at most three items, best first, each a
            mapping with ``item``, ``score`` (from ``0.5`` to ``1.0``, where
            ``1.0`` means the same words) and ``alias`` (the alias, name or
            id that scored). Equal scores are in taxonomy order.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.statements import SourceTable, Taxonomy
        >>> source = SourceTable.from_rows(
        ...     "income",
        ...     ["FY2024"],
        ...     [("Revenues, net", [1200.0]), ("Adjusted EBITDA", [300.0]), ("Goodwill", [50.0])],
        ... )
        >>> rows = Taxonomy.load("corporate").suggest(source)
        >>> [(row["source"], row["status"], row.get("to")) for row in rows]
        [('Revenues, net', 'exact', 'revenue'), ('Adjusted EBITDA', 'ranked', None), ('Goodwill', 'none', None)]
        >>> rows[1]["candidates"]
        [{'item': 'ebitda', 'score': 0.5, 'alias': 'ebitda'}]
        """
        ...

    def with_aliases(self, aliases: Mapping[str, Sequence[str]]) -> Taxonomy:
        """Return the taxonomy with a firm's extra aliases added to its items.

        Aliases feed :meth:`suggest`, so the labels one borrower's confirmed
        mapping used can be proposed for the next borrower. The variant id,
        the items and their derivations do not change, so the result stands
        in for the original wherever a mapping names it. This taxonomy is
        not modified. Storing the aliases is the caller's job.

        Parameters
        ----------
        aliases : Mapping[str, Sequence[str]]
            Item id to the labels to add, as a borrower writes them, such as
            ``{"revenue": ["Fee income"]}``. A label the item already has,
            ignoring case and with punctuation read as a space, is skipped,
            so adding
            the same aliases twice changes nothing.

        Returns
        -------
        Taxonomy
            A new taxonomy with the labels added.

        Raises
        ------
        ValueError
            If an id is not an item of this taxonomy, a label is blank, or a
            label is already an alias of another item.

        Examples
        --------
        >>> from finstack_quant.statements import SourceTable, Taxonomy
        >>> source = SourceTable.from_rows("income", ["FY2024"], [("Fee income", [1200.0])])
        >>> taxonomy = Taxonomy.load("corporate")
        >>> taxonomy.suggest(source)[0]["status"]
        'none'
        >>> taught = taxonomy.with_aliases({"revenue": ["Fee income"]})
        >>> taught.suggest(source)[0]["to"]
        'revenue'
        """
        ...

    @property
    def id(self) -> str:
        """
        Variant identifier, such as ``"corporate"``.

        This property does not raise.

        Returns
        -------
        str
            Variant identifier.
        """
        ...

    @property
    def items(self) -> list[dict[str, object]]:
        """
        The standard line items, in statement order.

        Each item is a mapping with ``id`` (the node id the item has in a
        model), ``name``, ``statement`` (``"income"``, ``"balance"``,
        ``"cash_flow"`` or ``"debt_service"``), ``kind`` (``"flow"`` or
        ``"stock"``), ``normal_sign`` (``"positive"`` or ``"either"``), and,
        when present, ``description``, ``aliases`` (labels borrowers report
        the item under) and ``derivation`` (a formula over other items that
        equals this item by accounting identity).

        This property does not raise.

        Returns
        -------
        list[dict[str, object]]
            One mapping per item.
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
    def from_json(json: str, /) -> Taxonomy:
        """
        Load and validate a taxonomy document, such as a firm's own variant.

        Parameters
        ----------
        json : str
            One taxonomy document: an object with ``id``, ``schema_version``
            (``1``) and ``items``. Unknown fields are rejected.

        Returns
        -------
        Taxonomy
            The validated taxonomy.

        Raises
        ------
        ValueError
            If the payload is malformed, an item id is repeated or is not a
            valid unqualified node id, an alias is blank or folds to the same
            label as another alias, a derivation does not parse or reads
            something that is not an item, or the derivations form a cycle.

        Examples
        --------
        >>> from finstack_quant.statements import Taxonomy
        >>> Taxonomy.from_json("{")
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

def suggestions_table(rows: list[dict[str, object]]) -> ArrowTable:
    """Tabulate the suggestions of :meth:`Taxonomy.suggest`: one row per entry.

    Wraps Rust ``source::suggestions_table``.

    Parameters
    ----------
    rows : list[dict[str, object]]
        The list :meth:`Taxonomy.suggest` returns.

    Returns
    -------
    ArrowTable
        Columns ``section``, ``source`` (label as reported), ``occurrence``
        and ``row`` (counted from 1), ``status`` (``"exact"``,
        ``"repeated"``, ``"ranked"`` or ``"none"``), ``to`` (the proposed
        item, null unless ``"exact"``), ``candidates`` (candidate item ids
        best first, joined by ``", "``; empty without one), and ``score`` and
        ``alias`` of the best candidate (null without one).

    Raises
    ------
    ValueError
        If ``rows`` is not a list of suggestions.

    Examples
    --------
    >>> from finstack_quant.statements import SourceTable, Taxonomy, suggestions_table
    >>> source = SourceTable.from_rows(
    ...     "income",
    ...     ["FY2024"],
    ...     [("Revenues, net", [1200.0]), ("Goodwill", [50.0])],
    ... )
    >>> table = suggestions_table(Taxonomy.load("corporate").suggest(source)).to_pandas()
    >>> table[["source", "status"]].values.tolist(), table["to"][0], bool(table["to"].isna()[1])
    ([['Revenues, net', 'exact'], ['Goodwill', 'none']], 'revenue', True)
    """
    ...
