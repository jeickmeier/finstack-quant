"""
Core finstack_quant types: rates, identifiers, credit ratings, and attributes.

Provides typed wrappers for financial primitives used throughout the
``finstack_quant`` library.

Example::

    >>> from finstack_quant.core.types import Rate, Bps
    >>> r = Rate(0.05)
    >>> r.as_percent
    5.0
    >>> r.as_bp
    500.0
    >>> Bps(250).as_decimal
    0.025

Examples
--------
>>> from finstack_quant.core.types import Rate
>>> Rate("5%") == Rate.from_percent(5.0) == Rate("500bp")
True

"""

from __future__ import annotations

from typing import Optional, Union
from finstack_quant._factory_only import _FactoryOnly

__all__ = [
    "Rate",
    "Bps",
    "CreditRating",
    "Attributes",
]

class Rate:
    """
    A financial rate expressed as a decimal fraction (``0.05`` is 5% / 500 bp).

    Immutable, hashable, ordered value type. Supports checked arithmetic
    (``+``/``-`` with ``Rate`` or ``Bps``, ``*``/``/`` by ``float``) and
    conversion between decimal, percent and basis-point representations.
    Serializes as a bare JSON number and is picklable.

    Parameters
    ----------
    value : float | str
        Decimal fraction (``0.05``) or a quote string ``"5%"``, ``"25bp"``,
        ``"25bps"`` or ``"0.05"`` (units case-insensitive; fractional bp such
        as ``"62.5bp"`` accepted).

    Raises
    ------
    ValueError
        If *value* is not finite or the string cannot be parsed.
    TypeError
        If *value* is boolean, complex or neither a real number nor a quote string.

    Examples
    --------
    >>> from finstack_quant.core.types import Rate, Bps
    >>> Rate("5%") == Rate(0.05)
    True
    >>> (Rate(0.05) + Bps(25)).as_bp
    525.0
    """

    ZERO: Rate
    """Zero rate (0% as a decimal rate)."""

    def __init__(self, value: Union[float, str]) -> None:
        """
        Construct a rate from a decimal fraction or a quote string.

        Parameters
        ----------
        value : float | str
            Decimal fraction (``0.05`` for 5%) or ``"5%"`` / ``"25bp"`` /
            ``"25bps"`` / ``"0.05"``.

        Raises
        ------
        ValueError
            If *value* is not finite or the string cannot be parsed.
        TypeError
            If *value* is boolean, complex or neither a real number nor a quote string.
        """
        ...

    @classmethod
    def from_percent(cls, percent: float) -> Rate:
        """
        Build from a percent value.

        Parameters
        ----------
        percent : float
            Rate in percent (e.g. ``5.0`` for 5%).

        Returns
        -------
        Rate
            Rate stored as ``percent / 100`` in decimal-rate form.

        Raises
        ------
        ValueError
            If *percent* is not finite.

        Examples
        --------
        >>> from finstack_quant.core.types import Rate
        >>> Rate.from_percent(5.0).as_decimal
        0.05

        """
        ...

    @classmethod
    def from_bp(cls, bp: float) -> Rate:
        """
        Build from a basis-point quote with one binary64 ``bp / 10000``.

        Parameters
        ----------
        bp : float
            Basis points (e.g. ``500`` for 5%); fractional quotes such as
            ``62.5`` are accepted. ``bool`` is rejected.

        Returns
        -------
        Rate
            Rate stored as ``bp / 10_000`` in decimal-rate form.

        Raises
        ------
        TypeError
            If *bp* is not a number, or is a ``bool``.
        ValueError
            If *bp* is not finite, or a nonzero quote rounds to zero.

        Examples
        --------
        >>> from finstack_quant.core.types import Rate
        >>> Rate.from_bp(25).as_decimal
        0.0025
        """
        ...

    @staticmethod
    def from_json(json: str) -> Rate:
        """
        Deserialize from JSON (a bare decimal number such as ``0.05``).

        Parameters
        ----------
        json : str
            JSON number text.

        Returns
        -------
        Rate
            Parsed rate.

        Raises
        ------
        ValueError
            If *json* is not a finite number.

        Examples
        --------
        >>> from finstack_quant.core.types import Rate
        >>> Rate.from_json(Rate(0.05).to_json()).as_decimal
        0.05
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to JSON (the bare decimal number).

        Returns
        -------
        str
            JSON number text such as ``"0.05"``.

        Raises
        ------
        ValueError
            If serialization fails (cannot happen for a finite rate).
        """
        ...

    @property
    def as_decimal(self) -> float:
        """
        Rate as a decimal fraction.

        Returns
        -------
        float
            Rate as a decimal fraction.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def as_percent(self) -> float:
        """
        Rate as a percent value (``decimal * 100``).

        Returns
        -------
        float
            Rate in percentage points.

        Raises
        ------
        ValueError
            If the percent view overflows (a huge finite rate).
        """
        ...

    @property
    def as_bp(self) -> float:
        """
        Rate in fractional basis points (``decimal * 10000``), never rounded.

        The view need not round-trip bit-exactly to a whole quote; keep the
        original ``Bps`` when its integer identity matters.

        Returns
        -------
        float
            Basis points (``1.0`` = 0.01%).

        Raises
        ------
        ValueError
            If the basis-point view overflows.

        Examples
        --------
        >>> from finstack_quant.core.types import Rate
        >>> Rate("62.5bp").as_bp
        62.5
        """
        ...

    def abs(self) -> Rate:
        """
        Magnitude of the rate, discarding its sign (decimal units preserved).

        Returns
        -------
        Rate
            Non-negative rate of the same magnitude.

        Notes
        -----
        This method does not raise.
        """
        ...

    def is_zero(self) -> bool:
        """
        Return whether the rate is exactly zero.

        Returns
        -------
        bool
            ``True`` for ``Rate(0.0)``.

        Notes
        -----
        This method does not raise.
        """
        ...

    def is_positive(self) -> bool:
        """
        Return whether the rate is strictly positive.

        Returns
        -------
        bool
            ``True`` when ``as_decimal > 0``.

        Notes
        -----
        This method does not raise.
        """
        ...

    def is_negative(self) -> bool:
        """
        Return whether the rate is strictly negative.

        Returns
        -------
        bool
            ``True`` when ``as_decimal < 0``.

        Notes
        -----
        This method does not raise.
        """
        ...

    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object) -> bool: ...
    def __ne__(self, other: object) -> bool: ...
    def __lt__(self, other: Rate) -> bool: ...
    def __le__(self, other: Rate) -> bool: ...
    def __gt__(self, other: Rate) -> bool: ...
    def __ge__(self, other: Rate) -> bool: ...
    def __add__(self, other: Union[Rate, Bps]) -> Rate: ...
    def __sub__(self, other: Union[Rate, Bps]) -> Rate: ...
    def __mul__(self, rhs: float) -> Rate: ...
    def __rmul__(self, lhs: float) -> Rate: ...
    def __truediv__(self, rhs: float) -> Rate: ...
    def __neg__(self) -> Rate: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class Bps:
    """
    A value measured in whole basis points (1 bp = 0.0001 = 0.01%).

    Immutable, hashable, ordered value type. Integer-valued internally;
    fractional input is rejected rather than rounded. Serializes as a bare
    JSON integer and is picklable.

    Parameters
    ----------
    bp : float
        Whole basis-point value.

    Raises
    ------
    ValueError
        If *bp* is not finite or not a whole number of basis points. Use a
        decimal ``Rate`` (``Rate("62.5bp")``) for sub-bp precision.

    Examples
    --------
    >>> from finstack_quant.core.types import Bps
    >>> Bps(250).as_decimal
    0.025
    >>> Bps(250).as_percent
    2.5
    """

    ZERO: Bps
    """Zero basis points."""

    def __init__(self, bp: float) -> None:
        """
        Construct from a whole basis-point value.

        Parameters
        ----------
        bp : float
            Whole basis-point value.

        Raises
        ------
        TypeError
            If *bp* is not a number, or is a ``bool``.
        ValueError
            If *bp* is not finite or not a whole number of basis points.

        Examples
        --------
        >>> from finstack_quant.core.types import Bps
        >>> Bps(250).as_decimal
        0.025
        """
        ...

    @staticmethod
    def from_json(json: str) -> Bps:
        """
        Deserialize from JSON (a bare integer such as ``250``).

        Parameters
        ----------
        json : str
            JSON integer text.

        Returns
        -------
        Bps
            Parsed basis-point value.

        Raises
        ------
        ValueError
            If *json* is not an integer.

        Examples
        --------
        >>> from finstack_quant.core.types import Bps
        >>> Bps.from_json("250") == Bps(250)
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to JSON (the bare integer basis-point quote).

        Returns
        -------
        str
            JSON integer text such as ``"250"``.

        Raises
        ------
        ValueError
            If serialization fails (cannot happen for a valid value).
        """
        ...

    @property
    def as_decimal(self) -> float:
        """
        Value as a decimal fraction.

        Returns
        -------
        float
            Value as a decimal fraction.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.core.types import Bps
        >>> Bps(250).as_decimal
        0.025
        """
        ...

    @property
    def as_bp(self) -> int:
        """
        Value as whole basis points.

        Returns
        -------
        int
            Value as whole basis points.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.core.types import Bps
        >>> Bps(250).as_bp
        250
        """
        ...

    @property
    def as_percent(self) -> float:
        """
        Value in percent units (``Bps(250).as_percent == 2.5``).

        Returns
        -------
        float
            The same spread expressed in percent, i.e. basis points divided
            by 100 (100 bp is ``1.0``).

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def as_rate(self) -> Rate:
        """
        Value as a decimal ``Rate``.

        Returns
        -------
        Rate
            ``Rate(bp / 10_000)``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def checked_abs(self) -> Bps:
        """
        Magnitude of the spread, discarding its sign (Rust ``Bps::checked_abs``).

        Returns
        -------
        Bps
            Non-negative basis points of the same magnitude.

        Raises
        ------
        ValueError
            If the quote is ``-2147483648`` bp, whose magnitude has no 32-bit
            representation.

        Examples
        --------
        >>> from finstack_quant.core.types import Bps
        >>> Bps(-25).checked_abs().as_bp
        25
        """
        ...

    def is_zero(self) -> bool:
        """
        Return whether exactly zero basis points.

        Returns
        -------
        bool
            ``True`` for ``Bps(0)``.

        Notes
        -----
        This method does not raise.
        """
        ...

    def is_positive(self) -> bool:
        """
        Return whether strictly positive.

        Returns
        -------
        bool
            ``True`` when ``as_bp > 0``.

        Notes
        -----
        This method does not raise.
        """
        ...

    def is_negative(self) -> bool:
        """
        Return whether strictly negative.

        Returns
        -------
        bool
            ``True`` when ``as_bp < 0``.

        Notes
        -----
        This method does not raise.
        """
        ...

    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object) -> bool: ...
    def __ne__(self, other: object) -> bool: ...
    def __lt__(self, other: Bps) -> bool: ...
    def __le__(self, other: Bps) -> bool: ...
    def __gt__(self, other: Bps) -> bool: ...
    def __ge__(self, other: Bps) -> bool: ...
    def __add__(self, other: Bps) -> Bps: ...
    def __sub__(self, other: Bps) -> Bps: ...
    def __mul__(self, rhs: int) -> Bps: ...
    def __rmul__(self, lhs: int) -> Bps: ...
    def __truediv__(self, rhs: int) -> Bps: ...
    def __neg__(self) -> Bps: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class CreditRating(_FactoryOnly):
    """
    Generic long-term credit rating: the rated ladder ``AAA`` (0) through ``C``
    (20) and ``D`` (21), plus ``NR`` (unrated status, off the ladder).

    Immutable, hashable enum-style type with class attributes for each level.
    Rated values are ordered by quality, so a *smaller* rating is a
    *stronger* credit: ``AAA < AA+ < ... < CC < C < D``. ``NR`` equals itself
    but is not ordered against a rated value: ``<``, ``<=``, ``>`` and ``>=``
    between ``NR`` and a rated value raise ``TypeError``. ``NR`` is neither
    investment nor speculative grade. Equality and ordering compare
    ``CreditRating`` instances; parse string labels explicitly with
    ``CreditRating.from_name(label)``. Serializes as the quoted canonical label and is
    picklable.

    Examples
    --------
    >>> from finstack_quant.core.types import CreditRating
    >>> CreditRating.from_name("Baa1") == CreditRating.BBB_PLUS
    True
    >>> CreditRating.BBB.notches_to(CreditRating.BB)
    3
    >>> CreditRating.AAA < CreditRating.D
    True
    """

    AAA: CreditRating
    """Highest quality rating."""
    AA_PLUS: CreditRating
    """AA+ / Aa1."""
    AA: CreditRating
    """AA category."""
    AA_MINUS: CreditRating
    """AA- / Aa3."""
    A_PLUS: CreditRating
    """A+ / A1."""
    A: CreditRating
    """Single-A category."""
    A_MINUS: CreditRating
    """A- / A3."""
    BBB_PLUS: CreditRating
    """BBB+ / Baa1."""
    BBB: CreditRating
    """BBB category."""
    BBB_MINUS: CreditRating
    """BBB- / Baa3."""
    BB_PLUS: CreditRating
    """BB+ / Ba1."""
    BB: CreditRating
    """BB category."""
    BB_MINUS: CreditRating
    """BB- / Ba3."""
    B_PLUS: CreditRating
    """B+ / B1."""
    B: CreditRating
    """B category."""
    B_MINUS: CreditRating
    """B- / B3."""
    CCC_PLUS: CreditRating
    """CCC+ / Caa1."""
    CCC: CreditRating
    """CCC category."""
    CCC_MINUS: CreditRating
    """CCC- / Caa3."""
    CC: CreditRating
    """CC category."""
    C: CreditRating
    """C category."""
    D: CreditRating
    """Default rating."""
    NR: CreditRating
    """Not rated: explicit unrated status, outside the rated ladder."""

    @classmethod
    def from_name(cls, name: str) -> CreditRating:
        """
        Parse a rating string (case-insensitive, S&P/Fitch or Moody's notation).

        Parameters
        ----------
        name : str
            Canonical generic label (such as ``"BBB+"``), Moody's long-term
            spelling (such as ``"Baa1"``), or a status alias (``"unrated"``,
            ``"default"``). Outer whitespace and ASCII case are ignored.

        Returns
        -------
        CreditRating
            The rating corresponding to the supplied label.

        Raises
        ------
        ValueError
            If ``name`` is not supported. Bare Moody's rating families,
            internal spaces in a rated label, and rating modifiers are rejected.

        Examples
        --------
        >>> from finstack_quant.core.types import CreditRating
        >>> str(CreditRating.from_name("bbb+"))
        'BBB+'
        """
        ...

    @staticmethod
    def from_json(json: str) -> CreditRating:
        """
        Deserialize from JSON (a quoted S&P/Fitch label such as ``"BBB+"``).

        Parameters
        ----------
        json : str
            JSON string literal.

        Returns
        -------
        CreditRating
            Parsed rating.

        Raises
        ------
        ValueError
            If *json* is not a recognised rating label.

        Examples
        --------
        >>> from finstack_quant.core.types import CreditRating
        >>> CreditRating.from_json('"BBB+"') == CreditRating.BBB_PLUS
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to JSON (the quoted S&P/Fitch label).

        Returns
        -------
        str
            JSON string literal such as ``'"BBB+"'``.

        Raises
        ------
        ValueError
            If serialization fails (cannot happen for a valid rating).
        """
        ...

    def is_investment_grade(self) -> bool:
        """
        Return whether the rating is BBB- or better.

        Returns
        -------
        bool
            ``True`` for AAA through BBB-.

        Notes
        -----
        This method does not raise.
        """
        ...

    def is_speculative_grade(self) -> bool:
        """
        Return whether the rating is below BBB- (``NR`` is neither grade).

        Returns
        -------
        bool
            ``True`` for BB+ through D, ``False`` for NR.

        Notes
        -----
        This method does not raise.
        """
        ...

    def is_default(self) -> bool:
        """
        Return whether the rating is ``D``.

        Returns
        -------
        bool
            ``True`` only for ``CreditRating.D``.

        Notes
        -----
        This method does not raise.
        """
        ...

    def to_moodys_string(self) -> str:
        """
        Moody's-style label for this rating.

        Returns
        -------
        str
            e.g. ``"Baa1"`` for BBB+; ``"NR"`` stays ``"NR"``.

        Raises
        ------
        ValueError
            For ``D``: Moody's long-term scale has no D grade.
        """
        ...

    def notches_to(self, other: Union[CreditRating, str]) -> int:
        """
        Signed notch distance from this rating to *other*.

        Parameters
        ----------
        other : CreditRating | str
            Rating to measure against (a rating string is parsed).

        Returns
        -------
        int
            Positive when *other* is weaker, negative when stronger, zero when
            equal; ``a.notches_to(b) == -b.notches_to(a)``; ``C`` to ``D`` is
            one step.

        Raises
        ------
        ValueError
            If *other* is a string that is not a recognised rating, or either
            side is ``NR``.
        """
        ...

    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object) -> bool: ...
    def __ne__(self, other: object) -> bool: ...
    def __lt__(self, other: CreditRating) -> bool: ...
    def __le__(self, other: CreditRating) -> bool: ...
    def __gt__(self, other: CreditRating) -> bool: ...
    def __ge__(self, other: CreditRating) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[type[CreditRating], str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[CreditRating], str]]
            ``getattr``, the ``CreditRating`` type, and the name of its class constant.
        """
        ...

class Attributes:
    """
    User-defined tags and string metadata attached to instruments.

    Tags are a sorted set of labels; metadata is a sorted ``str -> str`` map.
    The mapping protocol (``attrs["key"]``, ``"key" in attrs``,
    ``len(attrs)``, :meth:`keys`, :meth:`items`) covers the metadata map.
    Selectors (:meth:`matches_selector`) accept ``"*"``, ``"tag:<name>"`` and
    ``"meta:<key>=<value>"``; unknown syntax matches nothing. Structural
    equality, JSON (``{"tags": [...], "meta": {...}}``) and pickle are
    supported.

    Examples
    --------
    >>> from finstack_quant.core.types import Attributes
    >>> attributes = Attributes()
    >>> attributes.add_tag("energy")
    >>> attributes.set_meta("desk", "credit")
    >>> (attributes["desk"], "desk" in attributes, attributes.tags, attributes.matches_selector("tag:energy"))
    ('credit', True, ['energy'], True)

    """

    def __init__(self) -> None:
        """
        Create an empty attribute set with no tags and no metadata.

        Notes
        -----
        Construction does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> Attributes:
        """
        Deserialize from JSON ``{"tags": [...], "meta": {...}}``.

        Parameters
        ----------
        json : str
            JSON object; both fields optional, unknown fields rejected.

        Returns
        -------
        Attributes
            Parsed attribute set.

        Raises
        ------
        ValueError
            If *json* is malformed or contains unknown fields.

        Examples
        --------
        >>> from finstack_quant.core.types import Attributes
        >>> Attributes.from_json('{"tags": ["energy"]}').has_tag("energy")
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to JSON; empty ``tags``/``meta`` parts are omitted.

        Returns
        -------
        str
            JSON object text (``"{}"`` for an empty set).

        Raises
        ------
        ValueError
            If serialization fails (cannot happen for a valid set).
        """
        ...

    @property
    def tags(self) -> list[str]:
        """
        Tags in sorted order.

        Returns
        -------
        list[str]
            Sorted tag labels.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def add_tag(self, tag: str) -> None:
        """
        Add a tag (no-op if already present).

        Parameters
        ----------
        tag : str
            Free-form, case-sensitive tag label (for example ``"energy"``).
            Tags are stored in a set, so re-adding an existing label leaves
            the attribute set unchanged; the empty string is accepted.

        Notes
        -----
        This method does not raise; it updates stored state in place.
        """
        ...

    def has_tag(self, tag: str) -> bool:
        """
        Return whether *tag* is present.

        Parameters
        ----------
        tag : str
            Free-form tag label to look up. Matching is exact and
            case-sensitive; no wildcard or prefix matching is applied.

        Returns
        -------
        bool
            ``True`` when the tag set contains *tag*.

        Notes
        -----
        This method does not raise.
        """
        ...

    def matches_selector(self, selector: str) -> bool:
        """
        Match against a selector string.

        Parameters
        ----------
        selector : str
            ``"*"`` (always true), ``"tag:<name>"`` (tag present) or
            ``"meta:<key>=<value>"`` (exact metadata match).

        Returns
        -------
        bool
            ``True`` on a match; unknown selector syntax returns ``False``.

        Notes
        -----
        This method does not raise.
        """
        ...

    def get_meta(self, key: str) -> Optional[str]:
        """
        Return a metadata value by key, or ``None`` when the key is absent.

        Parameters
        ----------
        key : str
            Metadata key.

        Returns
        -------
        str | None
            Value if present, otherwise ``None``.

        Notes
        -----
        This method does not raise; a missing result is ``None`` rather than an exception.
        """
        ...

    def set_meta(self, key: str, value: Union[str, int, float]) -> None:
        """
        Insert or replace a metadata entry.

        Parameters
        ----------
        key : str
            Metadata key.
        value : str | int | float
            Metadata value; non-string values are stored as ``str(value)``.

        Notes
        -----
        This method does not raise; it updates stored state in place.
        """
        ...

    def contains_meta_key(self, key: str) -> bool:
        """
        Return whether *key* exists in metadata.

        Parameters
        ----------
        key : str
            Metadata key.

        Returns
        -------
        bool
            ``True`` when the metadata map contains ``key``; otherwise ``False``.

        Notes
        -----
        This method does not raise; it returns ``True`` or ``False``.
        """
        ...

    def keys(self) -> list[str]:
        """
        Metadata keys in sorted order.

        Returns
        -------
        list[str]
            Metadata keys sorted lexicographically for deterministic iteration.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def items(self) -> list[tuple[str, str]]:
        """
        Metadata ``(key, value)`` pairs in sorted key order.

        Returns
        -------
        list[tuple[str, str]]
            Sorted key/value pairs.

        Notes
        -----
        This method does not raise.
        """
        ...

    def __getitem__(self, key: str) -> str:
        """Return the metadata value for *key*.

        Raises
        ------
        KeyError
            If *key* is absent.

        Returns
        -------
        str
        """
        ...
    def __contains__(self, key: str) -> bool:
        """Return whether *key* is a metadata key.

        Returns
        -------
        bool
        """
        ...
    def __eq__(self, other: object) -> bool:
        """Return whether two attribute sets have the same tags and metadata.

        Returns
        -------
        bool
        """
        ...
    def __ne__(self, other: object) -> bool: ...
    def __repr__(self) -> str:
        """Return a debug representation of this attribute set.

        Returns
        -------
        str
        """
        ...
    def __len__(self) -> int:
        """Return the number of metadata entries.

        Returns
        -------
        int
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
