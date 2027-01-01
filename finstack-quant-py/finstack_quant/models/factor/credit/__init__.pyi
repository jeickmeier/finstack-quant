"""
Credit factor hierarchy: calibration, decomposition, and covariance forecasts.

Bindings for ``finstack-quant-factor`` credit hierarchy artifacts. Models
are JSON-first: calibrate or load a :class:`CreditFactorModel`, decompose
observed spreads into level/adder components, link period-to-period changes, and
forecast factor covariance for risk reporting.

Examples
--------
>>> from finstack_quant.models.factor.credit import CreditFactorModel
>>> try:
...     CreditFactorModel.from_json("{}")
... except ValueError as exc:
...     "missing field" in str(exc)
True
"""

from __future__ import annotations

import datetime
from collections.abc import Mapping, Sequence
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.models.factor.risk import RiskMeasure
from typing import Any

import numpy as np
import numpy.typing as npt
import pandas as pd
import polars as pl

from finstack_quant.core.table import ArrowTable, LabeledSeries
from finstack_quant.models.factor import FactorCovarianceMatrix, FactorModelConfig
from finstack_quant._wire.factor import (
    CreditCalibrationConfig,
    CreditCalibrationDiagnostics,
    CreditCalibrationInputs,
    FactorCorrelationMatrix,
    IssuerProxy,
)

class CreditFactorModel(_FactoryOnly):
    """
    Calibrated credit factor hierarchy artifact.

    Produced by :class:`CreditCalibrator` or loaded via :meth:`from_json`.
    Calibrated JSON carries the original decimal inputs and effective
    configuration under ``source.calibrated_v1``. Restoration replays the
    calibration. Externally authored models use ``source="supplied"`` and
    cannot claim calibrated covariance diagnostics.

    Examples
    --------
    >>> from finstack_quant.models.factor.credit import CreditCalibrator, CreditFactorModel
    >>> config = {
    ...     "hierarchy": {"levels": []},
    ...     "min_bucket_size_per_level": {"per_level": []},
    ...     "covariance_strategy": "diagonal",
    ...     "bucket_weighting": "equal",
    ...     "policy": "globally_off",
    ...     "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
    ...     "vol_model": "sample",
    ...     "beta_shrinkage": "none",
    ...     "panel_frequency": "monthly",
    ...     "use_returns_or_levels": "returns",
    ... }
    >>> inputs = {
    ...     "history_panel": {
    ...         "observation_cut": "close",
    ...         "dates": ["2024-01-01", "2024-02-01", "2024-03-01"],
    ...         "spreads": {"A": [0.010, 0.0101, 0.0102]},
    ...     },
    ...     "issuer_tags": {"tags": {"A": {}}},
    ...     "generic_factor": {
    ...         "observation_cut": "close",
    ...         "spec": {"name": "G", "series_id": "G"},
    ...         "values": [0.010, 0.0101, 0.0102],
    ...     },
    ...     "as_of": "2024-03-01",
    ...     "as_of_spreads": {"A": 0.0102},
    ...     "idiosyncratic_overrides": {},
    ... }
    >>> calibrated = CreditCalibrator(config).calibrate(inputs)
    >>> CreditFactorModel.from_json(calibrated.to_json()).schema
    'finstack_quant.credit_factor_model/1'
    """

    @staticmethod
    def from_json(json: str) -> CreditFactorModel:
        """
        Deserialize a credit factor model from JSON.

        Parameters
        ----------
        json : str
            JSON string produced by :meth:`to_json` or the offline calibrator.

        Returns
        -------
        CreditFactorModel
            Parsed, validated model instance.

        Raises
        ------
        ValueError
            If the JSON is malformed, a credit horizon is not one year, or
            the model fails structural validation or calibration replay.

        Examples
        --------
        >>> from finstack_quant.models.factor.credit import CreditFactorModel
        >>> try:
        ...     CreditFactorModel.from_json("{}")
        ... except ValueError as exc:
        ...     "missing field" in str(exc)
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this model to canonical JSON with its source and loading records.

        Returns
        -------
        str
            A complete model including decimal input history when calibrated.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Serialize through JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` for :mod:`pickle`.
        """
        ...

    @property
    def schema(self) -> str:
        """
        Namespaced schema marker (``"finstack_quant.credit_factor_model/1"``).

        Returns
        -------
        str
            Exact contract marker embedded in the artifact.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def as_of(self) -> str:
        """
        Calibration anchor date as an ISO 8601 string.

        Returns
        -------
        str
            Model as-of date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def n_levels(self) -> int:
        """
        Number of hierarchy levels (broadest to narrowest).

        Returns
        -------
        int
            Count of hierarchy dimensions.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def n_issuers(self) -> int:
        """
        Number of issuer beta rows in the artifact.

        Returns
        -------
        int
            Issuer count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def n_factors(self) -> int:
        """
        Number of systematic factors in the model configuration.

        Returns
        -------
        int
            Factor count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def calibration_window(self) -> tuple[datetime.date, datetime.date]:
        """
        History window consumed by calibration.

        Returns
        -------
        tuple[datetime.date, datetime.date]
            ``(start, end)`` of the calibration panel, both inclusive.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def policy(self) -> str:
        """
        Issuer-beta policy used during calibration.

        Returns
        -------
        str
            Variant label: ``"dynamic"`` or ``"globally_off"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def panel_frequency(self) -> str:
        """
        Panel observation frequency that fixed the annualization factor.

        Returns
        -------
        str
            ``"daily"``, ``"monthly"`` or ``"quarterly"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def bucket_weighting(self) -> str:
        """
        Bucket-mean weighting used at calibration.

        Returns
        -------
        str
            ``"equal"`` or ``"dts"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def config(self) -> FactorModelConfig:
        """
        Point-in-time factor-model configuration embedded in the artifact.

        Returns
        -------
        FactorModelConfig
            Factors, covariance and matching rules used for point-in-time risk.

        Notes
        -----
        This accessor does not raise; it returns a copy of the stored value.
        """
        ...

    @property
    def covariance(self) -> FactorCovarianceMatrix:
        """
        Point-in-time factor covariance matrix (``config.covariance``).

        Returns
        -------
        FactorCovarianceMatrix
            Annualized covariance aligned with ``factor_ids()``.

        Notes
        -----
        This accessor does not raise; it returns a copy of the stored value.
        """
        ...

    @property
    def diagnostics(self) -> CreditCalibrationDiagnostics:
        """
        Structured calibration diagnostics.

        Returns
        -------
        CreditCalibrationDiagnostics
            Canonical serde fields: ``mode_counts``, ``bucket_sizes_per_level``,
            ``fold_ups``, ``tag_taxonomy``, optional ``r_squared_histogram``, and
            optional ``covariance`` (carrying ``strategy``, ``observation_count``,
            ``observation_span``, ``annualization_factor``, ``vol_model``,
            ``repair_applied``, ``repair_distance``, ``max_repair_distance``,
            ``shrinkage_intensity``, ``pre_ridge_correlation``, and
            ``standalone_factor_variances``).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def static_correlation(self) -> FactorCorrelationMatrix:
        """
        Static factor correlation matrix derived from the calibrated covariance matrix.

        Returns
        -------
        FactorCorrelationMatrix
            ``{"factor_ids": [...], "data": [[float | None, ...], ...]}`` with
            unit diagonal on positive-variance axes and ``None`` on zero-variance axes.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the per-issuer beta rows as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            One row per issuer, sorted by ``issuer_id``. Columns:
            ``issuer_id``, ``tags`` (JSON-encoded string), ``mode``
            (``"issuer_beta"`` / ``"bucket_only"``), ``beta_pc``,
            ``beta_levels`` (JSON-encoded float array aligned with
            ``level_names()``), ``loadings`` (JSON decisions, generic first,
            distinguishing fitted zeros from folded levels),
            ``adder_at_anchor`` (bp), ``adder_vol_annualized`` (bp per
            square-root year), ``adder_vol_source`` (source name, with peer
            counts and reasons available in :meth:`to_json`), ``r_squared`` and
            ``n_obs`` (null / ``NaN`` when no generic regression ran) and
            ``spread_duration`` (years, null if omitted with equal weights).

        Raises
        ------
        ValueError
            If the credit model is invalid or a row cannot be serialized.

        Examples
        --------
        >>> from finstack_quant.models.factor.credit import CreditCalibrator
        >>> config = {
        ...     "hierarchy": {"levels": []},
        ...     "min_bucket_size_per_level": {"per_level": []},
        ...     "covariance_strategy": "diagonal",
        ...     "bucket_weighting": "equal",
        ...     "policy": "globally_off",
        ...     "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
        ...     "vol_model": "sample",
        ...     "beta_shrinkage": "none",
        ...     "panel_frequency": "monthly",
        ...     "use_returns_or_levels": "returns",
        ... }
        >>> inputs = {
        ...     "history_panel": {
        ...         "observation_cut": "close",
        ...         "dates": ["2024-01-01", "2024-02-01", "2024-03-01"],
        ...         "spreads": {"A": [0.010, 0.0101, 0.0102]},
        ...     },
        ...     "issuer_tags": {"tags": {"A": {}}},
        ...     "generic_factor": {
        ...         "observation_cut": "close",
        ...         "spec": {"name": "G", "series_id": "G"},
        ...         "values": [0.010, 0.0101, 0.0102],
        ...     },
        ...     "as_of": "2024-03-01",
        ...     "as_of_spreads": {"A": 0.0102},
        ...     "idiosyncratic_overrides": {},
        ... }
        >>> CreditCalibrator(config).calibrate(inputs).to_arrow().num_rows
        1
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the per-issuer beta rows as a pandas ``DataFrame`` (lazily imports ``pandas``).

        Returns
        -------
        pd.DataFrame
            One row per issuer, sorted by ``issuer_id``. Columns:
            ``issuer_id``, ``tags`` (JSON-encoded string), ``mode``
            (``"issuer_beta"`` / ``"bucket_only"``), ``beta_pc``,
            ``beta_levels`` (JSON-encoded float array aligned with
            ``level_names()``), ``loadings`` (JSON decisions, generic first,
            distinguishing fitted zeros from folded levels),
            ``adder_at_anchor`` (bp), ``adder_vol_annualized`` (bp per
            square-root year), ``adder_vol_source`` (source name, with peer
            counts and reasons available in :meth:`to_json`), ``r_squared`` and
            ``n_obs`` (``NaN`` when no generic regression ran) and ``spread_duration``
            (years, ``NaN`` if omitted with equal weights).

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the credit model is invalid or a row cannot be serialized.

        Examples
        --------
        >>> from finstack_quant.models.factor.credit import CreditCalibrator
        >>> config = {
        ...     "hierarchy": {"levels": []},
        ...     "min_bucket_size_per_level": {"per_level": []},
        ...     "covariance_strategy": "diagonal",
        ...     "bucket_weighting": "equal",
        ...     "policy": "globally_off",
        ...     "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
        ...     "vol_model": "sample",
        ...     "beta_shrinkage": "none",
        ...     "panel_frequency": "monthly",
        ...     "use_returns_or_levels": "returns",
        ... }
        >>> inputs = {
        ...     "history_panel": {
        ...         "observation_cut": "close",
        ...         "dates": ["2024-01-01", "2024-02-01", "2024-03-01"],
        ...         "spreads": {"A": [0.010, 0.0101, 0.0102]},
        ...     },
        ...     "issuer_tags": {"tags": {"A": {}}},
        ...     "generic_factor": {
        ...         "observation_cut": "close",
        ...         "spec": {"name": "G", "series_id": "G"},
        ...         "values": [0.010, 0.0101, 0.0102],
        ...     },
        ...     "as_of": "2024-03-01",
        ...     "as_of_spreads": {"A": 0.0102},
        ...     "idiosyncratic_overrides": {},
        ... }
        >>> list(CreditCalibrator(config).calibrate(inputs).to_pandas()["issuer_id"])
        ['A']
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the per-issuer beta rows as a Polars ``DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row per issuer, sorted by ``issuer_id``. Columns match
            :meth:`to_arrow`, with ``tags`` and ``beta_levels`` as JSON strings.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the credit model is invalid or a row cannot be serialized.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the per-issuer beta rows as a ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row per issuer, sorted by ``issuer_id``. Columns match
            :meth:`to_arrow`, with ``tags`` and ``beta_levels`` as JSON strings.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the credit model is invalid or a row cannot be serialized.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def level_names(self) -> list[str]:
        """
        Return hierarchy level names.

        Returns
        -------
        list[str]
            Dimension keys, broadest first (e.g. ``["rating", "region",
            "sector"]`` or a custom dimension's own key) — the same keys as
            the issuer tags and ``to_json``.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def issuer_ids(self) -> list[str]:
        """
        Return issuer IDs present in the artifact.

        Returns
        -------
        list[str]
            Issuer identifier strings.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def factor_ids(self) -> list[str]:
        """
        Return factor IDs in the model configuration.

        Returns
        -------
        list[str]
            Factor identifier strings.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def __repr__(self) -> str: ...

class CreditCalibrator:
    """
    Deterministic calibrator that produces a :class:`CreditFactorModel`.

    Supply an explicit ``CreditCalibrationConfig`` and a complete spread
    panel. The issuer and generic series must use the same observation cut.

    Examples
    --------
    >>> from finstack_quant.models.factor.credit import CreditCalibrator
    >>> config = {
    ...     "hierarchy": {"levels": []},
    ...     "min_bucket_size_per_level": {"per_level": []},
    ...     "covariance_strategy": "diagonal",
    ...     "bucket_weighting": "equal",
    ...     "policy": "globally_off",
    ...     "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
    ...     "vol_model": "sample",
    ...     "beta_shrinkage": "none",
    ...     "panel_frequency": "monthly",
    ...     "use_returns_or_levels": "returns",
    ... }
    >>> inputs = {
    ...     "history_panel": {
    ...         "observation_cut": "close",
    ...         "dates": ["2024-01-01", "2024-02-01", "2024-03-01"],
    ...         "spreads": {"A": [0.010, 0.0101, 0.0102]},
    ...     },
    ...     "issuer_tags": {"tags": {"A": {}}},
    ...     "generic_factor": {
    ...         "observation_cut": "close",
    ...         "spec": {"name": "G", "series_id": "G"},
    ...         "values": [0.010, 0.0101, 0.0102],
    ...     },
    ...     "as_of": "2024-03-01",
    ...     "as_of_spreads": {"A": 0.0102},
    ...     "idiosyncratic_overrides": {},
    ... }
    >>> CreditCalibrator(config).calibrate(inputs).n_issuers
    1
    """

    def __init__(self, config: CreditCalibrationConfig) -> None:
        """
        Construct a calibrator from a ``CreditCalibrationConfig``.

        Parameters
        ----------
        config : CreditCalibrationConfig
            Specify the hierarchy, one positive size threshold per level,
            issuer policy, shrinkage, weighting, peel space, frequency, variance
            model, covariance strategy and correlation repair controls.
            Daily panels also require a business calendar in ``daily_calendar``.
            An unavailable dynamic fit needs ``allow_unit_beta_proxy=True``.
            Peer estimates for residual risk require ``min_residual_peers``
            of at least two issuers with their own historical estimates.
            Global pooling also needs ``allow_global_residual_proxy=True``.
            Omitting proxy permissions leaves them disabled.

        Raises
        ------
        ValueError
            If ``config`` omits a required field, names an unknown field or uses an invalid enum label.
        TypeError
            If ``config`` is missing or is not a dictionary.
        """
        ...

    def calibrate(self, inputs: CreditCalibrationInputs) -> CreditFactorModel:
        """
        Run calibration and return a validated factor model.

        Parameters
        ----------
        inputs : CreditCalibrationInputs
            ``CreditCalibrationInputs`` as a dict:
            ``history_panel`` (``dates`` + per-issuer decimal spread lists),
            ``issuer_tags``, ``generic_factor``, ``as_of``, ``as_of_spreads``
            and ``idiosyncratic_overrides`` (empty dict if unused).
            Declare the same nonblank ``observation_cut`` on ``history_panel``
            and ``generic_factor``. Include at least two changes and positive
            ``spread_durations`` in years for DTS weighting.
            Spreads are decimal (``0.01`` = 100 bp). Overrides are decimal
            spread volatility per square-root year (``0.001`` = 10 bp/√year).

        Returns
        -------
        CreditFactorModel
            Calibrated hierarchy artifact. Its JSON issuer rows identify
            the source of residual volatility and list loading decisions in
            generic-then-hierarchy order.

        Raises
        ------
        ValueError
            If ``inputs`` is structurally invalid or calibration rejects the
            panel, including an unavailable fit or residual estimate with
            no authorized proxy or override.

        Examples
        --------
        >>> from finstack_quant.models.factor.credit import CreditCalibrator
        >>> config = {
        ...     "hierarchy": {"levels": []},
        ...     "min_bucket_size_per_level": {"per_level": []},
        ...     "covariance_strategy": "diagonal",
        ...     "bucket_weighting": "equal",
        ...     "policy": "globally_off",
        ...     "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
        ...     "vol_model": "sample",
        ...     "beta_shrinkage": "none",
        ...     "panel_frequency": "monthly",
        ...     "use_returns_or_levels": "returns",
        ... }
        >>> inputs = {
        ...     "history_panel": {
        ...         "observation_cut": "close",
        ...         "dates": ["2024-01-01", "2024-02-01", "2024-03-01"],
        ...         "spreads": {"A": [0.010, 0.0101, 0.0102]},
        ...     },
        ...     "issuer_tags": {"tags": {"A": {}}},
        ...     "generic_factor": {
        ...         "observation_cut": "close",
        ...         "spec": {"name": "G", "series_id": "G"},
        ...         "values": [0.010, 0.0101, 0.0102],
        ...     },
        ...     "as_of": "2024-03-01",
        ...     "as_of_spreads": {"A": 0.0102},
        ...     "idiosyncratic_overrides": {},
        ... }
        >>> CreditCalibrator(config).calibrate(inputs).n_factors
        1
        """
        ...

    @staticmethod
    def from_dataframe(
        spreads: pd.DataFrame | pl.DataFrame | Any,
        tags: Mapping[str, Mapping[str, str]] | pd.DataFrame | pl.DataFrame | Any,
        generic: pd.Series | pl.Series | pd.DataFrame | pl.DataFrame | Sequence[float] | npt.NDArray[np.float64] | Any,
        panel_spec: Mapping[str, str],
        spread_durations: Mapping[str, float] | pd.Series | pd.DataFrame | pl.DataFrame | Any | None = None,
        *,
        config: CreditCalibrationConfig,
        date_col: str | None = None,
    ) -> CreditFactorModel:
        """
        Calibrate straight from pandas, Polars, or Arrow tabular objects.

        Converts the frames to the Rust panel types; Rust
        ``CreditCalibrationInputs::from_panel`` anchors the run at the last
        index date (the only anchor calibration accepts) with the last row as
        the anchor spreads, then :meth:`calibrate` runs under ``config``.
        This constructor supplies no residual volatility overrides. Use
        :meth:`calibrate` with explicit inputs to provide those overrides.

        Parameters
        ----------
        spreads : pd.DataFrame | pl.DataFrame | Any
            Decimal spreads (``0.01`` = 100 bp) in a pandas ``DataFrame``,
            Polars ``DataFrame``, or Arrow table with one column per issuer and
            no gaps. Calibration rejects ``NaN`` and ``null`` observations.
            Dates come from the pandas index,
            ``date_col``, or a unique Polars/Arrow date column. The last date
            becomes the model's ``as_of``.
        tags : Mapping[str, Mapping[str, str]] | pd.DataFrame | pl.DataFrame | Any
            ``{issuer: {dimension_key: tag}}`` mapping or a pandas/Polars/Arrow
            table of hierarchy dimension columns (``"rating"``, ``"region"``,
            ...) keyed by the pandas index or an ``"issuer"``/``"issuer_id"``
            column (or the first column).
        generic : pd.Series | pl.Series | pd.DataFrame | pl.DataFrame | Sequence[float] | numpy.ndarray | Any
            Decimal spreads in a vector or a table with one value column.
            Dated Series and tables are reordered to the exact panel dates.
            Duplicate, missing or extra dates raise ``ValueError``. Sequences,
            NumPy arrays, Polars Series, undated tables and pandas objects
            with a default RangeIndex use panel row order.
        panel_spec : Mapping[str, str]
            Map ``name`` and ``series_id`` to the generic series identity and
            ``spread_cut`` and ``generic_cut`` to the respective source observation
            labels. Both labels must be nonblank and agree exactly.
        spread_durations : Mapping[str, float] | pd.Series | pd.DataFrame | pl.DataFrame | Any | None
            ``{issuer: years}`` mapping, ``pandas.Series`` indexed by issuer,
            or two-column Polars/pandas/Arrow table of ``(issuer, duration)``;
            required when ``bucket_weighting="dts"``.
        config : CreditCalibrationConfig
            Explicit estimator, weighting, clock and hierarchy choices as in :meth:`__init__`.
        date_col : str | None, optional
            Column name holding observation dates in ``spreads`` (and optional
            date column in ``generic``). Auto-detects a unique Polars/Arrow
            date or datetime column when ``None``; optional for pandas
            ``DataFrame`` inputs to select a date column instead of the index.

        Returns
        -------
        CreditFactorModel
            Calibrated hierarchy artifact.

        Raises
        ------
        ValueError
            If the panel is empty, ``panel_spec`` is incomplete, source cuts
            disagree, the frames are misaligned, or calibration
            rejects the inputs.
        TypeError
            If a table or vector has an unsupported type, a duration input lacks
            issuer keys or a required mapping is missing.
        KeyError
            If the requested observation date column is absent from the spread panel.

        Examples
        --------
        >>> import pandas as pd
        >>> from finstack_quant.models.factor.credit import CreditCalibrator
        >>> spreads = pd.DataFrame({"A": [0.010, 0.0101, 0.0102]}, index=["2024-01-01", "2024-02-01", "2024-03-01"])
        >>> model = CreditCalibrator.from_dataframe(
        ...     spreads,
        ...     {"A": {}},
        ...     [0.010, 0.0101, 0.0102],
        ...     {"name": "CDX IG 5Y", "series_id": "cdx.ig.5y", "spread_cut": "close", "generic_cut": "close"},
        ...     config={
        ...         "hierarchy": {"levels": []},
        ...         "min_bucket_size_per_level": {"per_level": []},
        ...         "covariance_strategy": "diagonal",
        ...         "bucket_weighting": "equal",
        ...         "policy": "globally_off",
        ...         "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
        ...         "vol_model": "sample",
        ...         "beta_shrinkage": "none",
        ...         "panel_frequency": "monthly",
        ...         "use_returns_or_levels": "returns",
        ...     },
        ... )
        >>> model.n_issuers
        1
        """
        ...

    @property
    def config(self) -> CreditCalibrationConfig:
        """
        The calibration configuration as a dict (canonical serde fields).

        Returns
        -------
        CreditCalibrationConfig
            ``CreditCalibrationConfig`` with every field populated.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __repr__(self) -> str: ...

class LevelsAtDate(_FactoryOnly):
    """
    Decomposed credit spread levels at a single observation date.

    The JSON snapshot records the frozen model basis and the issuer rows
    used for the peel, including the source for each proxy.

    Examples
    --------
    >>> from finstack_quant.models.factor.credit import CreditCalibrator, decompose_levels
    >>> config = {
    ...     "hierarchy": {"levels": []},
    ...     "min_bucket_size_per_level": {"per_level": []},
    ...     "covariance_strategy": "diagonal",
    ...     "bucket_weighting": "equal",
    ...     "policy": "globally_off",
    ...     "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
    ...     "vol_model": "sample",
    ...     "beta_shrinkage": "none",
    ...     "panel_frequency": "monthly",
    ...     "use_returns_or_levels": "returns",
    ... }
    >>> inputs = {
    ...     "history_panel": {
    ...         "observation_cut": "close",
    ...         "dates": ["2024-01-01", "2024-02-01", "2024-03-01"],
    ...         "spreads": {"A": [0.010, 0.0101, 0.0102]},
    ...     },
    ...     "issuer_tags": {"tags": {"A": {}}},
    ...     "generic_factor": {
    ...         "observation_cut": "close",
    ...         "spec": {"name": "G", "series_id": "G"},
    ...         "values": [0.010, 0.0101, 0.0102],
    ...     },
    ...     "as_of": "2024-03-01",
    ...     "as_of_spreads": {"A": 0.0102},
    ...     "idiosyncratic_overrides": {},
    ... }
    >>> model = CreditCalibrator(config).calibrate(inputs)
    >>> levels = decompose_levels(model, {"A": 0.0105}, 0.010, "2024-03-01")
    >>> (levels.date, levels.generic, levels.adder())
    ('2024-03-01', 100.0, {'A': 5.0})
    """

    @staticmethod
    def from_json(json: str) -> LevelsAtDate:
        """Deserialize a snapshot from canonical JSON.

        Parameters
        ----------
        json:
            Canonical ``LevelsAtDate`` JSON object.

        Returns
        -------
        LevelsAtDate
            Parsed typed decomposition snapshot.

        Raises
        ------
        ValueError
            If the payload is malformed or contains non-finite values.

        Examples
        --------
        >>> from finstack_quant.models.factor.credit import LevelsAtDate
        >>> try:
        ...     LevelsAtDate.from_json('{"date":"2024-01-01","generic":0.0,"by_level":[],"adder":{}}')
        ... except ValueError as exc:
        ...     "missing field" in str(exc)
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize this snapshot to compact canonical JSON.

        Returns
        -------
        str
            Canonical compact JSON for this snapshot.

        Raises
        ------
        ValueError
            If a numeric field is non-finite or serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Serialize through JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` for :mod:`pickle`.
        """
        ...

    @property
    def date(self) -> str:
        """
        Observation date as an ISO 8601 string.

        Returns
        -------
        str
            Decomposition date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def generic(self) -> float:
        """
        Generic (market-wide) spread component in basis points.

        Returns
        -------
        float
            Generic level in bp.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def n_levels(self) -> int:
        """
        Number of hierarchy levels in the decomposition.

        Returns
        -------
        int
            Level count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def level_values(self, level_index: int) -> dict[str, float]:
        """
        Return bucket values for one hierarchy level.

        Parameters
        ----------
        level_index : int
            Zero-based level index (0 = broadest).

        Returns
        -------
        dict[str, float]
            Map of bucket label to spread contribution in bp.

        Raises
        ------
        TypeError
            If the index is Boolean or does not implement the integer index protocol.
        OverflowError
            If the index is negative or exceeds the platform index size.
        ValueError
            If ``level_index`` is out of range.
        """
        ...

    def adder(self) -> dict[str, float]:
        """
        Return issuer-specific adder spreads keyed by issuer ID.

        Returns
        -------
        dict[str, float]
            Per-issuer adder in bp.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the per-level bucket values as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``date``, ``level_index``, ``dimension``, ``bucket``,
        ``value``.

        One row per (level, bucket) pair. ``date`` repeats on every row as an
        ISO string so tables concatenate cleanly across dates. Rows are ordered
        by ``level_index``, then by ``bucket``.

        The scalar ``generic`` factor and the per-issuer residuals are not
        levels; read them from the ``generic`` property and :meth:`to_series`
        respectively.

        Returns
        -------
        ArrowTable
            One row per (level, bucket) pair. A snapshot from a hierarchy with
            no levels yields a zero-row table that still carries the columns
            above.

        Raises
        ------
        ValueError
            If the snapshot is invalid or conversion to an Arrow table fails.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the per-level bucket values as a pandas ``DataFrame`` (lazily imports ``pandas``).

        Columns: ``date``, ``level_index``, ``dimension``, ``bucket``,
        ``value``.

        One row per (level, bucket) pair. ``date`` repeats on every row as an
        ISO string so a row survives ``pd.concat`` across dates. Rows are
        ordered by ``level_index``, then by ``bucket`` — the values are a
        sorted map, so repeated exports are identical.

        The scalar ``generic`` factor and the per-issuer residuals are not
        levels; read them from the ``generic`` property and :meth:`to_series`
        respectively.

        Returns
        -------
        pd.DataFrame
            One row per (level, bucket) pair. A snapshot from a hierarchy with
            no levels yields a zero-row frame that still carries the columns
            above.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the snapshot is invalid or conversion to a pandas object fails.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the per-level bucket values as a Polars ``DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row per (level, bucket) pair with columns ``date``,
            ``level_index``, ``dimension``, ``bucket``, ``value``.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the snapshot is invalid or conversion to a Polars DataFrame fails.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the per-level bucket values as a ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row per (level, bucket) pair with columns ``date``,
            ``level_index``, ``dimension``, ``bucket``, ``value``.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the snapshot is invalid or conversion to a PyArrow table fails.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_series(self) -> LabeledSeries:
        """
        Export the per-issuer residual adders as a :class:`~finstack_quant.core.table.LabeledSeries`.

        Returns
        -------
        LabeledSeries
            Named ``"adder"`` with index name ``"issuer_id"``, holding the
            residual after peeling the generic factor and every hierarchy level
            in sorted issuer order.

        Raises
        ------
        ValueError
            If the result cannot be converted into a series object.
        """
        ...

    def __repr__(self) -> str: ...

class PeriodDecomposition(_FactoryOnly):
    """
    Period-over-period change in decomposed credit spread levels.

    Examples
    --------
    >>> from finstack_quant.models.factor.credit import CreditCalibrator, decompose_levels, decompose_period
    >>> config = {
    ...     "hierarchy": {"levels": []},
    ...     "min_bucket_size_per_level": {"per_level": []},
    ...     "covariance_strategy": "diagonal",
    ...     "bucket_weighting": "equal",
    ...     "policy": "globally_off",
    ...     "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
    ...     "vol_model": "sample",
    ...     "beta_shrinkage": "none",
    ...     "panel_frequency": "monthly",
    ...     "use_returns_or_levels": "returns",
    ... }
    >>> inputs = {
    ...     "history_panel": {
    ...         "observation_cut": "close",
    ...         "dates": ["2024-01-01", "2024-02-01", "2024-03-01"],
    ...         "spreads": {"A": [0.010, 0.0101, 0.0102]},
    ...     },
    ...     "issuer_tags": {"tags": {"A": {}}},
    ...     "generic_factor": {
    ...         "observation_cut": "close",
    ...         "spec": {"name": "G", "series_id": "G"},
    ...         "values": [0.010, 0.0101, 0.0102],
    ...     },
    ...     "as_of": "2024-03-01",
    ...     "as_of_spreads": {"A": 0.0102},
    ...     "idiosyncratic_overrides": {},
    ... }
    >>> model = CreditCalibrator(config).calibrate(inputs)
    >>> start = decompose_levels(model, {"A": 0.0105}, 0.010, "2024-03-01")
    >>> end = decompose_levels(model, {"A": 0.01065}, 0.01015, "2024-03-02")
    >>> period = decompose_period(start, end)
    >>> (period.from_date, period.to_date, period.d_generic)
    ('2024-03-01', '2024-03-02', 1.5)
    """

    @staticmethod
    def from_json(json: str) -> PeriodDecomposition:
        """Deserialize a decomposition from canonical JSON.

        Parameters
        ----------
        json:
            Canonical ``PeriodDecomposition`` JSON object.

        Returns
        -------
        PeriodDecomposition
            Parsed typed period decomposition.

        Raises
        ------
        ValueError
            If the payload is malformed or contains non-finite values.

        Examples
        --------
        >>> payload = '{"from":"2024-01-01","to":"2024-01-02","d_generic":0.0,"by_level":[],"d_adder":{},"entered_issuers":[],"exited_issuers":[]}'
        >>> PeriodDecomposition.from_json(payload).from_date
        '2024-01-01'
        """
        ...

    def to_json(self) -> str:
        """Serialize this decomposition to compact canonical JSON.

        Returns
        -------
        str
            Canonical compact JSON for this decomposition.

        Raises
        ------
        ValueError
            If a numeric field is non-finite or serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Serialize through JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` for :mod:`pickle`.
        """
        ...

    @property
    def from_date(self) -> str:
        """
        Start date of the decomposition window (ISO 8601).

        Returns
        -------
        str
            Period start.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def to_date(self) -> str:
        """
        End date of the decomposition window (ISO 8601).

        Returns
        -------
        str
            End date of the decomposition window (ISO 8601).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def d_generic(self) -> float:
        """
        Change in generic spread over the period (bp).

        Returns
        -------
        float
            Generic delta in bp.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def n_levels(self) -> int:
        """
        Number of hierarchy levels.

        Returns
        -------
        int
            Level count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def level_deltas(self, level_index: int) -> dict[str, float]:
        """
        Return bucket deltas for one hierarchy level.

        Parameters
        ----------
        level_index : int
            Zero-based level index.

        Returns
        -------
        dict[str, float]
            Map of bucket label to spread change in bp.

        Raises
        ------
        TypeError
            If the index is Boolean or does not implement the integer index protocol.
        OverflowError
            If the index is negative or exceeds the platform index size.
        ValueError
            If ``level_index`` is out of range.
        """
        ...

    def d_adder(self) -> dict[str, float]:
        """
        Return issuer adder changes keyed by issuer ID.

        Returns
        -------
        dict[str, float]
            Per-issuer adder delta in bp.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the per-level bucket deltas as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``from_date``, ``to_date``, ``level_index``, ``dimension``,
        ``bucket``, ``delta``.

        This is the primary table export and matches :meth:`to_level_table`.
        The per-issuer adder deltas are a separate, differently-keyed table;
        see :meth:`to_adder_table`. The scalar ``d_generic`` is metadata and is
        not repeated per row.

        Returns
        -------
        ArrowTable
            One row per (level, bucket) pair. A decomposition with no
            hierarchy levels yields a zero-row table that still carries the
            columns above.

        Raises
        ------
        ValueError
            If the decomposition is invalid or conversion to an Arrow table fails.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the per-level bucket deltas as a pandas ``DataFrame`` (lazily imports ``pandas``).

        Columns: ``from_date``, ``to_date``, ``level_index``, ``dimension``,
        ``bucket``, ``delta``. Equivalent to ``to_level_table().to_pandas()``.

        Returns
        -------
        pd.DataFrame
            One row per (level, bucket) pair. A decomposition with no
            hierarchy levels yields a zero-row frame that still carries the
            columns above.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the decomposition is invalid or conversion to a pandas object fails.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the per-level bucket deltas as a Polars ``DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row per (level, bucket) pair with columns ``from_date``,
            ``to_date``, ``level_index``, ``dimension``, ``bucket``, ``delta``.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the decomposition is invalid or conversion to a Polars DataFrame fails.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the per-level bucket deltas as a ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row per (level, bucket) pair with columns ``from_date``,
            ``to_date``, ``level_index``, ``dimension``, ``bucket``, ``delta``.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the decomposition is invalid or conversion to a PyArrow table fails.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_level_table(self) -> ArrowTable:
        """
        Export the per-level bucket deltas as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``from_date``, ``to_date``, ``level_index``, ``dimension``,
        ``bucket``, ``delta``. Identical to :meth:`to_arrow`.

        One row per (level, bucket) pair — the long format the level deltas
        naturally take, since each level has its own bucket set. The two dates
        repeat on every row as ISO strings so rows concatenate cleanly across
        periods. Rows are ordered by ``level_index``, then by ``bucket``.

        A decomposition with no hierarchy levels yields a zero-row table that
        still carries the columns above.

        Returns
        -------
        ArrowTable
            Long-format table of bucket deltas, one row per (level, bucket).

        Raises
        ------
        ValueError
            If the decomposition is invalid or conversion to an Arrow table fails.
        """
        ...

    def to_adder_table(self) -> ArrowTable:
        """
        Export the per-issuer adder deltas as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``from_date``, ``to_date``, ``issuer_id``, ``d_adder``.

        One row per issuer. The two dates repeat on every row as ISO strings so
        rows concatenate cleanly across periods. Rows are ordered by
        ``issuer_id`` — the adders are a sorted map, so this is the sorted key
        order and repeated exports are identical.

        A decomposition sharing no issuers between snapshots yields a zero-row
        table that still carries the columns above.

        Returns
        -------
        ArrowTable
            One row per issuer present in both snapshots.

        Raises
        ------
        ValueError
            If the decomposition is invalid or conversion to an Arrow table fails.
        """
        ...

    def __repr__(self) -> str: ...

class FactorCovarianceForecast:
    """
    Factor covariance and idiosyncratic vol forecasts from a credit factor model.

    Each forecast takes a finite nonnegative year fraction. Use 1.0 for
    annual covariance and 10 / 252 for ten business days on a 252-day basis.
    Both Sample and EWMA use a flat variance rate. The portfolio and the
    issuer volatility forecast scale the same stored annual issuer variance.

    Examples
    --------
    >>> from finstack_quant.models.factor.credit import CreditCalibrator, FactorCovarianceForecast
    >>> config = {
    ...     "hierarchy": {"levels": []},
    ...     "min_bucket_size_per_level": {"per_level": []},
    ...     "covariance_strategy": "diagonal",
    ...     "bucket_weighting": "equal",
    ...     "policy": "globally_off",
    ...     "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
    ...     "vol_model": "sample",
    ...     "beta_shrinkage": "none",
    ...     "panel_frequency": "monthly",
    ...     "use_returns_or_levels": "returns",
    ... }
    >>> inputs = {
    ...     "history_panel": {
    ...         "observation_cut": "close",
    ...         "dates": ["2024-01-01", "2024-02-01", "2024-03-01"],
    ...         "spreads": {"A": [0.010, 0.0101, 0.0102]},
    ...     },
    ...     "issuer_tags": {"tags": {"A": {}}},
    ...     "generic_factor": {
    ...         "observation_cut": "close",
    ...         "spec": {"name": "G", "series_id": "G"},
    ...         "values": [0.010, 0.0101, 0.0102],
    ...     },
    ...     "as_of": "2024-03-01",
    ...     "as_of_spreads": {"A": 0.0102},
    ...     "idiosyncratic_overrides": {},
    ... }
    >>> model = CreditCalibrator(config).calibrate(inputs)
    >>> forecast = FactorCovarianceForecast(model)
    >>> forecast.covariance_at(1.0).factor_ids
    ['credit::generic']
    """

    def __init__(self, model: CreditFactorModel) -> None:
        """
        Bind a covariance forecast engine to a calibrated model.

        Parameters
        ----------
        model : CreditFactorModel
            Calibrated hierarchy artifact used as the risk factor basis.

        Notes
        -----
        Construction does not raise; the model is copied.
        """
        ...

    def covariance_at(self, years: float) -> FactorCovarianceMatrix:
        """
        Return a typed factor covariance matrix at a forecast horizon.

        Parameters
        ----------
        years : float
            Finite nonnegative year fraction applied to annual variance.

        Returns
        -------
        FactorCovarianceMatrix
            Calibrated covariance scaled to the horizon, preserving the selected
            shrinkage or ridge estimator.

        Raises
        ------
        ValueError
            If the horizon or model data is invalid or scaled covariance is nonfinite.
        TypeError
            If ``years`` is Boolean or nonnumeric.
        """
        ...

    def idiosyncratic_vol(self, issuer_id: str, years: float) -> float:
        """
        Return idiosyncratic volatility for an issuer at a horizon.

        Parameters
        ----------
        issuer_id : str
            Issuer identifier present in the model artifact.
        years : float
            Finite nonnegative year fraction applied to annual variance.

        Returns
        -------
        float
            Idiosyncratic standard deviation in basis points of spread, scaled
            to the horizon.

        Raises
        ------
        ValueError
            If the issuer is unknown or the horizon or residual variance is invalid.
        TypeError
            If ``years`` is Boolean or nonnumeric.
        """
        ...

    def factor_model_at(
        self,
        years: float,
        risk_measure: RiskMeasure | str | Mapping[str, Any],
    ) -> FactorModelConfig:
        """
        Return a typed portfolio-ready factor model at a horizon.

        Parameters
        ----------
        years : float
            Finite nonnegative year fraction applied to annual variance.
        risk_measure : RiskMeasure | str | Mapping[str, Any]
            ``"variance"``, ``"volatility"``, or a dict such as
            ``{"var": {"confidence": 0.99}}`` /
            ``{"expected_shortfall": {"confidence": 0.975}}``. A string is one of
            the two labels; it is not read as JSON text.

        Returns
        -------
        FactorModelConfig
            Configuration with scaled covariance and the requested measure.
            Annual issuer volatilities are retained. Portfolio risk uses
            ``horizon_years`` to scale their variances once.

        Raises
        ------
        ValueError
            If the horizon, measure, calibration or resulting configuration is
            invalid, including missing or inconsistent issuer variance.
        TypeError
            If ``years`` is Boolean or nonnumeric, or ``risk_measure`` is omitted.

        Examples
        --------
        >>> from finstack_quant.models.factor.credit import CreditCalibrator, FactorCovarianceForecast
        >>> config = {
        ...     "hierarchy": {"levels": []},
        ...     "min_bucket_size_per_level": {"per_level": []},
        ...     "covariance_strategy": "diagonal",
        ...     "bucket_weighting": "equal",
        ...     "policy": "globally_off",
        ...     "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
        ...     "vol_model": "sample",
        ...     "beta_shrinkage": "none",
        ...     "panel_frequency": "monthly",
        ...     "use_returns_or_levels": "returns",
        ... }
        >>> inputs = {
        ...     "history_panel": {
        ...         "observation_cut": "close",
        ...         "dates": ["2024-01-01", "2024-02-01", "2024-03-01"],
        ...         "spreads": {"A": [0.010, 0.0101, 0.0102]},
        ...     },
        ...     "issuer_tags": {"tags": {"A": {}}},
        ...     "generic_factor": {
        ...         "observation_cut": "close",
        ...         "spec": {"name": "G", "series_id": "G"},
        ...         "values": [0.010, 0.0101, 0.0102],
        ...     },
        ...     "as_of": "2024-03-01",
        ...     "as_of_spreads": {"A": 0.0102},
        ...     "idiosyncratic_overrides": {},
        ... }
        >>> model = CreditCalibrator(config).calibrate(inputs)
        >>> FactorCovarianceForecast(model).factor_model_at(1.0, {"var": {"confidence": 0.99}}).risk_measure
        RiskMeasure.var(confidence=0.99)
        """
        ...

    def __repr__(self) -> str: ...

def decompose_levels(
    model: CreditFactorModel,
    observed_spreads: Mapping[str, float] | pd.Series | pd.DataFrame | pl.DataFrame | Any,
    observed_generic: float,
    as_of: datetime.date | str,
    proxies: Mapping[str, IssuerProxy] | None = None,
) -> LevelsAtDate:
    """
    Decompose observed issuer spreads into hierarchy levels and adders.

    Parameters
    ----------
    model : CreditFactorModel
        Calibrated hierarchy artifact.
    observed_spreads : Mapping[str, float] | pd.Series | pd.DataFrame | pl.DataFrame | Any
        Issuer ID to observed **decimal** spread (``0.01`` = 100 bp) — a dict,
        a ``pandas.Series`` indexed by issuer, or a two-column DataFrame /
        Arrow table.
    observed_generic : float
        Generic (PC) factor value at ``as_of``, decimal.
    as_of : datetime.date | str
        Observation date, either a date-like object or an ISO 8601 string.
    proxies : Mapping[str, IssuerProxy] | None
        Explicit issuer-ID map for new names. Each entry needs hierarchy
        ``tags``, finite ``betas`` (a ``pc`` value and a ``levels`` list in
        hierarchy order) on declared factor axes, and a nonblank ``source``.
        DTS weighting requires a positive ``spread_duration`` in years.
        Calibrated rows take precedence. Omit for calibrated names and
        proxies already in the matching configuration. Conflicting
        authorizations fail.

    Returns
    -------
    LevelsAtDate
        Decomposed levels at ``as_of`` (basis points).

    Raises
    ------
    TypeError
        If ``observed_generic`` is Boolean or nonnumeric.
    KeyError
        If an issuer has no model row and no proxy.
    ValueError
        If a spread is not a finite decimal in ``(-0.5, 2.0)``, an issuer is
        missing a required hierarchy tag, a proxy is invalid, or a DTS weight cannot be formed.
    RuntimeError
        If the model artifact is internally inconsistent.

    Examples
    --------
    >>> from finstack_quant.models.factor.credit import CreditCalibrator, decompose_levels
    >>> config = {
    ...     "hierarchy": {"levels": []},
    ...     "min_bucket_size_per_level": {"per_level": []},
    ...     "covariance_strategy": "diagonal",
    ...     "bucket_weighting": "equal",
    ...     "policy": "globally_off",
    ...     "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
    ...     "vol_model": "sample",
    ...     "beta_shrinkage": "none",
    ...     "panel_frequency": "monthly",
    ...     "use_returns_or_levels": "returns",
    ... }
    >>> inputs = {
    ...     "history_panel": {
    ...         "observation_cut": "close",
    ...         "dates": ["2024-01-01", "2024-02-01", "2024-03-01"],
    ...         "spreads": {"A": [0.010, 0.0101, 0.0102]},
    ...     },
    ...     "issuer_tags": {"tags": {"A": {}}},
    ...     "generic_factor": {
    ...         "observation_cut": "close",
    ...         "spec": {"name": "G", "series_id": "G"},
    ...         "values": [0.010, 0.0101, 0.0102],
    ...     },
    ...     "as_of": "2024-03-01",
    ...     "as_of_spreads": {"A": 0.0102},
    ...     "idiosyncratic_overrides": {},
    ... }
    >>> model = CreditCalibrator(config).calibrate(inputs)
    >>> decompose_levels(model, {"A": 0.0125}, 0.0120, "2025-06-30").generic
    120.0
    """
    ...

def decompose_period(
    from_levels: LevelsAtDate,
    to_levels: LevelsAtDate,
) -> PeriodDecomposition:
    """
    Compute period-over-period deltas between two level decompositions.

    Parameters
    ----------
    from_levels : LevelsAtDate
        Start-of-period decomposition.
    to_levels : LevelsAtDate
        End-of-period decomposition.

    Returns
    -------
    PeriodDecomposition
        Deltas in bp for common issuers and buckets. The JSON output lists
        entered and exited issuers and buckets and changes in membership.

    Raises
    ------
    ValueError
        If the two decompositions are incompatible (e.g. different models).

    Examples
    --------
    >>> from finstack_quant.models.factor.credit import CreditCalibrator, decompose_levels, decompose_period
    >>> config = {
    ...     "hierarchy": {"levels": []},
    ...     "min_bucket_size_per_level": {"per_level": []},
    ...     "covariance_strategy": "diagonal",
    ...     "bucket_weighting": "equal",
    ...     "policy": "globally_off",
    ...     "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
    ...     "vol_model": "sample",
    ...     "beta_shrinkage": "none",
    ...     "panel_frequency": "monthly",
    ...     "use_returns_or_levels": "returns",
    ... }
    >>> inputs = {
    ...     "history_panel": {
    ...         "observation_cut": "close",
    ...         "dates": ["2024-01-01", "2024-02-01", "2024-03-01"],
    ...         "spreads": {"A": [0.010, 0.0101, 0.0102]},
    ...     },
    ...     "issuer_tags": {"tags": {"A": {}}},
    ...     "generic_factor": {
    ...         "observation_cut": "close",
    ...         "spec": {"name": "G", "series_id": "G"},
    ...         "values": [0.010, 0.0101, 0.0102],
    ...     },
    ...     "as_of": "2024-03-01",
    ...     "as_of_spreads": {"A": 0.0102},
    ...     "idiosyncratic_overrides": {},
    ... }
    >>> model = CreditCalibrator(config).calibrate(inputs)
    >>> start = decompose_levels(model, {"A": 0.0105}, 0.010, "2024-03-01")
    >>> end = decompose_levels(model, {"A": 0.01065}, 0.01015, "2024-03-02")
    >>> decompose_period(start, end).d_generic
    1.5
    """
    ...

__all__ = [
    "CreditFactorModel",
    "CreditCalibrator",
    "LevelsAtDate",
    "PeriodDecomposition",
    "FactorCovarianceForecast",
    "decompose_levels",
    "decompose_period",
]
