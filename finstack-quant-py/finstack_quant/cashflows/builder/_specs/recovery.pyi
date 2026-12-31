"""Stub declarations mirroring ``finstack-quant-py/src/bindings/cashflows/builder/specs/recovery.rs``."""

from __future__ import annotations

from typing import Any
from finstack_quant._factory_only import _FactoryOnly

class RecoveryModelSpec(_FactoryOnly):
    """
    Recovery model specification for defaulted credit exposures.

    Use either flat recovery or severity by default month, together with
    the lag between default and the recovery cashflow.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import RecoveryModelSpec
    >>> spec = RecoveryModelSpec.constant(rate=0.40, lag_months=12)
    >>> spec.get_lag_months()
    12
    """

    @staticmethod
    def constant(rate: float, lag_months: int) -> RecoveryModelSpec:
        """
        Construct a constant model for recovery after default.

        Parameters
        ----------
        rate : float
            Decimal recovery fraction of defaulted par in [0, 1].
        lag_months : int
            Calendar months from default to receipt, including zero.

        Returns
        -------
        RecoveryModelSpec
            Validated recovery assumptions for all default vintages.

        Raises
        ------
        TypeError
            If any input has the wrong numeric type.
        ValueError
            If the primary input is empty, nonfinite or outside the unit interval.
        OverflowError
            If the lag is outside unsigned 32-bit integers.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import RecoveryModelSpec
        >>> RecoveryModelSpec.constant(0.4, 6).get_lag_months()
        6
        """
        ...

    @staticmethod
    def vector(severity_by_month: list[float], lag_months: int) -> RecoveryModelSpec:
        """
        Construct a vector model for recovery after default.

        Parameters
        ----------
        severity_by_month : list[float]
            Nonempty loss fractions in [0, 1], month one first, last held.
        lag_months : int
            Calendar months from default to receipt, including zero.

        Returns
        -------
        RecoveryModelSpec
            Validated recovery assumptions for all default vintages.

        Raises
        ------
        TypeError
            If any input has the wrong numeric type.
        ValueError
            If the primary input is empty, nonfinite or outside the unit interval.
        OverflowError
            If the lag is outside unsigned 32-bit integers.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import RecoveryModelSpec
        >>> RecoveryModelSpec.vector([0.5, 0.6], 6).get_lag_months()
        6
        """
        ...

    def get_rate(self, default_month: int) -> float:
        """
        Read the recovery fraction for a cohort at the time of economic default.

        Parameters
        ----------
        default_month : int
            Positive model month of default, independent of receipt lag.

        Returns
        -------
        float
            Decimal recovery fraction in [0, 1], using a rounded complement when secondary.

        Raises
        ------
        TypeError
            If the month is not an integer.
        ValueError
            If the month is zero.
        OverflowError
            If the month is outside unsigned 32-bit integers.
        """
        ...

    def get_severity(self, default_month: int) -> float:
        """
        Read the loss severity for a cohort at the time of economic default.

        Parameters
        ----------
        default_month : int
            Positive model month of default, independent of receipt lag.

        Returns
        -------
        float
            Decimal loss severity in [0, 1], using a rounded complement when secondary.

        Raises
        ------
        TypeError
            If the month is not an integer.
        ValueError
            If the month is zero.
        OverflowError
            If the month is outside unsigned 32-bit integers.
        """
        ...

    def get_lag_months(self) -> int:
        """
        Read the lag between default and recovery cash receipt.

        Returns
        -------
        int
            Nonnegative lag in calendar months.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...

    def validate(self) -> None:
        """
        Recheck the selected flat recovery rate or the complete severity vector.

        Raises
        ------
        ValueError
            If a supplied curve is empty or any rate or severity is nonfinite
            or outside ``[0, 1]``.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON wire form.

        Returns
        -------
        str
            Strict-serde JSON document; round-trips through :meth:`from_json`.

        Raises
        ------
        ValueError
            If a field cannot be represented in JSON (non-finite float).

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import RecoveryModelSpec
        >>> isinstance(RecoveryModelSpec.constant(0.4, 12).to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> RecoveryModelSpec:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        RecoveryModelSpec
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed, contains unknown fields or describes an
            invalid recovery rate or severity vector.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import RecoveryModelSpec
        >>> value = RecoveryModelSpec.constant(0.4, 12)
        >>> RecoveryModelSpec.from_json(value.to_json()).to_json() == value.to_json()
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Pickle support via the JSON wire form (``from_json``, ``(to_json(),)``).

        Returns
        -------
        tuple
            ``(from_json, (json,))`` reconstructor pair.

        Raises
        ------
        ValueError
            If the value holds a non-finite float that JSON cannot carry.
        """
        ...
