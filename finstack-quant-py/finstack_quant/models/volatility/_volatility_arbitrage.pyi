"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/volatility_arbitrage.rs``."""

from __future__ import annotations

from typing import Any, Literal, TypedDict
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.market_data import VolSurface
from finstack_quant.core.table import ArrowTable
from finstack_quant._wire.models import ArbitrageCheckConfig, CheckCoverage

_ArbitrageTypeName = Literal[
    "butterfly",
    "calendar_spread",
    "local_vol_density",
    "vertical_spread",
    "volatility_bounds",
    "premium_bounds",
]

class _ViolationLocation(TypedDict):
    strike: float
    expiry: float
    adjacent_expiry: float | None

class _ArbitrageViolation(TypedDict):
    """Serde form of the Rust ``ArbitrageViolation``."""

    violation_type: _ArbitrageTypeName
    location: _ViolationLocation
    magnitude: float
    description: str

class ArbitrageReport(_FactoryOnly):
    """
    Aggregated model-free arbitrage report for a volatility grid.

    Returned by :func:`check_surface`. Picklable and JSON round-trippable;
    ``to_pandas()`` / ``to_arrow()`` gives one row per violation.

    Examples
    --------
    >>> from finstack_quant.core.market_data import VolSurface
    >>> from finstack_quant.models.volatility import check_surface
    >>> surface = VolSurface(
    ...     "SPX",
    ...     [1.0, 2.0],
    ...     [90.0, 100.0, 110.0],
    ...     [[0.2] * 3] * 2,
    ...     secondary_axis="strike",
    ...     quote_type="black_lognormal",
    ...     interpolation_mode="vol",
    ... )
    >>> report = check_surface(
    ...     surface,
    ...     {
    ...         "forward_prices": [100.0, 100.0],
    ...         "total_variance_abs_tol": 1e-10,
    ...         "check_butterfly": True,
    ...         "check_local_vol_density": True,
    ...     },
    ... )
    >>> (report.status, report.total_violations)
    ('passed', 0)
    """

    @property
    def vol_surface_id(self) -> str:
        """
        Identifier of the checked surface.

        Returns
        -------
        str
            The surface identifier carried through from the input.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def status(self) -> Literal["failed", "incomplete", "passed"]:
        """
        Overall verdict from all selected probes.

        Returns
        -------
        str
            Failed if any criterion breached, incomplete for missing coverage,
            or passed if every required probe completed without a breach.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def total_violations(self) -> int:
        """
        Number of recorded breaches.

        Returns
        -------
        int
            Count of all violation rows, equals ``len(violations)``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def calendar_coverage_gaps(self) -> list[str]:
        """Identify adjacent expiry pairs with insufficient shared forward-moneyness support.

        Returns
        -------
        list[str]
            One explanation per pair with fewer than two shared moneyness probes. Empty when coverage was complete or not requested.

        This property does not raise.
        """
        ...

    @property
    def violations(self) -> list[_ArbitrageViolation]:
        """
        Violation rows as serde dicts, in native evaluation order.

        Returns
        -------
        list[_ArbitrageViolation]
            One dict per detected violation, in check and source order.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def coverage(self) -> list[CheckCoverage]:
        """
        Probe coverage for each selected check family.

        Returns
        -------
        list[CheckCoverage]
            Evaluated and required counts and the resulting status per selected family.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def counts_by_type(self) -> dict[_ArbitrageTypeName, int]:
        """
        Violation counts keyed by check type; only check types that occur.

        Returns
        -------
        dict[_ArbitrageTypeName, int]
            Counts per ``ArbitrageType`` name (the Rust ``counts_by_type`` map); a clean check type is absent, so a clean surface gives ``{}``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export arbitrage violations as an :class:`~finstack_quant.core.table.ArrowTable` (one row per violation).

        Returns
        -------
        ArrowTable
            Columns ``violation_type``, ``strike``, ``expiry``,
            ``adjacent_expiry``, ``magnitude``,
            ``description``; empty with schema preserved when the surface passed.

        Raises
        ------
        ValueError
            If the report cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export arbitrage violations as a pandas ``DataFrame`` (one row per violation).

        Returns
        -------
        pandas.DataFrame
            Columns ``violation_type``, ``strike``, ``expiry``,
            ``adjacent_expiry``, ``magnitude``,
            ``description``; empty when the surface passed.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the report cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export arbitrage violations as a Polars ``DataFrame`` (one row per violation).

        Returns
        -------
        polars.DataFrame
            Columns ``violation_type``, ``strike``, ``expiry``,
            ``adjacent_expiry``, ``magnitude``,
            ``description``; empty when the surface passed.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the report cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export arbitrage violations as a ``pyarrow.Table`` (one row per violation).

        Returns
        -------
        pyarrow.Table
            Columns ``violation_type``, ``strike``, ``expiry``,
            ``adjacent_expiry``, ``magnitude``,
            ``description``; empty when the surface passed.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the report cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """
        Serialize to compact JSON (the Rust ``ArbitrageReport`` wire form).

        Returns
        -------
        str
            JSON document. Does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ArbitrageReport:
        """
        Deserialize from the JSON produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            Serialized report.

        Returns
        -------
        ArbitrageReport
            Reconstructed report.

        Raises
        ------
        ValueError
            On malformed JSON.

        Examples
        --------
        >>> from finstack_quant.core.market_data import VolSurface
        >>> from finstack_quant.models.volatility import ArbitrageReport, check_surface
        >>> surface = VolSurface(
        ...     "SPX",
        ...     [1.0, 2.0],
        ...     [90.0, 100.0, 110.0],
        ...     [[0.2] * 3] * 2,
        ...     secondary_axis="strike",
        ...     quote_type="black_lognormal",
        ...     interpolation_mode="vol",
        ... )
        >>> r = check_surface(
        ...     surface,
        ...     {
        ...         "forward_prices": [100.0, 100.0],
        ...         "total_variance_abs_tol": 1e-10,
        ...         "check_butterfly": True,
        ...         "check_local_vol_density": True,
        ...     },
        ... )
        >>> ArbitrageReport.from_json(r.to_json()).status
        'passed'
        """
        ...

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

def check_surface(surface: VolSurface, config: ArbitrageCheckConfig) -> ArbitrageReport:
    """
    Report the selected arbitrage and volatility-bound checks on a volatility surface.

    The model-free detector reads the surface's expiry by secondary-axis grid without
    modifying it. Every detected breach contributes to the verdict. It reports violations; it does not
    repair the surface or prove the absence of arbitrage between grid points.

    Parameters
    ----------
    surface : VolSurface
        Forward-dependent checks require unshifted Black lognormal volatilities
        (``secondary_axis="strike"``, ``quote_type="black_lognormal"``), with expiries
        in years and strikes in the underlying's price units. Bounds-only checks
        accept any quote convention and secondary axis.
    config : ArbitrageCheckConfig
        Serde form of the Rust ``ArbitrageCheckConfig``, as a dict.
        Select at least one check. Supply a nonnegative ``total_variance_abs_tol``
        to compare total variance at both rows’ knots on common forward-moneyness
        support. Empty or point-only overlap has incomplete coverage. Supply a
        nonnegative ``price_abs_tol`` for call bounds, vertical spreads and convexity
        in unit premium. Spread checks include the zero-strike call at the forward.
        Set ``check_butterfly`` or ``check_local_vol_density`` to check density or
        Dupire signs. These checks require one positive ``forward_prices`` entry
        per expiry. A positive ``max_volatility`` cap in the surface's native annual
        quote units works without forwards.

    Returns
    -------
    ArbitrageReport
        Typed report carrying the surface id in ``vol_surface_id``, with
        ``status``, ``total_violations``, ``coverage``, ``calendar_coverage_gaps``, ``counts_by_type``,
        ``violations`` and ``to_pandas()`` / ``to_arrow()``.

    Raises
    ------
    ValueError
        If ``config`` has an unknown field or a wrongly typed value, the forward
        prices are missing while a check is enabled, non-finite, non-positive or
        of a length incompatible with the elected checks, the tolerance is
        negative or non-finite, the cap is invalid, a numerical probe fails, or
        a forward-dependent check is selected for a normal-quoted,
        shifted-Black or tenor-axis surface.

    Examples
    --------
    >>> from finstack_quant.core.market_data import VolSurface
    >>> from finstack_quant.models.volatility import check_surface
    >>> surface = VolSurface(
    ...     "SPX-VOL",
    ...     [1.0, 2.0],
    ...     [90.0, 100.0, 110.0],
    ...     [[0.2, 0.2, 0.2], [0.2, 0.2, 0.2]],
    ...     secondary_axis="strike",
    ...     quote_type="black_lognormal",
    ...     interpolation_mode="vol",
    ... )
    >>> report = check_surface(
    ...     surface,
    ...     {
    ...         "forward_prices": [100.0, 100.0],
    ...         "total_variance_abs_tol": 1e-10,
    ...         "check_butterfly": True,
    ...         "check_local_vol_density": True,
    ...     },
    ... )
    >>> (report.status, report.vol_surface_id)
    ('passed', 'SPX-VOL')

    """
    ...
