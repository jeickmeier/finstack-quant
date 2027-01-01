"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/factor/risk/contributions.rs``."""

from __future__ import annotations

from typing import Any
import pandas as pd
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.factor import FactorBasis, ResidualSource, VarianceAmount
from finstack_quant.core.table import ArrowTable
from finstack_quant.models.factor.risk._functions import RiskMeasure
from finstack_quant.reporting.accessors import PositionRiskDecompositionPlots, RiskDecompositionPlots

class FactorContribution(_FactoryOnly):
    """
    Aggregate contribution of a single factor to portfolio risk.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import FactorContribution
    >>> item = FactorContribution.from_json(
    ...     '{"factor_id":"Rates","variance_contribution":1.0,"variance_derivative":0.2,"absolute_risk":1.0,"relative_risk":0.5,"marginal_risk":0.2}'
    ... )
    >>> (item.factor_id, item.relative_risk)
    ('Rates', 0.5)
    """

    @staticmethod
    def from_json(json: str) -> FactorContribution:
        """
        Deserialize a factor contribution from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized factor contribution, normally produced by
            ``FactorContribution.to_json``.

        Returns
        -------
        FactorContribution
            Validated `FactorContribution` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import FactorContribution
        >>> item = FactorContribution.from_json(
        ...     '{"factor_id":"Rates","variance_contribution":1.0,"variance_derivative":0.2,"absolute_risk":1.0,"relative_risk":0.5,"marginal_risk":0.2}'
        ... )
        >>> item.absolute_risk
        1.0
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this factor contribution to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `FactorContribution`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` used by :mod:`pickle`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def factor_id(self) -> str:
        """
        Identifier of the contributing risk factor in the model.

        Returns
        -------
        str
            Identifier of the contributing risk factor in the model.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def variance_contribution(self) -> VarianceAmount:
        """Return the signed variance allocation before transforming risk.

        Returns
        -------
        VarianceAmount
            Squared reporting currency. Values beyond binary64 use a significand and exponent.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def variance_derivative(self) -> VarianceAmount:
        """Return the variance derivative with respect to factor exposure.

        Returns
        -------
        VarianceAmount
            Twice the covariance-weighted exposure, retained at zero risk.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def absolute_risk(self) -> float:
        """
        Absolute risk contribution.

        Returns
        -------
        float
            Absolute risk contribution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def relative_risk(self) -> float | None:
        """
        Share of total portfolio risk, or ``None`` at verified zero total risk.

        Returns
        -------
        float | None
            Share of total portfolio risk, or ``None`` when total portfolio risk is zero.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def marginal_risk(self) -> float | None:
        """
        Marginal risk sensitivity to the factor, or ``None`` for transformed measures at zero risk.

        For ``variance``, ``2 * (Sigma * b)_j`` stays defined even at zero total variance.

        Returns
        -------
        float | None
            Marginal risk sensitivity, or ``None`` when undefined at zero total risk.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export this entry as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            One row with columns ``factor_id``, ``absolute_risk``, ``relative_risk``, ``marginal_risk``, ``variance_contribution``, ``variance_derivative``.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export this entry as a single-row pandas ``DataFrame`` (lazily imports ``pandas``).

        Returns
        -------
        pd.DataFrame
            One row with columns ``factor_id``, ``absolute_risk``, ``relative_risk``, ``marginal_risk``, ``variance_contribution``, ``variance_derivative``.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export this entry as a single-row Polars ``DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row with columns ``factor_id``, ``absolute_risk``, ``relative_risk``, ``marginal_risk``, ``variance_contribution``, ``variance_derivative``.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export this entry as a single-row ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row with columns ``factor_id``, ``absolute_risk``, ``relative_risk``, ``marginal_risk``, ``variance_contribution``, ``variance_derivative``.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

class PositionFactorContribution(_FactoryOnly):
    """
    Per-position contribution to a specific factor bucket.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import PositionFactorContribution
    >>> item = PositionFactorContribution.from_json(
    ...     '{"position_id":"P1","factor_id":"Rates","variance_contribution":1.0,"risk_contribution":1.0}'
    ... )
    >>> (item.position_id, item.factor_id)
    ('P1', 'Rates')
    """

    @staticmethod
    def from_json(json: str) -> PositionFactorContribution:
        """
        Deserialize a position-factor contribution from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized position-factor contribution, normally
            produced by ``PositionFactorContribution.to_json``.

        Returns
        -------
        PositionFactorContribution
            Validated `PositionFactorContribution` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import PositionFactorContribution
        >>> item = PositionFactorContribution.from_json(
        ...     '{"position_id":"P1","factor_id":"Rates","variance_contribution":1.0,"risk_contribution":1.0}'
        ... )
        >>> item.risk_contribution
        1.0
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this position-factor contribution to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `PositionFactorContribution`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` used by :mod:`pickle`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def position_id(self) -> str:
        """
        Portfolio position identifier.

        Returns
        -------
        str
            Portfolio position identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def factor_id(self) -> str:
        """
        Identifier of the contributing risk factor in the model.

        Returns
        -------
        str
            Identifier of the contributing risk factor in the model.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def variance_contribution(self) -> VarianceAmount:
        """Return the signed variance allocation before transforming risk.

        Returns
        -------
        VarianceAmount
            Squared reporting currency. Values beyond binary64 use a significand and exponent.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def risk_contribution(self) -> float:
        """
        Risk contribution for this position-factor pair.

        Returns
        -------
        float
            Risk contribution for this position-factor pair.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export this entry as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            One row with columns ``position_id``, ``factor_id``, ``risk_contribution``, ``variance_contribution``.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export this entry as a single-row pandas ``DataFrame`` (lazily imports ``pandas``).

        Returns
        -------
        pd.DataFrame
            One row with columns ``position_id``, ``factor_id``, ``risk_contribution``, ``variance_contribution``.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export this entry as a single-row Polars ``DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row with columns ``position_id``, ``factor_id``, ``risk_contribution``, ``variance_contribution``.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export this entry as a single-row ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row with columns ``position_id``, ``factor_id``, ``risk_contribution``, ``variance_contribution``.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

class PositionResidualContribution(_FactoryOnly):
    """
    Residual variance contributed by one position over the model horizon.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import PositionResidualContribution
    >>> item = PositionResidualContribution.from_json(
    ...     '{"position_id":"P1","residual_variance":0.1,"risk_contribution":0.1,"source":{"kind":"other"}}'
    ... )
    >>> (item.position_id, item.source_kind)
    ('P1', 'other')
    """

    @staticmethod
    def from_json(json: str) -> PositionResidualContribution:
        """
        Deserialize a residual contribution from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized residual contribution, normally produced by
            ``PositionResidualContribution.to_json``.

        Returns
        -------
        PositionResidualContribution
            Validated `PositionResidualContribution` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import PositionResidualContribution
        >>> item = PositionResidualContribution.from_json(
        ...     '{"position_id":"P1","residual_variance":0.1,"risk_contribution":0.1,"source":{"kind":"other"}}'
        ... )
        >>> item.residual_variance
        0.1
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this residual contribution to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `PositionResidualContribution`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` used by :mod:`pickle`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def position_id(self) -> str:
        """
        Portfolio position identifier.

        Returns
        -------
        str
            Portfolio position identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def risk_contribution(self) -> float:
        """Return the transformed allocation for this residual position.

        Returns
        -------
        float
            Signed component in the selected risk measure, after combining variances.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def residual_variance(self) -> float:
        """
        Signed allocation of a net residual variance to this position.

        Returns
        -------
        float
            Signed allocation of a net residual variance to this position.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def source_kind(self) -> str:
        """
        Source category used to derive residual risk.

        Returns
        -------
        str
            Source category used to derive residual risk.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def source_issuer_id(self) -> str | None:
        """
        Issuer identifier for issuer-sourced residual risk, if present.

        Returns
        -------
            Issuer identifier for issuer-sourced residual risk, if present.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export this entry as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            One row with columns ``position_id``, ``residual_variance``, ``source_kind``, ``source_issuer_id``, ``risk_contribution``.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export this entry as a single-row pandas ``DataFrame`` (lazily imports ``pandas``).

        Returns
        -------
        pd.DataFrame
            One row with columns ``position_id``, ``residual_variance``, ``source_kind``, ``source_issuer_id``, ``risk_contribution``.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export this entry as a single-row Polars ``DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row with columns ``position_id``, ``residual_variance``, ``source_kind``, ``source_issuer_id``, ``risk_contribution``.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export this entry as a single-row ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row with columns ``position_id``, ``residual_variance``, ``source_kind``, ``source_issuer_id``, ``risk_contribution``.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

class RiskDecomposition(_FactoryOnly):
    """
    Portfolio-level risk decomposition across factors and residuals.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import RiskDecomposition
    >>> doc = '{"total_risk":1.0,"measure":"variance","factor_contributions":[],"residual_risk":1.0,"position_factor_contributions":[],"position_residual_contributions":[{"position_id":"P1","residual_variance":1.0,"risk_contribution":1.0,"source":{"kind":"other"}}],"basis":{"reporting_currency":"USD","horizon_years":1.0,"sensitivity_units":[],"covariance_units":[]},"position_ids":["P1"],"systematic_variance":0.0,"residual_variance":1.0,"residual_sources":[{"source":{"kind":"other"},"variance":1.0}]}'
    >>> decomposition = RiskDecomposition.from_json(doc)
    >>> (decomposition.total_risk, decomposition.residual_risk)
    (1.0, 1.0)
    """

    @staticmethod
    def from_json(json: str) -> RiskDecomposition:
        """
        Deserialize a risk decomposition from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized factor-and-residual decomposition, normally
            produced by ``RiskDecomposition.to_json``.

        Returns
        -------
        RiskDecomposition
            Validated `RiskDecomposition` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import RiskDecomposition
        >>> doc = '{"total_risk":1.0,"measure":"variance","factor_contributions":[],"residual_risk":1.0,"position_factor_contributions":[],"position_residual_contributions":[{"position_id":"P1","residual_variance":1.0,"risk_contribution":1.0,"source":{"kind":"other"}}],"basis":{"reporting_currency":"USD","horizon_years":1.0,"sensitivity_units":[],"covariance_units":[]},"position_ids":["P1"],"systematic_variance":0.0,"residual_variance":1.0,"residual_sources":[{"source":{"kind":"other"},"variance":1.0}]}'
        >>> RiskDecomposition.from_json(doc).measure.kind
        'variance'
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this risk decomposition to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `RiskDecomposition`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` used by :mod:`pickle`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def plot(self) -> RiskDecompositionPlots:
        """
        Charts of this decomposition.

        ``risk.plot()`` ranks factor contributions, with any residual risk.
        See :class:`~finstack_quant.reporting.accessors.RiskDecompositionPlots`.

        Returns
        -------
        RiskDecompositionPlots
            Chart helper bound to this decomposition.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def position_ids(self) -> list[str]:
        """Return the exact position axis.

        Returns
        -------
        list[str]
            Ordered position IDs, including positions with zero exposure.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def basis(self) -> FactorBasis:
        """Return the monetary and factor coordinates of the result.

        Returns
        -------
        FactorBasis
            Reporting currency, horizon in years and ordered sensitivity and covariance units.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def systematic_variance(self) -> VarianceAmount:
        """Return the factor variance before any residual overlay.

        Returns
        -------
        VarianceAmount
            Squared reporting currency. Extreme values use a significand and exponent.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def residual_variance(self) -> float:
        """Return the aggregate residual variance.

        Returns
        -------
        float
            Nonnegative sum of source variances in squared reporting currency.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def residual_sources(self) -> list[ResidualSource] | None:
        """Return the independent residual sources and their variance totals.

        Returns
        -------
        list[ResidualSource] | None
            Applied sources, including covered zeros, or None when no overlay was applied.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def total_risk(self) -> float:
        """
        Total portfolio risk under the decomposition measure.

        Returns
        -------
        float
            Total portfolio risk under the decomposition measure.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def measure(self) -> RiskMeasure:
        """
        Risk measure used for aggregation.

        Returns
        -------
        RiskMeasure
            Typed aggregation measure (variance, volatility, VaR, or expected
            shortfall) — the same type as ``FactorModelConfig.risk_measure``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def residual_risk(self) -> float:
        """
        Residual risk not explained by factor contributions.

        Returns
        -------
        float
            Residual risk not explained by factor contributions.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def factor_contributions(self) -> list[FactorContribution]:
        """
        Factor-level risk contributions.
        Returns
        -------
        list[FactorContribution]

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def position_factor_contributions(self) -> list[PositionFactorContribution]:
        """
        Position-by-factor risk contributions.
        Returns
        -------
        list[PositionFactorContribution]

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def position_residual_contributions(self) -> list[PositionResidualContribution]:
        """
        Per-position residual risk contributions.
        Returns
        -------
        list[PositionResidualContribution]
            Empty unless the decomposer had per-issuer idiosyncratic vol
            estimates (credit-aware position decomposers).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def unmodelled_risk(self) -> list[dict[str, Any]]:
        """
        Risk the decomposition leaves out, one entry per position and cause.

        Each entry is ``{"position_id": str, "reason": {...}}`` where
        ``reason`` is one of ``{"unmatched_dependency": {"dependency": str}}``
        (no factor matched the dependency), ``{"undeclared_factor":
        {"factor_id": str}}`` (the matcher named a factor the model does not
        declare) or ``{"uncalibrated_issuer": {"issuer_id": str | None}}`` (a
        credit position whose issuer has no calibrated idiosyncratic vol, so its
        specific risk is not in ``residual_risk``). The first two occur only
        under the ``warn`` unmatched policy; ``strict`` raises instead.

        Returns
        -------
        list[dict[str, Any]]
            Entries in position order; empty when every position is fully modelled.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Primary table: factor-level risk decomposition as an :class:`~finstack_quant.core.table.ArrowTable`.

        Matches :meth:`to_factor_table`. The position × factor and position
        residual views live on :meth:`to_position_factor_table` and
        :meth:`to_position_residual_table`.

        Returns
        -------
        ArrowTable
            Table with columns ``factor_id``, ``absolute_risk``,
            ``relative_risk``, ``marginal_risk``, ``variance_contribution``, ``variance_derivative``.

        Raises
        ------
        ValueError
            If the result cannot be converted into an Arrow table.

        Examples
        --------
        >>> from finstack_quant.models.factor import FactorCovarianceMatrix, SensitivityMatrix
        >>> from finstack_quant.models.factor.risk import decompose_factors
        >>> matrix = SensitivityMatrix.from_json(
        ...     '{"base_currency":"USD","position_ids":["P"],"factor_ids":["Rates"],"data":[[2.0]]}'
        ... )
        >>> basis = {
        ...     "reporting_currency": "USD",
        ...     "horizon_years": 1.0,
        ...     "sensitivity_units": ["rates_bp"],
        ...     "covariance_units": ["rates_bp"],
        ... }
        >>> result = decompose_factors(matrix, FactorCovarianceMatrix(["Rates"], [[0.04]]), "variance", basis)
        >>> table = result.to_arrow().to_dict()
        >>> table["factor_id"], table["absolute_risk"], table["relative_risk"]
        (['Rates'], [0.16], [1.0])
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Primary table: export factor contributions as a pandas ``DataFrame`` (lazily imports ``pandas``).

        Equivalent to ``to_factor_table().to_pandas()``.

        Returns
        -------
        pd.DataFrame
            One row per entry of :attr:`factor_contributions`.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the result cannot be serialized into a pandas object.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Primary table: export factor contributions as a Polars ``DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row per entry of :attr:`factor_contributions`.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the result cannot be converted into a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Primary table: export factor contributions as a ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row per entry of :attr:`factor_contributions`.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the result cannot be converted into a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_factor_table(self) -> ArrowTable:
        """
        Export factor contributions as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``factor_id``, ``absolute_risk``, ``relative_risk``,
        ``marginal_risk``, ``variance_contribution``, ``variance_derivative``. Identical to :meth:`to_arrow`.

        Returns
        -------
        ArrowTable
            One row per entry of :attr:`factor_contributions`.

        Raises
        ------
        ValueError
            If the result cannot be converted into an Arrow table.
        """
        ...

    def to_position_factor_table(self) -> ArrowTable:
        """
        Export position x factor contributions as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``position_id``, ``factor_id``, ``risk_contribution``, ``variance_contribution``.

        Returns
        -------
        ArrowTable
            One row per entry of :attr:`position_factor_contributions`.

        Raises
        ------
        ValueError
            If the result cannot be converted into an Arrow table.
        """
        ...

    def to_position_residual_table(self) -> ArrowTable:
        """
        Export per-position residual variance contributions as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``position_id``, ``residual_variance`` (signed allocation of
        horizon variance, negative for a hedge), ``source_kind`` (``"from_credit_model"`` or
        ``"other"``), ``source_issuer_id`` (null unless ``source_kind`` is
        ``"from_credit_model"``), ``risk_contribution`` in the reported measure.

        Returns
        -------
        ArrowTable
            One row per entry of :attr:`position_residual_contributions`; zero
            rows — with the columns still present — when the decomposer
            produced no position-level residual allocation.

        Raises
        ------
        ValueError
            If the result cannot be converted into an Arrow table.
        """
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

class PositionVarContribution(_FactoryOnly):
    """
    Per-position component / marginal VaR.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import PositionVarContribution
    >>> item = PositionVarContribution.from_json(
    ...     '{"position_id":"P1","component_var":-1.0,"relative_var":1.0,"marginal_var":-1.0,"incremental_var":null}'
    ... )
    >>> (item.position_id, item.component_var)
    ('P1', -1.0)
    """

    @staticmethod
    def from_json(json: str) -> PositionVarContribution:
        """
        Deserialize a position VaR contribution from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized component and marginal VaR contribution,
            normally produced by ``PositionVarContribution.to_json``.

        Returns
        -------
        PositionVarContribution
            Validated `PositionVarContribution` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import PositionVarContribution
        >>> item = PositionVarContribution.from_json(
        ...     '{"position_id":"P1","component_var":-1.0,"relative_var":1.0,"marginal_var":-1.0,"incremental_var":null}'
        ... )
        >>> item.relative_var
        1.0
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this position VaR contribution to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `PositionVarContribution`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` used by :mod:`pickle`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def position_id(self) -> str:
        """
        Portfolio position identifier.

        Returns
        -------
        str
            Portfolio position identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def component_var(self) -> float:
        """
        Component VaR assigned to this position.

        Returns
        -------
        float
            Component VaR assigned to this position.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def relative_var(self) -> float | None:
        """
        Share of total portfolio VaR, or ``None`` when total VaR is zero.

        Returns
        -------
        float | None
            Share of total portfolio VaR, or ``None`` when ``portfolio_var == 0``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def marginal_var(self) -> float | None:
        """
        Marginal VaR, if computed.

        Returns
        -------
            Marginal VaR, if computed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def incremental_var(self) -> float | None:
        """
        Incremental VaR, if requested in the decomposition config.

        Returns
        -------
            Incremental VaR, if requested in the decomposition config.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export this contribution as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``position_id``, ``component_var``, ``relative_var``,
        ``marginal_var``, ``incremental_var``.

        Returns
        -------
        ArrowTable
            Exactly one row, for symmetry with :meth:`PositionRiskDecomposition.to_arrow`.

        Raises
        ------
        ValueError
            If the result cannot be converted into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export this contribution as a single-row pandas ``DataFrame`` (lazily imports ``pandas``).

        Columns: ``position_id``, ``component_var``, ``relative_var``,
        ``marginal_var``, ``incremental_var``.

        Returns
        -------
        pd.DataFrame
            Exactly one row, for symmetry with
            :meth:`PositionRiskDecomposition.to_pandas`.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the result cannot be serialized into a pandas object.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export this contribution as a single-row Polars ``DataFrame`` (lazily imports ``polars``).

        Columns: ``position_id``, ``component_var``, ``relative_var``,
        ``marginal_var``, ``incremental_var``.

        Returns
        -------
        polars.DataFrame
            Exactly one row, for symmetry with :meth:`PositionRiskDecomposition.to_polars`.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the result cannot be converted into a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export this contribution as a single-row ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Columns: ``position_id``, ``component_var``, ``relative_var``,
        ``marginal_var``, ``incremental_var``.

        Returns
        -------
        pyarrow.Table
            Exactly one row, for symmetry with :meth:`PositionRiskDecomposition.to_pyarrow`.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the result cannot be converted into a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

class PositionEsContribution(_FactoryOnly):
    """
    Per-position component / marginal ES.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import PositionEsContribution
    >>> item = PositionEsContribution.from_json(
    ...     '{"position_id":"P1","component_es":-1.2,"relative_es":1.0,"marginal_es":-1.2}'
    ... )
    >>> (item.position_id, item.component_es)
    ('P1', -1.2)
    """

    @staticmethod
    def from_json(json: str) -> PositionEsContribution:
        """
        Deserialize a position ES contribution from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized component and marginal expected-shortfall
            contribution, normally produced by ``PositionEsContribution.to_json``.

        Returns
        -------
        PositionEsContribution
            Validated `PositionEsContribution` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import PositionEsContribution
        >>> item = PositionEsContribution.from_json(
        ...     '{"position_id":"P1","component_es":-1.2,"relative_es":1.0,"marginal_es":-1.2}'
        ... )
        >>> item.relative_es
        1.0
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this position ES contribution to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `PositionEsContribution`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` used by :mod:`pickle`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def position_id(self) -> str:
        """
        Portfolio position identifier.

        Returns
        -------
        str
            Portfolio position identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def component_es(self) -> float:
        """
        Component expected shortfall assigned to this position.

        Returns
        -------
        float
            Component expected shortfall assigned to this position.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def relative_es(self) -> float | None:
        """
        Share of total portfolio expected shortfall, or ``None`` when total ES is zero.

        Returns
        -------
        float | None
            Share of total portfolio expected shortfall, or ``None`` when ``portfolio_es == 0``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def marginal_es(self) -> float | None:
        """
        Marginal expected shortfall, if computed.

        Returns
        -------
            Marginal expected shortfall, if computed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export this entry as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            One row with columns ``position_id``, ``component_es``, ``relative_es``, ``marginal_es``.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export this entry as a single-row pandas ``DataFrame`` (lazily imports ``pandas``).

        Returns
        -------
        pd.DataFrame
            One row with columns ``position_id``, ``component_es``, ``relative_es``, ``marginal_es``.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export this entry as a single-row Polars ``DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row with columns ``position_id``, ``component_es``, ``relative_es``, ``marginal_es``.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export this entry as a single-row ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row with columns ``position_id``, ``component_es``, ``relative_es``, ``marginal_es``.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

class PositionRiskDecomposition(_FactoryOnly):
    """
    Complete position-level risk decomposition.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import PositionRiskDecomposition
    >>> from finstack_quant.models.factor.risk import position_risk_report
    >>> source = {"kind": "parametric", "weights": [1.0], "covariance": [[1.0]]}
    >>> doc = position_risk_report({
    ...     "source": source,
    ...     "confidence": 0.95,
    ...     "position_ids": ["P1"],
    ...     "horizon_years": 1.0,
    ...     "units": "USD",
    ... }).decomposition.to_json()
    >>> result = PositionRiskDecomposition.from_json(doc)
    >>> (abs(result.portfolio_var + 1.6448536269514722) < 1e-12, result.method)
    (True, 'parametric')
    """

    @staticmethod
    def from_json(json: str) -> PositionRiskDecomposition:
        """
        Deserialize a position risk decomposition from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized VaR/ES decomposition, normally produced by
            ``PositionRiskDecomposition.to_json``.

        Returns
        -------
        PositionRiskDecomposition
            Validated `PositionRiskDecomposition` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed, position IDs are blank or duplicate, the VaR count is wrong,
            or an ES row has no matching VaR position.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import PositionRiskDecomposition
        >>> from finstack_quant.models.factor.risk import position_risk_report
        >>> source = {"kind": "parametric", "weights": [1.0], "covariance": [[1.0]]}
        >>> doc = position_risk_report({
        ...     "source": source,
        ...     "confidence": 0.95,
        ...     "position_ids": ["P1"],
        ...     "horizon_years": 1.0,
        ...     "units": "USD",
        ... }).decomposition.to_json()
        >>> PositionRiskDecomposition.from_json(doc).confidence
        0.95
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this position risk decomposition to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `PositionRiskDecomposition`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` used by :mod:`pickle`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def plot(self) -> PositionRiskDecompositionPlots:
        """
        Charts of this decomposition.

        ``decomposition.plot()`` compares component VaR and expected shortfall by
        position.
        See :class:`~finstack_quant.reporting.accessors.PositionRiskDecompositionPlots`.

        Returns
        -------
        PositionRiskDecompositionPlots
            Chart helper bound to this decomposition.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def raw_portfolio_var(self) -> float:
        """
        Unclipped signed portfolio boundary VaR P&L before loss clamping.

        Returns
        -------
        float
            Signed portfolio P&L at the boundary without zero clipping (equals
            :attr:`portfolio_var` in parametric mode).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def raw_portfolio_es(self) -> float:
        """
        Unclipped signed portfolio expected shortfall P&L before loss clamping.

        Returns
        -------
        float
            Signed empirical tail mean without zero clipping (equals
            :attr:`portfolio_es` in parametric mode).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def portfolio_var(self) -> float:
        """
        Total portfolio Value-at-Risk.
        Returns
        -------
        float
            Portfolio-currency amount under the workspace loss convention, so
            losses are reported as **negative** numbers.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def portfolio_es(self) -> float:
        """
        Portfolio expected shortfall.

        Returns
        -------
        float
            Portfolio expected shortfall.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def confidence(self) -> float:
        """
        Confidence level used for VaR/ES.

        Returns
        -------
        float
            Confidence level used for VaR/ES.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tail_mass(self) -> float | None:
        """
        Selected historical tail mass ``(1 - confidence) * n_scenarios``, if historical.

        Returns
        -------
        float | None
            Observation-equivalent tail mass for historical decompositions,
            or ``None`` in parametric mode.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def n_positions(self) -> int:
        """
        Number of positions included in the decomposition.

        Returns
        -------
        int
            Number of positions included in the decomposition.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def var_allocation(self) -> str:
        """Identify how component VaR is allocated.

        Returns
        -------
        str
            "euler" for covariance risk or "es_proportional" for empirical tails.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def method(self) -> str:
        """
        Decomposition method label.

        Returns
        -------
        str
            Decomposition method label.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def euler_residual(self) -> float | None:
        """
        Euler allocation residual, if reported.

        Returns
        -------
            Euler allocation residual, if reported.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def var_contributions(self) -> list[PositionVarContribution]:
        """
        Per-position VaR contributions.
        Returns
        -------
        list[PositionVarContribution]

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def es_contributions(self) -> list[PositionEsContribution]:
        """
        Per-position expected shortfall contributions.
        Returns
        -------
        list[PositionEsContribution]

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the joined per-position VaR and ES decomposition as an :class:`~finstack_quant.core.table.ArrowTable`.

        ``var_contributions`` and ``es_contributions`` are both keyed by
        position, so they are joined on ``position_id`` into one table. Rows
        follow ``var_contributions`` order; an ES column is null for a position
        that has no matching ES entry. Duplicate position IDs in either
        contribution list raise a `ValueError` before joining the rows.

        The portfolio-level scalars (:attr:`portfolio_var`,
        :attr:`portfolio_es`, :attr:`confidence`, :attr:`method`) are header
        metadata and are deliberately **not** repeated on every row.

        Columns: ``position_id``, ``component_var``, ``relative_var``,
        ``marginal_var``, ``incremental_var``, ``component_es``,
        ``relative_es``, ``marginal_es``.

        Returns
        -------
        ArrowTable
            One row per entry of :attr:`var_contributions`.

        Raises
        ------
        ValueError
            If the result cannot be converted into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the joined per-position VaR and ES decomposition as a pandas ``DataFrame`` (lazily imports ``pandas``).

        Columns: ``position_id``, ``component_var``, ``relative_var``,
        ``marginal_var``, ``incremental_var``, ``component_es``,
        ``relative_es``, ``marginal_es``.

        Returns
        -------
        pd.DataFrame
            One row per entry of :attr:`var_contributions`.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the result cannot be serialized into a pandas object.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the joined per-position VaR and ES decomposition as a Polars ``DataFrame`` (lazily imports ``polars``).

        Columns match :meth:`to_arrow`.

        Returns
        -------
        polars.DataFrame
            One row per entry of :attr:`var_contributions`.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the result cannot be converted into a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the joined per-position VaR and ES decomposition as a ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Columns match :meth:`to_arrow`.

        Returns
        -------
        pyarrow.Table
            One row per entry of :attr:`var_contributions`.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the result cannot be converted into a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...
