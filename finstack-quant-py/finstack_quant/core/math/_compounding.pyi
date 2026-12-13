"""Stub declarations mirroring ``finstack-quant-py/src/bindings/core/math/compounding.rs``."""

from __future__ import annotations

class Compounding:
    """
    Interest-rate compounding convention for curve zero rates, bond spread quotes, and scenario rate bindings.

    Examples
    --------
    >>> from finstack_quant.core.math import Compounding
    >>> str(Compounding.semi_annual())
    'semi_annual'
    >>> Compounding.periodic(4) == Compounding.quarterly()
    True
    """

    def __init__(self, label: str) -> None:
        """
        Construct from a canonical compounding label.

        Parameters
        ----------
        label : str
            Compounding label such as ``"simple"``, ``"continuous"``,
            ``"semi_annual"``, ``"quarterly"``, ``"monthly"``,
            or ``"periodic(n)"`` for a strictly positive integer ``n``.

        Raises
        ------
        ValueError
            If ``label`` is not a recognized compounding convention or specifies
            a non-positive frequency.

        Examples
        --------
        >>> from finstack_quant.core.math import Compounding
        >>> Compounding("semi_annual") == Compounding.semi_annual()
        True
        """
        ...

    @classmethod
    def simple(cls) -> Compounding:
        """
        Simple (non-compounded) interest convention.

        Returns
        -------
        Compounding
            The ``simple`` convention.

        Notes
        -----
        This method does not raise; it returns a fixed value.

        Examples
        --------
        >>> from finstack_quant.core.math import Compounding
        >>> str(Compounding.simple())
        'simple'
        """
        ...

    @classmethod
    def continuous(cls) -> Compounding:
        """
        Continuous compounding convention.

        Returns
        -------
        Compounding
            The ``continuous`` convention.

        Notes
        -----
        This method does not raise; it returns a fixed value.

        Examples
        --------
        >>> from finstack_quant.core.math import Compounding
        >>> str(Compounding.continuous())
        'continuous'
        """
        ...

    @classmethod
    def annual(cls) -> Compounding:
        """
        Annual periodic compounding (1 period per year).

        Returns
        -------
        Compounding
            The ``periodic(1)`` convention.

        Notes
        -----
        This method does not raise; it returns a fixed value.

        Examples
        --------
        >>> from finstack_quant.core.math import Compounding
        >>> Compounding.annual() == Compounding.periodic(1)
        True
        """
        ...

    @classmethod
    def semi_annual(cls) -> Compounding:
        """
        Semi-annual periodic compounding (2 periods per year).

        Returns
        -------
        Compounding
            The ``periodic(2)`` convention.

        Notes
        -----
        This method does not raise; it returns a fixed value.

        Examples
        --------
        >>> from finstack_quant.core.math import Compounding
        >>> str(Compounding.semi_annual())
        'semi_annual'
        """
        ...

    @classmethod
    def quarterly(cls) -> Compounding:
        """
        Quarterly periodic compounding (4 periods per year).

        Returns
        -------
        Compounding
            The ``periodic(4)`` convention.

        Notes
        -----
        This method does not raise; it returns a fixed value.

        Examples
        --------
        >>> from finstack_quant.core.math import Compounding
        >>> str(Compounding.quarterly())
        'quarterly'
        """
        ...

    @classmethod
    def monthly(cls) -> Compounding:
        """
        Monthly periodic compounding (12 periods per year).

        Returns
        -------
        Compounding
            The ``periodic(12)`` convention.

        Notes
        -----
        This method does not raise; it returns a fixed value.

        Examples
        --------
        >>> from finstack_quant.core.math import Compounding
        >>> str(Compounding.monthly())
        'monthly'
        """
        ...

    @classmethod
    def periodic(cls, periods_per_year: int) -> Compounding:
        """
        Periodic compounding with ``periods_per_year`` compounding periods per year.

        Parameters
        ----------
        periods_per_year : int
            Strictly positive integer number of compounding periods per year
            (e.g. ``1`` for annual, ``2`` for semi-annual, ``4`` for quarterly,
            ``12`` for monthly).

        Returns
        -------
        Compounding
            Periodic compounding convention with the requested frequency.

        Raises
        ------
        TypeError
            If *periods_per_year* is boolean or lacks a valid integer index.
        ValueError
            If ``periods_per_year`` is zero.
        OverflowError
            If ``periods_per_year`` is negative or exceeds a 32-bit unsigned integer.

        Examples
        --------
        >>> from finstack_quant.core.math import Compounding
        >>> Compounding.periodic(2) == Compounding.semi_annual()
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> Compounding:
        """
        Parse a compounding convention from canonical wire JSON.

        Parameters
        ----------
        json : str
            Canonical JSON string such as ``'"continuous"'``, ``'"simple"'``, or
            ``'{"periodic":2}'``.

        Returns
        -------
        Compounding
            Parsed compounding convention.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not match the ``Compounding`` schema.

        Examples
        --------
        >>> from finstack_quant.core.math import Compounding
        >>> Compounding.from_json('{"periodic":2}') == Compounding.semi_annual()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this compounding convention to canonical wire JSON.

        Returns
        -------
        str
            Canonical JSON string accepted by :meth:`from_json`.

        Notes
        -----
        This method does not raise for a well-formed value.
        """
        ...

    def __eq__(self, other: object) -> bool:
        """
        Structural equality on compounding convention.

        Parameters
        ----------
        other : object
            Value to compare; non-``Compounding`` values compare unequal.

        Returns
        -------
        bool
            ``True`` when both represent the same compounding convention.

        Raises
        ------
        None
            This method does not raise.
        """
        ...

    def __hash__(self) -> int:
        """
        Hash consistent with ``__eq__`` so values work as dict keys.

        Returns
        -------
        int
            Convention hash.

        Raises
        ------
        None
            This method does not raise.
        """
        ...

    def __str__(self) -> str:
        """
        Canonical compounding label (``"simple"``, ``"continuous"``, ``"semi_annual"``, ``"quarterly"``, ``"monthly"``, or ``"periodic(n)"``).

        Returns
        -------
        str
            Canonical label string.

        Notes
        -----
        This method does not raise.
        """
        ...

    def __repr__(self) -> str:
        """
        Return a concise debug representation.

        Returns
        -------
        str
            Constructor-style representation.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """
        Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
