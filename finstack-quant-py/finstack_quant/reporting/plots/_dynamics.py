"""Joint model states, intermediate distributions and realized pricing decisions.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.models.monte_carlo import EuropeanPricer
>>> from finstack_quant.reporting import plots
>>> call = dict(spot=100, strike=100, rate=0.04, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call")
>>> grid = {"type": "times", "times": [0.0, 0.25, 1.0]}
>>> paths = EuropeanPricer(32, 7).price_gbm(call, grid, capture={"mode": "all"}).capture.paths
>>> left, right = Figure().subplots(1, 2)
>>> _ = plots.state_distribution(paths, ax=left)
>>> _ = plots.path_payoffs(paths, ax=right)
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Literal

from ._simulation import _capture_points, _trajectories
from ._style import _COBALT, _INK, _MUTED, _axes, _legend, _percent

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant.models.capture import PathDataset
    from finstack_quant.models.monte_carlo import PathSummary


def state_phase(paths: PathSummary | PathDataset, x: str, y: str, *, count: int = 4, ax: Axes | None = None) -> Axes:
    """Trace the joint evolution of two state variables along each simulated path.

    Parameters
    ----------
    paths : PathSummary or PathDataset
        Simulated trajectories or a pricing capture with states enabled.
        Captures use economic observations through each path's stopping time.
    x : str
        Exact horizontal factor name, for example "spot" for Heston.
    y : str
        Exact vertical factor name, for example "variance" for Heston.
        Both coordinates retain the model's units.
    count : int
        Maximum number of physical paths in original ID order. Defaults to four.
        The native export materializes all observed states.
    ax : Axes or None
        Existing panel to populate. Omit for a new figure.

    Returns:
    -------
    Axes
        One line per physical path in time order, with the last observation
        marked by a dot. Each line carries the original path ID.

    Raises:
    ------
    ValueError
        If the factor names coincide, either is absent, count is nonpositive,
        or the states are unavailable or exceed the native export budget.
    TypeError
        If count is not an integer.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import simulate_paths
    >>> from finstack_quant.reporting import plots
    >>> process = dict(type="heston", r=0.03, q=0.0, kappa=1.5, theta=0.04, vol_of_vol=0.2, rho=-0.6, v0=0.04)
    >>> grid = {"type": "uniform", "expiry": 1.0, "num_steps": 12}
    >>> spec = {"process": process, "initial_state": [100.0], "num_paths": 12, "seed": "7", "time_grid": grid}
    >>> ax = plots.state_phase(simulate_paths(spec), "spot", "variance", ax=Figure().subplots())
    >>> len(ax.lines)
    4
    """
    if x == y:
        raise ValueError("Choose two distinct state variables.")
    names, rows, sample = _trajectories(paths, count)
    ix, iy = names.index(x), names.index(y)
    ax = _axes(ax, title=f"Joint state paths · {sample}", xlabel=x, ylabel=y)
    for path_id, _, states in rows:
        ax.plot(
            states[:, ix],
            states[:, iy],
            marker="o",
            markevery=[-1],
            linewidth=1.1,
            alpha=0.8,
            label=f"Path {path_id}",
            gid=path_id,
        )
    if len(rows) <= 6:
        _legend(ax)
    return ax


def state_distribution(
    paths: PathSummary | PathDataset,
    *,
    factor: str | None = None,
    times: Sequence[float] | None = None,
    percent: bool = False,
    ax: Axes | None = None,
) -> Axes:
    """Compare cross-sectional model states at selected observation times.

    Parameters
    ----------
    paths : PathSummary or PathDataset
        Simulation or retained pricing trajectories with states enabled.
        Each box includes only physical paths observed at that exact time.
        Earlier stops are excluded from later boxes. The sample can change.
    factor : str or None
        Exact state name in native units. Defaults to the first factor.
    times : sequence of float or None
        Distinct observed model times in years, in display order. Omit to
        select up to six evenly spaced indices from the observed time grid.
        No time interpolation or forward filling is performed.
    percent : bool
        Label the state axis in percent, for decimal states such as short
        rates or hazard intensities (0.05 reads 5%). Defaults to native units.
        Only tick labels change; the plotted values stay decimal.
    ax : Axes or None
        Existing panel to populate. Omit for a new figure.

    Returns:
    -------
    Axes
        Categorical Matplotlib box plots labelled with time and path count.
        Boxes span the middle 50% around the median. Whiskers reach the last
        points within 1.5 interquartile ranges, with more distant points shown.

    Raises:
    ------
    ValueError
        If the selection is empty, repeated or unknown, or if states are
        unavailable or exceed the native export budget.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import simulate_paths
    >>> from finstack_quant.reporting import plots
    >>> spec = {
    ...     "process": {"type": "gbm", "r": 0.04, "q": 0.0, "sigma": 0.2},
    ...     "initial_state": [100.0],
    ...     "time_grid": {"type": "times", "times": [0.0, 0.25, 1.0]},
    ...     "num_paths": 50,
    ...     "seed": "7",
    ... }
    >>> ax = plots.state_distribution(simulate_paths(spec), times=[0.25, 1.0], ax=Figure().subplots())
    >>> len(ax.patches)
    2
    """
    import numpy as np

    from finstack_quant.models.capture import PathDataset

    if isinstance(paths, PathDataset):
        names, points = _capture_points(paths)
        name = names[0] if factor is None else names[names.index(factor)]
        samples = points.groupby("time", sort=True)[name]
        observed = list(samples.groups)
    else:
        index = 0 if factor is None else paths.factor_names.index(factor)
        name = paths.factor_names[index]
        observed = paths.times
    selected = (
        [observed[i] for i in np.linspace(0, len(observed) - 1, min(6, len(observed)), dtype=int)]
        if times is None
        else list(times)
    )
    if not selected or len(selected) != len(set(selected)) or not set(selected).issubset(observed):
        raise ValueError("Select distinct observed model times in years.")
    if isinstance(paths, PathDataset):
        columns = [samples.get_group(time).to_numpy() for time in selected]
    else:
        states = paths.to_numpy()
        columns = [states[:, observed.index(time), index] for time in selected]
    labels = [f"{time:g}y\nn={len(column):,}" for time, column in zip(selected, columns, strict=True)]
    ax = _axes(ax, title="State distribution", xlabel="Observation time (physical paths)", ylabel=name)
    ax.boxplot(
        columns,
        tick_labels=labels,
        patch_artist=True,
        whis=1.5,
        boxprops={"facecolor": _COBALT, "edgecolor": _COBALT, "alpha": 0.4},
        whiskerprops={"color": _MUTED},
        capprops={"color": _MUTED},
        medianprops={"color": _INK, "linewidth": 1.8},
        flierprops={"markersize": 3, "markeredgecolor": _COBALT, "markerfacecolor": "none", "alpha": 0.65},
    )
    if percent:
        _percent(ax)
    return ax


def path_payoffs(
    paths: PathDataset,
    *,
    factor: str | None = None,
    outcome: Literal["pv", "settlement"] = "pv",
    ax: Axes | None = None,
) -> Axes:
    """Compare each retained path's last state with its discounted PV or final settlement.

    Parameters
    ----------
    paths : PathDataset
        Pricing capture with recorded states. Each point represents one
        retained physical trajectory, including any antithetic partner.
    factor : str or None
        State name in native units. Defaults to the first factor. The last
        observed value may precede maturity when the contract stops early.
    outcome : str
        "pv" (default) selects the discounted path value. "settlement" selects
        final undiscounted settlement where the engine records it on every path.
    ax : Axes or None
        Existing panel to populate. Omit for a new figure.

    Returns:
    -------
    Axes
        Scatter of states and outcomes in the capture's valuation currency
        and price basis. Distinct markers identify early stops when present.

    Raises:
    ------
    KeyError
        If the factor name is unknown.
    ValueError
        If the outcome is unknown, states or outcomes are missing, or the
        native export exceeds its budget.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> from finstack_quant.reporting import plots
    >>> call = dict(
    ...     spot=100, strike=100, rate=0.04, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
    ... )
    >>> grid = {"type": "times", "times": [0.0, 1.0]}
    >>> paths = EuropeanPricer(32, 7).price_gbm(call, grid, capture={"mode": "all"}).capture.paths
    >>> ax = plots.path_payoffs(paths, ax=Figure().subplots())
    >>> len(ax.collections[0].get_offsets())
    32
    """
    if outcome not in {"pv", "settlement"}:
        raise ValueError("Choose pv or settlement.")
    # Both exports use ascending physical ID order, even for sampled and streamed paths.
    states = paths.terminal_values(factor)
    outcomes = paths.outcomes_table().to_pandas()
    if outcomes.empty or outcomes[outcome].isna().any():
        raise ValueError(f"No complete {outcome} observations on the retained paths.")
    name = paths.factors[0]["name"] if factor is None else factor
    label = "Discounted PV" if outcome == "pv" else "Final settlement"
    unit = f"{paths.currency} {paths.basis}" if paths.basis else paths.currency
    ax = _axes(
        ax,
        title=f"Path outcomes · {len(states):,} retained",
        xlabel=f"Last observed {name}",
        ylabel=f"{label} ({unit})",
    )
    stopped = outcomes["termination_step"].notna().to_numpy()
    amounts = outcomes[outcome].to_numpy(dtype=float)
    for mask, marker, legend in ((~stopped, "o", "Full path"), (stopped, "x", "Early stop")):
        if mask.any():
            ax.scatter(states[mask], amounts[mask], marker=marker, label=legend, s=18, alpha=0.65)
    if stopped.any():
        _legend(ax)
    return ax


def path_events(
    paths: PathDataset, *, factor: str | None = None, kind: str | None = None, ax: Axes | None = None
) -> Axes:
    """Locate pricing decisions on the exact time and state recorded for each path.

    Parameters
    ----------
    paths : PathDataset
        Pricing capture with both states and events enabled. Observations are
        linked by original physical ID, receiving step and exact time.
    factor : str or None
        Exact name of the state to plot in model units. Defaults to the first.
    kind : str or None
        Exact event kind such as "exercise". Omit to show all recorded kinds.
        Off-grid events require their own event data and cannot be matched to
        a state at a different time.
    ax : Axes or None
        Existing panel, for example the result of simulated_paths on the same
        observed grid. Omit for a new figure.

    Returns:
    -------
    Axes
        One scatter series per kind against model years. Each point shows
        the recorded state at the time of the event.

    Raises:
    ------
    ValueError
        If the factor, events or exact states are unavailable, or a native
        table exceeds its export budget.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> from finstack_quant.reporting import plots
    >>> call = dict(
    ...     spot=100, strike=100, rate=0.04, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
    ... )
    >>> grid = {"type": "times", "times": [0.0, 1.0]}
    >>> paths = EuropeanPricer(32, 7).price_gbm(call, grid, capture={"mode": "all"}).capture.paths
    >>> ax = plots.path_events(paths, ax=Figure().subplots())
    >>> sum(len(group.get_offsets()) for group in ax.collections)
    32
    """
    names, points = _capture_points(paths)
    name = names[0] if factor is None else names[names.index(factor)]
    events = paths.events_table().to_pandas()
    if kind is not None:
        events = events.loc[events["kind"] == kind]
    if events.empty:
        raise ValueError("No matching events. Enable events and check the selected kind.")
    keys = ["path_id", "step", "time"]
    states = points[[*keys, name]].rename(columns={name: "state"})
    matched = events[[*keys, "kind"]].merge(states, on=keys, how="left", validate="many_to_one")
    if matched["state"].isna().any():
        raise ValueError("Some events are off the observed grid. Select an on-grid kind.")
    ax = _axes(ax, title="Pricing events", xlabel="Time (years)", ylabel=name)
    for event, group in matched.groupby("kind", sort=False):
        ax.scatter(group["time"], group["state"], label=str(event), alpha=0.75, s=24, zorder=4)
    _legend(ax)
    return ax
