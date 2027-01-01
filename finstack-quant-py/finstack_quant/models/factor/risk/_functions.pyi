"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/factor/risk/functions.rs``."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.factor import FactorBasis
from finstack_quant.models.factor import FactorCovarianceMatrix, SensitivityMatrix
from finstack_quant.models.factor.risk._contributions import PositionRiskDecomposition, RiskDecomposition

def position_component_var(
    decomp: PositionRiskDecomposition,
    position_id: str,
) -> float:
    """
    Look up a position's component VaR inside a decomposition.

    Parameters
    ----------
    decomp : PositionRiskDecomposition
        Typed risk decomposition containing component VaR by position.
    position_id : str
        Position identifier whose component VaR is required; absent IDs raise
        ``KeyError``.

    Returns
    -------
    float
        Loss-signed component VaR for the requested position and portfolio measure.

    Raises
    ------
    KeyError
        If ``position_id`` is absent from ``decomp``.
    ValueError
        If the decomposition contains blank, duplicate or mismatched position IDs.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import PositionRiskDecomposition, position_component_var
    >>> from finstack_quant.models.factor.risk import position_risk_report
    >>> source = {"kind": "historical", "pnls": [[-1.4, -1.0, 0, 1, 2, 3, 4, 5]]}
    >>> doc = position_risk_report({
    ...     "source": source,
    ...     "confidence": 0.75,
    ...     "position_ids": ["P1"],
    ...     "horizon_years": 1.0,
    ...     "units": "USD",
    ... }).decomposition.to_json()
    >>> position_component_var(PositionRiskDecomposition.from_json(doc), "P1")
    -1.0
    """
    ...

class RiskMeasure(_FactoryOnly):
    """Select a covariance-based aggregation measure for factor exposure.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import RiskMeasure
    >>> isinstance(RiskMeasure.variance(), RiskMeasure)
    True
    """

    @staticmethod
    def from_json(json: str) -> RiskMeasure:
        """Restore a variance, volatility, VaR or expected shortfall election from canonical JSON.

        VaR and expected shortfall require a confidence strictly between 0.5 and 1.

        Parameters
        ----------
        json : str
            Compact JSON produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        RiskMeasure
            Restored a variance, volatility, VaR or expected shortfall election with its original units and conventions.

        Raises
        ------
        ValueError
            If the JSON is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import RiskMeasure
        >>> RiskMeasure.from_json('"volatility"').to_json()
        '"volatility"'
        """
        ...

    def to_json(self) -> str:
        """Serialize a variance, volatility, VaR or expected shortfall election using the canonical wire representation.

        Returns
        -------
        str
            Compact JSON read by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Provide the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and its single encoded argument.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    @staticmethod
    def variance() -> RiskMeasure:
        """Select covariance-based portfolio variance.

        Returns
        -------
        RiskMeasure
            The aggregation measure for the factor-risk report.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import RiskMeasure
        >>> isinstance(RiskMeasure.variance(), RiskMeasure)
        True
        """
        ...

    @staticmethod
    def volatility() -> RiskMeasure:
        """Select the square root of covariance-based portfolio variance.

        Returns
        -------
        RiskMeasure
            The aggregation measure for the factor-risk report.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import RiskMeasure
        >>> isinstance(RiskMeasure.volatility(), RiskMeasure)
        True
        """
        ...

    @staticmethod
    def var(confidence: float) -> RiskMeasure:
        """Select parametric value at risk on the signed P&L axis.

        Parameters
        ----------
        confidence : float
            One-sided loss confidence, a decimal strictly between 0.5 and 1.

        Returns
        -------
        RiskMeasure
            The aggregation measure for the factor-risk report.

        Raises
        ------
        ValueError
            If confidence is outside the open interval or non-finite.
        TypeError
            If confidence is not numeric.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import RiskMeasure
        >>> isinstance(RiskMeasure.var(0.975), RiskMeasure)
        True
        """
        ...

    @staticmethod
    def expected_shortfall(confidence: float) -> RiskMeasure:
        """Select parametric expected shortfall on the signed P&L axis.

        Parameters
        ----------
        confidence : float
            One-sided loss confidence, a decimal strictly between 0.5 and 1.

        Returns
        -------
        RiskMeasure
            The aggregation measure for the factor-risk report.

        Raises
        ------
        ValueError
            If confidence is outside the open interval or non-finite.
        TypeError
            If confidence is not numeric.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import RiskMeasure
        >>> isinstance(RiskMeasure.expected_shortfall(0.975), RiskMeasure)
        True
        """
        ...

    @property
    def kind(self) -> str:
        """Return the canonical risk-measure discriminator.

        Returns
        -------
        str
            One of ``"variance"``, ``"volatility"``, ``"var"``, or
            ``"expected_shortfall"``.

        Notes
        -----
        This accessor does not raise; it returns the stored variant label.
        """
        ...

    @property
    def confidence(self) -> float | None:
        """Return the one-sided confidence level for VaR or expected shortfall.

        Returns
        -------
        float | None
            Decimal confidence in ``(0.5, 1)`` for ``"var"`` and
            ``"expected_shortfall"``, or ``None`` for ``"variance"`` and
            ``"volatility"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

def decompose_factors(
    sensitivities: SensitivityMatrix,
    covariance: FactorCovarianceMatrix | Mapping[str, Any],
    risk_measure: RiskMeasure | str | Mapping[str, Any],
    basis: FactorBasis,
) -> RiskDecomposition:
    """
    Decompose portfolio risk into factor and position contributions.

    Uses the parametric (covariance-based) Euler decomposition to attribute
    forecasted portfolio risk across factors and individual positions. Binds
    the Rust ``finstack_quant_factor::risk::decompose_factors``; the WASM twin
    is ``models.factor.risk.decomposeFactors``.

    Parameters
    ----------
    sensitivities : SensitivityMatrix
        Weighted position x factor sensitivity matrix, as returned by
        :func:`finstack_quant.portfolio.compute_factor_sensitivities` or
        :meth:`finstack_quant.models.factor.SensitivityMatrix.from_json`.
        Sensitivities are in the matrix's base currency per factor bump unit.
    covariance : FactorCovarianceMatrix or Mapping[str, Any]
        Typed factor covariance or its wire form
        (``{"factor_ids": [...], "n": n, "data": [row-major n x n]}``) of
        factor-return variances and covariances. Must use the same factor IDs
        and ordering as ``sensitivities``.
    risk_measure : RiskMeasure or str or Mapping[str, Any]
        ``RiskMeasure`` wire value: ``"variance"``, ``"volatility"``,
        ``{"var": {"confidence": 0.99}}`` or
        ``{"expected_shortfall": {"confidence": 0.975}}``.
    basis : FactorBasis
        Reporting currency matching the matrix, covariance horizon in years and equal
        ordered sensitivity and covariance units. Both must match any original
        ``sensitivity_units`` on the matrix. No horizon scaling is performed.
        At zero horizon the covariance matrix must be zero.

    Returns
    -------
    RiskDecomposition
        Portfolio-level risk in the requested measure with factor and
        position detail.

    Raises
    ------
    ValueError
        If the covariance or risk measure is malformed, the factor axes of
        ``sensitivities`` and the covariance disagree, the reporting currency
        differs from the matrix's base currency, or the decomposition
        produces a non-finite value.

    Examples
    --------
    >>> from finstack_quant.models.factor import FactorCovarianceMatrix
    >>> from finstack_quant.models.factor.risk import decompose_factors
    >>> from finstack_quant.models.factor import SensitivityMatrix
    >>> matrix = SensitivityMatrix.from_json(
    ...     '{"base_currency":"USD","position_ids":["P"],"factor_ids":["F"],"data":[[2.0]]}'
    ... )
    >>> covariance = FactorCovarianceMatrix(["F"], [[0.04]])
    >>> basis = {
    ...     "reporting_currency": "USD",
    ...     "horizon_years": 1.0,
    ...     "sensitivity_units": ["rates_bp"],
    ...     "covariance_units": ["rates_bp"],
    ... }
    >>> assert abs(decompose_factors(matrix, covariance, "variance", basis).total_risk - 0.16) < 1e-12
    >>> assert abs(decompose_factors(matrix, covariance, "volatility", basis).total_risk - 0.4) < 1e-12
    """
    ...
