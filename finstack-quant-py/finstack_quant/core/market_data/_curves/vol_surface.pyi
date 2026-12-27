"""Stub declarations mirroring ``finstack-quant-py/src/bindings/core/market_data/curves/vol_surface.rs``."""

from __future__ import annotations

from typing import Any, Literal, Optional, Sequence, Union
import pandas as pd
import polars as pl
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import VolatilityClock
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import VolSurfacePlots

class VolSurface:
    """
    Two-dimensional implied volatility surface on an expiry x secondary-coordinate grid.

    Volatilities are decimal annualised standard deviations (``0.20`` is 20%)
    stored row-major by expiry. The secondary axis is a strike, tenor or
    moneyness coordinate depending on ``secondary_axis``.

    A grid answers a checked lookup only inside its nodes. :meth:`flat` builds
    the one surface that answers everywhere: a single level, marked flat.

    Examples
    --------
    >>> from finstack_quant.core.market_data import VolSurface
    >>> surface = VolSurface(
    ...     "EQ-VOL",
    ...     [1.0, 2.0],
    ...     [90.0, 100.0, 110.0],
    ...     [[0.22, 0.20, 0.21], [0.23, 0.21, 0.22]],
    ...     secondary_axis="strike",
    ...     quote_type="black_lognormal",
    ...     interpolation_mode="vol",
    ... )
    >>> surface.grid_shape
    (2, 3)
    >>> from finstack_quant.models.volatility import get_surface_vol
    >>> assert abs(get_surface_vol(surface, 1.5, 100.0) - 0.205) < 1e-12
    >>> surface.vols[0]
    [0.22, 0.2, 0.21]

    """

    def __init__(
        self,
        id: str,
        expiries: Sequence[float],
        secondary_values: Sequence[float],
        vols: Any,
        *,
        secondary_axis: str,
        quote_type: Literal["black_lognormal", "shifted_black_lognormal", "normal"],
        interpolation_mode: Literal["vol", "total_variance"],
        displacements: list[float] | None = None,
        expiry_clock: VolatilityClock | None = None,
    ) -> None:
        """
        Construct a vol surface from an expiry x secondary-coordinate grid.

        Parameters
        ----------
        id : str
            Unique surface identifier.
        expiries : Sequence[float]
            Strictly increasing expiry times in years.
        secondary_values : Sequence[float]
            Strictly increasing secondary-axis coordinates.
        vols : Sequence[float], Sequence[Sequence[float]], numpy.ndarray, DataFrame, or Arrow table
            Volatilities as decimals, either flat row-major
            (``len(expiries) * len(secondary_values)``) or as ``len(expiries)`` rows of
            ``len(secondary_values)`` values (a 2-D array, pandas/Polars ``DataFrame``, or Arrow table is accepted).
        secondary_axis : str
            ``"strike"`` or ``"tenor"``.
        quote_type : str
            ``"black_lognormal"``, ``"shifted_black_lognormal"``, or ``"normal"``.
        interpolation_mode : str
            ``"vol"`` (bilinear in vol) or ``"total_variance"``.
        displacements : list[float] | None, optional
            One finite rate-unit displacement per expiry for shifted Black;
            absent for other quote conventions.
        expiry_clock : VolatilityClock | None, optional
            Calendar/day-count clock for resolving expiry dates to year fractions.

        Raises
        ------
        ValueError
            If rows are ragged, the grid shape does not match both axes,
            an axis is not strictly increasing, a vol is non-finite or
            negative, or a label is unknown.
        TypeError
            If ``vols`` is not a list, nested list or array-like, or a required
            convention keyword argument is missing or unknown.

        Examples
        --------
        >>> from finstack_quant.core.market_data import VolSurface
        >>> VolSurface(
        ...     "EQ-VOL",
        ...     [1.0],
        ...     [90.0, 100.0],
        ...     [0.22, 0.20],
        ...     secondary_axis="strike",
        ...     quote_type="black_lognormal",
        ...     interpolation_mode="vol",
        ... ).secondary_values
        [90.0, 100.0]

        """
        ...

    @staticmethod
    def flat(
        id: str,
        vol: float,
        *,
        secondary_axis: str,
        quote_type: Literal["black_lognormal", "normal"],
    ) -> VolSurface:
        """
        Construct a surface that quotes one volatility at every expiry and every strike or tenor.

        The level is stored at a single node (expiry ``1.0``, secondary
        coordinate ``1.0``) whose coordinates carry no market meaning, and the
        surface is marked flat (:attr:`is_flat`). Pricers and
        :func:`~finstack_quant.models.volatility.get_surface_vol` read the level
        at any finite coordinate with a positive expiry, where a grid is refused
        outside its nodes. Views that list nodes (:meth:`to_pandas`, bucketed
        vega) show the one node, which stands for the whole surface: bucketed
        vega reports the whole vega in one bucket keyed by that node (``1y``,
        ``1``), and the key says nothing about where the option's vega sits.

        Use the grid constructor where the nodes matter. A variance-swap
        replication and a local-volatility extraction need a strike grid and
        refuse a flat surface. A flat surface takes a parallel volatility shock
        and refuses a bucketed one.

        Parameters
        ----------
        id : str
            Unique surface identifier; market-data containers key on it exactly.
        vol : float
            Annualised volatility in the units of ``quote_type``: a decimal
            Black volatility (``0.20`` is 20%), or a normal volatility in
            underlying units per square-root year. Finite and non-negative.
        secondary_axis : str
            ``"strike"`` or ``"tenor"``: the coordinate pricers read the surface
            by. A pricer that requires the other axis refuses the surface.
        quote_type : str
            ``"black_lognormal"`` or ``"normal"``. ``"shifted_black_lognormal"``
            is refused, because a displacement belongs to an expiry row of a grid.

        Returns
        -------
        VolSurface
            A flat surface: ``is_flat`` is true and ``grid_shape`` is ``(1, 1)``.

        Raises
        ------
        ValueError
            If ``id`` is blank, ``vol`` is non-finite or negative, a label is
            unknown, or ``quote_type`` is ``"shifted_black_lognormal"``.
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
            If ``secondary_axis`` or ``quote_type`` is missing or not a string.

        Examples
        --------
        >>> from finstack_quant.core.market_data import VolSurface
        >>> from finstack_quant.models.volatility import get_surface_vol
        >>> surface = VolSurface.flat("EQ-VOL", 0.20, secondary_axis="strike", quote_type="black_lognormal")
        >>> surface.is_flat
        True
        >>> get_surface_vol(surface, 0.75, 4200.0)
        0.2

        """
        ...

    @staticmethod
    def from_json(json: str) -> VolSurface:
        """
        Deserialize a surface from its canonical JSON wire form.

        Parameters
        ----------
        json : str
            JSON produced by :meth:`to_json`.

        Returns
        -------
        VolSurface
            The constructed volatility surface, ready for interpolated vol queries.

        Raises
        ------
        ValueError
            If the JSON is malformed, has unknown fields, or fails validation.

        Examples
        --------
        >>> from finstack_quant.core.market_data import VolSurface
        >>> surface = VolSurface(
        ...     "EQ-VOL",
        ...     [1.0],
        ...     [90.0, 100.0],
        ...     [0.22, 0.20],
        ...     secondary_axis="strike",
        ...     quote_type="black_lognormal",
        ...     interpolation_mode="vol",
        ... )
        >>> VolSurface.from_json(surface.to_json()) == surface
        True

        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON wire form.

        Returns
        -------
        str
            Compact JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the surface cannot be serialized.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the grid in long form as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``expiry``, ``secondary_value`` and ``vol``; one row per grid node,
            expiries outer and secondary values inner.

        Raises
        ------
        ValueError
            If the underlying Arrow record batch cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the grid in long form.

        Returns
        -------
        pd.DataFrame
            Columns ``expiry``, ``secondary_value`` and ``vol``; one row per grid node,
            expiries outer and secondary values inner.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the grid in long form as a ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            Polars DataFrame constructed via the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the grid in long form as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Zero-copy table built through the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    @property
    def plot(self) -> VolSurfacePlots:
        """
        Charts of this surface.

        ``surface.plot()`` maps implied volatility on the quoted grid, and
        ``surface.plot.smile()`` compares strikes across expiries.
        See :class:`~finstack_quant.reporting.accessors.VolSurfacePlots`.

        Returns
        -------
        VolSurfacePlots
            Chart helper bound to this surface.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def id(self) -> str:
        """
        Identifier this surface is registered and looked up under.

        Returns
        -------
        str
            The surface id supplied at construction; market-data containers key on it exactly.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def expiries(self) -> list[float]:
        """
        Option expiries the surface is quoted on.

        Returns
        -------
        list[float]
            Ascending expiry year fractions; they index the rows of the stored volatility grid.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def secondary_values(self) -> list[float]:
        """
        Second grid axis of the surface.

        Returns
        -------
        list[float]
            Ascending axis values whose meaning is given by :attr:`secondary_axis`: absolute strikes, swap tenors in years, or moneyness.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def vols(self) -> list[list[float]]:
        """
        Quoted volatilities on the expiry/secondary-axis grid.

        Returns
        -------
        list[list[float]]
            Row-major grid of decimal volatilities (``0.20`` is 20%) in the convention named by :attr:`quote_type`; one row per expiry.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def secondary_axis(self) -> str:
        """
        What the second axis of the grid measures.

        Returns
        -------
        str
            Either ``"strike"`` (absolute strike levels) or ``"tenor"`` (underlying swap tenor in years).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def quote_type(self) -> str:
        """
        Volatility convention the grid values are quoted in.

        Returns
        -------
        str
            ``"black_lognormal"`` or ``"shifted_black_lognormal"`` for decimal Black
            vol, or ``"normal"`` for absolute Bachelier vol in rate units.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def displacements(self) -> list[float] | None:
        """Return the shifted-Black displacement attached to each expiry.

        Returns
        -------
        list[float] | None
            Rate-unit displacements aligned to ``expiries``, or ``None`` for
            unshifted quotes.

        Notes
        -----
        This accessor does not raise; it returns the stored metadata.
        """
        ...

    @property
    def is_flat(self) -> bool:
        """
        Whether the surface quotes one level at every expiry and secondary coordinate.

        Returns
        -------
        bool
            ``True`` only for a surface built by :meth:`flat` or restored from
            its JSON. A grid is never flat by shape: a one-node grid without the
            mark answers a checked lookup only at its own node.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def expiry_clock(self) -> Optional[VolatilityClock]:
        """
        Calendar/day-count volatility clock attached to this surface, if any.

        Returns
        -------
        Optional[VolatilityClock]
            Volatility clock used when resolving expiry dates, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def interpolation_mode(self) -> str:
        """
        Quantity interpolated between grid nodes.

        Returns
        -------
        str
            Either ``"vol"`` (interpolate volatilities directly) or ``"total_variance"`` (interpolate ``vol**2 * T``, which is arbitrage-safer in expiry).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def grid_shape(self) -> tuple[int, int]:
        """
        Dimensions of the stored volatility grid.

        Returns
        -------
        tuple[int, int]
            ``(n_expiries, n_secondary_values)``: the row and column counts of the grid, useful for reshaping the flat value list.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
    def __repr__(self) -> str: ...
    def _repr_html_(self) -> Optional[str]: ...
