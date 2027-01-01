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
        Name of the hierarchy level that received this risk contribution.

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
            If the JSON is malformed, the level or a dotted bucket path has an
            invalid segment, or bucket contributions disagree with the level
            total. Segments must be nonblank, contain neither ``.`` nor
            ``::``, and cannot start or end with a colon.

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
    Per-position risk contributions under :class:`CreditVolReport`.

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
        Signed factor contribution in the report measure.

        Returns
        -------
        float
            Signed factor contribution in the report measure.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def idiosyncratic(self) -> float:
        """
        Signed idiosyncratic contribution in the report measure.

        Returns
        -------
        float
            Signed idiosyncratic contribution in the report measure.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total(self) -> float:
        """
        Total signed position contribution in the report measure.

        Returns
        -------
        float
            Total signed position contribution in the report measure.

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
            If the JSON is malformed, the position ID is blank, or the factor
            and idiosyncratic contributions do not reconcile to the total.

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
    Credit risk contributions grouped by hierarchy level.

    Variance uses squared reporting currency. Volatility, value at risk
    and expected shortfall use reporting currency at the stated horizon.
    VaR and expected shortfall follow the signed P&L convention.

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
            ``buildCreditVolReport`` returns, serialized with ``reporting_currency``,
            ``horizon_years``, ``total``,
            ``measure``, ``generic``, ``by_level``, ``idiosyncratic_total``
            and ``by_position``.

        Returns
        -------
        CreditVolReport
            The reconstructed report.

        Raises
        ------
        ValueError
            If the JSON is malformed, identifiers repeat, bucket paths are
            invalid, or contributions disagree with the totals. Generic,
            hierarchy-level and idiosyncratic contributions must reconcile
            to the portfolio total even when position detail is omitted.
            When present, position rows must also reconcile separately to
            the systematic and idiosyncratic totals. Portfolio and source
            totals must be nonnegative for variance and volatility, and
            nonpositive for VaR and expected shortfall. Zero horizon requires
            zero risk. A source with zero risk cannot have nonzero allocations.

        Examples
        --------
        >>> from finstack_quant.portfolio import CreditVolReport
        >>> report = CreditVolReport.from_json(
        ...     '{"reporting_currency":"USD","horizon_years":1.0,"total":1.0,"measure":"variance","generic":0.25,"by_level":[],'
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
            Compact JSON with ``reporting_currency``, ``horizon_years``, ``total``, ``measure``, ``generic``,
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
        Total portfolio risk in the selected measure.

        Returns
        -------
        float
            Total portfolio risk in the selected measure.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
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
    def reporting_currency(self) -> str:
        """Return the common currency of the source exposures.

        Returns
        -------
        str
            ISO currency code governing contributions, squared for variance reports.

        Notes
        -----
        Reading this stored field does not raise.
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
        Signed risk contributions by hierarchy level.
        Returns
        -------
        list[LevelVolContribution]
            Level totals and bucket allocations in the report measure.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def by_position(self) -> list[PositionVolContribution] | None:
        """
        Optional per-position contributions in the reported risk measure.
        Returns
        -------
        list[PositionVolContribution] or None
            Position allocations, or ``None`` when the breakdown was omitted.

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
    Build a credit risk report from decomposition outputs.

    Aggregates a Rust ``RiskDecomposition`` against the supplied credit factor
    model hierarchy into generic, level, idiosyncratic, and optional
    per-position contributions in the reported risk measure.

    Parameters
    ----------
    decomposition : RiskDecomposition
        Risk in CDS spread coordinates (``credit_bp``) with signed position allocations
        that reconcile to the reported source totals at one horizon.
    model : CreditFactorModel
        Credit factor model whose hierarchy and factor taxonomy label
        the report levels and buckets.
    by_position : bool
        Include per-position contribution rows when ``True``; required, as in
        Rust and WASM.

    Returns
    -------
    CreditVolReport
        Total, generic, hierarchy-level, idiosyncratic and optional position
        contributions in the source measure. Variance uses squared reporting
        currency. Volatility, VaR and expected shortfall use reporting currency.

    Raises
    ------
    TypeError
        If ``decomposition`` or ``model`` is not the expected wrapper type.
    PortfolioError
        A ``ValueError`` subclass raised when a factor contribution is neither
        the generic credit factor nor a bucket of one of ``model``'s hierarchy
        levels, the spread coordinates or factor order disagree, or a
        calibrated model lacks the issuer for a residual source. Negative
        hedge allocations are valid when each source reconciles to its
        nonnegative net variance.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import RiskDecomposition
    >>> from finstack_quant.portfolio import build_credit_vol_report
    >>> risk = RiskDecomposition.from_json(
    ...     '{"total_risk":1.0,"measure":"variance","factor_contributions":[],"residual_risk":1.0,"position_factor_contributions":[],"position_residual_contributions":[{"position_id":"P1","residual_variance":1.0,"risk_contribution":1.0,"source":{"kind":"other"}}],"basis":{"reporting_currency":"USD","horizon_years":1.0,"sensitivity_units":[],"covariance_units":[]},"position_ids":["P1"],"systematic_variance":0.0,"residual_variance":1.0,"residual_sources":[{"source":{"kind":"other"},"variance":1.0}]}'
    ... )
    >>> try:
    ...     build_credit_vol_report(risk, object(), False)
    ... except TypeError as exc:
    ...     print("CreditFactorModel" in str(exc))
    True
    """
    ...
