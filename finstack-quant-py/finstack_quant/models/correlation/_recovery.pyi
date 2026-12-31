"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/correlation/recovery.rs``."""

from __future__ import annotations

from typing import Any, Sequence
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable

class RecoverySpec(_FactoryOnly):
    """
    Recovery model specification for configuration and deferred construction.

    Example
    -------
    >>> from finstack_quant.models.correlation import RecoverySpec
    >>> spec = RecoverySpec.constant(0.4)
    >>> model = spec.build()
    >>> model.expected_recovery
    0.4

    Examples
    --------
    >>> from finstack_quant.models.correlation import RecoverySpec
    >>> spec = RecoverySpec.constant(0.4)
    >>> (spec.build().expected_recovery, spec.build().lgd)
    (0.4, 0.6)

    """

    @classmethod
    def constant(cls, rate: float) -> RecoverySpec:
        """
        Constant recovery rate as a decimal of notional.

        Parameters
        ----------
        rate : float
            Fixed recovery rate in ``[0, 1]``.

        Returns
        -------
        RecoverySpec
            Constant recovery specification.

        Raises
        ------
        ValueError
            If ``rate`` is non-finite or outside ``[0, 1]``.

        Examples
        --------
        >>> from finstack_quant.models.correlation import RecoverySpec
        >>> spec = RecoverySpec.constant(0.4)
        >>> (spec.build().expected_recovery, spec.build().conditional_recovery(0.0))
        (0.4, 0.4)

        """
        ...

    @classmethod
    def logistic_normal(cls, center: float, logit_scale: float, systematic_loading: float) -> RecoverySpec:
        """
        Select logistic-normal recovery with independent Gaussian shocks.

        Parameters
        ----------
        center : float
            Decimal recovery at zero shock and unconditional median in (0, 1).
        logit_scale : float
            Positive finite standard deviation of recovery log odds.
        systematic_loading : float
            Signed loading on the common Gaussian coordinate in [-1, 1].

        Returns
        -------
        RecoverySpec
            A validated specification that builds the stochastic recovery law.

        Raises
        ------
        ValueError
            If any parameter is nonfinite or outside the stated domain.

        Examples
        --------
        >>> from finstack_quant.models.correlation import RecoverySpec
        >>> model = RecoverySpec.logistic_normal(0.4, 1.2, 0.3).build()
        >>> (model.is_stochastic, model.logit_scale)
        (True, 1.2)
        """
        ...
    def build(self) -> RecoveryModel:
        """
        Build a concrete :class:`RecoveryModel` from this specification.

        Returns
        -------
        RecoveryModel
            Concrete recovery model.

        Raises
        ------
        ValueError
            If a recovery parameter is non-finite or outside its documented range.
        RuntimeError
            If numerical integration of expected recovery fails to converge.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical tagged JSON wire format (``{"type": ...}``).

        Returns
        -------
        str
            JSON document, e.g. ``{"type":"constant","rate":0.4}``.

        Raises
        ------
        ValueError
            If the specification cannot be serialized to JSON
            (raised as ``"RecoverySpec serialization failed"``).

        Examples
        --------
        >>> from finstack_quant.models.correlation import RecoverySpec
        >>> RecoverySpec.from_json(RecoverySpec.constant(0.4).to_json()) == RecoverySpec.constant(0.4)
        True

        """
        ...

    @staticmethod
    def from_json(json: str) -> RecoverySpec:
        """
        Deserialize a spec produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            Tagged JSON document produced by :meth:`to_json`.

        Returns
        -------
        RecoverySpec
            The reconstructed specification.

        Raises
        ------
        ValueError
            If the payload is malformed or the tag is unknown.

        Examples
        --------
        >>> from finstack_quant.models.correlation import RecoverySpec
        >>> RecoverySpec.from_json('{"type":"constant","rate":0.4}').build().expected_recovery
        0.4

        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
    def __repr__(self) -> str:
        """Python-style repr, e.g. ``RecoverySpec(type='constant', rate=0.4)``."""
        ...

class RecoveryModel(_FactoryOnly):
    """
    Concrete recovery model for credit portfolio pricing.

    Obtain an instance via :meth:`RecoverySpec.build`. For independent standard
    normals ``z`` and ``e``, log odds are
    ``logit(center) + logit_scale * (a*z + sqrt(1-a**2)*e)``.
    The center is the median. Conditional recovery averages over ``e`` with
    the selected systematic loading ``a``. Use a constant law for fixed recovery.

    Examples
    --------
    >>> from finstack_quant.models.correlation import RecoverySpec
    >>> model = RecoverySpec.constant(0.4).build()
    >>> (model.expected_recovery, model.lgd, model.is_stochastic)
    (0.4, 0.6, False)

    """

    @property
    def expected_recovery(self) -> float:
        """
        Expected (unconditional) recovery rate.

        Returns
        -------
        float
            Expected (unconditional) recovery rate.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def conditional_recovery(self, market_factor: float) -> float:
        """
        Expected recovery conditional on the systematic factor, averaging over the independent obligor shock.

        Parameters
        ----------
        market_factor : float
            Finite systematic standard-normal realization; low values represent stress.

        Returns
        -------
        float
            Conditional recovery rate.

        Raises
        ------
        ValueError
            If the systematic factor is non-finite.
        RuntimeError
            If numerical integration of conditional recovery fails.
        """
        ...

    def conditional_recovery_curve(self, market_factors: Sequence[float]) -> list[float]:
        """
        Conditional recovery rates along a grid of the market factor.

        Evaluates :meth:`conditional_recovery` at each value, in order.

        Parameters
        ----------
        market_factors : Sequence[float]
            Finite systematic standard-normal realizations; low values
            represent stress.

        Returns
        -------
        list[float]
            One conditional recovery rate per factor value.

        Raises
        ------
        ValueError
            If a factor is non-finite.
        RuntimeError
            If numerical integration of conditional recovery fails.

        Examples
        --------
        >>> from finstack_quant.models.correlation import RecoverySpec
        >>> RecoverySpec.constant(0.4).build().conditional_recovery_curve([-2.0, 0.0])
        [0.4, 0.4]
        """
        ...

    @property
    def lgd(self) -> float:
        """
        Loss given default (1 − recovery).

        Returns
        -------
        float
            Loss given default (1 − recovery).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def conditional_lgd(self, market_factor: float) -> float:
        """
        Conditional LGD given market factor.

        Parameters
        ----------
        market_factor : float
            Finite systematic standard-normal realization; low values represent stress.

        Returns
        -------
        float
            Conditional LGD.

        Raises
        ------
        ValueError
            If the systematic factor is non-finite.
        RuntimeError
            If numerical integration of conditional recovery fails.
        """
        ...

    def sample_recovery(self, market_factor: float, idiosyncratic_normal: float) -> float:
        """Sample bounded recovery from the canonical logistic-normal law.

        Parameters
        ----------
        market_factor : float
            Finite systematic standard-normal shock; low values represent stress.
        idiosyncratic_normal : float
            Finite independent obligor standard-normal shock; ignored for constant
            distributions and perfect systematic correlation.

        Returns
        -------
        float
            Sampled recovery in ``[0, 1]`` as a decimal fraction of notional.

        Raises
        ------
        ValueError
            If either shock is non-finite.
        """
        ...

    @property
    def has_idiosyncratic_dispersion(self) -> bool:
        """Whether sampling needs an independent obligor recovery draw.

        Returns
        -------
        bool
            False for constant distributions and perfect systematic correlation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def logit_scale(self) -> float:
        """
        Standard deviation of recovery log odds, zero for constant recovery.

        Returns
        -------
        float
            Standard deviation of recovery log odds, zero for constant recovery.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def is_stochastic(self) -> bool:
        """
        Whether the recovery distribution is nonconstant, including obligor-only variation.

        Returns
        -------
        bool
            Whether stochastic holds for this `RecoveryModel`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def model_name(self) -> str:
        """
        Model name for diagnostics.

        Returns
        -------
        str
            Model name for diagnostics.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
