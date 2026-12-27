"""Stub declarations mirroring ``finstack-quant-py/src/bindings/cashflows/builder/specs/default.rs``."""

from __future__ import annotations

from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.reporting.accessors import DefaultModelSpecPlots

class DefaultModelSpec(_FactoryOnly):
    """
    Default rate model used to project defaults across a pool or portfolio.

    Constructed via named factories (:meth:`constant_cdr`, :meth:`sda`,
    :meth:`vector`, ...) mirroring the Rust curve presets.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.cashflows.builder import DefaultModelSpec
    >>> json.loads(DefaultModelSpec.constant_cdr(0.02).to_json())["cdr"]
    0.02
    """

    @property
    def plot(self) -> DefaultModelSpecPlots:
        """
        Charts of this default model.

        ``model.plot(months)`` draws monthly default rates by seasoning.
        See :class:`~finstack_quant.reporting.accessors.DefaultModelSpecPlots`.

        Returns
        -------
        DefaultModelSpecPlots
            Chart helper bound to this default model.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @staticmethod
    def constant_cdr(cdr: float) -> DefaultModelSpec:
        """
        Constant CDR (Constant Default Rate) with no seasoning curve.

        Parameters
        ----------
        cdr : float
            Annual default rate as a decimal in ``[0, 1]`` (e.g. ``0.02`` for 2%).

        Returns
        -------
        DefaultModelSpec
            A default model using a flat annual CDR.

        Raises
        ------
        ValueError
            If the rate is nonfinite or outside ``[0, 1]``.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.cashflows.builder import DefaultModelSpec
        >>> json.loads(DefaultModelSpec.constant_cdr(0.02).to_json())["cdr"]
        0.02
        """
        ...

    @staticmethod
    def sda(speed_multiplier: float) -> DefaultModelSpec:
        """
        SDA (Standard Default Assumption) seasoning curve.

        Parameters
        ----------
        speed_multiplier : float
            Nonnegative multiple of the 100% SDA curve (``1.0`` = 100% SDA).

        Returns
        -------
        DefaultModelSpec
            A default model driven by the SDA seasoning ramp.

        Raises
        ------
        ValueError
            If the multiplier is nonfinite or negative, or the scaled peak
            annual default rate exceeds 100%.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import DefaultModelSpec
        >>> DefaultModelSpec.sda(1.0) is not None
        True
        """
        ...

    @staticmethod
    def vector(monthly_cdr: list[float]) -> DefaultModelSpec:
        """
        Set annual default rates by seasoning month and hold the last rate to maturity.

        Parameters
        ----------
        monthly_cdr : list[float]
            Nonempty sequence of annual rates in ``[0, 1]``, starting at month one.

        Returns
        -------
        DefaultModelSpec
            A default model on the vector curve.

        Raises
        ------
        TypeError
            If ``monthly_cdr`` is not a sequence of numbers.
        ValueError
            If the sequence is empty or any rate is nonfinite or outside ``[0, 1]``.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.cashflows.builder import DefaultModelSpec
        >>> json.loads(DefaultModelSpec.vector([0.01, 0.02]).to_json())["monthly_cdr"]
        [0.01, 0.02]
        """
        ...

    @staticmethod
    def cumulative_loss(cumulative_net_loss_pct: list[float], severity: float) -> DefaultModelSpec:
        """
        Cumulative net-loss curve; defaults are the loss increments grossed up
        by severity.

        Parameters
        ----------
        cumulative_net_loss_pct : list[float]
            Cumulative loss in percent of the original balance per seasoning
            month (non-decreasing).
        severity : float
            Loss given default as a decimal in ``(0, 1]``.

        Returns
        -------
        DefaultModelSpec
            A default model on the cumulative-loss curve.

        Raises
        ------
        TypeError
            If ``cumulative_net_loss_pct`` is not a sequence of numbers.
        ValueError
            If losses are empty, decreasing, negative or nonfinite, severity
            lies outside ``(0, 1]``, or implied defaults are nonfinite.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.cashflows.builder import DefaultModelSpec
        >>> json.loads(DefaultModelSpec.cumulative_loss([1.0, 2.0], 0.5).to_json())["severity"]
        0.5
        """
        ...

    @staticmethod
    def timing(cumulative_default_rate: float, annual_weights: list[float]) -> DefaultModelSpec:
        """
        Default-timing curve: a lifetime default rate spread over years of
        seasoning.

        Parameters
        ----------
        cumulative_default_rate : float
            Lifetime default rate as a decimal of the original balance.
        annual_weights : list[float]
            Finite nonnegative relative weights, one per seasoning year. A positive
            total is required. For example, [1, 3] allocates 25% then 75%.

        Returns
        -------
        DefaultModelSpec
            A default model on the timing curve.

        Raises
        ------
        TypeError
            If ``annual_weights`` is not a sequence of floats.
        ValueError
            If the lifetime rate lies outside [0, 1] or the weights are invalid.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.cashflows.builder import DefaultModelSpec
        >>> json.loads(DefaultModelSpec.timing(0.10, [20.0, 30.0, 50.0]).to_json())["cumulative_default_rate"]
        0.1
        """
        ...

    def validate(self) -> None:
        """
        Validate the curve shape.

        Raises
        ------
        ValueError
            If a rate is nonfinite or out of range, a curve is empty, cumulative
            losses decrease, or timing weights are invalid or have zero total.
        """
        ...

    def mdr(self, seasoning_months: int) -> float:
        """
        Monthly default rate (MDR) for the supplied seasoning.

        Parameters
        ----------
        seasoning_months : int
            Months since origination or pool start (1-indexed, ``>= 1``).

        Returns
        -------
        float
            The single-month default rate implied by this model at the
            given seasoning.

        Raises
        ------
        ValueError
            If ``seasoning_months`` is ``0`` or the underlying curve parameters
            are invalid, such as a negative SDA speed multiplier, or a positive
            timing result is too small to represent.
        """
        ...

    def mdr_with_survival(self, seasoning_months: int, surviving_balance_fraction: float) -> float:
        """
        Monthly default rate on the balance actually surviving to the month.

        Mirrors Rust ``DefaultModelSpec::mdr_with_survival``. Identical to
        :meth:`mdr` for the constant, SDA and vector curves. Cumulative-loss
        and timing curves state defaults as a share of the original balance,
        so their month's default share is divided by
        ``surviving_balance_fraction``; applying the result to the current
        balance reproduces the curve's defaults regardless of amortization
        and prepayments.

        Parameters
        ----------
        seasoning_months : int
            Months since origination or pool start (1-indexed, ``>= 1``).
        surviving_balance_fraction : float
            Current pool balance divided by the balance the curve is expressed
            against, as a finite non-negative decimal (may exceed 1.0 after
            par build).

        Returns
        -------
        float
            Monthly default rate as a decimal in ``[0, 1]``. A timing curve
            returns zero in months with no scheduled defaults.

        Raises
        ------
        ValueError
            If ``seasoning_months`` is ``0``, ``surviving_balance_fraction`` is
            negative or non-finite, the curve parameters are invalid, scheduled
            defaults exceed the surviving balance, or a positive timing result
            is too small to represent.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import DefaultModelSpec
        >>> spec = DefaultModelSpec.timing(0.10, [50.0, 50.0])
        >>> assert abs(spec.mdr_with_survival(6, 1.0) - 0.004166666666666667) < 1e-12
        >>> assert abs(spec.mdr_with_survival(6, 0.5) - 0.008333333333333333) < 1e-12
        """
        ...

    def cumulative_default_fraction(self, seasoning_months: int) -> float | None:
        """
        Cumulative defaults through a seasoning month as a fraction of the
        original balance.

        Mirrors Rust ``DefaultModelSpec::cumulative_default_fraction``.

        Parameters
        ----------
        seasoning_months : int
            Number of months since origination; month 0 is before any default.

        Returns
        -------
        float or None
            The fraction for cumulative-loss and timing curves (may exceed 1.0
            for a cumulative-loss curve with replenishment or par build);
            ``None`` for rate-based curves.

        Raises
        ------
        ValueError
            If the curve parameters are invalid or a positive timing target is
            too small to represent.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import DefaultModelSpec
        >>> assert abs(DefaultModelSpec.timing(0.10, [50.0, 50.0]).cumulative_default_fraction(12) - 0.05) < 1e-14
        >>> DefaultModelSpec.constant_cdr(0.02).cumulative_default_fraction(12) is None
        True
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
        >>> from finstack_quant.cashflows.builder import DefaultModelSpec
        >>> isinstance(DefaultModelSpec.constant_cdr(0.02).to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> DefaultModelSpec:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        DefaultModelSpec
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed, contains unknown fields or describes an
            invalid default model, including an empty rate vector.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import DefaultModelSpec
        >>> value = DefaultModelSpec.constant_cdr(0.02)
        >>> DefaultModelSpec.from_json(value.to_json()).to_json() == value.to_json()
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
