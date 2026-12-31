"""Inspect SABR parameters and swaption smiles from volatility cubes.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import SabrParameterData, VolCube
>>> from finstack_quant.models.volatility import materialize_cube_expiry_slice
>>> cube = VolCube("Swaptions", [1.0], [5.0], [SabrParameterData(0.03, 0.5, 0.4, -0.2)], [0.03])
>>> grid = materialize_cube_expiry_slice(cube, 1.0, [0.02, 0.03, 0.04], "normal", "vol", "SABR-EXPIRY")
>>> ax = Figure().subplots()
>>> grid.plot(ax=ax) is ax
True
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._style import _axes, _heatmap, _legend, _percent

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.core.market_data import VolCube, VolCubeExpirySlice


class VolCubePlots(_ObjectPlots):
    """Charts of a ``VolCube``, reached as ``cube.plot``.

    ``cube.plot()`` maps forward swap rates, and ``cube.plot("rho")`` a SABR
    parameter.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import SabrParameterData, VolCube
    >>> node = SabrParameterData(0.03, 0.5, 0.4, -0.2)
    >>> cube = VolCube("USD", [1.0], [5.0], [node], [0.03])
    >>> cube.plot("rho", ax=Figure().subplots()).images[0].get_clim()
    (-1.0, 1.0)
    """

    __slots__ = ()
    _obj: VolCube

    def __call__(
        self, field: Literal["alpha", "beta", "rho", "nu", "shift", "forward"] = "forward", *, ax: Axes | None = None
    ) -> Axes:
        """Map a calibrated SABR parameter or forward swap rate across cube nodes.

        Both coordinates are year fractions.

        Parameters
        ----------
        field : str
            "forward" (default) and "shift" are decimal rates formatted as percentages.
            "alpha", "beta", "rho" and "nu" retain their fitted parameter units.
            Missing shifts are blank. No interpolation is performed.
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Heatmap of option expiries by underlying tenors. Correlation uses
            a fixed symmetric scale from -1 to 1.

        Raises:
        ------
        ValueError
            If field is not supported or every requested value is missing.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        cube = self._obj
        if field not in ("alpha", "beta", "rho", "nu", "shift", "forward"):
            raise ValueError("Choose alpha, beta, rho, nu, shift or forward.")
        import numpy as np

        grid = cube.to_pandas()[field].to_numpy(dtype=float, na_value=np.nan).reshape(cube.grid_shape)
        if not np.isfinite(grid).any():
            raise ValueError(f"No {field} values on this cube.")
        ax = _axes(ax, title=f"{cube.id} · SABR {field}", xlabel="Swap tenor (years)", ylabel="Option expiry (years)")
        return _heatmap(
            ax,
            grid.tolist(),
            [f"{t:g}" for t in cube.tenors],
            [f"{e:g}" for e in cube.expiries],
            limit=1.0 if field == "rho" else None,
            fmt=".2%" if field in ("shift", "forward") else ".3g",
        )


class VolCubeExpirySlicePlots(_ObjectPlots):
    """Charts of a ``VolCubeExpirySlice``, reached as ``grid.plot``.

    ``grid.plot()`` compares smiles across swap tenors.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import VolCubeExpirySlice
    >>> grid = VolCubeExpirySlice("USD", 1.0, [5.0], [0.02, 0.03], [0.007, 0.006], quote_type="normal")
    >>> grid.plot(ax=Figure().subplots()).lines[0].get_ydata().tolist()
    [70.0, 60.0]
    """

    __slots__ = ()
    _obj: VolCubeExpirySlice

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare swaption volatility smiles across swap tenors at a fixed expiry.

        The slice comes from ``materialize_cube_expiry_slice``. Strikes and shifts
        are decimal rates. Black and shifted Black volatilities are annual
        decimals. Normal volatilities are absolute annual rates.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            One line per tenor. Black vols use decimal coordinates and percent
            ticks. Normal vols use basis points. Shifted quotes identify each shift.

        Raises:
        ------
        ValueError
            If a supplied slice's grid dimensions do not agree with its axes.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        grid = self._obj
        import numpy as np

        normal = grid.quote_type == "normal"
        shifts = grid.displacements
        unit = "Normal volatility (bp)" if normal else "Shifted Black volatility" if shifts else "Black volatility"
        rows = np.asarray(grid.vols).reshape(grid.grid_shape)
        ax = _axes(ax, title="Swaption smiles", xlabel="Strike", ylabel=unit)
        from matplotlib.ticker import PercentFormatter

        ax.xaxis.set_major_formatter(PercentFormatter(xmax=1))
        for i, (tenor, values) in enumerate(zip(grid.tenors, rows, strict=True)):
            label = f"{grid.id} · {grid.expiry:g}y x {tenor:g}y"
            if shifts:
                label += f" · shift {shifts[i]:.2%}"
            ax.plot(grid.strikes, values * 10_000 if normal else values, marker=".", label=label)
        if not normal:
            _percent(ax)
        _legend(ax)
        return ax
