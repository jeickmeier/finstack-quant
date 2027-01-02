"""Stub declarations mirroring ``finstack-quant-py/src/bindings/scenarios/operation_spec/kinds.rs``."""

from __future__ import annotations

from finstack_quant._factory_only import _FactoryOnly

class CurveKind(_FactoryOnly):
    """
    Type of market curve targeted by a scenario operation.

    Examples
    --------
    >>> from finstack_quant.scenarios import CurveKind
    >>> str(CurveKind.DISCOUNT)
    'discount'
    >>> CurveKind.from_name("par_cds") == CurveKind.PAR_CDS
    True
    """

    DISCOUNT: CurveKind
    """Discount-factor (zero) curve."""
    FORWARD: CurveKind
    """Forward/projection rate curve."""
    PAR_CDS: CurveKind
    """Par CDS hazard/credit spread curve."""
    HAZARD_INTENSITY: CurveKind
    """Native hazard intensity parameters in annual decimal units."""
    INFLATION: CurveKind
    """Inflation curve."""
    COMMODITY: CurveKind
    """Commodity price curve."""

    @classmethod
    def from_name(cls, name: str) -> CurveKind:
        """
        Parse a canonical snake-case curve-kind label.

        Parameters
        ----------
        name : str
            One of ``"discount"``, ``"forward"``, ``"par_cds"``,
            ``"hazard_intensity"``, ``"inflation"``, or ``"commodity"``.

        Returns
        -------
        CurveKind
            Matching curve-kind variant.

        Raises
        ------
        ValueError
            If ``name`` is not a recognized curve kind.

        Examples
        --------
        >>> from finstack_quant.scenarios import CurveKind
        >>> CurveKind.from_name("par_cds") == CurveKind.PAR_CDS
        True
        """
        ...

    def __eq__(self, other: object) -> bool:
        """
        Variant equality; non-``CurveKind`` values compare unequal.

        Parameters
        ----------
        other : object
            Value to compare.

        Returns
        -------
        bool
            ``True`` when both are the same variant.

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
            Variant hash.

        Raises
        ------
        None
            This method does not raise.
        """
        ...

    def __str__(self) -> str:
        """
        Canonical snake-case wire label.

        Returns
        -------
        str
            Canonical label such as ``"discount"`` or ``"par_cds"``.
        """
        ...

    def __repr__(self) -> str:
        """
        Return a concise debug representation.

        Returns
        -------
        str
            Variant representation such as ``"CurveKind.DISCOUNT"``.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[type[CurveKind], str]]:
        """
        Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[CurveKind], str]]
            ``getattr``, followed by ``CurveKind`` and the constant name.
        """
        ...

class TenorMatchMode(_FactoryOnly):
    """
    How node-level curve shocks match requested tenors against curve pillars.

    Examples
    --------
    >>> from finstack_quant.scenarios import TenorMatchMode
    >>> str(TenorMatchMode.EXACT)
    'exact'
    >>> TenorMatchMode.from_name("interpolate") == TenorMatchMode.INTERPOLATE
    True
    """

    EXACT: TenorMatchMode
    """Require an exact pillar match."""
    INTERPOLATE: TenorMatchMode
    """Move every curve pillar by a shock curve through the requested nodes."""

    @classmethod
    def from_name(cls, name: str) -> TenorMatchMode:
        """
        Parse a canonical snake-case tenor-match-mode label.

        Parameters
        ----------
        name : str
            One of ``"exact"`` or ``"interpolate"``.

        Returns
        -------
        TenorMatchMode
            Matching tenor-match-mode variant.

        Raises
        ------
        ValueError
            If ``name`` is not a recognized tenor match mode.

        Examples
        --------
        >>> from finstack_quant.scenarios import TenorMatchMode
        >>> TenorMatchMode.from_name("interpolate") == TenorMatchMode.INTERPOLATE
        True
        """
        ...

    def __eq__(self, other: object) -> bool:
        """
        Variant equality; non-``TenorMatchMode`` values compare unequal.

        Parameters
        ----------
        other : object
            Value to compare.

        Returns
        -------
        bool
            ``True`` when both are the same variant.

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
            Variant hash.

        Raises
        ------
        None
            This method does not raise.
        """
        ...

    def __str__(self) -> str:
        """
        Canonical snake-case wire label.

        Returns
        -------
        str
            ``"exact"`` or ``"interpolate"``.
        """
        ...

    def __repr__(self) -> str:
        """
        Return a concise debug representation.

        Returns
        -------
        str
            Variant representation such as ``"TenorMatchMode.EXACT"``.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[type[TenorMatchMode], str]]:
        """
        Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[TenorMatchMode], str]]
            ``getattr``, followed by ``TenorMatchMode`` and the constant name.
        """
        ...

class TimeRollMode(_FactoryOnly):
    """
    How :meth:`OperationSpec.time_roll_forward` advances the valuation date.

    Examples
    --------
    >>> from finstack_quant.scenarios import TimeRollMode
    >>> str(TimeRollMode.CALENDAR_DAYS)
    'calendar_days'
    >>> TimeRollMode.from_name("modified_following") == TimeRollMode.MODIFIED_FOLLOWING
    True
    """

    EXACT_DATE: TimeRollMode
    """Use a literal, unadjusted civil date."""
    FOLLOWING: TimeRollMode
    """Adjust forward to an open date on the supplied calendar."""
    MODIFIED_FOLLOWING: TimeRollMode
    """Adjust forward unless it changes month, then adjust backward."""
    PRECEDING: TimeRollMode
    """Adjust backward to an open date on the supplied calendar."""
    MODIFIED_PRECEDING: TimeRollMode
    """Adjust backward unless it changes month, then adjust forward."""
    WEEKENDS_ONLY_MODIFIED_FOLLOWING: TimeRollMode
    """Apply Modified Following with Saturdays and Sundays closed."""
    CALENDAR_DAYS: TimeRollMode
    """Advance by calendar days."""

    @classmethod
    def from_name(cls, name: str) -> TimeRollMode:
        """
        Parse a canonical snake-case time-roll-mode label.

        Parameters
        ----------
        name : str
            One of ``exact_date``, ``calendar_days``, ``following``,
            ``modified_following``, ``preceding``, ``modified_preceding``
            or ``weekends_only_modified_following``.

        Returns
        -------
        TimeRollMode
            Matching time-roll-mode variant.

        Raises
        ------
        ValueError
            If ``name`` is not a recognized time roll mode.

        Examples
        --------
        >>> from finstack_quant.scenarios import TimeRollMode
        >>> TimeRollMode.from_name("modified_following") == TimeRollMode.MODIFIED_FOLLOWING
        True
        """
        ...

    def __eq__(self, other: object) -> bool:
        """
        Variant equality; non-``TimeRollMode`` values compare unequal.

        Parameters
        ----------
        other : object
            Value to compare.

        Returns
        -------
        bool
            ``True`` when both are the same variant.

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
            Variant hash.

        Raises
        ------
        None
            This method does not raise.
        """
        ...

    def __str__(self) -> str:
        """
        Canonical snake-case wire label.

        Returns
        -------
        str
            The explicit mode label, such as ``"calendar_days"``.
        """
        ...

    def __repr__(self) -> str:
        """
        Return a concise debug representation.

        Returns
        -------
        str
            Variant representation such as ``"TimeRollMode.MODIFIED_FOLLOWING"``.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[type[TimeRollMode], str]]:
        """
        Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[TimeRollMode], str]]
            ``getattr``, followed by ``TimeRollMode`` and the constant name.
        """
        ...
