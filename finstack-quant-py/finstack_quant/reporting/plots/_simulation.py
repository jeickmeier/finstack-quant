"""Visual diagnostics for simulated states, pricing uncertainty and exercise decisions.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.models.monte_carlo import simulate_paths
>>> from finstack_quant.reporting import plots
>>> paths = simulate_paths({
...     "process": {"type": "gbm", "r": 0.04, "q": 0.0, "sigma": 0.2},
...     "initial_state": [100.0],
...     "time_grid": {"type": "times", "times": [0.0, 0.25, 1.0]},
...     "num_paths": 20,
...     "seed": "7",
... })
>>> a, b = Figure().subplots(1, 2)
>>> _ = plots.simulated_paths(paths, ax=a)
>>> _ = plots.terminal_distribution(paths, ax=b)
"""

from __future__ import annotations

from math import isfinite, nan
from typing import TYPE_CHECKING, Literal

from ._style import _MUTED, _axes, _integer_ticks, _intervals, _legend, _log_axis

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence

    from matplotlib.axes import Axes
    import numpy as np
    import numpy.typing as npt
    import pandas as pd

    from finstack_quant.models.capture import PathDataset
    from finstack_quant.models.credit import SimulatedPaths
    from finstack_quant.models.monte_carlo import Estimate, LsmcResult, MoneyEstimate, PathSummary


def _capture_points(paths: PathDataset, *, simulation: bool = False) -> tuple[list[str], pd.DataFrame]:
    """Read only actual observations, preserving early stops and the original path IDs."""
    if not paths.request["states"]:
        raise ValueError("Capture paths with states enabled.")
    factors = paths.simulation_factors if simulation else paths.factors
    points = (paths.simulation_table() if simulation else paths.points_table()).to_pandas()
    if not factors or points.empty:
        raise ValueError("No retained states on the selected grid.")
    return [f["name"] for f in factors], points


def _trajectories(
    paths: PathSummary | PathDataset | SimulatedPaths,
    count: int,
    *,
    grid: Literal["observed", "simulation"] = "observed",
) -> tuple[list[str], list[tuple[str, npt.NDArray[np.float64], npt.NDArray[np.float64]]], str]:
    """Select physical paths, keeping each model clock with its own state matrix."""
    from itertools import islice

    import numpy as np

    from finstack_quant.models.capture import PathDataset
    from finstack_quant.models.credit import SimulatedPaths

    if type(count) is not int:
        raise TypeError("count must be an integer.")
    if count < 1:
        raise ValueError("Use a positive number of paths.")
    if grid not in {"observed", "simulation"}:
        raise ValueError("Choose observed or simulation.")
    if isinstance(paths, PathDataset):
        names, points = _capture_points(paths, simulation=grid == "simulation")
        groups = points.groupby("path_id", sort=False)
        rows = [
            (str(path_id), frame["time"].to_numpy(), frame[names].to_numpy())
            for path_id, frame in islice(groups, count)
        ]
        return names, rows, f"{len(rows)} of {len(groups):,} retained"
    if grid != "observed":
        raise ValueError("A separate simulation grid requires a PathDataset.")
    times = np.asarray(paths.times)
    if isinstance(paths, SimulatedPaths):
        # Merton asset paths carry one state: a (paths, times) matrix.
        values = np.asarray(paths.to_numpy(), dtype=np.float64)[:count]
        rows = [(str(i), times, row.reshape(-1, 1)) for i, row in enumerate(values)]
        return ["Asset value"], rows, f"{len(rows)} of {paths.num_paths:,}"
    rows = [(str(i), times, np.asarray(values, dtype=np.float64)) for i, values in enumerate(paths.to_numpy()[:count])]
    return paths.factor_names, rows, f"{len(rows)} of {paths.num_simulated_paths:,}"


def simulated_paths(
    paths: PathSummary | PathDataset | SimulatedPaths,
    *,
    factor: str | None = None,
    count: int = 20,
    grid: Literal["observed", "simulation"] = "observed",
    color: str | None = None,
    alpha: float = 0.7,
    ax: Axes | None = None,
) -> Axes:
    """Trace individual Monte Carlo trajectories of one named state variable.

    Parameters
    ----------
    paths : PathSummary, PathDataset or SimulatedPaths
        Output of simulate_paths, a pricing capture with states enabled or
        MertonModel.simulate_paths. Each captured trajectory stops at its own
        last observation. Merton paths have the single state "Asset value".
    factor : str or None
        Exact name from factor_names or the capture's factor descriptors.
        Omit for the first state variable.
        Coordinates stay in their original units, including decimal rates.
    count : int
        Positive maximum number of physical paths to show in original ID order.
        Defaults to 20. The native export materializes the selected grid.
    grid : str
        "observed" (default) draws the standard time grid. Select "simulation"
        for a pricing capture with separate, finer simulation knots. Use
        simulation_factors for the factor names on that grid.
    color : str or None
        One Matplotlib color for every path, such as "0.45" for grey, to
        keep the paths in the background of overlays such as path_events.
        Omit to cycle the theme colors path by path.
    alpha : float
        Line opacity in [0, 1]. Defaults to 0.7; lower values, such as 0.35,
        let overlaid markers stand out.
    ax : Axes or None
        Existing axes. Omit for a new figure.

    Returns:
    -------
    Axes
        One line per path against elapsed model years. Use line.get_gid()
        to read the original physical path ID as a string.

    Raises:
    ------
    ValueError
        If count is nonpositive, the factor or grid is unavailable, or the
        native export has inconsistent dimensions or exceeds its budget.
    TypeError
        If count is not an integer.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import simulate_paths
    >>> from finstack_quant.reporting import plots
    >>> paths = simulate_paths({
    ...     "process": {"type": "gbm", "r": 0.04, "q": 0.0, "sigma": 0.2},
    ...     "initial_state": [100.0],
    ...     "time_grid": {"type": "times", "times": [0.0, 0.25, 1.0]},
    ...     "num_paths": 20,
    ...     "seed": "7",
    ... })
    >>> len(plots.simulated_paths(paths, count=4, ax=Figure().subplots()).lines)
    4
    >>> from finstack_quant.models.credit import MertonModel
    >>> assets = MertonModel(100.0, 0.25, 80.0, 0.05).simulate_paths(4, 10, 1.0, seed=42, antithetic=False)
    >>> plots.simulated_paths(assets, ax=Figure().subplots()).get_ylabel()
    'Asset value'
    """
    names, rows, sample = _trajectories(paths, count, grid=grid)
    index = 0 if factor is None else names.index(factor)
    ax = _axes(
        ax,
        title=f"Simulated paths · {sample}",
        xlabel="Time (years)",
        ylabel=names[index],
    )
    for path_id, times, states in rows:
        ax.plot(
            times,
            states[:, index],
            linewidth=1,
            alpha=alpha,
            color=color,
            marker="." if len(times) == 1 else None,
            gid=path_id,
        )
    return ax


def terminal_distribution(
    paths: PathSummary | PathDataset, *, factor: str | None = None, bins: int = 30, ax: Axes | None = None
) -> Axes:
    """Plot the last observed value of one state variable for each retained path.

    Parameters
    ----------
    paths : PathSummary or PathDataset
        Output of simulate_paths or captured pricing paths with states enabled.
        Captures include only retained paths. Early termination can give
        different final observation times across paths.
    factor : str or None
        Exact factor name. Defaults to the first state. Values retain their
        native scale, such as spot units or annualized variance.
    bins : int
        Positive histogram bin count. Defaults to 30.
    ax : Axes or None
        Destination axes. Omit for a new figure.

    Returns:
    -------
    Axes
        Counts of physical paths, including both legs of each antithetic pair.

    Raises:
    ------
    ValueError
        If bins is nonpositive or terminal observations are unavailable.
    KeyError
        If the named factor does not exist.
    TypeError
        If bins is not an integer or the factor name has an invalid type.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import simulate_paths
    >>> from finstack_quant.reporting import plots
    >>> paths = simulate_paths({
    ...     "process": {"type": "gbm", "r": 0.04, "q": 0.0, "sigma": 0.2},
    ...     "initial_state": [100.0],
    ...     "time_grid": {"type": "times", "times": [0.0, 1.0]},
    ...     "num_paths": 20,
    ...     "seed": "7",
    ... })
    >>> len(plots.terminal_distribution(paths, bins=5, ax=Figure().subplots()).patches)
    5
    """
    from finstack_quant.models.capture import PathDataset

    if bins < 1:
        raise ValueError("Use a positive bin count.")
    values = paths.terminal_values(factor)
    if isinstance(paths, PathDataset):
        name = factor if factor is not None else paths.factors[0]["name"]
        title = f"Last observed state · {len(values):,} retained paths"
    else:
        name = factor if factor is not None else paths.factor_names[0]
        title = f"Terminal state · {paths.times[-1]:g}y"
    ax = _axes(ax, title=title, xlabel=name, ylabel="Physical paths")
    ax.hist(values, bins=bins, alpha=0.85, rwidth=0.94)
    return ax


def mc_convergence(
    estimates: Sequence[MoneyEstimate],
    *,
    reference: float | None = None,
    intervals: bool = True,
    logx: bool = False,
    ax: Axes | None = None,
) -> Axes:
    """Compare native Monte Carlo price estimates across simulation budgets.

    Parameters
    ----------
    estimates : Sequence[MoneyEstimate]
        Estimates for one contract in one currency. Counts include both
        antithetic legs and all Sobol points. Use the same pricing setup when
        comparing runs. Repeated path counts, such as runs that differ only
        in their seed, share one horizontal position.
    reference : float or None
        Optional finite comparison price in the same currency and quote units.
        Defaults to no reference line.
    intervals : bool
        True (default) draws each estimate with the engine's 95% confidence
        interval. False draws the estimates as points only, to read the
        spread of repeated runs at each path count.
    logx : bool
        Draw the path counts on a logarithmic scale with plain-number ticks,
        for budgets that grow geometrically.
    ax : Axes or None
        Destination axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Price estimates and, with ``intervals``, the engine's pointwise 95%
        confidence intervals. Crosses identify estimates without intervals,
        including Sobol runs.

    Raises:
    ------
    ValueError
        If no estimates are supplied, currencies differ or the reference is
        nonfinite.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> from finstack_quant.reporting import plots
    >>> call = dict(
    ...     spot=100, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
    ... )
    >>> grid = {"type": "times", "times": [0.0, 1.0]}
    >>> marks = [EuropeanPricer(n, 7).price_gbm(call, grid).estimate for n in [128, 512]]
    >>> ax = plots.mc_convergence(marks, ax=Figure().subplots())
    >>> list(ax.lines[0].get_xdata()) == [128, 512]
    True
    """
    currencies = {str(estimate.mean.currency) for estimate in estimates}
    if len(currencies) != 1:
        raise ValueError("Supply estimates in one currency.")
    if reference is not None and not isfinite(reference):
        raise ValueError("Supply a finite reference price.")
    rows = []
    for estimate in estimates:
        lo, hi = estimate.ci_lower, estimate.ci_upper
        rows.append((
            estimate.num_simulated_paths,
            estimate.mean.amount,
            lo.amount if lo is not None else None,
            hi.amount if hi is not None else None,
        ))
    currency = next(iter(currencies))
    ax = _axes(ax, title="Monte Carlo convergence", xlabel="Simulated paths", ylabel=f"Price ({currency})")
    if reference is not None:
        ax.axhline(reference, color=_MUTED, linestyle="--", label="Reference price")
    rows.sort(key=lambda row: row[0])
    if intervals:
        _intervals(ax, rows, 0.95)
    else:
        ax.plot([row[0] for row in rows], [row[1] for row in rows], "o", alpha=0.6, label="Estimates")
        _legend(ax)
    if logx:
        _log_axis(ax, [row[0] for row in rows])
    else:
        _integer_ticks(ax)
    return ax


def estimate_profile(
    estimates: Mapping[float, MoneyEstimate | Estimate],
    *,
    xlabel: str,
    ylabel: str | None = None,
    label: str | None = None,
    references: Mapping[str, float] | None = None,
    logx: bool = False,
    ax: Axes | None = None,
) -> Axes:
    """Draw Monte Carlo estimates with their 95% confidence intervals against one input level.

    Parameters
    ----------
    estimates : mapping of float to MoneyEstimate or Estimate
        Finite input levels, such as spot levels or path counts, mapped to
        engine estimates: a pricer's ``estimate`` (MoneyEstimate) or a Greek
        such as LrmGreeks.delta (Estimate). Drawn in increasing level order.
        Money estimates must share one currency.
    xlabel : str
        Name and units of the input level, such as "Stock level".
    ylabel : str or None
        Vertical axis label. Defaults to "Price (<currency>)" for money
        estimates and "Estimate" otherwise.
    label : str or None
        Series name for the legend, used to tell overlays apart.
    references : mapping of str to float or None
        Labelled horizontal levels in the estimates' units, such as an exact
        Black-Scholes value. Omit for none.
    logx : bool
        Draw the input levels on a logarithmic scale with plain-number ticks,
        for levels that grow geometrically such as path counts.
    ax : Axes or None
        Destination axes. Omit to create a figure. Pass the same axes to
        overlay another series.

    Returns:
    -------
    Axes
        Estimates with the engine's pointwise 95% intervals; crosses mark
        estimates without an interval.

    Raises:
    ------
    ValueError
        If no estimates are supplied, a level is nonfinite (or nonpositive
        with ``logx``) or money estimates mix currencies.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> from finstack_quant.reporting import plots
    >>> grid = {"type": "times", "times": [0.0, 1.0]}
    >>> def call(spot):
    ...     return dict(
    ...         spot=spot, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
    ...     )
    >>> marks = {s: EuropeanPricer(512, 7).price_gbm(call(s), grid).estimate for s in (90.0, 110.0)}
    >>> ax = plots.estimate_profile(marks, xlabel="Spot", label="Call", ax=Figure().subplots())
    >>> ax.get_ylabel()
    'Price (USD)'
    """
    from finstack_quant.models.monte_carlo import MoneyEstimate

    if not estimates or not all(isfinite(level) for level in estimates):
        raise ValueError("Supply a nonempty mapping of finite levels to estimates.")
    levels = sorted(estimates)
    if logx and levels[0] <= 0:
        raise ValueError("A logarithmic axis needs positive levels.")
    rows: list[tuple[float, float, float | None, float | None]] = []
    currencies = set()
    for level in levels:
        estimate = estimates[level]
        if isinstance(estimate, MoneyEstimate):
            currencies.add(str(estimate.mean.currency))
            lo, hi = estimate.ci_lower, estimate.ci_upper
            rows.append((
                level,
                estimate.mean.amount,
                lo.amount if lo is not None else None,
                hi.amount if hi is not None else None,
            ))
        else:
            rows.append((level, estimate.mean, estimate.ci_lower, estimate.ci_upper))
    if len(currencies) > 1:
        raise ValueError("Supply money estimates in one currency.")
    default = f"Price ({currencies.pop()})" if currencies else "Estimate"
    ax = _axes(ax, title="Monte Carlo estimates", xlabel=xlabel, ylabel=ylabel or default)
    for name, value in (references or {}).items():
        ax.axhline(value, color=_MUTED, linestyle="--", label=name)
    _intervals(ax, rows, 0.95, prefix=f"{label} · " if label else "")
    if logx:
        _log_axis(ax, levels)
    return ax


def exercise_boundary(result: LsmcResult, *, ax: Axes | None = None) -> Axes:
    """Plot the training sample's fitted Longstaff-Schwartz exercise boundary.

    Parameters
    ----------
    result : LsmcResult
        Result of an LSMC pricer. Each reported interior exercise date
        contributes its strike-adjacent crossing, in underlying spot units.
    ax : Axes or None
        Existing axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Critical spot against elapsed years. Missing crossings break the
        line and appear as ticks at the foot of the plot.

    Raises:
    ------
    ValueError
        If the result has no interior exercise dates.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import LsmcPricer
    >>> from finstack_quant.reporting import plots
    >>> pricer = LsmcPricer({
    ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 8},
    ...     "exercise_at_start": True,
    ...     "training_paths": 128,
    ...     "num_paths": 128,
    ...     "seed": "0",
    ...     "antithetic": True,
    ...     "use_parallel": False,
    ...     "basis_degree": 2,
    ...     "rank_tolerance": 1e-10,
    ...     "max_iterations": 100,
    ...     "currency": "USD",
    ... })
    >>> put = dict(
    ...     spot=100, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="put"
    ... )
    >>> ax = plots.exercise_boundary(pricer.price_american(put), ax=Figure().subplots())
    >>> len(ax.lines[0].get_xdata())
    7
    """
    boundary = result.exercise_boundary
    if not boundary:
        raise ValueError("The result has no interior exercise dates.")
    times = [p.time for p in boundary]
    levels = [p.critical_spot if p.critical_spot is not None else nan for p in boundary]
    missing = [p.time for p in boundary if p.critical_spot is None]
    ax = _axes(ax, title="LSMC exercise boundary", xlabel="Exercise time (years)", ylabel="Critical spot")
    ax.plot(times, levels, marker="o", markersize=4, label="Fitted threshold")
    if missing:
        ax.plot(
            missing,
            [0.02] * len(missing),
            "|",
            markersize=9,
            color=_MUTED,
            transform=ax.get_xaxis_transform(),
            label="No crossing",
        )
        _legend(ax)
    return ax
