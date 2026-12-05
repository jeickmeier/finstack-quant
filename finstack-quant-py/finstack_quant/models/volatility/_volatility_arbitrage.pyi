"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/volatility_arbitrage.rs``."""

from __future__ import annotations

from typing import Any, Literal, TypedDict
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.market_data import VolSurface
from finstack_quant.core.table import ArrowTable
from finstack_quant._wire.models import ArbitrageCheckConfig

_ArbitrageTypeName = Literal[
    "butterfly",
    "calendar_spread",
    "local_vol_density",
    "svi_moment_bound",
    "svi_butterfly_condition",
    "svi_calendar_spread",
]

class _ViolationLocation(TypedDict):
    strike: float
    expiry: float
    adjacent_expiry: float | None

class _ArbitrageViolation(TypedDict):
    """Serde form of the Rust ``ArbitrageViolation``."""

    violation_type: _ArbitrageTypeName
    location: _ViolationLocation
    severity: Literal["negligible", "minor", "major", "critical"]
    magnitude: float
    description: str
    suggested_fix: float | None

class ArbitrageReport(_FactoryOnly):
    """
    Aggregated model-free arbitrage report for a volatility grid.

    Returned by :func:`check_surface` and :func:`check_surface_grid`. Picklable and JSON round-trippable;
    ``to_pandas()`` / ``to_arrow()`` gives one row per violation.

    Examples
    --------
    >>> from finstack_quant.models.volatility import check_surface_grid
    >>> strikes, expiries = [90.0, 100.0, 110.0], [1.0, 2.0]
    >>> vols, forwards = [[0.2, 0.2, 0.2], [0.2, 0.2, 0.2]], [100.0, 100.0]
    >>> report = check_surface_grid(expiries, strikes, vols, forwards)
    >>> (report.passed, report.total_violations)
    (True, 0)
    """

    @property
    def vol_surface_id(self) -> str:
        """
        Identifier of the checked surface (``"grid"`` for array inputs).

        Returns
        -------
        str
            The surface identifier carried through from the input, or the literal ``"grid"`` when the check ran on raw arrays.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def passed(self) -> bool:
        """
        ``True`` when no violation above ``negligible`` severity was found.

        Returns
        -------
        bool
            ``True`` if every arbitrage check passed or produced only negligible-severity violations, ``False`` otherwise.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_violations(self) -> int:
        """
        Number of violations of any severity.

        Returns
        -------
        int
            Count of all violation rows, including negligible ones; equals ``len(violations)``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def calendar_coverage_gaps(self) -> list[str]:
        """Identify expiry pairs for which common-strike coverage was inadequate.

        Returns
        -------
        list[str]
            One explanation per untested adjacent pair, empty when coverage was complete or not requested.

        This property does not raise.
        """
        ...

    @property
    def violations(self) -> list[_ArbitrageViolation]:
        """
        Violation rows as serde dicts, critical first.

        Returns
        -------
        list[_ArbitrageViolation]
            One dict per detected violation, ordered by descending severity; empty when the surface is arbitrage-free.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def counts_by_severity(self) -> dict[Literal["negligible", "minor", "major", "critical"], int]:
        """
        Violation counts keyed by severity name; only severities that occur.

        Returns
        -------
        dict[Literal["negligible", "minor", "major", "critical"], int]
            Counts per severity label (the Rust ``counts_by_severity`` map); a severity with no violation is absent, so a clean surface gives ``{}``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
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
            Columns ``violation_type``, ``severity``, ``strike``, ``expiry``,
            ``adjacent_expiry``, ``magnitude``, ``suggested_fix``,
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
            Columns ``violation_type``, ``severity``, ``strike``, ``expiry``,
            ``adjacent_expiry``, ``magnitude``, ``suggested_fix``,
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
            Columns ``violation_type``, ``severity``, ``strike``, ``expiry``,
            ``adjacent_expiry``, ``magnitude``, ``suggested_fix``,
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
            Columns ``violation_type``, ``severity``, ``strike``, ``expiry``,
            ``adjacent_expiry``, ``magnitude``, ``suggested_fix``,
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
        >>> from finstack_quant.models.volatility import ArbitrageReport, check_surface_grid
        >>> r = check_surface_grid([1.0, 2.0], [90.0, 100.0, 110.0], [[0.2] * 3, [0.2] * 3], [100.0])
        >>> ArbitrageReport.from_json(r.to_json()).passed
        True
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

def check_butterfly_grid(
    expiries: list[float],
    strikes: list[float],
    vols: list[list[float]],
    forward_prices: list[float],
    tolerance: float = 1e-10,
) -> list[_ArbitrageViolation]:
    """
    Check butterfly arbitrage via Durrleman's ``g(k)`` density condition.

    Parameters
    ----------
    strikes : list[float]
        Monotonically increasing strike grid.
    expiries : list[float]
        Monotonically increasing expiry grid in years.
    vols : list[list[float]]
        Implied volatilities shaped ``[n_expiries][n_strikes]`` (decimal, e.g.
        ``0.20`` for 20%).
    forward_prices : list[float]
        Forward prices per expiry, or a single value broadcast across expiries.
    tolerance : float, optional
        Tolerance in total-variance units. Default ``1e-10`` (Rust ``DEFAULT_ARBITRAGE_TOLERANCE``, the same default as every Rust arbitrage check); pass a looser value to screen noisy market quotes.

    Returns
    -------
    list[_ArbitrageViolation]
        One serde dict per violation with keys ``violation_type``,
        ``location`` (``strike``, ``expiry``, ``adjacent_expiry``),
        ``severity``, ``magnitude``, ``description``, ``suggested_fix``.

    Raises
    ------
    ValueError
        If grid dimensions are inconsistent or inputs are non-finite.

    Sources
    -------
    See ``docs/REFERENCES.md#dupire-1994`` for local-volatility density context.

    Examples
    --------
    >>> from finstack_quant.models.volatility import check_butterfly_grid
    >>> strikes, expiries = [90.0, 100.0, 110.0], [1.0, 2.0]
    >>> vols, forwards = [[0.2, 0.2, 0.2], [0.2, 0.2, 0.2]], [100.0, 100.0]
    >>> check_butterfly_grid(expiries, strikes, vols, forwards)
    []

    """
    ...

def check_calendar_spread_grid(
    expiries: list[float],
    strikes: list[float],
    vols: list[list[float]],
    forward_prices: list[float],
    tolerance: float = 1e-10,
) -> list[_ArbitrageViolation]:
    """
    Check calendar-spread arbitrage (total-variance monotonicity in log-moneyness).

    Parameters
    ----------
    strikes : list[float]
        Monotonically increasing strike grid.
    expiries : list[float]
        Monotonically increasing expiry grid in years.
    vols : list[list[float]]
        Implied vols shaped ``[n_expiries][n_strikes]``.
    forward_prices : list[float]
        Forward prices per expiry or one broadcast value.
    tolerance : float, optional
        Tolerance in total-variance units. Default ``1e-10`` (Rust ``DEFAULT_ARBITRAGE_TOLERANCE``, the same default as every Rust arbitrage check); pass a looser value to screen noisy market quotes.

    Returns
    -------
    list[_ArbitrageViolation]
        Violation dicts with the same schema as :func:`check_butterfly_grid`.

    Raises
    ------
    ValueError
        If grid dimensions are inconsistent or inputs are non-finite.

    Examples
    --------
    >>> from finstack_quant.models.volatility import check_calendar_spread_grid
    >>> strikes, expiries = [90.0, 100.0, 110.0], [1.0, 2.0]
    >>> vols, forwards = [[0.2, 0.2, 0.2], [0.2, 0.2, 0.2]], [100.0, 100.0]
    >>> check_calendar_spread_grid(expiries, strikes, vols, forwards)
    []

    """
    ...

def check_local_vol_density_grid(
    expiries: list[float],
    strikes: list[float],
    vols: list[list[float]],
    forward_prices: list[float],
) -> list[_ArbitrageViolation]:
    """
    Check Dupire local-volatility density positivity on the implied-vol grid.

    Parameters
    ----------
    strikes : list[float]
        Monotonically increasing strike grid.
    expiries : list[float]
        Monotonically increasing expiry grid in years.
    vols : list[list[float]]
        Implied vols shaped ``[n_expiries][n_strikes]``.
    forward_prices : list[float]
        One finite positive forward per expiry; no single-value broadcasting.

    Returns
    -------
    list[_ArbitrageViolation]
        Violation dicts with the same schema as :func:`check_butterfly_grid`.

    Raises
    ------
    ValueError
        If grid dimensions are inconsistent, inputs are non-finite, or forwards are non-positive.

    Sources
    -------
    See ``docs/REFERENCES.md#dupire-1994``.

    Examples
    --------
    >>> from finstack_quant.models.volatility import check_local_vol_density_grid
    >>> strikes, expiries = [90.0, 100.0, 110.0], [1.0, 2.0]
    >>> vols, forwards = [[0.2, 0.2, 0.2], [0.2, 0.2, 0.2]], [100.0, 100.0]
    >>> check_local_vol_density_grid(expiries, strikes, vols, forwards)
    []

    """
    ...

def check_surface(surface: VolSurface, config: ArbitrageCheckConfig) -> ArbitrageReport:
    """
    Report the selected arbitrage and volatility-bound checks on a volatility surface.

    The model-free detector reads the surface's expiry by secondary-axis grid without
    modifying it. Violations below ``config["min_severity"]`` are dropped and the
    rest are sorted from most to least severe. It reports violations; it does not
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
        Omitted fields use the Rust defaults. Three checks are on by default:
        ``check_butterfly`` (density), ``check_calendar_spread``, and
        ``check_local_vol_density`` (Dupire). Enable
        ``check_call_price_spreads`` to test Black premium convexity and vertical
        payoff bounds. Calendar probes default to ``"earlier_clamped"``; use
        ``"common_overlap"`` to probe strikes from both rows throughout their
        overlapping support at common moneyness. Call-price spreads and overlap calendars
        require one positive finite ``forward_prices`` entry per expiry; other
        forward-dependent checks can broadcast a single forward. Setting
        ``max_volatility`` checks every grid volatility is positive and at or
        below that cap in the surface's native annualized quote units. That
        check alone requires no forward prices. The default ``tolerance`` is 1e-10 in total variance units;
        the call-price tolerance is ``max(tolerance, 1e-12) * forward``.
        ``min_severity`` filters the reported findings and defaults to
        ``"negligible"``.

    Returns
    -------
    ArbitrageReport
        Typed report carrying the surface id in ``vol_surface_id``, with
        ``passed``, ``total_violations``, ``counts_by_severity``, ``counts_by_type``,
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
    >>> report = check_surface(surface, {"forward_prices": [100.0]})
    >>> (report.passed, report.vol_surface_id)
    (True, 'SPX-VOL')

    """
    ...

def check_surface_grid(
    expiries: list[float],
    strikes: list[float],
    vols: list[list[float]],
    forward_prices: list[float],
    tolerance: float = 1e-10,
) -> ArbitrageReport:
    """
    Run butterfly, calendar-spread, and local-vol density checks together.

    Parameters
    ----------
    strikes : list[float]
        Monotonically increasing strike grid.
    expiries : list[float]
        Monotonically increasing expiry grid in years.
    vols : list[list[float]]
        Implied vols shaped ``[n_expiries][n_strikes]``.
    forward_prices : list[float]
        One forward price to broadcast or one price per expiry.
    tolerance : float, optional
        Tolerance in total-variance units. Default ``1e-10`` (Rust ``DEFAULT_ARBITRAGE_TOLERANCE``, the same default as every Rust arbitrage check); pass a looser value to screen noisy market quotes.

    Returns
    -------
    ArbitrageReport
        Typed report with ``total_violations``, ``passed``, ``counts_by_severity``,
        ``counts_by_type``, ``violations`` and ``to_pandas()`` / ``to_arrow()``.

    Raises
    ------
    ValueError
        If the forward-price shape or grid inputs are invalid.

    Examples
    --------
    >>> from finstack_quant.models.volatility import check_surface_grid
    >>> strikes, expiries = [90.0, 100.0, 110.0], [1.0, 2.0]
    >>> vols, forwards = [[0.2, 0.2, 0.2], [0.2, 0.2, 0.2]], [100.0, 100.0]
    >>> check_surface_grid(expiries, strikes, vols, forwards).passed
    True

    """
    ...
