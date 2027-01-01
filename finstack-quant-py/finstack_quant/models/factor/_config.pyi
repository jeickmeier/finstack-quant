"""Factor covariance matrix and model configuration wrappers."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any, Literal

import numpy as np
import numpy.typing as npt
import pandas as pd
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire._common import BumpSizeConfig, MatchingConfig
from finstack_quant._wire.factor import FactorCovarianceOrigin
from finstack_quant.core.table import ArrowTable
from finstack_quant.models.factor._definitions import FactorDefinition
from finstack_quant.models.factor.risk._functions import RiskMeasure

class FactorCovarianceMatrix:
    """
    Validated factor covariance matrix with deterministic row-major storage.

    Entries use each factor's canonical bump unit. Credit calibration returns
    annual covariance. A forecast already covers the requested year fraction.
    Both retain the source horizon and coordinate units in ``origin``.
    A supplied configuration or decomposition basis must match that origin.
    IDs must be unique and nonblank. The matrix must be exactly symmetric. A zero-variance
    factor must have zero covariance with every factor. The positive-variance
    block must pass a zero-tolerance pivoted PSD check in correlation units.
    Instances compare equal when identifiers, data and declared origins match.

    Examples
    --------
    >>> from finstack_quant.models.factor import FactorCovarianceMatrix
    >>> matrix = FactorCovarianceMatrix(["a", "b"], [[0.04, 0.0], [0.0, 0.01]])
    >>> matrix.origin is None
    True
    >>> (matrix.variance("a"), float(matrix.to_pandas().loc["b", "b"]))
    (0.04, 0.01)
    """

    def __init__(
        self,
        factor_ids: list[str],
        data: list[float] | list[list[float]] | npt.NDArray[np.float64] | pd.DataFrame | pl.DataFrame | Any,
    ) -> None:
        """
        Build and validate a covariance matrix.

        Parameters
        ----------
        factor_ids : list[str]
            Ordered, unique, nonblank factor identifiers defining both axes.
        data : list[float] | list[list[float]] | numpy.ndarray | DataFrame
            Covariances for one horizon as a nested list, 2-D array or pandas,
            Polars or Arrow table of shape ``(n, n)``, or a flat row-major list
            of ``n * n`` values, in ``factor_ids`` order. This constructor accepts
            external data, with units and horizon declared at use. A table that names its
            rows or columns must name them in that order; default positions
            (0, 1, ...) count as unnamed.

        Raises
        ------
        ValueError
            If ``data`` is not ``n x n``, a table is labelled in another order
            than ``factor_ids``, an identifier is blank or repeats, the matrix is
            asymmetric or nonfinite, a zero-variance factor has a nonzero covariance,
            or the normalized covariance is indefinite.
        RuntimeError
            If normalizing a nonzero covariance to correlation units underflows.
        """
        ...

    @staticmethod
    def from_json(json: str) -> FactorCovarianceMatrix:
        """Deserialize and validate a covariance matrix from canonical JSON.

        Parameters
        ----------
        json : str
            Object with ordered ``factor_ids``, dimension ``n``, and row-major ``data``.

        Returns
        -------
        FactorCovarianceMatrix
            Validated symmetric positive-semidefinite covariance matrix.

        Raises
        ------
        ValueError
            If JSON is malformed, dimensions disagree, IDs are blank or repeat, or the matrix is invalid.

        Examples
        --------
        >>> FactorCovarianceMatrix.from_json('{"factor_ids":[],"n":0,"data":[]}').n_factors
        0
        """
        ...

    def to_json(self) -> str:
        """Serialize this matrix to canonical JSON.

        Returns
        -------
        str
            Compact JSON with ordered axes and row-major covariance data.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer pair ``(from_json, (json,))`` used by :mod:`pickle`.
        """
        ...

    @staticmethod
    def from_dataframe(df: pd.DataFrame | pl.DataFrame | Any) -> FactorCovarianceMatrix:
        """Build a covariance matrix from a labeled square DataFrame or Arrow table.

        Parameters
        ----------
        df : pandas.DataFrame | polars.DataFrame | Any
            Covariances for one horizon in canonical bump units. Pandas frames
            match row index and column labels; Polars and Arrow tables accept
            either a square all-numeric table whose column names give the factor
            order or an ``(n, n + 1)`` table whose first column gives the row
            factor identifiers matching the remaining column names in order.

        Returns
        -------
        FactorCovarianceMatrix
            Validated covariance matrix using the frame's factor order.

        Raises
        ------
        TypeError
            If ``df`` is not a pandas/Polars DataFrame or Arrow table, or an axis
            contains non-string labels.
        ValueError
            If axes differ, IDs are blank or repeat, values cannot convert to float64, or the matrix is
            nonfinite, asymmetric or not positive semidefinite.

        Examples
        --------
        >>> import pandas as pd
        >>> from finstack_quant.models.factor import FactorCovarianceMatrix
        >>> frame = pd.DataFrame([[0.04]], index=["equity"], columns=["equity"])
        >>> FactorCovarianceMatrix.from_dataframe(frame).variance("equity")
        0.04
        """
        ...

    @property
    def n_factors(self) -> int:
        """Return the number of covariance axes.

        Returns
        -------
        int
            Number of factor IDs, equal to the matrix row and column count.

        Raises
        ------
        None
            This property does not raise.
        """
        ...

    @property
    def factor_ids(self) -> list[str]:
        """Return ordered factor identifiers for rows and columns.

        Returns
        -------
        list[str]
            Independent copy of the canonical covariance-axis order.

        Raises
        ------
        None
            This property does not raise.
        """
        ...

    @property
    def origin(self) -> FactorCovarianceOrigin | None:
        """Return the horizon and factor coordinates recorded at matrix creation.

        Returns
        -------
        FactorCovarianceOrigin | None
            The year fraction and ordered covariance units, or ``None`` for an
            external matrix whose basis must be supplied by the caller.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def data(self) -> list[float]:
        """Return row-major covariance values for the matrix horizon.

        Returns
        -------
        list[float]
            ``n_factors * n_factors`` entries in canonical factor order.

        Raises
        ------
        None
            This property does not raise.
        """
        ...

    def variance(self, factor_id: str) -> float:
        """Return one factor's variance over the matrix horizon.

        Parameters
        ----------
        factor_id : str
            Factor identifier exactly as listed in ``factor_ids``.

        Returns
        -------
        float
            Diagonal covariance entry, in the factor's bump units squared.

        Raises
        ------
        KeyError
            If ``factor_id`` is not a factor of this matrix.
        """
        ...

    def variance_table(self) -> ArrowTable:
        """Tabulate each factor's variance and volatility over the matrix horizon.

        Returns
        -------
        ArrowTable
            One row per factor in matrix order: ``factor_id``, ``variance``
            (the diagonal entry, in the factor's bump units squared) and
            ``volatility`` (its square root, in bump units).

        Raises
        ------
        ValueError
            If the table cannot be built.

        Examples
        --------
        >>> from finstack_quant.models.factor import FactorCovarianceMatrix
        >>> matrix = FactorCovarianceMatrix(["a", "b"], [[0.04, 0.0], [0.0, 0.01]])
        >>> matrix.variance_table().to_pandas().values.tolist()
        [['a', 0.04, 0.2], ['b', 0.01, 0.1]]
        """
        ...

    def covariance(self, lhs: str, rhs: str) -> float:
        """Return covariance between two factors over the matrix horizon.

        Parameters
        ----------
        lhs : str
            Row factor identifier exactly as listed in ``factor_ids``.
        rhs : str
            Column factor identifier exactly as listed in ``factor_ids``.

        Returns
        -------
        float
            Covariance entry, in the product of the two factors' bump units.

        Raises
        ------
        KeyError
            If either identifier is not a factor of this matrix.
        """
        ...

    def correlation(self, lhs: str, rhs: str) -> float | None:
        """Return correlation between two factors.

        Parameters
        ----------
        lhs : str
            First factor identifier exactly as listed in ``factor_ids``.
        rhs : str
            Second factor identifier exactly as listed in ``factor_ids``.

        Returns
        -------
        float or None
            Covariance normalized by both standard deviations. Returns ``None`` when either factor has zero variance.

        Raises
        ------
        KeyError
            If either identifier is not a factor of this matrix.
        """
        ...

    def to_numpy(self) -> npt.NDArray[np.float64]:
        """
        The matrix as an ``(n, n)`` float64 NumPy array.

        Returns
        -------
        numpy.ndarray
            Row-major covariance in ``factor_ids`` order.

        Notes
        -----
        This method does not raise; it copies the stored data.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        The matrix as an :class:`~finstack_quant.core.table.ArrowTable` with leading ``factor_id`` column.

        Returns
        -------
        ArrowTable
            Table with ``factor_id`` followed by one float64 column per factor ID.

        Raises
        ------
        ValueError
            If the Arrow table cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        The matrix as a square pandas ``DataFrame`` (lazily imports ``pandas``).

        Returns
        -------
        pd.DataFrame
            Indexed and columned by ``factor_ids``.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If pandas cannot build the frame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        The matrix as a Polars ``DataFrame`` with leading ``factor_id`` column (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            Frame with string column ``factor_id`` followed by one float64 column per factor ID.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If Polars cannot build the frame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        The matrix as a ``pyarrow.Table`` with leading ``factor_id`` column (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            Table with string column ``factor_id`` followed by one float64 column per factor ID.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If PyArrow cannot build the table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

class FactorModelConfig:
    """
    Portfolio factor-model configuration assembled at a forecast horizon.

    Every configuration requires a finite nonnegative ``horizon_years``.
    Its covariance covers that horizon. Portfolio risk multiplies annual
    issuer variance by the same year fraction.

    Examples
    --------
    >>> from finstack_quant.models.factor import FactorModelConfig
    >>> config = FactorModelConfig.from_json(
    ...     '{"factors":[],"covariance":{"factor_ids":[],"n":0,"data":[]},"matching":{"mapping_table":[]},"risk_measure":"variance","horizon_years":1.0}'
    ... )
    >>> config.n_factors
    0
    """

    def __init__(
        self,
        factors: Sequence[FactorDefinition],
        covariance: FactorCovarianceMatrix,
        matching: MatchingConfig,
        *,
        risk_measure: RiskMeasure | str,
        horizon_years: float,
        bump_config: BumpSizeConfig | None = None,
        unmatched_policy: Literal["strict", "warn"] | None = None,
    ) -> None:
        """Assemble and validate a factor-model configuration from its parts.

        Parameters
        ----------
        factors : Sequence[FactorDefinition]
            Factor definitions in covariance order; each names the market
            objects its factor moves.
        covariance : FactorCovarianceMatrix
            Factor covariance over the forecast horizon, its ``factor_ids``
            equal to the factors' ids in the same order.
        matching : MatchingConfig
            How positions are matched to factors, in its wire form: for
            example ``{"mapping_table": [{"factor_id": "usd_ois",
            "attribute_filter": {}, "dependency_filter": {}}]}`` (first
            matching rule wins), or a ``cascade``, ``hierarchical`` or
            ``credit_hierarchical`` matcher.
        risk_measure : RiskMeasure | str
            Risk measure reported by the model (``"variance"``,
            ``"volatility"``, VaR or ES).
        horizon_years : float
            Finite nonnegative year fraction covered by the supplied covariance.
            At zero horizon the covariance matrix must be zero.
        bump_config : BumpSizeConfig | None, optional
            Per-asset-class bump sizes for sensitivities (``rates_bp``,
            ``credit_bp``, ``equity_pct``, ``fx_pct`` or ``vol_points``) or exact factor-ID
            magnitudes in ``overrides``. Supply a positive
            magnitude for every active finite difference.
        unmatched_policy : {"strict", "warn"} | None, optional
            What happens to a position dependency no factor matches;
            ``None`` uses ``"strict"`` (an error). Under ``"warn"``, unmatched entries
            remain visible in the assignment report. Missing required exposure
            still prevents a complete numerical report.

        Raises
        ------
        TypeError
            If ``factors`` or ``covariance`` is not its typed class.
        ValueError
            If ``matching``, ``bump_config`` or ``unmatched_policy`` does not
            decode, the covariance ids differ from the factor ids, matching
            rules name undeclared factors, or a market mapping names no market
            object.

        Examples
        --------
        >>> from finstack_quant.models.factor import (
        ...     FactorCovarianceMatrix,
        ...     FactorDefinition,
        ...     FactorModelConfig,
        ...     MarketMapping,
        ... )
        >>> rates = FactorDefinition("usd_ois", "rates", MarketMapping.curve_parallel(["USD-OIS"], "rate_bp"))
        >>> config = FactorModelConfig(
        ...     [rates],
        ...     FactorCovarianceMatrix(["usd_ois"], [[10_000.0]]),
        ...     {"mapping_table": [{"factor_id": "usd_ois", "attribute_filter": {}, "dependency_filter": {}}]},
        ...     risk_measure="volatility",
        ...     horizon_years=1.0,
        ...     bump_config={"rates_bp": 1.0},
        ... )
        >>> (config.factor_ids, config.risk_measure.to_json())
        (['usd_ois'], '"volatility"')
        """
        ...

    @staticmethod
    def from_json(json: str) -> FactorModelConfig:
        """Deserialize and validate a factor-model configuration.

        Parameters
        ----------
        json : str
            Canonical Rust ``FactorModelConfig`` JSON.

        Returns
        -------
        FactorModelConfig
            Typed configuration with matching and covariance invariants checked.

        Raises
        ------
        ValueError
            If JSON is malformed, matching rules reference undeclared factors,
            or a factor's market mapping names no market object (an empty
            curve, ticker, surface or tenor-weight list; assignment-driven credit uses
            ``"assignment_credit"``).

        Examples
        --------
        >>> FactorModelConfig.from_json(
        ...     '{"factors":[],"covariance":{"factor_ids":[],"n":0,"data":[]},"matching":{"mapping_table":[]},"risk_measure":"variance","horizon_years":1.0}'
        ... ).factor_ids
        []
        """
        ...

    def to_json(self) -> str:
        """Serialize this configuration to canonical JSON.

        Returns
        -------
        str
            Compact JSON accepted by factor-risk workflows.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer pair ``(from_json, (json,))`` used by :mod:`pickle`.
        """
        ...

    def validate(self) -> None:
        """Validate that matching rules emit only declared factor IDs.

        Raises
        ------
        ValueError
            If a matcher references an undeclared factor or duplicates issuer
            rows, a market mapping has empty or incompatible targets, or the
            covariance, horizon or supplied bump sizes are invalid. Use
            ``assignment_credit`` for assignment-driven credit exposures.
        """
        ...

    @property
    def n_factors(self) -> int:
        """Return the number of configured factors.

        Returns
        -------
        int
            Length of the factor definition list.

        Raises
        ------
        None
            This property does not raise.
        """
        ...

    @property
    def factor_ids(self) -> list[str]:
        """Return factor-definition IDs in canonical order.

        Returns
        -------
        list[str]
            Ordered IDs aligned to covariance axes.

        Raises
        ------
        None
            This property does not raise.
        """
        ...

    @property
    def factors(self) -> list[FactorDefinition]:
        """Return typed factor definitions in canonical order.

        Returns
        -------
        list[FactorDefinition]
            Ordered factor definitions aligned to covariance axes.

        Raises
        ------
        None
            This property does not raise.
        """
        ...

    @property
    def covariance(self) -> FactorCovarianceMatrix:
        """Return the covariance matrix aligned to ``factor_ids``.

        Returns
        -------
        FactorCovarianceMatrix
            Independent typed covariance wrapper.

        Raises
        ------
        None
            This property does not raise.
        """
        ...

    @property
    def matching(self) -> dict[str, Any]:
        """Return the declarative factor-matching configuration.

        Returns
        -------
        dict[str, Any]
            Structured Python representation of the canonical matching variant.

        Raises
        ------
        ValueError
            If conversion to Python values fails.
        """
        ...

    @property
    def horizon_years(self) -> float:
        """Return the horizon of the supplied risk inputs.

        Returns
        -------
        float
            Finite nonnegative year fraction. No further annualization is applied.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def risk_measure(self) -> RiskMeasure:
        """Return the typed portfolio risk measure.

        Returns
        -------
        RiskMeasure
            Variance, volatility, VaR, or expected-shortfall aggregation measure.

        Raises
        ------
        None
            This property does not raise.
        """
        ...

    @property
    def bump_config(self) -> dict[str, Any] | None:
        """Return optional finite-difference bump overrides.

        Returns
        -------
        dict[str, Any] or None
            Structured bump configuration, or ``None`` when no finite differences are configured.

        Raises
        ------
        ValueError
            If conversion to Python values fails.
        """
        ...

    @property
    def unmatched_policy(self) -> str | None:
        """Return the policy for unmatched dependencies.

        Returns
        -------
        str or None
            ``"strict"``, ``"warn"``, or ``None`` for the strict default.

        Raises
        ------
        None
            This property does not raise.
        """
        ...

    def __repr__(self) -> str: ...
