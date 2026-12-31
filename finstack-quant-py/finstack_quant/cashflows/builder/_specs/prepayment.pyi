"""Stub declarations mirroring ``finstack-quant-py/src/bindings/cashflows/builder/specs/prepayment.rs``."""

from __future__ import annotations

from typing import Any
from finstack_quant._factory_only import _FactoryOnly

class PrepaymentModelSpec(_FactoryOnly):
    """
    Prepayment rate model used to project prepayments across a pool.

    Constructed via named factories (:meth:`constant_cpr`, :meth:`psa`,
    :meth:`lockout`) mirroring the Rust curve
    presets.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.cashflows.builder import PrepaymentModelSpec
    >>> json.loads(PrepaymentModelSpec.constant_cpr(0.06).to_json())["cpr"]
    0.06
    """

    @staticmethod
    def constant_cpr(cpr: float) -> PrepaymentModelSpec:
        """
        Constant CPR (Constant Prepayment Rate) with no seasoning curve.

        Parameters
        ----------
        cpr : float
            Annual prepayment rate as a decimal in ``[0, 1]`` (e.g. ``0.06`` for 6%).

        Returns
        -------
        PrepaymentModelSpec
            A prepayment model using a flat annual CPR.

        Raises
        ------
        ValueError
            If the rate is nonfinite or outside ``[0, 1]``.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.cashflows.builder import PrepaymentModelSpec
        >>> json.loads(PrepaymentModelSpec.constant_cpr(0.06).to_json())["cpr"]
        0.06
        """
        ...

    @staticmethod
    def psa(speed_multiplier: float) -> PrepaymentModelSpec:
        """
        PSA (Public Securities Association) seasoning curve.

        Annual CPR rises through loan month 30, then stays flat. Scaling
        the benchmark by the supplied speed caps annual CPR at one.

        Parameters
        ----------
        speed_multiplier : float
            Nonnegative multiple of the 100% PSA curve (``1.0`` = 100% PSA).

        Returns
        -------
        PrepaymentModelSpec
            A prepayment model driven by the PSA seasoning ramp.

        Raises
        ------
        ValueError
            If the multiplier is nonfinite or negative.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import PrepaymentModelSpec
        >>> PrepaymentModelSpec.psa(1.0) is not None
        True
        """
        ...

    @staticmethod
    def lockout(lockout_months: int, post_lockout_cpr: float) -> PrepaymentModelSpec:
        """
        Apply zero prepayments during the lockout and a constant CPR afterwards.

        Parameters
        ----------
        lockout_months : int
            Number of months with zero prepayment from origination.
        post_lockout_cpr : float
            Annual prepayment rate after lockout as a decimal in ``[0, 1]``.

        Returns
        -------
        PrepaymentModelSpec
            A prepayment model with a lockout followed by constant CPR.

        Raises
        ------
        OverflowError
            If *lockout_months* is outside the unsigned 32-bit integer range.
        ValueError
            If the post-lockout rate is nonfinite or outside ``[0, 1]``,
            regardless of lockout length.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import PrepaymentModelSpec
        >>> PrepaymentModelSpec.lockout(24, 0.10) is not None
        True
        """
        ...

    @staticmethod
    def abs(speed: float) -> PrepaymentModelSpec:
        """
        ABS convention: ``speed`` of the original loan count prepays each month,
        with SMM equal to speed divided by the remaining count fraction.
        From the first month that exhausts the count, SMM stays at one.

        Parameters
        ----------
        speed : float
            Monthly prepayment as a decimal fraction of the original loan count
            (``0.015`` = 1.5% ABS), in ``[0, 1]``.

        Returns
        -------
        PrepaymentModelSpec
            A prepayment model on the ABS curve.

        Raises
        ------
        ValueError
            If the speed is nonfinite or outside ``[0, 1]``.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.cashflows.builder import PrepaymentModelSpec
        >>> json.loads(PrepaymentModelSpec.abs(0.015).to_json())["speed"]
        0.015
        """
        ...

    @staticmethod
    def vector(annual_cpr: list[float]) -> PrepaymentModelSpec:
        """
        Set annual prepayment rates by seasoning month and hold the last rate to maturity.

        Parameters
        ----------
        annual_cpr : list[float]
            Nonempty sequence of annual rates in ``[0, 1]``, starting at month one.

        Returns
        -------
        PrepaymentModelSpec
            A prepayment model on the vector curve.

        Raises
        ------
        TypeError
            If ``annual_cpr`` is not a sequence of numbers.
        ValueError
            If the sequence is empty or any rate is nonfinite or outside ``[0, 1]``.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.cashflows.builder import PrepaymentModelSpec
        >>> json.loads(PrepaymentModelSpec.vector([0.05, 0.10]).to_json())["annual_cpr"]
        [0.05, 0.1]
        """
        ...

    def validate(self) -> None:
        """
        Validate the curve shape.

        Raises
        ------
        ValueError
            If a rate is non-finite or outside ``[0, 1]``, the ABS speed is out
            of range, or a vector is empty.
        """
        ...

    def smm(self, month: int) -> float:
        """
        Single-month mortality (SMM) for the supplied seasoning.

        Parameters
        ----------
        month : int
            One-based applied month after the chosen origin. ABS uses loan age.

        Returns
        -------
        float
            The single-month prepayment rate implied by this model at the
            given seasoning.

        Raises
        ------
        ValueError
            If the month is zero.
        OverflowError
            If the month is negative or exceeds 4,294,967,295.
        RuntimeError
            If the monthly rate is positive but too small to resolve.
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
        >>> from finstack_quant.cashflows.builder import PrepaymentModelSpec
        >>> isinstance(PrepaymentModelSpec.psa(1.0).to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> PrepaymentModelSpec:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        PrepaymentModelSpec
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed, contains unknown fields or describes an
            invalid prepayment curve, including an invalid post-lockout rate.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import PrepaymentModelSpec
        >>> value = PrepaymentModelSpec.psa(1.0)
        >>> PrepaymentModelSpec.from_json(value.to_json()).to_json() == value.to_json()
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
