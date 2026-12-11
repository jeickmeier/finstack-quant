"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements/taxonomy.rs``."""

from __future__ import annotations
from finstack_quant._factory_only import _FactoryOnly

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
