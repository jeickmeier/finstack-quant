"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/factor/sensitivity.rs``."""

from __future__ import annotations

from typing import Any

import pandas as pd
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire._common import FactorCoordinate
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import SensitivityMatrixPlots

class SensitivityMatrix(_FactoryOnly):
    """
    Positions-by-factors sensitivity matrix.

    Each element ``(i, j)`` is the first-order sensitivity of position *i* to
    factor *j*, denominated in the factor's bump units (e.g. PV change per 1 bp
    for a rates factor).

    Construct via :func:`finstack_quant.portfolio.compute_factor_sensitivities`
    or :meth:`from_json`.

    JSON interchange matches WASM: ``base_currency``, ordered ``position_ids``
    and ``factor_ids``, and nested ``data[position][factor]`` rows. Row and
    column counts must match the axes. Each axis needs unique, nonblank IDs.
    Every entry must be finite. Portfolio results also preserve ordered
    ``sensitivity_units``, checked against the basis before risk aggregation.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, compute_factor_sensitivities
    >>> book = Portfolio.builder("book", "USD", "2025-01-15").build()
    >>> matrix = compute_factor_sensitivities(book, [], MarketContext(), "2025-01-15")
    >>> (matrix.n_positions, matrix.n_factors)
    (0, 0)
    """

    @property
    def plot(self) -> SensitivityMatrixPlots:
        """
        Charts of this matrix.

        ``matrix.plot()`` maps position sensitivities to each factor.
        See :class:`~finstack_quant.reporting.accessors.SensitivityMatrixPlots`.

        Returns
        -------
        SensitivityMatrixPlots
            Chart helper bound to this matrix.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def base_currency(self) -> str:
        """
        ISO reporting currency of monetary entries.

        Returns
        -------
        str
            Three-letter currency code used for the calculation.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @staticmethod
    def from_json(json: str) -> SensitivityMatrix:
        """
        Parse the canonical sensitivity-matrix wire JSON.

        The wire object requires ``base_currency``, ``position_ids``, ``factor_ids``
        and ``data`` with one row per position (``data[position][factor]``).
        Optional ``sensitivity_units`` declares the coordinate of every factor
        in column order. This is the JSON :meth:`to_json` emits, the WASM
        ``computeFactorSensitivities`` returns and ``models.factor.risk.decomposeFactors``
        accepts.

        Parameters
        ----------
        json : str
            Canonical object with required ``base_currency`` (ISO reporting
            currency), ordered ``position_ids``/``factor_ids``, and nested
            ``data[position][factor]`` rows. Empty factor axes require one
            empty row per position. Portfolio matrices carry ``sensitivity_units``
            in factor order. For external rows the risk basis may supply the
            units instead. Unknown fields are rejected.

        Returns
        -------
        SensitivityMatrix
            Reconstructed matrix with its reporting currency.

        Raises
        ------
        ValueError
            If JSON is malformed, the currency is unknown or missing, row or
            column counts disagree with the axes, an ID is blank or repeated,
            supplied units are invalid or have the wrong length, an entry is non-finite, or
            an unknown field (including obsolete ``n_factors``) is supplied.

        Examples
        --------
        >>> from finstack_quant.models.factor import SensitivityMatrix
        >>> wire = '{"base_currency":"USD","position_ids":["A"],"factor_ids":["F1","F2"],"data":[[1.0,2.0]]}'
        >>> SensitivityMatrix.from_json(wire).delta(0, 1)
        2.0
        >>> try:
        ...     SensitivityMatrix.from_json(wire.replace("[[1.0,2.0]]", "[[1.0]]"))
        ... except ValueError as exc:
        ...     print("row 0 has 1 element(s)" in str(exc))
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical sensitivity-matrix wire JSON.

        Returns
        -------
        str
            Canonical monetary matrix JSON with nested rows, accepted by
            :meth:`from_json` and WASM ``models.factor.risk.decomposeFactors``; also backs
            ``pickle``. The derived ``n_factors`` count is omitted.

        Notes
        -----
        This method does not raise for a well-formed value.
        """
        ...

    @property
    def position_ids(self) -> list[str]:
        """
        Ordered position identifiers (row axis).

        Returns
        -------
        list[str]
            Ordered position identifiers (row axis).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def factor_ids(self) -> list[str]:
        """
        Ordered factor identifiers (column axis).

        Returns
        -------
        list[str]
            Ordered factor identifiers (column axis).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def sensitivity_units(self) -> list[FactorCoordinate] | None:
        """Return the original shock coordinates in factor order.

        Returns
        -------
        list[FactorCoordinate] or None
            The units used by the sensitivity engine, including ``hazard_bp`` for
            native hazard shifts and ``credit_bp`` for CDS spread shifts. External
            rows without this field return ``None`` and require units in the risk basis.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def n_positions(self) -> int:
        """
        Number of positions (rows).

        Returns
        -------
        int
            Number of positions (rows).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def n_factors(self) -> int:
        """
        Number of factors (columns).

        Returns
        -------
        int
            Number of factors (columns).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def delta(self, position_idx: int | str, factor_idx: int | str) -> float:
        """Read the sensitivity of a position to a factor.

        Parameters
        ----------
        position_idx : int | str
            Zero-based row index or exact position identifier from ``position_ids``.
        factor_idx : int | str
            Zero-based column index or exact factor identifier from ``factor_ids``.

        Returns
        -------
        float
            Sensitivity in reporting currency per unit of the factor's bump.

        Raises
        ------
        KeyError
            If a supplied position or factor identifier is unknown.
        ValueError
            If an unsigned integer index is outside the matrix bounds.
        OverflowError
            If an integer index is negative or too large for a platform index.
        TypeError
            If a coordinate is Boolean or is neither an integer nor a string.
        """
        ...

    def position_deltas(self, position_idx: int) -> list[float]:
        """
        Sensitivity row for a single position across all factors.

        Parameters
        ----------
        position_idx : int
            Zero-based row index into ``position_ids`` for the requested position.

        Returns
        -------
        list[float]
            List of delta values, one per factor.

        Raises
        ------
        ValueError
            If ``position_idx`` is outside the matrix bounds.
        TypeError
            If the index is Boolean or lacks the integer index protocol.
        OverflowError
            If the index is negative or exceeds the platform index range.
        """
        ...

    def factor_deltas(self, factor_idx: int) -> list[float]:
        """
        Sensitivity column for a single factor across all positions.

        Parameters
        ----------
        factor_idx : int
            Zero-based column index into ``factor_ids``.

        Returns
        -------
        list[float]
            List of delta values, one per position.

        Raises
        ------
        ValueError
            If ``factor_idx`` is outside the matrix bounds.
        TypeError
            If the index is Boolean or lacks the integer index protocol.
        OverflowError
            If the index is negative or exceeds the platform index range.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export as an :class:`~finstack_quant.core.table.ArrowTable` with ``position_id``
        and factor sensitivity columns.

        Returns
        -------
        ArrowTable
            One row per position; columns ``position_id`` plus factor IDs.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export as a pandas ``DataFrame`` indexed by ``position_id`` with factors as columns.

        Returns
        -------
        pd.DataFrame
            DataFrame indexed by ``position_id`` with factor IDs as column names.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export as a Polars ``DataFrame`` with ``position_id`` and factor columns.

        Returns
        -------
        pl.DataFrame
            DataFrame with ``position_id`` and factor ID columns.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export as a ``pyarrow.Table`` with ``position_id`` and factor columns.

        Returns
        -------
        pyarrow.Table
            Table with ``position_id`` and factor ID columns.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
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

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
