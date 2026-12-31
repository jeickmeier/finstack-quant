"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/correlation/copula.rs``."""

from __future__ import annotations

from typing import Any, Sequence
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable

class CopulaSpec(_FactoryOnly):
    """
    Copula model specification for configuration and deferred construction.

    Use class methods to create a spec, then call :meth:`build` to obtain
    a concrete :class:`Copula` instance.

    Example
    -------
    >>> from finstack_quant.models.correlation import CopulaSpec
    >>> spec = CopulaSpec.gaussian()
    >>> copula = spec.build()
    >>> copula.model_name
    'One-Factor Gaussian Copula'

    Examples
    --------
    >>> from finstack_quant.models.correlation import CopulaSpec
    >>> spec = CopulaSpec.gaussian()
    >>> (spec.is_gaussian, spec.build().model_name)
    (True, 'One-Factor Gaussian Copula')

    """

    def fingerprint(self) -> str:
        """
        Identify this exact dependence law in a tranche correlation binding.

        Returns
        -------
        str
            Canonical SHA-256 digest of the law and its model parameters.

        Raises
        ------
        ValueError
            If the law is invalid or its parameters cannot be encoded.
        """
        ...

    @classmethod
    def gaussian(cls) -> CopulaSpec:
        """
        One-factor Gaussian copula (market standard).

        Returns
        -------
        CopulaSpec
            Gaussian copula specification.

        Notes
        -----
        This method does not raise; it returns a fixed instance.

        Examples
        --------
        >>> from finstack_quant.models.correlation import CopulaSpec
        >>> (CopulaSpec.gaussian().is_gaussian, CopulaSpec.gaussian().build().num_factors)
        (True, 1)
        """
        ...

    @classmethod
    def student_t(cls, degrees_of_freedom: float) -> CopulaSpec:
        """
        Student-t copula with specified degrees of freedom.

        Parameters
        ----------
        degrees_of_freedom : float
            Degrees of freedom; must be in ``(2, 1e8]``.
            Typical calibration range for CDX tranches is 4-10. Matches the
            Rust ``CopulaSpec::StudentT { degrees_of_freedom }`` field.

        Returns
        -------
        CopulaSpec
            Student-t copula specification.

        Raises
        ------
        ValueError
            If ``degrees_of_freedom`` is outside ``(2, 1e8]`` or is nonfinite.

        Examples
        --------
        >>> from finstack_quant.models.correlation import CopulaSpec
        >>> copula = CopulaSpec.student_t(degrees_of_freedom=5.0).build()
        >>> assert copula.model_name == "Student-t Copula"
        >>> assert abs(copula.tail_dependence(0.3) - 0.12238653967581636) < 1e-10

        """
        ...

    @classmethod
    def random_factor_loading(cls, loading_vol: float) -> CopulaSpec:
        """
        Random Factor Loading copula with stochastic correlation.

        Parameters
        ----------
        loading_vol : float
            Volatility of the factor loading, finite in ``[0, 0.5]``.

        Returns
        -------
        CopulaSpec
            RFL copula specification.

        Raises
        ------
        ValueError
            If loading volatility is nonfinite or outside ``[0, 0.5]``.

        Examples
        --------
        >>> from finstack_quant.models.correlation import CopulaSpec
        >>> spec = CopulaSpec.random_factor_loading(0.2)
        >>> (spec.is_rfl, spec.build().model_name)
        (True, 'Random Factor Loading Copula')
        """
        ...

    @classmethod
    def two_factor_gaussian(cls, sector_share: float) -> CopulaSpec:
        """
        Configure a Gaussian pair sharing global and sector shocks.

        Parameters
        ----------
        sector_share : float
            Fraction of shared variance assigned to the sector in ``[0, 1]``.

        Returns
        -------
        CopulaSpec
            Validated global and sector specification.

        Raises
        ------
        ValueError
            If the sector share is nonfinite or outside ``[0, 1]``.

        Examples
        --------
        >>> from finstack_quant.models.correlation import CopulaSpec
        >>> spec = CopulaSpec.two_factor_gaussian(0.4)
        >>> (spec.is_two_factor_gaussian, spec.build().num_factors)
        (True, 2)
        """
        ...

    def build(self) -> Copula:
        """
        Build a concrete :class:`Copula` from this specification.

        Returns
        -------
        Copula
            Concrete copula model.

        Raises
        ------
        ValueError
            If Student-t degrees of freedom, random loading volatility or the
            Gaussian sector share are outside their qualified ranges.
        """
        ...

    @property
    def is_gaussian(self) -> bool:
        """
        ``True`` if this is a Gaussian spec.

        Returns
        -------
        bool
            Whether gaussian holds for this `CopulaSpec`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def is_student_t(self) -> bool:
        """
        ``True`` if this is a Student-t spec.

        Returns
        -------
        bool
            Whether student t holds for this `CopulaSpec`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def is_rfl(self) -> bool:
        """
        ``True`` if this is a Random Factor Loading spec.

        Returns
        -------
        bool
            Whether rfl holds for this `CopulaSpec`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def is_two_factor_gaussian(self) -> bool:
        """
        ``True`` if this is a two-factor Gaussian specification.

        Returns
        -------
        bool
            Whether this pair shares a global and a sector factor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical tagged JSON wire format (``{"type": ...}``).

        Returns
        -------
        str
            JSON document, e.g. ``{"type":"student_t","degrees_of_freedom":5.0}``.

        Raises
        ------
        ValueError
            If the specification cannot be serialized to JSON
            (raised as ``"CopulaSpec serialization failed"``).

        Examples
        --------
        >>> from finstack_quant.models.correlation import CopulaSpec
        >>> CopulaSpec.from_json(CopulaSpec.student_t(5.0).to_json()) == CopulaSpec.student_t(5.0)
        True

        """
        ...

    @staticmethod
    def from_json(json: str) -> CopulaSpec:
        """
        Deserialize a spec produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            Tagged JSON document produced by :meth:`to_json`.

        Returns
        -------
        CopulaSpec
            The reconstructed specification.

        Raises
        ------
        ValueError
            If the payload is malformed or the tag is unknown.

        Examples
        --------
        >>> from finstack_quant.models.correlation import CopulaSpec
        >>> CopulaSpec.from_json('{"type":"gaussian"}').is_gaussian
        True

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
        """Python-style repr, e.g. ``CopulaSpec(type='student_t', degrees_of_freedom=5.0)``."""
        ...

class Copula(_FactoryOnly):
    """
    Concrete copula model for portfolio default correlation.

    Obtain an instance via :meth:`CopulaSpec.build`.

    Examples
    --------
    >>> from finstack_quant.models.correlation import CopulaSpec
    >>> copula = CopulaSpec.gaussian().build()
    >>> copula.conditional_default_prob(0.03, [0.0], 0.0)
    0.03
    """

    def conditional_default_prob(
        self,
        marginal_pd: float,
        factor_realization: Sequence[float],
        correlation: float,
    ) -> float:
        """
        Conditional default probability given factor realization(s).

        Parameters
        ----------
        marginal_pd : float
            Unconditional decimal period default probability in ``[0, 1]``.
        factor_realization : list[float]
            Gaussian ``[Z]``, Student-t ``[Z, W]`` with positive shared scale,
            random loading ``[Z, η]`` or two-factor Gaussian ``[global, sector]``.
        correlation : float
            Asset correlation.

        Returns
        -------
        float
            Conditional default probability.

        Raises
        ------
        ValueError
            If the factor vector length differs from the copula factor count;
            if an input is nonfinite, W is nonpositive, or if the marginal
            or correlation is outside ``[0, 1]``.
        RuntimeError
            If numerical inversion or loading calibration fails.
        """
        ...

    def conditional_default_curve(
        self,
        marginal_pd: float,
        factor_values: Sequence[float],
        other_factors: Sequence[float],
        correlation: float,
    ) -> list[float]:
        """
        Conditional default probabilities along a grid of the first common factor.

        Evaluates :meth:`conditional_default_prob` at ``[z, *other_factors]``
        for each ``z``, inverting the marginal once.

        Parameters
        ----------
        marginal_pd : float
            Unconditional decimal period default probability in ``[0, 1]``.
        factor_values : Sequence[float]
            Values of the first common factor (the economy ``Z``, or the global
            factor), in output order.
        other_factors : Sequence[float]
            Remaining common coordinates held fixed: ``[]`` for Gaussian,
            ``[W]`` for Student-t, ``[η]`` for random loading and ``[sector]``
            for two-factor Gaussian.
        correlation : float
            Asset correlation as a decimal in ``[0, 1]``.

        Returns
        -------
        list[float]
            One conditional default probability per factor value.

        Raises
        ------
        ValueError
            If the coordinates do not match the copula's factor count, an input
            is nonfinite, W is nonpositive, or the marginal or correlation is
            outside ``[0, 1]``.
        RuntimeError
            If numerical inversion or loading calibration fails.

        Examples
        --------
        >>> from finstack_quant.models.correlation import CopulaSpec
        >>> gaussian = CopulaSpec.gaussian().build()
        >>> gaussian.conditional_default_curve(0.5, [0.0], [], 0.3)
        [0.5]
        """
        ...

    @property
    def num_factors(self) -> int:
        """
        Number of systematic factors in the model.

        Returns
        -------
        int
            Number of systematic factors in the model.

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

    def tail_dependence(self, correlation: float) -> float:
        """
        Strict lower-tail dependence coefficient ``λ_L`` at the given correlation.

        Random Factor Loading returns the probability mass at unit loading
        under the calibrated clipped-normal loading distribution. Gaussian
        models have zero tail dependence except at perfect correlation;
        Student-t returns its closed-form positive coefficient.

        Parameters
        ----------
        correlation : float
            Asset correlation.

        Returns
        -------
        float
            The strict lower-tail coefficient in ``[0, 1]`` for valid inputs.

        Raises
        ------
        ValueError
            If correlation is nonfinite or outside ``[0, 1]``.
        RuntimeError
            If loading calibration or numerical integration fails.
        """
        ...
