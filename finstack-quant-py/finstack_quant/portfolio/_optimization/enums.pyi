"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/optimization/enums.rs``."""

from __future__ import annotations

from finstack_quant._factory_only import _FactoryOnly

class WeightingScheme(_FactoryOnly):
    """
    How optimization weights are defined.

    Examples
    --------
    >>> from finstack_quant.portfolio import WeightingScheme
    >>> str(WeightingScheme.VALUE_WEIGHT)
    'value_weight'
    """

    VALUE_WEIGHT: WeightingScheme
    """Weight positions by shares of gross absolute base-currency portfolio PV."""
    NOTIONAL_WEIGHT: WeightingScheme
    """Weight positions by signed shares of absolute deal notional converted to base currency."""
    UNIT_SCALING: WeightingScheme
    """Weights multiply each existing position's quantity; admits no candidates and needs an explicit budget."""

    def __eq__(self, other: object) -> bool:
        """Structural equality on the underlying Rust variant."""
        ...

    def __hash__(self) -> int:
        """Hash consistent with :meth:`__eq__` (usable as dict/set keys)."""
        ...

    def __str__(self) -> str:
        """Canonical snake-case label (``"value_weight"``, ``"notional_weight"``, or ``"unit_scaling"``)."""
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation (e.g. ``"WeightingScheme.VALUE_WEIGHT"``)."""
        ...

    def __reduce__(self) -> tuple[object, tuple[type[WeightingScheme], str]]:
        """Reconstruct this variant when unpickling via ``getattr``."""
        ...

class MissingMetricPolicy(_FactoryOnly):
    """
    Policy for handling positions missing required metrics.

    Examples
    --------
    >>> from finstack_quant.portfolio import MissingMetricPolicy
    >>> str(MissingMetricPolicy.STRICT)
    'strict'
    """

    ZERO: MissingMetricPolicy
    """Substitute ``0.0`` for each missing required metric."""
    EXCLUDE: MissingMetricPolicy
    """Exclude positions with missing required metrics."""
    STRICT: MissingMetricPolicy
    """Reject optimization when any required metric is missing."""

    def __eq__(self, other: object) -> bool:
        """Structural equality on the underlying Rust variant."""
        ...

    def __hash__(self) -> int:
        """Hash consistent with :meth:`__eq__` (usable as dict/set keys)."""
        ...

    def __str__(self) -> str:
        """Canonical snake-case label (``"zero"``, ``"exclude"``, or ``"strict"``)."""
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation (e.g. ``"MissingMetricPolicy.STRICT"``)."""
        ...

    def __reduce__(self) -> tuple[object, tuple[type[MissingMetricPolicy], str]]:
        """Reconstruct this variant when unpickling via ``getattr``."""
        ...

class Inequality(_FactoryOnly):
    """
    Inequality / equality operator (``<=``, ``>=``, ``==``).

    Examples
    --------
    >>> from finstack_quant.portfolio import Inequality
    >>> str(Inequality.LE)
    'le'
    >>> Inequality.from_name("<=") == Inequality.LE
    True
    """

    LE: Inequality
    """Less-than-or-equal inequality (``lhs <= rhs``)."""
    GE: Inequality
    """Greater-than-or-equal inequality (``lhs >= rhs``)."""
    EQ: Inequality
    """Equality constraint (``lhs == rhs``)."""

    @classmethod
    def from_name(cls, name: str) -> Inequality:
        """
        Parse an inequality from its name or symbol.

        Parameters
        ----------
        name : str
            ``"le"``/``"<="``, ``"ge"``/``">="`` or ``"eq"``/``"=="``.

        Returns
        -------
        Inequality
            Parsed inequality operator.

        Raises
        ------
        ValueError
            For any unrecognized operator label or symbol.

        Examples
        --------
        >>> from finstack_quant.portfolio import Inequality
        >>> Inequality.from_name("<=") == Inequality.LE
        True
        """
        ...

    def __eq__(self, other: object) -> bool:
        """Structural equality on the underlying Rust variant."""
        ...

    def __hash__(self) -> int:
        """Hash consistent with :meth:`__eq__` (usable as dict/set keys)."""
        ...

    def __str__(self) -> str:
        """Canonical snake-case label (``"le"``, ``"ge"``, or ``"eq"``)."""
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation (e.g. ``"Inequality.LE"``)."""
        ...

    def __reduce__(self) -> tuple[object, tuple[type[Inequality], str]]:
        """Reconstruct this variant when unpickling via ``getattr``."""
        ...

class TradeDirection(_FactoryOnly):
    """
    Trade direction from the signed quantity change (buy/sell/hold).

    Examples
    --------
    >>> from finstack_quant.portfolio import TradeDirection
    >>> str(TradeDirection.BUY)
    'buy'
    """

    BUY: TradeDirection
    """Direction for increasing the signed instrument quantity."""
    SELL: TradeDirection
    """Direction for decreasing the signed instrument quantity."""
    HOLD: TradeDirection
    """Hold/no-trade direction."""

    def __eq__(self, other: object) -> bool:
        """Structural equality on the underlying Rust variant."""
        ...

    def __hash__(self) -> int:
        """Hash consistent with :meth:`__eq__` (usable as dict/set keys)."""
        ...

    def __str__(self) -> str:
        """Canonical snake-case label (``"buy"``, ``"sell"``, or ``"hold"``)."""
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation (e.g. ``"TradeDirection.BUY"``)."""
        ...

    def __reduce__(self) -> tuple[object, tuple[type[TradeDirection], str]]:
        """Reconstruct this variant when unpickling via ``getattr``."""
        ...

class TradeType(_FactoryOnly):
    """
    Trade type (existing/new-position/close-out).

    Examples
    --------
    >>> from finstack_quant.portfolio import TradeType
    >>> str(TradeType.EXISTING)
    'existing'
    """

    EXISTING: TradeType
    """Trade adjusting an existing portfolio position."""
    NEW_POSITION: TradeType
    """Trade opening a new candidate position."""
    CLOSE_OUT: TradeType
    """Trade fully closing an existing position."""

    def __eq__(self, other: object) -> bool:
        """Structural equality on the underlying Rust variant."""
        ...

    def __hash__(self) -> int:
        """Hash consistent with :meth:`__eq__` (usable as dict/set keys)."""
        ...

    def __str__(self) -> str:
        """Canonical snake-case label (``"existing"``, ``"new_position"``, or ``"close_out"``)."""
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation (e.g. ``"TradeType.EXISTING"``)."""
        ...

    def __reduce__(self) -> tuple[object, tuple[type[TradeType], str]]:
        """Reconstruct this variant when unpickling via ``getattr``."""
        ...
