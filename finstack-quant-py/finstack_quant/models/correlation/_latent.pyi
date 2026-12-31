"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/correlation/latent.rs``."""

from __future__ import annotations

from typing import Any, Sequence
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable

class LatentFactorSpec(_FactoryOnly):
    """
    Factor model specification for configuration and deferred construction.

    Example
    -------
    >>> from finstack_quant.models.correlation import LatentFactorSpec
    >>> spec = LatentFactorSpec.single_factor(0.2)
    >>> model = spec.build()
    >>> model.num_factors
    1

    Examples
    --------
    >>> from finstack_quant.models.correlation import LatentFactorSpec
    >>> spec = LatentFactorSpec.single_factor(0.2)
    >>> (spec.num_factors, spec.build().model_name)
    (1, 'Single Factor Model')

    """

    @classmethod
    def single_factor(cls, volatility: float) -> LatentFactorSpec:
        """
        Single-factor model specification.

        Parameters
        ----------
        volatility : float
            Finite, non-negative decimal volatility of the single latent factor; no upper cap.

        Returns
        -------
        LatentFactorSpec
            Single-factor specification.

        Raises
        ------
        ValueError
            If the volatility is negative or non-finite.

        Examples
        --------
        >>> from finstack_quant.models.correlation import LatentFactorSpec
        >>> model = LatentFactorSpec.single_factor(0.2).build()
        >>> (model.num_factors, model.factor_names)
        (1, ['Market'])
        """
        ...

    @classmethod
    def two_factor(cls, prepay_vol: float, credit_vol: float, correlation: float) -> LatentFactorSpec:
        """
        Two-factor model (prepayment + credit) specification.

        Parameters
        ----------
        prepay_vol : float
            Finite, non-negative decimal prepayment-factor volatility.
        credit_vol : float
            Finite, non-negative decimal credit-factor volatility.
        correlation : float
            Finite Gaussian inter-factor correlation in ``[-1, 1]``, including endpoints.

        Returns
        -------
        LatentFactorSpec
            Two-factor specification.

        Raises
        ------
        ValueError
            If either volatility is negative or non-finite, or the correlation is
            non-finite or outside ``[-1, 1]``.

        Examples
        --------
        >>> from finstack_quant.models.correlation import LatentFactorSpec
        >>> model = LatentFactorSpec.two_factor(0.15, 0.1, -0.2).build()
        >>> (model.num_factors, model.factor_names)
        (2, ['Prepayment', 'Credit'])
        """
        ...

    @property
    def num_factors(self) -> int:
        """
        Number of factors implied by this specification.

        Returns
        -------
        int
            Number of factors implied by this specification.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def build(self) -> LatentFactorKind:
        """
        Build a concrete :class:`LatentFactorKind` from this specification.

        Returns
        -------
        LatentFactorKind
            Concrete factor model.

        Raises
        ------
        ValueError
            If a multi-factor specification contains an invalid volatility
            vector or correlation matrix.
        """
        ...

    def to_json(self) -> str:
        """Encode this latent-factor specification in its tagged Rust wire form.

        Returns
        -------
        str
            Compact JSON with a variant tag and the validated factor inputs.

        Raises
        ------
        ValueError
            If the stored specification cannot be serialized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> LatentFactorSpec:
        """Decode and validate a single-, two-, or multi-factor specification.

        Parameters
        ----------
        json : str
            Tagged JSON using ``single_factor``, ``two_factor``, or ``multi_factor``.
            Volatilities are decimal values. A multi-factor correlation matrix
            uses flat row-major order.

        Returns
        -------
        LatentFactorSpec
            Validated specification ready to construct its factor model.

        Raises
        ------
        ValueError
            If the JSON is malformed, a tag or field is unknown, or a numeric
            or matrix input violates the constraints of the specified variant.

        Examples
        --------
        >>> from finstack_quant.models.correlation import LatentFactorSpec
        >>> spec = LatentFactorSpec.single_factor(0.2)
        >>> LatentFactorSpec.from_json(spec.to_json()).num_factors
        1
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the pickle reconstruction tuple using the Rust wire form.

        Returns
        -------
        tuple[object, tuple[str]]
            The validating ``from_json`` decoder with the tagged JSON to decode.

        Raises
        ------
        ValueError
            If the stored specification cannot be serialized.
        """
        ...

class LatentFactorKind(_FactoryOnly):
    """
    Concrete factor model for correlated behavior.

    Obtain an instance via :meth:`LatentFactorSpec.build`.

    Examples
    --------
    >>> from finstack_quant.models.correlation import LatentFactorSpec
    >>> model = LatentFactorSpec.single_factor(0.2).build()
    >>> (model.model_name, model.volatilities)
    ('Single Factor Model', [0.2])

    """

    @property
    def num_factors(self) -> int:
        """
        Number of factors in the model.

        Returns
        -------
        int
            Number of factors in the model.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def correlation_matrix(self) -> list[float]:
        """
        Factor correlation matrix (flattened row-major).

        Returns
        -------
        list[float]
            Factor correlation matrix (flattened row-major).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def volatilities(self) -> list[float]:
        """
        Annualized volatilities of the latent factors, in factor order.

        Returns
        -------
        list[float]
            Annualized volatilities of the latent factors, in factor order.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def factor_names(self) -> list[str]:
        """
        Factor names for reporting.

        Returns
        -------
        list[str]
            Factor names for reporting.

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

    def generate_correlated_factors(self, independent_z: Sequence[float]) -> list[float]:
        """Apply the complete standardized correlation and scale transform.

        Parameters
        ----------
        independent_z : Sequence[float]
            One finite standard normal innovation per factor. For a pair give
            credit then the independent prepayment residual.

        Returns
        -------
        list[float]
            Scaled results in factor_names order, prepayment then credit for a pair.

        Raises
        ------
        ValueError
            If a coordinate is nonfinite or the vector has the wrong dimension.
        RuntimeError
            If the transformed values exceed numerical range.
        """
        ...

    def systematic_variance(self, loadings: Sequence[float]) -> float:
        """Compute the variance of a standardized linear factor exposure.

        Parameters
        ----------
        loadings : Sequence[float]
            Finite weights in factor_names order before output scaling.

        Returns
        -------
        float
            Quadratic form of the weights and standardized correlation matrix.

        Raises
        ------
        ValueError
            If the vector is nonfinite or has the wrong length.
        RuntimeError
            If the variance cannot be resolved in numerical range.
        """
        ...

class LatentSingleFactor:
    """
    Single-factor model (common market factor).

    Example
    -------
    >>> from finstack_quant.models.correlation import LatentSingleFactor
    >>> m = LatentSingleFactor(volatility=0.2)
    >>> m.num_factors
    1

    Examples
    --------
    >>> from finstack_quant.models.correlation import LatentSingleFactor
    >>> model = LatentSingleFactor(0.2)
    >>> (model.volatility, model.num_factors)
    (0.2, 1)

    """

    def __init__(self, volatility: float) -> None:
        """
        Create a single-factor model.

        Parameters
        ----------
        volatility : float
            Finite, non-negative decimal volatility of the single latent factor; no upper cap.

        Raises
        ------
        ValueError
            If a volatility is negative or non-finite.
        """
        ...

    def __reduce__(self) -> tuple[type[LatentSingleFactor], tuple[float]]:
        """Return the pickle reconstruction tuple for this model.

        Returns
        -------
        tuple[type[LatentSingleFactor], tuple[float]]
            The validating constructor with the supplied factor scale.

        Notes
        -----
        This method does not raise; it returns the stored constructor arguments.
        """
        ...

    @property
    def volatility(self) -> float:
        """
        Finite, non-negative decimal volatility of the single latent factor; no upper cap.

        Returns
        -------
        float
            Finite, non-negative decimal volatility of the single latent factor; no upper cap.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def num_factors(self) -> int:
        """
        Number of factors (always 1).

        Returns
        -------
        int
            Number of factors (always 1).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

class LatentTwoFactor:
    """
    Two-factor model for prepayment and credit.

    Example
    -------
    >>> from finstack_quant.models.correlation import LatentTwoFactor
    >>> m = LatentTwoFactor(prepay_vol=0.15, credit_vol=0.10, correlation=-0.2)
    >>> m.num_factors
    2

    Examples
    --------
    >>> from finstack_quant.models.correlation import LatentTwoFactor
    >>> model = LatentTwoFactor(0.15, 0.1, -0.2)
    >>> (model.prepay_vol, model.credit_vol, model.correlation, model.num_factors)
    (0.15, 0.1, -0.2, 2)

    """

    def __init__(self, prepay_vol: float, credit_vol: float, correlation: float) -> None:
        """
        Create a two-factor model.

        Parameters
        ----------
        prepay_vol : float
            Finite, non-negative decimal prepayment-factor volatility.
        credit_vol : float
            Finite, non-negative decimal credit-factor volatility.
        correlation : float
            Finite Gaussian inter-factor correlation in ``[-1, 1]``, including endpoints.

        Raises
        ------
        ValueError
            If either volatility is negative or non-finite, or correlation is
            non-finite or outside ``[-1, 1]``.
        """
        ...

    @property
    def prepay_vol(self) -> float:
        """
        Finite, non-negative decimal prepayment-factor volatility.

        Returns
        -------
        float
            Finite, non-negative decimal prepayment-factor volatility.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def credit_vol(self) -> float:
        """
        Finite, non-negative decimal credit-factor volatility.

        Returns
        -------
        float
            Finite, non-negative decimal credit-factor volatility.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def correlation(self) -> float:
        """
        Correlation between the two latent credit factors.

        Returns
        -------
        float
            Correlation between the two latent credit factors.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def num_factors(self) -> int:
        """
        Number of factors (always 2).

        Returns
        -------
        int
            Number of factors (always 2).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cholesky_l10(self) -> float:
        """
        Cholesky ``L[1][0]`` for correlated factor generation.

        Returns
        -------
        float
            Cholesky ``L[1][0]`` for correlated factor generation.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cholesky_l11(self) -> float:
        """
        Cholesky ``L[1][1]`` for correlated factor generation.

        Returns
        -------
        float
            Cholesky ``L[1][1]`` for correlated factor generation.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def credit_loadings(self, asset_correlation: float) -> list[float]:
        """Loadings of a name on the two independent shocks, given its asset correlation.

        Credit is the first innovation. The independent prepayment residual
        carries no credit loading.

        Parameters
        ----------
        asset_correlation : float
            Pairwise asset correlation through the credit factor, a decimal in
            ``[0, 1]``.

        Returns
        -------
        list[float]
            The two loadings, on the first and on the second shock.

        Raises
        ------
        ValueError
            If ``asset_correlation`` is not finite or lies outside ``[0, 1]``.

        Examples
        --------
        >>> from finstack_quant.models.correlation import LatentTwoFactor
        >>> [round(x, 6) for x in LatentTwoFactor(0.15, 0.30, -0.20).credit_loadings(0.25)]
        [0.5, 0.0]
        """
        ...

    def __reduce__(self) -> tuple[type[LatentTwoFactor], tuple[float, float, float]]:
        """Return the pickle reconstruction tuple for this model.

        Returns
        -------
        tuple[type[LatentTwoFactor], tuple[float, float, float]]
            The validating constructor with the decimal prepayment and credit
            volatilities followed by their correlation. Reconstruction computes
            the Cholesky entries from that correlation.

        Notes
        -----
        This method does not raise; it returns the stored constructor arguments.
        """
        ...

class LatentMultiFactor:
    """
    Multi-factor model with custom correlation structure.

    Example
    -------
    >>> from finstack_quant.models.correlation import LatentMultiFactor
    >>> m = LatentMultiFactor(
    ...     labels=["A", "B"],
    ...     psd_tolerance=1e-10,
    ...     volatilities=[0.2, 0.15],
    ...     correlations=[1.0, 0.3, 0.3, 1.0],
    ... )
    >>> m.num_factors
    2

    Examples
    --------
    >>> from finstack_quant.models.correlation import LatentMultiFactor
    >>> model = LatentMultiFactor(["A", "B"], 1e-10, [0.2, 0.15], [1.0, 0.3, 0.3, 1.0])
    >>> (model.num_factors, model.volatilities, model.correlation_matrix)
    (2, [0.2, 0.15], [1.0, 0.3, 0.3, 1.0])

    """

    def __init__(
        self,
        labels: Sequence[str],
        psd_tolerance: float,
        volatilities: Sequence[float],
        correlations: Sequence[float],
    ) -> None:
        """
        Create a validated multi-factor model.

        Parameters
        ----------
        labels : Sequence[str]
            Unique nonblank names in original variable and innovation order.
        psd_tolerance : float
            Finite nonnegative tolerance for numerical PSD factorization.
        volatilities : list[float]
            Per-factor volatilities (length ``num_factors``).
        correlations : list[float]
            Correlation matrix, flattened row-major (length ``num_factors²``).

        Raises
        ------
        ValueError
            If the correlation matrix is invalid.
        """
        ...

    @classmethod
    def uncorrelated(
        cls, labels: Sequence[str], psd_tolerance: float, volatilities: Sequence[float]
    ) -> LatentMultiFactor:
        """
        Create an uncorrelated (identity) multi-factor model.

        Parameters
        ----------
        labels : Sequence[str]
            Unique nonblank names in original variable and innovation order.
        psd_tolerance : float
            Finite nonnegative tolerance for numerical PSD factorization.
        volatilities : list[float]
            One finite, non-negative decimal volatility per factor; zero and large
            finite values are preserved without an upper cap.

        Returns
        -------
        LatentMultiFactor
            Uncorrelated factor model.

        Raises
        ------
        ValueError
            If the volatility count does not match the factor count, or a
            volatility is negative or non-finite.

        Examples
        --------
        >>> from finstack_quant.models.correlation import LatentMultiFactor
        >>> model = LatentMultiFactor.uncorrelated(["A", "B"], 1e-10, [0.2, 0.15])
        >>> model.correlation_matrix
        [1.0, 0.0, 0.0, 1.0]
        """
        ...

    @property
    def factor_names(self) -> list[str]:
        """Return the authored labels in original variable and innovation order.

        Returns
        -------
        list[str]
            Ordered factor names copied from the validated model.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def num_factors(self) -> int:
        """
        Count of latent factors in this multi-factor specification.

        Returns
        -------
        int
            Count of latent factors in this multi-factor specification.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def correlation_matrix(self) -> list[float]:
        """
        Factor correlation matrix (flattened row-major).

        Returns
        -------
        list[float]
            Factor correlation matrix (flattened row-major).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def volatilities(self) -> list[float]:
        """
        Annualized volatilities of the latent factors, in factor order.

        Returns
        -------
        list[float]
            Annualized volatilities of the latent factors, in factor order.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def generate_correlated_factors(self, independent_z: Sequence[float]) -> list[float]:
        """
        Generate correlated factor values from independent standard normal draws.

        Parameters
        ----------
        independent_z : list[float]
            Independent standard normal draws (length ``num_factors``).

        Returns
        -------
        list[float]
            Correlated factor realizations.

        Raises
        ------
        ValueError
            If the draw count differs from ``num_factors`` or any draw is non-finite.
        RuntimeError
            If the correlation transform or volatility scaling overflows.
        """
        ...
