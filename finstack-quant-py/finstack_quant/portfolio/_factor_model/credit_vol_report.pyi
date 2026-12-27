"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/factor_model/credit_vol_report.rs``."""

from __future__ import annotations

from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.models.factor.credit import CreditFactorModel
from finstack_quant.models.factor.risk import RiskDecomposition

class LevelVolContribution(_FactoryOnly):
    """
    Aggregated risk contribution for a single hierarchy level.

    Examples
    --------
    >>> from finstack_quant.portfolio import LevelVolContribution
    >>> try:
    ...     LevelVolContribution()
    ... except TypeError as exc:
    ...     print(exc)
    cannot create 'finstack_quant.portfolio.LevelVolContribution' instances
    """

    @property
    def level_name(self) -> str:
        """
        Name of the hierarchy level that received this volatility contribution.

        Returns
        -------
        str
            The level's dimension key (``"rating"``, ``"region"``,
            ``"sector"`` or a custom dimension's own key), matching
            ``CreditFactorModel.level_names()`` and the issuer-tag keys.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total(self) -> float:
        """
        Total contribution for this level.

        Returns
        -------
        float
            Total contribution for this level.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def by_bucket(self) -> dict[str, float]:
        """
        Contribution by hierarchy bucket.

        Returns
        -------
        dict[str, float]
            Contribution by hierarchy bucket.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

    def to_json(self) -> str:
        """Serialize the hierarchy level contribution to its Rust wire representation.

        Returns
        -------
        str
            Compact JSON that ``LevelVolContribution.from_json`` accepts.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> LevelVolContribution:
        """Restore the hierarchy level contribution from its Rust wire representation.

        Parameters
        ----------
        json : str
            JSON object with the fields and units written by ``to_json``.

        Returns
        -------
        LevelVolContribution
            Reconstructed value with the stored fields.

        Raises
        ------
        ValueError
            If the JSON cannot be decoded as this wire type.

        Examples
        --------
        >>> from finstack_quant.portfolio import LevelVolContribution
        >>> LevelVolContribution.from_json('{"level_name":"region","total":1.0,"by_bucket":{"US":1.0}}').total
        1.0
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and canonical JSON for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``from_json`` and a one-element tuple with its payload.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

class PositionVolContribution(_FactoryOnly):
    """
    Per-position vol breakdown under :class:`CreditVolReport`.

    Examples
    --------
    >>> from finstack_quant.portfolio import PositionVolContribution
    >>> try:
    ...     PositionVolContribution()
    ... except TypeError as exc:
    ...     print(exc)
    cannot create 'finstack_quant.portfolio.PositionVolContribution' instances
    """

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
    def factor_total(self) -> float:
        """
        Factor-driven volatility contribution.

        Returns
        -------
        float
            Factor-driven volatility contribution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def idiosyncratic(self) -> float:
        """
        Idiosyncratic volatility contribution.

        Returns
        -------
        float
            Idiosyncratic volatility contribution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total(self) -> float:
        """
        Total position volatility contribution.

        Returns
        -------
        float
            Total position volatility contribution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

    def to_json(self) -> str:
        """Serialize the position credit risk contribution to its Rust wire representation.

        Returns
        -------
        str
            Compact JSON that ``PositionVolContribution.from_json`` accepts.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PositionVolContribution:
        """Restore the position credit risk contribution from its Rust wire representation.

        Parameters
        ----------
        json : str
            JSON object with the fields and units written by ``to_json``.

        Returns
        -------
        PositionVolContribution
            Reconstructed value with the stored fields.

        Raises
        ------
        ValueError
            If the JSON cannot be decoded as this wire type.

        Examples
        --------
        >>> from finstack_quant.portfolio import PositionVolContribution
        >>> position = PositionVolContribution.from_json(
        ...     '{"position_id":"p","factor_total":0.8,"idiosyncratic":0.2,"total":1.0}'
        ... )
        >>> position.position_id
        'p'
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and canonical JSON for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``from_json`` and a one-element tuple with its payload.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

class CreditVolReport(_FactoryOnly):
    """
    Aggregated vol report grouped by hierarchy level.

    Examples
    --------
    >>> from finstack_quant.portfolio import CreditVolReport
    >>> try:
    ...     CreditVolReport()
    ... except TypeError as exc:
    ...     print(exc)
    cannot create 'finstack_quant.portfolio.CreditVolReport' instances
    """

    @staticmethod
    def from_json(json: str) -> CreditVolReport:
        """
        Deserialize from the canonical ``CreditVolReport`` JSON.

        Parameters
        ----------
        json : str
            JSON emitted by :meth:`to_json`, or the object the WASM
            ``buildCreditVolReport`` returns, serialized: ``total``,
            ``measure``, ``generic``, ``by_level``, ``idiosyncratic_total``
            and ``by_position``.

        Returns
        -------
        CreditVolReport
            The reconstructed report.

        Raises
        ------
        ValueError
            If ``json`` is malformed or does not match the report schema.

        Examples
        --------
        >>> from finstack_quant.portfolio import CreditVolReport
        >>> report = CreditVolReport.from_json(
        ...     '{"total":1.0,"measure":"variance","generic":0.25,"by_level":[],'
        ...     '"idiosyncratic_total":0.75,"by_position":null}'
        ... )
        >>> (report.total, report.generic, report.by_position)
        (1.0, 0.25, None)
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to canonical ``CreditVolReport`` JSON.

        Returns
        -------
        str
            Compact JSON with ``total``, ``measure``, ``generic``,
            ``by_level``, ``idiosyncratic_total`` and ``by_position``;
            the same shape the WASM ``buildCreditVolReport`` returns.

        Raises
        ------
        ValueError
            If the report cannot be serialized.
        """
        ...

    @property
    def total(self) -> float:
        """
        Total portfolio volatility under the report measure.

        Returns
        -------
        float
            Total portfolio volatility under the report measure.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def measure(self) -> str | dict[str, Any]:
        """
        Risk measure of the source decomposition, as its canonical Python value.

        Returns
        -------
        str | dict[str, Any]
            ``"variance"``, ``"volatility"``, ``{"var": {"confidence": c}}`` or
            ``{"expected_shortfall": {"confidence": c}}`` — the same shape as
            ``RiskDecomposition.measure``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def generic(self) -> float:
        """
        Generic factor contribution.

        Returns
        -------
        float
            Generic factor contribution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def idiosyncratic_total(self) -> float:
        """
        Aggregate idiosyncratic contribution.

        Returns
        -------
        float
            Aggregate idiosyncratic contribution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def by_level(self) -> list[LevelVolContribution]:
        """
        Volatility contribution by hierarchy level.
        Returns
        -------
        list[LevelVolContribution]

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def by_position(self) -> list[PositionVolContribution] | None:
        """
        Optional per-position volatility contributions.
        Returns
        -------
        list[PositionVolContribution] or None

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Primary table: the per-hierarchy-level rollup as an
        :class:`~finstack_quant.core.table.ArrowTable`.

        Returns the same table as :meth:`to_level_table`; the optional
        per-position breakdown stays on :meth:`to_position_table`.

        Returns
        -------
        ArrowTable
            One row per hierarchy level.

        Raises
        ------
        ValueError
            If the table cannot be constructed.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the per-hierarchy-level rollup as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row per hierarchy level.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the per-hierarchy-level rollup as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per hierarchy level.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the per-hierarchy-level rollup as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per hierarchy level.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_level_table(self) -> ArrowTable:
        """
        Export the per-hierarchy-level rollup as an
        :class:`~finstack_quant.core.table.ArrowTable`.

        One row per entry of :attr:`by_level`. The per-bucket drill-down stays
        on ``LevelVolContribution.by_bucket``, which is already a plain dict.

        Columns: ``level_name``, ``total`` (level contribution in the units of
        :attr:`measure`).

        Returns
        -------
        ArrowTable
            One row per hierarchy level.

        Raises
        ------
        ValueError
            If the table cannot be constructed.
        """
        ...

    def to_position_table(self) -> ArrowTable:
        """
        Export the optional per-position breakdown as an
        :class:`~finstack_quant.core.table.ArrowTable`.

        One row per entry of :attr:`by_position`. When the report was built
        without ``by_position=True`` the result is a zero-row table that still
        carries the full column schema.

        Columns: ``position_id``, ``factor_total`` (systematic),
        ``idiosyncratic`` (issuer-specific), ``total`` (their sum) — all in
        the units of :attr:`measure`.

        Returns
        -------
        ArrowTable
            One row per position, or zero rows when :attr:`by_position` is
            ``None``.

        Raises
        ------
        ValueError
            If the table cannot be constructed.
        """
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

def build_credit_vol_report(
    decomposition: RiskDecomposition,
    model: CreditFactorModel,
    by_position: bool,
) -> CreditVolReport:
    """
    Build a credit volatility report from decomposition outputs.

    Aggregates a Rust ``RiskDecomposition`` against the supplied credit factor
    model hierarchy into generic, level, idiosyncratic, and optional
    per-position volatility contributions.

    Parameters
    ----------
    decomposition : RiskDecomposition
        Factor risk decomposition to summarize.
    model : CreditFactorModel
        Credit factor model whose hierarchy and factor taxonomy label
        the report levels and buckets.
    by_position : bool
        Include per-position contribution rows when ``True``; required, as in
        Rust and WASM.

    Returns
    -------
    CreditVolReport
        CreditVolReport with total, generic, level, idiosyncratic, and optional
        position-level volatility contribution fields.

    Raises
    ------
    TypeError
        If ``decomposition`` or ``model`` is not the expected wrapper type.
    PortfolioError
        A ``ValueError`` subclass raised when a factor contribution is neither
        the generic credit factor nor a bucket of one of ``model``'s hierarchy
        levels, when duplicate or unreported factors appear, or when
        ``by_position=True`` and aggregate ``residual_risk`` cannot be attributed
        consistently to ``position_residual_contributions`` (negative residual
        variance, missing or zero-sum position residual variance with non-zero
        ``residual_risk``, cancelling rows, or non-finite residual totals).

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import RiskDecomposition
    >>> from finstack_quant.portfolio import build_credit_vol_report
    >>> risk = RiskDecomposition.from_json(
    ...     '{"total_risk":1.0,"measure":"variance","factor_contributions":[],"residual_risk":1.0,"position_factor_contributions":[],"position_residual_contributions":[]}'
    ... )
    >>> try:
    ...     build_credit_vol_report(risk, object(), False)
    ... except TypeError as exc:
    ...     print("CreditFactorModel" in str(exc))
    True
    """
    ...
