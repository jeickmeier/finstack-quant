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

    def df_from_rate(self, rate: float, t: float) -> float:
        """
        Discount factor for a rate quoted in this convention.

        Parameters
        ----------
        rate : float
            Annual rate as a decimal (``0.05`` is 5%).
        t : float
            Non-negative maturity in years.

        Returns
        -------
        float
            Value today of 1 paid at ``t``.

        Raises
        ------
        TypeError
            If ``rate`` or ``t`` is not a real number.
        ValueError
            If an input is not finite, ``t`` is negative, or the rate is below
            the lowest this convention allows.
        RuntimeError
            If a required intermediate or the positive factor is outside binary64 range.

        Examples
        --------
        >>> from finstack_quant.core.math import Compounding
        >>> round(Compounding.simple().df_from_rate(0.05, 2.0), 6)
        0.909091
        """
        ...

    def rate_from_df(self, df: float, t: float) -> float:
        """
        Rate in this convention that reproduces a discount factor.

        Parameters
        ----------
        df : float
            Positive discount factor.
        t : float
            Positive maturity in years.

        Returns
        -------
        float
            Annual rate as a decimal.

        Raises
        ------
        TypeError
            If ``df`` or ``t`` is not a real number.
        ValueError
            If ``df`` or ``t`` is not finite and positive.
        RuntimeError
            If the rate cannot be represented within the convention's domain.

        Examples
        --------
        >>> from finstack_quant.core.math import Compounding
        >>> round(Compounding.annual().rate_from_df(1 / 1.05**2, 2.0), 6)
        0.05
        """
        ...

    def convert_rate(self, rate: float, t: float, to: Compounding | str) -> float:
        """
        Restate a rate from this convention in another, at the same discount factor.

        Parameters
        ----------
        rate : float
            Annual rate in this convention, as a decimal.
        t : float
            Non-negative maturity in years. It matters only when either side is
            simple.
        to : Compounding | str
            Target convention or its label, such as ``"continuous"``.

        Returns
        -------
        float
            Equivalent annual rate in ``to``, as a decimal.

        Raises
        ------
        TypeError
            If an argument has the wrong type.
        ValueError
            If the label is unknown, an input is not finite, ``t`` is negative,
            or the source rate is outside its convention's domain.
        RuntimeError
            If the converted rate cannot be represented in the target convention.

        Examples
        --------
        >>> from finstack_quant.core.math import Compounding
        >>> round(Compounding.semi_annual().convert_rate(0.05, 2.0, Compounding.annual()), 6)
        0.050625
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
